use crate::stage::{Canvas, Part, blurred};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

static LETTERS: &[u8] = include_bytes!("../assets/neon/letters.pack");
const SOURCE_CAP: f32 = 150.0;
const STEP: f32 = 0.97;
const RAIL: char = '_';
const TRACKING: f32 = 0.075;
const WORD_GAP: f32 = 0.34;
const RAIL_ENDS: f32 = 0.16;
const BLOCK: f32 = 430.0;
const TALLEST: f32 = 66.0;
const MOST_ROWS: usize = 3;
const ROW_GAP: f32 = 15.0;
const EDGE: f32 = 30.0;
const HALO: f32 = 0.42;
const BRIGHTEST: f32 = 3.2;
const FULL: f32 = 32_640.0;
const PINK: [f32; 3] = [1.0, 0.03, 0.27];
const CYAN: [f32; 3] = [0.015, 0.66, 1.0];
const ASLEEP: [f32; 3] = [0.13, 0.12, 0.17];
const COME: f32 = 0.3;
const GO: f32 = 0.2;
const WARM_UP: f32 = 0.24;
const COOL_DOWN: f32 = 0.35;

struct Letter {
    advance: f32,
    left: f32,
    top: f32,
    whole: Picture,
    small: Picture,
}

struct Picture {
    size: [usize; 2],
    metal: Vec<[u8; 4]>,
    light: Vec<u8>,
}

impl Picture {
    fn half(&self) -> Self {
        let size = self.size.map(|side| side.div_ceil(2));
        let around = |x: usize, y: usize| {
            [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| {
                let (x, y) = ((x * 2 + dx).min(self.size[0] - 1), (y * 2 + dy).min(self.size[1] - 1));
                y * self.size[0] + x
            })
        };
        let spots = || (0..size[1]).flat_map(|y| (0..size[0]).map(move |x| (x, y)));
        let metal = spots().map(|(x, y)| {
            let four = around(x, y).map(|at| self.metal[at].map(u32::from));
            let solid: u32 = four.iter().map(|one| one[3]).sum();
            let ink = |side: usize| (four.iter().map(|one| one[side] * one[3]).sum::<u32>() / solid.max(1)) as u8;
            [ink(0), ink(1), ink(2), (solid / 4) as u8]
        });
        let light = spots().map(|(x, y)| {
            let squares: f32 = around(x, y).iter().map(|at| f32::from(self.light[*at]).powi(2)).sum();
            (squares / 4.0).sqrt() as u8
        });
        Self {
            size,
            metal: metal.collect(),
            light: light.collect(),
        }
    }
}

struct Packed {
    advance: f32,
    left: f32,
    top: f32,
    metal: &'static [u8],
    light: &'static [u8],
}

fn take<const N: usize>(from: &mut &'static [u8]) -> Option<[u8; N]> {
    let (first, rest) = from.split_first_chunk::<N>()?;
    *from = rest;
    Some(*first)
}

fn unpack() -> Option<HashMap<char, Packed>> {
    let mut rest = LETTERS;
    let count = u32::from_le_bytes(take(&mut rest)?);
    let mut letters = HashMap::with_capacity(count as usize);
    for _ in 0..count {
        let letter = char::from_u32(u32::from_le_bytes(take(&mut rest)?))?;
        let [advance, left, top] = [take(&mut rest)?, take(&mut rest)?, take(&mut rest)?].map(f32::from_le_bytes);
        let _size: [u8; 4] = take(&mut rest)?;
        let [metal, light] = [take(&mut rest)?, take(&mut rest)?].map(|length| u32::from_le_bytes(length) as usize);
        let (metal, after) = rest.split_at_checked(metal)?;
        let (light, after) = after.split_at_checked(light)?;
        rest = after;
        letters.insert(
            letter,
            Packed {
                advance,
                left,
                top,
                metal,
                light,
            },
        );
    }
    Some(letters)
}

