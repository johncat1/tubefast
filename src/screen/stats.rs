use super::shelf::counted;
use super::{Day, Figure, MainWindow, Ranked, Spent, Stats, menus};
use crate::app::{Action, App, Route};
use crate::plugins::{Spending, amount};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::rc::Rc;

const DAYS: u64 = 14;
const SONGS: usize = 10;
const ARTISTS: usize = 6;
const WORTH_SHOWING: u64 = 1_000_000;

fn hours(ms: u64) -> (String, &'static str) {
    match ms / 60_000 {
        1 => ("1".to_owned(), "minute listened"),
        minutes @ 0..60 => (minutes.to_string(), "minutes listened"),
        minutes @ 60..600 => (format!("{:.1}", minutes as f32 / 60.0), "hours listened"),
        minutes => ((minutes / 60).to_string(), "hours listened"),
    }
}

fn short_hours(ms: u64) -> String {
    match ms / 60_000 {
        minutes @ 0..60 => format!("{minutes} min"),
        minutes => format!("{} h {:02}", minutes / 60, minutes % 60),
    }
}

fn since_words(from: u64, now: u64) -> String {
    match now.saturating_sub(from) / 86_400 {
        0 => "Since today".to_owned(),
        1 => "Since yesterday".to_owned(),
        days @ 2..60 => format!("The last {days} days"),
        days => format!("The last {} months", days / 30),
    }
}

fn model<T: Clone + 'static>(rows: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(rows)))
}

fn spent(title: &str, spending: &Spending) -> Option<Spent> {
    let (used, saved) = (spending.used, spending.saved());
    let whole = used + saved;
    (whole >= WORTH_SHOWING).then(|| Spent {
        title: title.into(),
        detail: match (used, saved) {
            (used, 0..WORTH_SHOWING) => format!("{} used", amount(used)),
            (0..WORTH_SHOWING, saved) => format!("About {} saved", amount(saved)),
            (used, saved) => format!("{} used, about {} saved", amount(used), amount(saved)),
        }
        .into(),
        share: used as f32 / whole as f32,
    })
}

fn days(listened: &[u64]) -> Vec<Day> {
    let most = listened.iter().copied().max().unwrap_or(0);
    if most < 60_000 {
        return Vec::new();
    }
    let named = |back: usize| match back {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        back => format!("{back} days ago"),
    };
    let rows = listened.iter().enumerate().map(|(at, ms)| Day {
        share: *ms as f32 / most as f32,
        name: named(listened.len() - 1 - at).into(),
        time: short_hours(*ms).into(),
        best: *ms == most,
    });
    rows.collect()
}

pub fn refresh(app: &App, ui: &MainWindow) {
    let stats = ui.global::<Stats>();
    let diary = &app.diary;
    let any = diary.plays() > 0 || diary.listened_ms() >= 60_000;
    stats.set_any(any);
    if !any {
        return;
    }
    let since = since_words(diary.since(), crate::cache::stamp());
    stats.set_since(format!("{since}, kept only on this computer").into());
    let (listened, unit) = hours(diary.listened_ms());
    let figure = |value: String, name: &str| Figure {
        value: value.into(),
        name: name.into(),
    };
    stats.set_figures(model(vec![
        figure(listened, unit),
        figure(diary.plays().to_string(), "plays"),
        figure(diary.songs().to_string(), "different songs"),
    ]));
    stats.set_days(model(days(&diary.last_days(DAYS))));
    let best = diary.best(SONGS, ARTISTS);
    let now = app.now_playing().map(|song| song.video_id.as_str());
    let songs = best.songs.iter().zip(&best.times).map(|(song, times)| Ranked {
        title: song.title.as_str().into(),
        detail: song.subtitle.as_str().into(),
        cover: app.saved.covers.of(song).into(),
        count: counted(*times as usize, "play").into(),
        playing: now == Some(song.video_id.as_str()),
        ..Ranked::default()
    });
    stats.set_songs(model(songs.collect()));
    let most = best.artists.first().map_or(1, |artist| artist.ms.max(1));
    let artists = best.artists.iter().map(|artist| Ranked {
        title: artist.name.as_str().into(),
        count: short_hours(artist.ms).into(),
        share: artist.ms as f32 / most as f32,
        opens: !artist.browse_id.is_empty(),
        ..Ranked::default()
    });
    stats.set_artists(model(artists.collect()));
    let used = app.saved.data_used.with(&crate::meter::used());
    let data = [spent("On hotspots", &used.on_hotspots()), spent("Everywhere", &used.everywhere())];
    stats.set_data(model(data.into_iter().flatten().collect()));
}

pub fn play(app: &App, at: usize) -> Option<Action> {
    let best = app.diary.best(SONGS, ARTISTS);
    let song = best.songs.get(at)?;
    if app.now_playing().is_some_and(|now| now.video_id == song.video_id) {
        return Some(Action::Toggle);
    }
    Some(Action::Play(best.songs.clone(), at))
}

pub fn artist(app: &App, at: usize) -> Option<Action> {
    let best = app.diary.best(SONGS, ARTISTS);
    let artist = best.artists.get(at)?;
    (!artist.browse_id.is_empty()).then(|| Action::Go(Route::Browse(artist.browse_id.clone())))
}

pub fn menu(app: &App, at: usize) -> Option<menus::Rows> {
    let best = app.diary.best(SONGS, ARTISTS);
    best.songs.get(at).map(|song| menus::song(app, song, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_time_reads_naturally_at_every_size() {
        assert_eq!(hours(0), ("0".to_owned(), "minutes listened"));
        assert_eq!(hours(60_000), ("1".to_owned(), "minute listened"));
        assert_eq!(hours(90 * 60_000), ("1.5".to_owned(), "hours listened"));
        assert_eq!(hours(720 * 60_000), ("12".to_owned(), "hours listened"));
        assert_eq!(short_hours(65 * 60_000), "1 h 05");
        assert_eq!(since_words(0, 86_400 * 3), "The last 3 days");
        assert_eq!(since_words(0, 86_400 * 65), "The last 2 months");
    }

    #[test]
    fn the_day_chart_marks_its_best_day_and_hides_when_empty() {
        assert!(days(&[0, 1000, 0]).is_empty());
        let shown = days(&[0, 600_000, 300_000]);
        assert!(shown[1].best && !shown[2].best);
        assert_eq!((shown[2].name.as_str(), shown[2].share), ("Today", 0.5));
    }
}
