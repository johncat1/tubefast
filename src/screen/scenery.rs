use super::{Backdrop, MainWindow};
use crate::app::App;
use crate::effects::BANDS;
use crate::guard::{self, Part};
use crate::look;
use crate::scene::{self, Wanted};
use crate::window;
use egui::Color32;
use sky::{Dock, Sky};
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_millis(50);
const AFTER_RESIZING: Duration = Duration::from_millis(200);
const BAR_PITCH: f32 = 11.0;
const LIVELY: f32 = 0.9;
const CALM: f32 = 0.7;

#[derive(Default)]
struct Dance {
    bands: [f32; BANDS],
    beat: f32,
    bars: Vec<f32>,
}

pub struct Scenery {
    sky: Rc<RefCell<Option<Sky>>>,
    shown: Cell<Option<Wanted>>,
    asked: Cell<Option<Wanted>>,
    inks: Cell<[Color32; 2]>,
    dance: RefCell<Dance>,
    clock: Cell<f32>,
    stepped: Cell<Option<Instant>>,
    moving: Timer,
    resizing: Timer,
    size: Cell<[u32; 2]>,
    turn: Cell<u64>,
}

fn stretched(sky: &mut Sky, size: [u32; 2], rows: Range<u32>, columns: Range<u32>, out: &mut [u32]) {
    let from = sky.window();
    let place = |at: u32, side: usize| (u64::from(at) * u64::from(from[side]) / u64::from(size[side].max(1))) as u32;
    let mut whole = vec![0; from[0] as usize];
    let mut held = None;
    for (y, line) in rows.zip(out.chunks_mut(columns.len())) {
        let row = place(y, 1);
        if held.replace(row) != Some(row) {
            sky.paint(row..row + 1, 0..from[0], &mut whole);
        }
        for (x, pixel) in columns.clone().zip(line) {
            *pixel = whole[place(x, 0) as usize];
        }
    }
}

fn dock(ui: &MainWindow) -> Dock {
    let half = window::scale().max(0.5) / 2.0;
    let (inset, tall) = (14.0 * half, ui.get_dock_height() * half);
    let (left, top) = (ui.get_dock_x() * half, ui.get_dock_y() * half);
    Dock {
        left: left + inset,
        right: left + ui.get_dock_width() * half - inset,
        top: top + tall * 0.46,
        bottom: top + tall - 2.0 * half,
    }
}

impl Scenery {
    pub fn new() -> Self {
        Self {
            sky: Rc::default(),
            shown: Cell::default(),
            asked: Cell::default(),
            inks: Cell::new([Color32::BLACK; 2]),
            dance: RefCell::default(),
            clock: Cell::new(20.0),
            stepped: Cell::default(),
            moving: Timer::default(),
            resizing: Timer::default(),
            size: Cell::default(),
            turn: Cell::default(),
        }
    }

    pub fn resized(&self, size: [u32; 2]) {
        if size.contains(&0) || self.size.replace(size) == size {
            return;
        }
        self.resizing.start(TimerMode::SingleShot, AFTER_RESIZING, || {
            window::with_app(|app, screen| screen.scenery.refresh(app, &screen.ui));
        });
    }

    pub fn refresh(&self, app: &App, ui: &MainWindow) {
        let style = look::style(app.saved.style);
        let window = self.size.get();
        if window.contains(&0) {
            return;
        }
        let wanted = Wanted {
            scene: style.scene,
            window,
            base: style.base,
        };
        if self.asked.replace(Some(wanted)) != Some(wanted) {
            self.paint(wanted);
        }
        self.move_or_rest(app, ui);
    }

    fn paint(&self, wanted: Wanted) {
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        let work = move || {
            let sky = scene::paint(&wanted);
            let _ = slint::invoke_from_event_loop(move || {
                window::with_app(|app, screen| screen.scenery.hang(app, &screen.ui, wanted, turn, sky));
            });
        };
        let _ = std::thread::Builder::new().name("scene".into()).spawn(work);
    }

    fn hang(&self, app: &App, ui: &MainWindow, wanted: Wanted, turn: u64, sky: Option<Sky>) {
        let Some(mut sky) = sky.filter(|_| self.turn.get() == turn && self.asked.get() == Some(wanted)) else {
            return;
        };
        sky.lit(scene::light(look::style(app.saved.style), self.inks.get()));
        sky.advance(self.clock.get());
        self.sky.replace(Some(sky));
        if self.shown.replace(Some(wanted)).is_none() {
            let sky = self.sky.clone();
            softbuffer::lay(Some(Box::new(move |size, rows, columns, out| {
                let Some(sky) = &mut *sky.borrow_mut() else { return };
                if sky.window() == size {
                    sky.paint(rows, columns, out);
                } else {
                    stretched(sky, size, rows, columns, out);
                }
            })));
            ui.global::<Backdrop>().set_laid(true);
        }
        self.show(ui);
    }

