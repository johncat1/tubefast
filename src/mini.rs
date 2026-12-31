use crate::art;
use crate::cache::Store;
use crate::effects::{BANDS, Controls};
use crate::icons as icon;
use crate::player::Status;
use crate::popup::{Paper, inside, lettering, stretched};
use crate::stage::Spring;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, Vec2, pos2, vec2};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SHORT: f32 = 264.0;
const LONG: f32 = 372.0;
const TALL: f32 = 58.0;
const SHADE: f32 = 12.0;
const DROP: f32 = 3.0;
const RADIUS: f32 = 18.0;
const PAD: f32 = 8.0;
const COVER: f32 = TALL - 2.0 * PAD;
const COVER_RADIUS: f32 = 11.0;
const COVER_PX: u32 = 128;
const TEXT_LEFT: f32 = PAD + COVER + 11.0;
const TEXT_WIDTH: f32 = 190.0;
const TEXT_FADE: f32 = 14.0;
const TITLE_MIDDLE: f32 = 18.0;
const CREDIT_MIDDLE: f32 = 33.5;
const LINE_MIDDLE: f32 = 48.0;
const LINE_HALF: f32 = 1.4;
const LINE_END: f32 = 16.0;
const REACH: f32 = 14.0;
const PLAY_RADIUS: f32 = 13.5;
const RISE: f32 = 14.0;
const BARS: usize = 5;
const BAR_WIDTH: f32 = 2.6;
const BAR_STEP: f32 = 4.8;
const BAR_TALL: f32 = 19.0;
const BARS_WIDTH: f32 = BAR_STEP * (BARS as f32 - 1.0) + BAR_WIDTH;
const BAR_GROUPS: [std::ops::Range<usize>; BARS] = [0..4, 4..9, 9..14, 14..20, 20..BANDS];
const BAR_FRAME: Duration = Duration::from_millis(33);
const BAR_FRAME_IN_GAMES: Duration = Duration::from_millis(66);
const TEXT_TRAVEL: f32 = 9.0;
const EDGE: f32 = 8.0;
const HOME: f32 = 20.0;
const LONGEST_STEP: f32 = 0.05;
const DRAG_FROM: f32 = 5.0;
const PRESSES: [Press; 4] = [Press::Previous, Press::Toggle, Press::Next, Press::Close];
const LINE_LOOK: std::ops::RangeInclusive<u64> = 250..=2_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Previous,
    Toggle,
    Next,
    Close,
    Open,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub song: String,
    pub title: String,
    pub credit: String,
    pub thumb: String,
    pub playing: bool,
    pub paper: Paper,
    pub accent: Color32,
    pub on_accent: Color32,
    pub opacity: f32,
    pub bars: bool,
    pub spot: Option<[i32; 2]>,
}

struct Words {
    title: ColorImage,
    credit: ColorImage,
}

struct Icons {
    previous: ColorImage,
    play: ColorImage,
    pause: ColorImage,
    next: ColorImage,
    close: ColorImage,
    note: ColorImage,
}

impl Icons {
    fn draw(ctx: &egui::Context, scale: f32) -> Self {
        let [solid, thin] = crate::ui::icon_fonts();
        let draw = |symbol: &str, size: f32, font: &egui::FontFamily| {
            lettering(ctx, symbol, egui::FontId::new(size, font.clone()), scale, 40.0, 1)
        };
        Self {
            previous: draw(icon::SKIP_BACK, 15.0, &solid),
            play: draw(icon::PLAY, 14.0, &solid),
            pause: draw(icon::PAUSE, 14.0, &solid),
            next: draw(icon::SKIP_FORWARD, 15.0, &solid),
            close: draw(icon::X, 12.0, &thin),
            note: draw(icon::MUSIC_NOTE, 18.0, &solid),
        }
    }
}

struct Bar {
    size: [usize; 2],
    scale: f32,
    view: View,
    icons: Icons,
    words: Option<Words>,
    old_words: Option<Words>,
    cover: Option<ColorImage>,
    old_cover: Option<ColorImage>,
    text_turn: Spring,
    cover_turn: Spring,
    open: Spring,
    here: Spring,
    playing: Spring,
    lit: [Spring; 4],
    pointer: Option<Pos2>,
    held: Option<Press>,
    to_left: bool,
    line: f32,
    bars: [f32; BARS],
    drawn_bars: [u32; BARS],
    under_bars: Vec<Color32>,
    ink: Vec<Color32>,
}

fn canvas_size(scale: f32) -> [usize; 2] {
    [LONG, TALL].map(|side| ((side + 2.0 * SHADE) * scale).ceil() as usize)
}

fn faded(ink: Color32, share: f32) -> Color32 {
    if share >= 1.0 { ink } else { ink.gamma_multiply(share.max(0.0)) }
}

fn cut(cover: &ColorImage, side: usize, radius: f32) -> ColorImage {
    let whole = Rect::from_min_size(Pos2::ZERO, Vec2::splat(side as f32));
    let mut pixels = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
            pixels.push(faded(stretched(cover, at.to_vec2() / side as f32), inside(at, whole, radius)));
        }
    }
    ColorImage::new([side, side], pixels)
}

impl Bar {
    fn new(ctx: &egui::Context, view: View, scale: f32) -> Self {
        let size = canvas_size(scale);
        let mut bar = Self {
            size,
            scale,
            icons: Icons::draw(ctx, scale),
            words: None,
            old_words: None,
            cover: None,
            old_cover: None,
            text_turn: Spring::resting(1.0),
            cover_turn: Spring::resting(1.0),
            open: Spring::resting(0.0),
            here: Spring::resting(0.0),
            playing: Spring::resting(f32::from(u8::from(view.playing))),
            lit: [Spring::resting(0.0); 4],
            pointer: None,
            held: None,
            to_left: false,
            line: 0.0,
            bars: [0.0; BARS],
            drawn_bars: [0; BARS],
            under_bars: Vec::new(),
            ink: vec![Color32::TRANSPARENT; size[0] * size[1]],
            view,
        };
        bar.here.to = 1.0;
        bar.words = Some(bar.write(ctx));
        bar
    }

