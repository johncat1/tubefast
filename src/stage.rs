use eframe::egui::{Color32, ColorImage};
use std::rc::Rc;

pub const TEXT_SIZE: f32 = 25.0;
pub const WIDEST: f32 = 540.0;
pub const ROWS: usize = 3;
const TALLEST: f32 = 270.0;
const SIDE_PAD: f32 = 26.0;
const TOP_PAD: f32 = 15.0;
const GAP: f32 = 7.0;
const RADIUS: f32 = 24.0;
const SHADOW: f32 = 24.0;
const SHADOW_DROP: f32 = 7.0;
const HALO_PAD: f32 = 9.0;
const HALO_REACH: f32 = 3.4;
const EDGE_FADE: f32 = 13.0;
const NEIGHBOUR_SIZE: f32 = 0.64;
const NEIGHBOUR_LIGHT: f32 = 0.5;
const LOOSE_LIGHT: f32 = 0.72;
const ENTER_FROM: f32 = 24.0;
const SLIDE: f32 = 16.0;
const GLASS_COVER: f32 = 0.74;
const LONGEST_STEP: f32 = 0.05;
const SPRING_STEP: f32 = 1.0 / 240.0;
const NIGHT: [f32; 3] = [17.0, 17.0, 22.0];
const PAPER: [f32; 3] = [252.0, 252.0, 254.0];
const PAPER_COVER: f32 = 0.96;
const PAPER_INK: [u32; 3] = [26, 30, 40];
const TAIL: f32 = 10.0;
const OPEN_NEIGHBOUR_LIGHT: f32 = 0.66;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Cloth {
    #[default]
    Glass,
    Bubble,
    Clean,
    Caption,
}

impl Cloth {
    pub fn alone(self) -> bool {
        matches!(self, Self::Bubble | Self::Caption)
    }

    pub fn loud(self) -> bool {
        self == Self::Caption
    }

    fn open(self) -> bool {
        matches!(self, Self::Clean | Self::Caption)
    }
}

pub fn blurred(ink: &[u16], [width, height]: [usize; 2], reach: usize) -> Vec<u16> {
    let share = 65_536 / (2 * reach as u32 + 1);
    let mut across = vec![0_u16; ink.len()];
    for (from, to) in ink.chunks_exact(width).zip(across.chunks_exact_mut(width)) {
        let mut sum: u32 = from[..reach.min(width)].iter().map(|ink| u32::from(*ink)).sum();
        for x in 0..width {
            sum += from.get(x + reach).map_or(0, |ink| u32::from(*ink));
            sum -= if x > reach { u32::from(from[x - reach - 1]) } else { 0 };
            to[x] = ((u64::from(sum) * u64::from(share)) >> 16) as u16;
        }
    }
    let mut down = vec![0_u16; ink.len()];
    let mut sums = vec![0_u32; width];
    for row in across.chunks_exact(width).take(reach) {
        sums.iter_mut().zip(row).for_each(|(sum, ink)| *sum += u32::from(*ink));
    }
    for y in 0..height {
        if y + reach < height {
            let row = &across[(y + reach) * width..][..width];
            sums.iter_mut().zip(row).for_each(|(sum, ink)| *sum += u32::from(*ink));
        }
        if y > reach {
            let row = &across[(y - reach - 1) * width..][..width];
            sums.iter_mut().zip(row).for_each(|(sum, ink)| *sum -= u32::from(*ink));
        }
        for (to, sum) in down[y * width..][..width].iter_mut().zip(&sums) {
            *to = ((u64::from(*sum) * u64::from(share)) >> 16) as u16;
        }
    }
    down
}

pub struct Print {
    size: [usize; 2],
    pad: usize,
    layers: Vec<u32>,
}

impl Print {
    pub fn of(words: &ColorImage, scale: f32) -> Self {
        let pad = (HALO_PAD * scale).ceil() as usize;
        let size = [words.width() + pad * 2, words.height() + pad * 2];
        let mut ink = vec![0_u16; size[0] * size[1]];
        for y in 0..words.height() {
            for x in 0..words.width() {
                ink[(y + pad) * size[0] + x + pad] = u16::from(words[(x, y)].a()) << 7;
            }
        }
        let reach = ((HALO_REACH * scale).round() as usize).clamp(1, (pad / 2).max(1));
        let halo = blurred(&blurred(&ink, size, reach), size, reach);
        let packed = |(ink, halo): (&u16, &u16)| u32::from(ink >> 7) << 16 | ((u32::from(*halo) * 230) >> 14).min(255);
        Self {
            size,
            pad,
            layers: ink.iter().zip(&halo).map(packed).collect(),
        }
    }

