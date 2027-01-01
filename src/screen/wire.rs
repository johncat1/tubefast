use super::menus::{self, Rows};
use super::side::KINDS;
use super::strip::What;
use super::{
    Books, Covers, Dialog, Keys, Lyrics, Menu, Notice, Now, Pages, Prefs, Press, Queue, Screen, Shell, Side, Stats, clock, dialogs, lines,
    prefs, shelf, stats,
};
use crate::app::{Action, App, Question, Route, Wish};
use crate::library::{LibraryTab, LibraryView};
use crate::playback::SleepChoice;
use crate::window::{self, wish};
use crate::ytm::Item;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::rc::Rc;
use std::time::Instant;

const WHEEL_VOLUME: f32 = 0.0005;

pub fn act(action: Action) {
    wish(Wish::Do(Box::new(action)));
}

pub fn change(change: impl FnOnce(&mut App) + 'static) {
    wish(Wish::Change(Box::new(change)));
}

fn act_on(ask: impl FnOnce(&App, &Screen) -> Option<Action>) {
    if let Some(Some(action)) = window::with_app(ask) {
        act(action);
    }
}

fn menu_at(x: f32, y: f32, ask: impl FnOnce(&App, &Screen) -> Option<Rows>) {
    window::with_app(|app, screen| {
        if let Some(rows) = ask(app, screen) {
            screen.open_menu(rows, x, y);
        }
    });
}

impl Screen {
    pub(super) fn wire(&self) {
        let ui = &self.ui;
        ui.global::<Pages>().set_lines(ModelRc::from(self.strip.borrow().model.clone()));
        ui.global::<Side>().set_rows(ModelRc::from(self.side.borrow().model.clone()));
        ui.global::<Queue>().set_rows(ModelRc::from(self.queue.borrow().model.clone()));
        ui.global::<Menu>().set_rows(ModelRc::from(self.menu_model.clone()));
        ui.global::<Menu>()
            .set_swatches(ModelRc::from(Rc::new(VecModel::from(menus::swatches()))));
        let (art, scale) = (self.art.clone(), self.scale.clone());
        ui.global::<Covers>().on_picture(move |url, side, _| {
            let px = (side * scale.get()).round().max(0.0) as u32;
            art.get(&url, px).unwrap_or_default()
        });
        self.wire_pages();
        self.wire_side();
        self.wire_queue();
        self.wire_player();
        self.wire_menu();
        self.wire_presses();
        self.wire_books();
        self.wire_lyrics();
        self.wire_prefs();
        self.wire_stats();
        self.wire_dialogs();
    }

    fn wire_books(&self) {
        let books = self.ui.global::<Books>();
        books.on_order_menu(|x, y| menu_at(x, y, |app, _| Some(menus::sorting(app))));
        books.on_add_menu(|x, y| {
            menu_at(x, y, |app, _| {
                let folder = app.saved.sidebar.folder(app.library_folder.as_deref()?)?;
                Some(menus::candidates(app, folder))
            });
        });
    }

    fn wire_lyrics(&self) {
        let lyrics = self.ui.global::<Lyrics>();
        lyrics.on_seek(|at| {
            act_on(|app, _| {
                Some(Action::Seek(
                    (at.max(0) as u64).saturating_add_signed(i64::from(app.lyrics_nudge_ms)),
                ))
            });
        });
        lyrics.on_nudged(|steps| act(Action::NudgeLyrics(steps)));
        let weak = self.ui.as_weak();
        lyrics.on_paste(move || {
            let Some(ui) = weak.upgrade() else { return };
            act(Action::PasteLyrics(ui.invoke_pasted().into()));
        });
    }

