use eframe::egui::{Color32, ColorImage, ecolor::Hsva};
use std::rc::Rc;

pub const TEXT_SIZE: f32 = 29.0;
pub const WIDEST: f32 = 700.0;
pub const ROWS: usize = 2;
pub const STYLES: [&str; 3] = ["Glow", "Neon", "Clean"];
const PAD: f32 = 22.0;
const SHADE_REACH: f32 = 3.0;
const AURA_REACH: f32 = 6.5;
const NEXT_SCALE: f32 = 0.6;
const NEXT_LEVEL: f32 = 0.85;
const NEXT_GAP: f32 = 7.0;
const SOFT_EDGE: f32 = 34.0;
const ARRIVE: f32 = 0.46;
const LEAVE: f32 = 0.2;
const LIFT: f32 = 40.0;
const MAKE_ROOM: f32 = 0.06;
const HIDE: f32 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    top: Color32,
    bottom: Color32,
    waiting: f32,
    aura: Color32,
    aura_level: f32,
    shade_level: f32,
}

fn vivid(accent: Color32, saturation: f32) -> Color32 {
    let mut color = Hsva::from(accent);
    if color.s > 0.08 {
        color.s = color.s.clamp(saturation, 0.85);
    }
    color.v = 1.0;
    color.into()
}

impl Look {
    pub fn of(style: u8, accent: Color32) -> Self {
        let bright = vivid(accent, 0.4);
        match style {
            1 => Self {
                top: Color32::WHITE.lerp_to_gamma(bright, 0.35),
                bottom: bright,
                waiting: 0.58,
                aura: vivid(accent, 0.65),
                aura_level: 1.0,
                shade_level: 0.62,
            },
            2 => Self {
                top: Color32::WHITE,
                bottom: Color32::WHITE,
                waiting: 0.62,
                aura: Color32::WHITE,
                aura_level: 0.0,
                shade_level: 0.8,
            },
            _ => Self {
                top: Color32::WHITE,
                bottom: Color32::WHITE.lerp_to_gamma(bright, 0.42),
                waiting: 0.6,
                aura: bright,
                aura_level: 0.5,
                shade_level: 0.72,
            },
        }
    }
}

struct Row {
    from: usize,
    to: usize,
    left: usize,
    right: usize,
    before: f32,
}

pub struct Print {
    size: [usize; 2],
    pad: usize,
    layers: Vec<u32>,
    spans: Vec<(u32, u32)>,
    rows: Vec<Row>,
    length: f32,
}