    pub fn lit(&self, app_style: u8, inks: [Color32; 2], ui: &MainWindow) {
        self.inks.set(inks);
        if let Some(sky) = &mut *self.sky.borrow_mut() {
            sky.lit(scene::light(look::style(app_style), inks));
        }
        if !self.moving.running() && self.shown.get().is_some() {
            self.show(ui);
        }
    }

    fn show(&self, ui: &MainWindow) {
        self.show_parts(None, ui);
    }

    fn show_parts(&self, parts: Option<softbuffer::Parts>, ui: &MainWindow) {
        if !softbuffer::stir(parts) {
            softbuffer::want_whole();
            ui.window().request_redraw();
        }
    }

    pub fn moving(&self) -> bool {
        self.moving.running()
    }

    fn move_or_rest(&self, app: &App, ui: &MainWindow) {
        let wanted = (app.saved.plugins.motion || app.saved.plugins.visualizer)
            && app.playing()
            && !app.unseen()
            && !app.gaming()
            && !guard::stopped(Part::Background);
        if wanted == self.moving.running() {
            return;
        }
        self.stepped.set(None);
        if wanted {
            self.moving.start(TimerMode::Repeated, FRAME, || {
                window::with_app(|app, screen| screen.scenery.step(app, &screen.ui));
            });
            return;
        }
        self.moving.stop();
        *self.dance.borrow_mut() = Dance::default();
        if let Some(sky) = &mut *self.sky.borrow_mut() {
            sky.dance(&[], 0.0, Dock::default());
            sky.advance(self.clock.get());
        }
        if !app.unseen() {
            self.show(ui);
        }
        window::still_soon();
    }

    fn step(&self, app: &App, ui: &MainWindow) {
        self.move_or_rest(app, ui);
        if !self.moving.running() || self.shown.get().is_none() {
            return;
        }
        let now = Instant::now();
        let past = self
            .stepped
            .replace(Some(now))
            .map_or(0.0, |before| (now - before).as_secs_f32().min(0.2));
        let mut dance = self.dance.borrow_mut();
        let heard = if app.player.loading() { [0.0; BANDS] } else { app.effects.bands() };
        dance.follow(heard, past);
        if app.saved.plugins.motion {
            self.clock.set(self.clock.get() + past * (CALM + LIVELY * dance.beat));
        } else {
            dance.beat = 0.0;
        }
        let dock = dock(ui);
        dance.lay_bars(dock, app.saved.plugins.visualizer);
        let parts = self.sky.borrow_mut().as_mut().and_then(|sky| {
            sky.dance(&dance.bars, dance.beat, dock);
            sky.advance(self.clock.get());
            Some((sky.window(), sky.changes()?))
        });
        drop(dance);
        self.show_parts(parts.as_ref().map(|(size, parts)| (*size, parts.as_slice())), ui);
    }

    pub fn rest(&self, ui: &MainWindow) {
        self.moving.stop();
        self.stepped.set(None);
        self.asked.set(None);
        self.shown.set(None);
        self.turn.set(self.turn.get() + 1);
        softbuffer::lay(None);
        self.sky.replace(None);
        ui.global::<Backdrop>().set_laid(false);
    }

    pub fn ready(&self) -> bool {
        self.size.get().contains(&0) || self.shown.get().is_some()
    }
}

impl Dance {
    fn follow(&mut self, heard: [f32; BANDS], past: f32) {
        for (level, target) in self.bands.iter_mut().zip(heard) {
            let speed = if target > *level { 22.0 } else { 7.0 };
            *level += (target - *level) * (1.0 - (-speed * past).exp());
        }
        let low = self.bands[1..6].iter().sum::<f32>() / 5.0;
        self.beat += (low - self.beat) * (1.0 - (-3.5 * past).exp());
    }

    fn lay_bars(&mut self, dock: Dock, wanted: bool) {
        self.bars.clear();
        if !wanted || self.bands.iter().all(|level| *level < 0.01) {
            return;
        }
        let half = window::scale().max(0.5) / 2.0;
        let count = (((dock.right - dock.left) / (BAR_PITCH * half)) as usize).min(400);
        for index in 0..count {
            let place = index as f32 / count as f32 * (BANDS - 1) as f32;
            let (band, share) = (place as usize, place.fract());
            let level = self.bands[band] + (self.bands[(band + 1).min(BANDS - 1)] - self.bands[band]) * share;
            self.bars.push(level * level);
        }
    }
}