    fn wire_prefs(&self) {
        let page = self.ui.global::<Prefs>();
        page.on_flag(|name, on| act_on(|app, _| prefs::flag(app, &name, on)));
        page.on_slide(|name, value| act_on(|app, _| prefs::slide(app, &name, value)));
        page.on_pick(|name, at| act_on(|app, _| prefs::pick(app, &name, usize::try_from(at).ok()?)));
        page.on_press(|name, x, y| act_on(|app, screen| prefs::press(app, screen, &name, x, y)));
        page.on_band(|at, gain| act_on(|app, _| prefs::band(app, usize::try_from(at).ok()?, gain)));
        page.on_typed(|name, text| {
            if let Some(action) = prefs::typed(&name, &text) {
                act(action);
            }
        });
        page.on_left_field(|name, _| {
            if let Some(action) = prefs::left_field(&name) {
                act(action);
            }
        });
        page.on_width(|room| {
            window::with_app(|app, screen| {
                let wide = room > prefs::TWO_COLUMNS;
                let mut view = screen.prefs.borrow_mut();
                if std::mem::replace(&mut view.wide, wide) != wide {
                    view.refresh(app, &screen.ui);
                }
            });
        });
        page.on_moved(|top| window::with_screen(|screen| screen.strip.borrow_mut().top = top));
        page.set_styles(prefs::tiles(None));
    }

    fn wire_stats(&self) {
        let page = self.ui.global::<Stats>();
        page.on_play(|at| act_on(|app, _| stats::play(app, usize::try_from(at).ok()?)));
        page.on_artist(|at| act_on(|app, _| stats::artist(app, usize::try_from(at).ok()?)));
        page.on_menu(|at, x, y| menu_at(x, y, |app, _| stats::menu(app, usize::try_from(at).ok()?)));
        page.on_moved(|top| window::with_screen(|screen| screen.strip.borrow_mut().top = top));
    }

    fn wire_dialogs(&self) {
        let dialog = self.ui.global::<Dialog>();
        dialog.on_close(|| window::with_screen(Screen::close_dialog));
        dialog.on_agree(|| {
            act_on(|app, _| dialogs::agree(app));
            act(Action::Ask(None));
        });
        dialog.on_other(|| act(Action::ClearSongs));
        dialog.on_browser(|| act(Action::BrowserSignIn));
        dialog.on_cookie(|cookie| {
            change(move |app| {
                if let Some(sign_in) = &mut app.sign_in {
                    sign_in.cookie = cookie.into();
                }
            });
            act(Action::CookieSignIn);
        });
        dialog.on_pick_browser(|at| act(Action::PickBrowser(at.max(0) as usize)));
        dialog.on_save_folder(|name, color| act_on(|app, _| dialogs::save_folder(app, &name, color as u8)));
        dialog.on_add_tag(|name| act_on(|app, _| dialogs::tag(app, &name, true)));
        dialog.on_remove_tag(|name| act_on(|app, _| dialogs::tag(app, &name, false)));
    }

    fn wire_pages(&self) {
        let pages = self.ui.global::<Pages>();
        pages.on_seen(|top, height, width| {
            window::with_app(|app, screen| screen.page_seen(app, top, height, width));
        });
        pages.on_open(|line, cell| act_on(|app, screen| screen.activate(app, line, cell)));
        pages.on_like(|line, cell| act_on(|app, screen| screen.item_at(app, line, cell).map(Action::Like)));
        pages.on_menu(|line, cell, x, y| {
            menu_at(x, y, |app, screen| {
                if let Some(id) = screen.folder_at(line, cell) {
                    return app.saved.sidebar.folder(&id).map(|folder| menus::folder(app, folder, None));
                }
                let item = screen.item_at(app, line, cell)?;
                Some(if item.is_song() {
                    menus::song(app, &item, None)
                } else {
                    menus::collection(app, &item, None)
                })
            });
        });
        pages.on_credit(|line, cell, x, y| {
            let found = window::with_app(|app, screen| {
                let item = if cell < 0 {
                    lines::header(app)
                } else {
                    screen.item_at(app, line, cell)
                }?;
                let credits = lines::credits(&item);
                match credits.as_slice() {
                    [(_, id)] => return Some(Action::Go(Route::Browse(id.clone()))),
                    _ => screen.open_menu(menus::artists(&item), x, y),
                }
                None
            });
            if let Some(Some(action)) = found {
                act(action);
            }
        });
        pages.on_album(|line, cell| {
            act_on(|app, screen| Some(Action::Go(Route::Browse(screen.item_at(app, line, cell)?.album_id))));
        });
        pages.on_button(|line, name| {
            let action = window::with_app(|app, screen| screen.page_button(app, line, &name)).flatten();
            if let Some(action) = action {
                act(action);
            }
        });
    }