fn blurred(ink: &[u16], [width, height]: [usize; 2], reach: usize) -> Vec<u16> {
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

impl Print {
    pub fn of(words: &ColorImage, scale: f32) -> Self {
        let pad = (PAD * scale).ceil() as usize;
        let size = [words.width() + pad * 2, words.height() + pad * 2];
        let mut ink = vec![0_u16; size[0] * size[1]];
        for y in 0..words.height() {
            for x in 0..words.width() {
                ink[(y + pad) * size[0] + x + pad] = u16::from(words[(x, y)].a()) << 7;
            }
        }
        let glow = |reach: f32, gain: u32| -> Vec<u8> {
            let reach = ((reach * scale).round() as usize).clamp(1, pad / 2);
            let soft = blurred(&blurred(&ink, size, reach), size, reach);
            soft.into_iter()
                .map(|glow| ((u32::from(glow) * gain) >> 14).min(255) as u8)
                .collect()
        };
        let (shade, aura) = (glow(SHADE_REACH, 260), glow(AURA_REACH, 300));
        let count = if words.height() as f32 > TEXT_SIZE * scale * 1.8 { 2 } else { 1 };
        let tall = words.height() / count;
        let mut length = 0.0;
        let rows = (0..count)
            .map(|row| {
                let (from, to) = (pad + row * tall, pad + (row + 1) * tall);
                let inked = |x: &usize| (from..to).any(|y| ink[y * size[0] + x] > 0);
                let left = (0..size[0]).find(inked).unwrap_or(pad);
                let right = (0..size[0]).rev().find(inked).map_or(left, |right| right + 1);
                let before = length;
                length += (right - left) as f32;
                Row {
                    from,
                    to,
                    left,
                    right,
                    before,
                }
            })
            .collect();
        let packed = |((ink, shade), aura): ((&u16, &u8), &u8)| u32::from(*shade) | u32::from(*aura) << 8 | u32::from(ink >> 7) << 16;
        let layers: Vec<u32> = ink.iter().zip(&shade).zip(&aura).map(packed).collect();
        let spans = layers
            .chunks_exact(size[0])
            .map(|row| {
                let first = row.iter().position(|pixel| *pixel != 0).unwrap_or(0);
                let end = row.iter().rposition(|pixel| *pixel != 0).map_or(first, |last| last + 1);
                (first as u32, end as u32)
            })
            .collect();
        Self {
            size,
            pad,
            layers,
            spans,
            rows,
            length,
        }
    }

    fn words(&self) -> [f32; 2] {
        self.size.map(|side| (side - 2 * self.pad) as f32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    top: f32,
    scale: f32,
    level: f32,
}

#[derive(Clone, Copy)]
struct Move {
    from: Place,
    to: Place,
    begun: f32,
    lasts: f32,
}

impl Move {
    fn at(&self, now: f32) -> Place {
        let share = ((now - self.begun) / self.lasts).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - share).powi(4);
        let between = |from: f32, to: f32, share: f32| from + (to - from) * share;
        Place {
            top: between(self.from.top, self.to.top, eased),
            scale: between(self.from.scale, self.to.scale, eased),
            level: between(self.from.level, self.to.level, 1.0 - (1.0 - share).powi(2)),
        }
    }

    fn done(&self, now: f32) -> bool {
        now >= self.begun + self.lasts
    }
}

struct Actor {
    line: usize,
    print: Rc<Print>,
    path: Move,
    front: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

pub struct Canvas<'a> {
    pub pixels: &'a mut [[u8; 4]],
    pub width: usize,
}

pub struct Stage {
    pub size: [usize; 2],
    scale: f32,
    look: Look,
    actors: Vec<Actor>,
    current: Option<usize>,
    drawn: Option<f32>,
    settled: bool,
}

impl Stage {
    pub fn new(widest: f32, scale: f32, look: Look) -> Self {
        let line = TEXT_SIZE * 1.35;
        let tall = PAD * 2.0 + line * ROWS as f32 * (1.0 + NEXT_SCALE) + NEXT_GAP + 10.0;
        Self {
            size: [((widest + PAD * 2.0) * scale).ceil() as usize, (tall * scale).ceil() as usize],
            scale,
            look,
            actors: Vec::new(),
            current: None,
            drawn: None,
            settled: false,
        }
    }

    pub fn dress(&mut self, look: Look) {
        self.settled &= self.look == look;
        self.look = look;
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn empty(&self) -> bool {
        self.actors.is_empty()
    }

    fn floor(&self) -> f32 {
        (PAD + TEXT_SIZE * 1.35 * ROWS as f32) * self.scale
    }

    fn main_place(&self, print: &Print) -> Place {
        Place {
            top: self.floor() - print.words()[1],
            scale: 1.0,
            level: 1.0,
        }
    }

    fn next_place(&self) -> Place {
        Place {
            top: self.floor() + NEXT_GAP * self.scale,
            scale: NEXT_SCALE,
            level: NEXT_LEVEL,
        }
    }

    fn send_off(&mut self, now: f32, rise: f32, lasts: f32) {
        for actor in &mut self.actors {
            let from = actor.path.at(now);
            if actor.path.to.level > 0.0 {
                let to = Place {
                    top: from.top - rise * self.scale,
                    scale: from.scale * if rise > 0.0 { 0.96 } else { 1.0 },
                    level: 0.0,
                };
                actor.path = Move {
                    from,
                    to,
                    begun: now,
                    lasts,
                };
            }
        }
    }

    pub fn hide(&mut self, now: f32) {
        if self.current.take().is_some() {
            self.send_off(now, 0.0, HIDE);
            self.settled = false;
        }
    }

    pub fn show(&mut self, now: f32, line: usize, next: Option<usize>, print_of: &mut dyn FnMut(usize) -> Rc<Print>) {
        let waiting = self.actors.iter().position(|actor| actor.line == line && actor.path.to.level > 0.0);
        let mut arriving = waiting.map(|at| self.actors.swap_remove(at));
        self.send_off(now, LIFT, LEAVE);
        let print = arriving.as_ref().map_or_else(|| print_of(line), |actor| actor.print.clone());
        let to = self.main_place(&print);
        let from = arriving.take().map_or(
            Place {
                top: to.top + 18.0 * self.scale,
                scale: 0.94,
                level: 0.0,
            },
            |actor| actor.path.at(now),
        );
        let path = |from, to, begun| Move {
            from,
            to,
            begun,
            lasts: ARRIVE,
        };
        self.actors.push(Actor {
            line,
            front: f32::MIN,
            print,
            path: path(from, to, now + MAKE_ROOM),
        });
        if let Some(next) = next {
            let to = self.next_place();
            let from = Place {
                top: to.top + 16.0 * self.scale,
                level: 0.0,
                ..to
            };
            self.actors.push(Actor {
                line: next,
                front: f32::MIN,
                print: print_of(next),
                path: path(from, to, now + MAKE_ROOM * 2.0),
            });
        }
        (self.current, self.settled) = (Some(line), false);
    }

    fn soft(&self) -> f32 {
        SOFT_EDGE * self.scale
    }

    pub fn moving(&self, now: f32) -> bool {
        !self.settled || self.actors.iter().any(|actor| !actor.path.done(now))
    }

    pub fn paint(&mut self, canvas: &mut Canvas, now: f32, sung: f32) -> Option<Part> {
        let whole = Part {
            left: 0,
            top: 0,
            right: self.size[0],
            bottom: self.size[1],
        };
        let soft = self.soft();
        let finished = self.actors.iter().all(|actor| actor.path.done(now));
        self.actors.retain(|actor| !(actor.path.done(now) && actor.path.to.level <= 0.0));
        let current = self.current;
        let singing = self.actors.iter_mut().find(|actor| Some(actor.line) == current);
        let mut part = whole;
        if let Some(actor) = singing {
            let front = -soft + sung.clamp(0.0, 1.0) * (actor.print.length + soft * 2.0);
            let before = actor.front;
            actor.front = front.max(before);
            if self.settled && finished {
                if self.drawn.is_some_and(|drawn| actor.front - drawn < 0.75) {
                    return None;
                }
                let place = actor.path.to;
                part = swept(&actor.print, place, self.size, before, actor.front, soft);
            }
            self.drawn = Some(actor.front);
        } else if self.settled && finished {
            return None;
        }
        self.settled = finished;
        for row in canvas.pixels.chunks_exact_mut(canvas.width).take(part.bottom).skip(part.top) {
            row[part.left..part.right].fill([0; 4]);
        }
        for actor in &self.actors {
            draw(
                canvas,
                self.size,
                &actor.print,
                actor.path.at(now),
                actor.front,
                soft,
                &self.look,
                part,
            );
        }
        Some(part)
    }
}

fn corner(print: &Print, place: Place, size: [usize; 2]) -> (f32, f32) {
    let width = print.size[0] as f32 * place.scale;
    ((size[0] as f32 - width) / 2.0, place.top - print.pad as f32 * place.scale)
}

fn swept(print: &Print, place: Place, size: [usize; 2], before: f32, now: f32, soft: f32) -> Part {
    let (left, top) = corner(print, place, size);
    let (left, top) = (left.round(), top.round());
    let (from, to) = (before - soft, now + soft);
    let touched = print
        .rows
        .iter()
        .filter(|row| row.before <= to && row.before + (row.right - row.left) as f32 >= from);
    let mut part = Part {
        left: size[0],
        top: size[1],
        right: 0,
        bottom: 0,
    };
    let pad = print.pad as f32;
    for row in touched {
        let start = row.left as f32 - row.before;
        let first = if from <= row.before { 0.0 } else { start + from - 2.0 };
        let last = if to >= row.before + (row.right - row.left) as f32 {
            print.size[0] as f32
        } else {
            start + to + 2.0
        };
        part.left = part.left.min((left + first).max(0.0) as usize);
        part.right = part.right.max(((left + last).max(0.0) as usize).min(size[0]));
        part.top = part.top.min((top + row.from as f32 - pad).max(0.0) as usize);
        part.bottom = part.bottom.max(((top + row.to as f32 + pad).max(0.0) as usize).min(size[1]));
    }
    if part.left >= part.right || part.top >= part.bottom {
        return Part {
            left: 0,
            top: 0,
            right: 1,
            bottom: 1,
        };
    }
    part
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

fn weight(level: f32) -> u32 {
    (level.clamp(0.0, 1.0) * 256.0) as u32
}

fn inks(color: Color32) -> [u32; 3] {
    [color.b(), color.g(), color.r()].map(u32::from)
}

struct Paint {
    shade: u32,
    aura: u32,
    waiting: u32,
    singing: u32,
    aura_ink: [u32; 3],
}

impl Paint {
    fn put(&self, onto: &mut [u8; 4], layers: u32, ink_color: [u32; 3], lit: u32) {
        let shade = ((layers & 255) * self.shade) >> 8;
        let aura = (((layers >> 8) & 255) * self.aura * lit) >> 16;
        let ink = (((layers >> 16) & 255) * (self.waiting + ((self.singing * lit) >> 8))) >> 8;
        let covered = aura + part_of(shade, 255 - aura);
        let covered = ink + part_of(covered, 255 - ink);
        if covered == 0 {
            return;
        }
        let color: [u32; 3] = std::array::from_fn(|side| {
            let glow = if aura > 0 { part_of(self.aura_ink[side], aura) } else { 0 };
            (part_of(ink_color[side], ink) + part_of(glow, 255 - ink)).min(covered)
        });
        if onto[3] == 0 {
            *onto = [color[0] as u8, color[1] as u8, color[2] as u8, covered as u8];
        } else {
            let over = |under: u8, new: u32| (new + part_of(u32::from(under), 255 - covered)).min(255) as u8;
            *onto = [
                over(onto[0], color[0]),
                over(onto[1], color[1]),
                over(onto[2], color[2]),
                over(onto[3], covered),
            ];
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(canvas: &mut Canvas, size: [usize; 2], print: &Print, place: Place, front: f32, soft: f32, look: &Look, part: Part) {
    let (mut left, mut top) = corner(print, place, size);
    let still = place.scale == 1.0;
    if still {
        (left, top) = (left.round(), top.round());
    }
    let (width, height) = (print.size[0], print.size[1]);
    let from_y = part.top.max(top.max(0.0) as usize);
    let to_y = part.bottom.min((top + height as f32 * place.scale).ceil().max(0.0) as usize);
    let paint = Paint {
        shade: weight(look.shade_level * place.level),
        aura: weight(look.aura_level * 0.62 * place.level),
        waiting: weight(look.waiting * place.level),
        singing: weight((1.0 - look.waiting) * place.level),
        aura_ink: inks(look.aura),
    };
    let (first, second) = (inks(look.top), inks(look.bottom));
    let mut lit = vec![0_u32; canvas.width];
    let mut lit_for = usize::MAX;
    for y in from_y..to_y {
        let source_y = ((y as f32 + 0.5 - top) / place.scale - 0.5).clamp(0.0, height as f32 - 1.0);
        let (up, down_share) = (source_y as usize, weight(source_y.fract()));
        let below = (up + 1).min(height - 1);
        let (one, other) = (print.spans[up], print.spans[below]);
        let span = match (one.0 < one.1, other.0 < other.1) {
            (true, true) => (one.0.min(other.0), one.1.max(other.1)),
            (true, false) => one,
            (false, true) => other,
            (false, false) => continue,
        };
        let from_x = part.left.max((left + span.0 as f32 * place.scale - 1.0).max(0.0) as usize);
        let to_x = part.right.min((left + span.1 as f32 * place.scale + 1.0).ceil().max(0.0) as usize);
        let at = print.rows.iter().position(|row| up < row.to).unwrap_or(print.rows.len() - 1);
        let row = &print.rows[at];
        if lit_for != at {
            lit_for = at;
            let begins = front - row.before + row.left as f32 + left / place.scale;
            for (x, lit) in lit.iter_mut().enumerate().take(part.right).skip(part.left) {
                let share = ((begins - (x as f32 + 0.5) / place.scale + 0.5) / soft + 0.5).clamp(0.0, 1.0);
                *lit = weight(share * share * (3.0 - 2.0 * share));
            }
        }
        let depth = weight((source_y - row.from as f32) / (row.to - row.from).max(1) as f32 * 1.5 - 0.25);
        let ink_color: [u32; 3] = std::array::from_fn(|side| (first[side] * (256 - depth) + second[side] * depth) >> 8);
        let here = &print.layers[up * width..][..width];
        let there = &print.layers[below * width..][..width];
        let Some(target) = canvas.pixels[y * canvas.width..][..canvas.width].get_mut(from_x..to_x) else {
            continue;
        };
        if still {
            let skip = ((from_x as f32 - left).max(0.0) as usize).min(width);
            for ((onto, lit), layers) in target.iter_mut().zip(&lit[from_x..]).zip(&here[skip..]) {
                if *layers != 0 {
                    paint.put(onto, *layers, ink_color, *lit);
                }
            }
            continue;
        }
        let step = (65_536.0 / place.scale) as i64;
        let mut source_x = (((0.5 - left) / place.scale - 0.5) * 65_536.0) as i64 + from_x as i64 * step;
        for (onto, lit) in target.iter_mut().zip(&lit[from_x..]) {
            let across = (source_x >> 16).clamp(0, width as i64 - 1) as usize;
            let right = (across + 1).min(width - 1);
            let share = ((source_x >> 8) & 255) as u32;
            source_x += step;
            let around = [here[across], here[right], there[across], there[right]];
            if around == [0; 4] {
                continue;
            }
            let upper = between(around[0], around[1], share);
            let lower = between(around[2], around[3], share);
            paint.put(onto, between(upper, lower, down_share), ink_color, *lit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(width: usize, rows: usize) -> Rc<Print> {
        let tall = 38 * rows;
        Rc::new(Print::of(&ColorImage::filled([width, tall], Color32::WHITE), 1.0))
    }

    fn stage() -> (Stage, Vec<[u8; 4]>) {
        let stage = Stage::new(WIDEST, 1.0, Look::of(2, Color32::RED));
        let pixels = vec![[0; 4]; stage.size[0] * stage.size[1]];
        (stage, pixels)
    }

    fn paint(stage: &mut Stage, pixels: &mut [[u8; 4]], now: f32, sung: f32) -> Option<Part> {
        let width = stage.size[0];
        stage.paint(&mut Canvas { pixels, width }, now, sung)
    }

    #[test]
    fn a_partial_redraw_leaves_exactly_what_a_full_one_would() {
        for (width, rows) in [(400, 1), (300, 2)] {
            for style in 0..STYLES.len() as u8 {
                let play = |steps: usize| {
                    let (mut stage, mut pixels) = stage();
                    stage.dress(Look::of(style, Color32::from_rgb(90, 160, 255)));
                    stage.show(0.0, 0, Some(1), &mut |_| block(width, rows));
                    paint(&mut stage, &mut pixels, 5.0, 0.0);
                    let mut parts = 0;
                    for step in 1..=steps {
                        let part = paint(&mut stage, &mut pixels, 5.0, 0.7 * (step as f32 / steps as f32));
                        parts += part.is_some_and(|part| (part.right - part.left) * (part.bottom - part.top) < pixels.len() / 3) as usize;
                    }
                    (pixels, parts)
                };
                let (slowly, small) = play(60);
                stage_matches(&slowly, &play(1).0);
                assert!(small > 40, "{small} small redraws");
            }
        }
    }

    fn stage_matches(one: &[[u8; 4]], other: &[[u8; 4]]) {
        let furthest = one
            .iter()
            .flatten()
            .zip(other.iter().flatten())
            .map(|(one, other)| one.abs_diff(*other))
            .max();
        assert_eq!(furthest, Some(0));
    }

    #[test]
    fn nothing_is_redrawn_once_a_line_is_sung() {
        let (mut stage, mut pixels) = stage();
        stage.show(0.0, 0, None, &mut |_| block(200, 1));
        assert!(paint(&mut stage, &mut pixels, 0.1, 0.0).is_some() && stage.moving(0.1));
        paint(&mut stage, &mut pixels, 1.0, 1.0);
        assert!(!stage.moving(1.0));
        assert_eq!(paint(&mut stage, &mut pixels, 1.1, 1.0), None);
        stage.hide(2.0);
        assert!(paint(&mut stage, &mut pixels, 2.1, 1.0).is_some() && !stage.empty());
        paint(&mut stage, &mut pixels, 3.0, 1.0);
        assert!(stage.empty() && pixels.iter().all(|pixel| *pixel == [0; 4]));
    }

    #[test]
    fn the_waiting_line_glides_up_from_where_it_was() {
        let (mut stage, mut pixels) = stage();
        let mut made = Vec::new();
        let mut print = |line| {
            made.push(line);
            block(200, 1)
        };
        stage.show(0.0, 0, Some(1), &mut print);
        paint(&mut stage, &mut pixels, 2.0, 0.5);
        let waiting = stage.next_place();
        stage.show(2.0, 1, Some(2), &mut print);
        let arriving = stage.actors.iter().find(|actor| actor.line == 1).unwrap();
        assert_eq!(arriving.path.at(2.0), waiting);
        assert_eq!(arriving.path.at(3.0).scale, 1.0);
        assert_eq!(made, [0, 1, 2]);
    }

    #[test]
    fn the_sweep_lights_words_from_left_to_right() {
        let (mut stage, mut pixels) = stage();
        stage.show(0.0, 0, None, &mut |_| block(400, 1));
        paint(&mut stage, &mut pixels, 1.0, 0.0);
        paint(&mut stage, &mut pixels, 1.0, 0.5);
        let row = (stage.floor() as usize - 19) * stage.size[0];
        let middle = stage.size[0] / 2;
        let (left, right) = (pixels[row + middle - 150], pixels[row + middle + 150]);
        assert!(left[0] > 240 && right[0] < 225, "{left:?} {right:?}");
        assert!(pixels.iter().all(|pixel| pixel[..3].iter().all(|ink| *ink <= pixel[3])));
    }

    #[test]
    #[ignore = "a speed measurement, run it in release"]
    fn painting_is_cheap() {
        let mut stage = Stage::new(WIDEST, 1.5, Look::of(0, Color32::RED));
        let mut pixels = vec![[0; 4]; stage.size[0] * stage.size[1]];
        let words = ColorImage::filled([1_000, 114], Color32::WHITE);
        let started = std::time::Instant::now();
        let print = Rc::new(Print::of(&words, 1.5));
        println!("one line prepared in {:.2} ms", started.elapsed().as_secs_f64() * 1000.0);
        stage.show(0.0, 0, Some(1), &mut |_| print.clone());
        let started = std::time::Instant::now();
        for step in 0..40 {
            paint(&mut stage, &mut pixels, step as f32 * 0.011, 0.0);
        }
        println!("moving frame {:.2} ms", started.elapsed().as_secs_f64() * 25.0);
        paint(&mut stage, &mut pixels, 1.0, 0.0);
        let started = std::time::Instant::now();
        for step in 0..200 {
            paint(&mut stage, &mut pixels, 1.0, step as f32 / 200.0);
        }
        println!("sweeping frame {:.3} ms", started.elapsed().as_secs_f64() * 5.0);
    }
}
