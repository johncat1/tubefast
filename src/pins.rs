use crate::art;
use crate::cache::{Store, stamp, write_atomically};
use crate::meter::{self, Kind};
use crate::player::Status;
use crate::songs::{Label, Songs};
use crate::ytm::{self, Client, Item, Layout, Page, Refused, Section, Stream};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const LIKED: &str = "liked";
pub const SONGS_A_DAY: usize = 50;
const FILE: &str = "pins.json";
const PACE_FILE: &str = "pins-pace.json";
const DAY: u64 = 24 * 3600;
const MISSING_FOR: u64 = 7 * DAY;
const CHUNK_BYTES: u64 = 256 * 1024;
const BYTES_A_SECOND: u64 = 18_000;
const USUAL_SECONDS: u64 = 240;
const ODD_ANSWERS: u32 = 3;
const LONGEST_REST: u64 = DAY;
const LINK_LASTS: Duration = Duration::from_secs(50 * 60);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub list: Item,
    pub songs: Vec<Item>,
    pub who: String,
    pub checked: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Pace {
    asked: Vec<u64>,
    rest_until: u64,
    strikes: u32,
    missing: BTreeMap<String, u64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    Done,
    NeedsWifi,
    Full,
    #[default]
    Saving,
    SongFirst,
    Tomorrow(u64),
    Refused(u64),
}

struct Tempo {
    between_songs: Range<f64>,
    share_of_length: Range<f64>,
    between_chunks: Range<f64>,
    songs_in_a_row: Range<f64>,
    breather: Range<f64>,
    after_refusal: Range<f64>,
    after_dropping: f64,
    look_again: Duration,
}

const TEMPO: Tempo = Tempo {
    between_songs: 12.0..30.0,
    share_of_length: 0.0..0.06,
    between_chunks: 0.6..1.6,
    songs_in_a_row: 8.0..13.0,
    breather: 120.0..300.0,
    after_refusal: 1800.0..3600.0,
    after_dropping: 300.0,
    look_again: Duration::from_secs(3),
};

fn between(range: &Range<f64>) -> f64 {
    let mut bytes = [0; 4];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes);
    range.start + (range.end - range.start) * f64::from(u32::from_le_bytes(bytes)) / (f64::from(u32::MAX) + 1.0)
}

fn seconds(range: &Range<f64>) -> Duration {
    Duration::from_secs_f64(between(range))
}

impl Pin {
    pub fn page(self) -> Page {
        Page {
            header: Some(self.list),
            sections: vec![Section {
                title: String::new(),
                layout: Layout::Tracks,
                items: self.songs,
                all: None,
                brief: None,
            }],
            ..Page::default()
        }
    }
}

impl Pace {
    fn tidy(&mut self, now: u64) {
        self.asked.retain(|at| *at <= now && now - at < DAY);
        self.missing.retain(|_, at| *at <= now && now - *at < MISSING_FOR);
        self.rest_until = self.rest_until.min(now + LONGEST_REST);
    }

    fn held_until(&self, now: u64) -> Option<State> {
        if self.rest_until > now {
            return Some(State::Refused(self.rest_until));
        }
        let oldest = self.asked.iter().min().filter(|_| self.asked.len() >= SONGS_A_DAY);
        oldest.map(|at| State::Tomorrow(at + DAY))
    }

    fn refuse(&mut self, now: u64, first_rest: f64) {
        let longer = 1u64 << self.strikes.min(6);
        self.rest_until = now + ((first_rest as u64).max(1) * longer).min(LONGEST_REST);
        self.strikes = self.strikes.saturating_add(1);
    }
}

