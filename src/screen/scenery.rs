use super::{Backdrop, MainWindow, MovingSpot};
use crate::app::App;
use crate::guard::{self, Part};
use crate::look;
use crate::scene::{self, Painted, Wanted};
use crate::window;
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_millis(66);
const AFTER_RESIZING: Duration = Duration::from_millis(260);

pub struct Scenery {
    shown: Cell<Option<Wanted>>,
    asked: Cell<Option<Wanted>>,
    spots: Rc<VecModel<MovingSpot>>,
    clock: Cell<f32>,
    stepped: Cell<Option<Instant>>,
    moving: Timer,
    resizing: Timer,
    size: Cell<[u32; 2]>,
    turn: RefCell<u64>,
}

impl Scenery {
    pub fn new(ui: &MainWindow) -> Self {
        let scenery = Self {
            shown: Cell::default(),
            asked: Cell::default(),
            spots: Rc::default(),
            clock: Cell::new(3.0),
            stepped: Cell::default(),
            moving: Timer::default(),
            resizing: Timer::default(),
            size: Cell::default(),
            turn: RefCell::default(),
        };
        ui.global::<Backdrop>().set_spots(ModelRc::from(scenery.spots.clone()));
        scenery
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
            accent: style.accent,
        };
        if self.asked.replace(Some(wanted)) != Some(wanted) {
            self.paint(wanted);
        }
        self.move_or_rest(app, ui);
    }

    fn paint(&self, wanted: Wanted) {
        let turn = {
            let mut turn = self.turn.borrow_mut();
            *turn += 1;
            *turn
        };
        let work = move || {
            let painted = scene::paint(&wanted);
            let _ = slint::invoke_from_event_loop(move || {
                window::with_screen(|screen| screen.scenery.hang(&screen.ui, wanted, turn, painted));
            });
        };
        let _ = std::thread::Builder::new().name("scene".into()).spawn(work);
    }

    fn hang(&self, ui: &MainWindow, wanted: Wanted, turn: u64, painted: Option<Painted>) {
        let Some(painted) = painted.filter(|_| *self.turn.borrow() == turn && self.asked.get() == Some(wanted)) else {
            return;
        };
        let backdrop = ui.global::<Backdrop>();
        backdrop.set_picture(slint::Image::from_rgb8(painted.picture));
        if let Some(sprite) = &painted.sprite {
            let scale = window::scale().max(0.5);
            backdrop.set_sprite_width(sprite.width() as f32 / scale);
            backdrop.set_sprite_height(sprite.height() as f32 / scale);
        }
        backdrop.set_sprite(
            painted
                .sprite
                .map_or_else(slint::Image::default, slint::Image::from_rgba8_premultiplied),
        );
        self.shown.set(Some(wanted));
        self.place(wanted);
    }

    fn place(&self, wanted: Wanted) {
        let scale = window::scale().max(0.5);
        let spots = scene::spots(wanted.scene, wanted.window, self.clock.get());
        let rows = spots.into_iter().map(|spot| MovingSpot {
            x: spot.x / scale,
            y: spot.y / scale,
            shown: spot.shown,
        });
        super::strip::settle(&self.spots, rows.collect());
    }

    fn move_or_rest(&self, app: &App, _: &MainWindow) {
        let wanted = app.saved.plugins.motion && app.playing() && !app.unseen() && !app.gaming() && !guard::stopped(Part::Background);
        if wanted == self.moving.running() {
            return;
        }
        if !wanted {
            self.moving.stop();
            self.stepped.set(None);
            return;
        }
        self.moving.start(TimerMode::Repeated, FRAME, || {
            window::with_app(|app, screen| screen.scenery.step(app, &screen.ui));
        });
    }

    fn step(&self, app: &App, ui: &MainWindow) {
        self.move_or_rest(app, ui);
        let now = Instant::now();
        let past = self
            .stepped
            .replace(Some(now))
            .map_or(0.0, |before| (now - before).as_secs_f32().min(0.2));
        self.clock.set(self.clock.get() + past);
        if let Some(wanted) = self.shown.get() {
            self.place(wanted);
        }
    }

    pub fn rest(&self, ui: &MainWindow) {
        self.moving.stop();
        self.stepped.set(None);
        self.asked.set(None);
        self.shown.set(None);
        *self.turn.borrow_mut() += 1;
        let backdrop = ui.global::<Backdrop>();
        backdrop.set_picture(slint::Image::default());
        backdrop.set_sprite(slint::Image::default());
    }

    pub fn ready(&self) -> bool {
        self.size.get().contains(&0) || self.shown.get().is_some()
    }
}
