mod dialogs;
pub mod lines;
mod menus;
mod prefs;
mod scenery;
mod shelf;
mod side;
pub mod singing;
mod stats;
mod strip;
mod wire;

use crate::app::{Action, App, Route, Wish};
use crate::art::Art;
use crate::look;
use crate::playback::Sleep;
use crate::window;
use egui::Color32;
use lines::Opened;
use menus::{Pick, Rows};
use prefs::PrefsView;
use scenery::Scenery;
use shelf::Shelf;
use side::SideView;
use singing::Singing;
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use std::cell::{Cell as Held, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};
use strip::{Strip, What, settle};

#[allow(clippy::all, clippy::pedantic, dead_code)]
mod drawn {
    slint::include_modules!();
}
pub use drawn::*;

const NARROW: f32 = 880.0;
const EDGE: f32 = 12.0;
const RAIL: f32 = 72.0;
const PAGE_LEAST: f32 = 500.0;
const QUEUE_ROW: f32 = 54.0;
const QUEUE_BEYOND: usize = 2;
const COVERS_KEPT_FOR: Duration = Duration::from_millis(2600);
const AFTER_A_DRAWING: Duration = Duration::from_millis(200);
const TINT_STEPS: u32 = 12;
const TINT_STEP: Duration = Duration::from_millis(33);

pub fn tone(color: Color32) -> slint::Color {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    slint::Color::from_argb_u8(a, r, g, b)
}

struct Tint {
    style: u8,
    from: [Color32; 3],
    to: [Color32; 3],
    step: u32,
}

pub struct Screen {
    pub ui: MainWindow,
    art: Rc<Art>,
    scale: Rc<Held<f32>>,
    strip: RefCell<Strip>,
    shelf: RefCell<Shelf>,
    opened: RefCell<Opened>,
    offsets: RefCell<HashMap<Route, f32>>,
    shown_route: RefCell<Option<Route>>,
    side: RefCell<SideView>,
    queue: RefCell<Strip2>,
    menu: RefCell<Rows>,
    menu_model: Rc<VecModel<MenuRow>>,
    seen_change: Held<u64>,
    sweep: Timer,
    dropping: Timer,
    tint: RefCell<Option<Tint>>,
    inks: Held<[Color32; 3]>,
    tinting: Timer,
    title_bar: RefCell<look::TitleBar>,
    dressed: Held<Option<u8>>,
    prefs: RefCell<PrefsView>,
    singing: RefCell<Singing>,
    scenery: Scenery,
    asleep: Held<bool>,
    fit: Held<Fit>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fit {
    narrow: bool,
    beside: bool,
}

impl Fit {
    fn of(width: f32, side: f32, collapsed: bool, queue: f32) -> Self {
        let narrow = width < NARROW;
        let left = EDGE + if collapsed || narrow { RAIL } else { side };
        Self {
            narrow,
            beside: width - left > PAGE_LEAST + queue,
        }
    }
}

struct Strip2 {
    model: Rc<VecModel<QueueRow>>,
    top: f32,
    height: f32,
    playing: String,
}

impl Screen {
    pub fn new(app: &App) -> Result<Self, slint::PlatformError> {
        let ui = MainWindow::new()?;
        let screen = Self {
            art: app.art.clone(),
            scale: Rc::new(Held::new(1.0)),
            strip: RefCell::new(Strip::new()),
            shelf: RefCell::default(),
            opened: RefCell::default(),
            offsets: RefCell::default(),
            shown_route: RefCell::default(),
            side: RefCell::new(SideView::new()),
            queue: RefCell::new(Strip2 {
                model: Rc::new(VecModel::default()),
                top: 0.0,
                height: 0.0,
                playing: String::new(),
            }),
            menu: RefCell::default(),
            menu_model: Rc::new(VecModel::default()),
            seen_change: Held::new(u64::MAX),
            sweep: Timer::default(),
            dropping: Timer::default(),
            tint: RefCell::default(),
            inks: Held::new([Color32::BLACK; 3]),
            tinting: Timer::default(),
            title_bar: RefCell::new(look::TitleBar::new(0)),
            dressed: Held::new(None),
            prefs: RefCell::new(PrefsView::new(&ui)),
            singing: RefCell::new(Singing::new(&ui)),
            scenery: Scenery::new(),
            asleep: Held::new(false),
            fit: Held::default(),
            ui,
        };
        screen.wire();
        Ok(screen)
    }

