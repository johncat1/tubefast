use crate::ytm::{self, Item, Lyrics, PAUSE};
use serde_json::Value;

const SAME_LENGTH: f64 = 4.0;
const FARTHEST_SPEED: std::ops::Range<f64> = 0.6..1.7;
const FEWEST_LINES: usize = 4;
const LRCLIB_SOURCE: &str = "Source: lrclib.net";
const CAPTIONS_SOURCE: &str = "Source: YouTube captions";
const AUTO_CAPTIONS_SOURCE: &str = "Source: YouTube automatic captions, so some words may be wrong";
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
const EDIT_WORDS: [&str; 17] = [
    "slowed",
    "reverb",
    "reverbed",
    "sped",
    "speed",
    "spedup",
    "up",
    "nightcore",
    "daycore",
    "super",
    "ultra",
    "lyrics",
    "lyric",
    "version",
    "+",
    "&",
    "and",
];
const DASHES: [&str; 3] = [" - ", " – ", " — "];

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

fn core(title: &str) -> String {
    let (clean, _) = ytm::clean_title(title);
    let mut core = without_brackets(&clean);
    if edited(&core) {
        let words: Vec<&str> = core.split(' ').collect();
        let last = words.iter().rposition(|word| {
            !EDIT_WORDS.contains(&word.to_lowercase().trim_matches([',', '|', '-', '.'])) && !word.trim_matches('-').is_empty()
        });
        let first = words
            .iter()
            .position(|word| !word.to_lowercase().starts_with("nightcore") && !word.trim_matches('-').is_empty());
        if let (Some(first), Some(last)) = (first, last)
            && first <= last
        {
            core = words[first..=last].join(" ");
        }
    }
    core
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
    pub title: String,
    pub artist: String,
}

impl Wanted {
    pub fn of(song: &Item, seconds: u64) -> Self {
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
            title: title.to_owned(),
            artist: artist.to_owned(),
        }
    }

    fn is(&self, found: &Value) -> bool {
        let title = fold(&core(found["trackName"].as_str().unwrap_or_default()));
        let artist = found["artistName"].as_str().unwrap_or_default();
        let known = |name: &String| self.artists.contains(name) || name.chars().count() > 3 && self.whole.contains(name.as_str());
        self.titles.contains(&title) && names(artist).chain([fold(artist)]).any(|name| known(&name))
    }

    pub fn best_of(&self, found: &Value) -> Option<Lyrics> {
        let ranked = found.as_array()?.iter().filter(|found| self.is(found)).filter_map(|found| {
            let length = found["duration"].as_f64().unwrap_or(0.0);
            let apart = (length - self.seconds).abs();
            let lyrics = from_lrclib(found)?;
            let speed = self.seconds / length.max(1.0);
            let same_edit = edited(found["trackName"].as_str().unwrap_or_default());
            let known = self.seconds > 0.0 && length > 0.0;
            if lyrics.synced && known && apart <= SAME_LENGTH {
                Some((0, apart, lyrics))
            } else if lyrics.synced && known && self.edited && !same_edit && FARTHEST_SPEED.contains(&speed) {
                Some((1, apart, at_speed(lyrics, speed)))
            } else {
                Some((2, apart, untimed(lyrics)))
            }
        });
        ranked
            .min_by(|one, other| one.0.cmp(&other.0).then(one.1.total_cmp(&other.1)))
            .map(|(_, _, lyrics)| lyrics)
    }
}

fn at_speed(lyrics: Lyrics, speed: f64) -> Lyrics {
    let lines = lyrics
        .lines
        .into_iter()
        .map(|(start, line)| ((start as f64 * speed) as u64, line))
        .collect();
    Lyrics::new(lines, true, format!("{LRCLIB_SOURCE}, timed to fit this version"))
}

fn untimed(lyrics: Lyrics) -> Lyrics {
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
    pub fn read(&self, found: &Value) -> Option<Lyrics> {
        let mut lines: Vec<(u64, String)> = Vec::new();
        for event in found["events"].as_array()? {
            let words: String = event["segs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|part| part["utf8"].as_str())
                .collect();
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
            let words = words.trim_matches(['♪', '♫', '#', ' ']);
            let sound = words.starts_with(['[', '(']) && words.ends_with([']', ')']);
            let Some(start) = event["tStartMs"].as_u64() else { continue };
            let blank = words.is_empty() || sound;
            if words.is_empty() && !sound || blank && lines.last().is_none_or(|(_, line)| line == PAUSE) {
                continue;
            }
            lines.push((start, if blank { PAUSE.to_owned() } else { words.to_owned() }));
        }
        let sung = lines.iter().filter(|(_, line)| line != PAUSE).count();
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
