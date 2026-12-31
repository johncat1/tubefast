use crate::player::Status;
use crate::popup;
use crate::stage::{Look, Print, ROWS, TEXT_SIZE};
use crate::ytm::PAUSE;
use eframe::egui::{self, Color32};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const EARLY_MS: u64 = 120;
const LOOK: Duration = Duration::from_millis(250);
const LOOK_FOR_GAME: Duration = Duration::from_secs(1);
const WAIT_FOR_MUSIC: Duration = Duration::from_secs(60);
const FRAME: Duration = Duration::from_millis(15);
const LETTER_MS: u64 = 72;
const SHORTEST_SUNG_MS: u64 = 700;
const LINGER_MS: u64 = 2_500;
const LONG_BREAK_MS: u64 = 6_000;
const COUNT_IN_MS: u64 = 2_600;
const COUNT_IN: &str = "•   •   •";
const NEXT_WITHIN_MS: u64 = 5_000;
const DRIFT_ALLOWED_MS: f64 = 180.0;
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

#[derive(Default)]
struct Clock {
    at: Option<f64>,
}

impl Clock {
    fn tick(&mut self, told: u64, passed: Duration) -> f64 {
        let told = told as f64;
        let guess = self.at.map_or(told, |at| at + passed.as_secs_f64() * 1000.0);
        let off = told - guess;
        let at = if off.abs() > DRIFT_ALLOWED_MS { told } else { guess + off * 0.12 };
        *self.at.insert(at)
    }
}

type Cues = Arc<Vec<Cue>>;

#[derive(Clone)]
struct Sheet {
    cues: Cues,
    low: bool,
    look: Look,
}

struct Shared {
    stop: AtomicBool,
    in_game: AtomicBool,
    trial: AtomicIsize,
    sheet: Mutex<Sheet>,
    bell: Condvar,
}

pub struct Captions {
    shared: Arc<Shared>,
    music: Status,
    fed: Option<(String, usize)>,
}

impl Captions {
    fn idle(music: Status) -> Self {
        let sheet = Sheet {
            cues: Arc::default(),
            low: false,
            look: Look::of(0, Color32::WHITE),
        };
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            in_game: AtomicBool::new(false),
            trial: AtomicIsize::new(0),
            sheet: Mutex::new(sheet),
            bell: Condvar::new(),
        });
        Self { shared, music, fed: None }
    }

    pub fn start(ctx: egui::Context, music: Status) -> Self {
        let captions = Self::idle(music);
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
        self.shared.in_game.load(Relaxed)
    }

    pub fn try_over(&self, window: isize) {
        self.shared.trial.store(window, Relaxed);
        self.wake();
    }

    fn wake(&self) {
        self.shared.bell.notify_all();
        self.music.stop_waiting();
    }

    pub fn dress(&self, low: bool, style: u8, accent: Color32) {
        let look = Look::of(style, accent);
        let mut sheet = self.shared.sheet.lock().unwrap();
        if (sheet.low, sheet.look) != (low, look) {
            (sheet.low, sheet.look) = (low, look);
            self.shared.bell.notify_all();
        }
    }

    pub fn feed(&mut self, song: Option<(&str, &[(u64, String)])>) {
        let known = self.fed.as_ref().map(|(id, count)| (id.as_str(), *count));
        if known == song.map(|(id, lines)| (id, lines.len())) {
            return;
        }
        self.fed = song.map(|(id, lines)| (id.to_owned(), lines.len()));
        self.shared.sheet.lock().unwrap().cues = Arc::new(song.map_or(Vec::new(), |(_, lines)| cues(lines)));
        self.shared.bell.notify_all();
    }
}

impl Drop for Captions {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.wake();
    }
}

pub fn print_line(ctx: &egui::Context, line: &str, widest: f32, scale: f32) -> Print {
    let font = crate::ui::caption_font(TEXT_SIZE);
    Print::of(&popup::lettering(ctx, line, font, scale, widest, ROWS), scale)
}

#[cfg(windows)]
mod native {
    use super::*;
    use crate::popup::native::{Sheet as Window, answer_messages, inside_of, next_frame, scale_of};
    use crate::stage::{Canvas, Stage, WIDEST};
    use std::rc::Rc;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    struct Shown {
        window: Window,
        stage: Stage,
        cues: Cues,
        scale: f32,
        widest: f32,
        placed: Option<(f32, f32)>,
    }