    pub fn meet_window(&self, window: isize) {
        *self.title_bar.borrow_mut() = look::TitleBar::new(window);
        self.dressed.set(None);
    }

    pub fn rescaled(&self, scale: f32) {
        self.scale.set(scale);
        self.next_round();
    }

    pub fn resized(&self, size: [u32; 2]) {
        self.scenery.resized(size);
    }

    pub fn moving(&self) -> bool {
        self.scenery.moving()
    }

    pub fn ready(&self) -> bool {
        self.scenery.ready()
    }

    fn next_round(&self) {
        self.ui.global::<Covers>().set_turn(self.art.next_round());
    }

    fn sweep_later(&self) {
        let (art, ui) = (self.art.clone(), self.ui.as_weak());
        self.sweep.start(TimerMode::SingleShot, COVERS_KEPT_FOR, move || {
            let Some(ui) = ui.upgrade() else { return };
            ui.global::<Covers>().set_turn(art.next_round());
            window::with_screen(|screen| {
                screen.dropping.start(TimerMode::SingleShot, AFTER_A_DRAWING, {
                    let art = screen.art.clone();
                    move || art.drop_unseen()
                });
            });
        });
    }

    pub fn sleep(&self) {
        self.asleep.set(true);
        self.sweep.stop();
        self.dropping.stop();
        self.close_menu();
        self.ui.global::<Motion>().set_still(true);
        self.ui.set_awake(false);
        self.scenery.rest(&self.ui);
        self.singing.borrow_mut().forget();
        self.next_round();
        self.ui.window().request_redraw();
    }

    pub fn rouse(&self) {
        self.asleep.set(false);
        self.ui.set_awake(true);
        self.seen_change.set(u64::MAX);
        self.next_round();
        self.ui.window().request_redraw();
    }

    pub fn roused(&self) {
        self.ui.global::<Motion>().set_still(false);
    }

    pub fn keys_taken(&self) -> (bool, bool) {
        let keys = self.ui.global::<Keys>();
        (keys.get_typing() > 0, keys.get_steering() > 0)
    }

    pub fn focus_search(&self) {
        let shell = self.ui.global::<Shell>();
        shell.set_search_turn(shell.get_search_turn() + 1);
    }

    pub fn menu_open(&self) -> bool {
        self.ui.global::<Menu>().get_open()
    }

    pub fn close_menu(&self) {
        self.ui.global::<Menu>().set_open(false);
        *self.menu.borrow_mut() = Rows::default();
    }

    pub fn open_menu(&self, rows: Rows, x: f32, y: f32) {
        if rows.rows.is_empty() {
            return;
        }
        let menu = self.ui.global::<Menu>();
        menu.set_open(false);
        self.menu_model.set_vec(rows.rows.clone());
        menu.set_tall(rows.tall());
        menu.set_x(x);
        menu.set_y(y);
        menu.set_open(true);
        self.ui.global::<Hint>().set_text("".into());
        *self.menu.borrow_mut() = rows;
    }

    fn pick(&self, at: usize, swatch: u8) {
        let menu = self.menu.borrow();
        let acts = match menu.picks.get(at) {
            Some(Pick::Act(acts)) => acts.clone(),
            Some(Pick::Color(folder)) => vec![Action::SetFolderColor(folder.clone(), swatch)],
            Some(Pick::Stay(act)) => {
                window::wish(Wish::Do(act.clone()));
                if let Some(mut row) = self.menu_model.row_data(at) {
                    row.on ^= true;
                    self.menu_model.set_row_data(at, row);
                }
                return;
            }
            _ => return,
        };
        drop(menu);
        for act in acts {
            window::wish(Wish::Do(Box::new(act)));
        }
        self.close_menu();
    }

    pub fn dialog_open(&self, app: &App) -> bool {
        app.asking.is_some() || app.sign_in.is_some() || app.folder_editor.is_some() || app.tag_editor.is_some()
    }

    pub fn close_dialog(&self) {
        window::wish(Wish::Change(Box::new(App::close_dialog)));
    }

