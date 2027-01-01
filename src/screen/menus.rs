use super::lines::credits;
use super::shelf::folder_color;
use super::{MenuRow, tone};
use crate::app::{Action, App, Route};
use crate::icons as icon;
use crate::library::{FOLDER_COLORS, Folder, ItemKind, LibrarySort, SidebarMode, SidebarSlot};
use crate::playback::{Sleep, SleepChoice};
use crate::translate;
use crate::ytm::Item;
use egui::Color32;

const SLEEP_MINUTES: [u64; 4] = [15, 30, 45, 60];

pub enum Pick {
    Nothing,
    Act(Vec<Action>),
    Stay(Box<Action>),
    Color(String),
}

#[derive(Default)]
pub struct Rows {
    pub rows: Vec<MenuRow>,
    pub picks: Vec<Pick>,
}

impl Rows {
    fn push(&mut self, row: MenuRow, pick: Pick) {
        self.rows.push(row);
        self.picks.push(pick);
    }

    fn head(&mut self, title: &str, detail: &str, cover: &str, round: bool) {
        let row = MenuRow {
            kind: 2,
            text: title.into(),
            detail: detail.into(),
            cover: cover.into(),
            round,
            ..MenuRow::default()
        };
        self.push(row, Pick::Nothing);
    }

    fn line(&mut self) {
        if self.rows.last().is_some_and(|row| row.kind != 1) {
            let row = MenuRow {
                kind: 1,
                ..MenuRow::default()
            };
            self.push(row, Pick::Nothing);
        }
    }

    fn row(&mut self, symbol: &str, text: &str, act: Action) {
        self.rows(symbol, None, false, text, vec![act]);
    }

    fn rows(&mut self, symbol: &str, ink: Option<Color32>, filled: bool, text: &str, acts: Vec<Action>) {
        let row = MenuRow {
            icon: symbol.into(),
            text: text.into(),
            tone: tone(ink.unwrap_or_default()),
            toned: ink.is_some(),
            filled,
            ..MenuRow::default()
        };
        self.push(row, Pick::Act(acts));
    }

    fn choice(&mut self, app: &App, chosen: bool, text: &str, act: Action) {
        let ink = app.inks()[0];
        self.rows(if chosen { icon::CHECK } else { "" }, Some(ink), false, text, vec![act]);
    }

    fn switch(&mut self, symbol: &str, text: &str, on: bool, act: Action) {
        let row = MenuRow {
            kind: 3,
            icon: symbol.into(),
            text: text.into(),
            on,
            ..MenuRow::default()
        };
        self.push(row, Pick::Stay(Box::new(act)));
    }

    pub fn tall(&self) -> f32 {
        let height = |row: &MenuRow| match row.kind {
            1 => 11.0,
            2 => 58.0,
            4 => 40.0,
            _ => 38.0,
        };
        self.rows.iter().map(height).sum()
    }
}

pub fn swatches() -> Vec<slint::Color> {
    (0..FOLDER_COLORS as u8).map(|index| tone(folder_color(index))).collect()
}

fn open_page(id: &str) -> Action {
    Action::Go(Route::Browse(id.to_owned()))
}

pub fn song(app: &App, item: &Item, in_queue: Option<usize>) -> Rows {
    let mut menu = Rows::default();
    let accent = app.inks()[0];
    menu.head(&item.title, &item.subtitle, app.saved.covers.of(item), false);
    menu.line();
    menu.row(icon::ARROW_BEND_DOWN_RIGHT, "Play next", Action::PlayNext(item.clone()));
    menu.row(icon::LIST_PLUS, "Add to queue", Action::Enqueue(item.clone()));
    let liked = app.is_liked(item);
    let words = if liked { "Remove from Liked songs" } else { "Add to Liked songs" };
    menu.rows(icon::HEART, liked.then_some(accent), liked, words, vec![Action::Like(item.clone())]);
    let disliked = app.is_disliked(item);
    let words = if disliked { "Remove dislike" } else { "Dislike" };
    let ink = disliked.then_some(accent);
    menu.rows(icon::THUMBS_DOWN, ink, disliked, words, vec![Action::Dislike(item.clone())]);
    menu.row(icon::SHARE_NETWORK, "Copy link", Action::Share(item.clone()));
    menu.line();
    for (name, id) in credits(item) {
        menu.row(icon::MICROPHONE_STAGE, &format!("Go to {name}"), open_page(&id));
    }
    if !item.album_id.is_empty() {
        menu.row(icon::VINYL_RECORD, "Go to album", open_page(&item.album_id));
    }
    if let Some(at) = in_queue {
        menu.line();
        menu.row(icon::X, "Remove from queue", Action::Remove(at));
    }
    menu
}

