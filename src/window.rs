use crate::app::{App, Glance, Start, Wish};
use crate::keep::Shelf;
use crate::screen::Screen;
use crate::telemetry::Telemetry;
use crate::tray::{self, Closing};
use crate::wake;
use egui::{Key, Modifiers};
use serde::{Deserialize, Serialize};
use slint::winit_030::winit::event::{ElementState, MouseButton, WindowEvent};
use slint::winit_030::winit::keyboard::{Key as Typed, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use slint::winit_030::winit::{self, dpi};
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{CloseRequestResponse, ComponentHandle, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

const PLACE_KEY: &str = "window";
const SAVE_EVERY: Duration = Duration::from_secs(30);
const STILL_AFTER: Duration = Duration::from_millis(900);
const LAST_DRAWING: Duration = Duration::from_millis(400);
const COVERS_BACK_WITHIN: Duration = Duration::from_millis(400);
const UNTIL_IT_EXISTS: Duration = Duration::from_millis(15);
const SETTLED_AFTER: Duration = Duration::from_secs(12);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Spot {
    x: f32,
    y: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Place {
    inner_position_pixels: Option<Spot>,
    outer_position_pixels: Option<Spot>,
    fullscreen: bool,
    maximized: bool,
    inner_size_points: Option<Spot>,
}

impl Place {
    fn of(window: &winit::window::Window, scale: f32) -> Self {
        let size = window.inner_size().to_logical::<f32>(f64::from(scale));
        let spot = |at: dpi::PhysicalPosition<i32>| Spot {
            x: at.x as f32,
            y: at.y as f32,
        };
        Self {
            inner_position_pixels: window.inner_position().ok().map(spot),
            outer_position_pixels: window.outer_position().ok().map(spot),
            fullscreen: window.fullscreen().is_some(),
            maximized: window.is_maximized(),
            inner_size_points: Some(Spot {
                x: size.width,
                y: size.height,
            }),
        }
    }

    fn usual(&self) -> bool {
        !self.maximized && !self.fullscreen
    }

    #[cfg(any(windows, test))]
    fn fits(&self, screens: impl Iterator<Item = (dpi::PhysicalPosition<i32>, dpi::PhysicalSize<u32>)>) -> bool {
        let Some(at) = self.outer_position_pixels else { return false };
        screens.into_iter().any(|(corner, size)| {
            let (left, top) = (corner.x as f32, corner.y as f32);
            at.x + 120.0 > left && at.x + 120.0 < left + size.width as f32 && at.y + 8.0 >= top && at.y + 60.0 < top + size.height as f32
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Rest {
    Awake,
    Asleep,
    Waking(Instant),
}

pub struct Session {
    app: RefCell<App>,
    shelf: Rc<RefCell<Shelf>>,
    pub screen: Screen,
    telemetry: RefCell<Telemetry>,
    next: Timer,
    still: Timer,
    settle: Timer,
    saving: Timer,
    wishes: RefCell<Vec<Wish>>,
    focused: Cell<bool>,
    held: Cell<ModifiersState>,
    rest: Cell<Rest>,
    place: RefCell<Place>,
    scale: Cell<f32>,
}

thread_local! {
    static SESSION: RefCell<Option<Rc<Session>>> = const { RefCell::new(None) };
}

fn session() -> Option<Rc<Session>> {
    SESSION.with_borrow(Option::clone)
}

pub fn with_app<R>(ask: impl FnOnce(&App, &Screen) -> R) -> Option<R> {
    let session = session()?;
    let app = session.app.try_borrow().ok()?;
    Some(ask(&app, &session.screen))
}

pub fn with_screen(act: impl FnOnce(&Screen)) {
    if let Some(session) = session() {
        act(&session.screen);
    }
}

pub fn scale() -> f32 {
    session().map_or(1.0, |session| session.scale.get())
}

pub fn still_soon() {
    if let Some(session) = session() {
        session.still.start(TimerMode::SingleShot, STILL_AFTER, || {
            with_screen(|screen| {
                if !screen.moving() {
                    softbuffer::hand_back();
                }
            });
        });
    }
}

pub fn show_in_folder(file: &std::path::Path) {
    if let Some(folder) = file.parent() {
        open_page(&folder.to_string_lossy());
    }
}

pub fn wish(wish: Wish) {
    if let Some(session) = session() {
        session.wishes.borrow_mut().push(wish);
        wake::wake();
    }
}

pub fn tick() {
    if let Some(session) = session() {
        session.tick();
    }
}

pub fn close() {
    tray::begin_quit();
    let _ = slint::quit_event_loop();
}

#[cfg(not(windows))]
pub fn conceal() {
    with_window(|window| window.set_visible(false));
}

#[cfg(not(windows))]
pub fn reveal() {
    with_window(|window| {
        window.set_visible(true);
        window.set_minimized(false);
        window.focus_window();
    });
    wake::wake();
}

#[cfg(not(windows))]
fn with_window(act: impl FnOnce(&winit::window::Window)) {
    if let Some(session) = session() {
        session.screen.ui.window().with_winit_window(act);
    }
}

pub fn copy(words: &str) {
    if let Some(session) = session() {
        session.screen.ui.invoke_copy_text(words.into());
    }
}

#[cfg(windows)]
pub fn open_page(address: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, page) = (wide("open"), wide(address));
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            page.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
}

#[cfg(not(windows))]
pub fn open_page(address: &str) {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    if let Ok(mut child) = std::process::Command::new(opener).arg(address).spawn() {
        let _ = std::thread::Builder::new().spawn(move || child.wait());
    }
}

pub fn run(query: Option<String>, autoplay: bool, updated: bool) -> Result<(), slint::PlatformError> {
    let shelf = Rc::new(RefCell::new(Shelf::open(crate::app_id())));
    let place: Place = shelf.borrow().read(PLACE_KEY).unwrap_or_default();
    let wanted = place.clone();
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(move |attributes| dressed(attributes, &wanted))
        .select()?;
    slint::set_xdg_app_id(crate::app_id())?;
    #[cfg_attr(not(feature = "demo"), allow(unused_mut))]
    let mut app = App::new(Start {
        shelf: shelf.clone(),
        query,
        autoplay,
        updated,
    });
    #[cfg(feature = "demo")]
    crate::demo::furnish(&mut app);
    let screen = Screen::new(&app)?;
    crate::alphabets::offer();
    if let Some(size) = first_size(&place, app.saved.ui_scale.unwrap_or(1.0)) {
        screen.ui.window().set_size(size);
    }
    let session = Rc::new(Session {
        app: RefCell::new(app),
        shelf,
        screen,
        telemetry: RefCell::new(Telemetry::new()),
        next: Timer::default(),
        still: Timer::default(),
        settle: Timer::default(),
        saving: Timer::default(),
        wishes: RefCell::default(),
        focused: Cell::new(true),
        held: Cell::default(),
        rest: Cell::new(Rest::Awake),
        place: RefCell::new(place),
        scale: Cell::new(0.0),
    });
    SESSION.set(Some(session.clone()));
    session.listen();
    session.tick();
    session.screen.ui.show()?;
    Timer::single_shot(Duration::ZERO, met);
    slint::run_event_loop_until_quit()?;
    session.finish();
    SESSION.set(None);
    Ok(())
}

fn first_size(place: &Place, zoom: f32) -> Option<slint::WindowSize> {
    #[cfg(feature = "demo")]
    if let Some([width, height]) = crate::demo::window() {
        return Some(slint::PhysicalSize::new(width, height).into());
    }
    let size = place.inner_size_points.filter(|size| size.x >= 600.0 && size.y >= 400.0)?;
    Some(slint::LogicalSize::new(size.x * zoom, size.y * zoom).into())
}

fn dressed(attributes: winit::window::WindowAttributes, place: &Place) -> winit::window::WindowAttributes {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut attributes = attributes.with_maximized(place.maximized);
    #[cfg(feature = "demo")]
    if crate::demo::window().is_some() {
        return attributes.with_maximized(false);
    }
    #[cfg(windows)]
    if let Some(at) = place.outer_position_pixels.filter(|_| place.fits(screens().into_iter())) {
        attributes = attributes.with_position(dpi::PhysicalPosition::new(at.x as i32, at.y as i32));
    }
    attributes
}

#[cfg(windows)]
fn screens() -> Vec<(dpi::PhysicalPosition<i32>, dpi::PhysicalSize<u32>)> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT, TRUE};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    unsafe extern "system" fn note(_: HMONITOR, _: HDC, area: *mut RECT, found: LPARAM) -> i32 {
        let (area, found) = unsafe { (&*area, &mut *(found as *mut Vec<RECT>)) };
        found.push(*area);
        TRUE
    }
    let mut found: Vec<RECT> = Vec::new();
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(note), (&raw mut found) as LPARAM) };
    found
        .into_iter()
        .map(|area| {
            (
                dpi::PhysicalPosition::new(area.left, area.top),
                dpi::PhysicalSize::new((area.right - area.left) as u32, (area.bottom - area.top) as u32),
            )
        })
        .collect()
}

#[cfg(windows)]
fn handle_of(window: &winit::window::Window) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(window)) => window.hwnd.get(),
        _ => 0,
    }
}