    fn write(&self, ctx: &egui::Context) -> Words {
        let [title, credit] = crate::ui::mini_fonts();
        let name = if self.view.song.is_empty() {
            "Nothing playing"
        } else {
            &self.view.title
        };
        Words {
            title: lettering(ctx, name, title, self.scale, TEXT_WIDTH, 1),
            credit: lettering(ctx, &self.view.credit, credit, self.scale, TEXT_WIDTH, 1),
        }
    }

    fn dress(&mut self, ctx: &egui::Context, view: View) {
        let other = (&self.view.title, &self.view.credit, &self.view.song) != (&view.title, &view.credit, &view.song);
        self.view = view;
        self.playing.to = f32::from(u8::from(self.view.playing));
        if other {
            self.old_words = self.words.take();
            self.words = Some(self.write(ctx));
            self.text_turn = Spring::resting(0.0);
            self.text_turn.to = 1.0;
        }
    }

    fn hang(&mut self, cover: Option<&ColorImage>) {
        let side = (COVER * self.scale).round() as usize;
        self.old_cover = self.cover.take();
        self.cover = cover.map(|cover| cut(cover, side, COVER_RADIUS * self.scale));
        self.cover_turn = Spring::resting(0.0);
        self.cover_turn.to = 1.0;
    }

    fn card(&self) -> Rect {
        let width = egui::lerp(SHORT..=LONG, self.open.at);
        let left = if self.to_left { SHADE + LONG - width } else { SHADE };
        Rect::from_min_size(pos2(left, SHADE) * self.scale, vec2(width, TALL) * self.scale)
    }

    fn middle(&self, press: Press) -> Pos2 {
        let card = self.card();
        let open = self.open.at;
        let from_right = match press {
            Press::Previous => egui::lerp(27.0..=125.0, open),
            Press::Toggle => egui::lerp(27.0..=92.0, open),
            Press::Next => egui::lerp(27.0..=59.0, open),
            Press::Close | Press::Open => egui::lerp(27.0..=25.0, open),
        };
        pos2(card.right() - from_right * self.scale, card.top() + 25.0 * self.scale)
    }

    fn under(&self, at: Pos2) -> Option<Press> {
        let near = |press: &Press| (self.middle(*press) - at).length() <= (REACH + 2.0) * self.scale;
        let there = |press: &Press| *press == Press::Toggle || self.open.at > 0.6;
        PRESSES.into_iter().filter(there).find(near)
    }

    fn point(&mut self, at: Option<Pos2>) {
        self.pointer = at.filter(|at| self.card().contains(*at));
        self.open.to = if self.pointer.is_some() || self.held.is_some() { 1.0 } else { 0.0 };
        let under = self.pointer.and_then(|at| self.under(at));
        for (spring, press) in self.lit.iter_mut().zip(PRESSES) {
            spring.to = match (under == Some(press), self.held == Some(press)) {
                (true, true) => 1.6,
                (true, false) => 1.0,
                _ => 0.0,
            };
        }
    }

    fn leave(&mut self) {
        self.here.to = 0.0;
    }

    fn gone(&self) -> bool {
        self.here.to == 0.0 && self.here.at <= 0.01
    }

    fn step(&mut self, passed: f32) -> bool {
        let passed = passed.min(LONGEST_STEP);
        let mut moving = self.open.step(passed, 19.0, 0.8, 0.002);
        moving |= self.here.step(passed, 16.0, 0.85, 0.004);
        moving |= self.playing.step(passed, 24.0, 1.0, 0.01);
        moving |= self.text_turn.step(passed, 14.0, 1.0, 0.006);
        moving |= self.cover_turn.step(passed, 12.0, 1.0, 0.006);
        for spring in &mut self.lit {
            moving |= spring.step(passed, 26.0, 0.8, 0.01);
        }
        if self.text_turn.at >= 1.0 {
            self.old_words = None;
        }
        if self.cover_turn.at >= 1.0 {
            self.old_cover = None;
        }
        moving
    }

    fn entrance(&self) -> (f32, f32) {
        let here = self.here.at;
        ((1.0 - here) * -RISE * self.scale, here.clamp(0.0, 1.0) * self.view.opacity)
    }

    fn line_width(&self) -> f32 {
        self.card().width() - (TEXT_LEFT + LINE_END) * self.scale
    }

    fn progress(&mut self, share: f32) -> bool {
        let before = (self.line * self.line_width()).round();
        self.line = share.clamp(0.0, 1.0);
        (self.line * self.line_width()).round() != before
    }

    fn hear(&mut self, bands: [f32; BANDS], passed: f32) {
        let playing = self.view.playing;
        for (bar, group) in self.bars.iter_mut().zip(BAR_GROUPS) {
            let loud = if playing {
                bands[group].iter().fold(0.0, |most: f32, band| most.max(*band))
            } else {
                0.0
            };
            let wanted = ((loud - 0.25) / 0.7).clamp(0.0, 1.0).powf(1.4);
            let speed = if wanted > *bar { 24.0 } else { 9.0 };
            *bar += (wanted - *bar) * (1.0 - (-speed * passed.min(0.1)).exp());
            if *bar < 0.004 {
                *bar = 0.0;
            }
        }
    }

    fn bar_heights(&self) -> [u32; BARS] {
        self.bars
            .map(|level| (egui::lerp(BAR_WIDTH..=BAR_TALL, level) * self.scale * 2.0).round() as u32)
    }

    fn bars_changed(&self) -> bool {
        self.view.bars && self.bar_heights() != self.drawn_bars
    }

    fn bars_middle(&self) -> Pos2 {
        let beside = if self.open.at > 0.02 { Press::Previous } else { Press::Toggle };
        let from = egui::lerp(self.middle(Press::Toggle).x..=self.middle(beside).x, self.open.at.clamp(0.0, 1.0));
        pos2(from - (REACH + 7.0 + BARS_WIDTH / 2.0) * self.scale, self.middle(Press::Toggle).y)
    }

    fn bars_room(&self) -> [usize; 4] {
        let room = Rect::from_center_size(self.bars_middle(), vec2(BARS_WIDTH + 2.0, BAR_TALL + 2.0) * self.scale);
        let across = |side: f32| (side.max(0.0) as usize).min(self.size[0]);
        let down = |side: f32| (side.max(0.0) as usize).min(self.size[1]);
        [
            across(room.left().floor()),
            down(room.top().floor()),
            across(room.right().ceil()),
            down(room.bottom().ceil()),
        ]
    }

