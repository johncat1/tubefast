use crate::popup::Spelled;
use crate::stage::{Canvas, Part, WIDEST, blurred};
use egui::Color32;
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::rc::Rc;

const TALLEST: f32 = 190.0;
const EDGE: f32 = 34.0;
const HALO_PAD: f32 = 26.0;
const HALO_REACH: f32 = 7.5;
const SHADE_PAD: f32 = 7.0;
const SHADE_REACH: f32 = 2.2;
const SLAM: f32 = 0.15;
const SLAM_FROM: f32 = 2.7;
const DIP: f32 = 0.14;
const FLATTEN: f32 = 0.13;
const SCATTER: f32 = 0.6;
const FADE: f32 = 0.42;
const DROP: f32 = 0.17;
const DROP_APART: f32 = 0.03;
const THROB: f32 = 0.3;
const THROBS: f32 = 3.0;
const FLASH: f32 = 0.075;
const KINDLE: f32 = 0.09;
const FLARE: f32 = 0.3;
const WIDEN: f32 = 0.24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Slam,
    Whisper,
    Pulse,
    Glow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Voice {
    Loud,
    Plain,
    Heavy,
    Soft,
}

impl Voice {
    pub fn size(self) -> f32 {
        match self {
            Self::Loud => 36.0,
            Self::Plain => 25.0,
            Self::Heavy => 46.0,
            Self::Soft => 33.0,
        }
    }

    pub fn tracking(self) -> f32 {
        match self {
            Self::Loud => -0.01,
            Self::Plain | Self::Heavy => 0.0,
            Self::Soft => -0.052,
        }
    }

    fn gap(self) -> f32 {
        match self {
            Self::Loud => 0.24,
            Self::Plain => 0.27,
            Self::Heavy => 0.22,
            Self::Soft => 0.17,
        }
    }

    fn glows(self) -> bool {
        matches!(self, Self::Loud | Self::Soft)
    }
}

struct Mask {
    size: [usize; 2],
    pad: f32,
    layers: Vec<u32>,
    cuts: Vec<f32>,
}

impl Mask {
    fn of(spelled: &Spelled, voice: Voice, scale: f32) -> Self {
        let words = &spelled.ink;
        let (pad, reach) = if voice.glows() {
            (HALO_PAD, HALO_REACH)
        } else {
            (SHADE_PAD, SHADE_REACH)
        };
        let pad = (pad * scale).ceil() as usize;
        let size = [words.width() + pad * 2, words.height() + pad * 2];
        let mut ink = vec![0_u16; size[0] * size[1]];
        for y in 0..words.height() {
            for x in 0..words.width() {
                ink[(y + pad) * size[0] + x + pad] = u16::from(words[(x, y)].a()) << 7;
            }
        }
        let reach = ((reach * scale).round() as usize).clamp(1, (pad / 3).max(1));
        let halo = (0..3).fold(ink.clone(), |halo, _| blurred(&halo, size, reach));
        let strength = if voice.glows() { 420 } else { 330 };
        let thin = scale.round().max(1.0) as usize;
        let inked = |x: usize, y: usize| ink.get(y * size[0] + x).map_or(0, |ink| u32::from(*ink >> 7));
        let layers = (0..ink.len())
            .map(|at| {
                let (x, y) = (at % size[0], at / size[0]);
                let here = u32::from(ink[at] >> 7);
                let inner = if here == 0 || x < thin || y < thin {
                    0
                } else {
                    [(x - thin, y), (x + thin, y), (x, y - thin), (x, y + thin)]
                        .into_iter()
                        .map(|(x, y)| inked(x, y))
                        .min()
                        .unwrap_or(0)
                };
                let halo = ((u32::from(halo[at]) * strength) >> 15).min(255);
                here << 16 | here.saturating_sub(inner) << 8 | halo
            })
            .collect();
        Self {
            size,
            pad: pad as f32,
            layers,
            cuts: spelled.cuts.clone(),
        }
    }

    fn words(&self) -> [f32; 2] {
        self.size.map(|side| side as f32 - self.pad * 2.0)
    }
}

struct Piece {
    mask: Rc<Mask>,
    voice: Voice,
    from: f32,
    left: f32,
    width: f32,
    down: f32,
    row: usize,
    size: f32,
    born: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Exit {
    Cut,
    Flatten,
    Scatter,
    Fade,
}

struct Shot {
    line: usize,
    seed: usize,
    pieces: Vec<Piece>,
    middle: [f32; 2],
    turn: f32,
    exit: Exit,
    left: Option<f32>,
    backwards: bool,
    flashes: bool,
    throbs: bool,
}

impl Exit {
    fn lasts(self) -> f32 {
        match self {
            Self::Cut => 0.0,
            Self::Flatten => FLATTEN,
            Self::Scatter => SCATTER,
            Self::Fade => FADE,
        }
    }
}

#[derive(Clone, Debug)]
struct Draft {
    text: String,
    voice: Voice,
    joined: bool,
    from: f32,
    shot: usize,
}

struct Waiting {
    line: usize,
    drafts: VecDeque<Draft>,
    made: Vec<(Draft, Rc<Mask>)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    shot: usize,
    piece: usize,
    span: [f32; 2],
    middle: [f32; 2],
    stretch: [f32; 2],
    turn: f32,
    ink: f32,
    edge: f32,
    halo: f32,
    tinted: f32,
    block: bool,
    whole: bool,
}

pub struct Verse {
    pub size: [usize; 2],
    look: Look,
    scale: f32,
    widest: f32,
    tint: [u32; 3],
    shots: Vec<Shot>,
    current: Option<usize>,
    waiting: Option<Waiting>,
    drawn: Vec<(Pose, Part)>,
}

fn eased(share: f32) -> f32 {
    1.0 - (1.0 - share.clamp(0.0, 1.0)).powi(4)
}

fn chance(seed: usize) -> f32 {
    let mixed = (seed as u32).wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x85eb_ca6b);
    ((mixed ^ (mixed >> 13)) & 0xffff) as f32 / 65_535.0
}

