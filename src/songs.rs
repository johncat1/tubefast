use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FOLDER: &str = "songs";
const MAGIC: &[u8; 8] = b"DRIFTS01";
const LABEL_BYTES: u32 = 4096;
const TEMP_MARK: &str = ".part-";
const STRAY_AGE: Duration = Duration::from_secs(3600);
const MEGABYTE: u64 = 1_000_000;
const USUAL_SONG: u64 = 4 * MEGABYTE;
const LARGEST_SHARE: u64 = 4;
const LEFT_FREE: u64 = 1_000 * MEGABYTE;
pub const USUAL_LIMIT: u32 = 500;
pub const LIMITS: [(u32, &str); 5] = [(0, "Off"), (250, "250 MB"), (500, "500 MB"), (1000, "1 GB"), (2000, "2 GB")];

pub fn sanitized(limit: u32) -> u32 {
    let offered = LIMITS.iter().any(|(megabytes, _)| *megabytes == limit);
    if offered { limit } else { USUAL_LIMIT }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub video_id: String,
    pub quality: u8,
    pub opus: bool,
    pub len: u64,
    pub duration_ms: u64,
    pub gain: f32,
}

pub struct Songs {
    folder: PathBuf,
    limit: AtomicU64,
    held: AtomicU64,
    count: AtomicU64,
    serial: AtomicU64,
    pinned: Mutex<Arc<HashMap<String, usize>>>,
    pinned_held: AtomicU64,
    pinned_kept: Mutex<Arc<HashSet<String>>>,
    changes: AtomicU64,
    changing: Mutex<()>,
    tight: AtomicBool,
    room: fn(&Path) -> Option<u64>,
}