    impl Shown {
        fn over(game: isize, cues: &Cues, look: Look) -> Option<Self> {
            let scale = scale_of(game);
            let area = inside_of(game as HWND)?;
            let widest = WIDEST.min((area.right - area.left) * 0.8 / scale).max(80.0);
            let stage = Stage::new(widest, scale, look);
            let window = Window::blank(stage.size)?;
            window.keep_out_of_captures();
            Some(Self {
                window,
                stage,
                cues: cues.clone(),
                scale,
                widest,
                placed: None,
            })
        }

        fn follow(&mut self, ctx: &egui::Context, now: f32, line: Option<usize>) {
            if line == self.stage.current() {
                return;
            }
            let Some(line) = line else {
                self.stage.hide(now);
                return;
            };
            let (cues, scale, widest) = (self.cues.clone(), self.scale, self.widest);
            let mut print = |line: usize| Rc::new(print_line(ctx, &cues[line].words, widest, scale));
            self.stage.show(now, line, following(&cues, line), &mut print);
        }

        fn draw(&mut self, game: isize, low: bool, now: f32, sung: f32) -> bool {
            let Some(area) = inside_of(game as HWND) else { return false };
            let (width, height) = (self.stage.size[0] as f32, self.stage.size[1] as f32);
            let left = ((area.left + area.right - width) / 2.0).round();
            let tall = area.bottom - area.top;
            let top = if low {
                (area.bottom - tall * 0.2 - height).round()
            } else {
                (area.top + tall * 0.07).round()
            };
            let width = self.stage.size[0];
            let mut canvas = Canvas {
                pixels: self.window.pixels(),
                width,
            };
            let changed = self.stage.paint(&mut canvas, now, sung);
            let first = self.placed.is_none();
            let moved = self.placed.replace((left, top)) != Some((left, top));
            let part = changed
                .filter(|_| !moved)
                .map(|part| [part.left, part.top, part.right, part.bottom]);
            let fine = !moved && changed.is_none() || self.window.place_part(left, top, part);
            if first {
                self.window.show();
            }
            fine
        }
    }