fn plain(letter: char) -> Option<char> {
    Some(match letter {
        '’' | '‘' | '`' | '´' => '\'',
        '“' | '”' | '«' | '»' => return None,
        '–' | '—' | '‐' | '‑' => '-',
        'À'..='Å' | 'à'..='å' | 'Ā' | 'ā' | 'Ă' | 'ă' | 'Ą' | 'ą' => 'A',
        'Ç' | 'ç' | 'Ć'..='č' => 'C',
        'Ď'..='đ' | 'Ð' | 'ð' => 'D',
        'È'..='Ë' | 'è'..='ë' | 'Ē'..='ě' => 'E',
        'Ĝ'..='ģ' => 'G',
        'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ'..='ı' => 'I',
        'Ł' | 'ł' | 'Ĺ'..='ŀ' => 'L',
        'Ñ' | 'ñ' | 'Ń'..='ň' => 'N',
        'Ò'..='Ö' | 'ò'..='ö' | 'Ø' | 'ø' | 'Ō'..='ő' => 'O',
        'Ŕ'..='ř' => 'R',
        'Ś'..='š' | 'Ș' | 'ș' => 'S',
        'Ţ'..='ŧ' | 'Ț' | 'ț' => 'T',
        'Ù'..='Ü' | 'ù'..='ü' | 'Ũ'..='ų' => 'U',
        'Ý' | 'ý' | 'ÿ' | 'Ÿ' => 'Y',
        'Ź'..='ž' => 'Z',
        _ => letter.to_ascii_uppercase(),
    })
}

fn spelled(line: &str, known: impl Fn(char) -> bool) -> Option<Vec<String>> {
    let mut words = Vec::new();
    for word in line.split_whitespace() {
        let mut shown = String::with_capacity(word.len());
        for letter in word.chars().filter_map(plain) {
            if letter != RAIL && known(letter) {
                shown.push(letter);
            } else if letter.is_alphanumeric() {
                return None;
            }
        }
        if shown.chars().any(char::is_alphanumeric) {
            words.push(shown);
        }
    }
    Some(words)
}

pub fn can_show<'a>(mut lines: impl Iterator<Item = &'a str>) -> bool {
    unpack().is_some_and(|letters| lines.all(|line| spelled(line, |letter| letters.contains_key(&letter)).is_some()))
}

struct Case {
    packed: HashMap<char, Packed>,
    ready: HashMap<char, Rc<Letter>>,
}

impl Case {
    fn letter(&mut self, letter: char) -> Option<Rc<Letter>> {
        if let Some(ready) = self.ready.get(&letter) {
            return Some(ready.clone());
        }
        let packed = self.packed.get(&letter)?;
        let picture = |bytes| image::load_from_memory_with_format(bytes, image::ImageFormat::WebP).ok();
        let (metal, light) = (picture(packed.metal)?.into_rgba8(), picture(packed.light)?.into_rgb8());
        let whole = Picture {
            size: [
                metal.width().min(light.width()) as usize,
                metal.height().min(light.height()) as usize,
            ],
            metal: metal.pixels().map(|pixel| pixel.0).collect(),
            light: light.pixels().map(|pixel| pixel.0[1]).collect(),
        };
        let ready = Rc::new(Letter {
            advance: packed.advance,
            left: packed.left,
            top: packed.top,
            small: whole.half(),
            whole,
        });
        self.ready.insert(letter, ready.clone());
        Some(ready)
    }
}

struct Tones {
    linear: [f32; 256],
    light: [f32; 256],
    shown: Vec<u8>,
}

impl Tones {
    const STEPS: f32 = 256.0;

    fn new() -> Self {
        Self {
            linear: std::array::from_fn(|at| (at as f32 / 255.0).powf(2.2)),
            light: std::array::from_fn(|at| (at as f32 / 255.0).powi(2) * BRIGHTEST),
            shown: (0..=(6.0 * Self::STEPS) as usize)
                .map(|at| ((1.0 - (-1.3 * at as f32 / Self::STEPS).exp()).powf(1.0 / 2.2) * 255.0 + 0.5) as u8)
                .collect(),
        }
    }

    fn show(&self, color: [f32; 3]) -> [f32; 3] {
        let peak = color.into_iter().fold(0.0, f32::max);
        let white = if peak > 1.3 {
            ((peak - 1.3) / 4.6).min(1.0).powf(0.85)
        } else {
            0.0
        };
        color.map(|side| {
            let side = side + (peak - side) * white;
            f32::from(self.shown[((side * Self::STEPS) as usize).min(self.shown.len() - 1)])
        })
    }
}

struct Word {
    left: i32,
    top: i32,
    size: [usize; 2],
    faces: [Vec<[u8; 4]>; 3],
    from: f32,
    to: f32,
}