    fn lay_bars(&mut self) {
        let heights = self.bar_heights();
        let middle = self.bars_middle();
        let ink = self.view.accent.gamma_multiply(0.45 + 0.55 * self.playing.at.clamp(0.0, 1.0));
        for (at, height) in heights.into_iter().enumerate() {
            let across = (at as f32 - (BARS as f32 - 1.0) / 2.0) * BAR_STEP * self.scale;
            let size = vec2(BAR_WIDTH * self.scale, height as f32 / 2.0);
            self.lay_pill(Rect::from_center_size(middle + vec2(across, 0.0), size), ink);
        }
        self.drawn_bars = heights;
    }

    fn paint_bars(&mut self, pixels: &mut [[u8; 4]]) -> [usize; 4] {
        let room @ [left, top, right, bottom] = self.bars_room();
        let wide = right - left;
        for (row, y) in (top..bottom).enumerate() {
            let from = y * self.size[0] + left;
            self.ink[from..from + wide].copy_from_slice(&self.under_bars[row * wide..(row + 1) * wide]);
        }
        self.lay_bars();
        for y in top..bottom {
            let row = y * self.size[0] + left..y * self.size[0] + right;
            for (to, from) in pixels[row.clone()].iter_mut().zip(&self.ink[row]) {
                *to = [from.b(), from.g(), from.r(), from.a()];
            }
        }
        room
    }

    fn lay_card(&mut self, card: Rect) {
        let scale = self.scale;
        let (radius, shade) = (RADIUS * scale, SHADE * scale);
        let shadow = card.translate(vec2(0.0, DROP * scale)).shrink(2.0 * scale);
        let paper = self.view.paper;
        let (calm_x, calm_y) = (card.x_range().shrink(radius), card.y_range().shrink(2.0 * scale));
        for y in 0..self.size[1] {
            let down = y as f32 + 0.5;
            let light = 0.055 * (1.0 - (down - card.top()) / card.height()).clamp(0.0, 1.0);
            let fill = paper.fill.blend(paper.text.gamma_multiply(light));
            for x in 0..self.size[0] {
                let at = pos2(x as f32 + 0.5, down);
                let ink = &mut self.ink[y * self.size[0] + x];
                if calm_x.contains(at.x) && calm_y.contains(at.y) {
                    *ink = fill;
                    continue;
                }
                let edge = inside(at, card, radius);
                *ink = Color32::TRANSPARENT;
                if edge < 1.0 {
                    let beyond = (at - shadow.center()).abs() - shadow.size() / 2.0 + Vec2::splat(radius);
                    let away = beyond.max(Vec2::ZERO).length() + beyond.max_elem().min(0.0) - radius;
                    let dark = (1.0 - away / shade).clamp(0.0, 1.0);
                    *ink = Color32::from_black_alpha((dark * dark * 105.0) as u8);
                }
                if edge > 0.0 {
                    let rim = (edge - inside(at, card.shrink(scale), radius - scale)).max(0.0);
                    let glass = fill.blend(paper.text.gamma_multiply(0.16 * rim));
                    *ink = ink.blend(faded(glass, edge));
                }
            }
        }
    }

    fn lay_disc(&mut self, middle: Pos2, radius: f32, ink: Color32) {
        self.lay_pill(Rect::from_center_size(middle, Vec2::splat(radius * 2.0)), ink);
    }

    fn lay_pill(&mut self, shape: Rect, ink: Color32) {
        if ink == Color32::TRANSPARENT || !shape.is_positive() {
            return;
        }
        let radius = shape.size().min_elem() / 2.0;
        let [width, height] = self.size;
        let rows = (shape.top().floor().max(0.0) as usize)..(shape.bottom().ceil().max(0.0) as usize).min(height);
        for y in rows {
            for x in (shape.left().floor().max(0.0) as usize)..(shape.right().ceil().max(0.0) as usize).min(width) {
                let covered = inside(pos2(x as f32 + 0.5, y as f32 + 0.5), shape, radius);
                if covered > 0.0 {
                    let under = &mut self.ink[y * width + x];
                    *under = under.blend(faded(ink, covered));
                }
            }
        }
    }

