use crate::cache::{stamp, today, write_atomically};
use crate::ytm::Item;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub const REPLAYS_KEPT: usize = 25;
const FILE: &str = "diary.json";
const SONGS_KEPT: usize = 3_000;
const DAYS_KEPT: usize = 400;
const DAY: u64 = 24 * 3600;
const COUNTS_AFTER_MS: u64 = 30_000;
const LONGEST_STEP: Duration = Duration::from_secs(45);
const WRITE_EVERY: Duration = Duration::from_secs(300);
const LEAST_REPLAYS: u32 = 2;
const HALF_FORGOTTEN_AFTER_DAYS: f64 = 60.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Played {
    pub song: Item,
    pub times: u32,
    pub ms: u64,
    pub last: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Pages {
    since: u64,
    ms: u64,
    plays: u64,
    songs: BTreeMap<String, Played>,
    days: BTreeMap<u64, u64>,
}

struct Now {
    video_id: String,
    number: u64,
    heard_ms: u64,
    furthest_ms: u64,
    counted: bool,
    seen: Instant,
    playing: bool,
}

pub struct Diary {
    file: Option<PathBuf>,
    pages: Pages,
    now: Option<Now>,
    changed: bool,
    written: Option<Instant>,
    counts: u64,
    best: RefCell<Option<(u64, Rc<Best>)>>,
}

pub struct Best {
    pub songs: Vec<Item>,
    pub times: Vec<u32>,
    pub artists: Vec<Artist>,
}

#[derive(Clone, Copy)]
pub struct Hearing<'a> {
    pub song: Option<&'a Item>,
    pub number: u64,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Artist {
    pub name: String,
    pub browse_id: String,
    pub ms: u64,
    pub times: u32,
}

fn artists_of(song: &Item) -> Vec<(String, String)> {
    if song.artists.is_empty() {
        vec![(song.credit().to_owned(), song.artist_id.clone())]
    } else {
        song.artists.clone()
    }
}

impl Diary {
    pub fn open() -> Self {
        Self::at(crate::keep::folder(crate::app_id()).map(|folder| folder.join(FILE)))
    }

    pub fn at(file: Option<PathBuf>) -> Self {
        let read = |file: &Path| serde_json::from_slice(&std::fs::read(file).ok()?).ok();
        Self {
            pages: file.as_deref().and_then(read).unwrap_or_default(),
            file,
            now: None,
            changed: false,
            written: Some(Instant::now()),
            counts: 1,
            best: RefCell::default(),
        }
    }

    pub fn hear(&mut self, hearing: Hearing, at: Instant) {
        let Some(song) = hearing.song.filter(|song| song.is_song()) else {
            self.now = None;
            return;
        };
        let restarted = |now: &Now| {
            let nearly_over = hearing.duration_ms > 0 && now.furthest_ms * 10 >= hearing.duration_ms * 8;
            nearly_over && hearing.position_ms * 4 < now.furthest_ms
        };
        let same = |now: &Now| now.video_id == song.video_id && now.number == hearing.number;
        let passed = match &self.now {
            Some(now) if now.playing && now.video_id == song.video_id => at.saturating_duration_since(now.seen).min(LONGEST_STEP),
            _ => Duration::ZERO,
        };
        if !self.now.as_ref().is_some_and(|now| same(now) && !restarted(now)) {
            self.now = Some(Now {
                video_id: song.video_id.clone(),
                number: hearing.number,
                heard_ms: 0,
                furthest_ms: 0,
                counted: false,
                seen: at,
                playing: hearing.playing,
            });
        }
        let Some(now) = &mut self.now else { return };
        let ms = passed.as_millis() as u64;
        (now.seen, now.playing) = (at, hearing.playing);
        now.furthest_ms = now.furthest_ms.max(hearing.position_ms);
        now.heard_ms += ms;
        let enough = match hearing.duration_ms {
            0 => COUNTS_AFTER_MS,
            length => COUNTS_AFTER_MS.min(length / 2),
        };
        let counts = !now.counted && now.heard_ms >= enough.max(1);
        now.counted |= counts;
        if ms > 0 || counts {
            self.note(song, ms, counts);
        }
    }

    fn note(&mut self, song: &Item, ms: u64, counts: bool) {
        let today = today();
        let pages = &mut self.pages;
        if pages.since == 0 {
            pages.since = stamp();
        }
        pages.ms += ms;
        *pages.days.entry(today).or_default() += ms;
        while pages.days.len() > DAYS_KEPT {
            pages.days.pop_first();
        }
        let played = pages.songs.entry(song.video_id.clone()).or_default();
        if played.song != *song {
            played.song = song.clone();
        }
        played.ms += ms;
        played.last = stamp();
        if counts {
            played.times += 1;
            pages.plays += 1;
            self.counts += 1;
            self.forget_the_least();
        }
        self.changed = true;
    }

    fn forget_the_least(&mut self) {
        let songs = &mut self.pages.songs;
        if songs.len() <= SONGS_KEPT {
            return;
        }
        let mut order: Vec<(u32, u64, String)> = songs.iter().map(|(id, played)| (played.times, played.last, id.clone())).collect();
        order.sort_unstable();
        for (_, _, id) in order.into_iter().take(songs.len() - SONGS_KEPT * 9 / 10) {
            songs.remove(&id);
        }
    }

    pub fn counts(&self) -> u64 {
        self.counts
    }

    pub fn replays(&self, disliked: &[String]) -> Vec<Item> {
        let now = stamp();
        let score = |played: &Played| {
            let days = now.saturating_sub(played.last) as f64 / DAY as f64;
            f64::from(played.times) * 0.5_f64.powf(days / HALF_FORGOTTEN_AFTER_DAYS)
        };
        let often = |played: &&Played| played.times >= LEAST_REPLAYS && !disliked.contains(&played.song.video_id);
        let mut songs: Vec<(f64, &Item)> = self
            .pages
            .songs
            .values()
            .filter(often)
            .map(|played| (score(played), &played.song))
            .collect();
        songs.sort_by(|one, other| other.0.total_cmp(&one.0).then_with(|| one.1.video_id.cmp(&other.1.video_id)));
        songs.into_iter().take(REPLAYS_KEPT).map(|(_, song)| song.clone()).collect()
    }

    pub fn best(&self, songs: usize, artists: usize) -> Rc<Best> {
        let mut known = self.best.borrow_mut();
        if let Some((counts, best)) = &*known
            && *counts == self.counts
        {
            return best.clone();
        }
        let top = self.top_songs(songs);
        let best = Rc::new(Best {
            songs: top.iter().map(|played| played.song.clone()).collect(),
            times: top.iter().map(|played| played.times).collect(),
            artists: self.top_artists(artists),
        });
        *known = Some((self.counts, best.clone()));
        best
    }

    fn top_songs(&self, most: usize) -> Vec<&Played> {
        let mut songs: Vec<&Played> = self.pages.songs.values().filter(|played| played.times > 0).collect();
        songs.sort_by(|one, other| (other.times, other.ms, &other.song.video_id).cmp(&(one.times, one.ms, &one.song.video_id)));
        songs.truncate(most);
        songs
    }

    fn top_artists(&self, most: usize) -> Vec<Artist> {
        let mut found: BTreeMap<String, Artist> = BTreeMap::new();
        for played in self.pages.songs.values() {
            for (name, browse_id) in artists_of(&played.song).into_iter().filter(|(name, _)| !name.is_empty()) {
                let artist = found.entry(name.to_lowercase()).or_insert_with(|| Artist {
                    name,
                    browse_id: browse_id.clone(),
                    ms: 0,
                    times: 0,
                });
                artist.ms += played.ms;
                artist.times += played.times;
                if artist.browse_id.is_empty() {
                    artist.browse_id = browse_id;
                }
            }
        }
        let mut artists: Vec<Artist> = found.into_values().filter(|artist| artist.times > 0).collect();
        artists.sort_by(|one, other| (other.ms, &one.name).cmp(&(one.ms, &other.name)));
        artists.truncate(most);
        artists
    }

    pub fn listened_ms(&self) -> u64 {
        self.pages.ms
    }

    pub fn plays(&self) -> u64 {
        self.pages.plays
    }

    pub fn songs(&self) -> usize {
        self.pages.songs.values().filter(|played| played.times > 0).count()
    }

    pub fn since(&self) -> u64 {
        self.pages.since
    }

    pub fn last_days(&self, count: u64) -> Vec<u64> {
        let today = today();
        (0..count)
            .rev()
            .map(|back| self.pages.days.get(&(today - back.min(today))).copied().unwrap_or(0))
            .collect()
    }

    pub fn clear(&mut self) {
        self.pages = Pages::default();
        self.now = None;
        self.changed = true;
        self.counts += 1;
        self.written = None;
    }

    pub fn page_to_write(&mut self, closing: bool) -> Option<impl FnOnce() + Send + 'static> {
        let lately = self.written.is_some_and(|at| at.elapsed() < WRITE_EVERY);
        if !self.changed || !closing && lately {
            return None;
        }
        let file = self.file.clone()?;
        let bytes = serde_json::to_vec(&self.pages).ok()?;
        (self.changed, self.written) = (false, Some(Instant::now()));
        Some(move || {
            if let Some(folder) = file.parent() {
                let _ = write_atomically(folder, FILE, &bytes);
            }
        })
    }
}