impl Songs {
    pub fn open<'a>(limit: u32, pinned: impl Iterator<Item = &'a str>) -> Option<Arc<Self>> {
        let folder = crate::keep::folder(crate::app_id())?.join(crate::cache::FOLDER).join(FOLDER);
        let songs = Arc::new(Self::in_folder(folder, u64::from(limit) * MEGABYTE));
        songs.pin(pinned);
        Some(songs)
    }

    pub fn in_folder(folder: PathBuf, limit: u64) -> Self {
        Self {
            folder,
            limit: AtomicU64::new(limit),
            held: AtomicU64::new(0),
            count: AtomicU64::new(0),
            serial: AtomicU64::new(0),
            pinned: Mutex::default(),
            pinned_held: AtomicU64::new(0),
            pinned_kept: Mutex::default(),
            changes: AtomicU64::new(0),
            changing: Mutex::new(()),
            tight: AtomicBool::new(false),
            room: free_space,
        }
    }

    pub fn pin<'a>(self: &Arc<Self>, wanted: impl Iterator<Item = &'a str>) {
        let mut pinned = HashMap::new();
        for (rank, video_id) in wanted.enumerate() {
            pinned.entry(crate::cache::file_name(video_id)).or_insert(rank);
        }
        *self.pinned.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(pinned);
        self.tidy_later();
    }

    fn pinned(&self) -> Arc<HashMap<String, usize>> {
        self.pinned.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn pinned_kept(&self) -> Arc<HashSet<String>> {
        self.pinned_kept.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn changes(&self) -> u64 {
        self.changes.load(SeqCst)
    }

    pub fn has_room(&self, video_id: &str, size: u64) -> bool {
        self.limit.load(SeqCst) > 0 && !self.short_of_room() && self.fits(video_id, size)
    }

    fn fits(&self, video_id: &str, size: u64) -> bool {
        let limit = self.limit.load(SeqCst);
        if self.pinned_held.load(SeqCst) + size <= limit {
            return true;
        }
        let pinned = self.pinned();
        let Some(rank) = pinned.get(&crate::cache::file_name(video_id)) else {
            return pinned.is_empty();
        };
        let ahead = pinned.iter().filter(|(_, other)| *other < rank);
        let taken: u64 = ahead
            .filter_map(|(name, _)| Some(fs::metadata(self.folder.join(name)).ok()?.len()))
            .sum();
        taken + size <= limit
    }

    pub fn set_limit(self: &Arc<Self>, limit: u32) {
        let limit = u64::from(limit) * MEGABYTE;
        if self.limit.swap(limit, SeqCst) != limit {
            self.tidy_later();
        }
    }

    pub fn describe(&self) -> String {
        let megabytes = self.held.load(SeqCst).div_ceil(MEGABYTE);
        let pinned = match self.pinned_kept().len() {
            0 => String::new(),
            count => format!(", {count} pinned"),
        };
        match self.count.load(SeqCst) {
            0 => "Nothing saved yet".to_owned(),
            1 => format!("1 song, {megabytes} MB{pinned}"),
            count => format!("{count} songs, {megabytes} MB{pinned}"),
        }
    }

    pub fn has_pins(&self) -> bool {
        !self.pinned().is_empty()
    }

    pub fn full_of_pins(&self) -> bool {
        self.has_pins() && self.pinned_held.load(SeqCst) + USUAL_SONG > self.limit.load(SeqCst)
    }

    pub fn short_of_room(&self) -> bool {
        self.tight.load(SeqCst) && self.limit.load(SeqCst) > 0
    }

    pub fn nothing_to_clear(&self) -> bool {
        self.count.load(SeqCst) <= self.pinned_kept().len() as u64
    }

    fn path(&self, video_id: &str) -> PathBuf {
        self.folder.join(crate::cache::file_name(video_id))
    }

    pub fn has(&self, video_id: &str, quality: u8) -> bool {
        self.label(video_id).is_some_and(|label| label.quality >= quality)
    }

    fn label(&self, video_id: &str) -> Option<Label> {
        read_label(&mut File::open(self.path(video_id)).ok()?, video_id).map(|(label, _)| label)
    }

    pub fn find(&self, video_id: &str, quality: u8) -> Option<(Label, Recording)> {
        if self.limit.load(SeqCst) == 0 {
            return None;
        }
        let path = self.path(video_id);
        let mut file = File::open(&path).ok()?;
        let Some((label, start)) = read_label(&mut file, video_id) else {
            drop(file);
            self.remove(video_id);
            return None;
        };
        if label.quality < quality {
            return None;
        }
        file.seek(SeekFrom::Start(start)).ok()?;
        if let Ok(touched) = fs::OpenOptions::new().write(true).open(&path) {
            let _ = touched.set_modified(SystemTime::now());
        }
        let len = label.len;
        let pinned = self.pinned().contains_key(&crate::cache::file_name(video_id));
        let recording = Recording {
            file,
            start,
            len,
            at: 0,
            pinned,
        };
        Some((label, recording))
    }

    pub fn remove(&self, video_id: &str) {
        let _held = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        if fs::remove_file(self.path(video_id)).is_ok() {
            self.tidy();
        }
    }

    pub fn clear_later(self: &Arc<Self>, then: impl FnOnce() + Send + 'static) {
        let songs = self.clone();
        std::thread::spawn(move || {
            let _held = songs.changing.lock().unwrap_or_else(PoisonError::into_inner);
            songs.keep(songs.limit.load(SeqCst), 0);
            then();
        });
    }

    fn tidy_later(self: &Arc<Self>) {
        let songs = self.clone();
        std::thread::spawn(move || {
            let _held = songs.changing.lock().unwrap_or_else(PoisonError::into_inner);
            songs.tidy();
        });
    }

    fn tidy(&self) {
        let limit = self.limit.load(SeqCst);
        self.keep(limit, limit);
    }

    fn keep(&self, limit: u64, unpinned: u64) {
        let pinned = self.pinned();
        let now = SystemTime::now();
        let mut songs = Vec::new();
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let used = meta.modified().unwrap_or(UNIX_EPOCH);
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.contains(TEMP_MARK) {
                if now.duration_since(used).is_ok_and(|age| age > STRAY_AGE) {
                    let _ = fs::remove_file(entry.path());
                }
            } else {
                let rank = pinned.get(&*name).copied().unwrap_or(usize::MAX);
                songs.push((rank, Reverse(used), meta.len(), entry.path()));
            }
        }
        let limit = match (self.room)(&self.folder) {
            Some(free) => {
                self.tight.store(free < LEFT_FREE, SeqCst);
                let taken: u64 = songs.iter().map(|(_, _, size, _)| size).sum();
                limit.min((taken + free).saturating_sub(LEFT_FREE))
            }
            None => limit,
        };
        songs.sort_unstable();
        let (mut held, mut count, mut full) = (0, 0, false);
        let (mut pinned_held, mut pinned_kept) = (0, HashSet::new());
        for (rank, _, size, path) in songs {
            let is_pinned = rank < usize::MAX;
            full |= held + size > if is_pinned { limit } else { limit.min(unpinned) };
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
            if !full || fs::remove_file(path).is_err() {
                held += size;
                count += 1;
                if is_pinned {
                    pinned_held += size;
                    pinned_kept.extend(name);
                }
            }
        }
        self.pinned_held.store(pinned_held, SeqCst);
        *self.pinned_kept.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(pinned_kept);
        self.changes.fetch_add(1, SeqCst);
        self.held.store(held, SeqCst);
        self.count.store(count, SeqCst);
    }

    pub fn save(self: &Arc<Self>, label: Label) -> Option<Saving> {
        let too_big = label.len == 0 || label.len > self.limit.load(SeqCst) / LARGEST_SHARE;
        if too_big || self.has(&label.video_id, label.quality) || !self.fits(&label.video_id, file_size(&label)) {
            return None;
        }
        if (self.room)(&self.folder).is_some_and(|free| free < LEFT_FREE + label.len) {
            self.tight.store(true, SeqCst);
            self.tidy_later();
            return None;
        }
        Some(Saving {
            songs: self.clone(),
            label,
            part: None,
            covered: Covered::default(),
        })
    }

    fn begin(&self, label: &Label) -> io::Result<Part> {
        fs::create_dir_all(&self.folder)?;
        let serial = self.serial.fetch_add(1, SeqCst);
        let name = crate::cache::file_name(&label.video_id);
        let path = self.folder.join(format!("{name}{TEMP_MARK}{}-{serial}", std::process::id()));
        let words = serde_json::to_vec(label)?;
        let file = File::options().read(true).write(true).create_new(true).open(&path)?;
        let start = (MAGIC.len() + 4 + words.len()) as u64;
        let mut part = Part {
            file: Some(file),
            path,
            start,
        };
        part.write(0, MAGIC)?;
        part.write(MAGIC.len() as u64, &(words.len() as u32).to_le_bytes())?;
        part.write(MAGIC.len() as u64 + 4, &words)?;
        Ok(part)
    }

    fn accept(&self, mut part: Part, label: &Label) {
        let whole = part.start + label.len;
        let Some(file) = part.file.take() else { return };
        let written = file.metadata().is_ok_and(|meta| meta.len() == whole) && file.sync_all().is_ok();
        drop(file);
        let _held = self.changing.lock().unwrap_or_else(PoisonError::into_inner);
        if written && !self.has(&label.video_id, label.quality) && fs::rename(&part.path, self.path(&label.video_id)).is_ok() {
            self.tidy();
        }
    }
}

