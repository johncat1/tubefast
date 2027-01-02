use super::shelf::{counted, folder_color};
use super::strip::settle;
use super::{MainWindow, Side, SideRow, menus, tone};
use crate::app::{Action, App, Route};
use crate::library::{DropTarget, ItemKind, SidebarMode, SidebarSlot};
use crate::ytm::Item;
use slint::{ComponentHandle, VecModel};
use std::rc::Rc;

const ROW: f32 = 54.0;
const COMPACT_ROW: f32 = 36.0;
const FOLDER: f32 = 40.0;
const RAIL_ROW: f32 = 56.0;
const INTO_FOLDER: f32 = 0.22;
pub const KINDS: [Option<ItemKind>; 4] = [None, Some(ItemKind::Playlist), Some(ItemKind::Album), Some(ItemKind::Artist)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub top: f32,
    pub height: f32,
}

impl Span {
    fn bottom(self) -> f32 {
        self.top + self.height
    }

    fn middle(self) -> f32 {
        self.top + self.height / 2.0
    }
}

pub struct SideView {
    pub narrow: bool,
    pub model: Rc<VecModel<SideRow>>,
    pub slots: Vec<SidebarSlot>,
    spans: Vec<Span>,
    pub over: Option<usize>,
}

impl SideView {
    pub fn new() -> Self {
        Self {
            narrow: false,
            model: Rc::new(VecModel::default()),
            slots: Vec::new(),
            spans: Vec::new(),
            over: None,
        }
    }

    pub fn refresh(&mut self, app: &App, ui: &MainWindow) {
        let side = ui.global::<Side>();
        let sidebar = &app.saved.sidebar;
        let catalog = app.catalog();
        let rail = sidebar.collapsed || self.narrow;
        self.slots = sidebar.visible_slots(&catalog, &app.sidebar_filter, app.sidebar_kind);
        let mut top = 0.0;
        self.spans = self
            .slots
            .iter()
            .map(|slot| {
                let height = match (rail, slot.is_folder(), sidebar.compact) {
                    (true, ..) => RAIL_ROW,
                    (_, true, _) => FOLDER,
                    (_, _, true) => COMPACT_ROW,
                    _ => ROW,
                };
                let span = Span { top, height };
                top += height;
                span
            })
            .collect();
        let rows = self.slots.iter().zip(&self.spans).enumerate();
        let rows: Vec<SideRow> = rows.map(|(at, (slot, span))| self.row(app, at, slot, *span)).collect();
        settle(&self.model, rows);
        let count = |count: usize| if count == 0 { String::new() } else { count.to_string() };
        let filtering = !app.sidebar_filter.trim().is_empty() || app.sidebar_kind.is_some();
        let bare = self.slots.is_empty();
        let pinned = sidebar.mode == SidebarMode::Pinned;
        let invite = bare && !filtering && pinned;
        side.set_total(top + 10.0);
        side.set_collapsed(rail);
        side.set_forced(self.narrow);
        side.set_width(sidebar.width);
        side.set_compact(sidebar.compact);
        side.set_liked(sidebar.show_liked);
        side.set_recent(sidebar.show_recent);
        side.set_filters(sidebar.show_filters);
        side.set_searching(app.sidebar_search_open);
        side.set_kind(KINDS.iter().position(|kind| *kind == app.sidebar_kind).unwrap_or(0) as i32);
        side.set_heading(if pinned { "Pinned" } else { "Library" }.into());
        side.set_liked_count(count(app.saved.liked.len()).into());
        side.set_recent_count(count(app.saved.recent.len()).into());
        side.set_library_count(count(catalog.len()).into());
        side.set_empty(match (bare && !invite, filtering) {
            (false, _) => "".into(),
            (true, true) => "No matches".into(),
            (true, false) => "Albums, playlists and artists you save line up here.".into(),
        });
        side.set_invite(invite);
        side.set_may_show_all(invite && !catalog.is_empty());
        side.set_draggable(!filtering && !rail);
        side.set_update(update_words(app).into());
        side.set_updating(app.updating);
        let account = app.saved.account.as_ref();
        side.set_signed_in(account.is_some());
        side.set_account(account.map_or("", |account| &account.name).into());
        side.set_photo(account.map_or("", |account| &account.photo).into());
        side.set_channel(
            match (account.is_some(), app.accounts.len() > 1) {
                (false, _) => "For your playlists",
                (true, true) => "Switch channel",
                (true, false) => "Signed in",
            }
            .into(),
        );
    }