struct Draft {
    letters: Vec<Rc<Letter>>,
    cap: f32,
    floor: f32,
    start: f32,
    pen: f32,
    rail: [f32; 2],
    sung: [f32; 2],
}

struct Waiting {
    line: usize,
    drafts: VecDeque<Draft>,
    words: Vec<Word>,
}

fn split(widths: &[f32], rows: usize) -> Vec<usize> {
    let length = |from: usize, to: usize| widths[from..to].iter().sum::<f32>() + WORD_GAP * (to - from - 1) as f32;
    let count = widths.len();
    let uneven = |cuts: &[usize]| {
        let mut from = 0;
        let mut longest: f32 = 0.0;
        for to in cuts.iter().copied().chain([count]) {
            longest = longest.max(length(from, to));
            from = to;
        }
        longest
    };
    let choices: Vec<Vec<usize>> = match rows {
        1 => vec![Vec::new()],
        2 => (1..count).map(|cut| vec![cut]).collect(),
        _ => (1..count)
            .flat_map(|one| (one + 1..count).map(move |other| vec![one, other]))
            .collect(),
    };
    choices
        .into_iter()
        .min_by(|one, other| uneven(one).total_cmp(&uneven(other)))
        .unwrap_or_default()
}

struct Metal {
    size: [usize; 2],
    color: Vec<[f32; 3]>,
    cover: Vec<f32>,
    light: Vec<f32>,
}

impl Metal {
    fn lay(&mut self, letter: &Letter, tones: &Tones, [left, top]: [f32; 2], scale: f32, repeats: Option<std::ops::Range<usize>>) {
        let picture = if scale < 0.62 { &letter.small } else { &letter.whole };
        let scale = scale * letter.whole.size[0] as f32 / picture.size[0] as f32;
        let [width, height] = picture.size;
        let endless = repeats.is_some();
        let drawn = || left.floor().max(0.0) as usize..(left + width as f32 * scale).ceil().max(0.0) as usize;
        let across = repeats.unwrap_or_else(drawn);
        let bottom = ((top + height as f32 * scale).ceil().max(0.0) as usize).min(self.size[1]);
        for y in top.floor().max(0.0) as usize..bottom {
            let source_y = (y as f32 + 0.5 - top) / scale - 0.5;
            let below = source_y - source_y.floor();
            for x in across.start..across.end.min(self.size[0]) {
                let source_x = (x as f32 + 0.5 - left) / scale - 0.5;
                let beside = source_x - source_x.floor();
                let (mut color, mut cover, mut light) = ([0.0; 3], 0.0, 0.0);
                for (dx, dy, weight) in [
                    (0.0, 0.0, (1.0 - beside) * (1.0 - below)),
                    (1.0, 0.0, beside * (1.0 - below)),
                    (0.0, 1.0, (1.0 - beside) * below),
                    (1.0, 1.0, beside * below),
                ] {
                    let (at_x, at_y) = (source_x.floor() + dx, source_y.floor() + dy);
                    let at_x = if endless { at_x.rem_euclid(width as f32) } else { at_x };
                    if at_x < 0.0 || at_y < 0.0 || at_x >= width as f32 || at_y >= height as f32 {
                        continue;
                    }
                    let at = at_y as usize * width + at_x as usize;
                    light += tones.light[usize::from(picture.light[at])] * weight;
                    let [red, green, blue, solid] = picture.metal[at];
                    if solid > 0 {
                        let solid = f32::from(solid) / 255.0 * weight;
                        cover += solid;
                        for (side, ink) in color.iter_mut().zip([red, green, blue]) {
                            *side += tones.linear[usize::from(ink)] * solid;
                        }
                    }
                }
                if cover <= 0.0 && light <= 0.0 {
                    continue;
                }
                let at = y * self.size[0] + x;
                let under = 1.0 - cover.min(1.0);
                self.color[at] = std::array::from_fn(|side| self.color[at][side] * under + color[side]);
                self.cover[at] = self.cover[at] * under + cover;
                self.light[at] = self.light[at] * under + light;
            }
        }
    }