fn file_size(label: &Label) -> u64 {
    let words = serde_json::to_vec(label).map_or(LABEL_BYTES as usize, |words| words.len());
    (MAGIC.len() + 4 + words) as u64 + label.len
}

#[cfg(windows)]
fn space_at(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0;
    let known = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(path.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
    };
    (known != 0).then_some(free)
}

#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
fn space_at(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut found = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    let known = unsafe { libc::statvfs(path.as_ptr(), found.as_mut_ptr()) } == 0;
    known.then(|| {
        let found = unsafe { found.assume_init() };
        found.f_bavail as u64 * found.f_frsize as u64
    })
}

fn free_space(folder: &Path) -> Option<u64> {
    folder.ancestors().find(|folder| folder.exists()).and_then(space_at)
}

fn read_label(file: &mut File, video_id: &str) -> Option<(Label, u64)> {
    let mut head = [0; MAGIC.len() + 4];
    file.read_exact(&mut head).ok()?;
    let (magic, size) = head.split_at(MAGIC.len());
    let size = u32::from_le_bytes(size.try_into().ok()?);
    if magic != MAGIC || size > LABEL_BYTES {
        return None;
    }
    let mut words = vec![0; size as usize];
    file.read_exact(&mut words).ok()?;
    let label: Label = serde_json::from_slice(&words).ok()?;
    let start = (head.len() + words.len()) as u64;
    let whole = file.metadata().ok()?.len() == start + label.len;
    (whole && label.video_id == video_id).then_some((label, start))
}

