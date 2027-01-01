use super::shelf::{self, Shelf};
use super::strip::{Plan, What};
use super::{Cell, Hero, LineKind};
use crate::app::{App, Load, Route};
use crate::icons as icon;
use crate::pins;
use crate::ytm::{Item, Layout, Page, Section};
use std::collections::HashSet;

pub const ROW: f32 = 56.0;
const TILE_LEAST: f32 = 158.0;
const TILE_GAP: f32 = 24.0;
const TILE_WORDS: f32 = 54.0;
const CHIP_LEAST: f32 = 270.0;
const CHIP_GAP: f32 = 14.0;
const CHIP_ROWS: usize = 2;
const CHIP: f32 = 68.0;
const HERO: f32 = 216.0;
const HEADING: f32 = 42.0;
const NAMED_HEADING: f32 = 54.0;
const LARGE_HEADING: f32 = 60.0;
const LIKENESS: &str = "More like ";
const FOOT: f32 = 48.0;
const GHOST_ROWS: usize = 8;

#[derive(Default)]
pub struct Opened(pub HashSet<(Route, usize)>);

pub fn columns(width: f32, least: f32, gap: f32) -> (usize, f32) {
    let count = (((width + gap) / (least + gap)) as usize).max(1);
    (count, (width - gap * (count - 1) as f32) / count as f32)
}

pub fn dimmed(app: &App) -> Option<&Route> {
    let route = app.route();
    let loading = matches!(app.pages.get(route), Some(Load::Loading));
    app.stale_results
        .as_ref()
        .filter(|earlier| matches!(route, Route::Search(_)) && loading && matches!(app.pages.get(earlier), Some(Load::Ready(_))))
}

pub fn shown_page(app: &App) -> Option<&Page> {
    match app.pages.get(dimmed(app).unwrap_or(app.route())) {
        Some(Load::Ready(page)) => Some(page),
        _ => None,
    }
}

pub fn items<'a>(app: &'a App, shelf: &'a Shelf, section: usize) -> &'a [Item] {
    match app.route() {
        Route::Library => shelf.lists.get(section).map_or(&[], Vec::as_slice),
        Route::Liked => &app.saved.liked,
        Route::Recent => &app.saved.recent,
        _ => shown_page(app)
            .and_then(|page| page.sections.get(section))
            .map_or(&[], |section| &section.items),
    }
}

pub fn header(app: &App) -> Option<Item> {
    match app.route() {
        Route::Liked => Some(Item {
            title: "Liked songs".to_owned(),
            browse_id: pins::LIKED.to_owned(),
            ..Item::default()
        }),
        Route::Recent => Some(Item {
            title: "Recently played".to_owned(),
            ..Item::default()
        }),
        _ => shown_page(app)?.header.clone(),
    }
}

pub fn songs(app: &App) -> Vec<Item> {
    match app.route() {
        Route::Liked => app.saved.liked.clone(),
        Route::Recent => app.saved.recent.clone(),
        Route::Library => shelf::list_of(app),
        _ => shown_page(app).map(Page::songs).unwrap_or_default(),
    }
}

fn offline_words(pinned: Option<(usize, usize)>) -> (String, String, f32) {
    match pinned {
        None => (
            "Pin offline".to_owned(),
            "Save these songs so they play without data".to_owned(),
            -1.0,
        ),
        Some((saved, all)) if saved == all => ("Offline".to_owned(), "Every song is saved. Click to unpin".to_owned(), 1.0),
        Some((saved, all)) => (
            format!("{saved} of {all} offline"),
            format!("{saved} of {all} saved. Click to unpin"),
            (saved as f32 / all.max(1) as f32).min(0.99),
        ),
    }
}

pub fn hero(app: &App, item: &Item, symbol: &'static str, playable: bool) -> Hero {
    let own = symbol.is_empty();
    let pinned = app.pin_progress.get(&item.browse_id).copied();
    let keepable = app.songs.is_some() && playable && !item.is_artist && !item.browse_id.is_empty();
    let (offline, offline_hint, offline_part) = offline_words(pinned);
    Hero {
        title: item.title.as_str().into(),
        detail: item.subtitle.as_str().into(),
        credit: item.extra.as_str().into(),
        cover: app.saved.covers.of(item).into(),
        symbol: symbol.into(),
        round: item.is_artist,
        playable,
        keepable,
        saved: app.saved.pinned.iter().any(|saved| saved.browse_id == item.browse_id),
        pinned: app.saved.sidebar.shows_in_sidebar(&item.browse_id),
        shareable: own,
        clearable: *app.route() == Route::Recent && playable,
        offline: offline.into(),
        offline_hint: offline_hint.into(),
        offline_part,
    }
}

