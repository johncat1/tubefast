use crate::player::Status;
use crate::popup::{self, Card};
use crate::ytm::PAUSE;
use eframe::egui::{self, Color32, ColorImage};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

const EARLY_MS: u64 = 120;
const LONGEST_SHOWN_MS: u64 = 9_000;
const LOOK: Duration = Duration::from_millis(250);
const LOOK_FOR_GAME: Duration = Duration::from_secs(1);
const WAIT_FOR_MUSIC: Duration = Duration::from_secs(60);
const FADE: f32 = 0.18;
const RISE: f32 = 7.0;
const TEXT_SIZE: f32 = 23.0;
const WIDEST: f32 = 640.0;
const ROWS: usize = 2;
const GLOW: f32 = 5.0;

type Lines = Arc<Vec<(u64, String)>>;

#[derive(Clone, Default)]
struct Sheet {
    lines: Lines,
    low: bool,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    in_game: AtomicBool,
    sheet: Mutex<Sheet>,
    bell: Condvar,
}

pub struct Captions {
    shared: Arc<Shared>,
    music: Status,
    fed: Option<(String, usize)>,
}

impl Captions {
    pub fn start(ctx: egui::Context, music: Status) -> Self {
        let shared = Arc::new(Shared::default());
        #[cfg(windows)]
        {
            let (shared, music) = (shared.clone(), music.clone());
            crate::guard::run_apart(crate::guard::Part::Lyrics, move || native::run(&shared, &ctx, &music));
        }
        #[cfg(not(windows))]
        drop(ctx);
        Self { shared, music, fed: None }
    }

    pub fn wanted(&self) -> bool {
        self.shared.in_game.load(Relaxed)
    }

    pub fn set_low(&self, low: bool) {
        self.shared.sheet.lock().unwrap().low = low;
        self.shared.bell.notify_all();
    }

    pub fn feed(&mut self, song: Option<(&str, &[(u64, String)])>) {
        let known = self.fed.as_ref().map(|(id, count)| (id.as_str(), *count));
        if known == song.map(|(id, lines)| (id, lines.len())) {
            return;
        }
        self.fed = song.map(|(id, lines)| (id.to_owned(), lines.len()));
        self.shared.sheet.lock().unwrap().lines = Arc::new(song.map_or(Vec::new(), |(_, lines)| lines.to_vec()));
        self.shared.bell.notify_all();
    }
}

impl Drop for Captions {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.shared.bell.notify_all();
        self.music.stop_waiting();
    }
}

fn sung(lines: &[(u64, String)], position_ms: u64) -> (Option<usize>, Option<u64>) {
    let now = position_ms + EARLY_MS;
    let next = lines.partition_point(|(start, _)| *start <= now);
    let until = lines.get(next).map(|(start, _)| start - now);
    let Some(at) = next.checked_sub(1) else {
        return (None, until);
    };
    let (start, words) = &lines[at];
    let words = words.trim();
    let shown_for = now - start;
    if words.is_empty() || words == PAUSE || shown_for >= LONGEST_SHOWN_MS {
        return (None, until);
    }
    let gone = LONGEST_SHOWN_MS - shown_for;
    (Some(at), Some(until.map_or(gone, |until| until.min(gone))))
}

fn blurred(ink: &[f32], [width, height]: [usize; 2], reach: usize) -> Vec<f32> {
    let share = 1.0 / (2 * reach + 1) as f32;
    let sweep = |from: &[f32], count: usize, length: usize, step: usize, skip: usize| {
        let mut to = vec![0.0; from.len()];
        for line in 0..count {
            let at = |place: usize| line * skip + place * step;
            let mut sum: f32 = (0..reach.min(length)).map(|place| from[at(place)]).sum();
            for place in 0..length {
                if place + reach < length {
                    sum += from[at(place + reach)];
                }
                if place > reach {
                    sum -= from[at(place - reach - 1)];
                }
                to[at(place)] = sum * share;
            }
        }
        to
    };
    let across = sweep(ink, height, width, 1, width);
    sweep(&across, width, height, width, 1)
}

fn caption(words: &ColorImage, scale: f32) -> Card {
    let pad = (GLOW * 2.4 * scale).ceil() as usize;
    let size = [words.width() + pad * 2, words.height() + pad * 2];
    let mut ink = vec![0.0; size[0] * size[1]];
    for y in 0..words.height() {
        for x in 0..words.width() {
            ink[(y + pad) * size[0] + x + pad] = f32::from(words[(x, y)].a()) / 255.0;
        }
    }
    let reach = ((GLOW * scale * 0.5).round() as usize).max(1);
    let soft = blurred(&blurred(&ink, size, reach), size, reach);
    let pixels = soft
        .iter()
        .zip(&ink)
        .map(|(glow, ink)| {
            let shade = Color32::from_black_alpha(((glow * 2.6).min(0.78) * 255.0) as u8);
            shade.blend(Color32::WHITE.gamma_multiply(*ink))
        })
        .collect();
    Card { size, pixels }
}