struct Part {
    file: Option<File>,
    path: PathBuf,
    start: u64,
}

impl Part {
    fn write(&mut self, at: u64, bytes: &[u8]) -> io::Result<()> {
        let file = self.file.as_mut().ok_or(io::ErrorKind::NotFound)?;
        file.seek(SeekFrom::Start(at))?;
        file.write_all(bytes)
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = fs::remove_file(&self.path);
    }
}

#[derive(Default)]
struct Covered(BTreeMap<u64, u64>);

impl Covered {
    fn add(&mut self, mut from: u64, mut to: u64) {
        while let Some((start, end)) = self.0.range(..=to).next_back().map(|(start, end)| (*start, *end)) {
            if end < from {
                break;
            }
            self.0.remove(&start);
            (from, to) = (from.min(start), to.max(end));
        }
        self.0.insert(from, to);
    }

    fn through(&self, at: u64) -> Option<u64> {
        let (_, end) = self.0.range(..=at).next_back()?;
        (*end > at).then_some(*end)
    }

    fn all(&self, len: u64) -> bool {
        self.0.get(&0).is_some_and(|end| *end >= len)
    }
}

pub struct Saving {
    songs: Arc<Songs>,
    label: Label,
    part: Option<Part>,
    covered: Covered,
}

impl Saving {
    pub fn through(&self, at: u64) -> Option<u64> {
        self.covered.through(at)
    }

    pub fn read_back(&mut self, at: u64, into: &mut [u8]) -> Option<usize> {
        let left = self.covered.through(at)? - at;
        let part = self.part.as_mut()?;
        let file = part.file.as_mut()?;
        let wanted = left.min(into.len() as u64) as usize;
        file.seek(SeekFrom::Start(part.start + at)).ok()?;
        file.read_exact(&mut into[..wanted]).ok()?;
        Some(wanted)
    }

    pub fn write(mut self, at: u64, bytes: &[u8]) -> Option<Self> {
        let mut part = match self.part.take() {
            Some(part) => part,
            None => self.songs.begin(&self.label).ok()?,
        };
        let end = at + bytes.len() as u64;
        if end > self.label.len || part.write(part.start + at, bytes).is_err() {
            return None;
        }
        self.covered.add(at, end);
        if self.covered.all(self.label.len) {
            self.songs.accept(part, &self.label);
            return None;
        }
        self.part = Some(part);
        Some(self)
    }
}

pub struct Recording {
    file: File,
    start: u64,
    len: u64,
    at: u64,
    pinned: bool,
}

