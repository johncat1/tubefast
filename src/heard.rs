use crate::finder::fold;
use crate::ytm::{Lyrics, PAUSE};
use std::collections::{HashMap, HashSet};

pub const SOURCE: &str = "timed to what is sung in this version";
const MOST_HEARD: usize = 1600;
const MOST_WRITTEN: usize = 2600;
const LOST: u16 = u16::MAX;
const MISHEARD: i32 = -35;
const EXTRA_HEARD: i32 = -25;
const LEFT_OUT: i32 = -18;
const MOST_LEFT_OUT: usize = 6;
const JUMP: i32 = -200;
const JUMP_INTO_LINE: i32 = -290;
const JUMP_AFTER_REST: i32 = -130;
const WANDER: i32 = -3;
const REST_MS: u64 = 2_500;
const SURE_LINE: f32 = 0.5;
const SURE_SONG: f32 = 0.3;
const FEWEST_LINES: usize = 4;
const SPEEDS: std::ops::RangeInclusive<f64> = 0.5..=2.0;
const TELLING_SPAN: f64 = 8_000.0;
const ON_TIME: f64 = 700.0;
const MOST_ON_TIME: f32 = 0.6;
const SUNG_BEFORE: f64 = 3_000.0;
const SUNG_AFTER: f64 = 5_000.0;
const TELLING_WORDS: i32 = 180;
const FEWEST_DIFFERENT: usize = 9;
const WORD_MS: f64 = 320.0;
const LETTER_MS: std::ops::RangeInclusive<f64> = 22.0..=260.0;
const STRAY_WORDS: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub start: u64,
    pub text: String,
    pub phrase: usize,
}

struct Heard {
    start: u64,
    text: String,
    said: String,
    phrase: usize,
}

fn stands_alone(letter: char) -> bool {
    matches!(letter, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{0e00}'..='\u{0eff}')
}

pub fn tokens(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    for word in line.split(|letter: char| letter.is_whitespace() || matches!(letter, '-' | '/' | '—' | '–')) {
        let mut plain = String::new();
        for letter in word.chars() {
            if stands_alone(letter) {
                if !plain.is_empty() {
                    found.push(std::mem::take(&mut plain));
                }
                found.push(letter.to_string());
            } else {
                plain.push(letter);
            }
        }
        found.push(plain);
    }
    found.into_iter().map(|word| fold(&word)).filter(|word| !word.is_empty()).collect()
}

fn weight(word: &str) -> i32 {
    match word.chars().count() {
        1 if word.chars().all(stands_alone) => 65,
        0..=2 => 40,
        3 => 70,
        _ => 100,
    }
}

fn steps_between(one: &[char], other: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=other.len()).collect();
    for (at, letter) in one.iter().enumerate() {
        let mut corner = row[0];
        row[0] = at + 1;
        for (beside, found) in other.iter().enumerate() {
            let changed = corner + usize::from(letter != found);
            corner = row[beside + 1];
            row[beside + 1] = changed.min(corner + 1).min(row[beside] + 1);
        }
    }
    row[other.len()]
}

fn likeness(one: &str, other: &str) -> i32 {
    if one == other {
        return weight(one);
    }
    let (left, right): (Vec<char>, Vec<char>) = (one.chars().collect(), other.chars().collect());
    let (short, long) = (left.len().min(right.len()), left.len().max(right.len()));
    if short < 3 || long - short > 3 {
        return MISHEARD;
    }
    let same = 1.0 - steps_between(&left, &right) as f32 / long as f32;
    if same >= 0.6 { (same * 75.0) as i32 } else { MISHEARD }
}

struct Written {
    song: usize,
    line: usize,
    place: usize,
    token: usize,
}

struct Likeness {
    wide: usize,
    scores: Vec<i8>,
}

impl Likeness {
    fn between(heard: &[&str], written: &[&str]) -> Self {
        let scores = heard
            .iter()
            .flat_map(|one| written.iter().map(move |other| likeness(one, other) as i8))
            .collect();
        Self {
            wide: written.len(),
            scores,
        }
    }

    fn of(&self, heard: usize, written: usize) -> i32 {
        i32::from(self.scores[heard * self.wide + written])
    }
}

