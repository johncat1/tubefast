use crate::heard::Word;
use crate::ytm::{self, Item, Lyrics, PAUSE};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::HashSet;

const SAME_LENGTH: f64 = 4.0;
const FARTHEST_SPEED: std::ops::Range<f64> = 0.6..1.7;
const FEWEST_LINES: usize = 4;
const LRCLIB_SOURCE: &str = "Source: lrclib.net";
const CAPTIONS_SOURCE: &str = "Source: YouTube captions";
const AUTO_CAPTIONS_SOURCE: &str = "Source: YouTube automatic captions, so some words may be wrong";
const VERY_SAME_LENGTH: f64 = 2.0;
const TELLING_TITLE: usize = 8;
const OTHER_EDIT_COSTS: f64 = 1.5;
const MOST_SONGS: usize = 12;
const MOST_ALIKE: usize = 4;
const CHANGED: [&str; 34] = [
    "slowed",
    "sped",
    "spedup",
    "speed",
    "nightcore",
    "daycore",
    "reverb",
    "reverbed",
    "remix",
    "remixed",
    "mix",
    "mashup",
    "mash",
    "edit",
    "edits",
    "loop",
    "looped",
    "overlapped",
    "432hz",
    "433hz",
    "440hz",
    "8d",
    "boosted",
    "pitched",
    "bootleg",
    "flip",
    "transition",
    "transitions",
    "extended",
    "reversed",
    "muffled",
    "version",
    "ver",
    "part",
];
const CHANGED_PHRASES: [&str; 9] = [" x ", " × ", " vs ", " vs. ", " but it", " without ", "抖音", "dj版", "project)"];
const CUTS: [&str; 14] = [
    "part",
    "parts",
    "loop",
    "looped",
    "half",
    "only",
    "till",
    "until",
    "cut",
    "short",
    "hour",
    "hours",
    "extended",
    "overlapped",
];
const EDITS: [&str; 8] = [
    "slowed",
    "sped up",
    "speed up",
    "spedup",
    "nightcore",
    "daycore",
    "reverb",
    "super slowed",
];
const TAGS: [&str; 20] = [
    "slowed",
    "reverb",
    "reverbed",
    "sped",
    "spedup",
    "nightcore",
    "daycore",
    "boosted",
    "remix",
    "remixed",
    "mashup",
    "lyrics",
    "lyric",
    "official",
    "visualizer",
    "visualiser",
    "8d",
    "hd",
    "hq",
    "4k",
];
const TAG_COMPANY: [&str; 22] = [
    "speed", "up", "super", "ultra", "version", "+", "&", "and", "bass", "audio", "video", "music", "extended", "edit", "tiktok", "full",
    "extreme", "best", "x", "with", "-", "hour",
];
const PIPES: [&str; 4] = [" | ", " // ", " • ", " ｜ "];
const JOINTS: [&str; 11] = [
    " x ",
    " × ",
    " vs. ",
    " vs ",
    " but it's ",
    " but it’s ",
    " but it transitions to ",
    "＋",
    " / ",
    " + ",
    " & ",
];
const SURE_JOINTS: usize = 8;
const DASHES: [&str; 4] = [" - ", " – ", " — ", " ~ "];

