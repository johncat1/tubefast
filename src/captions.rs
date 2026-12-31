use crate::player::Status;
use crate::popup;
use crate::stage::{Cloth, Print, ROWS, TEXT_SIZE, Tone};
use crate::ytm::{Lyrics, PAUSE};
use eframe::egui::{self, Color32};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const LEAD_MS: f64 = 90.0;
const STUCK_AFTER: Duration = Duration::from_millis(1_500);
const LOOK: Duration = Duration::from_millis(250);
const LOOK_FOR_GAME: Duration = Duration::from_secs(1);
const WAIT_FOR_MUSIC: Duration = Duration::from_secs(60);
const LONGEST_REST: Duration = Duration::from_secs(20);
const SHORTEST_FRAME: Duration = Duration::from_millis(4);
const LETTER_MS: u64 = 72;
const SHORTEST_SUNG_MS: u64 = 700;
const LINGER_MS: u64 = 2_500;
const LONG_BREAK_MS: u64 = 6_000;
const COUNT_IN_MS: u64 = 2_600;
const COUNT_IN: &str = "•   •   •";
const NEXT_WITHIN_MS: u64 = 5_000;
const SPREAD_INTRO: f64 = 0.05;
const SPREAD_OUTRO: f64 = 0.06;
const LONGEST_INTRO_MS: f64 = 15_000.0;
const LINE_WEIGHT: f64 = 14.0;
const NOTHING_FOUND: &str = "No lyrics for this song";
const NOTE_LASTS_MS: u64 = 2_600;
pub const STYLES: [&str; 5] = ["Glass", "Neon", "Bubble", "Clean", "Caption"];
#[cfg_attr(not(windows), allow(dead_code))]
const NEON: u8 = 1;
const SMALLEST: f32 = 0.7;
const LARGEST: f32 = 1.6;
const USUAL_SPOT: [f32; 2] = [0.5, 0.13];
const LOW_SPOT: [f32; 2] = [0.5, 0.83];
const SAMPLE: &str = "[00:00.30]This is how your lyrics look\n[00:03.20]Each line lights up as it's sung\n[00:06.20]And the next one waits below\n[00:09.00]";
const SAMPLE_LASTS_MS: u64 = 9_600;

#[derive(Clone, Debug, PartialEq)]
struct Cue {
    start: u64,
    sung_by: u64,
    until: u64,
    words: String,
}

fn cues(lines: &[(u64, String)]) -> Vec<Cue> {
    let mut cues: Vec<Cue> = Vec::with_capacity(lines.len() + 4);
    let mut quiet_from = 0;
    for (at, (start, words)) in lines.iter().enumerate() {
        let words = words.trim();
        if words.is_empty() || words == PAUSE {
            continue;
        }
        if start.saturating_sub(quiet_from) >= LONG_BREAK_MS {
            cues.push(Cue {
                start: start - COUNT_IN_MS,
                sung_by: start - COUNT_IN_MS / 10,
                until: *start,
                words: COUNT_IN.to_owned(),
            });
        }
        let next = lines.get(at + 1).map_or(u64::MAX, |(next, _)| *next);
        let gap = next.saturating_sub(*start);
        let usual = (words.chars().count() as u64 * LETTER_MS).max(SHORTEST_SUNG_MS);
        let sung = usual.min(gap - gap / 10);
        let until = if gap <= sung + LINGER_MS { next } else { start + sung + LINGER_MS };
        quiet_from = start + sung;
        cues.push(Cue {
            start: *start,
            sung_by: quiet_from,
            until,
            words: words.to_owned(),
        });
    }
    cues
}

fn showing(cues: &[Cue], now: u64) -> (Option<usize>, Option<u64>) {
    let next = cues.partition_point(|cue| cue.start <= now);
    let until_next = cues.get(next).map(|cue| cue.start - now);
    match next.checked_sub(1).map(|at| (at, &cues[at])) {
        Some((at, cue)) if now < cue.until => (Some(at), Some(cue.until - now)),
        _ => (None, until_next),
    }
}

fn following(cues: &[Cue], line: usize) -> Option<usize> {
    let next = cues.get(line + 1)?;
    (next.start <= cues[line].until + NEXT_WITHIN_MS && next.words != COUNT_IN).then_some(line + 1)
}

fn share_sung(cue: &Cue, now: f64) -> f32 {
    ((now - cue.start as f64) / (cue.sung_by - cue.start).max(1) as f64).clamp(0.0, 1.0) as f32
}

fn before(cues: &[Cue], line: usize) -> Option<usize> {
    let last = line.checked_sub(1)?;
    (cues[last].until + NEXT_WITHIN_MS >= cues[line].start && cues[last].words != COUNT_IN).then_some(last)
}