fn numbered<'a>(words: impl Iterator<Item = &'a str>) -> (Vec<usize>, Vec<&'a str>) {
    let (mut known, mut all) = (HashMap::new(), Vec::new());
    let numbers = words
        .map(|word| {
            *known.entry(word).or_insert_with(|| {
                all.push(word);
                all.len() - 1
            })
        })
        .collect();
    (numbers, all)
}

fn follow(heard: &[Heard], written: &[Written], likeness: &Likeness, tokens: &[usize]) -> Vec<Option<(usize, bool)>> {
    let count = written.len();
    let mut came_from = vec![LOST; heard.len() * count];
    let mut lost_from = vec![LOST; heard.len()];
    let mut before = vec![i32::MIN / 2; count];
    let mut now = before.clone();
    let mut lost = 0;
    let (mut best, mut best_at) = (i32::MIN / 2, LOST);
    for (at, word) in heard.iter().enumerate() {
        let rested = at == 0 || word.start.saturating_sub(heard[at - 1].start) >= REST_MS;
        let (mut next_best, mut next_at) = (i32::MIN / 2, LOST);
        let origins = &mut came_from[at * count..(at + 1) * count];
        let (leap, leap_from) = if best > lost { (best, best_at) } else { (lost, LOST) };
        for place in 0..count {
            let found = &written[place];
            let like = likeness.of(tokens[at], found.token);
            let (mut score, mut origin) = (before[place] + EXTRA_HEARD, place as u16);
            let opens = match (found.place == 0, rested) {
                (true, true) => JUMP_AFTER_REST,
                (true, false) => JUMP,
                _ => JUMP_INTO_LINE,
            };
            if like > 0 && leap + opens + like > score && leap_from != place as u16 {
                (score, origin) = (leap + opens + like, leap_from);
            }
            for left_out in 0..=MOST_LEFT_OUT {
                let Some(from) = place.checked_sub(left_out + 1).filter(|from| written[*from].song == found.song) else {
                    break;
                };
                let reached = before[from] + left_out as i32 * LEFT_OUT + like;
                if reached > score {
                    (score, origin) = (reached, from as u16);
                }
            }
            now[place] = score;
            origins[place] = origin;
            if score > next_best {
                (next_best, next_at) = (score, place as u16);
            }
        }
        if best > lost {
            lost_from[at] = best_at;
            lost = best;
        }
        lost += WANDER;
        std::mem::swap(&mut before, &mut now);
        (best, best_at) = (next_best, next_at);
    }
    let mut path = vec![None; heard.len()];
    let mut place = if best > lost { best_at } else { LOST };
    for at in (0..heard.len()).rev() {
        if place == LOST {
            place = lost_from[at];
            continue;
        }
        let origin = came_from[at * count + usize::from(place)];
        if origin != place {
            let like = likeness.of(tokens[at], written[usize::from(place)].token);
            path[at] = Some((usize::from(place), like > 0));
        }
        place = origin;
    }
    path
}

#[derive(Debug)]
struct Sung {
    song: usize,
    line: usize,
    start: f64,
    from: usize,
    to: usize,
    share: f32,
    telling: bool,
}

fn lines_sung(heard: &[Heard], written: &[Written], path: &[Option<(usize, bool)>], weights: &[Vec<i32>]) -> Vec<Sung> {
    let mut runs: Vec<Vec<(usize, usize, bool)>> = Vec::new();
    for (at, step) in path.iter().enumerate() {
        let Some((place, right)) = *step else { continue };
        let goes_on = runs.last().and_then(|run| run.last()).is_some_and(|(_, last, _)| {
            let (last, here) = (&written[*last], &written[place]);
            (last.song, last.line) == (here.song, here.line) && last.place < here.place
        });
        if !goes_on {
            runs.push(Vec::new());
        }
        if let Some(run) = runs.last_mut() {
            run.push((at, place, right));
        }
    }
    runs.into_iter()
        .filter_map(|run| {
            let right: Vec<(usize, usize)> = run.iter().filter(|step| step.2).map(|step| (step.0, step.1)).collect();
            let ((first, opening), (last, closing)) = (*right.first()?, *right.last()?);
            let here = &written[opening];
            let whole: i32 = weights[here.song][here.line];
            let sung: i32 = run
                .iter()
                .filter(|step| step.2)
                .map(|step| weight(&heard[step.0].text).min(100))
                .sum();
            let steps = (written[closing].place - here.place).max(1) as f64;
            let pace = if first == last {
                WORD_MS
            } else {
                ((heard[last].start - heard[first].start) as f64 / steps).clamp(120.0, 600.0)
            };
            let lead = (here.place as f64 * pace).min(1_800.0);
            Some(Sung {
                song: here.song,
                line: here.line,
                start: (heard[first].start as f64 - lead).max(0.0),
                from: run[0].0,
                to: run[run.len() - 1].0,
                share: (sung as f32 / whole.max(1) as f32).min(1.0),
                telling: right.len() > 1 && sung >= TELLING_WORDS,
            })
        })
        .collect()
}

