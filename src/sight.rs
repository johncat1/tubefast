use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static COVERED: AtomicBool = AtomicBool::new(false);
static SCREEN_OFF: AtomicBool = AtomicBool::new(false);
static MOVING: AtomicBool = AtomicBool::new(false);

pub fn out_of_sight() -> bool {
    COVERED.load(Relaxed) || SCREEN_OFF.load(Relaxed)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn screen_off() -> bool {
    SCREEN_OFF.load(Relaxed)
}

pub fn moving(moving: bool) {
    if MOVING.swap(moving, Relaxed) != moving {
        #[cfg(windows)]
        native::look_again();
    }
}

#[cfg(windows)]
pub use native::{fullscreen, watch};

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(any(windows, test))]
impl Area {
    fn empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    fn shrunk(self, by: i32) -> Self {
        Self {
            left: self.left + by,
            top: self.top + by,
            right: self.right - by,
            bottom: self.bottom - by,
        }
    }

    fn within(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    fn without(self, cover: Self) -> impl Iterator<Item = Self> {
        let shared = self.within(cover);
        let pieces = if shared.empty() {
            [Some(self), None, None, None]
        } else {
            [
                Some(Self {
                    bottom: shared.top,
                    ..self
                }),
                Some(Self {
                    top: shared.bottom,
                    ..self
                }),
                Some(Self {
                    right: shared.left,
                    ..shared_rows(self, shared)
                }),
                Some(Self {
                    left: shared.right,
                    ..shared_rows(self, shared)
                }),
            ]
        };
        pieces.into_iter().flatten().filter(|piece| !piece.empty())
    }
}

#[cfg(any(windows, test))]
fn shared_rows(whole: Area, shared: Area) -> Area {
    Area {
        top: shared.top,
        bottom: shared.bottom,
        ..whole
    }
}

#[cfg(any(windows, test))]
fn hidden_behind(window: Area, covers: impl IntoIterator<Item = Area>) -> bool {
    let mut showing = vec![window];
    for cover in covers {
        showing = showing.into_iter().flat_map(|piece| piece.without(cover)).collect();
        if showing.is_empty() {
            return true;
        }
    }
    false
}

#[cfg(windows)]
mod native {
    use super::{Area, COVERED, MOVING, SCREEN_OFF, hidden_behind};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::OnceLock;
    use std::sync::atomic::Ordering::Relaxed;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, GetWindowRgnBox, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows_sys::Win32::System::Power::{DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING, PowerSettingRegisterNotification};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DEVICE_NOTIFY_CALLBACK, DispatchMessageW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, GW_HWNDPREV, GWL_EXSTYLE,
        GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindow, GetWindowLongPtrW, IsIconic, IsWindowVisible, IsZoomed, KillTimer,
        MSG, PBT_POWERSETTINGCHANGE, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SetTimer, WINEVENT_OUTOFCONTEXT, WM_TIMER, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP,
        WS_EX_TRANSPARENT,
    };
    use windows_sys::core::GUID;

    const DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
    const LOOK_AGAIN_MS: u32 = 1000;
    const ROUNDED_EDGE: i32 = 8;
    const MOST_WINDOWS: usize = 2000;
    const SEE_THROUGH: u32 = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP;

    static THREAD: OnceLock<u32> = OnceLock::new();

    struct Watcher {
        window: HWND,
        timer: usize,
    }

    thread_local! {
        static WATCHER: RefCell<Watcher> = const { RefCell::new(Watcher { window: null_mut(), timer: 0 }) };
    }