    fn spec(&self, line: i32) -> Option<What> {
        let strip = self.strip.borrow();
        strip.plan.lines.get(usize::try_from(line).ok()?).map(|spec| spec.what.clone())
    }

    fn folder_at(&self, line: i32, cell: i32) -> Option<String> {
        let What::Tiles { from, .. } = self.spec(line)? else {
            return None;
        };
        match self.shelf.borrow().tiles.get(from + usize::try_from(cell).ok()?)? {
            shelf::Tile::Folder(id) => Some(id.clone()),
            _ => None,
        }
    }

    fn item_at(&self, app: &App, line: i32, cell: i32) -> Option<Item> {
        let What::Items { section, from, .. } = self.spec(line)? else {
            return None;
        };
        let at = from + usize::try_from(cell).ok()?;
        lines::items(app, &self.shelf.borrow(), section).get(at).cloned()
    }

    fn activate(&self, app: &App, line: i32, cell: i32) -> Option<Action> {
        match self.spec(line)? {
            What::Tiles { from, .. } => {
                let shelf = self.shelf.borrow();
                Some(match shelf.tiles.get(from + usize::try_from(cell).ok()?)? {
                    shelf::Tile::Liked => Action::Go(Route::Liked),
                    shelf::Tile::Recent => Action::Go(Route::Recent),
                    shelf::Tile::Folder(id) => Action::LibraryFolder(Some(id.clone())),
                    shelf::Tile::New => Action::OpenFolderEditor(None),
                })
            }
            What::Items { section, from, .. } => {
                let shelf = self.shelf.borrow();
                let items = lines::items(app, &shelf, section);
                let at = from + usize::try_from(cell).ok()?;
                let item = items.get(at)?;
                if !item.is_song() {
                    return (!item.browse_id.is_empty()).then(|| Action::Go(Route::Browse(item.browse_id.clone())));
                }
                if app.now_playing().is_some_and(|playing| playing.video_id == item.video_id) {
                    return Some(Action::Toggle);
                }
                let single = matches!(app.route(), Route::Home | Route::Search(_));
                Some(if single {
                    Action::Play(vec![item.clone()], 0)
                } else {
                    Action::Play(items.to_vec(), at)
                })
            }
            _ => None,
        }
    }

    fn page_button(&self, app: &App, line: i32, name: &str) -> Option<Action> {
        match name {
            "play" => Some(Action::Play(lines::songs(app), 0)),
            "shuffle" => Some(Action::PlayShuffled(lines::songs(app))),
            "offline" => lines::header(app).map(Action::KeepOffline),
            "save" => lines::header(app).map(Action::Pin),
            "pin" => lines::header(app).map(Action::ToggleSidebarPin),
            "share" => lines::header(app).map(Action::Share),
            "clear" => Some(Action::ClearHistory),
            "retry" => Some(Action::Reload),
            "fold" => {
                let What::Heading { section, .. } = self.spec(line)? else {
                    return None;
                };
                if *app.route() == Route::Library {
                    return LibraryTab::EVERY.get(section + 1).map(|tab| Action::LibraryTab(*tab));
                }
                let key = (app.route().clone(), section);
                let opening = {
                    let mut opened = self.opened.borrow_mut();
                    if opened.0.remove(&key) { false } else { opened.0.insert(key) }
                };
                self.show_page(app);
                let page = lines::shown_page(app)?;
                let remote = page.header.as_ref().is_some_and(|header| header.is_artist);
                let more = page.sections.get(section).is_some_and(|part| part.all.is_some());
                (opening && remote && more).then_some(Action::ShowAll(section))
            }
            _ => None,
        }
    }