type Points = Vec<(f64, f64)>;

fn stretch_of(points: &[(f64, f64)]) -> Option<(f64, f64, Points)> {
    let fitting = |speed: f64, shift: f64| -> Points {
        points
            .iter()
            .copied()
            .filter(|(written, heard)| (written * speed + shift - heard).abs() <= ON_TIME)
            .collect()
    };
    let mut best = Points::new();
    for (at, (first, heard_first)) in points.iter().enumerate() {
        for (second, heard_second) in &points[at + 1..] {
            if (second - first).abs() < TELLING_SPAN {
                continue;
            }
            let speed = (heard_second - heard_first) / (second - first);
            if SPEEDS.contains(&speed) {
                let found = fitting(speed, heard_first - first * speed);
                if found.len() > best.len() {
                    best = found;
                }
            }
        }
    }
    let count = best.len() as f64;
    let (across, down) = best
        .iter()
        .fold((0.0, 0.0), |(x, y), point| (x + point.0 / count, y + point.1 / count));
    let (over, under) = best.iter().fold((0.0, 0.0), |(over, under), (x, y)| {
        (over + (x - across) * (y - down), under + (x - across).powi(2))
    });
    (under > 0.0).then(|| {
        let speed = over / under;
        (speed, down - across * speed, best)
    })
}

pub fn fit(heard: &[Word], songs: &[Lyrics], length_ms: u64) -> Option<Lyrics> {
    let heard: Vec<Heard> = heard
        .iter()
        .take(MOST_HEARD)
        .flat_map(|word| {
            tokens(&word.text).into_iter().enumerate().map(|(at, text)| Heard {
                start: word.start,
                text,
                said: if at == 0 { word.text.clone() } else { String::new() },
                phrase: word.phrase,
            })
        })
        .collect();
    let split: Vec<Vec<Vec<String>>> = songs
        .iter()
        .map(|song| song.lines.iter().map(|(_, line)| tokens(line)).collect())
        .collect();
    let (heard_numbers, heard_words) = numbered(heard.iter().map(|word| word.text.as_str()));
    let (written_numbers, written_words) = numbered(split.iter().flatten().flatten().map(String::as_str));
    let mut written = Vec::new();
    for (song, lines) in split.iter().enumerate() {
        for (line, words) in lines.iter().enumerate() {
            for place in 0..words.len() {
                written.push(Written {
                    song,
                    line,
                    place,
                    token: written_numbers[written.len()],
                });
            }
        }
    }
    written.truncate(MOST_WRITTEN);
    if heard.len() < FEWEST_LINES || written.len() < FEWEST_LINES {
        return None;
    }
    let weights: Vec<Vec<i32>> = split
        .iter()
        .map(|lines| lines.iter().map(|words| words.iter().map(|word| weight(word)).sum()).collect())
        .collect();
    let likeness = Likeness::between(&heard_words, &written_words);
    let path = follow(&heard, &written, &likeness, &heard_numbers);
    let different: HashSet<usize> = path
        .iter()
        .zip(&heard_numbers)
        .filter(|(step, _)| matches!(step, Some((_, true))))
        .map(|(_, word)| *word)
        .filter(|word| weight(heard_words[*word]) >= 65)
        .collect();
    if different.len() < FEWEST_DIFFERENT {
        return None;
    }
    let sung = lines_sung(&heard, &written, &path, &weights);
    let sure: Vec<&Sung> = sung.iter().filter(|sung| sung.share >= SURE_LINE).collect();
    stretched(&heard, &sure, songs, length_ms).or_else(|| pieced(&heard, &sung, &path, songs, &weights, length_ms))
}