pub fn artists(item: &Item) -> Rows {
    let mut menu = Rows::default();
    for (name, id) in credits(item) {
        menu.row(icon::MICROPHONE_STAGE, &name, open_page(&id));
    }
    menu
}

pub fn collection(app: &App, item: &Item, slot: Option<&SidebarSlot>) -> Rows {
    let mut menu = Rows::default();
    let accent = app.inks()[0];
    let sidebar = &app.saved.sidebar;
    let kind = ItemKind::of(item).label();
    let detail = if item.subtitle.is_empty() { kind } else { &item.subtitle };
    menu.head(&item.title, detail, &item.thumb, item.is_artist);
    menu.line();
    menu.row(icon::ARROW_UP_RIGHT, "Open", open_page(&item.browse_id));
    let pinned = sidebar.shows_in_sidebar(&item.browse_id);
    let (symbol, words) = if pinned {
        (icon::PUSH_PIN_SLASH, "Remove from sidebar")
    } else {
        (icon::PUSH_PIN, "Add to sidebar")
    };
    menu.row(symbol, words, Action::ToggleSidebarPin(item.clone()));
    if let Some(slot) = slot {
        moves(&mut menu, slot);
    }
    let current = sidebar.folder_of(&item.browse_id);
    if let Some(folder) = current {
        let act = Action::RemoveFromFolder(folder.to_owned(), item.browse_id.clone());
        menu.row(icon::FOLDER_SIMPLE_MINUS, "Remove from folder", act);
    }
    menu.line();
    for folder in &sidebar.folders {
        let inside = current == Some(folder.id.as_str());
        let (symbol, ink) = if inside {
            (icon::CHECK, accent)
        } else {
            (icon::FOLDER_SIMPLE, folder_color(folder.color))
        };
        let acts = (!inside).then(|| Action::AddToFolder(folder.id.clone(), item.clone()));
        menu.rows(
            symbol,
            Some(ink),
            !inside,
            &format!("Folder: {}", folder.name),
            acts.into_iter().collect(),
        );
    }
    menu.line();
    menu.row(icon::TAG, "Edit tags", Action::OpenTagEditor(item.clone()));
    menu.row(icon::SHARE_NETWORK, "Copy link", Action::Share(item.clone()));
    let saved = app.saved.pinned.iter().any(|saved| saved.browse_id == item.browse_id);
    let words = if saved { "Remove from library" } else { "Save to library" };
    let ink = saved.then_some(accent);
    menu.rows(icon::BOOKMARK_SIMPLE, ink, saved, words, vec![Action::Pin(item.clone())]);
    menu
}

fn moves(menu: &mut Rows, slot: &SidebarSlot) {
    menu.row(icon::ARROW_UP, "Move up", Action::SidebarMoveStep(slot.clone(), -1));
    menu.row(icon::ARROW_DOWN, "Move down", Action::SidebarMoveStep(slot.clone(), 1));
}

pub fn folder(app: &App, folder: &Folder, slot: Option<&SidebarSlot>) -> Rows {
    let mut menu = Rows::default();
    let id = || folder.id.clone();
    let (symbol, words) = if folder.open {
        (icon::CARET_UP, "Collapse folder")
    } else {
        (icon::CARET_DOWN, "Expand folder")
    };
    menu.row(symbol, words, Action::ToggleFolder(id()));
    let open = vec![Action::LibraryFolder(Some(id())), Action::Go(Route::Library)];
    menu.rows(icon::FOLDER_OPEN, Some(folder_color(folder.color)), true, "Open in Library", open);
    menu.row(icon::PENCIL_SIMPLE, "Rename", Action::OpenFolderEditor(Some(id())));
    if let Some(slot) = slot {
        moves(&mut menu, slot);
    }
    menu.line();
    let row = MenuRow {
        kind: 4,
        ..MenuRow::default()
    };
    menu.push(row, Pick::Color(id()));
    menu.line();
    menu.rows(
        icon::TRASH,
        Some(app.inks()[0]),
        false,
        "Delete folder",
        vec![Action::DeleteFolder(id())],
    );
    menu
}