fn spread(lines: &[(u64, String)], length_ms: u64) -> Vec<Cue> {
    let words: Vec<&str> = lines
        .iter()
        .map(|(_, line)| line.trim())
        .filter(|line| !line.is_empty() && *line != PAUSE)
        .collect();
    let length = length_ms as f64;
    let weights: Vec<f64> = words.iter().map(|line| line.chars().count() as f64 + LINE_WEIGHT).collect();
    let whole: f64 = weights.iter().sum();
    if words.is_empty() || length <= 0.0 {
        return Vec::new();
    }
    let intro = (length * SPREAD_INTRO).min(LONGEST_INTRO_MS);
    let each = length * (1.0 - SPREAD_OUTRO) - intro;
    let mut at = intro;
    let mut cues = Vec::with_capacity(words.len());
    for (line, weight) in words.into_iter().zip(weights) {
        let next = at + each * weight / whole;
        cues.push(Cue {
            start: at as u64,
            sung_by: next as u64,
            until: next as u64,
            words: line.to_owned(),
        });
        at = next;
    }
    cues
}

fn nudged(lines: &[(u64, String)], by_ms: i32) -> Vec<(u64, String)> {
    let moved = |start: u64| start.saturating_add_signed(i64::from(by_ms));
    lines.iter().map(|(start, line)| (moved(*start), line.clone())).collect()
}