fn stretched(heard: &[Heard], sure: &[&Sung], songs: &[Lyrics], length_ms: u64) -> Option<Lyrics> {
    let (song, _) = (0..songs.len())
        .filter(|song| songs[*song].synced)
        .map(|song| (song, sure.iter().filter(|sung| sung.song == song).count()))
        .max_by_key(|(song, count)| (*count, usize::MAX - song))?;
    let points: Points = sure
        .iter()
        .filter(|sung| sung.song == song)
        .map(|sung| (songs[song].lines[sung.line].0 as f64, sung.start))
        .collect();
    let (speed, shift, fitting) = stretch_of(&points)?;
    let enough = fitting.len() > FEWEST_LINES && fitting.len() as f32 >= sure.len() as f32 * MOST_ON_TIME;
    let span = |points: &[(f64, f64)]| {
        let (from, to) = points
            .iter()
            .fold((f64::MAX, f64::MIN), |(from, to), point| (from.min(point.1), to.max(point.1)));
        to - from
    };
    if !enough || !SPEEDS.contains(&speed) || span(&fitting) < span(&points) * 0.6 {
        return None;
    }
    let (begins, ends) = (heard.first()?.start as f64 - SUNG_BEFORE, heard.last()?.start as f64 + SUNG_AFTER);
    let lines: Vec<(u64, String)> = songs[song]
        .lines
        .iter()
        .map(|(start, line)| (*start as f64 * speed + shift, line.clone()))
        .filter(|(start, _)| (begins..=ends).contains(start) && *start >= -ON_TIME && (length_ms == 0 || *start < length_ms as f64))
        .map(|(start, line)| (start.max(0.0) as u64, line))
        .collect();
    Some(named(lines, songs, &[song]))
}

fn pieced(
    heard: &[Heard],
    sung: &[Sung],
    path: &[Option<(usize, bool)>],
    songs: &[Lyrics],
    weights: &[Vec<i32>],
    length_ms: u64,
) -> Option<Lyrics> {
    let right: i32 = path
        .iter()
        .zip(heard)
        .filter(|(step, _)| matches!(step, Some((_, true))))
        .map(|(_, word)| weight(&word.text))
        .sum();
    let whole: i32 = heard.iter().map(|word| weight(&word.text)).sum();
    if (right as f32) < whole as f32 * SURE_SONG {
        return None;
    }
    let beside = |at: usize| {
        let next_to = |other: Option<&Sung>, one: &Sung, step: isize| {
            other.is_some_and(|other| other.song == one.song && other.line as isize - one.line as isize == step && other.share >= SURE_LINE)
        };
        let one = &sung[at];
        next_to(at.checked_sub(1).and_then(|at| sung.get(at)), one, -1) || next_to(sung.get(at + 1), one, 1)
    };
    let kept: Vec<&Sung> = sung
        .iter()
        .enumerate()
        .filter(|(at, one)| one.share >= SURE_LINE && (one.telling || beside(*at)) || one.share >= 0.25 && beside(*at))
        .map(|(_, one)| one)
        .collect();
    if kept.len() < FEWEST_LINES {
        return None;
    }
    let mut lines: Vec<(f64, String)> = Vec::new();
    let mut heard_to = 0;
    for (at, one) in kept.iter().enumerate() {
        stray(heard, heard_to, one.from, &mut lines);
        heard_to = one.to + 1;
        if let Some(last) = at.checked_sub(1).map(|at| kept[at])
            && last.song == one.song
            && last.line + 1 < one.line
        {
            between(last, one, songs, weights, &mut lines);
        }
        lines.push((one.start, songs[one.song].lines[one.line].1.clone()));
    }
    stray(heard, heard_to, heard.len(), &mut lines);
    let mut used: Vec<usize> = kept.iter().map(|one| one.song).collect();
    used.sort_unstable();
    used.dedup();
    lines.sort_by(|one, other| one.0.total_cmp(&other.0));
    lines.dedup_by(|next, last| next.1 == last.1 && next.0 - last.0 < 600.0);
    let lines = lines
        .into_iter()
        .filter(|(start, _)| length_ms == 0 || *start < length_ms as f64)
        .map(|(start, line)| (start as u64, line))
        .collect();
    Some(named(lines, songs, &used))
}