#[cfg(test)]
pub fn song_for_tests(id: &str, artist: &str) -> Item {
    Item {
        title: id.to_uppercase(),
        subtitle: artist.to_owned(),
        video_id: id.to_owned(),
        ..Item::default()
    }
}

#[cfg(any(test, feature = "demo"))]
impl Diary {
    pub fn play_for_tests(&mut self, song: &Item, times: u32) {
        for _ in 0..times {
            self.note(song, 60_000, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Radio {
        diary: Diary,
        at: Instant,
        number: u64,
    }

    impl Radio {
        fn new() -> Self {
            Self {
                diary: Diary::at(None),
                at: Instant::now(),
                number: 0,
            }
        }

        fn play(&mut self, song: &Item, from: u64, to: u64, length: u64) {
            for second in from..=to {
                let hearing = Hearing {
                    song: Some(song),
                    number: self.number,
                    playing: true,
                    position_ms: second * 1000,
                    duration_ms: length * 1000,
                };
                self.diary.hear(hearing, self.at);
                if second < to {
                    self.at += Duration::from_secs(1);
                }
            }
        }

        fn song(&mut self, song: &Item, seconds: u64) {
            self.number += 1;
            self.play(song, 0, seconds, 200);
        }
    }

    fn times(diary: &Diary, id: &str) -> u32 {
        diary.pages.songs.get(id).map_or(0, |played| played.times)
    }

    #[test]
    fn a_play_counts_once_after_half_a_minute_and_a_skip_does_not() {
        let mut radio = Radio::new();
        let (a, b) = (song_for_tests("a", "One"), song_for_tests("b", "Two"));
        radio.song(&a, 29);
        assert_eq!((times(&radio.diary, "a"), radio.diary.plays()), (0, 0));
        radio.song(&b, 180);
        assert_eq!((times(&radio.diary, "b"), radio.diary.plays()), (1, 1));
        assert_eq!(radio.diary.listened_ms(), 209_000);
        radio.number += 1;
        radio.play(&a, 0, 11, 20);
        assert_eq!(times(&radio.diary, "a"), 1);
    }

    #[test]
    fn a_song_on_repeat_counts_every_time_round_but_a_seek_back_does_not() {
        let mut radio = Radio::new();
        let a = song_for_tests("a", "One");
        radio.number = 1;
        radio.play(&a, 0, 199, 200);
        radio.play(&a, 0, 199, 200);
        assert_eq!(times(&radio.diary, "a"), 2);
        radio.number = 2;
        radio.play(&a, 0, 100, 200);
        radio.play(&a, 5, 100, 200);
        assert_eq!(times(&radio.diary, "a"), 3);
    }

    #[test]
    fn pauses_and_a_sleeping_computer_are_not_listening() {
        let mut diary = Diary::at(None);
        let a = song_for_tests("a", "One");
        let start = Instant::now();
        let mut hear = |seconds: u64, playing: bool| {
            let hearing = Hearing {
                song: Some(&a),
                number: 1,
                playing,
                position_ms: 1000,
                duration_ms: 200_000,
            };
            diary.hear(hearing, start + Duration::from_secs(seconds));
        };
        hear(0, true);
        hear(10, false);
        hear(500, true);
        hear(505, true);
        hear(90_000, true);
        assert_eq!(diary.listened_ms(), 15_000 + LONGEST_STEP.as_millis() as u64);
    }

    #[test]
    fn replays_are_the_songs_played_most_with_old_and_disliked_ones_left_behind() {
        let mut diary = Diary::at(None);
        for number in 0..40_u32 {
            let song = song_for_tests(&format!("s{number:02}"), "One");
            for _ in 0..=number {
                diary.note(&song, 1000, true);
            }
        }
        diary.pages.songs.get_mut("s39").unwrap().last = stamp() - 400 * DAY;
        let replays = diary.replays(&["s38".to_owned()]);
        let ids: Vec<&str> = replays.iter().map(|song| song.video_id.as_str()).collect();
        assert_eq!((ids.len(), ids[0], ids[24]), (REPLAYS_KEPT, "s37", "s13"));
        assert!(!ids.contains(&"s39") && !ids.contains(&"s38"));
        let mut few = Diary::at(None);
        few.note(&song_for_tests("once", "One"), 1000, true);
        assert!(few.replays(&[]).is_empty());
    }

    #[test]
    fn tops_are_sorted_and_artists_gather_their_songs() {
        let mut diary = Diary::at(None);
        for (id, artist, plays) in [("a", "One", 3), ("b", "Two", 5), ("c", "one", 4)] {
            for _ in 0..plays {
                diary.note(&song_for_tests(id, artist), 60_000, true);
            }
        }
        let songs: Vec<&str> = diary.top_songs(2).iter().map(|played| played.song.video_id.as_str()).collect();
        assert_eq!(songs, ["b", "c"]);
        let artists = diary.top_artists(5);
        assert_eq!((artists.len(), artists[0].times, artists[0].ms), (2, 7, 420_000));
        assert_eq!((diary.songs(), diary.last_days(3)), (3, vec![0, 0, 720_000]));
    }

    #[test]
    fn it_is_written_when_closing_read_back_and_kept_small() {
        let folder = crate::songs::folder_for_tests("diary");
        let file = Some(folder.join(FILE));
        let mut diary = Diary::at(file.clone());
        assert!(diary.page_to_write(true).is_none());
        for number in 0..SONGS_KEPT + 5 {
            diary.note(&song_for_tests(&format!("s{number}"), "One"), 1, true);
        }
        assert!(diary.pages.songs.len() <= SONGS_KEPT);
        assert!(diary.page_to_write(false).is_none());
        diary.page_to_write(true).unwrap()();
        assert!(Diary::at(file.clone()).pages == diary.pages);
        diary.clear();
        diary.page_to_write(false).unwrap()();
        assert_eq!(Diary::at(file.clone()).songs(), 0);
        std::fs::write(file.as_ref().unwrap(), b"{\"ms\":").unwrap();
        assert_eq!(Diary::at(file).listened_ms(), 0);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