pub fn plain(title: &str) -> String {
    let small = "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘǫʀꜱᴛᴜᴠᴡxʏᴢ";
    let letter = |letter: char| {
        let code = u32::from(letter);
        let latin = |at: u32| char::from(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"[at as usize % 52]);
        match code {
            0x1D400..=0x1D6A3 => latin(code - 0x1D400),
            0x1D7CE..=0x1D7FF => char::from(b'0' + ((code - 0x1D7CE) % 10) as u8),
            0xFF01..=0xFF5E if letter != '＋' => char::from_u32(code - 0xFEE0).unwrap_or(letter),
            0x24D0..=0x24E9 => char::from(b'a' + (code - 0x24D0) as u8),
            0x24B6..=0x24CF => char::from(b'A' + (code - 0x24B6) as u8),
            0xFE5D => '(',
            0xFE5E => ')',
            _ => small
                .chars()
                .position(|one| one == letter)
                .filter(|_| !letter.is_ascii())
                .map_or(letter, |at| char::from(b'a' + at as u8)),
        }
    };
    let title: String = title.chars().map(letter).collect();
    let words: Vec<&str> = title.split(' ').collect();
    let mut joined: Vec<String> = Vec::with_capacity(words.len());
    let mut at = 0;
    while at < words.len() {
        let single = |word: &&str| word.chars().count() == 1 && word.chars().all(char::is_alphabetic);
        let run = words[at..].iter().take_while(|word| single(word)).count();
        if run >= 4 {
            joined.push(words[at..at + run].concat());
            at += run;
        } else {
            joined.push(words[at].to_owned());
            at += 1;
        }
    }
    let title = joined.join(" ");
    let letters: Vec<char> = title
        .chars()
        .filter(|letter| !matches!(letter, 'ﾉ' | '꒰' | '꒱' | '★' | '☆'))
        .collect();
    let mut spaced = String::with_capacity(title.len() + 2);
    for (at, letter) in letters.iter().enumerate() {
        let closes = at > 0 && matches!(letters[at - 1], ')' | ']' | ' ');
        let opens = letters.get(at + 1) == Some(&' ');
        if *letter == '-' && (closes || opens) {
            spaced.push_str(" - ");
        } else {
            spaced.push(*letter);
        }
    }
    spaced.split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn altered(title: &str) -> bool {
    let lower = plain(title).to_lowercase();
    CHANGED_PHRASES.iter().any(|phrase| lower.contains(phrase))
        || lower
            .split(|letter: char| !letter.is_alphanumeric())
            .any(|word| CHANGED.contains(&word))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Direction {
    Slower,
    Faster,
}

fn direction(title: &str) -> Option<Direction> {
    let lower = title.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    if says(&["slow", "daycore"]) {
        Some(Direction::Slower)
    } else if says(&["sped", "speed up", "nightcore"]) {
        Some(Direction::Faster)
    } else {
        None
    }
}

fn cut(title: &str) -> bool {
    let lower = title.to_lowercase();
    lower
        .split(|letter: char| !letter.is_alphanumeric())
        .any(|word| CUTS.contains(&word))
}

fn words_of(lyrics: &Lyrics) -> String {
    lyrics.lines.iter().map(|(_, line)| fold(line)).collect()
}

pub fn same_timing(one: &Lyrics, other: &Lyrics) -> bool {
    let starts = |lyrics: &Lyrics| -> Vec<(String, u64)> {
        let sung = lyrics.lines.iter().filter(|(_, line)| line != PAUSE);
        sung.map(|(start, line)| (fold(line), *start)).collect()
    };
    let (one, other) = (starts(one), starts(other));
    let alike = one
        .iter()
        .filter(|(line, start)| other.iter().any(|(same, at)| same == line && at.abs_diff(*start) <= 900))
        .count();
    alike >= FEWEST_LINES && alike * 2 > one.len()
}

pub fn fold(text: &str) -> String {
    let plain = |letter: char| match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ğ' => 'g',
        'ì'..='ï' | 'ī' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ř' => 'r',
        'ś' | 'š' | 'ş' => 's',
        'ù'..='ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    };
    let letters = text.chars().flat_map(char::to_lowercase).filter(|letter| letter.is_alphanumeric());
    letters.map(plain).collect()
}

fn without_brackets(title: &str) -> String {
    let (mut kept, mut depth) = (String::new(), 0_usize);
    for letter in title.chars() {
        match letter {
            '(' | '[' | '【' | '{' => depth += 1,
            ')' | ']' | '】' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => kept.push(letter),
            _ => {}
        }
    }
    let kept = if kept.trim().is_empty() { title } else { &kept };
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn edited(title: &str) -> bool {
    let lower = title.to_lowercase();
    EDITS.iter().any(|edit| lower.contains(edit))
}

fn is_tag(word: &str) -> bool {
    TAGS.contains(&word)
}

fn tag_word(word: &str) -> String {
    word.to_lowercase()
        .trim_matches(|letter: char| !letter.is_alphanumeric() && !"+&-".contains(letter))
        .to_owned()
}

fn without_tags(title: &str) -> String {
    let words: Vec<&str> = title.split(' ').collect();
    let folded: Vec<String> = words.iter().map(|word| tag_word(word)).collect();
    let extra = |word: &String| word.is_empty() || is_tag(word) || TAG_COMPANY.contains(&word.as_str());
    let last = folded.iter().rposition(|word| !extra(word)).map_or(0, |last| last + 1);
    let end = if folded[last..].iter().any(|word| is_tag(word)) {
        last
    } else {
        words.len()
    };
    let begin = match folded.first().map(String::as_str) {
        Some("nightcore" | "daycore" | "slowed" | "8d") => folded.iter().position(|word| !extra(word)).unwrap_or(0),
        _ => 0,
    };
    if begin < end {
        words[begin..end].join(" ")
    } else {
        title.to_owned()
    }
}

fn core(title: &str) -> String {
    let (clean, _) = ytm::clean_title(title);
    let clean = without_brackets(&clean);
    let first = PIPES
        .iter()
        .filter_map(|pipe| clean.split_once(pipe))
        .map(|(first, _)| first)
        .min_by_key(|first| first.len());
    let core = without_tags(first.filter(|first| !first.trim().is_empty()).unwrap_or(&clean));
    core.trim_matches([' ', '-', '–', '—', '"', '“', '”']).to_owned()
}

fn parts_of(title: &str) -> Vec<String> {
    let lower = title.to_lowercase();
    let core = core(title);
    let song = DASHES
        .iter()
        .find_map(|dash| core.split_once(dash))
        .map_or(core.as_str(), |(_, song)| song);
    let whole = if lower.contains("mashup") { core.as_str() } else { song };
    let joints = if lower.contains("mashup") {
        &JOINTS[..]
    } else {
        &JOINTS[..=SURE_JOINTS]
    };
    let mut parts = vec![whole.to_owned()];
    for joint in joints {
        let split = |part: String| {
            let lower = part.to_lowercase();
            let mut pieces = Vec::new();
            let mut from = 0;
            if lower.len() == part.len() {
                for (at, _) in lower.match_indices(joint) {
                    if at >= from {
                        pieces.push(part[from..at].to_owned());
                        from = at + joint.len();
                    }
                }
            }
            pieces.push(part[from..].to_owned());
            pieces
        };
        parts = parts.into_iter().flat_map(split).collect();
    }
    let mut parts: Vec<String> = parts
        .iter()
        .map(|part| part.trim().to_owned())
        .filter(|part| fold(part).len() > 2)
        .collect();
    parts.dedup();
    if parts.len() > 1 { parts } else { Vec::new() }
}

fn names(credit: &str) -> impl Iterator<Item = String> {
    let lower = credit.to_lowercase();
    let marks = [" feat. ", " ft. ", " featuring ", " feat ", " & ", " x ", " and ", ";", "/"];
    let commas = marks.into_iter().fold(lower, |credit, mark| credit.replace(mark, ","));
    let names: Vec<String> = commas.split(',').map(fold).filter(|name| !name.is_empty()).collect();
    names.into_iter()
}

#[derive(Debug)]
pub struct Wanted {
    titles: Vec<String>,
    artists: Vec<String>,
    whole: String,
    seconds: f64,
    edited: bool,
    remixed: bool,
    altered: bool,
    cut: bool,
    direction: Option<Direction>,
    pub title: String,
    pub artist: String,
    pub parts: Vec<String>,
    other_words: Option<String>,
}

impl Wanted {
    pub fn of(song: &Item, seconds: u64) -> Self {
        let song = &Item {
            title: plain(&song.title),
            ..song.clone()
        };
        let credit = match song.artists.first() {
            Some((name, _)) => name.as_str(),
            None => song.subtitle.split(" • ").next().unwrap_or_default(),
        };
        let credit = credit.strip_suffix(" - Topic").unwrap_or(credit);
        let core = core(&song.title);
        let split = DASHES.iter().find_map(|dash| core.split_once(dash));
        let (title, artist) = split.map_or((core.as_str(), credit), |(artist, title)| (title.trim(), artist.trim()));
        let mut titles = vec![fold(&core)];
        let mut artists: Vec<String> = names(credit).chain([fold(credit)]).collect();
        artists.extend(song.artists.iter().flat_map(|(name, _)| names(name)));
        if let Some((left, right)) = split {
            titles.extend([fold(right), fold(left)]);
            artists.extend(names(left).chain(names(right)));
        }
        titles.retain(|title| !title.is_empty());
        Self {
            titles,
            artists,
            whole: fold(&format!("{} {credit}", song.title)),
            seconds: seconds as f64,
            edited: edited(&song.title),
            remixed: song.title.to_lowercase().contains("remix"),
            altered: altered(&song.title),
            cut: cut(&song.title),
            direction: direction(&song.title),
            title: title.to_owned(),
            artist: artist.to_owned(),
            parts: parts_of(&song.title),
            other_words: split.map(|(left, _)| format!("{} {credit}", left.trim())),
        }
    }

    pub fn questions(&self) -> Vec<Vec<(&'static str, String)>> {
        let mut questions = vec![vec![("track_name", self.title.clone()), ("artist_name", self.artist.clone())]];
        let free = [
            Some(format!("{} {}", self.title, self.artist)),
            self.other_words.clone(),
            Some(self.title.clone()),
        ];
        let mut asked: Vec<String> = Vec::new();
        for words in free.into_iter().flatten() {
            let words = words.trim().to_owned();
            if fold(&words).len() > 2 && !asked.contains(&fold(&words)) {
                asked.push(fold(&words));
                questions.push(vec![("q", words)]);
            }
        }
        questions
    }

    fn is(&self, found: &Value) -> bool {
        let title = fold(&core(found["trackName"].as_str().unwrap_or_default()));
        let artist = found["artistName"].as_str().unwrap_or_default();
        let known = |name: &String| self.artists.contains(name) || name.chars().count() > 3 && self.whole.contains(name.as_str());
        self.titles.contains(&title) && names(artist).chain([fold(artist)]).any(|name| known(&name))
    }

    fn must_be(&self, found: &Value) -> bool {
        let title = fold(&core(found["trackName"].as_str().unwrap_or_default()));
        let length = found["duration"].as_f64().unwrap_or(0.0);
        let timed = found["syncedLyrics"].as_str().is_some_and(|words| !words.is_empty());
        timed
            && self.seconds > 0.0
            && (length - self.seconds).abs() <= VERY_SAME_LENGTH
            && title.chars().count() >= TELLING_TITLE
            && self.titles.contains(&title)
    }

    pub fn song_questions(&self) -> Vec<Vec<(&'static str, String)>> {
        let asked = |words: &String| vec![("q", words.clone())];
        if self.parts.is_empty() {
            return self.questions();
        }
        let bare = |part: &String| match part.to_lowercase().split_once(" by ") {
            Some((song, _)) if part.is_char_boundary(song.len()) => format!("{} {}", &part[..song.len()], &part[song.len() + 4..]),
            _ => part.clone(),
        };
        self.parts.iter().take(4).map(|part| asked(&bare(part))).collect()
    }

    pub fn songs(&self, found: &Value, known: &mut Vec<Lyrics>) {
        let parts: Vec<String> = self.parts.iter().map(|part| fold(part)).collect();
        let mut fitting: Vec<(bool, bool, Lyrics)> = Vec::new();
        for found in found.as_array().into_iter().flatten() {
            let title = fold(&core(found["trackName"].as_str().unwrap_or_default()));
            let artist = fold(found["artistName"].as_str().unwrap_or_default());
            let named = artist.chars().count() > 2 && self.whole.contains(&artist);
            let fits = self.titles.contains(&title)
                || title.chars().count() > 3 && named && self.whole.contains(&title)
                || parts.iter().any(|part| *part == title || part.contains(&title) && named);
            let original = !altered(found["trackName"].as_str().unwrap_or_default());
            if title.chars().count() > 1
                && fits
                && let Some(mut lyrics) = from_lrclib(found)
            {
                let name = found["trackName"].as_str().unwrap_or_default();
                lyrics.source = format!("{LRCLIB_SOURCE}, the words of “{name}”");
                fitting.push((!(named || self.is(found)), !(lyrics.synced && original), lyrics));
            }
        }
        fitting.sort_by_key(|(stranger, rough, _)| (*stranger, *rough));
        let mut added = 0;
        for (_, _, lyrics) in fitting {
            let opening = |lyrics: &Lyrics| words_of(lyrics).chars().take(80).collect::<String>();
            if added < MOST_ALIKE && known.len() < MOST_SONGS && known.iter().all(|other| opening(other) != opening(&lyrics)) {
                known.push(lyrics);
                added += 1;
            }
        }
    }

    fn could_be_at(&self, speed: f64) -> bool {
        let slower = self.direction != Some(Direction::Faster) && speed > 1.03;
        let faster = self.direction != Some(Direction::Slower) && speed < 0.97;
        self.edited && !self.cut && FARTHEST_SPEED.contains(&speed) && (slower || faster)
    }

    fn holds(&self, lyrics: &Lyrics, speed: f64) -> bool {
        let sung = lyrics.lines.iter().rev().find(|(_, line)| line != PAUSE && !line.is_empty());
        sung.is_none_or(|(start, _)| *start as f64 * speed <= self.seconds * 1000.0)
    }

    pub fn checked(&self, known: &Lyrics, found: &[Value]) -> Lyrics {
        let originals: Vec<f64> = found
            .iter()
            .filter_map(|found| {
                let original = from_lrclib(found).filter(|lyrics| lyrics.synced)?;
                let length = found["duration"].as_f64()?;
                same_timing(known, &original).then_some(length)
            })
            .collect();
        let own = self.seconds <= 0.0 || originals.iter().any(|length| (length - self.seconds).abs() <= SAME_LENGTH);
        let agreeing = |length: f64| originals.iter().filter(|other| (*other - length).abs() <= SAME_LENGTH).count();
        let usual = originals.iter().copied().rev().max_by_key(|length| agreeing(*length));
        match usual {
            Some(length) if !own => {
                let speed = self.seconds / length.max(1.0);
                if self.could_be_at(speed) && self.parts.is_empty() && !self.remixed && self.holds(known, speed) {
                    at_speed(known.clone(), speed)
                } else {
                    untimed(known.clone())
                }
            }
            _ => known.clone(),
        }
    }

    pub fn best_of_part(&self, part: &str, found: &Value) -> Option<Lyrics> {
        let part = fold(part);
        let fits = |found: &&Value| {
            let title = fold(&core(found["trackName"].as_str().unwrap_or_default()));
            let artist = fold(found["artistName"].as_str().unwrap_or_default());
            let named = !artist.is_empty() && self.whole.contains(&artist);
            title.chars().count() > 2
                && (part == title || part.contains(&title) && named)
                && (named || title.chars().count() >= TELLING_TITLE)
        };
        let found = found.as_array()?.iter().find(fits)?;
        let name = found["trackName"].as_str().unwrap_or_default();
        let mut lyrics = untimed(from_lrclib(found)?);
        lyrics.source = format!("{LRCLIB_SOURCE}, the words of “{name}”");
        Some(lyrics)
    }

    pub fn best_of(&self, found: &Value) -> Option<Lyrics> {
        let mut seen = HashSet::new();
        let originals: Vec<(f64, Lyrics)> = found
            .as_array()?
            .iter()
            .filter(|found| self.edited && self.is(found) && found["id"].as_u64().is_none_or(|id| seen.insert(id)))
            .filter_map(|found| Some((found["duration"].as_f64()?, from_lrclib(found).filter(|lyrics| lyrics.synced)?)))
            .collect();
        let agreeing = |length: f64, lyrics: &Lyrics| {
            let agrees = |(other, timing): &&(f64, Lyrics)| (other - length).abs() <= SAME_LENGTH && same_timing(lyrics, timing);
            originals.iter().filter(agrees).count()
        };
        let ranked = found
            .as_array()?
            .iter()
            .filter(|found| self.is(found) || self.must_be(found))
            .filter_map(|found| {
                let length = found["duration"].as_f64().unwrap_or(0.0);
                let apart = (length - self.seconds).abs();
                let sure = self.is(found);
                let lyrics = from_lrclib(found)?;
                let speed = self.seconds / length.max(1.0);
                let same_edit = edited(found["trackName"].as_str().unwrap_or_default());
                let remixed = |title: &str| title.to_lowercase().contains("remix");
                let same_mix = remixed(found["trackName"].as_str().unwrap_or_default()) == self.remixed;
                let distance = apart + if same_mix { 0.0 } else { OTHER_EDIT_COSTS };
                let other_cut = self.altered && !altered(found["trackName"].as_str().unwrap_or_default());
                let known = self.seconds > 0.0 && length > 0.0;
                if lyrics.synced && known && apart <= SAME_LENGTH && !other_cut {
                    Some((u8::from(!sure), Reverse(0), distance, lyrics))
                } else if lyrics.synced && known && same_mix && !same_edit && self.could_be_at(speed) && self.holds(&lyrics, speed) {
                    Some((2, Reverse(agreeing(length, &lyrics)), distance, at_speed(lyrics, speed)))
                } else {
                    Some((3, Reverse(0), distance, untimed(lyrics)))
                }
            });
        ranked
            .min_by(|one, other| (one.0, one.1).cmp(&(other.0, other.1)).then(one.2.total_cmp(&other.2)))
            .map(|(_, _, _, lyrics)| lyrics)
    }
}

pub fn asked_for(words: &str, seconds: u64, found: &Value) -> Option<Lyrics> {
    let wanted: Vec<String> = words.split_whitespace().map(fold).filter(|word| !word.is_empty()).collect();
    let ranked = found.as_array()?.iter().enumerate().filter_map(|(place, found)| {
        let lyrics = from_lrclib(found)?;
        let about = fold(&format!(
            "{} {}",
            found["trackName"].as_str().unwrap_or_default(),
            found["artistName"].as_str().unwrap_or_default()
        ));
        let missed = wanted.iter().filter(|word| !about.contains(word.as_str())).count();
        let apart = (found["duration"].as_f64().unwrap_or(0.0) - seconds as f64).abs();
        let fits = seconds > 0 && apart <= SAME_LENGTH && lyrics.synced;
        let lyrics = if fits { lyrics } else { untimed(lyrics) };
        Some(((missed, !fits, place), lyrics))
    });
    let (_, mut lyrics) = ranked.min_by_key(|(rank, _)| *rank)?;
    lyrics.source = format!("{}, from lrclib.net", crate::cache::OWN_LYRICS);
    Some(lyrics)
}

fn at_speed(lyrics: Lyrics, speed: f64) -> Lyrics {
    let lines = lyrics
        .lines
        .into_iter()
        .map(|(start, line)| ((start as f64 * speed) as u64, line))
        .collect();
    Lyrics::new(lines, true, format!("{LRCLIB_SOURCE}, timed to fit this version"))
}

pub fn untimed(lyrics: Lyrics) -> Lyrics {
    let words = |line: String| if line == PAUSE { String::new() } else { line };
    let lines = lyrics.lines.into_iter().map(|(_, line)| (0, words(line))).collect();
    Lyrics::new(lines, false, lyrics.source)
}

fn stamp(stamp: &str) -> Option<u64> {
    let (minutes, seconds) = stamp.split_once(':')?;
    let seconds = seconds
        .replace(':', ".")
        .parse::<f64>()
        .ok()
        .filter(|seconds| (0.0..60.0).contains(seconds))?;
    Some(minutes.trim().parse::<u64>().ok()?.checked_mul(60_000)? + (seconds * 1000.0).round() as u64)
}

pub fn timed_lines(text: &str) -> Vec<(u64, String)> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let (mut rest, mut starts) = (line.trim(), Vec::new());
        while let Some((start, after)) = rest.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
            let Some(start) = stamp(start) else { break };
            starts.push(start);
            rest = after.trim_start();
        }
        let words = if rest.trim().is_empty() { PAUSE } else { rest.trim() };
        lines.extend(starts.into_iter().map(|start| (start, words.to_owned())));
    }
    lines.sort_by_key(|(start, _)| *start);
    lines
}

pub fn from_text(text: &str, source: &str) -> Option<Lyrics> {
    let timed = timed_lines(text);
    if !timed.is_empty() {
        return Some(Lyrics::new(timed, true, source.to_owned()));
    }
    let lines: Vec<(u64, String)> = text.trim().lines().map(|line| (0, line.trim().to_owned())).collect();
    lines
        .iter()
        .any(|(_, line)| !line.is_empty())
        .then(|| Lyrics::new(lines, false, source.to_owned()))
}

pub fn from_lrclib(found: &Value) -> Option<Lyrics> {
    let words = |kind: &str| from_text(found[kind].as_str()?, LRCLIB_SOURCE);
    words("syncedLyrics")
        .filter(|lyrics| lyrics.synced)
        .or_else(|| words("plainLyrics"))
}

const IMAGINED: [&str; 5] = ["heat", "foreign", "applause", "laughter", "music"];
const FEWEST_DIFFERENT_WORDS: usize = 14;
const MOST_REPEATED: usize = 4;

fn is_noise(word: &str) -> bool {
    word.starts_with('[') && word.ends_with(']') || fold(word).is_empty()
}

fn is_nonsense(lines: &[(u64, String)]) -> bool {
    let words: Vec<String> = lines
        .iter()
        .filter(|(_, line)| line != PAUSE)
        .flat_map(|(_, line)| crate::heard::tokens(line))
        .collect();
    let mut counts = std::collections::HashMap::new();
    for word in &words {
        *counts.entry(word.as_str()).or_insert(0_usize) += 1;
    }
    let most = counts.values().max().copied().unwrap_or(0);
    words.len() > FEWEST_DIFFERENT_WORDS && (counts.len() < FEWEST_DIFFERENT_WORDS || most * MOST_REPEATED > words.len())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Captions {
    pub url: String,
    automatic: bool,
}

pub fn captions_of(player: &Value) -> Option<Captions> {
    let tracks = player
        .pointer("/captions/playerCaptionsTracklistRenderer/captionTracks")?
        .as_array()?;
    let automatic = tracks.iter().find(|track| track["kind"] == "asr");
    let written = || tracks.iter().filter(|track| track["kind"] != "asr");
    let same_language = |track: &&Value| {
        let language = |track: &Value| {
            track["languageCode"]
                .as_str()
                .unwrap_or_default()
                .split('-')
                .next()
                .unwrap_or_default()
                .to_owned()
        };
        automatic.is_some_and(|automatic| language(automatic) == language(track))
    };
    let track = written()
        .find(same_language)
        .or_else(|| written().next().filter(|_| automatic.is_none() && written().count() == 1))
        .or(automatic)?;
    let url = track["baseUrl"].as_str()?;
    url.starts_with("https://www.youtube.com/").then(|| Captions {
        url: format!("{url}&fmt=json3"),
        automatic: track["kind"] == "asr",
    })
}

impl Captions {
    pub fn automatic(&self) -> bool {
        self.automatic
    }

    pub fn words(found: &Value) -> Vec<Word> {
        let mut words: Vec<Word> = Vec::new();
        for (phrase, event) in found["events"].as_array().into_iter().flatten().enumerate() {
            let Some(start) = event["tStartMs"].as_u64() else { continue };
            for part in event["segs"].as_array().into_iter().flatten() {
                let said = part["utf8"].as_str().unwrap_or_default().trim_matches(['♪', '♫', '>', ' ', '\n']);
                if said.is_empty() || is_noise(said) {
                    continue;
                }
                let start = start + part["tOffsetMs"].as_u64().unwrap_or(0);
                let count = said.split_whitespace().count().max(1) as u64;
                let room = if count > 1 {
                    event["dDurationMs"].as_u64().unwrap_or(0) * 3 / 4 / count
                } else {
                    0
                };
                words.extend(said.split_whitespace().enumerate().map(|(at, word)| Word {
                    start: start + at as u64 * room.min(450),
                    text: word.to_owned(),
                    phrase,
                }));
            }
        }
        words.sort_by_key(|word| word.start);
        words
    }

    pub fn read(&self, found: &Value) -> Option<Lyrics> {
        let mut lines: Vec<(u64, String)> = Vec::new();
        for event in found["events"].as_array()? {
            let said: String = event["segs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|part| part["utf8"].as_str())
                .collect();
            let words: Vec<&str> = said.split_whitespace().filter(|word| !self.automatic || !is_noise(word)).collect();
            let hummed = !said.trim().is_empty() && words.is_empty();
            let imagined = self.automatic && !words.is_empty() && words.iter().all(|word| IMAGINED.contains(&fold(word).as_str()));
            let words = if imagined { String::new() } else { words.join(" ") };
            let words = words.trim_matches(['♪', '♫', '#', ' ']);
            let sound = hummed || imagined || words.starts_with(['[', '(']) && words.ends_with([']', ')']);
            let Some(start) = event["tStartMs"].as_u64() else { continue };
            let blank = words.is_empty() || sound;
            if words.is_empty() && !sound || blank && lines.last().is_none_or(|(_, line)| line == PAUSE) {
                continue;
            }
            lines.push((start, if blank { PAUSE.to_owned() } else { words.to_owned() }));
        }
        let sung = lines.iter().filter(|(_, line)| line != PAUSE).count();
        if self.automatic && is_nonsense(&lines) {
            return None;
        }
        let source = if self.automatic { AUTO_CAPTIONS_SOURCE } else { CAPTIONS_SOURCE };
        (sung >= FEWEST_LINES).then(|| Lyrics::new(lines, true, source.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn song(title: &str, artist: &str) -> Item {
        Item {
            title: title.to_owned(),
            subtitle: format!("{artist} • 12K views"),
            ..Item::default()
        }
    }

    fn record(title: &str, artist: &str, seconds: f64, synced: Option<&str>) -> Value {
        json!({ "trackName": title, "artistName": artist, "duration": seconds, "plainLyrics": "first\nsecond", "syncedLyrics": synced })
    }

    const TIMED: &str = "[00:10.00] first\n[00:20.00] second";

    #[test]
    fn messy_titles_come_down_to_the_song_and_who_made_it() {
        for (title, uploader, core, artist) in [
            ("Night Ferry", "The Low Rooms - Topic", "Night Ferry", "The Low Rooms"),
            (
                "The Low Rooms - Night Ferry (Official Video)",
                "RoomsVEVO",
                "Night Ferry",
                "The Low Rooms",
            ),
            (
                "The Low Rooms - Night Ferry (slowed + reverb)",
                "sad edits",
                "Night Ferry",
                "The Low Rooms",
            ),
            ("the low rooms – night ferry sped up", "edits", "night ferry", "the low rooms"),
            ("Nightcore - Night Ferry", "The Low Rooms", "Night Ferry", "The Low Rooms"),
            ("Night Ferry [prod. kestrel]", "The Low Rooms", "Night Ferry", "The Low Rooms"),
        ] {
            let wanted = Wanted::of(&song(title, uploader), 200);
            assert_eq!((wanted.title.as_str(), wanted.artist.as_str()), (core, artist), "{title}");
            assert!(wanted.is(&record("Night Ferry", "The Low Rooms", 200.0, None)), "{title}");
            assert!(!wanted.is(&record("Night Ferry", "Somebody Else", 200.0, None)), "{title}");
            assert!(!wanted.is(&record("Morning Ferry", "The Low Rooms", 200.0, None)), "{title}");
        }
        assert!(Wanted::of(&song("Ölürüm Sana", "Tarkan, Sezen Aksu"), 1).is(&record("olurum sana", "Sezen Aksu & Tarkan", 1.0, None)));
        assert!(!Wanted::of(&song("(♪)", ""), 1).is(&record("", "", 1.0, None)));
    }

    #[test]
    fn clutter_around_a_title_is_left_out_but_real_titles_stay_whole() {
        for (title, clean) in [
            ("Night Ferry [Bass Boosted] (Official Music Video) HD", "Night Ferry"),
            ("Night Ferry slowed + reverb", "Night Ferry"),
            ("Night Ferry bass boosted 8D audio", "Night Ferry"),
            ("Night Ferry | Official Lyric Video", "Night Ferry"),
            ("Night Ferry // lyrics", "Night Ferry"),
            ("Night Ferry ft. Mira Vale (Kestrel Remix)", "Night Ferry"),
            ("Night Ferry Kestrel Remix", "Night Ferry Kestrel"),
            ("\"Night Ferry\" - Lyrics", "Night Ferry"),
            ("NIGHTCORE Night Ferry", "Night Ferry"),
            ("Give It Up", "Give It Up"),
            ("Video Killed the Radio", "Video Killed the Radio"),
            ("Speed Up", "Speed Up"),
            ("Remix", "Remix"),
            ("さくら【MV】", "さくら"),
            ("😭💔", "😭💔"),
            ("", ""),
        ] {
            assert_eq!(core(title), clean, "{title}");
        }
    }

    #[test]
    fn every_sensible_question_is_asked_once() {
        let asked = |title: &str, uploader: &str| -> Vec<String> {
            let questions = Wanted::of(&song(title, uploader), 200).questions();
            questions
                .into_iter()
                .filter(|question| question[0].0 == "q")
                .map(|mut question| question.remove(0).1)
                .collect()
        };
        assert_eq!(
            asked("The Low Rooms - Night Ferry (Lyrics)", "7clouds"),
            ["Night Ferry The Low Rooms", "The Low Rooms 7clouds", "Night Ferry"]
        );
        assert_eq!(asked("Night Ferry", "The Low Rooms"), ["Night Ferry The Low Rooms", "Night Ferry"]);
        assert_eq!(asked("♪", ""), Vec::<String>::new());
    }

    #[test]
    fn a_reuploaded_song_is_known_by_its_title_and_exact_length() {
        let wanted = Wanted::of(&song("Night Ferry", "sad edits channel"), 200);
        let right = record("Night Ferry", "The Low Rooms", 201.0, Some(TIMED));
        let other = record("Night Ferry", "Somebody Else", 230.0, Some(TIMED));
        assert!(wanted.best_of(&json!([other.clone(), right])).unwrap().synced);
        assert_eq!(wanted.best_of(&json!([other])), None);
        let short = Wanted::of(&song("Rain", "sad edits channel"), 200);
        assert_eq!(short.best_of(&json!([record("Rain", "The Low Rooms", 200.0, Some(TIMED))])), None);
    }

    #[test]
    fn mashups_fall_back_to_the_words_of_one_of_their_songs() {
        assert_eq!(parts_of("Night Ferry x Copper Rain (Mashup)"), ["Night Ferry", "Copper Rain"]);
        assert_eq!(parts_of("Night Ferry & Copper Rain mashup"), ["Night Ferry", "Copper Rain"]);
        assert_eq!(parts_of("DJ Someone - Night Ferry vs. Copper Rain"), ["Night Ferry", "Copper Rain"]);
        assert!(parts_of("Ada Quill x Mira Vale - Night Ferry").is_empty());
        assert!(parts_of("Rock & Roll").is_empty());
        let wanted = Wanted::of(&song("Night Ferry x Copper Rain (Mashup)", "edits"), 180);
        let found = wanted.best_of_part("Night Ferry", &json!([record("Night Ferry", "The Low Rooms", 200.0, Some(TIMED))]));
        let found = found.unwrap();
        assert!(!found.synced && found.source.contains("Night Ferry"));
        assert_eq!(
            wanted.best_of_part("Night Ferry", &json!([record("Other", "The Low Rooms", 200.0, None)])),
            None
        );
    }

    #[test]
    fn edits_remixes_and_mashups_are_known_by_their_titles() {
        for title in [
            "𝙉𝙞𝙜𝙝𝙩 𝙁𝙚𝙧𝙧𝙮 𝙭 𝘾𝙤𝙥𝙥𝙚𝙧 𝙍𝙖𝙞𝙣",
            "Night Ferry ( s l o w e d )",
            "Night Ferry (ꜱʟᴏᴡᴇᴅ)",
            "Night Ferry ﹝slowed + reverb﹞",
            "Night Ferry (432Hz)",
            "Night Ferry (Last Part Looped)",
            "Night Ferry Vs Copper Rain",
            "The Low Rooms - Night Ferry But It's Copper Rain By Ada Quill",
            "Night Ferry (80s Remix)",
            "Night Ferry (best part)",
            "夜の船 (抖音DJ版)",
        ] {
            assert!(altered(title), "{title}");
        }
        for title in [
            "Night Ferry",
            "Mixed Feelings",
            "Partition",
            "The Low Rooms - Night Ferry (Official Video)",
            "夜の船",
        ] {
            assert!(!altered(title), "{title}");
        }
        assert_eq!(plain("𝙎𝙡𝙤𝙬𝙚𝙙 𝟪𝐃 s l o w e d"), "Slowed 8D slowed");
        for (title, core_title, artist) in [
            ("the low rooms ~ night ferry ﾉ slowed + reverb ﾉ", "night ferry", "the low rooms"),
            (
                "Night Ferry (best part) (slowed+pitched down)-The Low Rooms",
                "The Low Rooms",
                "Night Ferry",
            ),
        ] {
            let wanted = Wanted::of(&song(title, "edits"), 200);
            assert_eq!((wanted.title.as_str(), wanted.artist.as_str()), (core_title, artist));
            assert!(wanted.is(&record("Night Ferry", "The Low Rooms", 200.0, None)), "{title}");
        }
        let parts = |title: &str| Wanted::of(&song(title, "edits"), 200).parts;
        assert_eq!(
            parts("Night Ferry x Copper Rain x Hide (slowed)"),
            ["Night Ferry", "Copper Rain", "Hide"]
        );
        assert_eq!(parts("𝙉𝙞𝙜𝙝𝙩 𝙁𝙚𝙧𝙧𝙮 𝙭 𝘾𝙤𝙥𝙥𝙚𝙧 𝙍𝙖𝙞𝙣"), ["Night Ferry", "Copper Rain"]);
        assert_eq!(
            parts("The Low Rooms - Night Ferry But It's Copper Rain"),
            ["Night Ferry", "Copper Rain"]
        );
    }

    #[test]
    fn timing_borrowed_from_the_original_is_noticed() {
        let timed = "[00:10.00] one thing\n[00:20.00] two things\n[00:30.00] three things\n[00:40.00] four things\n[00:50.00] five things";
        let known = from_text(timed, "Source: Musixmatch").unwrap();
        let original = [record("Night Ferry", "The Low Rooms", 200.0, Some(timed))];
        let faster = Wanted::of(&song("Night Ferry (sped up)", "The Low Rooms"), 160);
        let stretched = faster.checked(&known, &original);
        assert!(stretched.synced && stretched.lines[1].0 == 16_000);
        let remix = Wanted::of(&song("Night Ferry (Kestrel Remix)", "The Low Rooms"), 160);
        assert!(!remix.checked(&known, &original).synced);
        let mislabelled = [original[0].clone(), record("Night Ferry", "The Low Rooms", 161.0, Some(timed))];
        assert_eq!(remix.checked(&known, &mislabelled), known);
        let own = from_text(&timed.replace("[00:", "[01:"), "Source: Musixmatch").unwrap();
        assert_eq!(faster.checked(&own, &original), own);
        let same_length = json!([record("Night Ferry", "The Low Rooms", 160.0, Some(timed))]);
        assert!(!remix.best_of(&same_length).unwrap().synced);
    }

    #[test]
    fn only_a_whole_song_going_the_right_way_is_stretched() {
        let found = json!([
            record("Night Ferry", "The Low Rooms", 263.0, Some(TIMED)),
            record("Night Ferry", "The Low Rooms", 200.0, Some(TIMED)),
        ]);
        let timing = |title: &str| {
            let best = Wanted::of(&song(title, "The Low Rooms"), 232).best_of(&found).unwrap();
            best.synced.then(|| best.lines[0].0)
        };
        assert_eq!(timing("Night Ferry (slowed + reverb)"), Some(11_600));
        assert_eq!(timing("Night Ferry (sped up)"), Some(8_821));
        assert_eq!(timing("Night Ferry (best part, slowed)"), None);
        assert_eq!(timing("Night Ferry (Last Part Looped + Slowed)"), None);
    }

    #[test]
    fn the_timing_most_recordings_agree_on_is_stretched() {
        let usual = (1..7)
            .map(|line| format!("[00:{line}0.00] line number {line}\n"))
            .collect::<String>()
            .replace("[00:60", "[01:00");
        let odd = usual.replace("[00:", "[01:");
        let found = json!([
            record("Night Ferry", "The Low Rooms", 230.0, Some(&odd)),
            record("Night Ferry", "The Low Rooms", 200.0, Some(&usual)),
            record("Night Ferry", "The Low Rooms", 201.0, Some(&usual)),
        ]);
        let slowed = Wanted::of(&song("Night Ferry (slowed + reverb)", "The Low Rooms"), 250)
            .best_of(&found)
            .unwrap();
        assert!(slowed.synced && slowed.lines[0].0 < 13_000);
        let late = usual.replace("[00:", "[09:");
        let past_the_end = json!([record("Night Ferry", "The Low Rooms", 200.0, Some(&late))]);
        assert!(
            !Wanted::of(&song("Night Ferry (slowed)", "The Low Rooms"), 250)
                .best_of(&past_the_end)
                .unwrap()
                .synced
        );
    }

    #[test]
    fn automatic_captions_give_every_word_its_own_time() {
        let found = json!({ "events": [
            { "tStartMs": 1000, "segs": [{ "utf8": "[Music]" }] },
            { "tStartMs": 4000, "dDurationMs": 3000, "segs": [{ "utf8": "one" }, { "utf8": " two", "tOffsetMs": 400 }] },
            { "tStartMs": 5000, "aAppend": 1, "segs": [{ "utf8": "\n" }] },
            { "tStartMs": 8000, "dDurationMs": 2000, "segs": [{ "utf8": "three four" }] },
        ] });
        let words: Vec<(u64, String)> = Captions::words(&found).into_iter().map(|word| (word.start, word.text)).collect();
        let expected = [(4_000, "one"), (4_400, "two"), (8_000, "three"), (8_450, "four")];
        assert_eq!(words, expected.map(|(start, word)| (start, word.to_owned())));
    }

    #[test]
    fn captions_that_are_mostly_imagined_are_not_shown_as_lyrics() {
        let line = |start: u64, words: &str| json!({ "tStartMs": start * 1000, "segs": [{ "utf8": words }] });
        let captions = Captions {
            url: String::new(),
            automatic: true,
        };
        let heat: Vec<Value> = (0..30).map(|at| line(at * 4, "Heat. Heat. ♪ [music]")).collect();
        assert_eq!(captions.read(&json!({ "events": heat })), None);
        let stuck: Vec<Value> = (0..30).map(|at| line(at * 4, "no no no one")).collect();
        assert_eq!(captions.read(&json!({ "events": stuck })), None);
        let sung = [
            "the harbour lights are low",
            ">> every window keeps a fire [music]",
            "Heat.",
            "i left my coat outside",
            "and walked till morning came",
        ];
        let events: Vec<Value> = sung.iter().enumerate().map(|(at, words)| line(at as u64 * 4, words)).collect();
        let found = captions.read(&json!({ "events": events })).unwrap();
        assert_eq!(found.lines[1].1, "every window keeps a fire");
        assert!(found.lines.iter().all(|(_, line)| !line.contains("Heat")));
    }

    #[test]
    fn a_quick_search_takes_the_closest_match_and_only_trusts_timing_that_fits() {
        let found = json!([
            record("Copper Rain", "Ada Quill", 200.0, Some(TIMED)),
            record("Night Ferry", "The Low Rooms", 240.0, Some(TIMED)),
            record("Night Ferry", "The Low Rooms", 199.0, Some(TIMED)),
        ]);
        let picked = asked_for("low rooms night ferry", 200, &found).unwrap();
        assert!(picked.synced && picked.source.starts_with(crate::cache::OWN_LYRICS));
        assert!(!asked_for("night ferry", 100, &found).unwrap().synced);
        assert_eq!(asked_for("night ferry", 100, &json!([])), None);
    }

    #[test]
    fn the_closest_length_wins_and_far_ones_lose_their_timing() {
        let wanted = Wanted::of(&song("Night Ferry", "The Low Rooms"), 200);
        let near = record("Night Ferry", "The Low Rooms", 203.0, Some(TIMED));
        let nearest = record("Night Ferry", "The Low Rooms", 199.5, Some("[00:11.00] first\n[00:21.00] second"));
        let far = record("Night Ferry (Live)", "The Low Rooms", 260.0, Some(TIMED));
        let best = wanted.best_of(&json!([far.clone(), near, nearest])).unwrap();
        assert!(best.synced && best.lines[0].0 == 11_000);
        let only_words = wanted.best_of(&json!([far])).unwrap();
        assert!(!only_words.synced);
        assert_eq!(only_words.lines, [(0, "first".to_owned()), (0, "second".to_owned())]);
        assert_eq!(wanted.best_of(&json!([])), None);
        assert_eq!(wanted.best_of(&json!({ "code": 400 })), None);
    }

    #[test]
    fn slowed_and_sped_up_versions_get_the_original_timing_stretched() {
        let original = json!([record("Night Ferry", "The Low Rooms", 200.0, Some(TIMED))]);
        for (title, seconds, second) in [
            ("Night Ferry (slowed + reverb)", 250, 25_000),
            ("Night Ferry (sped up)", 160, 16_000),
        ] {
            let found = Wanted::of(&song(title, "The Low Rooms"), seconds).best_of(&original).unwrap();
            assert!(found.synced && found.source.contains("fit this version"), "{title}");
            assert_eq!(found.lines[1].0, second);
        }
    }

    #[test]
    fn time_stamps_are_read_in_order_and_repeated_ones_make_a_line_each() {
        let text = "[ar:Someone]\n[00:12.50][01:02.5] chorus\n[00:05]verse\nno stamp\n[00:20.00]\n[xx:1] odd";
        let expected = [(5_000, "verse"), (12_500, "chorus"), (20_000, PAUSE), (62_500, "chorus")];
        assert_eq!(timed_lines(text), expected.map(|(start, line)| (start, line.to_owned())));
        let pasted = from_text("\none\n\ntwo\n", "Pasted").unwrap();
        assert!(!pasted.synced && pasted.lines.len() == 3);
        assert_eq!(from_text(" \n ", "Pasted"), None);
    }

    #[test]
    fn captions_in_the_songs_own_language_are_picked_before_automatic_ones() {
        let track = |code: &str, kind: &str| json!({ "baseUrl": format!("https://www.youtube.com/api/timedtext?lang={code}&kind={kind}"), "languageCode": code, "kind": kind });
        let player = |tracks: Vec<Value>| json!({ "captions": { "playerCaptionsTracklistRenderer": { "captionTracks": tracks } } });
        let picked = |tracks: Vec<Value>| captions_of(&player(tracks)).map(|found| (found.url.contains("lang=en"), found.automatic));
        assert_eq!(
            picked(vec![track("fr", ""), track("en-GB", ""), track("en", "asr")]),
            Some((true, false))
        );
        assert_eq!(picked(vec![track("fr", ""), track("en", "asr")]), Some((true, true)));
        assert_eq!(picked(vec![track("en", "")]), Some((true, false)));
        assert_eq!(picked(vec![track("fr", ""), track("en", "")]), None);
        assert_eq!(picked(vec![json!({ "baseUrl": "https://elsewhere.test/", "kind": "asr" })]), None);
        assert_eq!(captions_of(&json!({})), None);
    }

    #[test]
    fn captions_become_timed_lines() {
        let line = |start: u64, words: &str| json!({ "tStartMs": start, "segs": [{ "utf8": words }] });
        let captions = Captions {
            url: String::new(),
            automatic: true,
        };
        let split = json!({ "tStartMs": 4_000, "segs": [{ "utf8": "one" }, { "utf8": " two", "tOffsetMs": 300 }] });
        let events = vec![
            json!({ "tStartMs": 0 }),
            line(100, "[Music]"),
            split,
            line(4_200, "\n"),
            line(6_000, "♪ three ♪"),
            line(8_000, "[Music]"),
            line(8_500, "[Music]"),
            line(9_000, "four\nfive"),
            line(11_000, "six"),
        ];
        let found = captions.read(&json!({ "events": events })).unwrap();
        let expected = [
            (4_000, "one two"),
            (6_000, "three"),
            (8_000, PAUSE),
            (9_000, "four five"),
            (11_000, "six"),
        ];
        assert_eq!(found.lines, expected.map(|(start, line)| (start, line.to_owned())));
        assert!(found.synced && found.source.contains("automatic"));
        assert_eq!(captions.read(&json!({ "events": [line(1, "a"), line(2, "b")] })), None);
    }
}