fn between(last: &Sung, next: &Sung, songs: &[Lyrics], weights: &[Vec<i32>], lines: &mut Vec<(f64, String)>) {
    let song = &songs[next.song];
    let letters: usize = (last.line..next.line).map(|line| song.lines[line].1.chars().count()).sum();
    let room = next.start - last.start;
    if !LETTER_MS.contains(&(room / letters.max(1) as f64)) {
        return;
    }
    let (from, to) = (song.lines[last.line].0 as f64, song.lines[next.line].0 as f64);
    let mut passed = 0;
    for line in last.line..next.line {
        let share = if song.synced && to > from {
            (song.lines[line].0 as f64 - from) / (to - from)
        } else {
            passed as f64 / letters.max(1) as f64
        };
        passed += song.lines[line].1.chars().count();
        if line > last.line && weights[next.song][line] > 0 {
            lines.push((last.start + room * share, song.lines[line].1.clone()));
        }
    }
}

fn stray(heard: &[Heard], from: usize, to: usize, lines: &mut Vec<(f64, String)>) {
    if to < from + STRAY_WORDS {
        return;
    }
    let mut phrases: Vec<(f64, usize, Vec<&str>)> = Vec::new();
    for word in &heard[from..to] {
        match phrases.last_mut() {
            Some((_, phrase, words)) if *phrase == word.phrase => words.push(&word.said),
            _ => phrases.push((word.start as f64, word.phrase, vec![&word.said])),
        }
    }
    lines.extend(
        phrases
            .into_iter()
            .map(|(start, _, words)| {
                (
                    start,
                    words.into_iter().filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" "),
                )
            })
            .filter(|(_, words)| words.contains(' ')),
    );
}

fn named(lines: Vec<(u64, String)>, songs: &[Lyrics], used: &[usize]) -> Lyrics {
    let source = match used {
        [one] => format!("{}, {SOURCE}", songs[*one].source),
        _ => format!("Source: lyrics of {} songs, {SOURCE}", used.len()),
    };
    let first = lines.iter().position(|(_, line)| line != PAUSE).unwrap_or(0);
    Lyrics::new(lines[first..].to_vec(), true, source)
}

