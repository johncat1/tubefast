use super::lines::{self, columns, message, tiles};
use super::strip::{Plan, What};
use super::{Books, Cell, LineKind, MainWindow, tone};
use crate::app::{App, Route};
use crate::icons as icon;
use crate::library::{ItemKind, LibraryTab, LibraryView, Typed};
use crate::ytm::Item;
use egui::Color32;
use slint::ComponentHandle;

const HEAD: f32 = 112.0;
const TAGS: f32 = 40.0;
const PREVIEW: usize = 12;
const FOLDER_LEAST: f32 = 232.0;
const FOLDER_GAP: f32 = 14.0;
const FOLDER: f32 = 70.0;
pub const LIKED_LIST: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum Tile {
    Liked,
    Recent,
    Folder(String),
    New,
}

#[derive(Default)]
pub struct Shelf {
    pub lists: Vec<Vec<Item>>,
    pub tiles: Vec<Tile>,
}

pub fn folder_color(index: u8) -> Color32 {
    const COLORS: [[u8; 3]; crate::library::FOLDER_COLORS] = [
        [176, 172, 166],
        [237, 203, 150],
        [221, 180, 90],
        [111, 191, 149],
        [127, 166, 224],
        [174, 146, 221],
    ];
    let [r, g, b] = COLORS[usize::from(index) % COLORS.len()];
    Color32::from_rgb(r, g, b)
}

pub fn counted(count: usize, one: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {one}s")
    }
}

pub fn totals(app: &App) -> [usize; 3] {
    let catalog = app.catalog();
    let of = |kind: ItemKind| catalog.iter().filter(|item| ItemKind::of(item) == kind).count();
    [of(ItemKind::Playlist), of(ItemKind::Album), of(ItemKind::Artist)]
}

fn sorted(app: &App, kind: ItemKind) -> Vec<Item> {
    let (catalog, sidebar) = (app.catalog(), &app.saved.sidebar);
    let tag = app.library_tag.as_deref();
    let mut found: Vec<&Item> = catalog
        .iter()
        .filter(|item| ItemKind::of(item) == kind && sidebar.matches_item(item, &app.library_filter, None, tag))
        .collect();
    sidebar.sort_items(&mut found);
    found.into_iter().cloned().collect()
}

fn liked(app: &App) -> Vec<Item> {
    let typed = Typed::new(&app.library_filter);
    let all = app.library_filter.trim().is_empty();
    let matching = |song: &&Item| all || typed.is_in(&song.title) || typed.is_in(&song.subtitle);
    app.saved.liked.iter().filter(matching).cloned().collect()
}

fn list(app: &App, plan: &mut Plan, width: f32, section: usize, count: usize) {
    match app.saved.sidebar.library_view {
        LibraryView::Grid => tiles(plan, width, section, 0, count),
        LibraryView::List => lines::rows(plan, section, 0, count, false),
    }
}

fn folder_tiles(plan: &mut Plan, width: f32, count: usize) {
    let (across, _) = columns(width, FOLDER_LEAST, FOLDER_GAP);
    for from in (0..count).step_by(across) {
        let what = What::Tiles {
            from,
            count: across.min(count - from),
        };
        plan.add(LineKind::Folders, FOLDER + FOLDER_GAP, (across, FOLDER_GAP), what);
    }
}

pub fn head(app: &App, ui: &MainWindow) {
    let books = ui.global::<Books>();
    let sidebar = &app.saved.sidebar;
    let [playlists, albums, artists] = totals(app);
    let parts = [(playlists, "playlist"), (albums, "album"), (artists, "artist")];
    let parts: Vec<String> = parts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, one)| counted(*count, one))
        .collect();
    books.set_summary(parts.join(", ").into());
    let folder = app.library_folder.as_deref().filter(|_| app.library_tab == LibraryTab::Folders);
    let folder = folder.and_then(|id| sidebar.folder(id));
    books.set_folder(folder.map_or("", |folder| &folder.name).into());
    books.set_folder_tone(tone(folder_color(folder.map_or(0, |folder| folder.color))));
    books.set_order(sidebar.library_sort.label().into());
    books.set_grid(sidebar.library_view == LibraryView::Grid);
    let words = |list: Vec<String>| {
        let list: Vec<slint::SharedString> = list.into_iter().map(Into::into).collect();
        slint::ModelRc::from(std::rc::Rc::new(slint::VecModel::from(list)))
    };
    books.set_tabs(words(LibraryTab::EVERY.iter().map(|tab| tab.label().to_owned()).collect()));
    books.set_tab(LibraryTab::EVERY.iter().position(|tab| *tab == app.library_tab).unwrap_or(0) as i32);
    let tags = if app.library_tab == LibraryTab::Liked {
        Vec::new()
    } else {
        sidebar.all_tags()
    };
    let tagged = app
        .library_tag
        .as_ref()
        .and_then(|chosen| tags.iter().position(|tag| tag == chosen));
    books.set_tag(tagged.map_or(-1, |at| at as i32));
    books.set_tags(words(tags));
    if books.get_filter() != app.library_filter.as_str() {
        books.set_filter(app.library_filter.as_str().into());
    }
}