fn read<T: DeserializeOwned + Default>(folder: Option<&PathBuf>, name: &str) -> T {
    let bytes = folder.and_then(|folder| std::fs::read(folder.join(name)).ok());
    bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn write<T: Serialize>(folder: Option<&PathBuf>, name: &str, what: &T) {
    if let (Some(folder), Ok(bytes)) = (folder, serde_json::to_vec(what)) {
        let _ = write_atomically(folder, name, &bytes);
    }
}

#[derive(Default)]
struct Wishes {
    list: Vec<Pin>,
    replays: Vec<Item>,
    allowed: bool,
    who: Option<String>,
    changes: u64,
    state: State,
    started: bool,
}

impl Wishes {
    fn songs(&self) -> impl Iterator<Item = &Item> {
        let pinned = self.list.iter().flat_map(|pin| &pin.songs);
        pinned.chain(&self.replays).filter(|song| song.is_song())
    }
}

pub struct Pins {
    folder: Option<PathBuf>,
    wishes: Mutex<Wishes>,
    changed: Condvar,
    writing: Mutex<()>,
}

impl Pins {
    pub fn open() -> Arc<Self> {
        Self::in_folder(eframe::storage_dir(crate::app_id()))
    }

    pub fn in_folder(folder: Option<PathBuf>) -> Arc<Self> {
        let list = read(folder.as_ref(), FILE);
        Arc::new(Self {
            folder,
            wishes: Mutex::new(Wishes { list, ..Wishes::default() }),
            changed: Condvar::new(),
            writing: Mutex::default(),
        })
    }

    fn wishes(&self) -> MutexGuard<'_, Wishes> {
        self.wishes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change<T>(&self, how: impl FnOnce(&mut Wishes) -> T) -> T {
        let mut wishes = self.wishes();
        let outcome = how(&mut wishes);
        wishes.changes += 1;
        self.changed.notify_all();
        outcome
    }

    pub fn save(&self) {
        let _turn = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let list = self.wishes().list.clone();
        write(self.folder.as_ref(), FILE, &list);
    }

    pub fn look_again(&self) {
        self.change(|_| ());
    }

    pub fn wanted(&self) -> Vec<String> {
        let wishes = self.wishes();
        wishes.songs().map(|song| song.video_id.clone()).collect()
    }

    pub fn is_empty(&self) -> bool {
        let wishes = self.wishes();
        wishes.list.is_empty() && wishes.replays.is_empty()
    }

    pub fn has_lists(&self) -> bool {
        !self.wishes().list.is_empty()
    }

    pub fn keep_replays(&self, mut replays: Vec<Item>) -> bool {
        replays.sort_by(|one, other| one.video_id.cmp(&other.video_id));
        let wishes = self.wishes();
        let same = wishes.replays.len() == replays.len()
            && wishes
                .replays
                .iter()
                .zip(&replays)
                .all(|(one, other)| one.video_id == other.video_id);
        drop(wishes);
        if !same {
            self.change(|wishes| wishes.replays = replays);
        }
        !same
    }

    pub fn total(&self, songs: &Songs) -> (usize, usize) {
        let kept = songs.pinned_kept();
        let wishes = self.wishes();
        let ids: HashSet<&str> = wishes.songs().map(|song| song.video_id.as_str()).collect();
        (
            ids.iter().filter(|id| kept.contains(&crate::cache::file_name(id))).count(),
            ids.len(),
        )
    }

    pub fn has(&self, browse_id: &str) -> bool {
        self.wishes().list.iter().any(|pin| pin.list.browse_id == browse_id)
    }

    pub fn get(&self, browse_id: &str) -> Option<Pin> {
        self.wishes().list.iter().find(|pin| pin.list.browse_id == browse_id).cloned()
    }

    pub fn toggle(&self, list: Item, songs: Vec<Item>) -> bool {
        self.change(|wishes| {
            let before = wishes.list.len();
            wishes.list.retain(|pin| pin.list.browse_id != list.browse_id);
            let added = wishes.list.len() == before;
            if added {
                let who = wishes.who.clone().unwrap_or_default();
                wishes.list.push(Pin {
                    list,
                    songs,
                    who,
                    checked: stamp(),
                });
            }
            added
        })
    }

    pub fn renew(&self, browse_id: &str, songs: &[Item]) -> bool {
        let mut wishes = self.wishes();
        let who = wishes.who.clone();
        let Some(pin) = wishes.list.iter_mut().find(|pin| pin.list.browse_id == browse_id) else {
            return false;
        };
        if who.as_deref() != Some(pin.who.as_str()) && !pin.who.is_empty() || songs.is_empty() && browse_id != LIKED {
            return false;
        }
        pin.checked = stamp();
        let same = pin.songs.len() == songs.len() && pin.songs.iter().zip(songs).all(|(one, other)| one.video_id == other.video_id);
        if same {
            return false;
        }
        pin.songs = songs.to_vec();
        wishes.changes += 1;
        self.changed.notify_all();
        true
    }

    pub fn is_stale(&self, browse_id: &str, songs: &[Item]) -> bool {
        fn ends(songs: &[Item]) -> (usize, Option<&str>, Option<&str>) {
            (songs.len(), songs.first().map(Item::key), songs.last().map(Item::key))
        }
        let wishes = self.wishes();
        let pin = wishes.list.iter().find(|pin| pin.list.browse_id == browse_id);
        pin.is_some_and(|pin| wishes.who.as_deref() == Some(pin.who.as_str()) && ends(&pin.songs) != ends(songs))
    }

    pub fn leave_account(&self) {
        self.change(|wishes| wishes.list.retain(|pin| pin.who.is_empty()));
    }

    pub fn allow(&self, allowed: bool, who: Option<String>) {
        let wishes = self.wishes();
        if wishes.allowed != allowed || wishes.who != who {
            drop(wishes);
            self.change(|wishes| (wishes.allowed, wishes.who) = (allowed, who));
        }
    }

    pub fn allowed(&self) -> bool {
        self.wishes().allowed
    }

    pub fn state(&self) -> State {
        self.wishes().state
    }

    fn show(&self, state: State) {
        let before = std::mem::replace(&mut self.wishes().state, state);
        if before != state {
            crate::wake::wake();
        }
    }

    pub fn progress(&self, songs: &Songs) -> HashMap<String, (usize, usize)> {
        let kept = songs.pinned_kept();
        let wishes = self.wishes();
        let count = |pin: &Pin| {
            let ids: HashSet<&str> = pin
                .songs
                .iter()
                .filter(|song| song.is_song())
                .map(|song| song.video_id.as_str())
                .collect();
            let saved = ids.iter().filter(|id| kept.contains(&crate::cache::file_name(id))).count();
            (pin.list.browse_id.clone(), (saved, ids.len()))
        };
        wishes.list.iter().map(count).collect()
    }

    pub fn changes(&self) -> u64 {
        self.wishes().changes
    }

    pub fn start(self: &Arc<Self>, songs: &Option<Arc<Songs>>, yt: &Arc<Client>, disk: &Option<Arc<Store>>, status: Status) {
        let Some(songs) = songs.clone().filter(|_| !self.is_empty()) else {
            return;
        };
        if std::mem::replace(&mut self.wishes().started, true) {
            return;
        }
        let source = YouTube {
            yt: yt.clone(),
            disk: disk.clone(),
        };
        let playing = move || !status.paused() && !status.failed() && status.duration_ms() > 0 && status.buffered() < 1.0;
        let worker = Worker::new(self.clone(), songs, source, Box::new(playing), TEMPO);
        std::thread::spawn(move || worker.run());
    }
}

trait Source {
    fn stream(&self, video_id: &str) -> Result<Stream, Refused>;
    fn bytes(&self, stream: &Stream, from: u64, to: u64) -> Result<Vec<u8>, Refused>;
    fn list(&self, browse_id: &str) -> Result<Option<Vec<Item>>, Refused>;
    fn cover(&self, _: &Item) {}
}

struct YouTube {
    yt: Arc<Client>,
    disk: Option<Arc<Store>>,
}

impl Source for YouTube {
    fn stream(&self, video_id: &str) -> Result<Stream, Refused> {
        meter::this_thread_loads(Kind::Songs);
        self.yt.stream_once(video_id)
    }

    fn bytes(&self, stream: &Stream, from: u64, to: u64) -> Result<Vec<u8>, Refused> {
        meter::this_thread_loads(Kind::Songs);
        self.yt.audio_bytes(stream, from, to)
    }

    fn list(&self, browse_id: &str) -> Result<Option<Vec<Item>>, Refused> {
        meter::this_thread_loads(Kind::Pages);
        let page = self.yt.browse(browse_id, &|_| {}).map_err(|message| ytm::refused(&message))?;
        Ok(Some(page.songs()).filter(|_| !page.cut_short))
    }

    fn cover(&self, song: &Item) {
        meter::this_thread_loads(Kind::Covers);
        let _ = art::fetch(&self.yt.agent, self.disk.as_ref(), &song.thumb, art::FRUGAL_SIZE);
    }
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Saved,
    Passed,
    Stopped,
}

struct Worker<S> {
    pins: Arc<Pins>,
    songs: Arc<Songs>,
    source: S,
    playing: Box<dyn Fn() -> bool + Send + Sync>,
    tempo: Tempo,
    pace: Pace,
    passed: HashSet<String>,
    odd: u32,
    in_a_row: u32,
    row: u32,
    next_at: Instant,
    seen: u64,
    target: Option<Option<Item>>,
}

impl<S: Source> Worker<S> {
    fn new(pins: Arc<Pins>, songs: Arc<Songs>, source: S, playing: Box<dyn Fn() -> bool + Send + Sync>, tempo: Tempo) -> Self {
        Self {
            pace: read(pins.folder.as_ref(), PACE_FILE),
            next_at: Instant::now() + seconds(&tempo.between_songs),
            row: between(&tempo.songs_in_a_row) as u32,
            pins,
            songs,
            source,
            playing,
            tempo,
            passed: HashSet::new(),
            odd: 0,
            in_a_row: 0,
            seen: 0,
            target: None,
        }
    }

    fn run(mut self) {
        loop {
            let wait = self.step();
            self.rest(wait);
        }
    }

    fn rest(&self, longest: Option<Duration>) {
        let wishes = self.pins.wishes();
        let same = |wishes: &mut Wishes| wishes.changes == self.seen;
        let unlocked = &self.pins.changed;
        match longest {
            Some(longest) => drop(unlocked.wait_timeout_while(wishes, longest, same)),
            None => drop(unlocked.wait_while(wishes, same)),
        }
    }

    fn step(&mut self) -> Option<Duration> {
        let (allowed, changes) = {
            let wishes = self.pins.wishes();
            (wishes.allowed, wishes.changes)
        };
        if self.seen != changes {
            self.seen = changes;
            self.passed.clear();
            self.target = None;
        }
        let now = stamp();
        self.pace.tidy(now);
        let stale = self.stale_list(now);
        if self.target.is_none() {
            self.target = Some(self.next_song());
        }
        let song = self.target.clone().flatten();
        if song.is_none() && stale.is_none() {
            self.target = None;
            self.pins.show(State::Done);
            return self
                .pins
                .wishes()
                .list
                .iter()
                .any(|pin| pin.list.browse_id != LIKED)
                .then_some(Duration::from_secs(DAY / 24));
        }
        if !allowed {
            self.pins.show(State::NeedsWifi);
            return None;
        }
        if let Some(held) = self.pace.held_until(now) {
            self.pins.show(held);
            let (State::Refused(until) | State::Tomorrow(until)) = held else {
                return None;
            };
            return Some(Duration::from_secs(until.saturating_sub(now).max(1)));
        }
        let roomy = song
            .as_ref()
            .is_some_and(|song| self.songs.has_room(&song.video_id, likely_bytes(&song.duration)));
        if stale.is_none() && !roomy {
            self.pins.show(State::Full);
            return None;
        }
        self.pins.show(if (self.playing)() { State::SongFirst } else { State::Saving });
        let left = self.next_at.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            return Some(left);
        }
        if (self.playing)() {
            return Some(self.tempo.look_again);
        }
        self.target = None;
        if song.as_ref().is_some_and(|song| self.songs.has(&song.video_id, ytm::FULL_QUALITY)) {
            return Some(Duration::ZERO);
        }
        match (stale, song) {
            (Some(browse_id), _) => self.check(&browse_id),
            (None, Some(song)) => self.save(&song),
            (None, None) => {}
        }
        Some(Duration::ZERO)
    }

    fn stale_list(&self, now: u64) -> Option<String> {
        let wishes = self.pins.wishes();
        let who = wishes.who.as_deref()?;
        let due = |pin: &&Pin| pin.list.browse_id != LIKED && (pin.who.is_empty() || pin.who == who) && now.abs_diff(pin.checked) >= DAY;
        wishes.list.iter().find(due).map(|pin| pin.list.browse_id.clone())
    }

    fn next_song(&self) -> Option<Item> {
        let list = {
            let wishes = self.pins.wishes();
            let songs = wishes.songs();
            let waiting = |song: &&Item| !self.passed.contains(&song.video_id) && !self.pace.missing.contains_key(&song.video_id);
            songs.filter(waiting).cloned().collect::<Vec<_>>()
        };
        list.into_iter().find(|song| !self.songs.has(&song.video_id, ytm::FULL_QUALITY))
    }

    fn check(&mut self, browse_id: &str) {
        let answer = self.source.list(browse_id);
        if answer == Err(Refused::Offline) {
            self.next_at = Instant::now() + Duration::from_secs_f64(self.tempo.after_dropping);
            return;
        }
        self.next_at = Instant::now() + seconds(&self.tempo.between_songs);
        if answer == Err(Refused::SlowDown) {
            return self.stop_for_a_while();
        }
        {
            let mut wishes = self.pins.wishes();
            if let Some(pin) = wishes.list.iter_mut().find(|pin| pin.list.browse_id == browse_id) {
                pin.checked = stamp();
            }
        }
        if let Ok(Some(songs)) = answer
            && self.pins.renew(browse_id, &songs)
        {
            self.songs.pin(self.pins.wanted().iter().map(String::as_str));
        }
        self.pins.save();
    }

    fn save(&mut self, song: &Item) {
        let now = stamp();
        self.pace.asked.push(now);
        write(self.pins.folder.as_ref(), PACE_FILE, &self.pace);
        let outcome = self.download(song);
        let length = seconds_of(&song.duration).unwrap_or(USUAL_SECONDS) as f64;
        let gap = between(&self.tempo.between_songs) + length * between(&self.tempo.share_of_length);
        self.next_at = Instant::now() + Duration::from_secs_f64(gap);
        match outcome {
            Ok(Outcome::Saved) => {
                (self.odd, self.pace.strikes) = (0, 0);
                self.in_a_row += 1;
                if self.in_a_row >= self.row {
                    self.in_a_row = 0;
                    self.row = between(&self.tempo.songs_in_a_row) as u32;
                    self.next_at = Instant::now() + seconds(&self.tempo.breather);
                }
                self.source.cover(song);
                crate::wake::wake();
            }
            Ok(Outcome::Passed) => drop(self.passed.insert(song.video_id.clone())),
            Ok(Outcome::Stopped) => {}
            Err(Refused::Unavailable) => drop(self.pace.missing.insert(song.video_id.clone(), now)),
            Err(Refused::Offline) => {
                self.next_at = Instant::now() + Duration::from_secs_f64(self.tempo.after_dropping);
            }
            Err(Refused::SlowDown) => self.stop_for_a_while(),
            Err(Refused::Odd) => {
                self.passed.insert(song.video_id.clone());
                self.odd += 1;
                if self.odd >= ODD_ANSWERS {
                    self.stop_for_a_while();
                }
            }
        }
        write(self.pins.folder.as_ref(), PACE_FILE, &self.pace);
    }

    fn stop_for_a_while(&mut self) {
        self.odd = 0;
        self.pace.refuse(stamp(), between(&self.tempo.after_refusal));
        write(self.pins.folder.as_ref(), PACE_FILE, &self.pace);
    }

    fn still_wanted(&self, video_id: &str) -> bool {
        let wishes = self.pins.wishes();
        let wanted = || wishes.songs().any(|song| song.video_id == video_id);
        wishes.allowed && (wishes.changes == self.seen || wanted())
    }

    fn download(&self, song: &Item) -> Result<Outcome, Refused> {
        let video_id = &song.video_id;
        let stream = self.source.stream(video_id)?;
        let started = Instant::now();
        let label = Label {
            video_id: video_id.clone(),
            quality: ytm::quality_of(stream.itag),
            opus: stream.opus,
            len: stream.len,
            duration_ms: stream.duration_ms,
            gain: stream.gain,
        };
        let Some(mut saving) = self.songs.save(label) else {
            return Ok(Outcome::Passed);
        };
        let mut at = 0;
        while at < stream.len {
            while (self.playing)() && self.still_wanted(video_id) && started.elapsed() < LINK_LASTS {
                self.pins.show(State::SongFirst);
                std::thread::sleep(self.tempo.look_again);
            }
            if !self.still_wanted(video_id) || started.elapsed() >= LINK_LASTS {
                return Ok(Outcome::Stopped);
            }
            self.pins.show(State::Saving);
            let to = (at + CHUNK_BYTES).min(stream.len);
            let bytes = self.source.bytes(&stream, at, to - 1)?;
            if bytes.len() as u64 != to - at {
                return Err(Refused::Odd);
            }
            match saving.write(at, &bytes) {
                Some(more) => saving = more,
                None => {
                    let whole = self.songs.has(video_id, ytm::FULL_QUALITY);
                    return Ok(if whole { Outcome::Saved } else { Outcome::Passed });
                }
            }
            at = to;
            std::thread::sleep(seconds(&self.tempo.between_chunks));
        }
        Ok(Outcome::Passed)
    }
}