    pub fn refresh(&self, app: &mut App, arrived: bool) {
        if arrived {
            self.next_round();
            self.sweep_later();
        }
        self.dress(app);
        self.show_player(app);
        self.scenery.refresh(app, &self.ui);
        if app.expanded {
            self.singing.borrow().follow(app, &self.ui);
            if arrived {
                singing::light(app, &self.ui);
            }
        }
        let fit = self.fitting(app);
        if self.seen_change.replace(app.changed) == app.changed && self.fit.get() == fit {
            return;
        }
        self.fit.set(fit);
        self.side.borrow_mut().narrow = fit.narrow;
        self.side.borrow_mut().refresh(app, &self.ui);
        self.show_shell(app);
        self.show_page(app);
        self.show_queue(app);
        self.show_notice(app);
        dialogs::refresh(app, &self.ui);
        if app.expanded {
            self.singing.borrow_mut().refresh(app, &self.ui);
        }
    }

    fn fitting(&self, app: &App) -> Fit {
        let window = self.ui.window();
        let width = window.size().to_logical(window.scale_factor()).width;
        let sidebar = &app.saved.sidebar;
        Fit::of(width, sidebar.width, sidebar.collapsed, app.saved.queue_width)
    }

    fn dress(&self, app: &App) {
        let style = look::style(app.saved.style);
        if self.dressed.replace(Some(app.saved.style)) != Some(app.saved.style) {
            let ink = self.ui.global::<Ink>();
            ink.set_base(tone(style.base));
            ink.set_sheet(tone(style.panel));
            ink.set_raised(tone(style.raised));
            ink.set_text(tone(style.text));
            ink.set_veil(style.veil);
            ink.set_dusk(style.dusk);
            self.title_bar.borrow_mut().paint(style.base, style.text);
        }
        let wanted = app.inks();
        if self.inks.get() == wanted {
            return;
        }
        let from = self.inks.replace(wanted);
        if from[0] == Color32::BLACK || self.asleep.get() {
            return self.put_inks(app.saved.style, wanted);
        }
        *self.tint.borrow_mut() = Some(Tint {
            style: app.saved.style,
            from,
            to: wanted,
            step: 0,
        });
        self.tinting.start(TimerMode::Repeated, TINT_STEP, || {
            window::with_screen(Screen::step_tint);
        });
    }

    fn step_tint(&self) {
        let mut tint = self.tint.borrow_mut();
        let Some(going) = tint.as_mut() else { return self.tinting.stop() };
        going.step += 1;
        let part = going.step as f32 / TINT_STEPS as f32;
        let eased = part * part * (3.0 - 2.0 * part);
        let (style, from, to) = (going.style, going.from, going.to);
        self.put_inks(style, [0, 1, 2].map(|at| from[at].lerp_to_gamma(to[at], eased)));
        if going.step >= TINT_STEPS {
            *tint = None;
            self.tinting.stop();
        }
    }

    fn put_inks(&self, style: u8, [accent, tide, on_accent]: [Color32; 3]) {
        self.scenery.lit(style, [accent, tide], &self.ui);
        let ink = self.ui.global::<Ink>();
        ink.set_accent(tone(accent));
        ink.set_tide(tone(tide));
        ink.set_on_accent(tone(on_accent));
    }

    fn show_player(&self, app: &App) {
        let now = self.ui.global::<Now>();
        let song = app.now_playing();
        let (position, length) = (app.player.position_ms(), app.player.duration_ms());
        let position = position.min(length);
        now.set_any(song.is_some());
        now.set_playing(app.playing());
        now.set_loading(app.player.loading());
        now.set_failed(app.player.failed() && !app.player.loading());
        now.set_elapsed(clock(position).into());
        now.set_total(clock(length).into());
        now.set_seconds(if song.is_some() { length as f32 / 1000.0 } else { 0.0 });
        now.set_played(if length > 0 { position as f32 / length as f32 } else { 0.0 });
        now.set_buffered(if song.is_some() { app.player.buffered() } else { 0.0 });
        now.set_volume(app.saved.volume);
        let minutes = app.sleep.minutes_left(Instant::now());
        now.set_sleeping(app.sleep != Sleep::Off);
        now.set_sleep(
            match (app.sleep, minutes) {
                (Sleep::Off, _) => String::new(),
                (Sleep::EndOfSong, _) => "Stops after this song".to_owned(),
                (_, Some(1)) => "Stops in a minute".to_owned(),
                (_, Some(minutes)) => format!("Stops in {minutes} minutes"),
                _ => "Sleep timer".to_owned(),
            }
            .into(),
        );
        self.ui.global::<Pages>().set_paused(app.player.paused());
    }