pub fn plan(app: &App, width: f32, plan: &mut Plan) -> Shelf {
    let tab = app.library_tab;
    let tagged = tab != LibraryTab::Liked && !app.saved.sidebar.all_tags().is_empty();
    plan.add(LineKind::Shelf, HEAD + if tagged { TAGS } else { 0.0 }, (1, 0.0), What::Gap);
    plan.space(14.0);
    let mut shelf = Shelf {
        lists: vec![
            sorted(app, ItemKind::Playlist),
            sorted(app, ItemKind::Album),
            sorted(app, ItemKind::Artist),
            liked(app),
        ],
        tiles: Vec::new(),
    };
    let folders = app.saved.sidebar.folders.iter().map(|folder| Tile::Folder(folder.id.clone()));
    let one = |plan: &mut Plan, section: usize, symbol, title, detail| {
        let count = shelf.lists[section].len();
        if count == 0 {
            message(plan, symbol, title, detail, "");
        } else {
            list(app, plan, width, section, count);
        }
    };
    match tab {
        LibraryTab::All => {
            shelf.tiles = [Tile::Liked, Tile::Recent].into_iter().chain(folders).collect();
            folder_tiles(plan, width, shelf.tiles.len());
            if shelf.lists[..LIKED_LIST].iter().all(Vec::is_empty) {
                let untouched = app.library_filter.trim().is_empty() && app.library_tag.is_none();
                let (symbol, title, detail) = match (untouched, app.saved.account.is_some()) {
                    (false, _) => (
                        icon::MAGNIFYING_GLASS,
                        "Nothing matches this filter",
                        "Try another keyword or clear the tag.",
                    ),
                    (true, true) => (
                        icon::BOOKS,
                        "No saved collections yet",
                        "Save any playlist, album or artist to keep it here.",
                    ),
                    (true, false) => (
                        icon::BOOKS,
                        "No saved collections yet",
                        "Sign in to see your YouTube Music library, or save albums and playlists here.",
                    ),
                };
                message(plan, symbol, title, detail, "");
                return shelf;
            }
            for (section, title) in [(0, "Playlists"), (1, "Albums"), (2, "Artists")] {
                let count = shelf.lists[section].len();
                if count == 0 {
                    continue;
                }
                plan.space(18.0);
                let what = What::Heading {
                    section,
                    title: title.to_owned(),
                    kicker: "",
                    action: if count > PREVIEW { "See all" } else { "" },
                    busy: false,
                    large: false,
                };
                plan.add(LineKind::Heading, 42.0, (1, 0.0), what);
                plan.space(8.0);
                list(app, plan, width, section, count.min(PREVIEW));
            }
        }
        LibraryTab::Playlists => one(
            plan,
            0,
            icon::PLAYLIST,
            "No playlists here",
            "Save playlists or change the filter to see them.",
        ),
        LibraryTab::Albums => one(
            plan,
            1,
            icon::VINYL_RECORD,
            "No albums here",
            "Save albums or change the filter to see them.",
        ),
        LibraryTab::Artists => one(
            plan,
            2,
            icon::MICROPHONE_STAGE,
            "No artists here",
            "Save artists or change the filter to see them.",
        ),
        LibraryTab::Liked => {
            let count = shelf.lists[LIKED_LIST].len();
            if count == 0 && app.saved.liked.is_empty() {
                message(
                    plan,
                    icon::HEART,
                    "No liked songs yet",
                    "Tap the heart on any track to keep it here.",
                    "",
                );
            } else if count == 0 {
                message(plan, icon::HEART, "No matching liked songs", "Try another search word.", "");
            }
            lines::rows(plan, LIKED_LIST, 0, count, false);
        }
        LibraryTab::Folders => match app.library_folder.as_deref().and_then(|id| app.saved.sidebar.folder(id)) {
            Some(folder) => {
                let (catalog, sidebar) = (app.catalog(), &app.saved.sidebar);
                let tag = app.library_tag.as_deref();
                let mut inside: Vec<&Item> = folder
                    .items
                    .iter()
                    .filter_map(|id| sidebar.resolve(id, &catalog))
                    .filter(|item| sidebar.matches_item(item, &app.library_filter, None, tag))
                    .collect();
                sidebar.sort_items(&mut inside);
                let inside: Vec<Item> = inside.into_iter().cloned().collect();
                if inside.is_empty() {
                    let detail = "Drag items onto it in the sidebar, or press Add item above.";
                    message(plan, icon::FOLDER_SIMPLE, "This folder is empty", detail, "");
                } else {
                    list(app, plan, width, shelf.lists.len(), inside.len());
                }
                shelf.lists.push(inside);
            }
            None => {
                shelf.tiles = folders.chain([Tile::New]).collect();
                folder_tiles(plan, width, shelf.tiles.len());
            }
        },
    }
    shelf
}

pub fn tile_cell(app: &App, tile: &Tile) -> Cell {
    let accent = app.inks()[0];
    let (title, detail, symbol, ink) = match tile {
        Tile::Liked => (
            "Liked songs".to_owned(),
            counted(app.saved.liked.len(), "song"),
            icon::HEART,
            accent,
        ),
        Tile::Recent => (
            "Recently played".to_owned(),
            counted(app.saved.recent.len(), "song"),
            icon::CLOCK_COUNTER_CLOCKWISE,
            accent,
        ),
        Tile::New => (
            "New folder".to_owned(),
            "Group what you save".to_owned(),
            icon::FOLDER_SIMPLE_PLUS,
            accent,
        ),
        Tile::Folder(id) => {
            let folder = app.saved.sidebar.folder(id);
            (
                folder.map(|folder| folder.name.clone()).unwrap_or_default(),
                counted(folder.map_or(0, |folder| folder.items.len()), "item"),
                icon::FOLDER_SIMPLE,
                folder_color(folder.map_or(0, |folder| folder.color)),
            )
        }
    };
    Cell {
        title: title.into(),
        detail: detail.into(),
        symbol: symbol.into(),
        tone: tone(ink),
        ..Cell::default()
    }
}

pub fn list_of(app: &App) -> Vec<Item> {
    if *app.route() == Route::Library && app.library_tab == LibraryTab::Liked {
        return liked(app);
    }
    Vec::new()
}