fn reads_backwards(words: &str) -> bool {
    words
        .chars()
        .find(|letter| letter.is_alphabetic())
        .is_some_and(|letter| matches!(letter, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}'))
}

fn unspaced(letter: char) -> bool {
    matches!(letter, '\u{2e80}'..='\u{a4cf}' | '\u{f900}'..='\u{faff}' | '\u{ff66}'..='\u{ff9f}' | '\u{0e00}'..='\u{0eff}')
}

fn tokens(words: &str) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    for word in words.split_whitespace() {
        if word.chars().count() > 4
            && word
                .chars()
                .any(|letter| unspaced(letter) && !matches!(letter, '\u{0e00}'..='\u{0eff}'))
        {
            let letters: Vec<char> = word.chars().collect();
            for (at, part) in letters.chunks(3).enumerate() {
                found.push((part.iter().collect(), at > 0));
            }
        } else {
            found.push((word.to_owned(), false));
        }
    }
    found
}

fn halves(word: &str) -> Option<[&str; 2]> {
    let plain = word.len() >= 6 && word.bytes().all(|letter| letter.is_ascii_alphabetic());
    plain.then(|| {
        let letters = word.as_bytes();
        let sung = |at: usize| b"aeiouy".contains(&letters[at].to_ascii_lowercase());
        let middle = letters.len() / 2;
        let cut = [middle, middle + 1, middle - 1]
            .into_iter()
            .find(|at| sung(at - 1) && !sung(*at))
            .unwrap_or(middle);
        [&word[..cut], &word[cut..]]
    })
}

fn script(look: Look, words: &str) -> VecDeque<Draft> {
    let tokens = tokens(words);
    let whole = tokens.iter().map(|(word, _)| word.chars().count()).sum::<usize>().max(1) as f32;
    let count = |word: &str| word.chars().count();
    let (mut sung, mut shot, mut letters, mut held) = (0, 0, 0, 0);
    let mut drafts = VecDeque::with_capacity(tokens.len() + 2);
    let key = |from: usize| {
        let group = &tokens[from..(from + 6).min(tokens.len())];
        let best = group
            .iter()
            .enumerate()
            .skip(usize::from(group.len() > 2))
            .max_by_key(|(at, (word, _))| (count(word), *at))?;
        (count(&best.1.0) >= 4 && group.len() > 1).then_some(from + best.0)
    };
    let mut heavy = if look == Look::Pulse { key(0) } else { None };
    for (at, (word, joined)) in tokens.iter().enumerate() {
        let from = sung as f32 / whole;
        let long = count(word);
        sung += long;
        let mut add = |text: String, voice: Voice, joined: bool, from: f32, shot: usize| {
            drafts.push_back(Draft {
                text,
                voice,
                joined,
                from,
                shot,
            });
        };
        match look {
            Look::Slam => {
                if held > 0 && !joined && (held >= 4 || letters + long > 15) {
                    (shot, letters, held) = (shot + 1, 0, 0);
                }
                let trimmed = word.trim_matches(|letter| matches!(letter, ',' | '.' | ';' | ':' | '"' | '(' | ')'));
                let text = if trimmed.is_empty() { word } else { trimmed };
                add(text.to_uppercase(), Voice::Loud, *joined, from, shot);
            }
            Look::Whisper | Look::Glow => {
                let most = if look == Look::Glow { 24 } else { 22 };
                if held > 0 && !joined && letters + long + held > most {
                    (shot, letters, held) = (shot + 1, 0, 0);
                }
                let text = word.to_lowercase();
                match halves(&text).filter(|_| look == Look::Glow) {
                    Some([one, other]) => {
                        add(one.to_owned(), Voice::Soft, *joined, from, shot);
                        add(other.to_owned(), Voice::Soft, true, from + one.len() as f32 / whole, shot);
                    }
                    None => add(
                        text,
                        if look == Look::Glow { Voice::Soft } else { Voice::Plain },
                        *joined,
                        from,
                        shot,
                    ),
                }
            }
            Look::Pulse => {
                if heavy == Some(at) {
                    shot += usize::from(held > 0);
                    add(word.to_lowercase(), Voice::Heavy, false, from, shot);
                    (shot, letters, held) = (shot + 1, 0, 0);
                    heavy = key(at + 1);
                    continue;
                }
                if held > 0 && !joined && letters + long + held > 24 {
                    (shot, letters, held) = (shot + 1, 0, 0);
                }
                add(word.to_lowercase(), Voice::Plain, *joined, from, shot);
            }
        }
        (letters, held) = (letters + long, held + 1);
    }
    drafts
}

