use super::{LyricLine, Lyrics, MainWindow, Stage, tone};
use crate::app::{App, Translation, Words};
use crate::effects::BANDS;
use crate::ytm;
use egui::Color32;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::rc::Rc;
use std::time::{Duration, Instant};

const SHOWN_BANDS: usize = 42;
pub const BAND_FRAME: Duration = Duration::from_millis(50);
const RISE: f32 = 22.0;
const FALL: f32 = 7.0;
const LEVELS: f32 = 64.0;

#[derive(Default)]
struct Shown {
    track: String,
    romanized: bool,
    meaning: usize,
    tapping: bool,
    count: usize,
}

pub struct Singing {
    lines: Rc<VecModel<LyricLine>>,
    bands: Rc<VecModel<f32>>,
    levels: [f32; BANDS],
    stepped: Option<Instant>,
    shown: Shown,
}

pub fn sung(lyrics: &ytm::Lyrics, position: u64) -> Option<usize> {
    lyrics
        .synced
        .then(|| lyrics.lines.iter().rposition(|(start, _)| *start <= position))
        .flatten()
}

fn position(app: &App) -> u64 {
    app.player.heard_ms().saturating_add_signed(-i64::from(app.lyrics_nudge_ms))
}

fn nudge_words(nudge: i32) -> String {
    match nudge {
        0 => "Lyrics out of time?".to_owned(),
        nudge @ ..0 => format!("{:.1} s earlier", -nudge as f32 / 1000.0),
        nudge => format!("{:.1} s later", nudge as f32 / 1000.0),
    }
}

impl Singing {
    pub fn new(ui: &MainWindow) -> Self {
        let singing = Self {
            lines: Rc::default(),
            bands: Rc::new(VecModel::from(vec![0.0; SHOWN_BANDS])),
            levels: [0.0; BANDS],
            stepped: None,
            shown: Shown::default(),
        };
        ui.global::<Lyrics>().set_lines(ModelRc::from(singing.lines.clone()));
        ui.global::<Stage>().set_bands(ModelRc::from(singing.bands.clone()));
        singing
    }

    pub fn forget(&mut self) {
        self.lines.set_vec(Vec::new());
        self.shown = Shown::default();
    }

    pub fn refresh(&mut self, app: &App, ui: &MainWindow) {
        light(app, ui);
        ui.global::<Stage>().set_bands_shown(app.saved.plugins.visualizer && !app.gaming());
        if app.saved.lyrics_open {
            self.show_lyrics(app, ui);
        } else if self.shown.count > 0 {
            self.forget();
        }
    }

    fn show_lyrics(&mut self, app: &App, ui: &MainWindow) {
        let view = ui.global::<Lyrics>();
        let found = app.lyrics.as_ref();
        view.set_state(match found.map(|(_, words)| words) {
            Some(Words::Ready(_)) => 1,
            Some(Words::Missing) => 2,
            Some(Words::Failed) => 3,
            Some(Words::Loading) | None => 0,
        });
        view.set_searching(app.lyrics_searching);
        if view.get_query() != app.lyrics_query.as_str() {
            view.set_query(app.lyrics_query.as_str().into());
        }
        view.set_nudge(nudge_words(app.lyrics_nudge_ms).into());
        view.set_romanized(app.saved.lyrics_romanized);
        view.set_translated(app.saved.lyrics_translated);
        view.set_may_translate(!app.translation_key.is_empty());
        view.set_status(match &app.translation {
            Some((_, _, Translation::Loading)) if app.saved.lyrics_translated => "Translating\u{2026}".into(),
            Some((_, _, Translation::Failed(failure))) if app.saved.lyrics_translated => failure.message().into(),
            _ => "".into(),
        });
        let Some((track, Words::Ready(lyrics))) = found else {
            view.set_may_romanize(false);
            view.set_synced(false);
            view.set_source("".into());
            return self.forget();
        };
        view.set_synced(lyrics.synced);
        view.set_source(lyrics.source.as_str().into());
        view.set_may_romanize(lyrics.romanized.iter().any(Option::is_some));
        view.set_tapping(app.tapping.is_some());
        if let Some(tapping) = &app.tapping {
            view.set_tapped(tapping.next() as i32);
            view.set_tap_count(tapping.lines.len() as i32);
        }
        let meanings = match &app.translation {
            Some((_, _, Translation::Ready(lines))) if app.saved.lyrics_translated && !app.translation_key.is_empty() => Some(lines),
            _ => None,
        };
        let now = Shown {
            track: format!("{track}{}", lyrics.synced),
            romanized: app.saved.lyrics_romanized,
            meaning: meanings.map_or(0, |lines| lines.as_ptr() as usize),
            tapping: app.tapping.is_some(),
            count: lyrics.lines.len(),
        };
        if now.track != self.shown.track {
            view.set_turn(view.get_turn() + 1);
            view.set_current(-1);
        }
        let same = now.track == self.shown.track
            && (now.romanized, now.meaning, now.tapping, now.count)
                == (self.shown.romanized, self.shown.meaning, self.shown.tapping, self.shown.count);
        if !same {
            self.fill(app, lyrics, meanings);
            self.shown = now;
        }
        self.follow(app, ui);
    }