fn draw(ctx: &egui::Context, line: &str, widest: f32, scale: f32) -> Card {
    let font = crate::ui::caption_font(TEXT_SIZE);
    let words = popup::lettering(ctx, line.trim(), font, scale, widest, ROWS);
    caption(&words, scale)
}

fn opacity(shown_for: f32, leaving_for: Option<f32>) -> f32 {
    let arrived = (shown_for / FADE).clamp(0.0, 1.0);
    arrived * (1.0 - (leaving_for.unwrap_or(0.0) / FADE).clamp(0.0, 1.0))
}

#[cfg(windows)]
mod native {
    use super::{FADE, LOOK, LOOK_FOR_GAME, Lines, RISE, Shared, Sheet as Wanted, WAIT_FOR_MUSIC, WIDEST, draw, opacity, sung};
    use crate::player::Status;
    use crate::popup::native::{Sheet, answer_messages, inside_of, next_frame, scale_of};
    use eframe::egui;
    use std::sync::Arc;
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::HWND;

    struct Shown {
        sheet: Sheet,
        size: [usize; 2],
        lines: Lines,
        line: usize,
        since: Instant,
        leaving: Option<Instant>,
        placed: Option<(f32, f32, f32)>,
    }

    impl Shown {
        fn of(ctx: &egui::Context, game: isize, lines: &Lines, line: usize) -> Option<Self> {
            let scale = scale_of(game);
            let area = inside_of(game as HWND)?;
            let widest = WIDEST.min((area.right - area.left) * 0.8 / scale).max(80.0);
            let card = draw(ctx, &lines[line].1, widest, scale);
            let sheet = Sheet::new(&card)?;
            sheet.keep_out_of_captures();
            Some(Self {
                sheet,
                size: card.size,
                lines: lines.clone(),
                line,
                since: Instant::now(),
                leaving: None,
                placed: None,
            })
        }

        fn settle(&mut self, game: isize, low: bool) -> bool {
            let level = opacity(
                self.since.elapsed().as_secs_f32(),
                self.leaving.map(|since| since.elapsed().as_secs_f32()),
            );
            if self.leaving.is_some() && level <= 0.0 {
                return false;
            }
            let Some(area) = inside_of(game as HWND) else { return false };
            let (width, height) = (self.size[0] as f32, self.size[1] as f32);
            let left = (area.left + area.right - width) / 2.0;
            let tall = area.bottom - area.top;
            let rest = if low {
                area.bottom - tall * 0.22 - height
            } else {
                area.top + tall * 0.1
            };
            let rise = if self.leaving.is_some() {
                0.0
            } else {
                (1.0 - level) * RISE * scale_of(game)
            };
            let place = (left.round(), (rest + rise).round(), level);
            if self.placed == Some(place) {
                return true;
            }
            let first = self.placed.replace(place).is_none();
            let placed = self.sheet.place(place.0, place.1, level);
            if first {
                self.sheet.show();
            }
            placed
        }

        fn moving(&self) -> bool {
            self.leaving.is_some() || self.since.elapsed().as_secs_f32() < FADE || self.placed.is_none_or(|(_, _, level)| level < 1.0)
        }
    }