pub fn sidebar(app: &App) -> Rows {
    let mut menu = Rows::default();
    let sidebar = &app.saved.sidebar;
    let pinned = sidebar.mode == SidebarMode::Pinned;
    menu.choice(app, pinned, "Only what I pin", Action::SidebarMode(SidebarMode::Pinned));
    menu.choice(app, !pinned, "Everything in my library", Action::SidebarMode(SidebarMode::All));
    menu.line();
    let compact = Action::SidebarCompact(!sidebar.compact);
    menu.switch(icon::LIST_BULLETS, "Compact rows", sidebar.compact, compact);
    let filters = Action::SidebarShowFilters(!sidebar.show_filters);
    menu.switch(icon::FUNNEL_SIMPLE, "Type filters", sidebar.show_filters, filters);
    let liked = Action::SidebarShowLiked(!sidebar.show_liked);
    menu.switch(icon::HEART, "Show Liked songs", sidebar.show_liked, liked);
    let recent = Action::SidebarShowRecent(!sidebar.show_recent);
    menu.switch(icon::CLOCK_COUNTER_CLOCKWISE, "Show Recently played", sidebar.show_recent, recent);
    menu.line();
    menu.row(icon::SIDEBAR_SIMPLE, "Collapse to icons", Action::SidebarCollapsed(true));
    menu.row(icon::ARROWS_COUNTER_CLOCKWISE, "Reset sidebar", Action::SidebarReset);
    menu
}

pub fn accounts(app: &App) -> Rows {
    let mut menu = Rows::default();
    if let Some(account) = &app.saved.account {
        menu.head(&account.name, "Signed in", &account.photo, true);
        menu.line();
        if app.accounts.len() > 1 {
            for channel in &app.accounts {
                let chosen = channel.page == account.page;
                menu.choice(app, chosen, &channel.name, Action::SwitchAccount(channel.clone()));
            }
            menu.line();
        }
    }
    menu.row(icon::SIGN_OUT, "Sign out", Action::Ask(Some(crate::app::Question::SignOut)));
    menu
}

pub fn sleep(app: &App) -> Rows {
    let mut menu = Rows::default();
    for minutes in SLEEP_MINUTES {
        menu.row(
            icon::TIMER,
            &format!("{minutes} minutes"),
            Action::Sleep(SleepChoice::Minutes(minutes)),
        );
    }
    let at_end = app.sleep == Sleep::EndOfSong;
    let symbol = if at_end { icon::CHECK } else { icon::MUSIC_NOTE };
    menu.row(symbol, "End of this song", Action::Sleep(SleepChoice::EndOfSong));
    if app.sleep != Sleep::Off {
        menu.line();
        menu.row(icon::X, "Turn off", Action::Sleep(SleepChoice::Off));
    }
    menu
}

pub fn sorting(app: &App) -> Rows {
    let mut menu = Rows::default();
    for order in LibrarySort::EVERY {
        let chosen = app.saved.sidebar.library_sort == order;
        menu.choice(app, chosen, order.label(), Action::LibrarySort(order));
    }
    menu
}

pub fn candidates(app: &App, folder: &Folder) -> Rows {
    let mut menu = Rows::default();
    let catalog = app.catalog();
    for item in catalog.iter().filter(|item| !folder.items.contains(&item.browse_id)) {
        let symbol = match ItemKind::of(item) {
            ItemKind::Playlist => icon::PLAYLIST,
            ItemKind::Album => icon::VINYL_RECORD,
            ItemKind::Artist => icon::MICROPHONE_STAGE,
        };
        menu.row(symbol, &item.title, Action::AddToFolder(folder.id.clone(), item.clone()));
    }
    if menu.rows.is_empty() {
        menu.rows("", None, false, "Everything is already in here", Vec::new());
    }
    menu
}

pub fn languages(app: &App) -> Rows {
    let mut menu = Rows::default();
    for (code, name) in translate::LANGUAGES {
        let chosen = app.saved.translation_language == *code;
        menu.choice(app, chosen, name, Action::TranslationLanguage((*code).to_owned()));
    }
    menu
}