    fn fill(&self, app: &App, lyrics: &ytm::Lyrics, meanings: Option<&Vec<Option<String>>>) {
        if let Some(tapping) = &app.tapping {
            let lines = tapping.lines.iter().map(|line| LyricLine {
                text: line.as_str().into(),
                ..LyricLine::default()
            });
            return self.lines.set_vec(lines.collect::<Vec<_>>());
        }
        let beside = |lines: Option<&Vec<Option<String>>>, at: usize| {
            let line = lines.and_then(|lines| lines.get(at)).and_then(Option::as_deref);
            line.unwrap_or("").into()
        };
        let readings = app.saved.lyrics_romanized.then_some(&lyrics.romanized);
        let lines = lyrics.lines.iter().enumerate().map(|(at, (start, text))| LyricLine {
            text: text.as_str().into(),
            reading: beside(readings, at),
            meaning: beside(meanings, at),
            at: *start as i32,
        });
        self.lines.set_vec(lines.collect::<Vec<_>>());
    }

    pub fn follow(&self, app: &App, ui: &MainWindow) {
        let Some((_, Words::Ready(lyrics))) = &app.lyrics else { return };
        let current = sung(lyrics, position(app)).map_or(-1, |at| at as i32);
        ui.global::<Lyrics>().set_current(current);
    }

    pub fn step_bands(&mut self, app: &App) -> bool {
        let now = Instant::now();
        let elapsed = self
            .stepped
            .replace(now)
            .map_or(0.05, |before| (now - before).as_secs_f32().min(0.1));
        let playing = app.playing() && !app.player.loading();
        let heard = if playing { app.effects.bands() } else { [0.0; BANDS] };
        for (level, target) in self.levels.iter_mut().zip(heard) {
            let speed = if target > *level { RISE } else { FALL };
            *level += (target - *level) * (1.0 - (-speed * elapsed).exp());
        }
        for at in 0..SHOWN_BANDS {
            let place = at as f32 / (SHOWN_BANDS - 1) as f32 * (BANDS - 1) as f32;
            let (band, part) = (place as usize, place.fract());
            let level = egui::lerp(self.levels[band]..=self.levels[(band + 1).min(BANDS - 1)], part);
            let level = (level * level * LEVELS).round() / LEVELS;
            if self.bands.row_data(at) != Some(level) {
                self.bands.set_row_data(at, level);
            }
        }
        let moving = playing || self.levels.iter().any(|level| *level > 0.02);
        if !moving {
            self.stepped = None;
        }
        moving
    }
}

pub fn light(app: &App, ui: &MainWindow) {
    let style = crate::look::style(app.saved.style);
    let cover = app.now_playing().map(|song| app.saved.covers.of(song));
    let tint = cover.and_then(|url| app.art.tint(url));
    let glow = tint.map_or(style.base, |tint| style.base.lerp_to_gamma(calm(tint), 0.42));
    ui.global::<Stage>().set_glow(tone(glow));
}

fn calm(color: Color32) -> Color32 {
    let bright = crate::look::luminance(color);
    if bright > 0.18 {
        color.lerp_to_gamma(Color32::BLACK, ((bright - 0.18) * 1.1).min(0.6))
    } else {
        color
    }
}

pub fn until_next_line(app: &App) -> Option<Duration> {
    let Some((_, Words::Ready(lyrics))) = &app.lyrics else {
        return None;
    };
    let position = position(app);
    let next = sung(lyrics, position).map_or(0, |at| at + 1);
    let (start, _) = lyrics.lines.get(next).filter(|_| lyrics.synced)?;
    Some(Duration::from_millis(start.saturating_sub(position)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_being_sung_is_found_and_plain_lyrics_have_none() {
        let lines = vec![(1000, "one".to_owned()), (2000, "two".to_owned())];
        let timed = ytm::Lyrics::new(lines.clone(), true, String::new());
        assert_eq!(
            [500, 1000, 1999, 9000].map(|at| sung(&timed, at)),
            [None, Some(0), Some(0), Some(1)]
        );
        assert_eq!(sung(&ytm::Lyrics::new(lines, false, String::new()), 9000), None);
    }

    #[test]
    fn a_bright_cover_never_lights_the_page_enough_to_hide_the_words() {
        let base = crate::look::style(0).base;
        for cover in [Color32::WHITE, Color32::YELLOW, Color32::from_rgb(255, 120, 200)] {
            let glow = base.lerp_to_gamma(calm(cover), 0.42);
            let text = crate::look::luminance(crate::look::style(0).text);
            assert!((text + 0.05) / (crate::look::luminance(glow) + 0.05) > 5.5);
        }
    }
}
