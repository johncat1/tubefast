use crate::ytm::{Account, Item, Lyrics, Section};
use ring::digest;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const FOLDER: &str = "cache";
const ART_FOLDER: &str = "art";
static LYRICS_PEN: Mutex<()> = Mutex::new(());
const LYRICS_FOLDER: &str = "lyrics";
const PRIVATE_FOLDER: &str = "private";
const HOME_FILE: &str = "home.json";
const OWN_HOME_FILE: &str = "home.json";
const LIBRARY_FILE: &str = "library.json";
const PRIVATE_SCHEMA: u32 = 1;
const PRIVATE_LIMIT_BYTES: u64 = 16 * 1024 * 1024;
const LYRICS_LIMIT_BYTES: u64 = 50 * 1024 * 1024;
pub const OWN_LYRICS: &str = "Added by you";
const LYRICS_SEARCH: u32 = 4;
const LYRICS_RECHECK: Duration = Duration::from_secs(7 * 24 * 3600);
const ART_LIMIT_BYTES: u64 = 64 * 1024 * 1024;
const HOME_LIMIT_BYTES: u64 = 2 * 1024 * 1024;
const HOME_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const HOME_SCHEMA: u32 = 1;
const TOUCH_AFTER: Duration = Duration::from_secs(24 * 3600);
const STRAY_TEMP_AGE: Duration = Duration::from_secs(3600);
const TEMP_MARK: &str = ".tmp-";

#[derive(Serialize, Deserialize)]
struct HomeFile {
    schema: u32,
    saved_at: u64,
    sections: Vec<Section>,
}

#[derive(Serialize, Deserialize)]
pub struct KeptLyrics {
    saved_at: u64,
    lines: Vec<(u64, String)>,
    synced: bool,
    source: String,
    #[serde(default)]
    search: u32,
    #[serde(default)]
    pub nudge_ms: i32,
}

impl KeptLyrics {
    fn now(found: Option<&Lyrics>, nudge_ms: i32) -> Self {
        Self {
            saved_at: now_seconds(),
            lines: found.map(|lyrics| lyrics.lines.clone()).unwrap_or_default(),
            synced: found.is_some_and(|lyrics| lyrics.synced),
            source: found.map(|lyrics| lyrics.source.clone()).unwrap_or_default(),
            search: LYRICS_SEARCH,
            nudge_ms,
        }
    }

    pub fn settled(&self, altered: bool) -> bool {
        let latest = self.search == LYRICS_SEARCH;
        self.source.starts_with(OWN_LYRICS) || self.synced && (latest || !altered) || latest && age_of(self.saved_at) < LYRICS_RECHECK
    }

    pub fn lyrics(self) -> Option<Lyrics> {
        (!self.lines.is_empty()).then(|| Lyrics::new(self.lines, self.synced, self.source))
    }
}

#[derive(Serialize, Deserialize)]
struct Kept<T> {
    schema: u32,
    saved_at: u64,
    who: String,
    what: T,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub items: Vec<Item>,
    pub accounts: Vec<Account>,
    pub items_at: u64,
    pub liked_at: u64,
    pub liked_whole_at: u64,
}

pub type OwnHome = Vec<(usize, Vec<Section>)>;

struct Shelf {
    folder: PathBuf,
    limit: u64,
    stored: AtomicU64,
    pruning: Mutex<()>,
}

impl Shelf {
    fn new(folder: PathBuf, limit: u64) -> Self {
        Self {
            folder,
            limit,
            stored: AtomicU64::new(0),
            pruning: Mutex::default(),
        }
    }

    fn path(&self, key: &str) -> PathBuf {
        self.folder.join(file_name(key))
    }

    fn read(&self, key: &str) -> Option<Vec<u8>> {
        let path = self.path(key);
        let bytes = fs::read(&path).ok()?;
        touch_if_old(&path);
        Some(bytes)
    }

    fn forget(&self, key: &str) {
        let _ = fs::remove_file(self.path(key));
    }