fn readable(ctx: &egui::Context, line: &str) -> String {
    let font = crate::ui::caption_font(TEXT_SIZE);
    let joins = |letter: char| matches!(letter, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}');
    let kept: String = ctx.fonts_mut(|fonts| {
        line.chars()
            .filter(|letter| !joins(*letter) && (!letter.is_control() || letter.is_whitespace()))
            .filter(|letter| letter.is_whitespace() || fonts.has_glyph(&font, *letter))
            .collect()
    });
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    if kept.is_empty() { PAUSE.to_owned() } else { kept }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wear {
    pub look: u8,
    pub size: f32,
    pub low: bool,
    pub spot: Option<[f32; 2]>,
    pub everywhere: bool,
    pub moving: bool,
}

impl Wear {
    fn cloth(&self) -> Cloth {
        match self.look {
            2 => Cloth::Bubble,
            3 => Cloth::Clean,
            4 => Cloth::Caption,
            _ => Cloth::Glass,
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn spot(&self) -> [f32; 2] {
        self.spot.unwrap_or(if self.low { LOW_SPOT } else { USUAL_SPOT })
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn scale(&self) -> f32 {
        SMALLEST + (LARGEST - SMALLEST) * self.size.clamp(0.0, 1.0)
    }
}

pub struct Song<'a> {
    pub video_id: &'a str,
    pub number: u64,
    pub length_ms: u64,
    pub lyrics: Option<&'a Lyrics>,
    pub nudge_ms: i32,
    pub missing: bool,
    pub tint: Color32,
}

#[derive(Clone, Debug, PartialEq)]
struct Fed {
    video_id: String,
    number: u64,
    length_ms: u64,
    lines: usize,
    synced: bool,
    source: String,
    nudge_ms: i32,
    missing: bool,
    tint: Color32,
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub spot: Option<[f32; 2]>,
    pub size: Option<f32>,
}

type Cues = Arc<Vec<Cue>>;

#[derive(Clone)]
struct Sheet {
    cues: Cues,
    number: u64,
    tone: Tone,
    missing: bool,
    wear: Wear,
}

struct Shared {
    stop: AtomicBool,
    in_front: AtomicBool,
    trial: AtomicIsize,
    own: AtomicIsize,
    moved: Mutex<Option<Moved>>,
    sheet: Mutex<Sheet>,
}

pub struct Captions {
    shared: Arc<Shared>,
    music: Status,
    fed: Option<Fed>,
}

impl Captions {
    fn idle(music: Status, wear: Wear) -> Self {
        let sheet = Sheet {
            cues: Arc::default(),
            number: 0,
            tone: Tone {
                tint: Color32::WHITE,
                loose: false,
                cloth: wear.cloth(),
            },
            missing: false,
            wear,
        };
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            in_front: AtomicBool::new(false),
            trial: AtomicIsize::new(0),
            own: AtomicIsize::new(0),
            moved: Mutex::new(None),
            sheet: Mutex::new(sheet),
        });
        Self { shared, music, fed: None }
    }

    pub fn start(ctx: egui::Context, music: Status, wear: Wear) -> Self {
        let captions = Self::idle(music, wear);
        #[cfg(windows)]
        {
            let (shared, music) = (captions.shared.clone(), captions.music.clone());
            crate::guard::run_apart(crate::guard::Part::Lyrics, move || native::run(&shared, &ctx, &music));
        }
        #[cfg(not(windows))]
        drop(ctx);
        captions
    }

    pub fn wanted(&self) -> bool {
        self.shared.in_front.load(Relaxed)
    }

    pub fn try_over(&self, window: isize) {
        self.shared.trial.store(window, Relaxed);
        self.wake();
    }

    fn wake(&self) {
        self.music.stop_waiting();
    }

    pub fn wear(&self, wear: Wear, own: isize) {
        self.shared.own.store(own, Relaxed);
        let mut sheet = self.shared.sheet.lock().unwrap();
        if sheet.wear != wear {
            sheet.tone.cloth = wear.cloth();
            sheet.wear = wear;
            drop(sheet);
            self.wake();
        }
    }

    pub fn take_moved(&self) -> Option<Moved> {
        self.shared.moved.lock().unwrap().take()
    }

    pub fn feed(&mut self, song: Option<Song>) {
        let next = song.as_ref().map(|song| Fed {
            video_id: song.video_id.to_owned(),
            number: song.number,
            length_ms: song.length_ms,
            lines: song.lyrics.map_or(0, |lyrics| lyrics.lines.len()),
            synced: song.lyrics.is_some_and(|lyrics| lyrics.synced),
            source: song.lyrics.map(|lyrics| lyrics.source.clone()).unwrap_or_default(),
            nudge_ms: song.nudge_ms,
            missing: song.missing,
            tint: song.tint,
        });
        if next == self.fed {
            return;
        }
        let only_colour = match (&self.fed, &next) {
            (Some(known), Some(next)) => {
                Fed {
                    tint: next.tint,
                    ..known.clone()
                } == *next
            }
            _ => false,
        };
        self.fed = next;
        let mut sheet = self.shared.sheet.lock().unwrap();
        if !only_colour {
            sheet.cues = Arc::new(
                song.as_ref()
                    .and_then(|song| Some((song, song.lyrics?)))
                    .map_or(Vec::new(), |(song, lyrics)| {
                        if lyrics.synced {
                            cues(&nudged(&lyrics.lines, song.nudge_ms))
                        } else {
                            spread(&lyrics.lines, song.length_ms)
                        }
                    }),
            );
        }
        sheet.number = song.as_ref().map_or(0, |song| song.number);
        sheet.missing = song.as_ref().is_some_and(|song| song.missing);
        if let Some(song) = &song {
            sheet.tone = Tone {
                tint: song.tint,
                loose: song.lyrics.is_some_and(|lyrics| !lyrics.synced),
                cloth: sheet.wear.cloth(),
            };
        }
        drop(sheet);
        self.wake();
    }
}

impl Drop for Captions {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.wake();
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn print_line(ctx: &egui::Context, line: &str, cloth: Cloth, widest: f32, scale: f32) -> Print {
    let font = crate::ui::caption_font(TEXT_SIZE);
    let line = readable(ctx, line);
    let line = if cloth.loud() { line.to_uppercase() } else { line };
    Print::of(&popup::lettering(ctx, &line, font, scale, widest, ROWS), scale)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn corner(area: [f32; 4], size: [f32; 2], spot: [f32; 2], scale: f32) -> [f32; 2] {
    let along = |from: f32, to: f32, share: f32, room: f32| {
        let room = room.min((to - from) / 2.0);
        (from + (to - from) * share).clamp(from + room, to - room)
    };
    let middle = [
        along(area[0], area[2], spot[0], 110.0 * scale),
        along(area[1], area[3], spot[1], 58.0 * scale),
    ];
    [(middle[0] - size[0] / 2.0).round(), (middle[1] - size[1] / 2.0).round()]
}

#[cfg(windows)]
mod native {
    use super::*;
    use crate::popup::Spot;
    use crate::popup::native::{
        Sheet as Window, answer_messages, inside_of, next_frame, room_over, scale_of, scale_over, screen_of, take_move,
    };
    use crate::sign::Sign;
    use crate::stage::{Canvas, Part, Stage, WIDEST};
    use std::rc::Rc;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    #[derive(Clone, Copy, PartialEq)]
    struct Place {
        key: isize,
        area: [f32; 4],
        scale: f32,
    }

    impl Place {
        fn of(key: isize, area: Spot, scale: f32) -> Option<Self> {
            let wide = area.right - area.left >= 160.0 && area.bottom - area.top >= 120.0;
            wide.then_some(Self {
                key,
                area: [area.left, area.top, area.right, area.bottom],
                scale,
            })
        }

        fn on_screen(window: isize) -> Option<Self> {
            Self::of(screen_of(window), room_over(window)?, scale_over(window))
        }

        fn inside(window: isize) -> Option<Self> {
            Self::of(window, inside_of(window as HWND)?, scale_of(window))
        }

        fn wanted(wear: &Wear, own: isize) -> Option<Self> {
            let front = unsafe { GetForegroundWindow() } as isize;
            if wear.moving {
                return Self::on_screen(front);
            }
            if wear.everywhere {
                return (front == 0 || front != own).then(|| Self::on_screen(front)).flatten();
            }
            Self::inside(crate::game::window_in_front()?)
        }
    }

    enum Face {
        Neon(Box<Sign>),
        Glass(Box<Stage>),
    }

    impl Face {
        fn size(&self) -> [usize; 2] {
            match self {
                Self::Neon(sign) => sign.size,
                Self::Glass(stage) => stage.size,
            }
        }

        fn current(&self) -> Option<usize> {
            match self {
                Self::Neon(sign) => sign.current(),
                Self::Glass(stage) => stage.current(),
            }
        }

        fn empty(&self) -> bool {
            match self {
                Self::Neon(sign) => sign.empty(),
                Self::Glass(stage) => stage.empty(),
            }
        }

        fn hide(&mut self, now: f32) {
            match self {
                Self::Neon(sign) => sign.hide(now),
                Self::Glass(stage) => stage.hide(),
            }
        }

        fn paint(&mut self, canvas: &mut Canvas, now: f32, sung: f32) -> Option<Part> {
            match self {
                Self::Neon(sign) => sign.paint(canvas, now, sung),
                Self::Glass(stage) => stage.paint(canvas, now),
            }
        }

        fn entrance(&self) -> (f32, f32) {
            match self {
                Self::Neon(_) => (0.0, 1.0),
                Self::Glass(stage) => stage.entrance(),
            }
        }

        fn moving(&self, now: f32) -> bool {
            match self {
                Self::Neon(sign) => sign.moving(now),
                Self::Glass(stage) => stage.moving(),
            }
        }
    }

    pub(super) struct Shown {
        window: Window,
        face: Face,
        cues: Cues,
        place: Place,
        wear: Wear,
        scale: f32,
        widest: f32,
        placed: Option<(f32, f32, f32)>,
    }

    impl Shown {
        fn over(place: Place, cues: &Cues, tone: Tone, wear: Wear) -> Option<Self> {
            let scale = place.scale * wear.scale();
            let widest = WIDEST.min((place.area[2] - place.area[0]) * 0.84 / scale).max(80.0);
            let lines = cues.iter().map(|cue| cue.words.as_str()).filter(|words| *words != COUNT_IN);
            let neon = (wear.look == NEON && crate::sign::can_show(lines))
                .then(|| Sign::new(widest, scale))
                .flatten();
            let face = neon.map_or_else(
                || Face::Glass(Box::new(Stage::new(widest, scale, tone))),
                |sign| Face::Neon(Box::new(sign)),
            );
            let window = Window::blank(face.size())?;
            window.keep_out_of_captures();
            window.let_be_moved(wear.moving);
            Some(Self {
                window,
                face,
                cues: cues.clone(),
                place,
                wear,
                scale,
                widest,
                placed: None,
            })
        }

        fn suits(&self, place: &Place, cues: &Cues, wear: &Wear) -> bool {
            Arc::ptr_eq(&self.cues, cues)
                && self.place.key == place.key
                && self.place.scale == place.scale
                && (self.wear.look, self.wear.size, self.wear.moving) == (wear.look, wear.size, wear.moving)
        }

        fn follow(&mut self, ctx: &egui::Context, now: f32, line: Option<usize>) {
            if line == self.face.current() {
                return;
            }
            let Some(line) = line else {
                self.face.hide(now);
                return;
            };
            let (cues, scale, widest) = (self.cues.clone(), self.scale, self.widest);
            let (low, cloth) = (self.wear.spot()[1] > 0.5, self.wear.cloth());
            match &mut self.face {
                Face::Neon(sign) => sign.show(now, line, &cues[line].words, low),
                Face::Glass(stage) => {
                    let mut print = |line: usize| Rc::new(print_line(ctx, &cues[line].words, cloth, widest, scale));
                    let around = if cloth.alone() {
                        [None; 2]
                    } else {
                        [before(&cues, line), following(&cues, line)]
                    };
                    stage.show(line, around, &mut print);
                }
            }
        }

        fn sings(&self, line: usize) -> bool {
            matches!(self.face, Face::Glass(_)) || self.cues[line].words != COUNT_IN
        }

        fn get_ready(&mut self) -> bool {
            let low = self.wear.spot()[1] > 0.5;
            if let Face::Neon(sign) = &mut self.face
                && let Some(next) = sign.current().map(|line| line + 1)
                && let Some(cue) = self.cues.get(next).filter(|cue| cue.words != COUNT_IN)
            {
                return sign.prepare(next, &cue.words, low);
            }
            false
        }

        fn draw(&mut self, now: f32, sung: f32) -> bool {
            let size = self.face.size();
            let mut canvas = Canvas {
                pixels: self.window.pixels(),
                width: size[0],
            };
            let changed = self.face.paint(&mut canvas, now, sung);
            let (slide, opacity) = self.face.entrance();
            let [left, top] = corner(self.place.area, size.map(|side| side as f32), self.wear.spot(), self.scale);
            let next = (left, (top + slide).round(), opacity);
            let first = self.placed.is_none();
            let moved = self.placed.replace(next) != Some(next);
            if !moved && changed.is_none() {
                return true;
            }
            let part = changed
                .filter(|_| !first)
                .map(|part| [part.left, part.top, part.right, part.bottom]);
            let part = if first || changed.is_some() { part } else { Some([0, 0, 1, 1]) };
            let fine = self.window.place_part(next.0, next.1, next.2, part);
            if first {
                self.window.show();
            }
            fine
        }

        fn dropped(&mut self) -> Option<[f32; 2]> {
            let (x, y) = self.window.middle()?;
            let [left, top, right, bottom] = self.place.area;
            let share = |at: f32, from: f32, to: f32| ((at - from) / (to - from).max(1.0)).clamp(0.0, 1.0);
            let spot = [share(x, left, right), share(y, top, bottom)];
            self.wear.spot = Some(spot);
            self.placed = None;
            Some(spot)
        }
    }

    enum Aside {
        Sample(isize),
        Note,
        Moving,
    }

    struct Script {
        about: Aside,
        since: Instant,
        cues: Cues,
    }

    impl Script {
        fn sample(about: Aside) -> Self {
            Self {
                about,
                since: Instant::now(),
                cues: Arc::new(cues(&crate::finder::timed_lines(SAMPLE))),
            }
        }

        fn note() -> Self {
            let note = Cue {
                start: 0,
                sung_by: NOTE_LASTS_MS,
                until: NOTE_LASTS_MS,
                words: NOTHING_FOUND.to_owned(),
            };
            Self {
                about: Aside::Note,
                since: Instant::now(),
                cues: Arc::new(vec![note]),
            }
        }

        fn over(&self) -> bool {
            let played = self.since.elapsed().as_millis() as u64;
            match self.about {
                Aside::Sample(window) => played >= SAMPLE_LASTS_MS || unsafe { GetForegroundWindow() } as isize != window,
                Aside::Note => played >= NOTE_LASTS_MS + 600,
                Aside::Moving => false,
            }
        }

        fn at(&self) -> f64 {
            let played = self.since.elapsed().as_secs_f64() * 1000.0;
            match self.about {
                Aside::Moving => played % SAMPLE_LASTS_MS as f64,
                _ => played,
            }
        }
    }

    pub fn run(shared: &Shared, ctx: &egui::Context, music: &Status) {
        let begun = Instant::now();
        let mut shown: Option<Shown> = None;
        let mut script: Option<Script> = None;
        let (mut noted, mut front) = (0, 0);
        let mut last_heard = (0.0, Instant::now());
        while !shared.stop.load(Relaxed) {
            let turn = Instant::now();
            let ring = music.rings();
            let Sheet {
                cues: song,
                number,
                tone,
                missing,
                wear,
            } = shared.sheet.lock().unwrap().clone();
            let own = shared.own.load(Relaxed);
            let asked = shared.trial.swap(0, Relaxed);
            if asked != 0 {
                script = Some(Script::sample(Aside::Sample(asked)));
            }
            if wear.moving && !matches!(&script, Some(script) if matches!(script.about, Aside::Moving)) {
                script = Some(Script::sample(Aside::Moving));
            }
            script = script.filter(|script| !script.over() && (wear.moving || !matches!(script.about, Aside::Moving)));
            let place = Place::wanted(&wear, own);
            if place.is_some() != shared.in_front.swap(place.is_some(), Relaxed) && place.is_some() {
                crate::wake::wake();
            }
            let paused = music.paused();
            let (playing, heard) = music.heard();
            if heard != last_heard.0 {
                last_heard = (heard, turn);
            }
            let stuck = last_heard.1.elapsed() > STUCK_AFTER;
            if missing && playing == number && noted != number && !paused && place.is_some() && script.is_none() {
                noted = number;
                script = Some(Script::note());
            }
            let sample_place = |window: isize| Place::inside(window);
            let (place, cues, now) = match &script {
                Some(script) => {
                    let place = match script.about {
                        Aside::Sample(window) => sample_place(window),
                        _ => place,
                    };
                    (place, script.cues.clone(), script.at())
                }
                None if paused || stuck || playing != number => (None, song.clone(), 0.0),
                None => (place, song.clone(), heard + LEAD_MS),
            };
            let (line, until) = place.map_or((None, None), |_| showing(&cues, now.max(0.0) as u64));
            let suits = |shown: &Shown| place.is_none_or(|place| shown.suits(&place, &cues, &wear));
            if shown
                .as_ref()
                .is_some_and(|shown| !suits(shown) && (shown.face.empty() || wear.moving))
            {
                shown = None;
            }
            if let (Some(place), Some(_), None) = (place, line, &shown) {
                shown = Shown::over(place, &cues, tone, wear);
            }
            let time = begun.elapsed().as_secs_f32();
            let (mut busy, mut quiet) = (false, None);
            if let Some(stage) = &mut shown {
                let same = suits(stage);
                let line = line.filter(|line| same && stage.sings(*line));
                if let Some(place) = place.filter(|_| same) {
                    stage.place = place;
                    (stage.wear.spot, stage.wear.low) = (wear.spot, wear.low);
                }
                if let Face::Glass(glass) = &mut stage.face
                    && same
                    && stage.wear.look == wear.look
                {
                    glass.dress(tone);
                }
                stage.follow(ctx, time, line);
                let sung = line.map_or(1.0, |line| share_sung(&cues[line], now));
                let fine = stage.draw(time, sung);
                busy = stage.face.moving(time);
                if !busy {
                    let more = stage.get_ready();
                    if let Face::Neon(sign) = &stage.face
                        && let Some(line) = line
                    {
                        let whole = (cues[line].sung_by - cues[line].start) as f32;
                        quiet = sign
                            .next_change(sung)
                            .map(|next| Duration::from_millis(((next - sung) * whole) as u64 + 1));
                    }
                    quiet = if more { Some(Duration::from_millis(1)) } else { quiet };
                }
                let window = unsafe { GetForegroundWindow() } as isize;
                if std::mem::replace(&mut front, window) != window {
                    stage.window.raise();
                }
                if !fine || stage.face.empty() && !(same && place.is_some() && line.is_some()) {
                    shown = None;
                }
            }
            answer_messages();
            if let Some(stage) = shown.as_mut().filter(|_| wear.moving) {
                let (dropped, wheel) = take_move();
                let spot = if dropped { stage.dropped() } else { None };
                let size = (wheel != 0).then(|| (wear.size + wheel as f32 / 120.0 * 0.06).clamp(0.0, 1.0));
                if spot.is_some() || size.is_some() {
                    let mut sheet = shared.sheet.lock().unwrap();
                    sheet.wear.spot = spot.or(sheet.wear.spot);
                    sheet.wear.size = size.unwrap_or(sheet.wear.size);
                    *shared.moved.lock().unwrap() = Some(Moved {
                        spot: sheet.wear.spot,
                        size: Some(sheet.wear.size),
                    });
                    drop(sheet);
                    crate::wake::wake();
                }
            }
            if busy {
                next_frame();
                std::thread::sleep(SHORTEST_FRAME.saturating_sub(turn.elapsed()));
                continue;
            }
            if music.paused() && shown.is_none() && script.is_none() {
                shared.in_front.store(false, Relaxed);
                music.wait_for_music(WAIT_FOR_MUSIC);
                continue;
            }
            let idle = if wear.everywhere { LONGEST_REST } else { LOOK_FOR_GAME };
            let rest = match place {
                _ if wear.moving => Duration::from_millis(30),
                _ if script.is_none() && song.is_empty() && shown.is_none() => idle,
                None => LOOK,
                Some(_) => until.map_or(LOOK, |until| LOOK.min(Duration::from_millis(until * 2 / 3 + 1))),
            };
            let rest = quiet.map_or(rest, |quiet| rest.min(quiet));
            if shared.trial.load(Relaxed) == 0 && !shared.stop.load(Relaxed) {
                music.wait_after(ring, rest);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetDesktopWindow, GetWindowLongPtrW, WS_EX_TRANSPARENT, WindowFromPoint,
        };

        fn wear(look: u8) -> Wear {
            Wear {
                look,
                size: 0.33,
                low: false,
                spot: None,
                everywhere: true,
                moving: false,
            }
        }

        const TONE: Tone = Tone {
            tint: Color32::LIGHT_BLUE,
            loose: false,
            cloth: Cloth::Glass,
        };

        #[test]
        fn lines_float_over_a_window_without_taking_clicks_or_focus_and_then_leave() {
            let ctx = egui::Context::default();
            crate::ui::install(&ctx);
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            let desktop = unsafe { GetDesktopWindow() } as isize;
            let before = unsafe { GetForegroundWindow() };
            let cues: Cues = Arc::new(cues(&[(0, "sing along".to_owned()), (2_000, "and again".to_owned())]));
            for look in 0..STYLES.len() as u8 {
                let tone = Tone {
                    cloth: wear(look).cloth(),
                    ..TONE
                };
                let place = Place::inside(desktop).unwrap();
                let mut shown = Shown::over(place, &cues, tone, wear(look)).unwrap();
                assert_eq!(matches!(shown.face, Face::Neon(_)), look == 1);
                shown.follow(&ctx, 0.0, Some(0));
                for step in 0..150 {
                    let time = step as f32 / 60.0;
                    assert!(shown.draw(time, time / 2.0));
                    next_frame();
                }
                assert!(!shown.face.moving(9.0));
                let (left, top, opacity) = shown.placed.unwrap();
                assert_eq!(opacity, 1.0);
                let [width, height] = shown.face.size().map(|side| side as i32);
                let middle = POINT {
                    x: left as i32 + width / 2,
                    y: top as i32 + height / 2,
                };
                assert_ne!(unsafe { WindowFromPoint(middle) }, shown.window.window);
                assert_eq!(unsafe { GetForegroundWindow() }, before);
                assert!(shown.window.pixels().iter().any(|pixel| pixel[3] > 180));
                shown.follow(&ctx, 3.0, None);
                for step in 0..90 {
                    assert!(shown.draw(3.0 + step as f32 / 60.0, 1.0));
                }
                assert!(shown.face.empty());
            }
        }

        #[test]
        fn the_card_only_takes_the_mouse_while_it_is_being_moved() {
            let place = Place::on_screen(0).unwrap();
            let shown = Shown::over(place, &Arc::default(), TONE, wear(0)).unwrap();
            let through = || unsafe { GetWindowLongPtrW(shown.window.window, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT != 0;
            assert!(through());
            shown.window.let_be_moved(true);
            assert!(!through());
            shown.window.let_be_moved(false);
            shown.window.raise();
            assert!(through() && shown.window.middle().is_some());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(lines: &[(u64, &str)]) -> Vec<(u64, String)> {
        lines.iter().map(|(start, words)| (*start, (*words).to_owned())).collect()
    }

    #[test]
    fn breaks_stay_empty_and_long_ones_end_with_a_count_in() {
        let cues = cues(&lines(&[
            (1_000, "one two three"),
            (4_000, "♪"),
            (14_000, "four"),
            (15_000, ""),
            (16_000, "five"),
        ]));
        let words: Vec<&str> = cues.iter().map(|cue| cue.words.as_str()).collect();
        assert_eq!(words, ["one two three", COUNT_IN, "four", "five"]);
        assert_eq!(showing(&cues, 500), (None, Some(500)));
        assert_eq!(showing(&cues, 1_200).0, Some(0));
        assert_eq!(showing(&cues, 9_000), (None, Some(2_400)));
        assert_eq!(showing(&cues, 12_000), (Some(1), Some(2_000)));
        assert_eq!(showing(&cues, 14_000).0, Some(2));
        assert_eq!(showing(&cues, 99_000), (None, None));
        assert_eq!(
            (following(&cues, 0), following(&cues, 1), following(&cues, 3)),
            (None, Some(2), None)
        );
        assert!(cues.iter().all(|cue| cue.start < cue.sung_by && cue.sung_by <= cue.until));
    }

    #[test]
    fn quick_lines_are_sung_before_the_next_one_comes() {
        let cues = cues(&lines(&[
            (0, "a very long line that has to be sung in one second"),
            (1_000, "next"),
            (1_000, "same moment"),
        ]));
        assert_eq!((cues[0].sung_by, cues[0].until), (900, 1_000));
        assert_eq!((share_sung(&cues[0], 450.0), share_sung(&cues[0], 5_000.0)), (0.5, 1.0));
        assert!((0.0..=1.0).contains(&share_sung(&cues[1], 1_000.0)));
        assert_eq!(showing(&cues, 1_000).0, Some(2));
    }

    fn lyrics(synced: bool, words: &[(u64, &str)]) -> Lyrics {
        Lyrics::new(lines(words), synced, "somewhere".to_owned())
    }

    fn worn() -> Wear {
        Wear {
            look: 0,
            size: 0.33,
            low: false,
            spot: None,
            everywhere: true,
            moving: false,
        }
    }

    fn song<'a>(video_id: &'a str, number: u64, lyrics: Option<&'a Lyrics>) -> Song<'a> {
        Song {
            video_id,
            number,
            length_ms: 100_000,
            lyrics,
            nudge_ms: 0,
            missing: false,
            tint: Color32::RED,
        }
    }

    #[test]
    fn only_a_real_change_replaces_the_lines_and_skipping_never_leaves_old_ones() {
        let mut captions = Captions::idle(Status::of_nothing(), worn());
        let now = |captions: &Captions| {
            let sheet = captions.shared.sheet.lock().unwrap();
            (sheet.cues.clone(), sheet.number)
        };
        let words = lyrics(true, &[(1_000, "one"), (2_000, "two")]);
        captions.feed(Some(song("a", 1, Some(&words))));
        let first = now(&captions).0;
        captions.feed(Some(song("a", 1, Some(&words))));
        assert!(first.len() == 2 && Arc::ptr_eq(&first, &now(&captions).0));
        captions.feed(Some(Song {
            tint: Color32::BLUE,
            ..song("a", 1, Some(&words))
        }));
        assert!(Arc::ptr_eq(&first, &now(&captions).0));
        captions.feed(Some(Song {
            nudge_ms: 500,
            ..song("a", 1, Some(&words))
        }));
        assert_eq!(now(&captions).0[0].start, 1_500);
        for number in 2..60 {
            captions.feed(Some(song("b", number, None)));
            assert!(now(&captions).0.is_empty() && now(&captions).1 == number);
        }
        captions.feed(Some(song("b", 60, Some(&words))));
        assert_eq!((now(&captions).0.len(), now(&captions).1), (2, 60));
        captions.feed(None);
        assert_eq!((now(&captions).0.len(), now(&captions).1), (0, 0));
    }

    #[test]
    fn lyrics_without_timing_are_spread_over_the_song() {
        let words = lines(&[(0, "short"), (0, ""), (0, "a line that is a good deal longer"), (0, "end")]);
        let cues = spread(&words, 200_000);
        assert_eq!(cues.len(), 3);
        assert_eq!(cues[0].start, 10_000);
        assert!(cues.windows(2).all(|pair| pair[0].until == pair[1].start));
        assert!(cues[1].until - cues[1].start > 2 * (cues[0].until - cues[0].start));
        assert_eq!(cues[2].until, 188_000);
        assert!(spread(&words, 0).is_empty() && spread(&[], 200_000).is_empty());
    }

    #[test]
    fn nudging_moves_every_line_and_stops_at_the_start() {
        let moved = nudged(&lines(&[(300, "a"), (5_000, "b")]), -500);
        assert_eq!(moved, lines(&[(0, "a"), (4_500, "b")]));
        assert_eq!(nudged(&lines(&[(300, "a")]), 1_000)[0].0, 1_300);
    }

    #[test]
    fn neighbours_are_only_shown_when_they_are_close() {
        let cues = cues(&lines(&[(1_000, "one"), (4_000, "two"), (30_000, "three")]));
        let line = |words: &str| cues.iter().position(|cue| cue.words == words).unwrap();
        assert_eq!(before(&cues, line("one")), None);
        assert_eq!(before(&cues, line("two")), Some(line("one")));
        assert_eq!(before(&cues, line("three")), None);
    }

    #[test]
    fn emoji_and_other_scripts_never_become_boxes() {
        let ctx = egui::Context::default();
        crate::ui::install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        assert_eq!(readable(&ctx, "  hold\u{200d} on\tnow\u{fe0f} "), "hold on now");
        assert_eq!(readable(&ctx, "\u{10ffff}\u{200d}"), PAUSE);
        for line in [
            "",
            " ",
            "\u{10ffff}",
            "👨‍👩‍👧 ok",
            "さくら",
            "مرحبا",
            &"long ".repeat(400),
            &"w".repeat(900),
        ] {
            print_line(&ctx, line, Cloth::Caption, 300.0, 1.5);
        }
    }

    #[test]
    #[ignore = "writes pictures, run it in release"]
    fn show_it() {
        use crate::stage::{Canvas, Stage, WIDEST};
        use std::rc::Rc;
        let folder = std::env::var("SIGN_OUT").unwrap();
        let ctx = egui::Context::default();
        crate::ui::install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let scale = 1.5;
        let songs: [(&str, Color32, bool, Vec<&str>); 6] = [
            (
                "blue",
                Color32::from_rgb(80, 150, 230),
                false,
                vec![
                    "throw the line out past the breakers",
                    "let the evening do the talking",
                    "every light along the harbour",
                ],
            ),
            (
                "red",
                Color32::from_rgb(220, 90, 70),
                false,
                vec![
                    "hey",
                    "a much longer line that has to wrap because somebody kept on singing without taking a breath at all",
                    "さくら さくら 夜の雨",
                ],
            ),
            (
                "grey",
                Color32::from_rgb(150, 150, 150),
                true,
                vec!["first words", "second words here", "third"],
            ),
            (
                "bubble",
                Color32::GRAY,
                false,
                vec![
                    "throw the line out",
                    "let the evening do the talking",
                    "every light along the harbour",
                ],
            ),
            (
                "clean",
                Color32::GRAY,
                false,
                vec![
                    "throw the line out",
                    "let the evening do the talking",
                    "every light along the harbour",
                ],
            ),
            (
                "caption",
                Color32::GRAY,
                false,
                vec![
                    "throw the line out",
                    "let the evening do the talking",
                    "every light along the harbour",
                ],
            ),
        ];
        for (name, tint, loose, words) in songs {
            let cloth = match name {
                "bubble" => Cloth::Bubble,
                "clean" => Cloth::Clean,
                "caption" => Cloth::Caption,
                _ => Cloth::Glass,
            };
            let around = |around: [Option<usize>; 2]| if cloth.alone() { [None; 2] } else { around };
            let mut stage = Stage::new(WIDEST, scale, Tone { tint, loose, cloth });
            let mut pixels = vec![[0_u8; 4]; stage.size[0] * stage.size[1]];
            let width = stage.size[0];
            let prints: Vec<Rc<Print>> = words
                .iter()
                .map(|line| Rc::new(print_line(&ctx, line, cloth, WIDEST, scale)))
                .collect();
            let mut time = 0.0;
            let mut shots = 0;
            let mut run = |stage: &mut Stage, frames: usize, every: usize| {
                for frame in 1..=frames {
                    time += 1.0 / 120.0;
                    stage.paint(
                        &mut Canvas {
                            pixels: &mut pixels,
                            width,
                        },
                        time,
                    );
                    if frame % every == 0 {
                        let (slide, opacity) = stage.entrance();
                        let picture = image::RgbaImage::from_fn(width as u32, stage.size[1] as u32, |x, y| {
                            let [blue, green, red, all] = pixels[y as usize * width + x as usize].map(u32::from);
                            let straight = |ink: u32| (ink * 255 / all.max(1)).min(255) as u8;
                            image::Rgba([straight(red), straight(green), straight(blue), (all as f32 * opacity) as u8])
                        });
                        picture.save(format!("{folder}/{name}-{shots}-{:.0}.png", slide)).unwrap();
                        shots += 1;
                    }
                }
            };
            stage.show(0, around([None, Some(1)]), &mut |line| prints[line].clone());
            run(&mut stage, 140, 140);
            stage.show(1, around([Some(0), Some(2)]), &mut |line| prints[line].clone());
            run(&mut stage, 24, 8);
            run(&mut stage, 160, 160);
        }
    }

    #[test]
    fn the_card_stays_on_the_screen_wherever_it_is_dropped() {
        let area = [0.0, 0.0, 1_920.0, 1_080.0];
        let size = [600.0, 300.0];
        assert_eq!(corner(area, size, [0.5, 0.5], 1.0), [660.0, 390.0]);
        for spot in [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            let [left, top] = corner(area, size, spot, 1.0);
            let middle = [left + 300.0, top + 150.0];
            assert!((110.0..=1_810.0).contains(&middle[0]) && (58.0..=1_022.0).contains(&middle[1]));
        }
        assert_eq!(corner([-1_920.0, 0.0, 0.0, 1_080.0], size, [0.5, 0.5], 1.0), [-1_260.0, 390.0]);
        assert_eq!(corner([0.0, 0.0, 100.0, 60.0], size, [0.9, 0.9], 1.0), [-250.0, -120.0]);
    }
}