    fn finish(self, tones: &Tones, cap: f32) -> [Vec<[u8; 4]>; 3] {
        let soft = |ink: &[f32], most: f32, reach: f32| -> Vec<f32> {
            let ink: Vec<u16> = ink.iter().map(|ink| (ink / most * FULL).min(FULL) as u16).collect();
            let reach = ((reach * cap / 0.82).round() as usize).max(1);
            let soft = blurred(&blurred(&ink, self.size, reach), self.size, reach);
            soft.into_iter().map(|ink| f32::from(ink) / FULL * most).collect()
        };
        let shadow = soft(&self.cover, 1.0, 0.055);
        let near = soft(&self.light, BRIGHTEST, 0.024);
        let far = soft(&self.light, BRIGHTEST, 0.085);
        let face = |tint: Option<[f32; 3]>| -> Vec<[u8; 4]> {
            (0..self.cover.len())
                .map(|at| {
                    let cover = self.cover[at].min(1.0);
                    let mut under = [0.0; 3];
                    let mut haze = shadow[at] * 0.6;
                    if let Some(tint) = tint {
                        let glow = near[at] * 0.18 + far[at] * 0.42;
                        let around = (1.0 - (-1.3 * glow).exp()).min(0.72);
                        if around > 0.002 {
                            let color = tones.show(tint.map(|side| side * (1.0 + glow * 1.4) + 0.03));
                            under = color.map(|side| side * around);
                            haze = haze * (1.0 - around) + around;
                        }
                    }
                    if cover <= 0.0 && haze < 0.004 {
                        return [0; 4];
                    }
                    let mut solid = [0.0; 3];
                    if cover > 0.0 {
                        let spill = near[at] * 0.10 + far[at] * 0.20;
                        solid = tones.show(std::array::from_fn(|side| {
                            let lit = tint.map_or(ASLEEP[side] * self.light[at] / cover, |tint| {
                                tint[side] * (self.light[at] / cover + spill)
                            });
                            self.color[at][side] / cover + lit
                        }));
                    }
                    let all = (haze * (1.0 - cover) + cover) * 255.0 + 0.5;
                    let [red, green, blue] =
                        std::array::from_fn(|side| (under[side] * (1.0 - cover) + solid[side] * cover + 0.5).min(all) as u8);
                    [blue, green, red, all.min(255.0) as u8]
                })
                .collect()
        };
        [face(None), face(Some(CYAN)), face(Some(PINK))]
    }
}