pub fn plan(app: &App, width: f32, opened: &Opened) -> (Plan, Shelf) {
    let mut plan = Plan::default();
    let mut kept = Shelf::default();
    plan.space(26.0);
    match app.route() {
        Route::Liked => {
            let empty = ["No liked songs yet", "Tap the heart on any track to keep it here."];
            own_list(app, &mut plan, icon::HEART, &app.saved.liked, empty);
        }
        Route::Recent => {
            let empty = ["Nothing played yet", "Tracks you listen to are remembered here."];
            own_list(app, &mut plan, icon::CLOCK_COUNTER_CLOCKWISE, &app.saved.recent, empty);
        }
        Route::Library => kept = shelf::plan(app, width, &mut plan),
        _ => remote_page(app, width, opened, &mut plan),
    }
    plan.space(FOOT);
    (plan, kept)
}

fn own_list(app: &App, plan: &mut Plan, symbol: &'static str, songs: &[Item], [title, detail]: [&str; 2]) {
    let item = Item {
        subtitle: if songs.len() == 1 {
            "1 song".to_owned()
        } else {
            format!("{} songs", songs.len())
        },
        ..header(app).unwrap_or_default()
    };
    let hero = hero(app, &item, symbol, !songs.is_empty());
    plan.add(LineKind::Hero, HERO, (1, 0.0), What::Hero(Box::new(hero)));
    plan.space(26.0);
    if songs.is_empty() {
        message(plan, symbol, title, detail, "");
    }
    rows(plan, 0, 0, songs.len(), false);
}

pub fn message(plan: &mut Plan, symbol: &'static str, title: &str, detail: &str, action: &'static str) {
    let what = What::Message {
        symbol,
        title: title.to_owned(),
        detail: detail.to_owned(),
        action,
    };
    plan.add(LineKind::Message, 230.0, (1, 0.0), what);
}

pub fn rows(plan: &mut Plan, section: usize, from: usize, count: usize, numbered: bool) {
    for at in from..from + count {
        let what = What::Items {
            section,
            from: at,
            count: 1,
            numbered,
        };
        plan.add(LineKind::Row, ROW, (1, 0.0), what);
    }
}

pub fn tiles(plan: &mut Plan, width: f32, section: usize, from: usize, count: usize) {
    let (across, side) = columns(width, TILE_LEAST, TILE_GAP);
    for at in (from..from + count).step_by(across) {
        let what = What::Items {
            section,
            from: at,
            count: across.min(from + count - at),
            numbered: false,
        };
        plan.add(LineKind::Tiles, side + TILE_WORDS + 18.0, (across, TILE_GAP), what);
    }
}

fn chips(plan: &mut Plan, width: f32, section: usize, from: usize, count: usize) {
    let (across, _) = columns(width, CHIP_LEAST, CHIP_GAP);
    for at in (from..from + count).step_by(across) {
        let what = What::Items {
            section,
            from: at,
            count: across.min(from + count - at),
            numbered: false,
        };
        plan.add(LineKind::Chips, CHIP, (across, CHIP_GAP), what);
        plan.space(CHIP_GAP);
    }
}

fn ghosts(plan: &mut Plan, width: f32, tiled: bool) {
    if tiled {
        let (across, side) = columns(width, TILE_LEAST, TILE_GAP);
        for _ in 0..3 {
            plan.add(LineKind::GhostTiles, side + TILE_WORDS + 24.0, (across, TILE_GAP), What::Ghost);
        }
    } else {
        for _ in 0..GHOST_ROWS {
            plan.add(LineKind::GhostRows, ROW, (1, 0.0), What::Ghost);
        }
    }
}

fn remote_page(app: &App, width: f32, opened: &Opened, plan: &mut Plan) {
    let route = app.route();
    let query = match dimmed(app).unwrap_or(route) {
        Route::Search(query) => Some(query.as_str()),
        _ => None,
    };
    let page = match (shown_page(app), app.pages.get(route)) {
        (Some(page), _) => page,
        (None, Some(Load::Failed(problem))) => {
            return message(plan, icon::WARNING_CIRCLE, "This page did not load", problem, "Try again");
        }
        _ => return ghosts(plan, width, !matches!(route, Route::Browse(_))),
    };
    if let Some(header) = &page.header {
        let playable = page.sections.iter().flat_map(|section| &section.items).any(Item::is_song);
        let hero = hero(app, header, "", playable);
        plan.add(LineKind::Hero, HERO, (1, 0.0), What::Hero(Box::new(hero)));
    }
    if let (true, Some(query)) = (page.sections.is_empty(), query) {
        let title = format!("Nothing found for \"{query}\"");
        message(plan, icon::MAGNIFYING_GLASS, &title, "Check the spelling or try fewer words.", "");
    }
    for (index, part) in page.sections.iter().enumerate() {
        plan.space(match (index == 0 && page.header.is_none(), *route == Route::Home) {
            (true, _) => 0.0,
            (false, true) => 34.0,
            _ => 26.0,
        });
        section(app, width, opened, plan, page, index, part);
    }
    if page.partial {
        plan.space(24.0);
        ghosts(plan, width, page.header.is_none());
    }
}