    fn wire_side(&self) {
        let side = self.ui.global::<Side>();
        side.on_open(|at| act_on(|_, screen| screen.side.borrow().open(at as usize)));
        side.on_menu(|at, x, y| {
            menu_at(x, y, |app, screen| match at {
                -1 => Some(menus::sidebar(app)),
                -2 => Some(menus::accounts(app)),
                at => screen.side.borrow().menu(app, at as usize),
            });
        });
        side.on_carry(|at, where_| {
            window::with_app(|app, screen| screen.side.borrow_mut().carry(app, &screen.ui, at as usize, where_));
        });
        side.on_drop(|at, where_| {
            act_on(|app, screen| screen.side.borrow_mut().drop(app, &screen.ui, at as usize, where_));
        });
    }

    fn wire_queue(&self) {
        let queue = self.ui.global::<Queue>();
        queue.on_seen(|top, height| {
            window::with_app(|app, screen| {
                {
                    let mut view = screen.queue.borrow_mut();
                    (view.top, view.height) = (top.max(0.0), height);
                }
                screen.fill_queue(app);
                screen.sweep_later();
            });
        });
        queue.on_open(|at| act(Action::Jump(at as usize)));
        queue.on_remove(|at| act(Action::Remove(at as usize)));
        queue.on_move(|from, to| act(Action::Move(from as usize, to as usize)));
        queue.on_menu(|at, x, y| {
            menu_at(x, y, |app, _| match at {
                -2 => Some(menus::sleep(app)),
                -1 => app.now_playing().map(|song| menus::song(app, song, None)),
                at => {
                    let at = at as usize;
                    let removable = app.saved.current != Some(at);
                    app.saved.queue.get(at).map(|song| menus::song(app, song, removable.then_some(at)))
                }
            });
        });
    }

    fn wire_player(&self) {
        let now = self.ui.global::<Now>();
        now.on_clock(|seconds| clock((seconds.max(0.0) * 1000.0) as u64).into());
        now.on_seek(|seconds| act(Action::Seek((seconds.max(0.0) * 1000.0) as u64)));
        now.on_set_volume(|volume| act(Action::Volume(volume)));
        now.on_credit_menu(|x, y| {
            let found = window::with_app(|app, screen| {
                let song = app.now_playing()?;
                match lines::credits(song).as_slice() {
                    [(_, id)] => Some(Action::Go(Route::Browse(id.clone()))),
                    _ => {
                        screen.open_menu(menus::artists(song), x, y);
                        None
                    }
                }
            });
            if let Some(Some(action)) = found {
                act(action);
            }
        });
        let shell = self.ui.global::<Shell>();
        shell.on_search_typed(|text| {
            let text = text.to_string();
            change(move |app| {
                app.query = text;
                app.typed = Some(Instant::now());
            });
        });
        let weak = self.ui.as_weak();
        shell.on_search_sent(move |text| {
            let text = text.trim().to_owned();
            if !text.is_empty() {
                change(|app| app.typed = None);
                act(Action::Go(Route::Search(text)));
            }
            if let Some(ui) = weak.upgrade() {
                ui.invoke_release_keys();
            }
        });
    }

    fn wire_menu(&self) {
        let menu = self.ui.global::<Menu>();
        menu.on_pick(|at, swatch| {
            window::with_screen(|screen| screen.pick(at as usize, swatch as u8));
        });
        menu.on_close(|| {
            window::with_screen(Screen::close_menu);
        });
        self.ui.global::<Notice>().on_act(|| {
            act_on(|app, _| app.notice.as_ref()?.action.as_ref().map(|(_, action)| action.clone()));
        });
        let weak = self.ui.as_weak();
        self.ui.global::<Keys>().on_release(move || {
            if let Some(ui) = weak.upgrade() {
                ui.invoke_release_keys();
            }
        });
    }

    fn wire_presses(&self) {
        let press = self.ui.global::<Press>();
        press.on_act(|name, detail| act_on(|app, screen| screen.press(app, &name, &detail)));
        press.on_flag(|name, on| act_on(|_, _| flag(&name, on)));
        press.on_number(|name, value| act_on(|app, _| number(app, &name, value)));
        press.on_pick(|name, at| act_on(|app, _| pick(app, &name, at)));
    }