    fn write(&self, key: &str, bytes: &[u8]) -> bool {
        if bytes.is_empty() || bytes.len() as u64 > self.limit / 4 || write_atomically(&self.folder, &file_name(key), bytes).is_err() {
            return false;
        }
        let written = bytes.len() as u64;
        if self.stored.fetch_add(written, Ordering::SeqCst) + written > self.limit {
            self.prune();
        }
        true
    }

    fn prune(&self) {
        let _held = self.pruning.lock().unwrap_or_else(PoisonError::into_inner);
        let Ok(entries) = fs::read_dir(&self.folder) else { return };
        self.stored.store(0, Ordering::SeqCst);
        let now = SystemTime::now();
        let mut files = Vec::new();
        let mut total = 0u64;
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let modified = meta.modified().unwrap_or(UNIX_EPOCH);
            if entry.file_name().to_string_lossy().contains(TEMP_MARK) {
                if now.duration_since(modified).is_ok_and(|age| age > STRAY_TEMP_AGE) {
                    let _ = fs::remove_file(entry.path());
                }
                continue;
            }
            total += meta.len();
            files.push((modified, meta.len(), entry.path()));
        }
        if total > self.limit {
            files.sort();
            for (_, size, path) in files {
                if total <= self.limit * 3 / 4 {
                    break;
                }
                if fs::remove_file(path).is_ok() {
                    total -= size;
                }
            }
        }
        self.stored.fetch_add(total, Ordering::SeqCst);
    }

    fn wipe(&self) {
        let _ = fs::remove_dir_all(&self.folder);
        self.stored.store(0, Ordering::SeqCst);
    }

    #[cfg(test)]
    fn bytes(&self) -> u64 {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        entries.filter_map(|entry| entry.metadata().ok()).map(|meta| meta.len()).sum()
    }
}

pub struct Store {
    art: Shelf,
    lyrics: Shelf,
    home: PathBuf,
    private: PathBuf,
    epoch: AtomicU64,
    writing: Mutex<()>,
}

fn now_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

pub fn age_of(saved_at: u64) -> Duration {
    Duration::from_secs(now_seconds().saturating_sub(saved_at))
}

pub fn stamp() -> u64 {
    now_seconds()
}

#[cfg(windows)]
fn local_seconds(at: u64) -> Option<u64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    const TICKS: u64 = 10_000_000;
    const FROM_1601: u64 = 11_644_473_600;
    let ticks = (at + FROM_1601) * TICKS;
    let everywhere = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut here = FILETIME::default();
    if unsafe { FileTimeToLocalFileTime(&everywhere, &mut here) } == 0 {
        return None;
    }
    let ticks = u64::from(here.dwHighDateTime) << 32 | u64::from(here.dwLowDateTime);
    (ticks / TICKS).checked_sub(FROM_1601)
}

#[cfg(unix)]
fn local_seconds(at: u64) -> Option<u64> {
    let mut here = unsafe { std::mem::zeroed::<libc::tm>() };
    let moment = libc::time_t::try_from(at).ok()?;
    if unsafe { libc::localtime_r(&moment, &mut here) }.is_null() {
        return None;
    }
    at.checked_add_signed(here.tm_gmtoff)
}

pub fn today() -> u64 {
    let now = stamp();
    local_seconds(now).unwrap_or(now) / (24 * 3600)
}