fn section(app: &App, width: f32, opened: &Opened, plan: &mut Plan, page: &Page, index: usize, part: &Section) {
    let route = app.route();
    let home = *route == Route::Home;
    let single = matches!(route, Route::Home | Route::Search(_));
    let fetchable = page.header.as_ref().is_some_and(|header| header.is_artist);
    let count = part.items.len();
    let quick = part.layout == Layout::Compact && (!home || index == 0);
    let visible = match part.layout {
        Layout::Compact if !quick => columns(width, TILE_LEAST, TILE_GAP).0,
        Layout::Cards => columns(width, TILE_LEAST, TILE_GAP).0,
        Layout::Compact => columns(width, CHIP_LEAST, CHIP_GAP).0 * CHIP_ROWS,
        Layout::Tracks | Layout::Top => part.brief.unwrap_or(usize::MAX),
    };
    let lead = count > 0 && (part.layout == Layout::Top || home && index == 0 && single && part.layout == Layout::Compact && count > 6);
    let skip = usize::from(lead && part.layout == Layout::Top);
    let rest = count - skip;
    let remote = fetchable && part.all.is_some();
    let foldable = remote || rest > visible;
    let open = opened.0.contains(&(route.clone(), index));
    let busy = app.fetching_all.contains(&(route.clone(), index));
    if !part.title.is_empty() || foldable {
        let (kicker, title) = match part.title.strip_prefix(LIKENESS) {
            Some(name) if home => (LIKENESS.trim_end(), name),
            _ => ("", part.title.as_str()),
        };
        let what = What::Heading {
            section: index,
            title: title.to_owned(),
            kicker,
            action: match (foldable, open) {
                (false, _) => "",
                (true, true) => "Show less",
                (true, false) => "Show all",
            },
            busy,
            large: home && index == 0,
        };
        let height = match kicker {
            _ if home && index == 0 => LARGE_HEADING,
            "" => HEADING,
            _ => NAMED_HEADING,
        };
        plan.add(LineKind::Heading, height, (1, 0.0), what);
        plan.space(if home { 14.0 } else { 8.0 });
    }
    let shown = if open { rest } else { rest.min(visible) };
    if skip == 1 {
        let what = What::Items {
            section: index,
            from: 0,
            count: 1,
            numbered: false,
        };
        plan.add(LineKind::Lead, (width * 0.28).clamp(190.0, 236.0).round(), (1, 0.0), what);
        plan.space(14.0);
    }
    match part.layout {
        Layout::Cards => tiles(plan, width, index, skip, shown),
        Layout::Compact if quick => chips(plan, width, index, skip, shown),
        Layout::Compact => tiles(plan, width, index, skip, shown),
        Layout::Tracks | Layout::Top => {
            let header = page.header.as_ref();
            let numbered = part.layout == Layout::Tracks
                && header.is_some_and(|header| !header.is_artist && part.items.iter().all(|item| item.thumb == header.thumb));
            rows(plan, index, skip, shown, numbered);
        }
    }
}

pub fn cell(app: &App, item: &Item, number: Option<usize>) -> Cell {
    let song = item.is_song();
    Cell {
        title: item.title.as_str().into(),
        detail: item.subtitle.as_str().into(),
        extra: item.extra.as_str().into(),
        duration: item.duration.as_str().into(),
        cover: app.saved.covers.of(item).into(),
        number: number.map_or(0, |number| number as i32),
        round: item.is_artist,
        song,
        playing: song && app.now_playing().is_some_and(|playing| playing.video_id == item.video_id),
        liked: song && app.is_liked(item),
        linked: !credits(item).is_empty(),
        album: !item.album_id.is_empty() && !item.is_artist,
        kept: song && app.kept_offline(item),
        ..Cell::default()
    }
}

pub fn credits(item: &Item) -> Vec<(String, String)> {
    let named: Vec<(String, String)> = item.artists.iter().filter(|(_, id)| !id.is_empty()).cloned().collect();
    if named.is_empty() && !item.artist_id.is_empty() && !item.is_artist {
        return vec![(item.credit().to_owned(), item.artist_id.clone())];
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_fill_the_width_whatever_it_is() {
        for width in [500.0, 800.0, 1180.0, 1500.0] {
            let (count, side) = columns(width, TILE_LEAST, TILE_GAP);
            assert!((TILE_LEAST..2.0 * TILE_LEAST).contains(&side));
            assert!((side * count as f32 + TILE_GAP * (count - 1) as f32 - width).abs() < 0.01);
        }
        assert_eq!(columns(40.0, TILE_LEAST, TILE_GAP).0, 1);
    }

    #[test]
    fn each_credited_artist_can_be_opened() {
        let mut song = Item {
            subtitle: "Daft Punk, Pharrell Williams".to_owned(),
            artist_id: "UC1".to_owned(),
            ..Item::default()
        };
        assert_eq!(credits(&song), [("Daft Punk, Pharrell Williams".to_owned(), "UC1".to_owned())]);
        let named = |name: &str, id: &str| (name.to_owned(), id.to_owned());
        song.artists = vec![named("Daft Punk", "UC1"), named("Pharrell Williams", "UC2"), named("Nobody", "")];
        assert_eq!(credits(&song).len(), 2);
    }
}