impl Verse {
    pub fn new(look: Look, widest: f32, scale: f32, tint: Color32) -> Self {
        let size = [widest.min(WIDEST) + EDGE * 2.0, TALLEST + EDGE * 2.0].map(|side| (side * scale).ceil() as usize);
        let mut verse = Self {
            size,
            look,
            scale,
            widest: widest.min(WIDEST) * scale,
            tint: [255; 3],
            shots: Vec::new(),
            current: None,
            waiting: None,
            drawn: Vec::new(),
        };
        verse.dress(tint);
        verse
    }

    pub fn dress(&mut self, tint: Color32) {
        let inks = [tint.r(), tint.g(), tint.b()].map(f32::from);
        let brightest = inks.into_iter().fold(1.0, f32::max);
        self.tint = inks.map(|ink| (ink / brightest * 205.0 + 50.0) as u32);
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn empty(&self) -> bool {
        self.shots.is_empty() && self.drawn.is_empty()
    }

    fn leave(&mut self, now: f32, hurried: bool) {
        for shot in &mut self.shots {
            if shot.left.is_none() {
                shot.left = Some(now);
                if self.look != Look::Slam {
                    shot.exit = if hurried && self.look != Look::Whisper {
                        Exit::Cut
                    } else {
                        Exit::Fade
                    };
                }
            }
        }
    }

    pub fn hide(&mut self, now: f32) {
        if self.current.take().is_some() {
            self.leave(now, false);
        }
    }

    pub fn prepare(&mut self, line: usize, words: &str, spell: &mut dyn FnMut(&str, Voice) -> Spelled) -> bool {
        let mut waiting = self
            .waiting
            .take()
            .filter(|waiting| waiting.line == line)
            .unwrap_or_else(|| Waiting {
                line,
                drafts: script(self.look, words),
                made: Vec::new(),
            });
        if let Some(draft) = waiting.drafts.pop_front() {
            let known = waiting
                .made
                .iter()
                .find(|(made, _)| (&made.text, made.voice) == (&draft.text, draft.voice))
                .map(|(_, mask)| mask.clone());
            let mask = known.unwrap_or_else(|| Rc::new(Mask::of(&spell(&draft.text, draft.voice), draft.voice, self.scale)));
            waiting.made.push((draft, mask));
        }
        let more = !waiting.drafts.is_empty();
        self.waiting = Some(waiting);
        more
    }

    pub fn show(&mut self, now: f32, line: usize, words: &str, spell: &mut dyn FnMut(&str, Voice) -> Spelled) {
        while self.prepare(line, words, spell) {}
        self.leave(now, true);
        let made = self.waiting.take().map_or_else(Vec::new, |waiting| waiting.made);
        let backwards = reads_backwards(words);
        let mut groups: Vec<Vec<(Draft, Rc<Mask>)>> = Vec::new();
        for (draft, mask) in made {
            if groups.last().is_none_or(|group| group[0].0.shot != draft.shot) {
                groups.push(Vec::new());
            }
            if let Some(group) = groups.last_mut() {
                group.push((draft, mask));
            }
        }
        let last = groups.len().saturating_sub(1);
        for (at, group) in groups.into_iter().enumerate() {
            let shot = self.arrange(line, at, at == last, group, backwards);
            self.shots.push(shot);
        }
        self.current = Some(line);
    }

    fn arrange(&self, line: usize, at: usize, last: bool, group: Vec<(Draft, Rc<Mask>)>, backwards: bool) -> Shot {
        let seed = line * 7 + at;
        let spoken = group.iter().filter(|(draft, _)| !draft.joined).count();
        let split = match self.look {
            Look::Slam if spoken >= 3 => group.len() / 2,
            _ => group.len(),
        };
        let room = if self.look == Look::Whisper {
            self.widest * 0.47
        } else {
            self.widest
        };
        let mut pieces = Vec::with_capacity(group.len());
        let rows = if split < group.len() { 2 } else { 1 };
        let mut heights = [0.0_f32; 2];
        for (row, height) in heights.iter_mut().enumerate().take(rows) {
            let members = if row == 0 { &group[..split] } else { &group[split..] };
            let wanted = match (self.look, rows, row) {
                (Look::Slam, 2, 0) => 0.76,
                (Look::Slam, 2, _) => 1.2,
                (Look::Slam, ..) => 1.16,
                _ => 1.0,
            };
            let mut pen = 0.0;
            let mut placed = Vec::with_capacity(members.len());
            for (draft, mask) in members {
                let em = draft.voice.size() * self.scale;
                if !draft.joined && !placed.is_empty() {
                    pen += draft.voice.gap() * em;
                } else if !placed.is_empty() {
                    pen += draft.voice.tracking() * em;
                }
                let wide = mask.words()[0];
                placed.push((pen, wide));
                pen += wide;
            }
            let size = wanted * (room / (pen * wanted).max(1.0)).min(1.0);
            *height = members.first().map_or(0.0, |(draft, _)| draft.voice.size() * self.scale * 0.98) * size;
            for ((draft, mask), (left, width)) in members.iter().zip(placed) {
                pieces.push(Piece {
                    mask: mask.clone(),
                    voice: draft.voice,
                    from: draft.from,
                    left: left * size,
                    width: width * size,
                    down: 0.0,
                    row,
                    size,
                    born: None,
                });
            }
        }
        let tall: f32 = heights.iter().sum();
        for piece in &mut pieces {
            piece.down = if piece.row == 0 {
                heights[0] / 2.0
            } else {
                heights[0] + heights[1] / 2.0
            } - tall / 2.0;
        }
        let wide = pieces.iter().map(|piece| piece.left + piece.width).fold(0.0, f32::max);
        let spare = ((self.widest - wide) / 2.0).max(0.0);
        let centre = self.size.map(|side| side as f32 / 2.0);
        let middle = match self.look {
            Look::Slam => [
                centre[0] + spare.min(self.widest * 0.2) * (chance(seed) * 2.0 - 1.0),
                centre[1] + 20.0 * self.scale * (chance(seed + 91) * 2.0 - 1.0),
            ],
            Look::Whisper => [
                centre[0] + self.widest * if line.is_multiple_of(2) { -0.26 } else { 0.26 },
                centre[1],
            ],
            _ => centre,
        };
        let throbs = pieces.first().is_some_and(|piece| piece.voice == Voice::Heavy) && line % 2 == 1;
        Shot {
            line,
            seed,
            middle,
            turn: if self.look == Look::Slam {
                [-0.055, 0.035, -0.02, 0.05][seed % 4]
            } else {
                0.0
            },
            exit: match self.look {
                Look::Slam if last => Exit::Scatter,
                Look::Slam => Exit::Flatten,
                _ if last => Exit::Fade,
                _ => Exit::Cut,
            },
            left: None,
            backwards,
            flashes: self.look == Look::Pulse && !throbs && at == 0 && line % 4 == 2 && pieces.len() > 2,
            throbs,
            pieces,
        }
    }

    pub fn next_change(&self, sung: f32) -> Option<f32> {
        self.shots
            .iter()
            .filter(|shot| Some(shot.line) == self.current)
            .flat_map(|shot| &shot.pieces)
            .filter(|piece| piece.born.is_none() && piece.from > sung)
            .map(|piece| piece.from)
            .min_by(f32::total_cmp)
    }

    pub fn moving(&self, now: f32) -> bool {
        self.shots.iter().any(|shot| {
            shot.left.is_some()
                || shot
                    .pieces
                    .iter()
                    .filter_map(|piece| Some((piece, piece.born?)))
                    .any(|(piece, born)| now < born + self.settles(shot, piece) + 0.02)
        })
    }

    fn settles(&self, shot: &Shot, piece: &Piece) -> f32 {
        match piece.voice {
            Voice::Loud => SLAM + DIP,
            Voice::Soft => FLARE,
            Voice::Heavy if shot.throbs => DROP + THROB * THROBS,
            Voice::Heavy => DROP + DROP_APART * piece.mask.cuts.len() as f32,
            Voice::Plain if shot.flashes => FLASH,
            Voice::Plain => 0.0,
        }
    }

    fn half_width(&self, shot: &Shot, row: usize, now: f32) -> f32 {
        let edge = |piece: &Piece| piece.left + piece.width;
        let mut born = shot
            .pieces
            .iter()
            .filter(|piece| piece.row == row)
            .filter_map(|piece| Some((edge(piece), piece.born?)))
            .collect::<Vec<_>>();
        let Some((whole, at)) = born.pop() else { return 0.0 };
        let Some((before, _)) = born.last().copied() else {
            return whole / 2.0;
        };
        let lasts = match self.look {
            Look::Slam => SLAM,
            Look::Glow => WIDEN,
            Look::Whisper | Look::Pulse => return whole / 2.0,
        };
        (before + (whole - before) * eased((now - at) / lasts)) / 2.0
    }

    fn poses(&self, now: f32) -> Vec<Pose> {
        let mut poses = Vec::new();
        for (at, shot) in self.shots.iter().enumerate() {
            let gone = shot.left.map(|left| ((now - left) / shot.exit.lasts().max(0.001)).clamp(0.0, 1.0));
            let halves = [0, 1].map(|row| self.half_width(shot, row, now));
            let (sin, cos) = shot.turn.sin_cos();
            for (index, piece) in shot.pieces.iter().enumerate() {
                let Some(born) = piece.born else { continue };
                let age = (now - born).max(0.0);
                let along = piece.left + piece.width / 2.0 - halves[piece.row];
                let along = if shot.backwards { -along } else { along };
                let mut pose = Pose {
                    shot: at,
                    piece: index,
                    span: [0.0, piece.mask.size[0] as f32],
                    middle: [
                        shot.middle[0] + along * cos - piece.down * sin,
                        shot.middle[1] + along * sin + piece.down * cos,
                    ],
                    stretch: [piece.size; 2],
                    turn: shot.turn,
                    ink: 1.0,
                    edge: 0.0,
                    halo: 1.0,
                    tinted: 0.0,
                    block: false,
                    whole: true,
                };
                match piece.voice {
                    Voice::Loud => self.slam(&mut pose, piece, age, index + shot.seed),
                    Voice::Soft => {
                        let lit = eased(age / KINDLE);
                        pose.ink = lit;
                        pose.halo = lit * (1.0 + 0.9 * (1.0 - (age / FLARE).min(1.0)).powi(2));
                        pose.stretch = pose.stretch.map(|side| side * (0.96 + 0.04 * lit));
                    }
                    Voice::Plain => {
                        pose.block = shot.flashes && index + 1 == shot.pieces.len() && age < FLASH;
                    }
                    Voice::Heavy if shot.throbs => {
                        let beat = age / THROB;
                        pose.stretch = pose
                            .stretch
                            .map(|side| side * (1.0 + 0.3 * (1.0 - beat.fract()).powi(3) * f32::from(beat < THROBS)));
                        (pose.ink, pose.edge) = (0.42, 0.95);
                    }
                    Voice::Heavy => {}
                }
                match (gone, piece.voice) {
                    (None, Voice::Heavy) if !shot.throbs && age < self.settles(shot, piece) => {
                        fall(&mut poses, pose, piece, age);
                    }
                    (None, _) => poses.push(pose),
                    (Some(gone), _) => match shot.exit {
                        Exit::Cut => {}
                        Exit::Fade => {
                            let light = (1.0 - gone).powf(1.4);
                            (pose.ink, pose.edge, pose.halo) = (pose.ink * light, pose.edge * light, pose.halo * light);
                            poses.push(pose);
                        }
                        Exit::Flatten => {
                            let gone = gone * gone;
                            let wide = 1.0 + gone * 1.1;
                            pose.middle[0] = shot.middle[0] + (pose.middle[0] - shot.middle[0]) * wide;
                            pose.stretch = [pose.stretch[0] * wide, pose.stretch[1] * (1.0 - gone * 0.86)];
                            (pose.ink, pose.halo) = (1.0 - gone * 0.55, 1.0 - gone);
                            poses.push(pose);
                        }
                        Exit::Scatter => scatter(&mut poses, pose, piece, gone, self.scale, shot.seed * 13 + index),
                    },
                }
            }
        }
        poses.retain(|pose| pose.ink > 0.01 || pose.halo > 0.01);
        poses
    }

    fn slam(&self, pose: &mut Pose, piece: &Piece, age: f32, seed: usize) {
        let largest = (self.widest * 1.05 / piece.width.max(1.0)).clamp(1.0, SLAM_FROM);
        let tallest = (self.size[1] as f32 * 0.8 / (piece.voice.size() * self.scale * piece.size)).clamp(1.0, SLAM_FROM);
        let from = match seed % 3 {
            0 => [largest.min(tallest); 2],
            1 => [1.0, tallest],
            _ => [largest, 0.45],
        };
        let landed = eased(age / SLAM);
        let dip = ((age - SLAM) / DIP).clamp(0.0, 1.0);
        let squash = -0.05 * (dip * TAU / 2.0).sin();
        for (stretch, from) in pose.stretch.iter_mut().zip(from) {
            *stretch *= from + (1.0 - from) * landed + squash;
        }
        pose.ink = (age / 0.03).clamp(0.35, 1.0);
        pose.halo = landed;
    }

    fn born(&mut self, now: f32, sung: f32) {
        let current = self.current;
        let mut latest = None;
        for (at, shot) in self.shots.iter_mut().enumerate() {
            if Some(shot.line) != current || shot.left.is_some() {
                continue;
            }
            for piece in &mut shot.pieces {
                if piece.born.is_none() && sung >= piece.from {
                    piece.born = Some(now);
                }
            }
            if shot.pieces.iter().any(|piece| piece.born.is_some()) {
                latest = Some(at);
            }
        }
        if let Some(latest) = latest {
            for shot in &mut self.shots[..latest] {
                if Some(shot.line) == current {
                    shot.left.get_or_insert(now);
                }
            }
        }
        self.shots
            .retain(|shot| shot.left.is_none_or(|left| now < left + shot.exit.lasts()));
    }

    pub fn paint(&mut self, canvas: &mut Canvas, now: f32, sung: f32) -> Option<Part> {
        self.born(now, sung);
        let next: Vec<(Pose, Part)> = self
            .poses(now)
            .into_iter()
            .map(|pose| (pose, self.covers(&pose, 0.0)))
            .filter(|(_, part)| part.left < part.right && part.top < part.bottom)
            .collect();
        let same = next.len() == self.drawn.len();
        let changed = next
            .iter()
            .enumerate()
            .filter(|(at, one)| !same || self.drawn[*at] != **one)
            .chain(self.drawn.iter().enumerate().filter(|(at, one)| !same || next[*at] != **one))
            .map(|(_, (_, part))| *part)
            .reduce(Part::with);
        self.drawn = next;
        let part = changed?;
        for row in canvas.pixels.chunks_exact_mut(canvas.width).take(part.bottom).skip(part.top) {
            row[part.left..part.right].fill([0; 4]);
        }
        for glowing in [true, false] {
            for (pose, whole) in &self.drawn {
                let piece = &self.shots[pose.shot].pieces[pose.piece];
                let area = if glowing { *whole } else { self.covers(pose, piece.mask.pad - 1.0) };
                let area = Part {
                    left: area.left.max(part.left),
                    top: area.top.max(part.top),
                    right: area.right.min(part.right),
                    bottom: area.bottom.min(part.bottom),
                };
                if area.left < area.right && area.top < area.bottom {
                    self.put(canvas, piece, pose, area, glowing);
                }
            }
        }
        Some(part)
    }

    fn covers(&self, pose: &Pose, inset: f32) -> Part {
        let mask = &self.shots[pose.shot].pieces[pose.piece].mask;
        let half = [
            ((pose.span[1] - pose.span[0]) / 2.0 - if pose.whole { inset } else { 0.0 }) * pose.stretch[0],
            (mask.size[1] as f32 / 2.0 - inset) * pose.stretch[1],
        ];
        let (sin, cos) = pose.turn.sin_cos();
        let reach = [
            half[0] * cos.abs() + half[1] * sin.abs() + 1.5,
            half[0] * sin.abs() + half[1] * cos.abs() + 1.5,
        ];
        let inside = |at: f32, side: usize| at.clamp(0.0, self.size[side] as f32) as usize;
        Part {
            left: inside((pose.middle[0] - reach[0]).floor(), 0),
            top: inside((pose.middle[1] - reach[1]).floor(), 1),
            right: inside((pose.middle[0] + reach[0]).ceil(), 0),
            bottom: inside((pose.middle[1] + reach[1]).ceil(), 1),
        }
    }

    fn put(&self, canvas: &mut Canvas, piece: &Piece, pose: &Pose, area: Part, glowing: bool) {
        let mask = &piece.mask;
        let bright = piece.voice.glows();
        let white = |share: f32| [2, 1, 0].map(|side| (255.0 + (self.tint[side] as f32 - 255.0) * share) as u32);
        let level = |share: f32| (share.clamp(0.0, 1.0) * 256.0) as u32;
        let (halo_ink, halo) = if bright {
            (white(0.25 + pose.tinted * 0.75), level(pose.halo * 0.5))
        } else {
            ([14, 6, 4], level(pose.halo * 0.72 * pose.ink.max(0.5)))
        };
        let (ink, edge, color) = (level(pose.ink), level(pose.edge), white(pose.tinted));
        if glowing && (halo == 0 || pose.block) {
            return;
        }
        let still = pose.turn == 0.0 && pose.stretch == [1.0; 2];
        let (sin, cos) = pose.turn.sin_cos();
        let centre = [(pose.span[0] + pose.span[1]) / 2.0, mask.size[1] as f32 / 2.0];
        let mut middle = pose.middle;
        if still {
            middle = [0, 1].map(|side| (pose.middle[side] - centre[side]).round() + centre[side]);
        }
        let steps = [cos / pose.stretch[0], -sin / pose.stretch[1]].map(|step| (step * 65_536.0) as i64);
        let [width, height] = mask.size;
        let (from, to) = ((pose.span[0] * 65_536.0) as i64, (pose.span[1] * 65_536.0) as i64);
        for y in area.top..area.bottom {
            let down = y as f32 + 0.5 - middle[1];
            let across = area.left as f32 + 0.5 - middle[0];
            let mut source = [
                (across * cos + down * sin) / pose.stretch[0] + centre[0] - 0.5,
                (down * cos - across * sin) / pose.stretch[1] + centre[1] - 0.5,
            ]
            .map(|at| (f64::from(at) * 65_536.0) as i64);
            for onto in &mut canvas.pixels[y * canvas.width..][area.left..area.right] {
                let [x, line] = source;
                source = [x + steps[0], line + steps[1]];
                let (column, row) = (x >> 16, line >> 16);
                if x < from || x >= to || row < 0 || column < 0 || row >= height as i64 || column >= width as i64 {
                    continue;
                }
                let (column, row) = (column as usize, row as usize);
                if pose.block {
                    let pad = mask.pad as usize;
                    let tall = height - pad * 2;
                    if column >= pad && column + pad < width && row >= pad + tall / 5 && row + pad + tall / 6 < height {
                        *onto = [255; 4];
                    }
                    continue;
                }
                let at = row * width + column;
                let layers = if still {
                    mask.layers[at]
                } else {
                    let right = usize::from(column + 1 < width);
                    let below = if row + 1 < height { width } else { 0 };
                    let around = [at, at + right, at + below, at + below + right].map(|at| mask.layers[at]);
                    if around == [0; 4] {
                        continue;
                    }
                    let (beside, under) = (((x >> 8) & 255) as u32, ((line >> 8) & 255) as u32);
                    crate::stage::between(
                        crate::stage::between(around[0], around[1], beside),
                        crate::stage::between(around[2], around[3], beside),
                        under,
                    )
                };
                let (cover, color) = if glowing {
                    (((layers & 255) * halo) >> 8, halo_ink)
                } else {
                    let filled = (((layers >> 16) & 255) * ink) >> 8;
                    let lined = (((layers >> 8) & 255) * edge) >> 8;
                    (filled.max(lined), color)
                };
                if cover == 0 {
                    continue;
                }
                let inks = [color[0], color[1], color[2], 255];
                for (side, ink) in onto.iter_mut().zip(inks) {
                    *side = (crate::stage::part_of(ink, cover) + crate::stage::part_of(u32::from(*side), 255 - cover)).min(255) as u8;
                }
            }
        }
    }
}

fn letters(piece: &Piece) -> Vec<[f32; 2]> {
    let (pad, cuts) = (piece.mask.pad, &piece.mask.cuts);
    let ends = cuts.iter().skip(1).copied().chain([piece.mask.words()[0]]);
    cuts.iter().zip(ends).map(|(from, to)| [pad + from, pad + to]).collect()
}

fn letter(pose: Pose, piece: &Piece, span: [f32; 2]) -> Pose {
    let away = ((span[0] + span[1] - piece.mask.size[0] as f32) / 2.0) * pose.stretch[0];
    let (sin, cos) = pose.turn.sin_cos();
    Pose {
        whole: false,
        span,
        middle: [pose.middle[0] + away * cos, pose.middle[1] + away * sin],
        ..pose
    }
}

fn fall(poses: &mut Vec<Pose>, pose: Pose, piece: &Piece, age: f32) {
    for (at, span) in letters(piece).into_iter().enumerate() {
        let landed = eased((age - at as f32 * DROP_APART) / DROP);
        if landed > 0.0 {
            let mut pose = letter(pose, piece, span);
            pose.stretch[1] *= 1.0 + 1.1 * (1.0 - landed);
            pose.ink = 0.3 + 0.7 * landed;
            pose.halo = landed;
            poses.push(pose);
        }
    }
}

fn scatter(poses: &mut Vec<Pose>, pose: Pose, piece: &Piece, gone: f32, scale: f32, seed: usize) {
    let flown = eased(gone);
    for (at, span) in letters(piece).into_iter().enumerate() {
        let seed = seed * 31 + at * 7;
        let (way, reach) = (chance(seed) * TAU, (46.0 + 80.0 * chance(seed + 3)) * scale * flown);
        let mut pose = letter(pose, piece, span);
        pose.middle = [pose.middle[0] + way.cos() * reach * 1.5, pose.middle[1] + way.sin() * reach * 0.8];
        pose.turn += (chance(seed + 5) - 0.5) * 5.0 * flown;
        pose.stretch = pose.stretch.map(|side| side * (1.0 - 0.45 * flown));
        pose.ink = (1.0 - gone).powf(1.2) * 0.9;
        pose.halo = 0.0;
        pose.tinted = (gone * 5.0).min(1.0);
        poses.push(pose);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::ColorImage;

    const LINES: [&str; 3] = [
        "the harbour lights are low tonight",
        "leave the porch light burning",
        "the tide will do the rest",
    ];
    const LOOKS: [Look; 4] = [Look::Slam, Look::Whisper, Look::Pulse, Look::Glow];

    fn fresh(look: Look, scale: f32) -> (Verse, Vec<[u8; 4]>) {
        let verse = Verse::new(look, WIDEST, scale, Color32::from_rgb(240, 90, 70));
        let pixels = vec![[0; 4]; verse.size[0] * verse.size[1]];
        (verse, pixels)
    }

    fn blocks(scale: f32) -> impl FnMut(&str, Voice) -> Spelled {
        move |word, voice| {
            let one = voice.size() * scale * 0.5;
            let count = word.chars().count().max(1);
            Spelled {
                ink: ColorImage::filled(
                    [(one * count as f32) as usize, (voice.size() * scale * 1.2) as usize],
                    Color32::WHITE,
                ),
                cuts: (0..count).map(|at| at as f32 * one).collect(),
            }
        }
    }

    fn play(verse: &mut Verse, pixels: &mut [[u8; 4]], from: f32, seconds: f32, sung: [f32; 2]) -> usize {
        let width = verse.size[0];
        let frames = (seconds * 60.0) as usize;
        (0..frames)
            .filter(|frame| {
                let share = *frame as f32 / frames as f32;
                let sung = sung[0] + (sung[1] - sung[0]) * share;
                verse
                    .paint(&mut Canvas { pixels, width }, from + *frame as f32 / 60.0, sung)
                    .is_some()
            })
            .count()
    }

    #[test]
    fn words_come_one_by_one_and_nothing_is_painted_between_them() {
        for look in LOOKS {
            let (mut verse, mut pixels) = fresh(look, 1.0);
            verse.show(0.0, 0, LINES[0], &mut blocks(1.0));
            play(&mut verse, &mut pixels, 0.0, 2.0, [0.0, 0.0]);
            assert!(!verse.moving(2.0) && pixels.iter().any(|pixel| pixel[3] > 180), "{look:?}");
            assert_eq!(play(&mut verse, &mut pixels, 2.0, 1.0, [0.0, 0.0]), 0, "{look:?}");
            let next = verse.next_change(0.0).unwrap();
            assert!(next > 0.0 && next < 0.5);
            play(&mut verse, &mut pixels, 3.0, 3.0, [next, 1.0]);
            assert_eq!(verse.next_change(1.0), None);
            play(&mut verse, &mut pixels, 6.0, 2.0, [1.0, 1.0]);
            assert!(!verse.moving(8.0));
            verse.hide(8.0);
            play(&mut verse, &mut pixels, 8.0, 1.0, [1.0, 1.0]);
            assert!(
                verse.empty() && !verse.moving(9.0) && pixels.iter().all(|pixel| *pixel == [0; 4]),
                "{look:?}"
            );
        }
    }

    #[test]
    fn jumping_around_never_piles_up_and_colours_stay_valid() {
        for look in LOOKS {
            for scale in [0.7, 1.2] {
                let (mut verse, mut pixels) = fresh(look, scale);
                for jump in 0..24_usize {
                    let line = jump * 7 % 11;
                    verse.show(jump as f32 * 0.1, line, LINES[line % 3], &mut blocks(scale));
                    play(&mut verse, &mut pixels, jump as f32 * 0.1, 0.1, [0.0, 1.0]);
                    assert!(verse.shots.len() < 40);
                }
                assert!(pixels.iter().all(|pixel| pixel[..3].iter().all(|ink| *ink <= pixel[3])), "{look:?}");
                verse.hide(2.4);
                play(&mut verse, &mut pixels, 2.4, 1.0, [1.0, 1.0]);
                assert!(verse.empty() && pixels.iter().all(|pixel| *pixel == [0; 4]), "{look:?} {scale}");
            }
        }
    }

    #[test]
    fn every_kind_of_line_keeps_all_its_words_in_order() {
        for look in LOOKS {
            for line in [
                LINES[0],
                "a",
                "woah, oh (ooh)",
                "さくらさくら 夜の雨",
                "مرحبا يا صديقي",
                &"w".repeat(300),
            ] {
                let drafts = script(look, line);
                let letters = |text: &str| {
                    text.to_lowercase()
                        .chars()
                        .filter(|letter| letter.is_alphabetic())
                        .collect::<String>()
                };
                let said: String = drafts.iter().map(|draft| letters(&draft.text)).collect();
                assert_eq!(said, letters(line), "{look:?}");
                assert!(
                    drafts
                        .iter()
                        .zip(drafts.iter().skip(1))
                        .all(|(one, next)| one.from <= next.from && one.shot <= next.shot)
                );
                let (mut verse, mut pixels) = fresh(look, 1.0);
                verse.show(0.0, 0, line, &mut blocks(1.0));
                play(&mut verse, &mut pixels, 0.0, 1.0, [0.0, 1.0]);
            }
        }
        assert!(script(Look::Glow, "").is_empty());
        assert_eq!(halves("miracle").map(|parts| parts.concat()), Some("miracle".to_owned()));
        assert!(reads_backwards("(مرحبا)") && !reads_backwards("hello مرحبا"));
    }

    #[test]
    #[ignore = "writes pictures and speeds, run it in release"]
    fn show_it() {
        let folder = std::env::var("SIGN_OUT").unwrap();
        let ctx = crate::lettering::page();
        let scale: f32 = std::env::var("VERSE_SCALE").map_or(2.0, |scale| scale.parse().unwrap());
        let mut spell =
            |word: &str, voice: Voice| crate::popup::spelled(&ctx, word, crate::lettering::verse_font(voice), scale, voice.tracking());
        for look in LOOKS {
            let (mut verse, mut pixels) = fresh(look, scale);
            let (mut shot, mut painted, mut spent, mut slowest) = (0, 0, 0.0, 0.0_f64);
            for turn in 0..LINES.len() * 2 {
                let start = turn as f32 * 2.8;
                let begun = std::time::Instant::now();
                verse.show(start, turn, LINES[turn % LINES.len()], &mut spell);
                let made = begun.elapsed().as_secs_f64() * 1000.0;
                for frame in 0..168 {
                    let now = start + frame as f32 / 60.0;
                    let width = verse.size[0];
                    let begun = std::time::Instant::now();
                    let changed = verse.paint(
                        &mut Canvas {
                            pixels: &mut pixels,
                            width,
                        },
                        now,
                        (frame as f32 / 130.0).min(1.0),
                    );
                    let took = begun.elapsed().as_secs_f64() * 1000.0;
                    if changed.is_some() {
                        (painted, spent, slowest) = (painted + 1, spent + took, slowest.max(took));
                    }
                    if turn >= LINES.len() && frame % 4 == 3 {
                        let picture = image::RgbaImage::from_fn(width as u32, verse.size[1] as u32, |x, y| {
                            let [blue, green, red, all] = pixels[y as usize * width + x as usize].map(u32::from);
                            let straight = |ink: u32| (ink * 255 / all.max(1)).min(255) as u8;
                            image::Rgba([straight(red), straight(green), straight(blue), all as u8])
                        });
                        let name = format!("{look:?}").to_lowercase();
                        picture.save(format!("{folder}/{name}-{shot:03}.png")).unwrap();
                        shot += 1;
                    }
                }
                println!("{look:?} line {turn} made in {made:.1} ms");
            }
            println!(
                "{look:?}: {painted} of {} frames painted, {:.2} ms each, slowest {slowest:.2} ms",
                LINES.len() * 2 * 168,
                spent / painted as f64
            );
        }
    }
}