pub fn file_name(url: &str) -> String {
    let hash = digest::digest(&digest::SHA256, url.as_bytes());
    hash.as_ref()[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn write_atomically(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    fs::create_dir_all(folder)?;
    let serial = SERIAL.fetch_add(1, Ordering::SeqCst);
    let temp = folder.join(format!("{name}{TEMP_MARK}{}-{serial}", std::process::id()));
    let written = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, folder.join(name)));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

impl Store {
    pub fn open() -> Option<Arc<Self>> {
        Some(Arc::new(Self::in_folder(
            &crate::keep::folder(crate::app_id())?.join(FOLDER),
            ART_LIMIT_BYTES,
        )))
    }

    fn in_folder(folder: &Path, limit: u64) -> Self {
        Self {
            art: Shelf::new(folder.join(ART_FOLDER), limit),
            lyrics: Shelf::new(folder.join(LYRICS_FOLDER), limit.min(LYRICS_LIMIT_BYTES)),
            home: folder.join(HOME_FILE),
            private: folder.join(PRIVATE_FOLDER),
            epoch: AtomicU64::new(0),
            writing: Mutex::default(),
        }
    }

    #[cfg(test)]
    pub fn in_folder_for_tests(folder: &Path) -> Arc<Self> {
        Arc::new(Self::in_folder(folder, ART_LIMIT_BYTES))
    }

    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub fn art_bytes(&self) -> u64 {
        self.art.bytes()
    }

    pub fn read_art(&self, url: &str) -> Option<Vec<u8>> {
        self.art.read(url)
    }

    pub fn forget_art(&self, url: &str) {
        self.art.forget(url);
    }

    pub fn write_art(&self, epoch: u64, url: &str, bytes: &[u8]) {
        if self.epoch() == epoch && self.art.write(url, bytes) && self.epoch() != epoch {
            self.forget_art(url);
        }
    }

    pub fn read_lyrics(&self, video_id: &str) -> Option<KeptLyrics> {
        serde_json::from_slice(&self.lyrics.read(video_id)?).ok()
    }

    pub fn write_lyrics(&self, video_id: &str, found: Option<&Lyrics>) {
        let _alone = LYRICS_PEN.lock().unwrap();
        let nudge_ms = self.read_lyrics(video_id).map_or(0, |kept| kept.nudge_ms);
        self.keep_lyrics(video_id, &KeptLyrics::now(found, nudge_ms));
    }

    pub fn nudge_lyrics(&self, video_id: &str, nudge_ms: i32) {
        let _alone = LYRICS_PEN.lock().unwrap();
        if let Some(kept) = self.read_lyrics(video_id) {
            self.keep_lyrics(video_id, &KeptLyrics { nudge_ms, ..kept });
        }
    }

    fn keep_lyrics(&self, video_id: &str, kept: &KeptLyrics) {
        if let Ok(bytes) = serde_json::to_vec(kept) {
            self.lyrics.write(video_id, &bytes);
        }
    }

    pub fn read_library(&self, who: &str) -> Option<Library> {
        self.read_private(LIBRARY_FILE, who).map(|(library, _)| library)
    }

    pub fn write_library(&self, epoch: u64, who: &str, library: &Library) {
        self.write_private(epoch, LIBRARY_FILE, who, library);
    }

    pub fn read_own_home(&self, who: &str) -> Option<(OwnHome, Duration)> {
        let (home, saved_at): (OwnHome, u64) = self.read_private(OWN_HOME_FILE, who)?;
        let age = age_of(saved_at);
        (age <= HOME_MAX_AGE && !home.is_empty()).then_some((home, age))
    }

    pub fn write_own_home(&self, epoch: u64, who: &str, home: &OwnHome) {
        self.write_private(epoch, OWN_HOME_FILE, who, home);
    }

    pub fn forget_own_home(&self) {
        let _held = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = fs::remove_file(self.private.join(OWN_HOME_FILE));
    }

    fn read_private<T: DeserializeOwned>(&self, name: &str, who: &str) -> Option<(T, u64)> {
        let path = self.private.join(name);
        if fs::metadata(&path).ok()?.len() > PRIVATE_LIMIT_BYTES {
            return None;
        }
        let kept: Kept<T> = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
        (kept.schema == PRIVATE_SCHEMA && kept.who == file_name(who)).then_some((kept.what, kept.saved_at))
    }

    fn write_private<T: Serialize>(&self, epoch: u64, name: &str, who: &str, what: &T) {
        let _held = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        if self.epoch() != epoch {
            return;
        }
        let kept = Kept {
            schema: PRIVATE_SCHEMA,
            saved_at: now_seconds(),
            who: file_name(who),
            what,
        };
        let bytes = serde_json::to_vec(&kept).unwrap_or_default();
        if !bytes.is_empty() && bytes.len() as u64 <= PRIVATE_LIMIT_BYTES {
            let _ = write_atomically(&self.private, name, &bytes);
        }
    }

    pub fn prune_later(self: &Arc<Self>) {
        let store = self.clone();
        std::thread::spawn(move || store.prune());
    }

    fn prune(&self) {
        self.art.prune();
        self.lyrics.prune();
    }

    pub fn invalidate(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }

    pub fn wipe(&self) {
        let _held = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        self.art.wipe();
        let _ = fs::remove_file(&self.home);
        let _ = fs::remove_dir_all(&self.private);
    }

    #[cfg(test)]
    pub fn read_home(&self) -> Option<Vec<Section>> {
        self.read_public_home().map(|(sections, _)| sections)
    }

    pub fn read_public_home(&self) -> Option<(Vec<Section>, Duration)> {
        if fs::metadata(&self.home).ok()?.len() > HOME_LIMIT_BYTES {
            return None;
        }
        let file: HomeFile = serde_json::from_slice(&fs::read(&self.home).ok()?).ok()?;
        let age = now_seconds().saturating_sub(file.saved_at);
        let usable = file.schema == HOME_SCHEMA && age <= HOME_MAX_AGE.as_secs() && !file.sections.is_empty();
        if !usable {
            let _ = fs::remove_file(&self.home);
            return None;
        }
        Some((file.sections, Duration::from_secs(age)))
    }

    pub fn write_home(&self, epoch: u64, sections: Vec<Section>) {
        let _held = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        if sections.is_empty() || self.epoch() != epoch {
            return;
        }
        let file = HomeFile {
            schema: HOME_SCHEMA,
            saved_at: now_seconds(),
            sections,
        };
        let Ok(bytes) = serde_json::to_vec(&file) else { return };
        if bytes.len() as u64 > HOME_LIMIT_BYTES {
            return;
        }
        let (Some(folder), Some(name)) = (self.home.parent(), self.home.file_name()) else {
            return;
        };
        let _ = write_atomically(folder, &name.to_string_lossy(), &bytes);
    }
}

fn touch_if_old(path: &Path) {
    let old = fs::metadata(path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|modified| SystemTime::now().duration_since(modified).is_ok_and(|age| age > TOUCH_AFTER));
    if old && let Ok(file) = fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ytm::{Item, Layout};

    fn store(name: &str, limit: u64) -> Arc<Store> {
        let folder = std::env::temp_dir().join(format!("tubefast-cache-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Arc::new(Store::in_folder(&folder, limit))
    }

    fn section(title: &str) -> Section {
        Section {
            title: title.to_owned(),
            layout: Layout::Cards,
            items: vec![Item {
                title: "song".to_owned(),
                ..Item::default()
            }],
            all: None,
            brief: None,
        }
    }

    #[test]
    fn art_round_trips_and_paths_are_hashed() {
        let store = store("round", ART_LIMIT_BYTES);
        store.write_art(store.epoch(), "https://x/a.jpg?w=64", b"bytes");

        assert_eq!(store.read_art("https://x/a.jpg?w=64").as_deref(), Some(&b"bytes"[..]));
        assert!(store.read_art("https://x/a.jpg?w=65").is_none());
        assert_eq!(file_name("a").len(), 32);
        assert_ne!(file_name("a"), file_name("b"));
    }

    #[test]
    fn concurrent_writers_never_leave_a_torn_file() {
        let store = store("race", ART_LIMIT_BYTES);
        let threads: Vec<_> = (0..8u8)
            .map(|id| {
                let store = store.clone();
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        store.write_art(store.epoch(), "same", &vec![id; 4096]);
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }

        let bytes = store.read_art("same").unwrap();
        assert_eq!(bytes.len(), 4096);
        assert!(bytes.iter().all(|byte| *byte == bytes[0]));
        let leftovers = fs::read_dir(&store.art.folder).unwrap().flatten().count();
        assert_eq!(leftovers, 1);
    }

    #[test]
    fn pruning_drops_the_oldest_files_over_the_quota() {
        let store = store("quota", 4000);
        for index in 0..6 {
            let url = format!("u{index}");
            store.write_art(store.epoch(), &url, &[1u8; 900]);
            let old = SystemTime::now() - Duration::from_secs(1000 - index * 100);
            let file = fs::OpenOptions::new().write(true).open(store.art.path(&url)).unwrap();
            file.set_modified(old).unwrap();
        }

        store.prune();

        assert!(store.art.bytes() <= 4000);
        assert!(store.read_art("u5").is_some());
        assert!(store.read_art("u0").is_none());
    }

    #[test]
    fn writing_past_the_quota_prunes_without_waiting_for_a_restart() {
        let store = store("cap", 4000);
        for index in 0..12 {
            store.write_art(store.epoch(), &format!("u{index}"), &[1u8; 900]);
            assert!(store.art.bytes() <= 4000);
        }
    }

    #[test]
    fn a_home_write_waiting_for_the_disk_gives_up_once_the_account_is_left() {
        let store = store("late-home", ART_LIMIT_BYTES);
        let epoch = store.epoch();
        let held = store.writing.lock().unwrap();
        let writer = {
            let store = store.clone();
            std::thread::spawn(move || store.write_home(epoch, vec![section("Late")]))
        };
        std::thread::sleep(Duration::from_millis(50));
        store.invalidate();
        drop(held);
        writer.join().unwrap();

        assert!(store.read_home().is_none());
    }

    #[test]
    fn read_only_folder_is_tolerated() {
        let store = store("readonly", ART_LIMIT_BYTES);
        let blocker = store.art.folder.parent().unwrap().to_path_buf();
        fs::create_dir_all(blocker.parent().unwrap()).unwrap();
        fs::write(&blocker, b"a file where the folder should be").unwrap();

        store.write_art(store.epoch(), "x", b"data");
        store.write_home(store.epoch(), vec![section("Quick picks")]);

        assert!(store.read_art("x").is_none());
        assert!(store.read_home().is_none());
        store.prune();
        store.invalidate();
        store.wipe();
        let _ = fs::remove_file(&blocker);
    }

    #[test]
    fn home_round_trips_and_expires() {
        let store = store("home", ART_LIMIT_BYTES);
        store.write_home(store.epoch(), vec![section("Quick picks")]);

        let read = store.read_home().unwrap();
        assert_eq!(read[0].title, "Quick picks");

        let old = HomeFile {
            schema: HOME_SCHEMA,
            saved_at: now_seconds() - HOME_MAX_AGE.as_secs() - 10,
            sections: vec![section("Old")],
        };
        fs::write(&store.home, serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(store.read_home().is_none());
        assert!(!store.home.exists());

        let future = HomeFile {
            schema: HOME_SCHEMA + 1,
            saved_at: now_seconds(),
            sections: vec![section("New")],
        };
        fs::write(&store.home, serde_json::to_vec(&future).unwrap()).unwrap();
        assert!(store.read_home().is_none());
    }

    #[test]
    fn clearing_drops_everything_and_late_writes() {
        let store = store("clear", ART_LIMIT_BYTES);
        let before = store.epoch();
        store.write_art(before, "x", b"data");
        store.write_home(before, vec![section("Quick picks")]);

        store.invalidate();
        store.wipe();
        store.write_art(before, "y", b"late");
        store.write_home(before, vec![section("Late")]);

        assert!(store.read_art("x").is_none() && store.read_art("y").is_none());
        assert!(store.read_home().is_none());
    }

    fn words(line: &str, synced: bool) -> Lyrics {
        Lyrics::new(
            vec![(10, line.to_owned()), (2000, "second".to_owned())],
            synced,
            "Source: test".to_owned(),
        )
    }

    #[test]
    fn lyrics_come_back_the_same_and_only_unsynced_or_missing_ones_are_asked_for_again() {
        let store = store("lyrics", ART_LIMIT_BYTES);
        assert!(store.read_lyrics("a").is_none());
        for (synced, days, settled) in [(true, 900, true), (false, 1, true), (false, 8, false)] {
            store.write_lyrics("a", Some(&words("first", synced)));
            let mut kept = store.read_lyrics("a").unwrap();
            kept.saved_at -= days * 24 * 3600;
            assert_eq!(kept.settled(false), settled);
            assert_eq!(kept.lyrics(), Some(words("first", synced)));
        }
        store.write_lyrics("b", None);
        let missing = store.read_lyrics("b").unwrap();
        assert!(missing.settled(true) && missing.lyrics().is_none());
    }

    #[test]
    fn a_songs_timing_nudge_stays_when_its_lyrics_are_replaced() {
        let store = store("lyrics-nudge", ART_LIMIT_BYTES);
        store.nudge_lyrics("a", 500);
        assert!(store.read_lyrics("a").is_none());
        store.write_lyrics("a", Some(&words("first", true)));
        store.nudge_lyrics("a", -1_500);
        store.write_lyrics("a", Some(&words("second", true)));
        let kept = store.read_lyrics("a").unwrap();
        assert_eq!((kept.nudge_ms, kept.lyrics()), (-1_500, Some(words("second", true))));
    }

    #[test]
    fn songs_without_lyrics_are_asked_for_again_once_the_search_is_better() {
        let store = store("lyrics-search", ART_LIMIT_BYTES);
        store
            .lyrics
            .write("old", br#"{"saved_at":9999999999,"lines":[],"synced":false,"source":""}"#);
        assert!(!store.read_lyrics("old").unwrap().settled(false));
        store.write_lyrics("old", None);
        assert!(store.read_lyrics("old").unwrap().settled(false));
        let own = Lyrics {
            source: OWN_LYRICS.to_owned(),
            ..words("la", false)
        };
        store.write_lyrics("own", Some(&own));
        let mut kept = store.read_lyrics("own").unwrap();
        kept.saved_at = 0;
        assert!(kept.settled(true));
    }

    #[test]
    fn lyrics_stay_within_their_limit_and_the_oldest_go_first() {
        let store = store("lyrics-limit", 8000);
        for index in 0..30 {
            let id = format!("song{index}");
            store.write_lyrics(&id, Some(&words(&"la ".repeat(200), true)));
            assert!(store.lyrics.bytes() <= 8000);
            if let Ok(file) = fs::OpenOptions::new().write(true).open(store.lyrics.path(&id)) {
                file.set_modified(UNIX_EPOCH + Duration::from_secs(1000 + index)).unwrap();
            }
        }
        assert!(store.read_lyrics("song29").is_some() && store.read_lyrics("song0").is_none());
    }

    #[test]
    fn signing_out_clears_what_is_personal_and_keeps_the_lyrics() {
        let store = store("private", ART_LIMIT_BYTES);
        let before = store.epoch();
        let library = Library {
            items: section("x").items,
            items_at: 7,
            ..Library::default()
        };
        store.write_library(before, "me", &library);
        store.write_own_home(before, "me", &vec![(1, vec![section("For me")])]);
        store.write_lyrics("song", Some(&words("la", true)));
        assert_eq!(store.read_library("me").unwrap().items[0].title, "song");
        assert_eq!(store.read_own_home("me").unwrap().0[0].1[0].title, "For me");
        assert!(store.read_library("someone else").is_none() && store.read_own_home("").is_none());

        store.invalidate();
        store.wipe();
        store.write_library(before, "me", &library);
        store.write_own_home(before, "me", &vec![(1, vec![section("Late")])]);
        assert!(!store.private.exists());
        assert!(store.read_library("me").is_none() && store.read_own_home("me").is_none());
        assert!(store.read_lyrics("song").is_some());
    }

    #[test]
    fn a_day_starts_at_midnight_where_you_are() {
        let now = stamp();
        let here = local_seconds(now).unwrap();
        assert!(here.abs_diff(now) <= 14 * 3600);
        assert_eq!(here.abs_diff(now) % 900, 0);
        assert!(today().abs_diff(now / (24 * 3600)) <= 1);
    }
}