#[cfg(test)]
pub fn agreement(heard: &[Word], lyrics: &Lyrics, late_by: i64) -> f32 {
    let heard: Vec<(i64, Vec<String>)> = heard.iter().map(|word| (word.start as i64, tokens(&word.text))).collect();
    let mut shares = Vec::new();
    for (at, (start, line)) in lyrics.lines.iter().enumerate() {
        let words = tokens(line);
        if words.len() < 2 {
            continue;
        }
        let start = *start as i64 + late_by;
        let next = lyrics.lines.get(at + 1).map_or(start + 5_000, |(next, _)| *next as i64 + late_by);
        let near: Vec<&String> = heard
            .iter()
            .filter(|(at, _)| (start - 1_200..next.min(start + 8_000) + 800).contains(at))
            .flat_map(|(_, words)| words)
            .collect();
        let found = words
            .iter()
            .filter(|word| near.iter().any(|other| likeness(word, other) > 0))
            .count();
        shares.push(found as f32 / words.len() as f32);
    }
    shares.iter().sum::<f32>() / shares.len().max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const FERRY: &str = "[00:12.00] the harbour lights are low tonight
[00:16.00] every window keeps its own small fire
[00:20.50] i left my coat on the water stairs
[00:25.00] and walked until the morning tired
[00:31.00] take me over take me under
[00:35.00] night ferry carry me home
[00:39.50] all this rain and quiet thunder
[00:43.00] night ferry carry me home
[00:55.00] you wrote your name upon the glass
[00:59.00] the engine hummed a broken tune
[01:03.50] we never asked how long it lasts
[01:08.00] we only said we would leave soon
[01:14.00] take me over take me under
[01:18.00] night ferry carry me home
[01:22.50] all this rain and quiet thunder
[01:26.00] night ferry carry me home";
    const RAIN: &str = "[00:08.00] copper pennies on the rooftop falling
[00:12.00] somebody left the kettle on
[00:16.00] i hear your mother softly calling
[00:20.00] but everyone you know is gone
[00:26.00] let it fall let it fall again
[00:30.00] copper rain on my window pane
[00:34.00] let it fall let it fall again
[00:38.00] nothing ever sounds the same";

    fn song(text: &str) -> Lyrics {
        crate::finder::from_text(text, "Source: somewhere").unwrap()
    }

    fn chance(seed: usize) -> f64 {
        let mixed = (seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        ((mixed ^ (mixed >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 40) as f64 / (1_u64 << 24) as f64
    }

    fn listen(sung: &[(f64, &str)], wrong: f64, seed: usize) -> Vec<Word> {
        let babble = ["the", "on", "yeah", "window", "maybe", "gonna", "and", "money", "say"];
        let mut words = Vec::new();
        for (phrase, (start, line)) in sung.iter().enumerate() {
            for (at, word) in line.split(' ').enumerate() {
                let dice = chance(seed * 7919 + phrase * 131 + at);
                let start = (start + at as f64 * 330.0 + chance(seed + phrase * 17 + at * 3) * 120.0) as u64;
                let text = if dice < wrong * 0.3 {
                    continue;
                } else if dice < wrong {
                    babble[(dice * 9_973.0) as usize % babble.len()].to_owned()
                } else {
                    word.to_owned()
                };
                words.push(Word { start, text, phrase });
            }
        }
        words
    }

    fn placed(song: &Lyrics, lines: std::ops::Range<usize>, speed: f64, shift: f64) -> Vec<(f64, &str)> {
        let lines = song.lines[lines].iter();
        lines.map(|(start, line)| (*start as f64 * speed + shift, line.as_str())).collect()
    }

    fn judge(found: &Lyrics, sung: &[(f64, &str)], least: f64) {
        let on_time = |(start, line): &&(f64, &str)| {
            let near = |(at, words): &&(u64, String)| words == line && (*at as f64 - start).abs() < 900.0;
            found.lines.iter().any(|line| near(&line))
        };
        let right = sung.iter().filter(on_time).count() as f64 / sung.len() as f64;
        let real = |(at, words): &&(u64, String)| {
            sung.iter()
                .any(|(start, line)| line == words && (*at as f64 - start).abs() < 2_500.0)
        };
        let wrong = found.lines.iter().filter(|line| !real(line)).count() as f64 / found.lines.len() as f64;
        assert!(
            right >= least && wrong <= 0.2,
            "{right:.2} right, {wrong:.2} wrong: {:#?}",
            found.lines
        );
    }

    #[test]
    fn any_speed_cut_or_added_intro_is_followed_even_when_a_third_is_misheard() {
        let ferry = song(FERRY);
        for (at, (speed, shift, lines)) in [
            (1.25, 0.0, 0..16),
            (0.8, 0.0, 0..16),
            (1.18, 9_000.0, 0..16),
            (1.0, -25_000.0, 4..16),
            (1.3, -30_000.0, 4..13),
        ]
        .into_iter()
        .enumerate()
        {
            for seed in 0..12 {
                let sung = placed(&ferry, lines.clone(), speed, shift);
                let found = fit(&listen(&sung, 0.35, seed * 31 + at), std::slice::from_ref(&ferry), 200_000).unwrap();
                assert!(found.synced && found.source.contains(SOURCE));
                judge(&found, &sung, 0.95);
            }
        }
    }

    #[test]
    fn a_looped_part_is_written_every_time_it_is_sung() {
        let ferry = song(FERRY);
        for seed in 0..12 {
            let sung: Vec<(f64, &str)> = (0..4)
                .flat_map(|turn| placed(&ferry, 4..8, 1.2, turn as f64 * 22_000.0 - 30_000.0))
                .collect();
            judge(
                &fit(&listen(&sung, 0.25, seed), std::slice::from_ref(&ferry), 0).unwrap(),
                &sung,
                0.85,
            );
        }
    }

    #[test]
    fn a_mashup_gets_the_words_of_whichever_song_is_sung() {
        let (ferry, rain) = (song(FERRY), crate::finder::untimed(song(RAIN)));
        let timed = song(RAIN);
        for seed in 0..12 {
            let mut sung = placed(&ferry, 0..8, 1.1, 0.0);
            sung.extend(placed(&timed, 0..8, 1.1, 44_000.0));
            sung.extend(placed(&ferry, 12..16, 1.1, 10_000.0));
            let found = fit(&listen(&sung, 0.25, seed), &[rain.clone(), ferry.clone()], 0).unwrap();
            judge(&found, &sung, 0.85);
            assert!(found.source.contains("2 songs"));
        }
    }

    #[test]
    fn the_wrong_song_and_nonsense_are_refused() {
        let (ferry, rain) = (song(FERRY), song(RAIN));
        for seed in 0..12 {
            let sung = placed(&ferry, 0..16, 1.2, 0.0);
            assert_eq!(fit(&listen(&sung, 0.2, seed), std::slice::from_ref(&rain), 0), None);
            assert_eq!(fit(&listen(&sung, 1.0, seed), std::slice::from_ref(&ferry), 0), None);
        }
        assert_eq!(fit(&[], std::slice::from_ref(&ferry), 0), None);
        assert_eq!(fit(&listen(&[(0.0, "one two")], 0.0, 1), &[], 0), None);
    }

    #[test]
    fn a_long_song_is_matched_quickly() {
        let ferry = song(FERRY);
        let many: Vec<Lyrics> = (0..12)
            .map(|_| {
                Lyrics::new(
                    [ferry.lines.clone(), ferry.lines.clone(), ferry.lines.clone()].concat(),
                    true,
                    String::new(),
                )
            })
            .collect();
        let sung: Vec<(f64, &str)> = (0..12)
            .flat_map(|turn| placed(&ferry, 0..16, 1.0, turn as f64 * 90_000.0))
            .collect();
        let begun = std::time::Instant::now();
        fit(&listen(&sung, 0.3, 1), &many, 0);
        assert!(begun.elapsed().as_secs() < 6);
    }

    #[test]
    #[ignore = "reads lyrics kept on this computer"]
    fn kept_lyrics_are_matched_with_each_other() {
        let folder = std::env::var("KEPT_LYRICS").unwrap();
        let (mut heard, mut songs) = (Vec::new(), Vec::new());
        for file in std::fs::read_dir(folder).unwrap().flatten() {
            let Ok(kept) = serde_json::from_slice::<serde_json::Value>(&std::fs::read(file.path()).unwrap()) else {
                continue;
            };
            let lines: Vec<(u64, String)> = serde_json::from_value(kept["lines"].clone()).unwrap();
            let source = kept["source"].as_str().unwrap().to_owned();
            let name = file.file_name().to_string_lossy()[..6].to_owned();
            if source.contains("captions") {
                let mut words = Vec::new();
                for (phrase, (start, line)) in lines.iter().enumerate().filter(|(_, (_, line))| line != PAUSE) {
                    let next = lines.get(phrase + 1).map_or(start + 4_000, |(next, _)| *next);
                    let count = line.split_whitespace().count().max(1) as u64;
                    let step = (next - start).min(count * 400) / count;
                    words.extend(line.split_whitespace().enumerate().map(|(at, word)| Word {
                        start: start + at as u64 * step,
                        text: word.to_owned(),
                        phrase,
                    }));
                }
                heard.push((name.clone(), words));
            }
            if lines.len() > 5 {
                songs.push((name, Lyrics::new(lines, kept["synced"] == true, source)));
            }
        }
        println!("{} heard, {} songs", heard.len(), songs.len());
        for (name, words) in &heard {
            for (song, lyrics) in songs.iter().filter(|(song, _)| song != name) {
                if let Some(found) = fit(words, std::slice::from_ref(lyrics), 0) {
                    let [right, moved] = [0, 20_000].map(|late| agreement(words, &found, late) * 100.0);
                    let old = agreement(words, lyrics, 0) * 100.0;
                    println!(
                        "HEARD {name} ({} words) is {song}: {} of {} lines, {right:.0}% on time ({moved:.0}% by luck), was {old:.0}%",
                        words.len(),
                        found.lines.len(),
                        lyrics.lines.len()
                    );
                }
            }
        }
    }

    #[test]
    fn words_are_split_the_same_way_in_every_alphabet() {
        assert_eq!(tokens("Don't stop - re-run!"), ["dont", "stop", "re", "run"]);
        assert_eq!(tokens("夜の雨 yeah"), ["夜", "の", "雨", "yeah"]);
        assert!(likeness("burning", "burnin") > 0 && likeness("fire", "water") < 0);
    }
}