    fn show_shell(&self, app: &App) {
        let shell = self.ui.global::<Shell>();
        let lyrics = app.expanded && app.saved.lyrics_open;
        shell.set_page(
            match app.route() {
                _ if lyrics => "lyrics",
                _ if app.expanded => "now",
                Route::Home => "home",
                Route::Library => "library",
                Route::Search(_) => "search",
                Route::Browse(_) => "browse",
                Route::Liked => "liked",
                Route::Recent => "recent",
                Route::Settings => "settings",
                Route::Plugins => "plugins",
                Route::Stats => "stats",
            }
            .into(),
        );
        shell.set_expanded(app.expanded);
        shell.set_may_back(app.at > 0 || app.expanded);
        shell.set_may_forward(app.at + 1 < app.history.len());
        shell.set_queue_open(app.queue_shown());
        if shell.get_beside() != self.fit.get().beside {
            shell.set_beside(self.fit.get().beside);
            shell.set_drawer(false);
        }
        shell.set_queue_width(app.saved.queue_width);
        if shell.get_query() != app.query.as_str() {
            shell.set_query(app.query.as_str().into());
        }
        let now = self.ui.global::<Now>();
        let song = app.now_playing();
        now.set_title(song.map_or("", |song| &song.title).into());
        now.set_credit(song.map_or("", |song| &song.subtitle).into());
        now.set_cover(song.map_or("", |song| app.saved.covers.of(song)).into());
        now.set_liked(song.is_some_and(|song| app.is_liked(song)));
        now.set_disliked(song.is_some_and(|song| app.is_disliked(song)));
        now.set_shuffle(app.saved.shuffle);
        now.set_smart(app.saved.plugins.smart_shuffle);
        now.set_repeat(app.saved.repeat as i32);
        now.set_speed(match (app.saved.plugins.slowed, app.saved.plugins.nightcore) {
            (true, _) => 1,
            (_, true) => 2,
            _ => 0,
        });
    }

    pub fn show_page(&self, app: &App) {
        let pages = self.ui.global::<Pages>();
        let mut strip = self.strip.borrow_mut();
        let route = app.route();
        let fresh = self.shown_route.borrow().as_ref() != Some(route);
        if fresh {
            if let Some(left) = self.shown_route.replace(Some(route.clone())) {
                self.offsets.borrow_mut().insert(left, strip.top);
            }
            strip.top = self.offsets.borrow().get(route).copied().unwrap_or(0.0);
        }
        if matches!(route, Route::Settings | Route::Plugins | Route::Stats) {
            strip.clear();
            if *route == Route::Stats {
                stats::refresh(app, &self.ui);
            } else {
                self.prefs.borrow().refresh(app, &self.ui);
            }
            if fresh {
                self.place_settings(strip.top);
            }
            return;
        }
        if fresh {
            self.prefs.borrow().clear(&self.ui);
        }
        if *route == Route::Library {
            shelf::head(app, &self.ui);
        }
        if strip.width < 100.0 {
            return;
        }
        let (plan, shelf) = lines::plan(app, strip.width, &self.opened.borrow());
        strip.plan = plan;
        *self.shelf.borrow_mut() = shelf;
        let furthest = (strip.plan.total - strip.height).max(0.0);
        let clamped = strip.top.min(furthest);
        pages.set_total(strip.plan.total);
        if fresh || clamped != strip.top {
            strip.top = clamped;
            pages.set_wanted(clamped);
            pages.set_turn(pages.get_turn() + 1);
        }
        self.fill(app, &mut strip);
        self.sweep_later();
    }

    fn place_settings(&self, top: f32) {
        let (prefs, stats) = (self.ui.global::<Prefs>(), self.ui.global::<Stats>());
        prefs.set_wanted(top);
        prefs.set_turn(prefs.get_turn() + 1);
        stats.set_wanted(top);
        stats.set_turn(stats.get_turn() + 1);
    }