impl Recording {
    pub fn read_quietly(&mut self, at: u64, into: &mut [u8]) -> Option<usize> {
        let wanted = self.len.saturating_sub(at).min(into.len() as u64) as usize;
        self.file.seek(SeekFrom::Start(self.start + at)).ok()?;
        self.file.read_exact(&mut into[..wanted]).ok()?;
        (wanted > 0).then_some(wanted)
    }
}

impl Read for Recording {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let left = (self.len - self.at).min(into.len() as u64) as usize;
        let read = self.file.read(&mut into[..left])?;
        self.at += read as u64;
        if self.pinned {
            crate::meter::replayed_pinned(read);
        } else {
            crate::meter::replayed(read);
        }
        Ok(read)
    }
}

impl Seek for Recording {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(offset) => offset as i64,
            SeekFrom::Current(delta) => self.at as i64 + delta,
            SeekFrom::End(delta) => self.len as i64 + delta,
        };
        self.at = target.clamp(0, self.len as i64) as u64;
        self.file.seek(SeekFrom::Start(self.start + self.at))?;
        Ok(self.at)
    }
}

impl symphonia::core::io::MediaSource for Recording {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

#[cfg(test)]
pub fn folder_for_tests(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("nightboat-songs-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    folder
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: u8 = 4;
    const SMALL: u8 = 2;

    fn label(id: &str, quality: u8, len: usize) -> Label {
        Label {
            video_id: id.to_owned(),
            quality,
            opus: true,
            len: len as u64,
            duration_ms: 1000,
            gain: 0.8,
        }
    }

    fn store(name: &str, limit: u64) -> Arc<Songs> {
        Arc::new(Songs::in_folder(folder_for_tests(name), limit))
    }

    fn save(songs: &Arc<Songs>, id: &str, quality: u8, bytes: &[u8]) {
        if let Some(saving) = songs.save(label(id, quality, bytes.len())) {
            assert!(saving.write(0, bytes).is_none());
        }
    }

    fn bytes_of(songs: &Songs, id: &str) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        songs.find(id, 0)?.1.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }

    fn files(songs: &Songs) -> Vec<String> {
        let entries = fs::read_dir(&songs.folder).into_iter().flatten().flatten();
        entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
    }

    fn used_at(songs: &Songs, id: &str, seconds: u64) {
        let file = File::options().write(true).open(songs.path(id)).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds)).unwrap();
    }

    #[test]
    fn a_song_appears_only_when_its_last_byte_is_written_in_any_order() {
        let songs = store("order", 10_000);
        let bytes: Vec<u8> = (0..900u32).map(|at| at as u8).collect();
        let mut saving = songs.save(label("a", GOOD, 900));
        for (from, to) in [(600, 900), (0, 200), (150, 300), (400, 600)] {
            saving = saving.unwrap().write(from as u64, &bytes[from..to]);
            assert!(saving.is_some() && songs.find("a", 0).is_none());
        }
        assert!(files(&songs).iter().all(|name| name.contains(TEMP_MARK)));
        assert!(saving.unwrap().write(300, &bytes[300..400]).is_none());
        assert_eq!(bytes_of(&songs, "a").unwrap(), bytes);
        assert_eq!(files(&songs).len(), 1);
        let (found, mut recording) = songs.find("a", GOOD).unwrap();
        assert_eq!(found, label("a", GOOD, 900));
        recording.seek(SeekFrom::End(-10)).unwrap();
        let mut end = Vec::new();
        recording.read_to_end(&mut end).unwrap();
        assert_eq!(end, bytes[890..]);
    }

    #[test]
    fn a_skipped_song_leaves_nothing_behind() {
        let songs = store("skipped", 10_000);
        let saving = songs.save(label("a", GOOD, 900)).unwrap().write(0, &[1; 500]);
        assert_eq!(files(&songs).len(), 1);
        drop(saving);
        assert!(files(&songs).is_empty() && songs.find("a", 0).is_none());
    }

    #[test]
    fn a_damaged_file_is_never_played_and_is_removed() {
        let songs = store("damaged", 10_000);
        for damage in ["short", "long", "label", "other song"] {
            save(&songs, "a", GOOD, &[7; 500]);
            let path = songs.path("a");
            let whole = fs::read(&path).unwrap();
            match damage {
                "short" => fs::write(&path, &whole[..whole.len() - 1]).unwrap(),
                "long" => fs::write(&path, [&whole[..], &[0]].concat()).unwrap(),
                "label" => fs::write(&path, [&[0; 20], &whole[20..]].concat()).unwrap(),
                _ => {
                    save(&songs, "b", GOOD, &[8; 500]);
                    fs::copy(songs.path("b"), &path).unwrap();
                }
            }
            assert!(songs.find("a", 0).is_none(), "{damage}");
            assert!(!path.exists(), "{damage}");
        }
    }

    #[test]
    fn full_quality_replaces_small_but_small_never_replaces_full() {
        let songs = store("quality", 10_000);
        save(&songs, "a", SMALL, &[2; 300]);
        assert!(songs.has("a", SMALL) && !songs.has("a", GOOD));
        assert!(songs.find("a", GOOD).is_none());
        let finished_late = songs.save(label("a", SMALL + 1, 300)).unwrap();
        save(&songs, "a", GOOD, &[4; 600]);
        assert!(songs.save(label("a", SMALL, 300)).is_none());
        assert!(finished_late.write(0, &[3; 300]).is_none());
        assert_eq!(bytes_of(&songs, "a").unwrap(), [4; 600]);
        assert_eq!((files(&songs).len(), songs.count.load(SeqCst)), (1, 1));
    }

    #[test]
    fn the_song_played_longest_ago_makes_room_first() {
        let songs = store("room", 2_600);
        for (at, id) in ["a", "b", "c"].into_iter().enumerate() {
            save(&songs, id, GOOD, &[1; 600]);
            used_at(&songs, id, 100 + at as u64);
        }
        songs.find("a", GOOD).unwrap();
        save(&songs, "d", GOOD, &[1; 600]);
        let kept = ["a", "b", "c", "d"].map(|id| songs.has(id, GOOD));
        assert_eq!(kept, [true, false, true, true]);
        assert!(songs.held.load(SeqCst) <= 2_600 && songs.count.load(SeqCst) == 3);
        assert!(songs.save(label("huge", GOOD, 900)).is_none());
    }

    #[test]
    fn pinned_songs_stay_while_others_make_room_and_never_pass_the_limit() {
        let songs = store("pins", 3_300);
        songs.pin(["p", "q", "p"].into_iter());
        for (at, id) in ["p", "q", "a", "b"].into_iter().enumerate() {
            save(&songs, id, GOOD, &[1; 600]);
            used_at(&songs, id, 100 + at as u64);
        }
        save(&songs, "c", GOOD, &[1; 600]);
        assert_eq!(
            ["p", "q", "a", "b", "c"].map(|id| songs.has(id, GOOD)),
            [true, true, false, true, true]
        );
        assert!(songs.describe().ends_with(", 2 pinned") && !songs.nothing_to_clear());
        songs.keep(3_300, 0);
        assert_eq!(["p", "q", "b", "c"].map(|id| songs.has(id, GOOD)), [true, true, false, false]);
        assert!(songs.nothing_to_clear());
        songs.pin(std::iter::empty());
        for id in ["d", "e", "f"] {
            save(&songs, id, GOOD, &[1; 600]);
        }
        songs.tidy();
        assert!(!songs.has("p", GOOD) && !songs.has_pins());
    }

    #[test]
    fn pins_that_do_not_all_fit_keep_the_first_ones_and_nothing_is_saved_only_to_be_thrown_away() {
        let songs = store("overfull", 2_600);
        songs.pin(["p", "q", "r", "s"].into_iter());
        for id in ["q", "r", "s"] {
            save(&songs, id, GOOD, &[1; 600]);
        }
        assert!(songs.full_of_pins());
        assert!(songs.save(label("a", GOOD, 600)).is_none());
        save(&songs, "p", GOOD, &[1; 600]);
        assert_eq!(["p", "q", "r", "s"].map(|id| songs.has(id, GOOD)), [true, true, true, false]);
        assert!(songs.save(label("s", GOOD, 600)).is_none());
        assert!(songs.held.load(SeqCst) <= 2_600);
        songs.keep(1_500, 1_500);
        assert_eq!(["p", "q", "r"].map(|id| songs.has(id, GOOD)), [true, true, false]);
    }

    #[test]
    fn off_saves_nothing_plays_nothing_saved_and_frees_the_space() {
        let songs = store("off", 10_000);
        save(&songs, "a", GOOD, &[1; 600]);
        songs.set_limit(0);
        assert!(songs.find("a", 0).is_none() && songs.save(label("b", GOOD, 10)).is_none());
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !(files(&songs).is_empty() && songs.count.load(SeqCst) == 0) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(songs.describe(), "Nothing saved yet");
        assert_eq!((sanitized(0), sanitized(2000), sanitized(37)), (0, 2000, USUAL_LIMIT));
    }

    #[test]
    fn a_nearly_full_drive_stops_saving_and_gets_its_space_back() {
        assert!(free_space(&std::env::temp_dir().join("not/there/yet")).is_some_and(|free| free > 0));
        let mut songs = Songs::in_folder(folder_for_tests("tight"), 10_000);
        songs.room = |_| Some(LEFT_FREE * 2);
        let mut songs = Arc::new(songs);
        for (at, id) in ["a", "b", "c"].into_iter().enumerate() {
            save(&songs, id, GOOD, &[1; 600]);
            used_at(&songs, id, 100 + at as u64);
        }
        assert!(!songs.short_of_room() && songs.count.load(SeqCst) == 3);
        Arc::get_mut(&mut songs).unwrap().room = |_| Some(LEFT_FREE - 900);
        songs.tidy();
        assert!(songs.short_of_room());
        assert_eq!(["a", "b", "c"].map(|id| songs.has(id, GOOD)), [false, false, true]);
        assert!(songs.save(label("d", GOOD, 600)).is_none());
    }

    #[test]
    fn many_songs_saved_at_once_stay_within_the_limit_and_whole() {
        let songs = store("crowd", 20_000);
        let workers: Vec<_> = (0..6u8)
            .map(|worker| {
                let songs = songs.clone();
                std::thread::spawn(move || {
                    for number in 0..40 {
                        let id = format!("{worker}-{}", number % 15);
                        let filling = worker * 40 + number;
                        if let Some(saving) = songs.save(label(&id, GOOD, 700)) {
                            saving
                                .write(0, &[filling; 350])
                                .and_then(|saving| saving.write(350, &[filling; 350]));
                        }
                        if let Some(bytes) = bytes_of(&songs, &id) {
                            assert!(bytes.len() == 700 && bytes.iter().all(|byte| *byte == bytes[0]));
                        }
                    }
                })
            })
            .collect();
        workers.into_iter().for_each(|worker| worker.join().unwrap());
        songs.tidy();
        assert!(songs.held.load(SeqCst) <= 20_000 && songs.count.load(SeqCst) >= 20);
        assert_eq!(files(&songs).len() as u64, songs.count.load(SeqCst));
    }

    #[test]
    fn only_old_unfinished_files_are_swept_up() {
        let songs = store("strays", 10_000);
        fs::create_dir_all(&songs.folder).unwrap();
        for (name, age) in [("x.part-1-0", 2 * 3600), ("y.part-2-0", 60)] {
            let file = File::create(songs.folder.join(name)).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
        }
        songs.tidy();
        assert_eq!(files(&songs), ["y.part-2-0"]);
    }
}