    fn paint(&mut self, pixels: &mut [[u8; 4]]) {
        let card = self.card();
        let scale = self.scale;
        self.lay_card(card);
        let (paper, accent) = (self.view.paper, self.view.accent);

        let first = if self.open.at > 0.02 { Press::Previous } else { Press::Toggle };
        let end = egui::lerp(self.middle(Press::Toggle).x..=self.middle(first).x, self.open.at.clamp(0.0, 1.0))
            - (REACH + 3.0 + if self.view.bars { BARS_WIDTH + 7.0 } else { 0.0 }) * scale;
        let side = (COVER * scale).round();
        let corner = (card.min + Vec2::splat(PAD * scale)).round();
        let art = Rect::from_min_size(corner, Vec2::splat(side));
        let turn = self.cover_turn.at.clamp(0.0, 1.0);
        let mut sheet = Sheet {
            ink: &mut self.ink,
            width: self.size[0],
        };
        if turn < 1.0
            && let Some(cover) = &self.old_cover
        {
            sheet.stick(cover, corner, 1.0);
        }
        match &self.cover {
            Some(cover) => sheet.stick(cover, corner, turn),
            None => {
                let plate = cut(
                    &ColorImage::filled([1, 1], paper.text.gamma_multiply(0.09)),
                    side as usize,
                    COVER_RADIUS * scale,
                );
                sheet.stick(&plate, corner, 1.0);
                sheet.stamp(&self.icons.note, art.center(), paper.faint, 1.0);
            }
        }

        let left = card.left() + TEXT_LEFT * scale;
        let turn = self.text_turn.at.clamp(0.0, 1.0);
        let mut write = |words: &Words, light: f32, lift: f32| {
            for (image, middle, ink) in [
                (&words.title, TITLE_MIDDLE, paper.text),
                (&words.credit, CREDIT_MIDDLE, paper.faint),
            ] {
                let top = card.top() + (middle + lift) * scale - image.height() as f32 / 2.0;
                sheet.write(image, pos2(left, top).round(), ink, light, end, TEXT_FADE * scale);
            }
        };
        if let Some(old) = &self.old_words {
            write(old, (1.0 - turn * 2.0).max(0.0), -turn * TEXT_TRAVEL);
        }
        if let Some(words) = &self.words {
            write(words, turn, (1.0 - turn) * TEXT_TRAVEL);
        }

        let middle = card.top() + LINE_MIDDLE * scale;
        let track = Rect::from_min_max(
            pos2(left, middle - LINE_HALF * scale),
            pos2(card.right() - LINE_END * scale, middle + LINE_HALF * scale),
        );
        self.lay_pill(track, paper.text.gamma_multiply(0.14));
        let played = track.width() * self.line;
        if played >= 1.0 {
            let played = played.max(track.height());
            self.lay_pill(Rect::from_min_size(track.min, vec2(played, track.height())), accent);
        }

        let open = ((self.open.at - 0.25) / 0.75).clamp(0.0, 1.0);
        for (at, press) in PRESSES.into_iter().enumerate() {
            let middle = self.middle(press);
            let lit = self.lit[at].at.clamp(0.0, 2.0);
            if press == Press::Toggle {
                let radius = (PLAY_RADIUS + lit.min(1.0) - (lit - 1.0).max(0.0) * 3.5) * scale;
                self.lay_disc(middle, radius, accent);
            } else if lit > 0.0 && open > 0.0 {
                self.lay_disc(middle, REACH * scale, paper.text.gamma_multiply(0.11 * lit * open));
            }
        }
        let playing = self.playing.at.clamp(0.0, 1.0);
        let middles = PRESSES.map(|press| self.middle(press));
        let mut sheet = Sheet {
            ink: &mut self.ink,
            width: self.size[0],
        };
        for (image, middle, ink, light) in [
            (&self.icons.previous, middles[0], paper.text, open),
            (&self.icons.play, middles[1], self.view.on_accent, 1.0 - playing),
            (&self.icons.pause, middles[1], self.view.on_accent, playing),
            (&self.icons.next, middles[2], paper.text, open),
            (&self.icons.close, middles[3], paper.faint, open),
        ] {
            sheet.stamp(image, middle, ink, light);
        }
        if self.view.bars {
            let [left, top, right, bottom] = self.bars_room();
            self.under_bars.clear();
            for y in top..bottom {
                self.under_bars
                    .extend_from_slice(&self.ink[y * self.size[0] + left..y * self.size[0] + right]);
            }
            self.lay_bars();
        }
        for (to, from) in pixels.iter_mut().zip(&self.ink) {
            *to = [from.b(), from.g(), from.r(), from.a()];
        }
    }
}

struct Sheet<'a> {
    ink: &'a mut [Color32],
    width: usize,
}