    fn fill(&self, app: &App, strip: &mut Strip) {
        let shelf = self.shelf.borrow();
        strip.show(app, &|app, spec| match &spec.what {
            What::Items {
                section,
                from,
                count,
                numbered,
            } => lines::items(app, &shelf, *section)
                .iter()
                .enumerate()
                .skip(*from)
                .take(*count)
                .map(|(at, item)| lines::cell(app, item, numbered.then_some(at + 1)))
                .collect(),
            What::Tiles { from, count } => {
                let tiles = shelf.tiles.iter().skip(*from).take(*count);
                tiles.map(|tile| shelf::tile_cell(app, tile)).collect()
            }
            _ => Vec::new(),
        });
    }

    fn page_seen(&self, app: &App, top: f32, height: f32, width: f32) {
        let mut strip = self.strip.borrow_mut();
        let wider = (strip.width - width).abs() > 0.5;
        (strip.top, strip.height) = (top.max(0.0), height);
        if wider {
            strip.width = width;
            drop(strip);
            return self.show_page(app);
        }
        self.fill(app, &mut strip);
        self.sweep_later();
    }

    pub fn show_queue(&self, app: &App) {
        let ui = self.ui.global::<Queue>();
        let queue = &app.saved.queue;
        let current = app.saved.current.filter(|at| *at < queue.len());
        ui.set_count(queue.len() as i32);
        ui.set_total(queue.len() as f32 * QUEUE_ROW);
        ui.set_upcoming(current.map_or(0, |at| at + 1) as i32);
        let left = current.map_or(queue.len(), |at| queue.len() - at - 1);
        ui.set_summary(
            if left == 0 {
                "Last song".to_owned()
            } else {
                format!("{left} to come")
            }
            .into(),
        );
        let playing = current.map_or("", |at| &queue[at].video_id);
        let mut view = self.queue.borrow_mut();
        if view.playing != playing {
            playing.clone_into(&mut view.playing);
            let at = current.map_or(0, |at| (at + 1).min(queue.len().saturating_sub(1))) as f32 * QUEUE_ROW;
            ui.set_jump_to(at);
            ui.set_jump(ui.get_jump() + 1);
        }
        drop(view);
        self.fill_queue(app);
    }

    fn fill_queue(&self, app: &App) {
        let view = self.queue.borrow();
        let queue = &app.saved.queue;
        let current = app.saved.current;
        let first = ((view.top / QUEUE_ROW) as usize).saturating_sub(QUEUE_BEYOND);
        let last = (((view.top + view.height) / QUEUE_ROW).ceil() as usize + QUEUE_BEYOND).min(queue.len());
        let rows = (first.min(last)..last).map(|at| {
            let song = &queue[at];
            QueueRow {
                title: song.title.as_str().into(),
                detail: song.subtitle.as_str().into(),
                cover: app.saved.covers.of(song).into(),
                y: at as f32 * QUEUE_ROW,
                at: at as i32,
                playing: current == Some(at),
                past: current.is_some_and(|current| at < current),
                linked: !song.artist_id.is_empty(),
                kept: false,
            }
        });
        settle(&view.model, rows.collect());
    }

    fn show_notice(&self, app: &App) {
        let notice = self.ui.global::<Notice>();
        let shown = app.notice.as_ref();
        notice.set_text(shown.map_or("", |notice| &notice.text).into());
        let action = shown.and_then(|notice| notice.action.as_ref());
        notice.set_action(action.map_or("", |(name, _)| name).into());
        notice.set_version(crate::update::title(crate::VERSION).into());
        let news: Vec<slint::SharedString> = app.notes.iter().map(|line| line.as_str().into()).collect();
        notice.set_news(ModelRc::from(Rc::new(VecModel::from(news))));
    }
}

pub fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds / 3600 {
        0 => format!("{}:{:02}", seconds / 60, seconds % 60),
        hours => format!("{hours}:{:02}:{:02}", seconds / 60 % 60, seconds % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_window_folds_the_sidebar_and_lays_the_queue_over_the_page() {
        let fit = |width| Fit::of(width, 244.0, false, 336.0);
        assert_eq!(
            fit(1360.0),
            Fit {
                narrow: false,
                beside: true
            }
        );
        assert_eq!(
            fit(1000.0),
            Fit {
                narrow: false,
                beside: false
            }
        );
        assert_eq!(
            fit(700.0),
            Fit {
                narrow: true,
                beside: false
            }
        );
        assert!(Fit::of(1000.0, 244.0, true, 336.0).beside);
    }
}