#[cfg(not(windows))]
fn handle_of(_: &winit::window::Window) -> isize {
    0
}

fn met() {
    let Some(session) = session() else { return };
    let Some(window) = session.screen.ui.window().with_winit_window(handle_of) else {
        return Timer::single_shot(UNTIL_IT_EXISTS, met);
    };
    session.app.borrow_mut().meet_window(window);
    session.screen.meet_window(window);
    session.follow_scale();
    session.tick();
    Timer::single_shot(SETTLED_AFTER, || {
        softbuffer::hand_back();
        tray::give_back_memory();
    });
}

impl Session {
    fn listen(self: &Rc<Self>) {
        let ui = &self.screen.ui;
        ui.window().on_close_requested(|| {
            let Some(session) = session() else {
                return CloseRequestResponse::HideWindow;
            };
            if session.app.borrow().on_close() == Closing::Quit {
                close();
            } else {
                wake::wake();
            }
            CloseRequestResponse::KeepWindowShown
        });
        let weak = Rc::downgrade(self);
        ui.window().on_winit_window_event(move |_, event| match weak.upgrade() {
            Some(session) => session.hear(event),
            None => EventResult::Propagate,
        });
        let weak = Rc::downgrade(self);
        self.saving.start(TimerMode::Repeated, SAVE_EVERY, move || {
            if let Some(session) = weak.upgrade() {
                session.save(false);
            }
        });
    }