impl Sheet<'_> {
    fn each(&mut self, image: &ColorImage, corner: Pos2, mut lay: impl FnMut(&mut Color32, Color32, f32)) {
        let height = self.ink.len() / self.width;
        for y in 0..image.height() {
            let down = corner.y as i64 + y as i64;
            if !(0..height as i64).contains(&down) {
                continue;
            }
            for x in 0..image.width() {
                let across = corner.x as i64 + x as i64;
                let from = image[(x, y)];
                if (0..self.width as i64).contains(&across) && from.a() > 0 {
                    lay(
                        &mut self.ink[down as usize * self.width + across as usize],
                        from,
                        across as f32 + 0.5,
                    );
                }
            }
        }
    }

    fn stick(&mut self, image: &ColorImage, corner: Pos2, light: f32) {
        self.each(image, corner, |under, from, _| *under = under.blend(faded(from, light)));
    }

    fn write(&mut self, image: &ColorImage, corner: Pos2, ink: Color32, light: f32, end: f32, fade: f32) {
        self.each(image, corner, |under, from, across| {
            let seen = light * ((end - across) / fade).clamp(0.0, 1.0);
            if seen > 0.0 {
                *under = under.blend(ink.gamma_multiply(f32::from(from.a()) / 255.0 * seen));
            }
        });
    }

    fn stamp(&mut self, image: &ColorImage, middle: Pos2, ink: Color32, light: f32) {
        if light > 0.0 {
            let corner = middle - vec2(image.width() as f32, image.height() as f32) / 2.0;
            self.write(image, corner.round(), ink, light, f32::INFINITY, 1.0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Room {
    area: Rect,
    scale: f32,
}

impl Room {
    fn home(&self) -> Pos2 {
        self.area.min + Vec2::splat(HOME * self.scale)
    }

    fn keep(&self, spot: Pos2) -> Pos2 {
        let area = self.area.shrink(EDGE * self.scale);
        let most = area.max - vec2(SHORT, TALL) * self.scale;
        pos2(spot.x.min(most.x).max(area.left()), spot.y.min(most.y).max(area.top())).round()
    }

    fn opens_to_left(&self, spot: Pos2) -> bool {
        spot.x + LONG * self.scale > self.area.right() - EDGE * self.scale
    }
}

fn corner_of(spot: Pos2, to_left: bool, scale: f32) -> Pos2 {
    let back = if to_left { LONG - SHORT } else { 0.0 };
    spot - vec2(SHADE + back, SHADE) * scale
}

fn until_line_moves(length_ms: u64, width: f32) -> Duration {
    Duration::from_millis((length_ms / (width.max(1.0) as u64).max(1)).clamp(*LINE_LOOK.start(), *LINE_LOOK.end()))
}

struct Shared {
    stop: AtomicBool,
    ended: AtomicBool,
    home: AtomicBool,
    window: AtomicIsize,
    view: Mutex<View>,
    cover: Mutex<Option<(String, Option<ColorImage>)>>,
    landed: Mutex<Option<[i32; 2]>>,
}

impl Shared {
    fn poke(&self) {
        #[cfg(windows)]
        native::poke(self.window.load(Relaxed));
    }
}

pub struct Pictures {
    pub agent: ureq::Agent,
    pub disk: Option<Arc<Store>>,
}

impl Pictures {
    fn ask(self: &Arc<Self>, shared: &Arc<Shared>, url: &str) {
        let (pictures, shared, url) = (self.clone(), shared.clone(), url.to_owned());
        std::thread::spawn(move || {
            crate::meter::this_thread_loads(crate::meter::Kind::Covers);
            let cover = art::fetch(&pictures.agent, pictures.disk.as_ref(), &url, COVER_PX);
            if shared.view.lock().unwrap().thumb == url {
                *shared.cover.lock().unwrap() = Some((url, cover));
                shared.poke();
            }
        });
    }
}

pub struct Listening {
    pub status: Status,
    pub effects: Arc<Controls>,
}

pub struct Mini {
    shared: Arc<Shared>,
}

impl Mini {
    pub fn start(ctx: egui::Context, music: Listening, view: View, pictures: Pictures, press: impl Fn(Press) + Send + 'static) -> Self {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            home: AtomicBool::new(false),
            window: AtomicIsize::new(0),
            view: Mutex::new(view),
            cover: Mutex::new(None),
            landed: Mutex::new(None),
        });
        #[cfg(windows)]
        {
            let shared = shared.clone();
            crate::guard::run_apart(crate::guard::Part::Mini, move || {
                native::run(&shared, &ctx, &music, &Arc::new(pictures), &press);
                shared.ended.store(true, Relaxed);
            });
        }
        #[cfg(not(windows))]
        drop((ctx, music, Arc::new(pictures), press));
        Self { shared }
    }

    pub fn feed(&self, mut view: View) {
        let mut known = self.shared.view.lock().unwrap();
        view.spot = known.spot;
        if *known != view {
            *known = view;
            drop(known);
            self.shared.poke();
        }
    }

    pub fn go_home(&self) {
        self.shared.home.store(true, Relaxed);
        self.shared.poke();
    }

    pub fn ended(&self) -> bool {
        self.shared.ended.load(Relaxed)
    }

    pub fn take_landed(&self) -> Option<[i32; 2]> {
        self.shared.landed.lock().unwrap().take()
    }
}

impl Drop for Mini {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.shared.poke();
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use crate::popup::native::{Sheet as Window, answer_messages, fills_the_screen, next_frame};
    use std::cell::RefCell;
    use std::ptr::{null, null_mut};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetCursorPos, GetForegroundWindow, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, MsgWaitForMultipleObjects, PostMessageW,
        QS_ALLINPUT, SetCursor, WM_APP, WM_CAPTURECHANGED, WM_DISPLAYCHANGE, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
        WM_SETCURSOR,
    };
    use windows_sys::core::w;

    const MOUSE_LEFT: u32 = 0x02A3;
    const FOREVER: u32 = u32::MAX;
    const SHORTEST_FRAME: Duration = Duration::from_millis(4);

    #[derive(Clone, Copy, PartialEq)]
    enum Told {
        Down(Pos2),
        Up(Pos2),
        LetGo,
        Screens,
    }

    #[derive(Default)]
    struct Heard {
        over: bool,
        told: Vec<Told>,
    }

    thread_local! {
        static HEARD: RefCell<Heard> = RefCell::new(Heard::default());
    }

    fn tell(told: Told) {
        HEARD.with_borrow_mut(|heard| heard.told.push(told));
    }

    unsafe extern "system" fn behave(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
        let at = pos2(f32::from(long as u16 as i16), f32::from((long >> 16) as u16 as i16));
        match message {
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_SETCURSOR => {
                unsafe { SetCursor(LoadCursorW(null_mut(), IDC_ARROW)) };
                return 1;
            }
            WM_MOUSEMOVE => {
                let before = HEARD.with_borrow_mut(|heard| std::mem::replace(&mut heard.over, true));
                if !before {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    unsafe { TrackMouseEvent(&mut track) };
                }
            }
            MOUSE_LEFT => HEARD.with_borrow_mut(|heard| heard.over = false),
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(window) };
                tell(Told::Down(at));
            }
            WM_LBUTTONUP => {
                tell(Told::Up(at));
                unsafe { ReleaseCapture() };
            }
            WM_CAPTURECHANGED => tell(Told::LetGo),
            WM_DISPLAYCHANGE => tell(Told::Screens),
            WM_APP => {}
            _ => return unsafe { DefWindowProcW(window, message, wide, long) },
        }
        0
    }

    pub fn poke(window: isize) {
        if window != 0 {
            unsafe { PostMessageW(window as HWND, WM_APP, 0, 0) };
        }
    }

    fn cursor() -> Option<Pos2> {
        let mut at = POINT::default();
        (unsafe { GetCursorPos(&mut at) } != 0).then(|| pos2(at.x as f32, at.y as f32))
    }

    fn room_at(spot: Option<Pos2>) -> Option<Room> {
        let spot = spot.map_or(POINT { x: 0, y: 0 }, |spot| POINT {
            x: spot.x as i32,
            y: spot.y as i32,
        });
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut across, mut down) = (0, 0);
        unsafe {
            let screen = MonitorFromPoint(spot, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(screen, &mut info) == 0 {
                return None;
            }
            if GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut across, &mut down) < 0 {
                across = 96;
            }
        }
        let work = info.rcWork;
        Some(Room {
            area: Rect::from_min_max(pos2(work.left as f32, work.top as f32), pos2(work.right as f32, work.bottom as f32)),
            scale: across.max(96) as f32 / 96.0,
        })
    }

    struct Grip {
        from: Pos2,
        offset: Vec2,
        dragging: bool,
    }

    struct Shown {
        window: Window,
        bar: Bar,
        room: Room,
        x: Spring,
        y: Spring,
        grip: Option<Grip>,
        placed: bool,
    }

    impl Shown {
        fn new(ctx: &egui::Context, view: View) -> Option<Self> {
            let saved = view.spot.map(|[x, y]| pos2(x as f32, y as f32));
            let middle = |spot: Pos2| spot + vec2(SHORT, TALL) / 2.0;
            let room = room_at(saved.map(middle))?;
            let spot = room.keep(saved.unwrap_or(room.home()));
            let mut bar = Bar::new(ctx, view, room.scale);
            bar.to_left = room.opens_to_left(spot);
            Some(Self {
                window: Window::with(bar.size, w!("DriftMini"), w!("Drift mini-player"), behave, false)?,
                bar,
                room,
                x: Spring::resting(spot.x),
                y: Spring::resting(spot.y),
                grip: None,
                placed: false,
            })
        }

        fn spot(&self) -> Pos2 {
            pos2(self.x.at, self.y.at)
        }

        fn corner(&self) -> Pos2 {
            corner_of(self.spot(), self.bar.to_left, self.bar.scale).round()
        }

        fn go(&mut self, spot: Pos2) {
            (self.x.to, self.y.to) = (spot.x, spot.y);
        }

        fn go_home(&mut self) {
            if let Some(room) = room_at(None) {
                self.room = room;
            }
            self.go(self.room.keep(self.room.home()));
        }

        fn dragging(&self) -> bool {
            self.grip.as_ref().is_some_and(|grip| grip.dragging)
        }

        fn down(&mut self, at: Pos2) {
            self.bar.held = self.bar.under(at);
            if self.bar.held.is_none() && self.bar.card().contains(at) {
                let from = self.corner() + at.to_vec2();
                let scale = self.bar.scale;
                let offset = from - self.spot();
                self.grip = Some(Grip {
                    from,
                    offset: vec2(offset.x.clamp(12.0 * scale, (SHORT - 12.0) * scale), offset.y),
                    dragging: false,
                });
            }
        }

        fn up(&mut self, at: Pos2) -> (Option<Press>, Option<Pos2>) {
            let held = self.bar.held.take();
            if held.is_some() {
                return (held.filter(|held| self.bar.under(at) == Some(*held)), None);
            }
            match self.grip.take() {
                Some(grip) if grip.dragging => (None, Some(self.land())),
                Some(_) => (Some(Press::Open), None),
                None => (None, None),
            }
        }

        fn land(&mut self) -> Pos2 {
            let wanted = pos2(self.x.to, self.y.to);
            let middle = wanted + vec2(SHORT, TALL) * self.bar.scale / 2.0;
            if let Some(room) = room_at(Some(middle)) {
                self.room = room;
            }
            let spot = self.room.keep(wanted);
            self.go(spot);
            spot
        }

        fn follow_cursor(&mut self) {
            let (Some(cursor), Some(grip)) = (cursor(), &mut self.grip) else {
                return;
            };
            grip.dragging |= (cursor - grip.from).length() > DRAG_FROM * self.bar.scale;
            if grip.dragging {
                let spot = cursor - grip.offset;
                self.go(spot);
            }
        }

        fn step(&mut self, passed: f32, over: bool) -> bool {
            self.follow_cursor();
            let pointer = cursor().filter(|_| over && !self.dragging()).map(|at| at - self.corner().to_vec2());
            self.bar.point(pointer);
            let passed = passed.min(LONGEST_STEP);
            let (pull, calm) = if self.dragging() { (38.0, 1.0) } else { (17.0, 0.72) };
            let mut moving = self.x.step(passed, pull, calm, 0.4);
            moving |= self.y.step(passed, pull, calm, 0.4);
            moving |= self.bar.step(passed);
            if self.bar.open.at.abs() < 0.02 {
                self.bar.to_left = self.room.opens_to_left(pos2(self.x.to, self.y.to));
            }
            moving || self.grip.is_some()
        }

        fn draw_bars(&mut self) -> bool {
            let part = self.bar.paint_bars(self.window.pixels());
            let (rise, opacity) = self.bar.entrance();
            let corner = self.corner();
            self.window.place_part(corner.x, (corner.y + rise).round(), opacity, Some(part))
        }

        fn draw(&mut self) -> bool {
            self.bar.paint(self.window.pixels());
            let (rise, opacity) = self.bar.entrance();
            let corner = self.corner();
            let fine = self.window.place_part(corner.x, (corner.y + rise).round(), opacity, None);
            if !std::mem::replace(&mut self.placed, true) {
                self.window.show();
            }
            fine
        }
    }

    pub fn run(shared: &Arc<Shared>, ctx: &egui::Context, listening: &Listening, pictures: &Arc<Pictures>, press: &dyn Fn(Press)) {
        let music = &listening.status;
        HEARD.set(Heard::default());
        let mut view = shared.view.lock().unwrap().clone();
        let Some(mut shown) = Shown::new(ctx, view.clone()) else { return };
        shared.window.store(shown.window.window as isize, Relaxed);
        pictures.ask(shared, &view.thumb);
        let (mut before, mut front, mut dirty) = (Instant::now(), 0, true);
        loop {
            let turn = Instant::now();
            answer_messages();
            if shared.stop.load(Relaxed) {
                shown.bar.leave();
            }
            let now = shared.view.lock().unwrap().clone();
            if now != view {
                if now.thumb != view.thumb {
                    pictures.ask(shared, &now.thumb);
                }
                shown.bar.dress(ctx, now.clone());
                view = now;
                dirty = true;
            }
            if shared.home.swap(false, Relaxed) {
                shared.view.lock().unwrap().spot = None;
                view.spot = None;
                shown.go_home();
            }
            if let Some((url, cover)) = shared.cover.lock().unwrap().take()
                && url == view.thumb
            {
                shown.bar.hang(cover.as_ref());
            }
            let (over, told) = HEARD.with_borrow_mut(|heard| (heard.over, std::mem::take(&mut heard.told)));
            for told in told {
                let (pressed, landed) = match told {
                    Told::Down(at) => {
                        shown.down(at);
                        (None, None)
                    }
                    Told::Up(at) => shown.up(at),
                    Told::LetGo => {
                        shown.bar.held = None;
                        let dragged = shown.grip.take().is_some_and(|grip| grip.dragging);
                        (None, dragged.then(|| shown.land()))
                    }
                    Told::Screens => (None, Some(shown.land())),
                };
                if let Some(spot) = landed {
                    *shared.landed.lock().unwrap() = Some([spot.x as i32, spot.y as i32]);
                    view.spot = Some([spot.x as i32, spot.y as i32]);
                    shared.view.lock().unwrap().spot = view.spot;
                    crate::wake::wake();
                }
                if let Some(pressed) = pressed {
                    press(pressed);
                }
            }
            if !shown.dragging() && shown.room.scale != shown.bar.scale {
                let Some(fresh) = Shown::new(ctx, view.clone()) else { break };
                shared.window.store(fresh.window.window as isize, Relaxed);
                HEARD.set(Heard::default());
                shown = fresh;
                pictures.ask(shared, &view.thumb);
                dirty = true;
            }
            let length = music.duration_ms();
            let share = if view.song.is_empty() || length == 0 {
                0.0
            } else {
                music.position_ms() as f32 / length as f32
            };
            dirty |= shown.bar.progress(share);
            let passed = (turn - before).as_secs_f32();
            before = turn;
            let moving = shown.step(passed, over);
            let listens = view.bars && view.playing && !crate::sight::screen_off() && !shared.stop.load(Relaxed);
            listening.effects.watch_mini(listens);
            if view.bars {
                shown
                    .bar
                    .hear(if listens { listening.effects.bands() } else { [0.0; BANDS] }, passed);
            }
            if (moving || std::mem::take(&mut dirty)) && !shown.draw() || shown.bar.gone() {
                break;
            }
            let dancing = shown.bar.bars_changed();
            if dancing && !moving && !shown.draw_bars() {
                break;
            }
            if moving {
                next_frame();
                std::thread::sleep(SHORTEST_FRAME.saturating_sub(turn.elapsed()));
                continue;
            }
            let window = unsafe { GetForegroundWindow() } as isize;
            if std::mem::replace(&mut front, window) != window {
                shown.window.raise();
            }
            let settling = view.bars && shown.bar.bars != [0.0; BARS];
            let rest = if listens || settling {
                let calm = front != 0 && (crate::game::window_in_front().is_some() || fills_the_screen(front));
                let frame = if calm { BAR_FRAME_IN_GAMES } else { BAR_FRAME };
                frame.saturating_sub(turn.elapsed()).as_millis().max(1) as u32
            } else if view.playing && length > 0 {
                until_line_moves(length, shown.bar.line_width()).as_millis() as u32
            } else {
                FOREVER
            };
            unsafe { MsgWaitForMultipleObjects(0, null(), 0, rest, QS_ALLINPUT) };
            if rest > 200 {
                before = Instant::now();
            }
        }
        listening.effects.watch_mini(false);
        shared.window.store(0, Relaxed);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, IsWindowVisible};

        #[test]
        fn the_bar_shows_without_taking_focus_answers_a_click_and_leaves() {
            let ctx = super::super::tests::context();
            let (sender, pressed) = std::sync::mpsc::channel();
            let pictures = Pictures {
                agent: ureq::agent(),
                disk: None,
            };
            let music = Listening {
                status: Status::of_nothing(),
                effects: Arc::default(),
            };
            let mini = Mini::start(ctx, music, super::super::tests::view(), pictures, move |press| {
                let _ = sender.send(press);
            });
            let wait_until = |what: &dyn Fn() -> bool| {
                let begun = Instant::now();
                while !what() {
                    assert!(begun.elapsed() < Duration::from_secs(20));
                    std::thread::sleep(Duration::from_millis(10));
                }
            };
            let window = || mini.shared.window.load(Relaxed);
            wait_until(&|| window() != 0 && unsafe { IsWindowVisible(window() as HWND) } != 0);
            std::thread::sleep(Duration::from_millis(900));
            let window = window() as HWND;
            assert_ne!(unsafe { GetForegroundWindow() }, window);
            let room = room_at(None).unwrap();
            let at = |x: f32, y: f32| {
                let [x, y] = [(SHADE + x) * room.scale, (SHADE + y) * room.scale].map(|side| side as isize);
                (y << 16) | x
            };
            let click = |place: isize| unsafe {
                PostMessageW(window, WM_LBUTTONDOWN, 1, place);
                PostMessageW(window, WM_LBUTTONUP, 0, place);
            };
            click(at(SHORT - 27.0, 25.0));
            assert_eq!(pressed.recv_timeout(Duration::from_secs(5)), Ok(Press::Toggle));
            click(at(PAD + 20.0, PAD + 20.0));
            assert_eq!(pressed.recv_timeout(Duration::from_secs(5)), Ok(Press::Open));
            drop(mini);
            wait_until(&|| unsafe { IsWindow(window) } == 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn context() -> egui::Context {
        let ctx = egui::Context::default();
        crate::ui::install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        ctx
    }

    pub fn view() -> View {
        View {
            song: "a".to_owned(),
            title: "Harbour Lights After The Rain".to_owned(),
            credit: "Mira Vale".to_owned(),
            thumb: String::new(),
            playing: true,
            paper: Paper {
                fill: Color32::from_rgb(28, 25, 30).gamma_multiply(0.95),
                text: Color32::from_rgb(250, 240, 225),
                faint: Color32::from_rgb(250, 240, 225).gamma_multiply(0.68),
            },
            accent: Color32::from_rgb(238, 201, 145),
            on_accent: Color32::from_rgb(42, 32, 24),
            opacity: 0.9,
            bars: true,
            spot: None,
        }
    }

    fn settle(bar: &mut Bar) -> usize {
        (0..600).find(|_| !bar.step(1.0 / 60.0)).unwrap()
    }

    #[test]
    fn it_opens_under_the_pointer_and_closes_again_and_then_rests() {
        let mut bar = Bar::new(&context(), view(), 1.5);
        settle(&mut bar);
        let short = bar.card();
        assert_eq!(short.width(), SHORT * 1.5);
        assert_eq!(bar.under(bar.middle(Press::Close)), Some(Press::Toggle));
        bar.point(Some(short.center()));
        assert!(settle(&mut bar) < 120);
        assert_eq!(bar.card().width(), LONG * 1.5);
        for press in PRESSES {
            assert_eq!(bar.under(bar.middle(press)), Some(press));
        }
        bar.point(Some(pos2(1.0, 1.0)));
        settle(&mut bar);
        assert_eq!(bar.card(), short);
        assert!(!bar.step(0.05));
        bar.leave();
        settle(&mut bar);
        assert!(bar.gone());
    }

    #[test]
    fn opening_to_the_left_keeps_the_right_edge_still() {
        let mut bar = Bar::new(&context(), view(), 1.0);
        bar.to_left = true;
        let before = bar.card().right();
        bar.point(Some(bar.card().center()));
        for _ in 0..30 {
            bar.step(1.0 / 60.0);
            assert!((bar.card().right() - before).abs() < 0.01);
        }
    }

    #[test]
    fn a_new_song_fades_in_and_the_old_words_and_cover_are_let_go() {
        let ctx = context();
        let mut bar = Bar::new(&ctx, view(), 1.0);
        settle(&mut bar);
        bar.hang(Some(&ColorImage::filled([128, 128], Color32::RED)));
        settle(&mut bar);
        bar.dress(
            &ctx,
            View {
                song: "b".to_owned(),
                title: "Slow Tide".to_owned(),
                playing: false,
                ..view()
            },
        );
        bar.hang(None);
        assert!(bar.old_words.is_some() && bar.old_cover.is_some());
        settle(&mut bar);
        assert!(bar.old_words.is_none() && bar.old_cover.is_none() && bar.playing.at == 0.0);
    }

    #[test]
    fn it_stays_on_the_screen_and_opens_towards_the_middle() {
        let room = Room {
            area: Rect::from_min_max(pos2(-1920.0, 0.0), pos2(0.0, 1040.0)),
            scale: 1.0,
        };
        assert_eq!(room.keep(pos2(-3000.0, -50.0)), pos2(-1912.0, 8.0));
        let far = room.keep(pos2(500.0, 5000.0));
        assert_eq!(far, pos2(-8.0 - SHORT, 1032.0 - TALL));
        assert!(room.opens_to_left(far) && !room.opens_to_left(room.home()));
        assert_eq!(corner_of(far, true, 1.0).x + SHADE + LONG, -8.0);
        assert_eq!(corner_of(far, false, 1.0).x + SHADE + SHORT, -8.0);
    }

    #[test]
    fn colours_stay_valid_at_every_size_and_the_corners_stay_clear() {
        let ctx = context();
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let mut bar = Bar::new(&ctx, view(), scale);
            bar.hang(Some(&ColorImage::filled([128, 128], Color32::LIGHT_BLUE)));
            let mut pixels = vec![[0; 4]; bar.size[0] * bar.size[1]];
            for step in 0..40 {
                bar.point((step < 20).then(|| bar.card().center()));
                bar.progress(step as f32 / 40.0);
                bar.step(1.0 / 30.0);
                bar.paint(&mut pixels);
                assert!(pixels.iter().all(|[blue, green, red, alpha]| blue.max(green).max(red) <= alpha));
            }
            assert!(pixels[0][3] < 12 && pixels[pixels.len() - 1][3] < 12);
        }
    }

    #[test]
    fn the_bars_follow_the_music_touch_only_their_corner_and_then_rest() {
        let mut bar = Bar::new(&context(), view(), 1.5);
        settle(&mut bar);
        let mut pixels = vec![[0; 4]; bar.size[0] * bar.size[1]];
        bar.paint(&mut pixels);
        let quiet = pixels.clone();
        for _ in 0..30 {
            bar.hear([0.9; BANDS], 0.033);
        }
        assert!(bar.bars_changed() && bar.bars.iter().all(|level| *level > 0.8));
        let [left, top, right, bottom] = bar.paint_bars(&mut pixels);
        assert!(!bar.bars_changed());
        for (at, (now, before)) in pixels.iter().zip(&quiet).enumerate() {
            let (x, y) = (at % bar.size[0], at / bar.size[0]);
            assert!(now == before || (left..right).contains(&x) && (top..bottom).contains(&y));
        }
        let partly = pixels.clone();
        bar.paint(&mut pixels);
        assert!(pixels == partly);
        bar.view.playing = false;
        let frames = (0..200)
            .find(|_| {
                bar.hear([0.9; BANDS], 0.033);
                bar.bars == [0.0; BARS]
            })
            .unwrap();
        assert!(frames < 40, "{frames}");
        bar.paint_bars(&mut pixels);
        assert!(pixels == quiet);
    }

    #[test]
    fn the_line_only_asks_for_a_picture_when_it_really_moves() {
        let mut bar = Bar::new(&context(), view(), 1.0);
        assert!(bar.progress(0.5) && !bar.progress(0.5005) && bar.progress(0.52));
        assert_eq!(until_line_moves(200_000, 200.0), Duration::from_secs(1));
        assert_eq!(until_line_moves(3_600_000, 200.0), Duration::from_secs(2));
    }

    #[test]
    #[ignore = "draws pictures to look at"]
    fn pictures() {
        let ctx = context();
        let scale = 2.0;
        let mut bar = Bar::new(&ctx, view(), scale);
        let mut cover = ColorImage::filled([128, 128], Color32::BLACK);
        for y in 0..128 {
            for x in 0..128 {
                cover[(x, y)] = Color32::from_rgb(40 + x as u8, 60 + y as u8 / 2, 150 - x as u8 / 2);
            }
        }
        bar.hang(Some(&cover));
        bar.progress(0.4);
        bar.bars = [0.8, 0.55, 0.9, 0.4, 0.3];
        settle(&mut bar);
        let mut pixels = vec![[0; 4]; bar.size[0] * bar.size[1]];
        let mut save = |bar: &mut Bar, name: &str| {
            bar.paint(&mut pixels);
            let picture = image::RgbaImage::from_fn(bar.size[0] as u32, bar.size[1] as u32, |x, y| {
                let [blue, green, red, alpha] = pixels[y as usize * bar.size[0] + x as usize];
                let shade = if y / 24 % 2 == 0 { 120.0 } else { 165.0 };
                let over = |ink: u8| (f32::from(ink) + shade * (1.0 - f32::from(alpha) / 255.0)) as u8;
                image::Rgba([over(red), over(green), over(blue), 255])
            });
            picture.save(std::env::temp_dir().join(format!("mini-{name}.png"))).unwrap();
        };
        save(&mut bar, "short");
        bar.point(Some(bar.card().center()));
        for _ in 0..7 {
            bar.step(1.0 / 60.0);
        }
        save(&mut bar, "opening");
        settle(&mut bar);
        bar.point(Some(bar.middle(Press::Next)));
        settle(&mut bar);
        save(&mut bar, "long");
        bar.dress(
            &ctx,
            View {
                song: "b".to_owned(),
                title: "Slow Tide".to_owned(),
                credit: "Paper Lanterns".to_owned(),
                playing: false,
                ..view()
            },
        );
        bar.hang(None);
        for _ in 0..8 {
            bar.step(1.0 / 60.0);
        }
        save(&mut bar, "turning");
        bar.point(None);
        bar.bars = [0.0; BARS];
        settle(&mut bar);
        save(&mut bar, "paused");
        let started = std::time::Instant::now();
        for _ in 0..100 {
            bar.paint(&mut pixels);
        }
        println!("one picture takes {:.2} ms", started.elapsed().as_secs_f64() * 10.0);
        let started = std::time::Instant::now();
        for _ in 0..1000 {
            bar.paint_bars(&mut pixels);
        }
        println!("moving the bars takes {:.3} ms", started.elapsed().as_secs_f64());
    }
}