    fn row(&self, app: &App, at: usize, slot: &SidebarSlot, span: Span) -> SideRow {
        let mut row = SideRow {
            y: span.top,
            height: span.height,
            target: self.over == Some(at),
            ..SideRow::default()
        };
        let (catalog, sidebar) = (app.catalog(), &app.saved.sidebar);
        let id = match slot {
            SidebarSlot::Folder { folder_id, .. } => {
                row.kind = 1;
                if let Some(folder) = sidebar.folder(folder_id) {
                    (row.title, row.open) = (folder.name.as_str().into(), folder.open);
                    row.detail = counted(folder.items.len(), "item").into();
                    row.tone = tone(folder_color(folder.color));
                }
                return row;
            }
            SidebarSlot::RootItem { browse_id, .. } => browse_id,
            SidebarSlot::FolderItem { folder_id, browse_id, .. } => {
                row.inside = true;
                row.tone = tone(folder_color(sidebar.folder(folder_id).map_or(0, |folder| folder.color)));
                browse_id
            }
        };
        if let Some(item) = sidebar.resolve(id, &catalog) {
            row.title = item.title.as_str().into();
            row.detail = detail_of(item).into();
            row.cover = item.thumb.as_str().into();
            row.round = item.is_artist;
            row.active = matches!(app.route(), Route::Browse(open) if *open == item.browse_id);
        }
        row
    }

    pub fn open(&self, at: usize) -> Option<Action> {
        Some(match self.slots.get(at)? {
            SidebarSlot::Folder { folder_id, .. } => Action::ToggleFolder(folder_id.clone()),
            SidebarSlot::RootItem { browse_id, .. } | SidebarSlot::FolderItem { browse_id, .. } => {
                Action::Go(Route::Browse(browse_id.clone()))
            }
        })
    }

    pub fn menu(&self, app: &App, at: usize) -> Option<menus::Rows> {
        let slot = self.slots.get(at)?;
        let catalog = app.catalog();
        match slot {
            SidebarSlot::Folder { folder_id, .. } => Some(menus::folder(app, app.saved.sidebar.folder(folder_id)?, Some(slot))),
            SidebarSlot::RootItem { browse_id, .. } | SidebarSlot::FolderItem { browse_id, .. } => {
                let item = app.saved.sidebar.resolve(browse_id, &catalog)?;
                Some(menus::collection(app, item, Some(slot)))
            }
        }
    }

    pub fn carry(&mut self, app: &App, ui: &MainWindow, from: usize, at: f32) {
        if from >= self.slots.len() {
            return;
        }
        let (_, line, over) = drop_target(&self.slots, &self.spans, from, at);
        let side = ui.global::<Side>();
        side.set_mark_y(line.map_or(-1.0, |(y, _)| y));
        side.set_mark_inside(line.is_some_and(|(_, inside)| inside));
        if self.over != over {
            self.over = over;
            self.refresh(app, ui);
        }
    }

    pub fn drop(&mut self, app: &App, ui: &MainWindow, from: usize, at: f32) -> Option<Action> {
        ui.global::<Side>().set_mark_y(-1.0);
        self.over = None;
        self.refresh(app, ui);
        let slot = self.slots.get(from)?;
        let (target, ..) = drop_target(&self.slots, &self.spans, from, at);
        Some(Action::SidebarReorder(slot.clone(), target))
    }
}

fn detail_of(item: &Item) -> String {
    let kind = ItemKind::of(item).label();
    if item.subtitle.is_empty() {
        kind.to_owned()
    } else {
        item.subtitle.clone()
    }
}

fn update_words(app: &App) -> String {
    match &app.update {
        None => String::new(),
        Some(_) if app.updating && app.restart_when_staged => "Updating".to_owned(),
        Some(_) if app.updating => "Downloading update".to_owned(),
        Some(_) if app.staged.is_some() => "Restart to update".to_owned(),
        Some(version) => format!("Update to {}", crate::update::title(version)),
    }
}

