use std::f32::consts::{PI, TAU};
use std::ops::Range;

pub type Ink = [u8; 3];

const PICTURE: [f32; 2] = [1920.0, 1200.0];
const BOAT_AT: [f32; 2] = [930.0, 470.0];
const MARGIN: usize = 24;
const KNOT: usize = 8;
const FINE: f32 = 16.0;
const FULL: f32 = 256.0;
const RAINDROPS: usize = 15;
const SLIDE_STEP: f32 = 8.0;
const MOST_PARTS: usize = 40;
const ROWS_BETWEEN: usize = 8;
const WORTH_JOINING: usize = 400;
const SMOOTH: usize = 4;
const LANE: usize = 32;
const GLOW_STEP: f32 = 256.0;
const DITHER: [[u16; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Motion {
    #[default]
    Ribbons,
    Rain,
    Water {
        line: f32,
        boat: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    pub accent: Ink,
    pub tide: Ink,
    pub glow: Ink,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dock {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

pub struct Sprite {
    pub size: [usize; 2],
    pub ink: Vec<[f32; 4]>,
}

pub struct Scene {
    pub motion: Motion,
    pub window: [u32; 2],
    pub base: Ink,
    pub shade: f32,
    pub picture: Option<&'static [u8]>,
    pub sprite: Option<Sprite>,
}

struct Plate {
    wide: usize,
    sides: [Vec<u8>; 3],
}

/// A part of the picture, in columns and rows of its own half-size grid.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Patch {
    columns: [usize; 2],
    rows: [usize; 2],
}

impl Patch {
    fn with(self, other: Self) -> Self {
        let joined = |one: [usize; 2], other: [usize; 2]| [one[0].min(other[0]), one[1].max(other[1])];
        Self {
            columns: joined(self.columns, other.columns),
            rows: joined(self.rows, other.rows),
        }
    }

    fn size(self) -> usize {
        (self.columns[1] - self.columns[0]) * (self.rows[1] - self.rows[0])
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Path {
    row: usize,
    slide: usize,
    part: u16,
}

#[derive(Clone, Copy)]
struct Spark {
    x: f32,
    y: f32,
    reach: f32,
    shine: f32,
}

#[derive(Clone, Copy)]
struct Drop {
    x: f32,
    y: f32,
    size: f32,
    trail: f32,
}

#[derive(Default)]
struct Veil {
    high: Vec<f32>,
    low: Vec<f32>,
    soft: Vec<f32>,
    shine: Vec<f32>,
    rows: [f32; 2],
}

#[derive(Clone, Copy)]
struct Course {
    height: f32,
    way: f32,
    swell: f32,
    pace: f32,
    lines: usize,
    strength: f32,
    thick: f32,
    veil: f32,
}

const COURSES: [Course; 3] = [
    Course {
        height: 0.2,
        way: -0.7,
        swell: 0.1,
        pace: 0.2,
        lines: 6,
        strength: 0.1,
        thick: 2.2,
        veil: 0.09,
    },
    Course {
        height: 0.4,
        way: 1.0,
        swell: 0.15,
        pace: 0.34,
        lines: 15,
        strength: 0.3,
        thick: 0.9,
        veil: 0.085,
    },
    Course {
        height: 0.74,
        way: -1.0,
        swell: 0.14,
        pace: 0.27,
        lines: 13,
        strength: 0.27,
        thick: 0.9,
        veil: 0.08,
    },
];

pub struct Sky {
    motion: Motion,
    window: [u32; 2],
    half: [usize; 2],
    base: Ink,
    plate: Option<Plate>,
    sprite: Option<Sprite>,
    boat: [f32; 2],
    time: f32,
    beat: f32,
    shine: Vec<u16>,
    lit: Vec<[usize; 2]>,
    veils: Vec<Veil>,
    drops: Vec<Drop>,
    glow: Option<Spark>,
    near: Vec<f32>,
    bars: Vec<f32>,
    dock: Dock,
    light: [[f32; 3]; 2],
    tones: [Vec<f32>; 3],
    held: [Option<usize>; 2],
    rows: [[Vec<u16>; 3]; 2],
    row_shine: Vec<f32>,
    veil_row: Vec<f32>,
    grain: Vec<[Vec<u16>; 2]>,
    mixed: [Vec<u16>; 3],
    span: [usize; 2],
    knots: [[Vec<u16>; 3]; 2],
    knotted: [Option<usize>; 2],
    paths: Vec<Path>,
    bright: Vec<Patch>,
    changes: Vec<Patch>,
    everything: bool,
}

#[inline(always)]
fn at_least(value: f32, least: f32) -> f32 {
    if value > least { value } else { least }
}

#[inline(always)]
fn whole_shade(value: f32) -> u16 {
    let value = at_least(value, 0.0);
    let value = if value < 255.0 * FINE { value } else { 255.0 * FINE };
    unsafe { value.to_int_unchecked::<i32>() as u16 }
}

#[inline(always)]
fn steepness(steep: f32, thick: f32) -> f32 {
    thick * (1.0 + steep * steep * 0.25).sqrt()
}

fn chance(at: usize, salt: f32) -> f32 {
    ((at as f32 * 12.9898 + salt * 78.233).sin() * 43_758.547).rem_euclid(1.0)
}

pub fn filling(bytes: &[u8], [width, height]: [u32; 2]) -> Option<image::RgbImage> {
    let picture = image::load_from_memory(bytes).ok()?.into_rgb8();
    let (wide, tall) = (picture.width() as f32, picture.height() as f32);
    let scale = (width as f32 / wide).max(height as f32 / tall);
    let (across, down) = ((width as f32 / scale).min(wide), (height as f32 / scale).min(tall));
    let corner = [((wide - across) / 2.0) as u32, ((tall - down) / 2.0) as u32];
    let cut = [across.max(1.0) as u32, down.max(1.0) as u32];
    Some(fitted(&picture, corner, cut, [width.max(1), height.max(1)]))
}

fn shares(from: u32, to: u32) -> Vec<(usize, Vec<f32>)> {
    let ratio = from as f32 / to as f32;
    let reach = ratio.max(1.0);
    (0..to)
        .map(|at| {
            let middle = (at as f32 + 0.5) * ratio;
            let first = (middle - reach).floor().clamp(0.0, from as f32 - 1.0) as usize;
            let last = ((middle + reach).ceil() as usize).clamp(first + 1, from as usize);
            let weight = |place: usize| (1.0 - (place as f32 + 0.5 - middle).abs() / reach).max(0.0);
            let weights: Vec<f32> = (first..last).map(weight).collect();
            let all = weights.iter().sum::<f32>().max(f32::EPSILON);
            (first, weights.iter().map(|weight| weight / all).collect())
        })
        .collect()
}

fn fitted(picture: &image::RgbImage, [left, top]: [u32; 2], [across, down]: [u32; 2], [width, height]: [u32; 2]) -> image::RgbImage {
    let (columns, rows) = (shares(across, width), shares(down, height));
    let stride = picture.width() as usize * 3;
    let long = across as usize * 3;
    let mut line = vec![0.0f32; long];
    let mut out = image::RgbImage::new(width, height);
    for ((first, weights), pixels) in rows.iter().zip(out.chunks_exact_mut(width as usize * 3)) {
        line.fill(0.0);
        for (row, weight) in (top as usize + first..).zip(weights) {
            let from = row * stride + left as usize * 3;
            for (sum, side) in line.iter_mut().zip(&picture.as_raw()[from..from + long]) {
                *sum += f32::from(*side) * weight;
            }
        }
        for ((first, weights), pixel) in columns.iter().zip(pixels.as_chunks_mut::<3>().0) {
            let mut sums = [0.0f32; 3];
            for (sides, weight) in line[first * 3..].as_chunks::<3>().0.iter().zip(weights) {
                for side in 0..3 {
                    sums[side] += sides[side] * weight;
                }
            }
            *pixel = sums.map(|sum| (sum + 0.5).clamp(0.0, 255.0) as u8);
        }
    }
    out
}

pub fn covering(window: [u32; 2]) -> f32 {
    let [width, height] = half_of(window);
    ((width + 2 * MARGIN) as f32 / PICTURE[0]).max(height as f32 / PICTURE[1])
}

fn half_of(window: [u32; 2]) -> [usize; 2] {
    window.map(|side| (side.div_ceil(2) as usize).max(8))
}

impl Sky {
    pub fn new(scene: Scene) -> Option<Self> {
        let half = half_of(scene.window);
        let scale = covering(scene.window);
        let over = [
            (PICTURE[0] * scale - half[0] as f32) / 2.0,
            (PICTURE[1] * scale - half[1] as f32) / 2.0,
        ];
        let plate = match scene.picture {
            Some(bytes) => {
                let wide = half[0] + 2 * MARGIN;
                let whole = filling(bytes, [wide as u32, half[1] as u32])?;
                let shade = scene.shade;
                let side = |at: usize| {
                    let shaded = |side: u8| (f32::from(side) * (1.0 - shade) + f32::from(scene.base[at]) * shade) as u8;
                    whole.as_raw().iter().skip(at).step_by(3).map(|side| shaded(*side)).collect()
                };
                Some(Plate {
                    wide,
                    sides: [side(0), side(1), side(2)],
                })
            }
            None => None,
        };
        let motion = match scene.motion {
            Motion::Water { line, boat } => Motion::Water {
                line: line * PICTURE[1] * scale - over[1],
                boat,
            },
            other => other,
        };
        let empty = || std::array::from_fn(|_| vec![0; half[0]]);
        let mut sky = Self {
            motion,
            window: scene.window,
            half,
            base: scene.base,
            plate,
            sprite: scene.sprite,
            boat: [BOAT_AT[0] * scale - over[0], BOAT_AT[1] * scale - over[1]],
            time: 0.0,
            beat: 0.0,
            shine: vec![0; half[0] * half[1]],
            lit: vec![[usize::MAX, 0]; half[1]],
            veils: Vec::new(),
            drops: Vec::new(),
            glow: None,
            near: vec![0.0; half[0]],
            bars: Vec::new(),
            dock: Dock::default(),
            light: [[0.0; 3]; 2],
            tones: std::array::from_fn(|_| vec![0.0; half[0]]),
            held: [None; 2],
            rows: [empty(), empty()],
            row_shine: vec![0.0; half[0]],
            veil_row: vec![0.0; half[0]],
            grain: DITHER
                .iter()
                .map(|row| [0, 1].map(|odd| (0..half[0]).map(|x| row[(x * 2 + odd) % 8] * 4).collect()))
                .collect(),
            mixed: empty(),
            span: [0, half[0]],
            knots: [empty(), empty()],
            knotted: [None; 2],
            paths: vec![Path::default(); half[1]],
            bright: Vec::new(),
            changes: Vec::new(),
            everything: true,
        };
        sky.advance(20.0);
        Some(sky)
    }

    pub fn window(&self) -> [u32; 2] {
        self.window
    }

    pub fn lit(&mut self, light: Light) {
        let width = self.half[0] as f32;
        self.light = [light.glow.map(f32::from), light.tide.map(f32::from)];
        let (from, to) = (light.accent.map(f32::from), self.light[1]);
        for side in 0..3 {
            for (x, tone) in self.tones[side].iter_mut().enumerate() {
                let turn = 0.5 - 0.5 * (x as f32 / width * 1.15 * PI).cos();
                *tone = (from[side] + (to[side] - from[side]) * turn) * FINE;
            }
        }
        self.held = [None; 2];
        self.knotted = [None; 2];
        self.everything = true;
    }

    /// What looks different since this was last asked, as left, top, right and foot. None when it is nearly everything.
    pub fn changes(&mut self) -> Option<Vec<[u32; 4]>> {
        let parts = std::mem::take(&mut self.changes);
        if std::mem::take(&mut self.everything) {
            return None;
        }
        let whole = |[from, to]: [usize; 2], most: u32| [(from * 2).saturating_sub(1) as u32, (to as u32 * 2 + 1).min(most)];
        let parts: Vec<[u32; 4]> = parts
            .iter()
            .map(|part| {
                let (columns, rows) = (whole(part.columns, self.window[0]), whole(part.rows, self.window[1]));
                [columns[0], rows[0], columns[1], rows[1]]
            })
            .filter(|[left, top, right, foot]| left < right && top < foot)
            .collect();
        let size = |[left, top, right, foot]: &[u32; 4]| u64::from(right - left) * u64::from(foot - top);
        let all = u64::from(self.window[0]) * u64::from(self.window[1]);
        (parts.len() <= MOST_PARTS && parts.iter().map(size).sum::<u64>() * 10 < all * 9).then_some(parts)
    }

    fn change(&mut self, x: [f32; 2], y: [f32; 2]) {
        let span = |[from, to]: [f32; 2], most: usize| {
            let from = from.floor().max(0.0) as usize;
            [from.min(most), ((to.ceil().max(-1.0) + 1.0) as usize).min(most)]
        };
        let (columns, rows) = (span(x, self.half[0]), span(y, self.half[1]));
        if columns[0] >= columns[1] || rows[0] >= rows[1] {
            return;
        }
        let wanted = Patch { columns, rows };
        let alike = self.changes.iter_mut().find(|part| {
            let both = part.with(wanted);
            both.size() <= part.size() + wanted.size() + WORTH_JOINING
        });
        match alike {
            Some(part) => *part = part.with(wanted),
            None => self.changes.push(wanted),
        }
    }

    fn change_patch(&mut self, patch: Patch) {
        let span = |[from, to]: [usize; 2]| [from as f32, to as f32 - 1.0];
        self.change(span(patch.columns), span(patch.rows));
    }

    pub fn dance(&mut self, bars: &[f32], beat: f32, dock: Dock) {
        self.beat = beat.clamp(0.0, 1.0);
        self.bars.clear();
        self.bars.extend_from_slice(bars);
        self.dock = dock;
    }

    pub fn advance(&mut self, time: f32) {
        let quicker = time - self.time;
        self.time = time;
        self.knotted = [None; 2];
        let before = std::mem::take(&mut self.bright);
        self.held = [None; 2];
        let width = self.half[0];
        for (y, lit) in self.lit.iter_mut().enumerate() {
            if lit[0] < lit[1] {
                self.shine[y * width..][lit[0]..lit[1]].fill(0);
            }
            *lit = [usize::MAX, 0];
        }
        self.veils.clear();
        match self.motion {
            Motion::Ribbons => {
                for course in &COURSES {
                    self.ribbon(course);
                }
                self.specks();
                let sway = 0.5 + 0.12 * (time * TAU / 41.0).sin();
                for (x, near) in self.near.iter_mut().enumerate() {
                    let away = x as f32 / width as f32 - sway;
                    *near = (1.0 - away * away * 2.2).max(0.0);
                }
            }
            Motion::Rain => self.rain(),
            Motion::Water { line, boat } => {
                if !(0.0..1.0).contains(&quicker) {
                    self.everything = true;
                }
                self.follow_paths(line);
                if boat {
                    if let Some(size) = self.sprite.as_ref().map(|sprite| sprite.size.map(|side| side as f32)) {
                        let ([left, top], pad) = (self.boat, size[0] * 0.08 + 8.0);
                        self.change([left - pad, left + size[0] + pad], [top - pad, top + size[1] + pad]);
                    }
                    self.stars(line);
                    self.water_glints(line, 34, [0.62, 0.14]);
                } else {
                    self.water_glints(line, 60, [0.62, 0.26]);
                    let [width, height] = self.half.map(|side| side as f32);
                    let glow = Spark {
                        x: 0.62 * width,
                        y: line.min(height),
                        reach: 0.34 * width,
                        shine: ((0.13 + 0.07 * (time * TAU / 9.0).sin()) * GLOW_STEP).round() / GLOW_STEP,
                    };
                    if self.glow.replace(glow).is_none_or(|before| before.shine != glow.shine) {
                        self.change(
                            [glow.x - glow.reach, glow.x + glow.reach],
                            [glow.y - glow.reach, glow.y + glow.reach],
                        );
                    }
                }
            }
        }
        self.bar_light();
        if self.motion == Motion::Ribbons {
            self.everything = true;
        }
        let bright = std::mem::take(&mut self.bright);
        for patch in before.iter().chain(&bright) {
            self.change_patch(*patch);
        }
        self.bright = bright;
    }

    fn follow_paths(&mut self, line: f32) {
        let height = self.half[1];
        let mut run: Option<[usize; 2]> = None;
        for y in 0..height {
            let path = self.path(y, line);
            if std::mem::replace(&mut self.paths[y], path) == path {
                continue;
            }
            run = match run {
                Some([top, foot]) if y - foot <= ROWS_BETWEEN => Some([top, y + 1]),
                before => {
                    self.change_rows(before);
                    Some([y, y + 1])
                }
            };
        }
        self.change_rows(run);
    }

    fn change_rows(&mut self, rows: Option<[usize; 2]>) {
        if let Some(rows) = rows {
            self.change_patch(Patch {
                columns: [0, self.half[0]],
                rows,
            });
        }
    }

    fn path(&self, y: usize, line: f32) -> Path {
        let at = y as f32;
        let height = self.half[1];
        let (slide, row) = if at > line {
            let depth = (at - line) / (height as f32 - line);
            let reach = 0.35 + 3.6 * depth;
            let fine = (at * (0.95 - 0.55 * depth) + self.time * 1.9).sin();
            let broad = (at * (0.31 - 0.2 * depth) - self.time * 1.1).sin();
            let lift = (at * 0.07 + self.time * 0.9).sin() * 1.6 * depth;
            (reach * (0.6 * fine + 0.8 * broad), (at + lift).round() as usize)
        } else {
            let drift = ((self.time * TAU / 90.0).sin() * 18.0 * SLIDE_STEP).round() / SLIDE_STEP;
            (drift * (1.0 - at / line), y)
        };
        let slide = (slide + MARGIN as f32).clamp(0.0, 2.0 * MARGIN as f32 - 1.0);
        Path {
            row: row.clamp(0, height - 1),
            slide: slide as usize,
            part: (slide.fract() * FINE) as u16,
        }
    }

    fn add(&mut self, x: usize, y: usize, shine: f32) {
        let place = &mut self.shine[y * self.half[0] + x];
        *place = place.saturating_add((shine * FULL) as u16);
    }

    fn touch(&mut self, y: usize, from: usize, to: usize) {
        let lit = &mut self.lit[y];
        *lit = [lit[0].min(from), lit[1].max(to)];
    }

    fn spark(&mut self, spark: Spark) {
        if spark.shine * FULL < 1.0 {
            return;
        }
        let [width, height] = self.half;
        let span = |middle: f32, most: usize| {
            let from = (middle - spark.reach).ceil().max(0.0) as usize;
            (from, ((middle + spark.reach).floor().max(-1.0) + 1.0).min(most as f32) as usize)
        };
        let ((left, right), (top, foot)) = (span(spark.x, width), span(spark.y, height));
        if left >= right {
            return;
        }
        if self.motion != Motion::Ribbons && top < foot {
            self.bright.push(Patch {
                columns: [left, right],
                rows: [top, foot],
            });
        }
        for y in top..foot {
            self.touch(y, left, right);
            for x in left..right {
                let away = ((x as f32 - spark.x).powi(2) + (y as f32 - spark.y).powi(2)).sqrt() / spark.reach;
                self.add(x, y, spark.shine * (1.0 - away).max(0.0).powi(2));
            }
        }
    }

    fn ribbon(&mut self, course: &Course) {
        let [width, height] = self.half;
        let (wide, tall) = (width as f32, height as f32);
        let flow = self.time * course.pace * course.way;
        let swell = course.swell * (1.0 + 0.16 * (self.time * TAU / 29.0).sin() + 0.3 * self.beat);
        let thick = course.thick * (tall / 768.0).max(0.8);
        let shine: Vec<f32> = (0..width)
            .map(|x| {
                let x = x as f32 / wide;
                let edges = (x * (1.0 - x) * 7.0).min(1.0);
                let pulse = (x * 5.0 - flow * 2.1).sin() * 0.5 + 0.5;
                let comet = (x * 2.2 - flow * 1.4 + course.height * 9.0).sin().max(0.0).powi(14);
                edges * (1.0 + 0.35 * self.beat) * (0.34 + 0.5 * pulse * pulse + 1.1 * comet)
            })
            .collect();
        let mut veil = Veil::default();
        let mut line = vec![0.0; width];
        let (mut reaches, mut slopes) = (vec![0.0f32; width], vec![0.0f32; width]);
        for index in 0..course.lines {
            let lane = index as f32 / (course.lines - 1) as f32;
            let knots: Vec<f32> = (0..width.div_ceil(KNOT) + 4)
                .map(|knot| {
                    let x = (knot as f32 - 1.0) * KNOT as f32 / wide;
                    let twist = (x * 5.2 + flow * 0.8).sin();
                    let wave = (x * 4.1 * course.way + flow + lane * 0.9).sin() + 0.45 * (x * 8.7 - flow * 1.3 + lane * 1.7).sin();
                    (course.height + swell * (wave * 0.9 + twist * (lane - 0.5) * 1.25)) * tall
                })
                .collect();
            for (part, known) in line.chunks_mut(KNOT).zip(knots.windows(4)) {
                let (a, b, c, d) = (known[0], known[1], known[2], known[3]);
                for (step, y) in part.iter_mut().enumerate() {
                    let t = step as f32 / KNOT as f32;
                    *y = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
                }
            }
            reaches[0] = steepness(line[1] - line[0], thick);
            reaches[width - 1] = steepness(line[width - 1] - line[width - 2], thick);
            for (reach, near) in reaches[1..].iter_mut().zip(line.windows(3)) {
                *reach = steepness(near[2] - near[0], thick);
            }
            for (slope, reach) in slopes.iter_mut().zip(&reaches) {
                *slope = 1.0 / reach;
            }
            let (mut top, mut foot) = (f32::MAX, f32::MIN);
            for (y, reach) in line.iter().zip(&reaches) {
                top = if y - reach < top { y - reach } else { top };
                foot = if y + reach > foot { y + reach } else { foot };
            }
            for (x, (((y, reach), slope), shine)) in line.iter().zip(&reaches).zip(&slopes).zip(&shine).enumerate() {
                let power = shine * course.strength * FULL;
                let from = (at_least(y - reach, -1.0) + 1.0) as usize;
                let to = ((y + reach).clamp(-1.0, tall - 1.0) + 1.0) as usize;
                if from >= to {
                    continue;
                }
                let column = self.shine[from * width + x..].iter_mut().step_by(width);
                for (row, place) in (from..to).zip(column) {
                    let near = 1.0 - (row as f32 - y).abs() * slope;
                    *place = place.saturating_add(whole_shade(power * near));
                }
            }
            for row in top.max(0.0) as usize..(foot + 2.0).clamp(0.0, tall) as usize {
                self.touch(row, 0, width);
            }
            if index == 0 {
                veil.high.clone_from(&line);
            }
        }
        veil.low = line;
        let (mut top, mut foot) = (f32::MAX, f32::MIN);
        for (high, low) in veil.high.iter_mut().zip(&mut veil.low) {
            (*high, *low) = (high.min(*low), high.max(*low));
            let soft = (*low - *high).clamp(tall * 0.05, tall * 0.12);
            veil.soft.push(1.0 / soft);
            (top, foot) = (top.min(*high - soft), foot.max(*low + soft));
        }
        veil.shine = shine.iter().map(|shine| shine * course.veil).collect();
        veil.rows = [top, foot];
        self.veils.push(veil);
    }

    fn specks(&mut self) {
        let [width, height] = self.half.map(|side| side as f32);
        let size = (height / 768.0).max(0.7);
        for at in 0..38 {
            let rise = (chance(at, 1.0) - self.time * (0.004 + 0.009 * chance(at, 2.0))).rem_euclid(1.0);
            let across = (chance(at, 3.0) + 0.02 * (self.time * 0.3 + at as f32).sin()).rem_euclid(1.0);
            let glint = 0.5 + 0.5 * (self.time * (0.5 + chance(at, 4.0)) + at as f32 * 2.4).sin();
            let near = chance(at, 6.0).powi(3);
            self.spark(Spark {
                x: across * width,
                y: rise * height,
                reach: (1.6 + 4.5 * near) * size,
                shine: (rise * (1.0 - rise) * 5.0).min(1.0) * (0.15 + 0.7 * glint) * (1.0 - 0.45 * near),
            });
        }
    }

    fn stars(&mut self, line: f32) {
        let [width, height] = self.half.map(|side| side as f32);
        let size = (height / 768.0).max(0.7);
        for at in 0..30 {
            let twinkle = (self.time * (0.8 + 1.7 * chance(at, 4.0)) + at as f32 * 1.9).sin().max(0.0);
            self.spark(Spark {
                x: chance(at, 1.0) * width,
                y: chance(at, 2.0).powf(1.3) * line * 0.78,
                reach: (1.8 + 2.4 * chance(at, 3.0)) * size,
                shine: twinkle * twinkle * 0.9,
            });
        }
        let journey = self.time.rem_euclid(23.0);
        if journey < 1.3 {
            let trip = (self.time / 23.0) as usize;
            let (from, down) = (0.15 + 0.5 * chance(trip, 7.0), 0.08 + 0.2 * chance(trip, 8.0));
            for bead in 0..22 {
                let gone = ((journey - bead as f32 * 0.011) / 1.1).clamp(0.0, 1.0);
                self.spark(Spark {
                    x: (from + 0.24 * gone) * width,
                    y: (down + 0.2 * gone) * line,
                    reach: 2.6 * size,
                    shine: gone * (1.0 - gone) * 3.0 * (1.0 - bead as f32 / 22.0),
                });
            }
        }
    }

    fn water_glints(&mut self, line: f32, count: usize, [middle, spread]: [f32; 2]) {
        let [width, height] = self.half.map(|side| side as f32);
        for at in 0..count {
            let life = self.time * (0.25 + 0.3 * chance(at, 1.0)) + chance(at, 2.0);
            let (trip, along) = (life.floor() as usize, life.fract());
            let depth = chance(at + trip * 31, 3.0).powf(0.7);
            let away = (chance(at + trip * 17, 4.0) - 0.5) * 2.0;
            let x = (middle + away * spread * (0.4 + depth)) * width;
            let y = line + 4.0 + depth * (height - line) * 0.9;
            let shine = (along * PI).sin().powi(2) * 0.5;
            for step in -2i32..=2 {
                self.spark(Spark {
                    x: x + step as f32 * (1.2 + 2.0 * depth),
                    y,
                    reach: 1.3 + 1.5 * depth,
                    shine: shine * (1.0 - step.abs() as f32 * 0.28),
                });
            }
        }
    }

    fn rain(&mut self) {
        let [width, height] = self.half.map(|side| side as f32);
        let size = (height / 768.0).max(0.7);
        self.drops = (0..RAINDROPS)
            .map(|at| {
                let life = self.time / (12.0 + 14.0 * chance(at, 1.0)) + chance(at, 2.0);
                let (trip, along) = (life.floor() as usize, life.fract());
                let slid = along - (along * TAU * 3.0).sin() / (TAU * 3.0) * 0.94;
                let pace = 1.0 - 0.94 * (along * TAU * 3.0).cos();
                let radius = (8.0 + 7.0 * chance(at + trip * 13, 5.0)) * size;
                Drop {
                    x: (0.02 + 0.96 * chance(at + trip * 29, 3.0)) * width + (slid * 9.0 + at as f32).sin() * 2.5,
                    y: (-0.12 + 1.25 * slid) * height,
                    size: radius,
                    trail: radius * (5.0 + 7.0 * pace),
                }
            })
            .collect();
        for at in 0..self.drops.len() {
            let Drop { x, y, size, trail } = self.drops[at];
            let (columns, rows) = ([x - size, x + size], [y - size * 1.35 - trail, y + size * 1.35]);
            let span =
                |[from, to]: [f32; 2], most: usize| [from.floor().max(0.0) as usize, ((to.ceil().max(-1.0) + 1.0) as usize).min(most)];
            let patch = Patch {
                columns: span(columns, self.half[0]),
                rows: span(rows, self.half[1]),
            };
            if patch.columns[0] < patch.columns[1] && patch.rows[0] < patch.rows[1] {
                self.bright.push(patch);
            }
        }
    }

    fn bar_light(&mut self) {
        let dock = self.dock;
        let tall = dock.bottom - dock.top;
        if self.bars.is_empty() || tall < 2.0 {
            return;
        }
        let bars = std::mem::take(&mut self.bars);
        let [width, height] = self.half;
        let pitch = (dock.right - dock.left) / bars.len() as f32;
        let tallest = bars.iter().copied().fold(0.0, f32::max).min(1.0) * tall;
        let rows = [
            (dock.bottom - tallest - 2.0).max(0.0) as usize,
            (dock.bottom as usize + 1).min(height),
        ];
        let columns = [dock.left.max(0.0) as usize, (dock.right.max(0.0) as usize + 1).min(width)];
        if rows[0] < rows[1] && columns[0] < columns[1] {
            self.bright.push(Patch { columns, rows });
        }
        for y in dock.top.max(0.0) as usize..(dock.bottom as usize).min(height) {
            let up = (dock.bottom - y as f32) / tall;
            self.touch(y, dock.left.max(0.0) as usize, (dock.right.max(0.0) as usize + 1).min(width));
            for (index, level) in bars.iter().enumerate() {
                let over = ((level - up) * tall).clamp(0.0, 1.0);
                if over <= 0.0 {
                    continue;
                }
                let from = (dock.left + pitch * (index as f32 + 0.22)).max(0.0);
                let to = from + pitch * 0.56;
                for x in from as usize..(to.ceil() as usize).min(width) {
                    let inside = (to - x as f32).min(x as f32 + 1.0 - from).clamp(0.0, 1.0);
                    self.add(x, y, over * inside * (0.5 - 0.25 * up));
                }
            }
        }
        self.bars = bars;
    }

    pub fn paint(&mut self, rows: Range<u32>, columns: Range<u32>, out: &mut [u32]) {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            return unsafe { self.paint_in_wide_steps(rows, columns, out) };
        }
        self.paint_rows(rows, columns, out);
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    fn paint_in_wide_steps(&mut self, rows: Range<u32>, columns: Range<u32>, out: &mut [u32]) {
        self.paint_rows(rows, columns, out);
    }

    #[inline(always)]
    fn paint_rows(&mut self, rows: Range<u32>, columns: Range<u32>, out: &mut [u32]) {
        let wide = columns.len();
        let span = [
            (columns.start as usize / 2).saturating_sub(1),
            ((columns.end as usize).div_ceil(2) + 1).min(self.half[0]),
        ];
        if self.span != span {
            (self.span, self.held, self.knotted) = (span, [None; 2], [None; 2]);
        }
        for (y, line) in rows.zip(out.chunks_exact_mut(wide)) {
            let last = self.half[1] as i64 - 1;
            let middle = i64::from(y / 2);
            let beside = if y % 2 == 0 { middle - 1 } else { middle + 1 };
            let middle = middle.clamp(0, last) as usize;
            let near = self.half_row(middle, middle);
            let far = self.half_row(beside.clamp(0, last) as usize, middle);
            widen(
                [&self.rows[near], &self.rows[far]],
                &self.grain[y as usize % 8],
                &mut self.mixed,
                columns.start as usize,
                line,
            );
        }
    }

    #[inline(always)]
    fn half_row(&mut self, y: usize, kept: usize) -> usize {
        if let Some(at) = self.held.iter().position(|held| *held == Some(y)) {
            return at;
        }
        let at = usize::from(self.held[0] == Some(kept));
        self.held[at] = Some(y);
        let mut row = std::mem::take(&mut self.rows[at]);
        self.ground(y, &mut row);
        self.brighten(y, &mut row);
        self.rows[at] = row;
        at
    }

    #[inline(always)]
    fn ground(&mut self, y: usize, row: &mut [Vec<u16>; 3]) {
        let [from, to] = self.span;
        let Some(plate) = &self.plate else {
            return self.smooth(y, row);
        };
        let path = match self.motion {
            Motion::Water { .. } => self.paths[y],
            _ => Path {
                row: y,
                slide: MARGIN,
                part: 0,
            },
        };
        let (part, start) = (path.part, path.row * plate.wide + path.slide + from);
        for side in 0..3 {
            let line = &plate.sides[side][start..start + (to - from) + 1];
            for ((pixel, near), next) in row[side][from..to].iter_mut().zip(line).zip(&line[1..]) {
                *pixel = u16::from(*near) * (FINE as u16 - part) + u16::from(*next) * part;
            }
        }
    }

    #[inline(always)]
    fn smooth(&mut self, y: usize, row: &mut [Vec<u16>; 3]) {
        let [from, to] = self.span;
        let (above, past) = (y / SMOOTH * SMOOTH, (y % SMOOTH) as u16);
        for knot in [above, above + SMOOTH] {
            if !self.knotted.contains(&Some(knot)) {
                let other = above + above + SMOOTH - knot;
                let at = usize::from(self.knotted[0] == Some(other));
                self.knotted[at] = Some(knot);
                let mut knots = std::mem::take(&mut self.knots[at]);
                self.knot(knot, &mut knots);
                self.knots[at] = knots;
            }
        }
        let first = usize::from(self.knotted[0] != Some(above));
        let (high, low) = (&self.knots[first], &self.knots[1 - first]);
        for side in 0..3 {
            let pairs = high[side][from..to].iter().zip(&low[side][from..to]);
            for (pixel, (high, low)) in row[side][from..to].iter_mut().zip(pairs) {
                *pixel = high.wrapping_mul(SMOOTH as u16 - past).wrapping_add(low.wrapping_mul(past)) / SMOOTH as u16;
            }
        }
    }

    #[inline(always)]
    fn knot(&mut self, y: usize, row: &mut [Vec<u16>; 3]) {
        let [from, to] = self.span;
        let down = y as f32 / self.half[1] as f32;
        let breath = 0.85 + 0.15 * (self.time * TAU / 19.0).sin();
        let top = (1.0 - down * 2.0).max(0.0).powi(2) * 0.5 * breath;
        let foot = ((down - 0.5) * 1.7).max(0.0).powi(2) * 0.13;
        self.veil_row[from..to].fill(0.0);
        for veil in &self.veils {
            veil.light(y as f32, from, &mut self.veil_row[from..to]);
        }
        for side in 0..3 {
            let (base, [glow, tide]) = (f32::from(self.base[side]), self.light.map(|ink| ink[side]));
            let flat = (base + tide * foot) * FINE;
            let lift = ((glow - base) * top - tide * foot * 0.6) * FINE;
            let light = self.near[from..to]
                .iter()
                .zip(&self.veil_row[from..to])
                .zip(&self.tones[side][from..to]);
            for (pixel, ((near, veil), tone)) in row[side][from..to].iter_mut().zip(light) {
                let now = flat + lift * near;
                *pixel = whole_shade(now + at_least(tone - now * 0.35, 0.0) * veil);
            }
        }
    }

    #[inline(always)]
    fn brighten(&mut self, y: usize, row: &mut [Vec<u16>; 3]) {
        let at = y as f32;
        let width = self.half[0];
        let [mut from, mut to] = self.lit[y];
        let glow = self.glow.filter(|glow| (at - glow.y).abs() < glow.reach);
        if glow.is_none() {
            [from, to] = [from.max(self.span[0]), to.min(self.span[1])];
            while from < to {
                let next = (from + LANE).min(to);
                let shine = &self.shine[y * width + from..y * width + next];
                if shine.iter().fold(0, |any, shine| any | shine) != 0 {
                    for side in 0..3 {
                        let tones = &self.tones[side][from..next];
                        for ((pixel, shine), tone) in row[side][from..next].iter_mut().zip(shine).zip(tones) {
                            let now = f32::from(*pixel);
                            *pixel = whole_shade(now + at_least(tone - now * 0.35, 0.0) * f32::from(*shine) * (1.0 / FULL));
                        }
                    }
                }
                from = next;
            }
            [from, to] = [0, 0];
        } else {
            [from, to] = self.span;
        }
        if from < to {
            let shine = &mut self.row_shine[from..to];
            for (sum, shine) in shine.iter_mut().zip(&self.shine[y * width + from..y * width + to]) {
                *sum = f32::from(*shine) / FULL;
            }
            if let Some(glow) = glow {
                let down = (at - glow.y) / glow.reach;
                for (x, sum) in (from..).zip(shine.iter_mut()) {
                    let across = (x as f32 - glow.x) / glow.reach;
                    let near = at_least(1.0 - across * across - down * down, 0.0);
                    *sum += near * near * glow.shine;
                }
            }
            for side in 0..3 {
                let tones = &self.tones[side][from..to];
                for ((pixel, shine), tone) in row[side][from..to].iter_mut().zip(&*shine).zip(tones) {
                    let now = f32::from(*pixel);
                    *pixel = whole_shade(now + at_least(tone - now * 0.35, 0.0) * shine);
                }
            }
        }
        if let (Some(sprite), Motion::Water { boat: true, .. }) = (&self.sprite, self.motion) {
            let size = sprite.size.map(|side| side as f32 / 336.0);
            let x = self.boat[0] + (self.time * TAU / 23.0).sin() * 3.0 * size[0];
            let rise = (self.time * TAU / 7.0).sin() * 4.0 * size[0];
            sprite.lay(x, self.boat[1] + rise, (self.time * TAU / 9.0).sin() * 0.022, at, self.span, row);
        }
        if let (Some(plate), Motion::Rain) = (&self.plate, self.motion) {
            for drop in &self.drops {
                drop.lay(plate, self.half, y, self.span, row);
            }
        }
    }
}

impl Veil {
    #[inline(always)]
    fn light(&self, at: f32, from: usize, sums: &mut [f32]) {
        if at < self.rows[0] - 1.0 || at > self.rows[1] + 1.0 {
            return;
        }
        let edges = self.high[from..].iter().zip(&self.low[from..]);
        for (((sum, (high, low)), soft), power) in sums.iter_mut().zip(edges).zip(&self.soft[from..]).zip(&self.shine[from..]) {
            let outside = at_least(at_least(high - at, at - low), 0.0) * soft;
            let near = at_least(1.0 - outside, 0.0);
            *sum += near * near * power;
        }
    }
}

impl Drop {
    fn lay(&self, plate: &Plate, [_, height]: [usize; 2], y: usize, [first, last]: [usize; 2], row: &mut [Vec<u16>; 3]) {
        let down = y as f32 - self.y;
        let tall = self.size * 1.35;
        if down > tall || down < -tall - self.trail {
            return;
        }
        let fetch = |side: usize, x: f32, y: f32| {
            let y = (y.max(0.0) as usize).min(height - 1);
            let x = ((x + MARGIN as f32).max(0.0) as usize).min(plate.wide - 1);
            f32::from(plate.sides[side][y * plate.wide + x]) * FINE
        };
        let put = |row: &mut [Vec<u16>; 3], x: usize, cover: f32, seen: [f32; 3]| {
            for side in 0..3 {
                let pixel = &mut row[side][x];
                *pixel = (f32::from(*pixel) * (1.0 - cover) + seen[side].min(255.0 * FINE) * cover) as u16;
            }
        };
        let span = |reach: f32| ((self.x - reach).ceil().max(0.0) as usize).max(first)..((self.x + reach).max(-1.0) as usize + 1).min(last);
        if down < 0.0 {
            let gone = -down / (tall + self.trail);
            let reach = self.size * (0.62 - 0.3 * gone);
            for x in span(reach) {
                let across = (x as f32 - self.x) / reach;
                let cover = ((1.0 - across.abs()) * reach).min(1.0) * (1.0 - gone) * 0.55;
                let seen = [0, 1, 2].map(|side| fetch(side, x as f32 + across * 9.0, y as f32 + 10.0) * (0.92 + 0.3 * across));
                put(row, x, cover.max(0.0), seen);
            }
        }
        let v = down / tall;
        if v.abs() >= 1.0 {
            return;
        }
        let wide = self.size * if v < 0.0 { 1.0 + 0.34 * v } else { 1.0 };
        for x in span(wide) {
            let u = (x as f32 - self.x) / wide;
            let round = u * u + v * v;
            if round >= 1.0 {
                continue;
            }
            let bend = 2.0 + 3.0 * round;
            let rim = 1.0 - round.powi(3) * 0.55;
            let sheen = (1.0 - ((u + 0.32).powi(2) + (v + 0.42).powi(2)) * 14.0).max(0.0) * 150.0 * FINE;
            let low = (v * 0.5 + 0.5) * (1.0 - round) * 26.0 * FINE;
            let seen = [0, 1, 2].map(|side| {
                let through = fetch(side, self.x - u * wide * bend, self.y - v * tall * bend);
                through * 1.18 * rim + sheen + low
            });
            put(row, x, ((1.0 - round.sqrt()) * wide).min(1.0) * 0.94, seen);
        }
    }
}

impl Sprite {
    fn lay(&self, left: f32, top: f32, lean: f32, at: f32, span: [usize; 2], row: &mut [Vec<u16>; 3]) {
        let [width, height] = self.size;
        let (wide, tall) = (width as f32, height as f32);
        let pad = wide * 0.06;
        if at < top - pad || at > top + tall + pad {
            return;
        }
        let pivot = [left + wide * 0.5, top + tall * 0.9];
        let (sin, cos) = lean.sin_cos();
        let ink = |x: i64, y: i64| {
            if x < 0 || y < 0 || x >= width as i64 || y >= height as i64 {
                [0.0; 4]
            } else {
                self.ink[y as usize * width + x as usize]
            }
        };
        let from = ((left - pad).max(0.0) as usize).max(span[0]);
        let to = ((left + wide + pad).max(0.0) as usize).min(span[1]);
        #[allow(clippy::needless_range_loop)]
        for x in from..to {
            let (dx, dy) = (x as f32 - pivot[0], at - pivot[1]);
            let sx = dx * cos + dy * sin + wide * 0.5;
            let sy = dy * cos - dx * sin + tall * 0.9;
            let (column, line) = (sx.floor(), sy.floor());
            let (across, down) = (sx - column, sy - line);
            let mut mixed = [0.0; 4];
            for (step, share) in [
                ([0, 0], (1.0 - across) * (1.0 - down)),
                ([1, 0], across * (1.0 - down)),
                ([0, 1], (1.0 - across) * down),
                ([1, 1], across * down),
            ] {
                let found = ink(column as i64 + step[0], line as i64 + step[1]);
                let weight = share * found[3] / 255.0;
                mixed[3] += weight;
                for side in 0..3 {
                    mixed[side] += found[side] * weight;
                }
            }
            if mixed[3] > 0.0 {
                for side in 0..3 {
                    let pixel = &mut row[side][x];
                    *pixel = (f32::from(*pixel) * (1.0 - mixed[3]) + mixed[side] * FINE) as u16;
                }
            }
        }
    }
}

#[inline(always)]
fn widen([near, far]: [&[Vec<u16>; 3]; 2], grain: &[Vec<u16>; 2], mixed: &mut [Vec<u16>; 3], start: usize, out: &mut [u32]) {
    let count = near[0].len();
    let from = (start / 2).saturating_sub(1);
    let to = ((start + out.len()).div_ceil(2) + 1).min(count);
    for side in 0..3 {
        let pair = near[side][from..to].iter().zip(&far[side][from..to]);
        for (mixed, (near, far)) in mixed[side][from..to].iter_mut().zip(pair) {
            *mixed = near * 3 + far;
        }
    }
    let side = |side: usize, x: usize, odd: usize| {
        let beside = if odd == 0 { x.saturating_sub(1) } else { (x + 1).min(count - 1) };
        u32::from((mixed[side][x] * 3 + mixed[side][beside] + grain[odd][x]) >> 8)
    };
    let single = |at: usize| {
        let (x, odd) = (at / 2, at % 2);
        0xFF00_0000 | (side(0, x, odd) << 16) | (side(1, x, odd) << 8) | side(2, x, odd)
    };
    let first = (start.div_ceil(2)).max(1);
    let last = ((start + out.len()) / 2).min(count - 1);
    if first >= last {
        for (at, pixel) in out.iter_mut().enumerate() {
            *pixel = single(start + at);
        }
        return;
    }
    let (head, rest) = out.split_at_mut(first * 2 - start);
    let (middle, tail) = rest.split_at_mut((last - first) * 2);
    for (at, pixel) in head.iter_mut().enumerate() {
        *pixel = single(start + at);
    }
    for (at, pixel) in tail.iter_mut().enumerate() {
        *pixel = single(last * 2 + at);
    }
    let long = last - first;
    let halves = middle.as_chunks_mut::<2>().0;
    let halves = &mut halves.as_flattened_mut()[..long * 2];
    let quads = unsafe { std::slice::from_raw_parts_mut(halves.as_mut_ptr().cast::<[u16; 4]>(), long) };
    let [red, green, blue] = [0, 1, 2].map(|side| {
        let all = &mixed[side];
        Beside {
            before: &all[first - 1..last - 1],
            here: &all[first..last],
            after: &all[first + 1..last + 1],
        }
    });
    let (even, odd) = (&grain[0][first..last], &grain[1][first..last]);
    for (((((quad, red), green), blue), even), odd) in quads
        .as_chunks_mut::<LANE>()
        .0
        .iter_mut()
        .zip(red.chunks())
        .zip(green.chunks())
        .zip(blue.chunks())
        .zip(even.as_chunks::<LANE>().0)
        .zip(odd.as_chunks::<LANE>().0)
    {
        let (red, green, blue) = (red.sides(even, odd), green.sides(even, odd), blue.sides(even, odd));
        for x in 0..LANE {
            quad[x] = [
                green.0[x] & 0xFF00 | blue.0[x] >> 8,
                0xFF00 | red.0[x] >> 8,
                green.1[x] & 0xFF00 | blue.1[x] >> 8,
                0xFF00 | red.1[x] >> 8,
            ];
        }
    }
    let done = first + long / LANE * LANE;
    for (at, pixel) in middle[(done - first) * 2..].iter_mut().enumerate() {
        *pixel = single(done * 2 + at);
    }
}

struct Beside<'a> {
    before: &'a [u16],
    here: &'a [u16],
    after: &'a [u16],
}

struct Three<'a> {
    before: &'a [u16; LANE],
    here: &'a [u16; LANE],
    after: &'a [u16; LANE],
}

impl Beside<'_> {
    #[inline(always)]
    fn chunks(&self) -> impl Iterator<Item = Three<'_>> {
        let beside = self.before.as_chunks::<LANE>().0.iter().zip(self.after.as_chunks::<LANE>().0);
        let all = self.here.as_chunks::<LANE>().0.iter().zip(beside);
        all.map(|(here, (before, after))| Three { before, here, after })
    }
}

impl Three<'_> {
    #[inline(always)]
    fn sides(&self, even: &[u16; LANE], odd: &[u16; LANE]) -> ([u16; LANE], [u16; LANE]) {
        let mut sides = ([0; LANE], [0; LANE]);
        for x in 0..LANE {
            let middle = self.here[x].wrapping_mul(3);
            sides.0[x] = middle.wrapping_add(self.before[x]).wrapping_add(even[x]);
            sides.1[x] = middle.wrapping_add(self.after[x]).wrapping_add(odd[x]);
        }
        sides
    }
}

const _: () = assert!(cfg!(target_endian = "little"));

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(window: [u32; 2], motion: Motion) -> Sky {
        let scene = Scene {
            motion,
            window,
            base: [15, 12, 31],
            shade: 0.2,
            picture: None,
            sprite: None,
        };
        let mut sky = Sky::new(scene).unwrap();
        sky.lit(Light {
            accent: [176, 160, 255],
            tide: [127, 216, 242],
            glow: [46, 110, 142],
        });
        sky
    }

    #[test]
    fn a_part_matches_the_whole_picture() {
        let window = [301, 203];
        let mut sky = plain(window, Motion::Ribbons);
        sky.dance(
            &[0.4, 0.9, 0.2],
            0.3,
            Dock {
                left: 10.0,
                right: 130.0,
                top: 80.0,
                bottom: 99.0,
            },
        );
        sky.advance(33.0);
        let mut whole = vec![0; 301 * 203];
        sky.paint(0..203, 0..301, &mut whole);
        for (left, right, top, foot) in [(0, 301, 5, 9), (17, 64, 90, 140), (299, 301, 0, 203), (4, 5, 7, 8)] {
            let wide = (right - left) as usize;
            let mut part = vec![0; wide * (foot - top) as usize];
            sky.paint(top..foot, left..right, &mut part);
            for (y, line) in (top as usize..).zip(part.chunks(wide)) {
                assert_eq!(line, &whole[y * 301 + left as usize..][..wide]);
            }
        }
        assert!(whole.iter().all(|pixel| pixel >> 24 == 255));
    }

    #[test]
    fn a_picture_is_fitted_as_well_as_the_usual_way_but_without_its_memory() {
        let picture = image::RgbImage::from_fn(97, 61, |x, y| image::Rgb([(x * 2) as u8, (y * 4) as u8, ((x * y) % 251) as u8]));
        for size in [[40, 30], [97, 61], [200, 150]] {
            let usual = image::imageops::resize(&picture, size[0], size[1], image::imageops::FilterType::Triangle);
            let ours = fitted(&picture, [0, 0], [97, 61], size);
            assert!(ours.iter().zip(usual.iter()).all(|(one, other)| one.abs_diff(*other) <= 1));
        }
        let corner = fitted(&picture, [10, 20], [5, 5], [5, 5]);
        assert_eq!(corner.get_pixel(0, 0), picture.get_pixel(10, 20));
    }

    #[test]
    fn redoing_only_what_changed_gives_the_same_picture_as_redoing_everything() {
        let picture: Vec<u8> = {
            let noise = image::RgbImage::from_fn(480, 300, |x, y| image::Rgb([(x / 2) as u8, (y / 2) as u8, (x * y / 600) as u8]));
            let mut bytes = Vec::new();
            image::codecs::jpeg::JpegEncoder::new(&mut bytes).encode_image(&noise).unwrap();
            bytes
        };
        let picture: &'static [u8] = Box::leak(picture.into_boxed_slice());
        for (motion, window, frames, fewest) in [
            (Motion::Rain, [451u32, 307u32], 150, 60),
            (Motion::Water { line: 0.46, boat: true }, [901, 607], 40, 15),
            (Motion::Water { line: 0.66, boat: false }, [901, 607], 40, 15),
            (Motion::Ribbons, [451, 307], 20, 0),
        ] {
            let new = || {
                let sprite = Sprite {
                    size: [88, 69],
                    ink: vec![[200.0, 120.0, 90.0, 210.0]; 88 * 69],
                };
                let scene = Scene {
                    motion,
                    window,
                    base: [15, 12, 31],
                    shade: 0.2,
                    picture: (motion != Motion::Ribbons).then_some(picture),
                    sprite: Some(sprite),
                };
                Sky::new(scene).unwrap()
            };
            let (mut kept, mut fresh) = (new(), new());
            let size = window[0] as usize * window[1] as usize;
            let (mut shown, mut wanted) = (vec![0; size], vec![0; size]);
            let mut small = 0;
            for frame in 0..frames {
                let time = 20.0 + frame as f32 * 0.071;
                let bars = [0.2 + (frame as f32 * 0.3).sin().abs() * 0.8, 0.5, 0.1];
                let bars = if frame % 20 < 12 { &bars[..] } else { &[] };
                let dock = Dock {
                    left: 20.0,
                    right: 200.0,
                    top: 120.0,
                    bottom: 146.0,
                };
                for sky in [&mut kept, &mut fresh] {
                    sky.dance(bars, 0.3, dock);
                    sky.advance(time);
                }
                fresh.paint(0..window[1], 0..window[0], &mut wanted);
                match kept.changes() {
                    None => kept.paint(0..window[1], 0..window[0], &mut shown),
                    Some(parts) => {
                        small += 1;
                        for [left, top, right, foot] in parts {
                            let wide = (right - left) as usize;
                            let mut part = vec![0; wide * (foot - top) as usize];
                            kept.paint(top..foot, left..right, &mut part);
                            for (y, line) in (top as usize..).zip(part.chunks(wide)) {
                                shown[y * window[0] as usize + left as usize..][..wide].copy_from_slice(line);
                            }
                        }
                    }
                }
                let wrong = shown.iter().zip(&wanted).position(|(one, other)| one != other);
                assert_eq!(
                    wrong.map(|at| (at % window[0] as usize, at / window[0] as usize)),
                    None,
                    "{motion:?} at frame {frame}"
                );
            }
            assert!(small >= fewest, "{motion:?} was redone whole too often: {small}");
        }
    }

    #[test]
    fn newer_processors_paint_the_very_same_picture() {
        for motion in [Motion::Ribbons, Motion::Rain, Motion::Water { line: 0.5, boat: false }] {
            let mut sky = plain([640, 400], motion);
            sky.advance(21.3);
            let mut pictures = [vec![0; 640 * 400], vec![0; 640 * 400]];
            sky.paint(0..400, 0..640, &mut pictures[0]);
            sky.advance(21.3);
            sky.paint_rows(0..400, 0..640, &mut pictures[1]);
            assert!(pictures[0] == pictures[1]);
        }
    }

    #[test]
    fn every_window_size_and_time_can_be_painted() {
        for window in [[16, 16], [940, 600], [3000, 700], [701, 1999]] {
            for motion in [Motion::Ribbons, Motion::Rain, Motion::Water { line: 0.5, boat: true }] {
                let mut sky = plain(window, motion);
                for time in [0.0, 23.5, 999.0, 86_400.0] {
                    sky.advance(time);
                    let mut out = vec![0; window[0] as usize * 8];
                    sky.paint(window[1] - 8..window[1], 0..window[0], &mut out);
                }
            }
        }
    }
}