    fn hear(&self, event: &WindowEvent) -> EventResult {
        match event {
            WindowEvent::RedrawRequested => still_soon(),
            WindowEvent::Focused(focused) => {
                self.focused.set(*focused);
                wake::wake();
            }
            WindowEvent::Resized(size) => {
                self.screen.resized([size.width, size.height]);
                wake::wake();
            }
            WindowEvent::Moved(_) | WindowEvent::Occluded(_) => wake::wake(),
            WindowEvent::ScaleFactorChanged { .. } => {
                self.scale.set(0.0);
                wake::wake();
            }
            WindowEvent::ModifiersChanged(held) => self.held.set(held.state()),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                let step = match button {
                    MouseButton::Back => crate::app::Action::Back,
                    MouseButton::Forward => crate::app::Action::Forward,
                    _ => return EventResult::Propagate,
                };
                wish(Wish::Do(Box::new(step)));
                return EventResult::PreventDefault;
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                return self.press(event);
            }
            _ => {}
        }
        EventResult::Propagate
    }

    fn press(&self, event: &winit::event::KeyEvent) -> EventResult {
        let state = self.held.get();
        let held = Modifiers {
            alt: state.alt_key(),
            ctrl: state.control_key(),
            shift: state.shift_key(),
            mac_cmd: cfg!(target_os = "macos") && state.super_key(),
            command: if cfg!(target_os = "macos") {
                state.super_key()
            } else {
                state.control_key()
            },
        };
        let Some(key) = key_of(event) else { return EventResult::Propagate };
        let Ok(mut app) = self.app.try_borrow_mut() else {
            return EventResult::Propagate;
        };
        if app.recording() {
            app.record(key, held);
            app.changed += 1;
            wake::wake();
            return EventResult::PreventDefault;
        }
        if self.screen.menu_open() {
            return if key == Key::Escape {
                self.screen.close_menu();
                EventResult::PreventDefault
            } else {
                EventResult::Propagate
            };
        }
        if key == Key::Escape && self.screen.dialog_open(&app) {
            drop(app);
            self.screen.close_dialog();
            return EventResult::PreventDefault;
        }
        let (typing, steering) = self.screen.keys_taken();
        if steering && held.is_none() && matches!(key, Key::Space | Key::ArrowUp | Key::ArrowDown | Key::Escape) {
            return EventResult::Propagate;
        }
        let action = app.shortcut(key, held, typing);
        let asked = std::mem::take(&mut app.focus_search);
        drop(app);
        if asked {
            self.screen.focus_search();
        }
        if let Some(action) = action {
            wish(Wish::Do(Box::new(action)));
            return EventResult::PreventDefault;
        }
        if asked {
            EventResult::PreventDefault
        } else {
            EventResult::Propagate
        }
    }

    fn minimized(&self) -> bool {
        self.screen
            .ui
            .window()
            .with_winit_window(|window| window.is_minimized() == Some(true))
            .unwrap_or(false)
    }

    fn follow_scale(&self) {
        let window = self.screen.ui.window();
        let seen = window.with_winit_window(|window| {
            let screen = window.current_monitor().map(|screen| screen.size());
            (
                window.scale_factor() as f32,
                screen.map(|size| [size.width as f32, size.height as f32]),
            )
        });
        let Some((native, monitor)) = seen else { return };
        #[cfg(feature = "demo")]
        let native = crate::demo::scale().unwrap_or(native);
        let wanted = {
            let Ok(mut app) = self.app.try_borrow_mut() else { return };
            app.native_scale = native;
            app.monitor = monitor.or(app.monitor);
            app.absolute_scale()
        };
        if (self.scale.replace(wanted) - wanted).abs() > 0.001 {
            window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: wanted });
            let size = window.size().to_logical(wanted);
            window.dispatch_event(slint::platform::WindowEvent::Resized { size });
            self.screen.rescaled(wanted);
        }
    }

    fn remember_place(&self) {
        if self.minimized() || tray::hidden() {
            return;
        }
        let scale = self.scale.get().max(0.5);
        let found = self.screen.ui.window().with_winit_window(|window| Place::of(window, scale));
        if let Some(found) = found {
            let mut place = self.place.borrow_mut();
            if found.usual() || place.inner_size_points.is_none() {
                *place = found;
            } else {
                (place.maximized, place.fullscreen) = (found.maximized, found.fullscreen);
            }
        }
    }

    fn save(&self, closing: bool) {
        self.remember_place();
        let Ok(mut app) = self.app.try_borrow_mut() else { return };
        let mut shelf = self.shelf.borrow_mut();
        shelf.write(PLACE_KEY, &*self.place.borrow());
        app.save(&mut shelf, closing);
        shelf.flush();
    }

    fn finish(&self) {
        self.save(true);
        *self.shelf.borrow_mut() = Shelf::default();
        self.app.borrow_mut().finish();
    }

    fn tick(&self) {
        if tray::quitting() && cfg!(not(windows)) {
            let _ = slint::quit_event_loop();
        }
        self.follow_scale();
        let Ok(mut app) = self.app.try_borrow_mut() else {
            wake::wake();
            return;
        };
        let glance = Glance {
            minimized: self.minimized(),
            focused: self.focused.get(),
        };
        let wishes = self.wishes.take();
        let next = app.tick(glance, wishes);
        let arrived = app.art.collect();
        self.follow_rest(&app, arrived);
        if self.rest.get() != Rest::Asleep {
            self.screen.refresh(&mut app, arrived);
        }
        self.telemetry.borrow_mut().note(&app);
        drop(app);
        match next {
            Some(wait) => self.next.start(TimerMode::SingleShot, wait.max(Duration::from_millis(8)), tick),
            None => self.next.stop(),
        }
    }

    fn follow_rest(&self, app: &App, arrived: bool) {
        match self.rest.get() {
            Rest::Awake if app.resting() => {
                self.rest.set(Rest::Asleep);
                softbuffer::hold(true);
                app.art.rest(true);
                self.screen.sleep();
                self.settle.start(TimerMode::SingleShot, LAST_DRAWING, || {
                    softbuffer::hand_back();
                    tray::give_back_memory();
                });
            }
            Rest::Asleep if !app.resting() => {
                self.settle.stop();
                app.art.rest(false);
                self.screen.rouse();
                self.rest.set(Rest::Waking(Instant::now()));
                self.settle.start(TimerMode::SingleShot, Duration::from_millis(30), tick);
            }
            Rest::Waking(since) => {
                let waiting = (app.art.waiting() || !self.screen.ready()) && since.elapsed() < COVERS_BACK_WITHIN;
                if waiting || arrived && since.elapsed() < COVERS_BACK_WITHIN {
                    self.settle.start(TimerMode::SingleShot, Duration::from_millis(16), tick);
                } else {
                    self.rest.set(Rest::Awake);
                    softbuffer::hold(false);
                    self.screen.ui.window().request_redraw();
                    self.screen.roused();
                    Timer::single_shot(Duration::from_millis(24), tray::picture_drawn);
                }
            }
            _ => {}
        }
    }
}