    fn area_of(rect: RECT) -> Area {
        Area {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }

    fn drawn_area(window: HWND) -> Option<Area> {
        let mut rect = RECT::default();
        let size = size_of::<RECT>() as u32;
        let found = unsafe { DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut rect).cast(), size) };
        (found >= 0).then(|| area_of(rect))
    }

    fn cloaked(window: HWND) -> bool {
        let mut cloak = 0u32;
        let found = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloak).cast(), size_of::<u32>() as u32) };
        found < 0 || cloak != 0
    }

    fn fills_its_screen(window: HWND, area: Area) -> bool {
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let known = unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut monitor) } != 0;
        let screen = area_of(monitor.rcMonitor);
        known && area.left <= screen.left && area.top <= screen.top && area.right >= screen.right && area.bottom >= screen.bottom
    }

    pub fn fullscreen(window: isize) -> bool {
        let window = window as HWND;
        let maximized = unsafe { IsZoomed(window) } != 0;
        !maximized && !cloaked(window) && drawn_area(window).is_some_and(|area| fills_its_screen(window, area))
    }

    fn solid_area(window: HWND) -> Option<Area> {
        unsafe {
            if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
                return None;
            }
            let look = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & SEE_THROUGH;
            let game = look == WS_EX_NOREDIRECTIONBITMAP
                && GetForegroundWindow() == window
                && drawn_area(window).is_some_and(|area| fills_its_screen(window, area));
            if look != 0 && !game {
                return None;
            }
            let mut shape = RECT::default();
            if GetWindowRgnBox(window, &mut shape) != 0 || cloaked(window) {
                return None;
            }
            let area = drawn_area(window)?;
            let square = IsZoomed(window) != 0 || fills_its_screen(window, area);
            Some(if square { area } else { area.shrunk(ROUNDED_EDGE) }).filter(|area| !area.empty())
        }
    }

    fn every_screen() -> Area {
        let [left, top, width, height] =
            [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|what| unsafe { GetSystemMetrics(what) });
        Area {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    fn covered(window: HWND) -> bool {
        let Some(area) = drawn_area(window).map(|area| area.within(every_screen())) else {
            return false;
        };
        if area.empty() {
            return true;
        }
        let above = |window: &HWND| Some(unsafe { GetWindow(*window, GW_HWNDPREV) }).filter(|next| !next.is_null());
        let windows = std::iter::successors(above(&window), above).take(MOST_WINDOWS);
        hidden_behind(area, windows.filter_map(solid_area))
    }

    fn look() {
        WATCHER.with_borrow_mut(|watcher| unsafe {
            let window = watcher.window;
            let behind = GetForegroundWindow() != window;
            let elsewhere = behind && IsWindowVisible(window) != 0 && IsIconic(window) == 0 && !cloaked(window);
            let watchful = behind && MOVING.load(Relaxed);
            if watchful && watcher.timer == 0 {
                watcher.timer = SetTimer(null_mut(), 0, LOOK_AGAIN_MS, None);
            } else if !watchful && watcher.timer != 0 {
                KillTimer(null_mut(), watcher.timer);
                watcher.timer = 0;
            }
            let covered = elsewhere && covered(window);
            if COVERED.swap(covered, Relaxed) && !covered {
                crate::wake::wake();
            }
        });
    }

    pub fn look_again() {
        if let Some(thread) = THREAD.get() {
            unsafe { PostThreadMessageW(*thread, WM_TIMER, 0, 0) };
        }
    }

    unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
        look();
    }

    unsafe extern "system" fn screen_changed(_: *const c_void, kind: u32, setting: *const c_void) -> u32 {
        if kind == PBT_POWERSETTINGCHANGE && !setting.is_null() {
            let off = unsafe { (*setting.cast::<POWERBROADCAST_SETTING>()).Data[0] } == 0;
            if SCREEN_OFF.swap(off, Relaxed) && !off {
                crate::wake::wake();
            }
        }
        0
    }

    pub fn watch(window: isize) {
        if window == 0 || THREAD.get().is_some() {
            return;
        }
        let _ = std::thread::Builder::new().name("sight".into()).spawn(move || unsafe {
            WATCHER.with_borrow_mut(|watcher| watcher.window = window as HWND);
            let asked = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
                Callback: Some(screen_changed),
                Context: null_mut(),
            };
            let mut registration = null_mut();
            let recipient = (&raw const asked).cast_mut().cast();
            PowerSettingRegisterNotification(&DISPLAY_STATE, DEVICE_NOTIFY_CALLBACK, recipient, &mut registration);
            for event in [EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND] {
                SetWinEventHook(event, event, null_mut(), Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
            }
            let mut message = MSG::default();
            PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE);
            let _ = THREAD.set(GetCurrentThreadId());
            look();
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                if message.message == WM_TIMER {
                    look();
                } else {
                    DispatchMessageW(&message);
                }
            }
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_TOPMOST, SWP_NOACTIVATE, SetWindowPos, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
        };

        fn open(left: i32, side: i32, extra: u32) -> HWND {
            let class: Vec<u16> = "STATIC".encode_utf16().chain(Some(0)).collect();
            let (look, style) = (WS_EX_TOPMOST | extra, WS_POPUP | WS_VISIBLE);
            let nobody = null_mut();
            unsafe {
                CreateWindowExW(
                    look,
                    class.as_ptr(),
                    std::ptr::null(),
                    style,
                    left,
                    left,
                    side,
                    side,
                    nobody,
                    nobody,
                    nobody,
                    nobody.cast(),
                )
            }
        }

        #[test]
        fn real_windows_hide_each_other_only_when_solid_and_large_enough() {
            let window = open(200, 200, 0);
            let glass = open(100, 400, WS_EX_LAYERED);
            assert!(!window.is_null() && !glass.is_null());
            assert!(!covered(window));
            let cover = open(100, 400, 0);
            assert!(covered(window));
            unsafe { SetWindowPos(cover, HWND_TOPMOST, 250, 100, 400, 400, SWP_NOACTIVATE) };
            assert!(!covered(window));
            unsafe { SetWindowPos(cover, HWND_TOPMOST, 100, 100, 400, 400, SWP_NOACTIVATE) };
            assert!(covered(window));
            unsafe { DestroyWindow(cover) };
            assert!(!covered(window));
            let leaving = open(-100, 200, 0);
            assert!(!covered(leaving));
            let corner = open(-10, 300, 0);
            assert!(covered(leaving));
            for left in [glass, window, leaving, corner] {
                unsafe { DestroyWindow(left) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(left: i32, top: i32, right: i32, bottom: i32) -> Area {
        Area { left, top, right, bottom }
    }

    #[test]
    fn a_window_is_hidden_only_when_no_part_of_it_shows() {
        let window = area(100, 100, 1100, 800);
        assert!(hidden_behind(window, [area(0, 0, 1920, 1080)]));
        assert!(hidden_behind(window, [area(0, 0, 600, 1080), area(600, 0, 1920, 1080)]));
        assert!(!hidden_behind(window, [area(0, 0, 600, 1080), area(601, 0, 1920, 1080)]));
        assert!(!hidden_behind(window, [area(101, 100, 1100, 800)]));
        assert!(!hidden_behind(window, [area(300, 300, 500, 500)]));
        assert!(!hidden_behind(window, [area(1100, 100, 1920, 800)]));
        assert!(!hidden_behind(window, []));
    }

    #[test]
    fn what_is_left_around_a_cover_adds_up() {
        let size = |area: Area| (area.right - area.left) * (area.bottom - area.top);
        let window = area(0, 0, 100, 100);
        let left: i32 = window.without(area(20, 30, 60, 50)).map(size).sum();
        assert_eq!(left, 100 * 100 - 40 * 20);
        assert!(area(0, 0, 10, 10).shrunk(8).empty());
    }
}