fn eased(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

fn warm_up(age: f32) -> f32 {
    let share = age / WARM_UP;
    match share {
        ..0.0 => 0.0,
        0.0..0.22 => share / 0.22 * 0.7,
        0.22..0.42 => 0.7 - (share - 0.22) / 0.2 * 0.4,
        0.42..1.0 => 0.3 + eased((share - 0.42) / 0.58) * 0.7,
        _ => 1.0,
    }
}

struct Hanging {
    line: usize,
    words: Vec<Word>,
    begun: f32,
    leaving: Option<(f32, f32)>,
    lit: Vec<[Option<f32>; 2]>,
}

impl Hanging {
    fn level(&self, now: f32) -> f32 {
        let come = eased((now - self.begun) / COME);
        self.leaving.map_or(come, |(at, from)| from * (1.0 - eased((now - at) / GO)))
    }

    fn weights(&self, word: usize, now: f32) -> [u32; 3] {
        let [lit, sung] = self.lit[word];
        let on = lit.map_or(0.0, |at| warm_up(now - at));
        let cool = sung.map_or(0.0, |at| eased((now - at) / COOL_DOWN));
        let level = self.level(now) * 256.0;
        let pink = (level * on * cool) as u32;
        let cyan = (level * on * (1.0 - cool)) as u32;
        [(level as u32).saturating_sub(pink + cyan), cyan, pink]
    }
}

pub struct Sign {
    pub size: [usize; 2],
    scale: f32,
    block: f32,
    case: Case,
    tones: Tones,
    current: Option<usize>,
    hanging: Vec<Hanging>,
    waiting: Option<Waiting>,
    drawn: Vec<(usize, Vec<[u32; 3]>)>,
}

impl Sign {
    pub fn new(widest: f32, scale: f32) -> Option<Self> {
        let block = BLOCK.min(widest);
        let tall = TALLEST * MOST_ROWS as f32 + ROW_GAP * (MOST_ROWS - 1) as f32 + EDGE * 2.0;
        Some(Self {
            size: [((block + EDGE * 2.0) * scale).ceil() as usize, (tall * scale).ceil() as usize],
            scale,
            block,
            case: Case {
                packed: unpack()?,
                ready: HashMap::new(),
            },
            tones: Tones::new(),
            current: None,
            hanging: Vec::new(),
            waiting: None,
            drawn: Vec::new(),
        })
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn empty(&self) -> bool {
        self.hanging.is_empty()
    }

    fn plan(&mut self, line: &str, low: bool) -> VecDeque<Draft> {
        let words = spelled(line, |letter| self.case.packed.contains_key(&letter)).unwrap_or_default();
        let letters: Vec<Vec<Rc<Letter>>> = words
            .iter()
            .map(|word| word.chars().filter_map(|letter| self.case.letter(letter)).collect())
            .collect();
        let widths: Vec<f32> = letters
            .iter()
            .map(|word| word.iter().map(|letter| letter.advance + TRACKING).sum::<f32>() - TRACKING)
            .collect();
        let count: usize = letters.iter().map(Vec::len).sum();
        let rows = match count {
            0 => return VecDeque::new(),
            1..=11 => 1,
            12..=30 => 2,
            _ => MOST_ROWS,
        };
        let cuts = split(&widths, rows.min(widths.len()));
        let mut placed = Vec::new();
        let (mut from, mut tall) = (0, 0.0);
        for to in cuts.into_iter().chain([widths.len()]) {
            let width = widths[from..to].iter().sum::<f32>() + WORD_GAP * (to - from - 1) as f32;
            let cap = TALLEST.min(self.block / ((width + RAIL_ENDS * 2.0) * STEP)) * self.scale;
            placed.push((from, to, width, cap));
            tall += cap + ROW_GAP * self.scale;
            from = to;
        }
        tall -= ROW_GAP * self.scale;
        let edge = EDGE * self.scale;
        let mut floor = if low { self.size[1] as f32 - edge - tall } else { edge };
        let (mut sung, mut drafts) = (0, VecDeque::with_capacity(widths.len()));
        let mut letters = letters.into_iter();
        for (from, to, width, cap) in placed {
            floor = (floor + cap).round();
            let start = (self.size[0] as f32 - width * cap * STEP) / 2.0;
            let mut pen = 0.0;
            for (at, letters) in (from..to).zip(letters.by_ref()) {
                let before = sung;
                sung += letters.len();
                drafts.push_back(Draft {
                    letters,
                    cap,
                    floor,
                    start,
                    pen,
                    rail: [
                        if at == from { -RAIL_ENDS } else { pen - WORD_GAP / 2.0 },
                        pen + widths[at] + if at + 1 == to { RAIL_ENDS } else { WORD_GAP / 2.0 },
                    ],
                    sung: [before, sung].map(|sung| sung as f32 / count as f32),
                });
                pen += widths[at] + WORD_GAP;
            }
            floor += ROW_GAP * self.scale;
        }
        drafts
    }

    fn make(&mut self, draft: &Draft) -> Word {
        let (cap, unit) = (draft.cap, draft.cap * STEP);
        let halo = (HALO * cap).ceil();
        let [first, last] = draft.rail.map(|at| (draft.start + at * unit).round());
        let (left, top) = (first - halo, draft.floor - cap - halo);
        let size = [(last - first + halo * 2.0) as usize, (cap * 1.12 + halo * 2.0).ceil() as usize];
        let area = size[0] * size[1];
        let mut metal = Metal {
            size,
            color: vec![[0.0; 3]; area],
            cover: vec![0.0; area],
            light: vec![0.0; area],
        };
        let scale = cap / SOURCE_CAP;
        if let Some(rail) = self.case.letter(RAIL) {
            let across = halo as usize..(last - left) as usize;
            let corner = [draft.start - left, draft.floor + rail.top * cap - top];
            metal.lay(&rail, &self.tones, corner, scale, Some(across));
        }
        let mut along = draft.pen;
        for letter in &draft.letters {
            let corner = [
                draft.start + along * unit + letter.left * cap - left,
                draft.floor + letter.top * cap - top,
            ];
            metal.lay(letter, &self.tones, corner, scale, None);
            along += letter.advance + TRACKING;
        }
        Word {
            left: left as i32,
            top: top as i32,
            size,
            faces: metal.finish(&self.tones, cap),
            from: draft.sung[0],
            to: draft.sung[1],
        }
    }

    fn leave(&mut self, now: f32) {
        for hanging in &mut self.hanging {
            if hanging.leaving.is_none() {
                hanging.leaving = Some((now, hanging.level(now)));
            }
        }
    }

    pub fn hide(&mut self, now: f32) {
        if self.current.take().is_some() {
            self.leave(now);
        }
    }

    pub fn show(&mut self, now: f32, line: usize, words: &str, low: bool) {
        while self.prepare(line, words, low) {}
        let words = self.waiting.take().map_or(Vec::new(), |waiting| waiting.words);
        let wait = if self.hanging.is_empty() { 0.0 } else { GO * 0.7 };
        self.leave(now);
        self.hanging.push(Hanging {
            line,
            begun: now + wait,
            leaving: None,
            lit: vec![[None; 2]; words.len()],
            words,
        });
        self.current = Some(line);
    }

    pub fn prepare(&mut self, line: usize, words: &str, low: bool) -> bool {
        let mut waiting = match self.waiting.take().filter(|waiting| waiting.line == line) {
            Some(waiting) => waiting,
            None => Waiting {
                line,
                drafts: self.plan(words, low),
                words: Vec::new(),
            },
        };
        if let Some(draft) = waiting.drafts.pop_front() {
            waiting.words.push(self.make(&draft));
        }
        let more = !waiting.drafts.is_empty();
        self.waiting = Some(waiting);
        more
    }

    pub fn moving(&self, now: f32) -> bool {
        self.hanging.iter().any(|hanging| {
            let fresh = |at: Option<f32>, lasts: f32| at.is_some_and(|at| now < at + lasts + 0.03);
            hanging.leaving.is_some()
                || now < hanging.begun + COME + 0.03
                || hanging
                    .lit
                    .iter()
                    .any(|[lit, sung]| fresh(*lit, WARM_UP) || fresh(*sung, COOL_DOWN))
        })
    }

    pub fn next_change(&self, sung: f32) -> Option<f32> {
        let hanging = self.hanging.iter().find(|hanging| Some(hanging.line) == self.current)?;
        let words = hanging.words.iter().flat_map(|word| [word.from, word.to]);
        words.filter(|share| *share > sung).min_by(f32::total_cmp)
    }

    pub fn paint(&mut self, canvas: &mut Canvas, now: f32, sung: f32) -> Option<Part> {
        if let Some(hanging) = self.hanging.iter_mut().find(|hanging| Some(hanging.line) == self.current) {
            for (word, lit) in hanging.words.iter().zip(&mut hanging.lit) {
                if now >= hanging.begun && sung >= word.from {
                    lit[0].get_or_insert(now);
                }
                if lit[0].is_some() && sung >= word.to {
                    lit[1].get_or_insert(now);
                }
            }
        }
        self.hanging.retain(|hanging| hanging.leaving.is_none_or(|(at, _)| now < at + GO));
        let next: Vec<(usize, Vec<[u32; 3]>)> = self
            .hanging
            .iter()
            .map(|hanging| {
                (
                    hanging.line,
                    (0..hanging.words.len()).map(|word| hanging.weights(word, now)).collect(),
                )
            })
            .collect();
        if next == self.drawn {
            return None;
        }
        let same = next.len() == self.drawn.len() && next.iter().zip(&self.drawn).all(|(one, other)| one.0 == other.0);
        let mut part = Part {
            left: self.size[0],
            top: self.size[1],
            right: 0,
            bottom: 0,
        };
        if same {
            for (at, hanging) in self.hanging.iter().enumerate() {
                for (word, piece) in hanging.words.iter().enumerate() {
                    if next[at].1[word] != self.drawn[at].1[word] {
                        part.left = part.left.min(piece.left.max(0) as usize);
                        part.top = part.top.min(piece.top.max(0) as usize);
                        part.right = part
                            .right
                            .max(((piece.left + piece.size[0] as i32).max(0) as usize).min(self.size[0]));
                        part.bottom = part
                            .bottom
                            .max(((piece.top + piece.size[1] as i32).max(0) as usize).min(self.size[1]));
                    }
                }
            }
        } else {
            part = Part {
                left: 0,
                top: 0,
                right: self.size[0],
                bottom: self.size[1],
            };
        }
        self.drawn = next;
        for row in canvas.pixels.chunks_exact_mut(canvas.width).take(part.bottom).skip(part.top) {
            row[part.left..part.right].fill([0; 4]);
        }
        for (hanging, (_, weights)) in self.hanging.iter().zip(&self.drawn) {
            for (word, weights) in hanging.words.iter().zip(weights) {
                put(canvas, word, *weights, part);
            }
        }
        Some(part)
    }
}

fn put(canvas: &mut Canvas, word: &Word, weights: [u32; 3], part: Part) {
    if weights == [0; 3] {
        return;
    }
    let edge = |at: i32, size: usize| (at.max(0) as usize, (at + size as i32).max(0) as usize);
    let (left, right) = edge(word.left, word.size[0]);
    let (top, bottom) = edge(word.top, word.size[1]);
    let (left, right) = (left.max(part.left), right.min(part.right));
    if left >= right {
        return;
    }
    let skip = (left as i32 - word.left) as usize;
    for y in top.max(part.top)..bottom.min(part.bottom) {
        let from = (y as i32 - word.top) as usize * word.size[0] + skip;
        let [off, cyan, pink] = &word.faces;
        let faces = off[from..].iter().zip(&cyan[from..]).zip(&pink[from..]);
        for (onto, ((off, cyan), pink)) in canvas.pixels[y * canvas.width..][left..right].iter_mut().zip(faces) {
            if cyan[3] == 0 && off[3] == 0 {
                continue;
            }
            let mixed: [u32; 4] = std::array::from_fn(|side| {
                (u32::from(off[side]) * weights[0] + u32::from(cyan[side]) * weights[1] + u32::from(pink[side]) * weights[2]) >> 8
            });
            let through = 255 - mixed[3].min(255);
            for (onto, new) in onto.iter_mut().zip(mixed) {
                *onto = (new + (u32::from(*onto) * through + 127) / 255).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(sign: &mut Sign, pixels: &mut [[u8; 4]], now: f32, sung: f32) -> Option<Part> {
        let width = sign.size[0];
        sign.paint(&mut Canvas { pixels, width }, now, sung)
    }

    fn fresh(scale: f32) -> (Sign, Vec<[u8; 4]>) {
        let sign = Sign::new(700.0, scale).unwrap();
        let pixels = vec![[0; 4]; sign.size[0] * sign.size[1]];
        (sign, pixels)
    }

    #[test]
    fn every_packed_letter_opens() {
        let mut case = Case {
            packed: unpack().unwrap(),
            ready: HashMap::new(),
        };
        let letters: Vec<char> = case.packed.keys().copied().collect();
        assert!(
            ('A'..='Z')
                .chain('0'..='9')
                .chain([RAIL, '\''])
                .all(|letter| letters.contains(&letter))
        );
        for letter in letters {
            let ready = case.letter(letter).unwrap();
            assert!(ready.advance > 0.0);
            for picture in [&ready.whole, &ready.small] {
                assert_eq!(picture.metal.len(), picture.size[0] * picture.size[1]);
                assert_eq!(picture.light.len(), picture.metal.len());
            }
        }
    }

    #[test]
    fn english_and_accents_are_spelled_and_other_alphabets_are_left_to_plain_lyrics() {
        assert!(can_show(["Don’t stop, café (oh, Señorita) — 24/7 ♪", ""].into_iter()));
        assert!(!can_show(["hello", "さくら"].into_iter()));
        let known = |letter: char| letter.is_ascii_alphanumeric() || letter == '\'';
        assert_eq!(spelled("Don’t stop, café ♪", known).unwrap(), ["DON'T", "STOP", "CAFE"]);
    }

    #[test]
    fn long_lines_are_split_into_even_rows() {
        assert_eq!(split(&[1.0; 6], 2), [3]);
        assert_eq!(split(&[1.0; 6], 3), [2, 4]);
        assert_eq!(split(&[5.0, 1.0, 1.0, 1.0], 2), [1]);
        assert_eq!(split(&[2.0], 1), Vec::<usize>::new());
    }

    #[test]
    fn a_word_lights_as_it_is_sung_and_nothing_is_redrawn_in_between() {
        let (mut sign, mut pixels) = fresh(1.0);
        sign.show(0.0, 0, "cold light", false);
        paint(&mut sign, &mut pixels, 1.0, -1.0);
        let dark = pixels.clone();
        assert!(!sign.moving(1.0));
        assert_eq!(sign.next_change(-1.0), Some(0.0));
        let part = paint(&mut sign, &mut pixels, 2.0, 0.1)
            .or_else(|| paint(&mut sign, &mut pixels, 2.1, 0.1))
            .unwrap();
        assert!(part.right < sign.size[0] * 2 / 3);
        assert!(sign.moving(2.1));
        paint(&mut sign, &mut pixels, 3.0, 0.1);
        assert!(!sign.moving(3.0));
        assert_eq!(paint(&mut sign, &mut pixels, 3.1, 0.3), None);
        let blue = |pixels: &[[u8; 4]]| pixels.iter().map(|pixel| u64::from(pixel[0])).sum::<u64>();
        assert!(blue(&pixels) > blue(&dark) * 5 / 4);
        assert!(
            pixels
                .iter()
                .all(|pixel| pixel[..3].iter().all(|ink| *ink <= pixel[3].saturating_add(2)))
        );
        sign.hide(4.0);
        paint(&mut sign, &mut pixels, 4.1, 0.3);
        paint(&mut sign, &mut pixels, 5.0, 0.3);
        assert!(sign.empty() && pixels.iter().all(|pixel| *pixel == [0; 4]));
    }

    #[test]
    fn redrawing_one_word_leaves_exactly_what_a_full_redraw_would() {
        let (mut sign, mut pixels) = fresh(1.0);
        sign.show(0.0, 0, "every light along the harbour", true);
        for step in 0..=60 {
            paint(&mut sign, &mut pixels, 1.0 + step as f32 * 0.05, step as f32 / 60.0);
        }
        paint(&mut sign, &mut pixels, 9.0, 1.0);
        let bit_by_bit = pixels.clone();
        sign.drawn.clear();
        paint(&mut sign, &mut pixels, 9.0, 1.0);
        assert!(bit_by_bit == pixels);
    }

    #[test]
    fn every_line_fits_the_window() {
        let (mut sign, _) = fresh(1.5);
        let long = "supercalifragilisticexpialidocious nevertheless somebody somewhere keeps on singing this very long line";
        for line in ["I", "oh yeah", "let the evening do the talking", long] {
            let drafts = sign.plan(line, false);
            let words: Vec<Word> = drafts.iter().map(|draft| sign.make(draft)).collect();
            for word in &words {
                assert!(
                    word.left + word.size[0] as i32 <= sign.size[0] as i32 + 60 && word.left >= -60,
                    "{line}"
                );
                assert!(
                    word.top >= -60 && word.top + word.size[1] as i32 <= sign.size[1] as i32 + 60,
                    "{line}"
                );
            }
            assert!(words.first().is_some_and(|word| word.from == 0.0));
            assert!(words.last().is_some_and(|word| word.to == 1.0));
        }
    }

    #[test]
    #[ignore = "writes pictures and speeds, run it in release"]
    fn show_it() {
        let folder = std::env::var("SIGN_OUT").unwrap();
        let (mut sign, mut pixels) = fresh(1.5);
        let lines = [
            "throw the line out past the breakers",
            "don't look back",
            "let the evening do the talking",
        ];
        for (at, line) in lines.iter().enumerate() {
            let begun = std::time::Instant::now();
            let mut longest: f64 = 0.0;
            let mut more = true;
            while more {
                let one = std::time::Instant::now();
                more = sign.prepare(at, line, false);
                longest = longest.max(one.elapsed().as_secs_f64() * 1000.0);
            }
            println!(
                "prepared in {:.1} ms, longest word {longest:.1} ms",
                begun.elapsed().as_secs_f64() * 1000.0
            );
            let start = at as f32 * 10.0;
            sign.show(start, at, line, false);
            for (shot, sung) in [0.0, 0.45, 1.0].into_iter().enumerate() {
                for step in 0..60 {
                    paint(&mut sign, &mut pixels, start + shot as f32 * 2.0 + step as f32 / 60.0, sung);
                }
                let picture = image::RgbaImage::from_fn(sign.size[0] as u32, sign.size[1] as u32, |x, y| {
                    let [blue, green, red, all] = pixels[y as usize * sign.size[0] + x as usize].map(u32::from);
                    let straight = |ink: u32| (ink * 255 / all.max(1)).min(255) as u8;
                    image::Rgba([straight(red), straight(green), straight(blue), all as u8])
                });
                picture.save(format!("{folder}/sign-{at}-{shot}.png")).unwrap();
            }
        }
        let begun = std::time::Instant::now();
        for step in 0..60 {
            sign.drawn.clear();
            paint(&mut sign, &mut pixels, 90.0 + step as f32, 1.0);
        }
        println!("whole redraw {:.2} ms", begun.elapsed().as_secs_f64() * 1000.0 / 60.0);
    }
}