    pub fn run(shared: &Shared, ctx: &egui::Context, music: &Status) {
        let mut shown: Vec<Shown> = Vec::new();
        let mut last_game = 0;
        while !shared.stop.load(Relaxed) {
            let Wanted { lines, low } = shared.sheet.lock().unwrap().clone();
            let game = crate::game::window_in_front();
            if game.is_some() != shared.in_game.swap(game.is_some(), Relaxed) && game.is_some() {
                crate::wake::wake();
            }
            let (line, until) = if music.paused() || game.is_none() {
                (None, None)
            } else {
                sung(&lines, music.position_ms())
            };
            for old in &mut shown {
                if old.leaving.is_none() && !(line == Some(old.line) && Arc::ptr_eq(&old.lines, &lines)) {
                    old.leaving = Some(Instant::now());
                }
            }
            if let (Some(game), Some(line)) = (game, line)
                && shown.iter().all(|old| old.leaving.is_some())
            {
                shown.extend(Shown::of(ctx, game, &lines, line));
            }
            last_game = game.unwrap_or(last_game);
            shown.retain_mut(|sheet| sheet.settle(last_game, low));
            answer_messages();
            if shown.iter().any(Shown::moving) {
                next_frame();
                continue;
            }
            if music.paused() && shown.is_empty() {
                shared.in_game.store(false, Relaxed);
                music.wait_for_music(WAIT_FOR_MUSIC);
                continue;
            }
            let rest = match game {
                None => LOOK_FOR_GAME,
                Some(_) if lines.is_empty() => LOOK_FOR_GAME,
                Some(_) => until.map_or(LOOK, |until| LOOK.min(Duration::from_millis(until * 2 / 3 + 5))),
            };
            let sheet = shared.sheet.lock().unwrap();
            if Arc::ptr_eq(&sheet.lines, &lines) && sheet.low == low && !shared.stop.load(Relaxed) {
                drop(shared.bell.wait_timeout(sheet, rest));
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetDesktopWindow, GetForegroundWindow, WindowFromPoint};

        #[test]
        fn a_line_floats_over_a_window_without_taking_clicks_or_focus_and_then_leaves() {
            let ctx = egui::Context::default();
            crate::ui::install(&ctx);
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            let desktop = unsafe { GetDesktopWindow() } as isize;
            let before = unsafe { GetForegroundWindow() };
            let lines: Lines = Arc::new(vec![(0, "sing along".to_owned())]);
            let mut shown = Shown::of(&ctx, desktop, &lines, 0).unwrap();
            while shown.moving() {
                assert!(shown.settle(desktop, false));
                next_frame();
            }
            let (left, top, level) = shown.placed.unwrap();
            assert_eq!(level, 1.0);
            let middle = POINT {
                x: left as i32 + shown.size[0] as i32 / 2,
                y: top as i32 + shown.size[1] as i32 / 2,
            };
            assert_ne!(unsafe { WindowFromPoint(middle) }, shown.sheet.window);
            assert_eq!(unsafe { GetForegroundWindow() }, before);
            shown.leaving = Some(Instant::now());
            std::thread::sleep(Duration::from_secs_f32(FADE * 1.5));
            assert!(!shown.settle(desktop, false));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines() -> Vec<(u64, String)> {
        [(1_000, "one"), (4_000, "♪"), (8_000, "two"), (30_000, "three")]
            .map(|(start, words)| (start, words.to_owned()))
            .to_vec()
    }

    #[test]
    fn the_line_being_sung_is_shown_and_breaks_stay_empty() {
        let lines = lines();
        assert_eq!(sung(&lines, 0), (None, Some(880)));
        assert_eq!(sung(&lines, 880), (Some(0), Some(3_000)));
        assert_eq!(sung(&lines, 5_000), (None, Some(2_880)));
        assert_eq!(sung(&lines, 8_000).0, Some(2));
        assert_eq!(sung(&lines, 20_000), (None, Some(9_880)));
        assert_eq!(sung(&lines, 31_000).0, Some(3));
        assert_eq!(sung(&lines, 60_000), (None, None));
        assert_eq!(sung(&[], 5), (None, None));
    }

    #[test]
    fn words_are_white_with_a_dark_glow_and_clear_edges() {
        let words = ColorImage::filled([40, 12], Color32::WHITE);
        for scale in [1.0, 1.5, 2.0] {
            let card = caption(&words, scale);
            let [width, height] = card.size;
            assert_eq!(card.pixels.len(), width * height);
            assert_eq!(card.pixels[0], Color32::TRANSPARENT);
            assert_eq!(card.pixels[height / 2 * width + width / 2], Color32::WHITE);
            let beside = card.pixels[height / 2 * width + (width - 40) / 2 - 2];
            assert!(beside.r() == 0 && beside.a() > 60, "{beside:?}");
        }
    }

    #[test]
    fn a_line_fades_in_and_out() {
        assert_eq!(opacity(0.0, None), 0.0);
        assert_eq!(opacity(FADE, None), 1.0);
        assert!((opacity(FADE, Some(FADE / 2.0)) - 0.5).abs() < 1e-6);
        assert_eq!(opacity(5.0, Some(FADE)), 0.0);
    }

    #[test]
    fn only_a_new_song_replaces_the_lines() {
        let mut captions = Captions {
            shared: Arc::default(),
            music: Status::of_nothing(),
            fed: None,
        };
        let lines = lines();
        captions.feed(Some(("a", &lines)));
        let first = captions.shared.sheet.lock().unwrap().lines.clone();
        captions.feed(Some(("a", &lines)));
        assert!(Arc::ptr_eq(&first, &captions.shared.sheet.lock().unwrap().lines));
        captions.feed(None);
        assert!(captions.shared.sheet.lock().unwrap().lines.is_empty());
    }
}