fn seconds_of(duration: &str) -> Option<u64> {
    let mut total = 0;
    for part in duration.split(':') {
        total = total * 60 + part.trim().parse::<u64>().ok()?;
    }
    Some(total).filter(|total| *total > 0)
}

fn likely_bytes(duration: &str) -> u64 {
    seconds_of(duration).unwrap_or(USUAL_SECONDS) * BYTES_A_SECOND
}

fn in_words(seconds: u64) -> String {
    match seconds.div_ceil(60) {
        minutes @ 0..60 => format!("{} min", minutes.max(1)),
        minutes => format!("{} h", minutes.div_ceil(60)),
    }
}

pub fn describe(state: State, (saved, all): (usize, usize), now: u64) -> String {
    let left = |until: u64| in_words(until.saturating_sub(now));
    match state {
        State::Done if saved < all => format!("{saved} of {all} pinned songs saved, the rest aren't available"),
        State::Done => "Every pinned song is saved".to_owned(),
        State::NeedsWifi => format!("{saved} of {all} pinned songs saved, the rest wait for Wi-Fi without Data Saver"),
        State::Full => format!("{saved} of {all} pinned songs saved, no room for more"),
        State::Saving => format!("{saved} of {all} pinned songs saved, more coming slowly"),
        State::SongFirst => format!("{saved} of {all} pinned songs saved, your song loads first"),
        State::Tomorrow(until) => format!("{saved} of {all} pinned songs saved, more in {}", left(until)),
        State::Refused(until) => format!("YouTube asked for a break, so pinned songs wait {}", left(until)),
    }
}