pub fn drop_target(slots: &[SidebarSlot], spans: &[Span], from: usize, pointer: f32) -> (DropTarget, Option<(f32, bool)>, Option<usize>) {
    let folder_held = slots[from].is_folder();
    if !folder_held {
        for (index, slot) in slots.iter().enumerate() {
            if let SidebarSlot::Folder { folder_id, .. } = slot {
                let (span, edge) = (spans[index], spans[index].height * INTO_FOLDER);
                if pointer >= span.top + edge && pointer <= span.bottom() - edge {
                    return (DropTarget::IntoFolder(folder_id.clone()), None, Some(index));
                }
            }
        }
    }
    let gap = spans.iter().position(|span| pointer < span.middle()).unwrap_or(slots.len());
    let line = match gap {
        0 => spans[0].top,
        gap if gap == slots.len() => spans[gap - 1].bottom(),
        gap => (spans[gap - 1].bottom() + spans[gap].top) / 2.0,
    };
    if !folder_held {
        if let Some(SidebarSlot::FolderItem { folder_id, item_index, .. }) = slots.get(gap) {
            return (DropTarget::InFolder(folder_id.clone(), *item_index), Some((line, true)), None);
        }
        if gap > 0
            && let SidebarSlot::FolderItem { folder_id, item_index, .. } = &slots[gap - 1]
            && pointer <= spans[gap - 1].bottom() - 2.0
        {
            return (DropTarget::InFolder(folder_id.clone(), item_index + 1), Some((line, true)), None);
        }
    }
    let root_of = |slot: &SidebarSlot| match slot {
        SidebarSlot::Folder { root_index, .. } | SidebarSlot::RootItem { root_index, .. } => Some(*root_index),
        SidebarSlot::FolderItem { .. } => None,
    };
    let next = slots[gap..]
        .iter()
        .enumerate()
        .find_map(|(after, slot)| root_of(slot).map(|root| (gap + after, root)));
    let root = next.map_or_else(
        || slots[..gap].iter().rev().find_map(root_of).map_or(0, |root| root + 1),
        |(_, root)| root,
    );
    let line = if folder_held && matches!(slots.get(gap), Some(SidebarSlot::FolderItem { .. })) {
        next.map_or(spans[slots.len() - 1].bottom(), |(at, _)| {
            (spans[at - 1].bottom() + spans[at].top) / 2.0
        })
    } else {
        line
    };
    (DropTarget::Root(root), Some((line, false)), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Catalog;

    #[test]
    fn a_drop_among_filtered_rows_targets_the_real_root_position() {
        let make = |id: &str, title: &str| crate::ytm::Item {
            browse_id: id.to_owned(),
            title: title.to_owned(),
            subtitle: "Playlist".to_owned(),
            ..crate::ytm::Item::default()
        };
        let items = [
            make("VL0", "red"),
            make("VL1", "blue one"),
            make("VL2", "green"),
            make("VL3", "blue two"),
        ];
        let mut layout = crate::library::SidebarLayout::default();
        for item in &items {
            layout.pin_item(item);
        }
        let catalog = Catalog::build(&items, &[]);
        let slots = layout.visible_slots(&catalog, "blue", None);
        assert_eq!(slots.len(), 2);
        let rects = vec![Span { top: 0.0, height: 50.0 }, Span { top: 50.0, height: 50.0 }];
        let (target, ..) = drop_target(&slots, &rects, 1, 10.0);
        assert_eq!(target, DropTarget::Root(1));
        layout.reorder(&slots[1], target, &catalog);
        let order: Vec<String> = layout
            .visible_slots(&catalog, "", None)
            .into_iter()
            .filter_map(|slot| match slot {
                SidebarSlot::RootItem { browse_id, .. } => Some(browse_id),
                _ => None,
            })
            .collect();
        assert_eq!(order, ["VL0", "VL3", "VL1", "VL2"]);
    }

    fn folder_drop_fixture(open: bool) -> (crate::library::SidebarLayout, Catalog, String) {
        let make = |id: &str| crate::ytm::Item {
            browse_id: id.to_owned(),
            title: id.to_owned(),
            subtitle: "Playlist".to_owned(),
            ..crate::ytm::Item::default()
        };
        let items = [make("VLa"), make("VLb"), make("VLc")];
        let mut layout = crate::library::SidebarLayout::default();
        let folder = layout.create_folder("Mix");
        layout.add_to_folder(&folder, &items[0]);
        layout.add_to_folder(&folder, &items[1]);
        layout.pin_item(&items[2]);
        layout.folders[0].open = open;
        (layout, Catalog::build(&items, &[]), folder)
    }

    fn drop_at(pointer_y: f32, open: bool) -> (Vec<String>, DropTarget, bool) {
        let (mut layout, catalog, folder) = folder_drop_fixture(open);
        let slots = layout.visible_slots(&catalog, "", None);
        let rects: Vec<Span> = (0..slots.len())
            .map(|index| Span {
                top: 36.0 * index as f32,
                height: 36.0,
            })
            .collect();
        let from = slots.len() - 1;
        let (target, ..) = drop_target(&slots, &rects, from, pointer_y);
        layout.reorder(&slots[from], target.clone(), &catalog);
        let folder = layout.folder(&folder).unwrap();
        (folder.items.clone(), target, folder.open)
    }

    #[test]
    fn dropping_on_the_folder_header_appends_and_dropping_on_an_indicator_inserts_there() {
        let (items, target, _) = drop_at(18.0, true);
        assert!(matches!(target, DropTarget::IntoFolder(_)));
        assert_eq!(items, ["VLa", "VLb", "VLc"]);

        let (items, target, _) = drop_at(34.0, true);
        assert!(matches!(target, DropTarget::InFolder(_, 0)));
        assert_eq!(items, ["VLc", "VLa", "VLb"]);

        let (items, target, _) = drop_at(70.0, true);
        assert!(matches!(target, DropTarget::InFolder(_, 1)));
        assert_eq!(items, ["VLa", "VLc", "VLb"]);

        let (items, target, _) = drop_at(106.0, true);
        assert!(matches!(target, DropTarget::InFolder(_, 2)));
        assert_eq!(items, ["VLa", "VLb", "VLc"]);
    }

    #[test]
    fn dropping_on_a_collapsed_folder_appends_and_opens_it_while_its_lower_edge_stays_outside() {
        let (items, target, open) = drop_at(18.0, false);
        assert!(matches!(target, DropTarget::IntoFolder(_)));
        assert_eq!(items, ["VLa", "VLb", "VLc"]);
        assert!(open);

        let (items, target, open) = drop_at(34.0, false);
        assert!(matches!(target, DropTarget::Root(_)));
        assert_eq!(items, ["VLa", "VLb"]);
        assert!(!open);
    }

    #[test]
    fn a_drop_resolves_root_and_folder_drops() {
        let slots = vec![
            SidebarSlot::Folder {
                root_index: 0,
                folder_id: "f1".to_owned(),
            },
            SidebarSlot::FolderItem {
                folder_id: "f1".to_owned(),
                item_index: 0,
                browse_id: "a".to_owned(),
            },
            SidebarSlot::RootItem {
                root_index: 1,
                browse_id: "b".to_owned(),
            },
        ];
        let rects = vec![
            Span { top: 0.0, height: 40.0 },
            Span { top: 40.0, height: 50.0 },
            Span { top: 90.0, height: 50.0 },
        ];

        let (target, line, hit) = drop_target(&slots, &rects, 2, 20.0);
        assert_eq!(target, DropTarget::IntoFolder("f1".to_owned()));
        assert_eq!(line, None);
        assert_eq!(hit, Some(0));

        let (target, line, hit) = drop_target(&slots, &rects, 2, 50.0);
        assert_eq!(target, DropTarget::InFolder("f1".to_owned(), 0));
        assert_eq!(line, Some((40.0, true)));
        assert_eq!(hit, None);

        let (target, line, hit) = drop_target(&slots, &rects, 1, 130.0);
        assert_eq!(target, DropTarget::Root(2));
        assert_eq!(line, Some((140.0, false)));
        assert_eq!(hit, None);

        let (target, line, hit) = drop_target(&slots, &rects, 0, 50.0);
        assert_eq!(target, DropTarget::Root(1));
        assert_eq!(line, Some((90.0, false)));
        assert_eq!(hit, None);
    }
}