    fn words(&self) -> [f32; 2] {
        self.size.map(|side| (side - 2 * self.pad) as f32)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub at: f32,
    speed: f32,
    pub to: f32,
}

impl Spring {
    pub fn resting(at: f32) -> Self {
        Self { at, speed: 0.0, to: at }
    }

    pub fn step(&mut self, passed: f32, pull: f32, calm: f32, close: f32) -> bool {
        let steps = (passed / SPRING_STEP).ceil().max(1.0);
        let step = passed / steps;
        for _ in 0..steps as usize {
            self.speed += (pull * pull * (self.to - self.at) - 2.0 * calm * pull * self.speed) * step;
            self.at += self.speed * step;
        }
        let near = (self.to - self.at).abs() < close && self.speed.abs() < close * pull;
        if near {
            *self = Self::resting(self.to);
        }
        !near
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

impl Part {
    fn with(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

pub struct Canvas<'a> {
    pub pixels: &'a mut [[u8; 4]],
    pub width: usize,
}

struct Line {
    index: usize,
    print: Rc<Print>,
    middle: Spring,
    size: Spring,
    light: Spring,
    glow: Spring,
}

impl Line {
    fn aim(&mut self, middle: f32, size: f32, light: f32, glow: f32) {
        (self.middle.to, self.size.to) = (middle, size);
        (self.light.to, self.glow.to) = (light, glow);
    }

    fn step(&mut self, passed: f32, scale: f32) -> bool {
        let moved = self.middle.step(passed, 15.0, 0.84, 0.25 * scale);
        let grown = self.size.step(passed, 15.0, 0.84, 0.002);
        let lit = self.light.step(passed, 13.0, 1.0, 0.01);
        let glowed = self.glow.step(passed, 12.0, 1.0, 0.01);
        moved | grown | lit | glowed
    }
}

struct Pane {
    cap: usize,
    side: usize,
    pixels: Vec<[u8; 4]>,
}

fn blend(one: [f32; 3], other: [f32; 3], share: f32) -> [f32; 3] {
    std::array::from_fn(|side| one[side] + (other[side] - one[side]) * share)
}

fn channels(color: Color32) -> [f32; 3] {
    [color.r(), color.g(), color.b()].map(f32::from)
}

impl Pane {
    fn of(cloth: Cloth, tint: Color32, scale: f32) -> Self {
        let paper = cloth == Cloth::Bubble;
        let (radius, reach) = (RADIUS * scale, (SHADOW * scale).ceil());
        let cap = (radius + reach).ceil() as usize + 1;
        let side = cap * 2 + 1;
        let half = side as f32 / 2.0 - reach;
        let outside = |x: f32, y: f32| {
            let (across, down) = (x.abs() - half + radius, y.abs() - half + radius);
            across.max(0.0).hypot(down.max(0.0)) + across.max(down).min(0.0) - radius
        };
        let glass = if paper {
            PAPER
        } else {
            blend(NIGHT, channels(tint).map(|ink| ink * 0.42), 0.55)
        };
        let whole = if paper { PAPER_COVER } else { GLASS_COVER };
        let middle = side as f32 / 2.0;
        let pixel = |at: usize| {
            let (x, y) = ((at % side) as f32 + 0.5 - middle, (at / side) as f32 + 0.5 - middle);
            let edge = outside(x, y);
            let inside = (0.5 - edge).clamp(0.0, 1.0);
            let below = outside(x, y - SHADOW_DROP * scale).max(0.0) / (reach - SHADOW_DROP * scale).max(1.0);
            let shadow = 0.42 * (1.0 - below).clamp(0.0, 1.0).powi(3);
            let from_top = ((y + half) / (radius * 1.6)).clamp(0.0, 1.0);
            let rim = (1.0 - (edge + 0.9 * scale).abs() / (0.9 * scale)).clamp(0.0, 1.0);
            let shine = 0.085 * (1.0 - from_top).powi(2) + rim * (0.07 + 0.22 * (1.0 - from_top));
            let color = blend(glass, [255.0; 3], shine);
            let cover = (whole + rim * 0.12).min(1.0) * inside;
            let all = cover + shadow * (1.0 - cover);
            let [red, green, blue] = color.map(|ink| (ink * cover + 0.5) as u8);
            [blue, green, red, (all * 255.0 + 0.5) as u8]
        };
        Self {
            cap,
            side,
            pixels: (0..side * side).map(pixel).collect(),
        }
    }

    fn lay(&self, canvas: &mut Canvas, part: Part) {
        let (width, height) = (part.right - part.left, part.bottom - part.top);
        for y in 0..height {
            let row = if y < self.cap {
                y
            } else if height - y <= self.cap {
                self.side - (height - y)
            } else {
                self.cap
            };
            let from = &self.pixels[row * self.side..][..self.side];
            let onto = &mut canvas.pixels[(part.top + y) * canvas.width + part.left..][..width];
            let cap = self.cap.min(width / 2);
            onto[..cap].copy_from_slice(&from[..cap]);
            onto[cap..width - cap].fill(from[self.cap]);
            onto[width - cap..].copy_from_slice(&from[self.side - cap..]);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub tint: Color32,
    pub loose: bool,
    pub cloth: Cloth,
}

pub struct Stage {
    pub size: [usize; 2],
    scale: f32,
    tone: Tone,
    pane: Pane,
    lines: Vec<Line>,
    current: Option<usize>,
    card: [Spring; 2],
    shown: Spring,
    painted_at: Option<f32>,
    drawn: Option<Part>,
    settled: bool,
}

impl Stage {
    pub fn new(widest: f32, scale: f32, tone: Tone) -> Self {
        let edge = SHADOW.mul_add(2.0, 4.0);
        let size = [widest + SIDE_PAD * 2.0 + edge, TALLEST + edge];
        Self {
            size: size.map(|side| (side * scale).ceil() as usize),
            scale,
            tone,
            pane: Pane::of(tone.cloth, tone.tint, scale),
            lines: Vec::new(),
            current: None,
            card: [Spring::resting(0.0); 2],
            shown: Spring::resting(0.0),
            painted_at: None,
            drawn: None,
            settled: true,
        }
    }

    pub fn dress(&mut self, tone: Tone) {
        if (self.tone.tint, self.tone.cloth) != (tone.tint, tone.cloth) {
            self.pane = Pane::of(tone.cloth, tone.tint, self.scale);
            self.settled = false;
            self.drawn = None;
        }
        self.tone = tone;
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn hide(&mut self) {
        if self.current.take().is_some() {
            self.shown.to = 0.0;
            self.settled = false;
        }
    }

    pub fn show(&mut self, line: usize, around: [Option<usize>; 2], print_of: &mut dyn FnMut(usize) -> Rc<Print>) {
        let fresh = self.lines.is_empty() || self.shown.at < 0.02;
        if fresh {
            self.lines.clear();
        }
        let wanted: Vec<usize> = [around[0], Some(line), around[1]].into_iter().flatten().collect();
        let prints: Vec<(usize, Rc<Print>)> = wanted
            .iter()
            .map(|index| {
                let known = self
                    .lines
                    .iter()
                    .find(|known| known.index == *index)
                    .map(|known| known.print.clone());
                (*index, known.unwrap_or_else(|| print_of(*index)))
            })
            .collect();
        let size_of = |index: usize| if index == line { 1.0 } else { NEIGHBOUR_SIZE };
        let gap = GAP * self.scale;
        let tall = prints.iter().map(|(index, print)| print.words()[1] * size_of(*index)).sum::<f32>() + gap * (prints.len() - 1) as f32;
        let wide = prints
            .iter()
            .map(|(index, print)| print.words()[0] * size_of(*index))
            .fold(0.0, f32::max);
        let least = RADIUS * 2.0 * self.scale;
        let card = [
            (wide + SIDE_PAD * 2.0 * self.scale).max(least * 1.6),
            (tall + TOP_PAD * 2.0 * self.scale).max(least),
        ];
        let away = ENTER_FROM * self.scale;
        for left in self.lines.iter_mut().filter(|known| !wanted.contains(&known.index)) {
            let to = if left.index < line {
                -card[1] / 2.0 - away
            } else {
                card[1] / 2.0 + away
            };
            left.aim(to, NEIGHBOUR_SIZE * 0.9, 0.0, 0.0);
        }
        let mut top = -tall / 2.0;
        for (index, print) in prints {
            let size = size_of(index);
            let height = print.words()[1] * size;
            let (middle, singing) = (top + height / 2.0, index == line);
            top += height + gap;
            let light = match (singing, self.tone.loose) {
                (true, false) => 1.0,
                (true, true) => 0.92,
                (false, true) => LOOSE_LIGHT,
                (false, false) if self.tone.cloth.open() => OPEN_NEIGHBOUR_LIGHT,
                (false, false) => NEIGHBOUR_LIGHT,
            };
            let glow = f32::from(u8::from(singing && !self.tone.loose));
            let known = self.lines.iter().position(|known| known.index == index);
            let at = known.unwrap_or_else(|| {
                let from = if fresh {
                    middle
                } else {
                    middle + if index < line { -away } else { away }
                };
                self.lines.push(Line {
                    index,
                    print,
                    middle: Spring::resting(from),
                    size: Spring::resting(size),
                    light: Spring::resting(if fresh { light } else { 0.0 }),
                    glow: Spring::resting(0.0),
                });
                self.lines.len() - 1
            });
            self.lines[at].aim(middle, size, light, glow);
        }
        for (side, to) in self.card.iter_mut().zip(card) {
            if fresh {
                *side = Spring::resting(to);
            }
            side.to = to;
        }
        self.shown.to = 1.0;
        (self.current, self.settled) = (Some(line), false);
    }

    pub fn moving(&self) -> bool {
        !self.settled
    }

    pub fn entrance(&self) -> (f32, f32) {
        let shown = self.shown.at.clamp(0.0, 1.0);
        ((1.0 - shown) * SLIDE * self.scale, shown)
    }

    fn room(&self) -> Part {
        let edge = (SHADOW * self.scale).ceil() * 2.0;
        let sides = [0, 1].map(|side| {
            let whole = self.size[side];
            let taken = ((self.card[side].at + edge).round() as usize).clamp((self.pane.cap * 2 + 1).min(whole), whole);
            let from = (whole - taken) / 2;
            (from, from + taken)
        });
        Part {
            left: sides[0].0,
            right: sides[0].1,
            top: sides[1].0,
            bottom: sides[1].1,
        }
    }

    pub fn paint(&mut self, canvas: &mut Canvas, now: f32) -> Option<Part> {
        if self.settled {
            self.painted_at = None;
            return None;
        }
        let passed = self.painted_at.map_or(1.0 / 120.0, |last| now - last).clamp(0.0, LONGEST_STEP);
        self.painted_at = Some(now);
        let mut moving = self.shown.step(passed, 14.0, 1.0, 0.004);
        for side in &mut self.card {
            moving |= side.step(passed, 15.0, 0.84, 0.3 * self.scale);
        }
        for line in &mut self.lines {
            moving |= line.step(passed, self.scale);
        }
        self.lines.retain(|line| line.light.to > 0.0 || line.light.at > 0.01);
        self.settled = !moving;
        if self.shown.to == 0.0 && self.shown.at <= 0.004 {
            self.lines.clear();
            self.settled = true;
        }
        let room = self.room();
        let part = self.drawn.map_or(room, |drawn| drawn.with(room));
        for row in canvas.pixels.chunks_exact_mut(canvas.width).take(part.bottom).skip(part.top) {
            row[part.left..part.right].fill([0; 4]);
        }
        self.drawn = (!self.lines.is_empty()).then_some(room);
        if self.lines.is_empty() {
            return Some(part);
        }
        if !self.tone.cloth.open() {
            self.pane.lay(canvas, room);
        }
        let edge = (SHADOW * self.scale).ceil() as usize;
        let inner = Part {
            left: room.left + edge,
            top: room.top + edge,
            right: room.right - edge,
            bottom: room.bottom - edge,
        };
        if self.tone.cloth == Cloth::Bubble {
            tail(canvas, self.size[0] as f32 / 2.0, inner.bottom, TAIL * self.scale);
        }
        let tint = blend(channels(self.tone.tint), [255.0; 3], 0.35).map(|ink| ink as u32);
        let pen = match self.tone.cloth {
            Cloth::Glass => Pen {
                ink: [255; 3],
                halo: tint,
                lit: 0.55,
                always: 0.0,
            },
            Cloth::Bubble => Pen {
                ink: PAPER_INK,
                halo: PAPER_INK,
                lit: 0.0,
                always: 0.0,
            },
            Cloth::Clean | Cloth::Caption => Pen {
                ink: [255; 3],
                halo: [4, 6, 14],
                lit: 0.0,
                always: 0.92,
            },
        };
        for line in &self.lines {
            write(canvas, self.size, line, inner, EDGE_FADE * self.scale, &pen);
        }
        Some(part)
    }
}

fn between(one: u32, other: u32, share: u32) -> u32 {
    const HALF: u32 = 0x00ff_00ff;
    let even = ((one & HALF) * (256 - share) + (other & HALF) * share) >> 8;
    let odd = ((one >> 8) & HALF) * (256 - share) + ((other >> 8) & HALF) * share;
    even & HALF | odd & !HALF
}

fn part_of(ink: u32, level: u32) -> u32 {
    let product = ink * level + 128;
    (product + (product >> 8)) >> 8
}

struct Pen {
    ink: [u32; 3],
    halo: [u32; 3],
    lit: f32,
    always: f32,
}

fn tail(canvas: &mut Canvas, middle: f32, top: usize, reach: f32) {
    for y in 0..reach.ceil() as usize {
        let half = (reach - y as f32 - 0.5) * 1.05;
        for x in (middle - half - 1.0).max(0.0) as usize..(middle + half + 1.0) as usize {
            let cover = (half + 0.5 - (x as f32 + 0.5 - middle).abs()).clamp(0.0, 1.0) * PAPER_COVER;
            let through = 1.0 - cover;
            let onto = &mut canvas.pixels[(top + y) * canvas.width + x];
            let paper = [PAPER[2], PAPER[1], PAPER[0], 255.0];
            *onto = std::array::from_fn(|side| (paper[side] * cover + f32::from(onto[side]) * through) as u8);
        }
    }
}

fn write(canvas: &mut Canvas, size: [usize; 2], line: &Line, inner: Part, fade: f32, pen: &Pen) {
    let (light, scale) = (line.light.at.clamp(0.0, 1.0), line.size.at.max(0.05));
    if light <= 0.004 {
        return;
    }
    let print = &line.print;
    let (width, height) = (print.size[0], print.size[1]);
    let mut left = (size[0] as f32 - width as f32 * scale) / 2.0;
    let mut top = size[1] as f32 / 2.0 + line.middle.at - height as f32 * scale / 2.0;
    let still = scale == 1.0 && line.middle.speed == 0.0;
    if still {
        (left, top) = (left.round(), top.round());
    }
    let from_y = inner.top.max(top.floor().max(0.0) as usize);
    let to_y = inner.bottom.min((top + height as f32 * scale).ceil().max(0.0) as usize);
    let from_x = inner.left.max(left.floor().max(0.0) as usize);
    let to_x = inner.right.min((left + width as f32 * scale).ceil().max(0.0) as usize);
    if from_x >= to_x {
        return;
    }
    let glow_level = line.glow.at.clamp(0.0, 1.0) * pen.lit + pen.always;
    let step = (65_536.0 / scale) as i64;
    let begins = (((0.5 - left) / scale - 0.5) * 65_536.0) as i64 + from_x as i64 * step;
    let [red, green, blue] = pen.halo;
    let inks = [pen.ink[2], pen.ink[1], pen.ink[0], 255];
    for y in from_y..to_y {
        let near = ((y - inner.top) as f32 + 0.5).min((inner.bottom - y) as f32 - 0.5) / fade;
        let level = light * near.clamp(0.0, 1.0);
        let (ink_level, glow_level) = ((level * 256.0) as u32, (level * glow_level * 256.0) as u32);
        let source_y = ((y as f32 + 0.5 - top) / scale - 0.5).max(0.0);
        let (up, below) = ((source_y as usize).min(height - 1), (source_y.fract() * 256.0) as u32);
        let here = &print.layers[up * width..][..width];
        let there = &print.layers[(up + 1).min(height - 1) * width..][..width];
        let mut source_x = begins;
        for onto in &mut canvas.pixels[y * canvas.width..][from_x..to_x] {
            let across = source_x >> 16;
            let beside = ((source_x >> 8) & 255) as u32;
            source_x += step;
            if across < 0 || across >= width as i64 {
                continue;
            }
            let (across, right) = (across as usize, (across as usize + 1).min(width - 1));
            let around = [here[across], here[right], there[across], there[right]];
            if around == [0; 4] {
                continue;
            }
            let mixed = between(between(around[0], around[1], beside), between(around[2], around[3], beside), below);
            let halo = ((mixed & 255) * glow_level) >> 8;
            let ink = ((mixed >> 16) * ink_level) >> 8;
            for ((side, color), own) in onto.iter_mut().zip([blue, green, red, 255]).zip(inks) {
                let glowing = part_of(color, halo) + part_of(u32::from(*side), 255 - halo);
                *side = (part_of(own, ink) + part_of(glowing, 255 - ink)).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TONE: Tone = Tone {
        tint: Color32::from_rgb(90, 160, 255),
        loose: false,
        cloth: Cloth::Glass,
    };

    fn block(width: usize, rows: usize) -> Rc<Print> {
        Rc::new(Print::of(&ColorImage::filled([width, 30 * rows], Color32::WHITE), 1.0))
    }

    fn stage(scale: f32) -> (Stage, Vec<[u8; 4]>) {
        let stage = Stage::new(WIDEST, scale, TONE);
        let pixels = vec![[0; 4]; stage.size[0] * stage.size[1]];
        (stage, pixels)
    }

    fn play(stage: &mut Stage, pixels: &mut [[u8; 4]], from: f32, seconds: f32, rate: f32) -> usize {
        let width = stage.size[0];
        let frames = (seconds * rate) as usize;
        (0..frames)
            .filter(|frame| stage.paint(&mut Canvas { pixels, width }, from + *frame as f32 / rate).is_some())
            .count()
    }

    #[test]
    fn springs_arrive_in_the_same_place_at_any_frame_rate_and_then_rest() {
        let mut ends = Vec::new();
        for rate in [30.0, 60.0, 120.0, 240.0] {
            let mut spring = Spring::resting(0.0);
            spring.to = 100.0;
            let (mut after_a_bit, mut furthest, mut moving) = (0.0, 0.0_f32, true);
            for frame in 1..=(rate as usize * 2) {
                moving = spring.step(1.0 / rate, 15.0, 0.84, 0.1);
                furthest = furthest.max(spring.at);
                if frame == rate as usize / 10 {
                    after_a_bit = spring.at;
                }
            }
            assert!(!moving && spring.at == 100.0 && furthest < 103.0, "{rate} {furthest}");
            ends.push(after_a_bit);
        }
        assert!(ends.iter().all(|end| (end - ends[0]).abs() < 6.0), "{ends:?}");
    }

    #[test]
    fn a_line_glides_from_waiting_to_sung_and_nothing_is_painted_once_it_rests() {
        let (mut stage, mut pixels) = stage(1.0);
        let mut made = Vec::new();
        let mut print = |line| {
            made.push(line);
            block(200, 1)
        };
        stage.show(0, [None, Some(1)], &mut print);
        assert_eq!(stage.entrance().1, 0.0);
        play(&mut stage, &mut pixels, 0.0, 2.0, 60.0);
        assert!(!stage.moving() && stage.entrance() == (0.0, 1.0));
        assert_eq!(play(&mut stage, &mut pixels, 2.0, 1.0, 60.0), 0);
        let waiting = stage.lines[1].middle.at;
        stage.show(1, [Some(0), Some(2)], &mut print);
        play(&mut stage, &mut pixels, 3.0, 0.05, 120.0);
        let line = stage.lines.iter().find(|line| line.index == 1).unwrap();
        assert!(line.middle.at < waiting && line.size.at > NEIGHBOUR_SIZE && line.size.at < 1.0);
        let painted = play(&mut stage, &mut pixels, 3.05, 3.0, 120.0);
        assert!((20..130).contains(&painted), "{painted}");
        assert_eq!(made, [0, 1, 2]);
        stage.hide();
        play(&mut stage, &mut pixels, 7.0, 1.5, 60.0);
        assert!(stage.empty() && !stage.moving() && pixels.iter().all(|pixel| *pixel == [0; 4]));
    }

    #[test]
    fn jumping_around_quickly_never_piles_up_lines_or_leaves_anything_behind() {
        let (mut stage, mut pixels) = stage(1.0);
        for jump in 0..200_usize {
            let line = jump * 7 % 40;
            stage.show(line, [line.checked_sub(1), Some(line + 1)], &mut |line| {
                block(120 + line * 9, 1 + line % 3)
            });
            if jump % 9 == 0 {
                stage.hide();
            }
            play(&mut stage, &mut pixels, jump as f32 * 0.05, 0.05, 120.0);
            assert!(stage.lines.len() < 40, "{}", stage.lines.len());
        }
        stage.show(3, [Some(2), Some(4)], &mut |_| block(200, 1));
        play(&mut stage, &mut pixels, 20.0, 3.0, 120.0);
        let settled = pixels.clone();
        let (mut fresh, mut clean) = self::stage(1.0);
        fresh.show(3, [Some(2), Some(4)], &mut |_| block(200, 1));
        for line in &mut stage.lines {
            assert!(line.light.to > 0.0);
        }
        play(&mut fresh, &mut clean, 0.0, 3.0, 120.0);
        assert_eq!(stage.lines.len(), 3);
        assert_eq!(
            settled.iter().filter(|pixel| pixel[3] > 0).count() > 0,
            clean.iter().any(|pixel| pixel[3] > 0)
        );
    }

    #[test]
    fn colours_stay_valid_and_every_style_fits_every_size() {
        let cloths = [Cloth::Glass, Cloth::Bubble, Cloth::Clean, Cloth::Caption];
        for (scale, cloth) in [0.7, 1.0, 1.25, 1.5, 2.0, 3.2]
            .into_iter()
            .flat_map(|scale| cloths.map(|cloth| (scale, cloth)))
        {
            let (mut stage, mut pixels) = stage(scale);
            stage.dress(Tone { cloth, ..TONE });
            let wide = Rc::new(Print::of(
                &ColorImage::filled([(WIDEST * scale) as usize, (93.0 * scale) as usize], Color32::WHITE),
                scale,
            ));
            stage.show(1, [Some(0), Some(2)], &mut |_| wide.clone());
            play(&mut stage, &mut pixels, 0.0, 1.0, 60.0);
            assert!(pixels.iter().all(|pixel| pixel[..3].iter().all(|ink| *ink <= pixel[3])), "{scale}");
            assert!(pixels[..stage.size[0]].iter().all(|pixel| pixel[3] < 40));
        }
    }

    #[test]
    #[ignore = "a speed measurement, run it in release"]
    fn painting_is_cheap() {
        let (mut stage, mut pixels) = stage(1.5);
        let words = ColorImage::filled([660, 46], Color32::WHITE);
        let started = std::time::Instant::now();
        let print = Rc::new(Print::of(&words, 1.5));
        println!("one line prepared in {:.2} ms", started.elapsed().as_secs_f64() * 1000.0);
        stage.show(0, [None, Some(1)], &mut |_| print.clone());
        play(&mut stage, &mut pixels, 0.0, 2.0, 60.0);
        let started = std::time::Instant::now();
        let mut frames = 0;
        for line in 1..=17 {
            stage.show(line, [Some(line - 1), Some(line + 1)], &mut |_| print.clone());
            frames += play(&mut stage, &mut pixels, line as f32 * 3.5, 3.5, 120.0);
        }
        let spent = started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "a minute of lyrics: {spent:.0} ms over {frames} frames, {:.2} ms each",
            spent / frames as f64
        );
    }
}