    pub fn run(shared: &Shared, ctx: &egui::Context, music: &Status) {
        let begun = Instant::now();
        let mut shown: Option<Shown> = None;
        let (mut clock, mut last_turn) = (Clock::default(), Instant::now());
        let mut trial: Option<(isize, Instant, Cues)> = None;
        let mut over = 0;
        while !shared.stop.load(Relaxed) {
            let Sheet { cues: song, low, look } = shared.sheet.lock().unwrap().clone();
            let asked = shared.trial.swap(0, Relaxed);
            if asked != 0 {
                let sample = Arc::new(cues(&crate::finder::timed_lines(SAMPLE)));
                trial = Some((asked, Instant::now(), sample));
            }
            trial = trial.filter(|(window, since, _)| {
                since.elapsed().as_millis() < u128::from(SAMPLE_LASTS_MS) && unsafe { GetForegroundWindow() } as isize == *window
            });
            let game = crate::game::window_in_front();
            if game.is_some() != shared.in_game.swap(game.is_some(), Relaxed) && game.is_some() {
                crate::wake::wake();
            }
            let passed = last_turn.elapsed();
            last_turn = Instant::now();
            let (window, cues, now) = match &trial {
                Some((window, since, sample)) => (Some(*window), sample.clone(), since.elapsed().as_secs_f64() * 1000.0),
                None if music.paused() || game.is_none() => {
                    clock = Clock::default();
                    (None, song.clone(), 0.0)
                }
                None => (game, song.clone(), clock.tick(music.position_ms(), passed) + EARLY_MS as f64),
            };
            let (line, until) = window.map_or((None, None), |_| showing(&cues, now as u64));
            if shown
                .as_ref()
                .is_some_and(|shown| !Arc::ptr_eq(&shown.cues, &cues) && shown.stage.empty())
            {
                shown = None;
            }
            if let (Some(window), Some(_), None) = (window, line, &shown) {
                over = window;
                shown = Shown::over(window, &cues, look);
            }
            let time = begun.elapsed().as_secs_f32();
            let mut busy = false;
            if let Some(stage) = &mut shown {
                let same = Arc::ptr_eq(&stage.cues, &cues) && window.is_none_or(|window| window == over);
                stage.stage.dress(look);
                stage.follow(ctx, time, line.filter(|_| same));
                let sung = line.filter(|_| same).map_or(1.0, |line| share_sung(&cues[line], now));
                let fine = stage.draw(over, low, time, sung);
                busy = stage.stage.moving(time) || line.is_some() && sung < 1.0;
                if !fine || stage.stage.empty() {
                    shown = None;
                }
            }
            answer_messages();
            if busy {
                next_frame();
                std::thread::sleep(FRAME.saturating_sub(last_turn.elapsed()));
                continue;
            }
            if music.paused() && shown.is_none() && trial.is_none() {
                shared.in_game.store(false, Relaxed);
                music.wait_for_music(WAIT_FOR_MUSIC);
                continue;
            }
            let rest = match window {
                None => LOOK_FOR_GAME,
                Some(_) if cues.is_empty() => LOOK_FOR_GAME,
                Some(_) => until.map_or(LOOK, |until| LOOK.min(Duration::from_millis(until * 2 / 3 + 5))),
            };
            let sheet = shared.sheet.lock().unwrap();
            let same = Arc::ptr_eq(&sheet.cues, &song) && (sheet.low, sheet.look) == (low, look);
            if same && shared.trial.load(Relaxed) == 0 && !shared.stop.load(Relaxed) {
                drop(shared.bell.wait_timeout(sheet, rest));
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetDesktopWindow, WindowFromPoint};

        #[test]
        fn lines_float_over_a_window_without_taking_clicks_or_focus_and_then_leave() {
            let ctx = egui::Context::default();
            crate::ui::install(&ctx);
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            let desktop = unsafe { GetDesktopWindow() } as isize;
            let before = unsafe { GetForegroundWindow() };
            let cues: Cues = Arc::new(cues(&[(0, "sing along".to_owned()), (2_000, "and again".to_owned())]));
            let mut shown = Shown::over(desktop, &cues, Look::of(0, Color32::LIGHT_BLUE)).unwrap();
            shown.follow(&ctx, 0.0, Some(0));
            for step in 0..80 {
                let time = step as f32 / 60.0;
                assert!(shown.draw(desktop, false, time, time / 2.0));
                next_frame();
            }
            assert!(!shown.stage.moving(1.5));
            let (left, top) = shown.placed.unwrap();
            let [width, height] = shown.stage.size.map(|side| side as i32);
            let middle = POINT {
                x: left as i32 + width / 2,
                y: top as i32 + height / 2,
            };
            assert_ne!(unsafe { WindowFromPoint(middle) }, shown.window.window);
            assert_eq!(unsafe { GetForegroundWindow() }, before);
            assert!(shown.window.pixels().iter().any(|pixel| pixel[3] == 255));
            shown.follow(&ctx, 2.0, None);
            assert!(shown.draw(desktop, false, 3.0, 1.0));
            assert!(shown.stage.empty());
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

    #[test]
    fn the_clock_runs_smoothly_between_reports_and_jumps_on_a_seek() {
        let (mut clock, mut last) = (Clock::default(), 0.0);
        for frame in 0..120_u64 {
            let now = clock.tick(frame * 16 / 50 * 50, Duration::from_millis(16));
            assert!(now >= last && (now - last) < 24.0, "{last} {now}");
            last = now;
        }
        assert_eq!(clock.tick(60_000, Duration::from_millis(16)), 60_000.0);
    }

    #[test]
    fn only_a_new_song_replaces_the_lines() {
        let mut captions = Captions::idle(Status::of_nothing());
        let lines = lines(&[(1_000, "one"), (2_000, "two")]);
        captions.feed(Some(("a", &lines)));
        let first = captions.shared.sheet.lock().unwrap().cues.clone();
        captions.feed(Some(("a", &lines)));
        assert!(first.len() == 2 && Arc::ptr_eq(&first, &captions.shared.sheet.lock().unwrap().cues));
        captions.feed(None);
        assert!(captions.shared.sheet.lock().unwrap().cues.is_empty());
    }
}