#[cfg(test)]
impl Pins {
    fn save_leaves_replays_out(&self) -> bool {
        self.keep_replays(vec![Item {
            video_id: "r".to_owned(),
            ..Item::default()
        }]);
        self.save();
        Self::in_folder(self.folder.clone()).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

    const SIZE: usize = CHUNK_BYTES as usize + 100;

    fn song(id: &str) -> Item {
        Item {
            video_id: id.to_owned(),
            duration: "0:15".to_owned(),
            ..Item::default()
        }
    }

    fn list(id: &str) -> Item {
        Item {
            browse_id: id.to_owned(),
            ..Item::default()
        }
    }

    #[derive(Default)]
    struct Fake {
        asked: Mutex<Vec<String>>,
        refuse: Mutex<HashMap<String, Refused>>,
        cut_link: AtomicBool,
        fresh_list: Mutex<Option<Vec<Item>>>,
        chunks: AtomicUsize,
    }

    impl Source for Arc<Fake> {
        fn stream(&self, video_id: &str) -> Result<Stream, Refused> {
            self.asked.lock().unwrap().push(video_id.to_owned());
            if let Some(refused) = self.refuse.lock().unwrap().get(video_id) {
                return Err(*refused);
            }
            Ok(Stream {
                url: String::new(),
                itag: 251,
                len: SIZE as u64,
                usual_len: SIZE as u64,
                duration_ms: 15_000,
                opus: true,
                gain: 1.0,
                visitor: String::new(),
                fallback: None,
            })
        }

        fn bytes(&self, _: &Stream, from: u64, to: u64) -> Result<Vec<u8>, Refused> {
            self.chunks.fetch_add(1, SeqCst);
            if self.cut_link.load(SeqCst) {
                return Err(Refused::SlowDown);
            }
            Ok(vec![7; (to - from + 1) as usize])
        }

        fn list(&self, _: &str) -> Result<Option<Vec<Item>>, Refused> {
            Ok(self.fresh_list.lock().unwrap().clone())
        }
    }

    const QUICK: Tempo = Tempo {
        between_songs: 0.0..0.0,
        share_of_length: 0.0..0.0,
        between_chunks: 0.0..0.0,
        songs_in_a_row: 100.0..100.0,
        breather: 0.0..0.0,
        after_refusal: 1800.0..3600.0,
        after_dropping: 300.0,
        look_again: Duration::from_millis(1),
    };

    fn worker(name: &str, limit: u64, ids: &[&str]) -> (Worker<Arc<Fake>>, Arc<Fake>, Arc<AtomicBool>) {
        let folder = crate::songs::folder_for_tests(name);
        let pins = Pins::in_folder(Some(folder.clone()));
        let songs = Arc::new(Songs::in_folder(folder.join("songs"), limit));
        pins.toggle(list("VL1"), ids.iter().map(|id| song(id)).collect());
        pins.allow(true, Some(String::new()));
        songs.pin(pins.wanted().iter().map(String::as_str));
        let (fake, busy) = (Arc::new(Fake::default()), Arc::new(AtomicBool::new(false)));
        let playing = busy.clone();
        let worker = Worker::new(pins, songs, fake.clone(), Box::new(move || playing.load(SeqCst)), QUICK);
        (worker, fake, busy)
    }

    #[test]
    fn songs_are_asked_for_one_at_a_time_in_order_and_only_while_allowed() {
        let (mut worker, fake, _) = worker("pin-order", 100_000_000, &["a", "b", "a", "c"]);
        worker.pins.allow(false, Some(String::new()));
        assert_eq!((worker.step(), worker.pins.state()), (None, State::NeedsWifi));
        assert!(fake.asked.lock().unwrap().is_empty());
        worker.pins.allow(true, Some(String::new()));
        worker.step();
        assert_eq!(*fake.asked.lock().unwrap(), ["a"]);
        worker.step();
        worker.step();
        worker.step();
        assert_eq!(*fake.asked.lock().unwrap(), ["a", "b", "c"]);
        assert_eq!(worker.pins.state(), State::Done);
        assert!(worker.songs.has("c", ytm::FULL_QUALITY));
        assert_eq!(worker.pace.asked.len(), 3);
    }

    #[test]
    fn the_song_that_is_playing_loads_first() {
        let (mut worker, fake, busy) = worker("pin-busy", 100_000_000, &["a"]);
        busy.store(true, SeqCst);
        assert_eq!(worker.step(), Some(QUICK.look_again));
        assert_eq!(worker.pins.state(), State::SongFirst);
        assert!(fake.asked.lock().unwrap().is_empty());
        std::thread::scope(|scope| {
            let download = scope.spawn(|| worker.download(&song("a")));
            std::thread::sleep(Duration::from_millis(60));
            assert_eq!(fake.chunks.load(SeqCst), 0);
            busy.store(false, SeqCst);
            assert_eq!(download.join().unwrap(), Ok(Outcome::Saved));
        });
    }

    #[test]
    fn a_song_you_listened_to_while_it_waited_is_not_asked_for_again() {
        let (mut worker, fake, busy) = worker("pin-heard", 100_000_000, &["a"]);
        busy.store(true, SeqCst);
        worker.step();
        busy.store(false, SeqCst);
        assert_eq!(worker.download(&song("a")), Ok(Outcome::Saved));
        fake.asked.lock().unwrap().clear();
        assert_eq!(worker.step(), Some(Duration::ZERO));
        worker.step();
        assert_eq!(worker.pins.state(), State::Done);
        assert!(fake.asked.lock().unwrap().is_empty());
        assert!(worker.pace.asked.is_empty());
    }

    #[test]
    fn a_refusal_stops_everything_for_longer_each_time_and_survives_a_restart() {
        let (mut worker, fake, _) = worker("pin-refused", 100_000_000, &["a", "b"]);
        fake.cut_link.store(true, SeqCst);
        worker.step();
        let State::Refused(until) = worker.pace.held_until(stamp()).unwrap() else {
            panic!()
        };
        assert!((1790..=3600).contains(&(until - stamp())));
        for _ in 0..5 {
            assert!(worker.step().unwrap() > Duration::from_secs(1700));
        }
        assert_eq!(fake.asked.lock().unwrap().len(), 1);
        let reopened: Pace = read(worker.pins.folder.as_ref(), PACE_FILE);
        assert_eq!(reopened, worker.pace);
        worker.pace.refuse(1000, 1800.0);
        assert_eq!(worker.pace.rest_until, 1000 + 3600);
        for _ in 0..10 {
            worker.pace.refuse(1000, 3600.0);
        }
        assert_eq!(worker.pace.rest_until, 1000 + LONGEST_REST);
    }

    #[test]
    fn odd_answers_in_a_row_count_as_a_refusal_and_missing_songs_do_not() {
        let (mut worker, fake, _) = worker("pin-odd", 100_000_000, &["gone", "x", "y", "z", "last"]);
        *fake.refuse.lock().unwrap() = [
            ("gone", Refused::Unavailable),
            ("x", Refused::Odd),
            ("y", Refused::Odd),
            ("z", Refused::Odd),
        ]
        .map(|(id, refused)| (id.to_owned(), refused))
        .into();
        worker.step();
        assert!(worker.pace.missing.contains_key("gone") && worker.pace.held_until(stamp()).is_none());
        for _ in 0..4 {
            worker.step();
        }
        assert!(matches!(worker.pace.held_until(stamp()), Some(State::Refused(_))));
        assert_eq!(*fake.asked.lock().unwrap(), ["gone", "x", "y", "z"]);
    }

    #[test]
    fn a_day_has_a_limit_and_frees_up_one_song_at_a_time() {
        let (mut worker, fake, _) = worker("pin-day", 100_000_000, &["a"]);
        let now = stamp();
        worker.pace.asked = (0..SONGS_A_DAY as u64).map(|at| now - 1000 - at).collect();
        assert!(worker.step().unwrap() > Duration::from_secs(DAY - 2000));
        assert!(matches!(worker.pins.state(), State::Tomorrow(_)) && fake.asked.lock().unwrap().is_empty());
        worker.pace.asked[SONGS_A_DAY - 1] = now - DAY - 1;
        worker.step();
        assert_eq!(fake.asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_full_shelf_and_an_unpinned_song_ask_for_nothing() {
        let (mut worker, fake, _) = worker("pin-full", 100_000, &["a"]);
        assert_eq!((worker.step(), worker.pins.state()), (None, State::Full));
        worker.pins.toggle(list("VL1"), Vec::new());
        assert_eq!((worker.step(), worker.pins.state()), (None, State::Done));
        assert!(fake.asked.lock().unwrap().is_empty());
        assert_eq!(worker.download(&song("a")), Ok(Outcome::Passed));
    }

    #[test]
    fn a_pinned_list_is_looked_at_once_a_day_and_an_empty_answer_changes_nothing() {
        let (mut worker, fake, _) = worker("pin-list", 100_000_000, &["a"]);
        assert_eq!(worker.stale_list(stamp()), None);
        let stale = |worker: &Worker<Arc<Fake>>| worker.pins.wishes().list[0].checked = stamp() - DAY - 1;
        stale(&worker);
        *fake.fresh_list.lock().unwrap() = Some(Vec::new());
        worker.step();
        assert_eq!((worker.stale_list(stamp()), worker.pins.wanted()), (None, vec!["a".to_owned()]));
        stale(&worker);
        *fake.fresh_list.lock().unwrap() = Some(vec![song("b"), song("a")]);
        worker.step();
        assert_eq!(worker.pins.wanted(), ["b", "a"]);
        let reopened = Pins::in_folder(worker.pins.folder.clone());
        assert_eq!(reopened.wanted(), ["b", "a"]);
    }

    #[test]
    fn signing_out_drops_that_accounts_pins_and_another_account_never_changes_them() {
        let pins = Pins::in_folder(None);
        pins.allow(true, Some(String::new()));
        pins.toggle(list("VLopen"), vec![song("o")]);
        pins.allow(true, Some("me".to_owned()));
        assert!(pins.toggle(list(LIKED), vec![song("a"), song("b")]));
        assert!(pins.is_stale(LIKED, &[song("a")]) && !pins.is_stale(LIKED, &[song("a"), song("b")]));
        pins.allow(true, Some("other".to_owned()));
        assert!(!pins.is_stale(LIKED, &[]) && !pins.renew(LIKED, &[song("z")]));
        pins.leave_account();
        assert_eq!(pins.wanted(), ["o"]);
        assert!(!pins.toggle(list("VLopen"), Vec::new()) && pins.is_empty());
    }

    #[test]
    fn the_pace_stays_inside_its_limits() {
        for _ in 0..200 {
            assert!((12.0..30.0).contains(&between(&TEMPO.between_songs)));
            assert!((8..=12).contains(&(between(&TEMPO.songs_in_a_row) as u32)));
            assert!((120.0..300.0).contains(&between(&TEMPO.breather)));
        }
        assert_eq!(
            (seconds_of("3:45"), seconds_of("1:02:03"), seconds_of(""), seconds_of("live")),
            (Some(225), Some(3723), None, None)
        );
        assert_eq!(
            describe(State::Tomorrow(1000 + 5 * 3600), (50, 210), 1000),
            "50 of 210 pinned songs saved, more in 5 h"
        );
        assert_eq!(in_words(1700), "29 min");
    }

    #[test]
    fn replays_come_after_pins_share_their_queue_and_leave_when_they_change() {
        let (mut worker, fake, _) = worker("pin-replays", 100_000_000, &["a"]);
        assert!(worker.pins.keep_replays(vec![song("z"), song("a"), song("r")]));
        assert!(!worker.pins.keep_replays(vec![song("r"), song("z"), song("a")]));
        for _ in 0..4 {
            worker.step();
        }
        assert_eq!(*fake.asked.lock().unwrap(), ["a", "r", "z"]);
        assert_eq!(worker.pace.asked.len(), 3);
        worker.songs.pin(worker.pins.wanted().iter().map(String::as_str));
        worker.songs.set_limit(100);
        assert_eq!(worker.pins.total(&worker.songs).1, 3);
        worker.pins.toggle(list("VL1"), Vec::new());
        assert!(!worker.pins.has_lists() && !worker.pins.is_empty());
        assert!(worker.pins.keep_replays(Vec::new()) && worker.pins.is_empty());
        assert!(worker.pins.save_leaves_replays_out());
    }

    #[test]
    fn a_damaged_pin_file_reads_as_no_pins() {
        let folder = crate::songs::folder_for_tests("pins-damaged");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(FILE), b"[{\"songs\":[{").unwrap();
        assert!(Pins::in_folder(Some(folder.clone())).is_empty());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