fn key_of(event: &winit::event::KeyEvent) -> Option<Key> {
    let named = match &event.logical_key {
        Typed::Named(named) => match named {
            NamedKey::Escape => Some(Key::Escape),
            NamedKey::Space => Some(Key::Space),
            NamedKey::Enter => Some(Key::Enter),
            NamedKey::Tab => Some(Key::Tab),
            NamedKey::Backspace => Some(Key::Backspace),
            NamedKey::Delete => Some(Key::Delete),
            NamedKey::Insert => Some(Key::Insert),
            NamedKey::Home => Some(Key::Home),
            NamedKey::End => Some(Key::End),
            NamedKey::PageUp => Some(Key::PageUp),
            NamedKey::PageDown => Some(Key::PageDown),
            NamedKey::ArrowLeft => Some(Key::ArrowLeft),
            NamedKey::ArrowRight => Some(Key::ArrowRight),
            NamedKey::ArrowUp => Some(Key::ArrowUp),
            NamedKey::ArrowDown => Some(Key::ArrowDown),
            _ => None,
        },
        Typed::Character(text) => Key::from_name(&text.to_uppercase()),
        _ => None,
    };
    named.or_else(|| match event.physical_key {
        PhysicalKey::Code(code) => key_at(code),
        PhysicalKey::Unidentified(_) => None,
    })
}