    fn press(&self, app: &App, name: &str, detail: &str) -> Option<Action> {
        let song = || app.now_playing().cloned();
        Some(match name {
            "go" => Action::Go(match detail {
                "home" => Route::Home,
                "library" => Route::Library,
                "liked" => Route::Liked,
                "recent" => Route::Recent,
                "stats" => Route::Stats,
                "plugins" => Route::Plugins,
                "settings" => Route::Settings,
                _ => return None,
            }),
            "back" => Action::Back,
            "forward" => Action::Forward,
            "toggle" => Action::Toggle,
            "next" => Action::Next,
            "previous" => Action::Previous,
            "shuffle" => Action::ToggleShuffle,
            "repeat" => Action::CycleRepeat,
            "mute" => Action::Mute,
            "queue" => Action::ToggleQueue,
            "expand" => Action::Expand(!app.expanded),
            "lyrics" => {
                let singing = app.expanded && app.saved.lyrics_open;
                act(Action::ShowLyrics(true));
                Action::Expand(!singing)
            }
            "like" => Action::Like(song()?),
            "dislike" => Action::Dislike(song()?),
            "share" => Action::Share(song()?),
            "speed" => Action::Plugins(app.saved.plugins.next_speed()),
            "sign-in" => Action::OpenSignIn,
            "ask" => Action::Ask(Some(match detail {
                "sign-out" => Question::SignOut,
                "reset-stats" => Question::ResetStats,
                _ => return None,
            })),
            "update" => Action::GetUpdate,
            "close-notes" => Action::CloseNotes,
            "new-folder" => Action::OpenFolderEditor(None),
            "side-search" => Action::SidebarToggleSearch,
            "side-all" => Action::SidebarMode(crate::library::SidebarMode::All),
            "side-filter" => {
                let text = detail.to_owned();
                change(move |app| app.sidebar_filter = text);
                return None;
            }
            "lyrics-query" => Action::LyricsQuery(detail.to_owned()),
            "find-lyrics" => Action::FindLyrics,
            "retry-lyrics" => Action::ShowLyrics(true),
            "start-tapping" => Action::StartTapping,
            "stop-tapping" => Action::StopTapping,
            "tap" => Action::TapLine,
            "folders" => Action::LibraryFolder(None),
            "edit-folder" => Action::OpenFolderEditor(app.library_folder.clone()),
            "delete-folder" => Action::DeleteFolder(app.library_folder.clone()?),
            "library-filter" => {
                let text = detail.to_owned();
                change(move |app| app.library_filter = text);
                return None;
            }
            _ => return None,
        })
    }
}

fn flag(name: &str, on: bool) -> Option<Action> {
    Some(match name {
        "collapse" => Action::SidebarCollapsed(on),
        "grid" => Action::LibraryView(if on { LibraryView::Grid } else { LibraryView::List }),
        "romanize" => Action::RomanizeLyrics(on),
        "translate" => Action::TranslateLyrics(on),
        "lyrics-open" => Action::ShowLyrics(on),
        _ => return None,
    })
}

fn number(_: &App, name: &str, value: f32) -> Option<Action> {
    Some(match name {
        "side-width" => Action::SidebarWidth(value),
        "queue-width" => Action::QueueWidth(value),
        "volume-by" => Action::VolumeBy(value * WHEEL_VOLUME),
        _ => return None,
    })
}

fn pick(app: &App, name: &str, at: i32) -> Option<Action> {
    let at = usize::try_from(at).ok()?;
    Some(match name {
        "side-kind" => Action::SidebarKindFilter(KINDS[at.min(KINDS.len() - 1)]),
        "tab" => Action::LibraryTab(*LibraryTab::EVERY.get(at)?),
        "tag" => {
            let tag = app.saved.sidebar.all_tags().into_iter().nth(at)?;
            Action::LibraryTag((app.library_tag.as_deref() != Some(tag.as_str())).then_some(tag))
        }
        "sleep" => Action::Sleep(SleepChoice::Minutes(at as u64)),
        _ => return None,
    })
}