fn key_at(code: KeyCode) -> Option<Key> {
    let name = format!("{code:?}");
    let plain = name.strip_prefix("Key").or_else(|| name.strip_prefix("Digit")).unwrap_or(&name);
    Key::from_name(plain).or(match code {
        KeyCode::Equal => Some(Key::Equals),
        KeyCode::Minus => Some(Key::Minus),
        KeyCode::BracketLeft => Some(Key::OpenBracket),
        KeyCode::BracketRight => Some(Key::CloseBracket),
        KeyCode::Slash => Some(Key::Slash),
        KeyCode::Numpad0 => Some(Key::Num0),
        KeyCode::NumpadAdd => Some(Key::Plus),
        KeyCode::NumpadSubtract => Some(Key::Minus),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_saved_by_the_earlier_window_is_understood_and_written_the_same_way() {
        let old = "(inner_position_pixels:Some((x:8.0,y:31.0)),outer_position_pixels:Some((x:0.0,y:0.0)),fullscreen:false,maximized:true,inner_size_points:Some((x:1360.0,y:860.0)))";
        let place: Place = ron::from_str(old).unwrap();
        assert!(place.maximized && place.inner_size_points == Some(Spot { x: 1360.0, y: 860.0 }));
        assert_eq!(ron::ser::to_string(&place).unwrap(), old);
    }

    #[test]
    fn the_window_opens_at_the_size_it_was_closed_with() {
        let place = |x: f32, y: f32| Place {
            inner_size_points: Some(Spot { x, y }),
            ..Place::default()
        };
        let at = |zoom| match first_size(&place(1200.0, 800.0), zoom) {
            Some(slint::WindowSize::Logical(size)) => (size.width, size.height),
            _ => (0.0, 0.0),
        };
        assert_eq!((at(1.0), at(1.25)), ((1200.0, 800.0), (1500.0, 1000.0)));
        assert!(first_size(&place(10.0, 10.0), 1.0).is_none() && first_size(&Place::default(), 1.0).is_none());
    }

    #[test]
    fn a_window_left_on_an_unplugged_screen_is_not_put_back_there() {
        let screen = || [(dpi::PhysicalPosition::new(0, 0), dpi::PhysicalSize::new(2304, 1536))].into_iter();
        let at = |x: f32, y: f32| Place {
            outer_position_pixels: Some(Spot { x, y }),
            ..Place::default()
        };
        assert!(at(100.0, 60.0).fits(screen()) && at(-8.0, -8.0).fits(screen()));
        assert!(!at(2600.0, 60.0).fits(screen()) && !at(100.0, 1530.0).fits(screen()));
        assert!(!Place::default().fits(screen()));
    }

    #[test]
    fn keys_are_known_by_where_they_sit_when_their_letter_is_not() {
        assert_eq!(key_at(KeyCode::KeyK), Some(Key::K));
        assert_eq!(key_at(KeyCode::Digit7), Some(Key::Num7));
        assert_eq!(key_at(KeyCode::F5), Some(Key::F5));
        assert_eq!(key_at(KeyCode::BracketLeft), Some(Key::OpenBracket));
        assert_eq!(key_at(KeyCode::CapsLock), None);
    }
}
