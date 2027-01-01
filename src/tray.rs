use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static QUITTING: AtomicBool = AtomicBool::new(false);
static HIDDEN: AtomicBool = AtomicBool::new(false);
static DRAWN: AtomicU64 = AtomicU64::new(0);

pub fn hidden() -> bool {
    HIDDEN.load(Ordering::SeqCst)
}

pub fn picture_drawn() {
    DRAWN.fetch_add(1, Ordering::SeqCst);
}

#[cfg(windows)]
fn wait_for_a_picture(drawn: u64) {
    use std::time::{Duration, Instant};
    const LONGEST: Duration = Duration::from_millis(200);
    const ONTO_THE_SCREEN: Duration = Duration::from_millis(25);
    let started = Instant::now();
    while DRAWN.load(Ordering::SeqCst) == drawn && started.elapsed() < LONGEST {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(ONTO_THE_SCREEN);
}

#[cfg(windows)]
pub fn give_back_memory() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub fn give_back_memory() {
    unsafe { libc::malloc_trim(0) };
}

#[cfg(not(any(windows, all(target_os = "linux", target_env = "gnu"))))]
pub fn give_back_memory() {}

pub fn quitting() -> bool {
    QUITTING.load(Ordering::SeqCst)
}

pub fn begin_quit() {
    QUITTING.store(true, Ordering::SeqCst);
}

#[derive(Debug, PartialEq, Eq)]
pub enum Closing {
    Quit,
    Hide,
}

fn closing(tray_running: bool, quitting: bool) -> Closing {
    if tray_running && !quitting { Closing::Hide } else { Closing::Quit }
}

pub fn on_close_request(tray_running: bool) -> Closing {
    closing(tray_running, quitting())
}

#[cfg(windows)]
mod native {
    use super::begin_quit;
    use std::cell::{Cell, RefCell};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, FindWindowW, GWL_EXSTYLE, GetCursorPos,
        GetForegroundWindow, GetWindowLongPtrW, IsIconic, LoadIconW, MF_STRING, PostMessageW, RegisterClassW, RegisterWindowMessageW,
        SW_HIDE, SW_RESTORE, SW_SHOWNA, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
        WM_APP, WM_CLOSE, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    pub const ICON_RESOURCE: usize = 1;
    pub const TRAY_MESSAGE: u32 = WM_APP + 1;
    const ICON_ID: u32 = 1;
    const SHOW_ID: usize = 1;
    const QUIT_ID: usize = 2;

    #[derive(Clone, Copy)]
    pub enum Choice {
        Show,
        Quit,
    }

    pub struct Handler {
        pub window: isize,
        pub wake: Box<dyn Fn()>,
    }

    thread_local! {
        pub static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
        static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    }

    fn set_cloak(window: HWND, hidden: bool) {
        let hidden = hidden as i32;
        unsafe { DwmSetWindowAttribute(window, DWMWA_CLOAK as u32, (&raw const hidden).cast(), size_of::<i32>() as u32) };
    }

    fn set_taskbar_button(window: HWND, shown: bool) {
        unsafe {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
            let style = if shown {
                (style | WS_EX_APPWINDOW) & !WS_EX_TOOLWINDOW
            } else {
                (style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW
            };
            SetWindowLongPtrW(window, GWL_EXSTYLE, style as isize);
            ShowWindow(window, SW_HIDE);
            ShowWindow(window, SW_SHOWNA);
        }
    }

    pub fn hide(window: HWND) {
        super::HIDDEN.store(true, Ordering::SeqCst);
        set_cloak(window, true);
        set_taskbar_button(window, false);
        unsafe {
            if GetForegroundWindow() == window {
                SetForegroundWindow(FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()));
            }
        }
    }

    pub fn reveal(window: HWND) {
        set_taskbar_button(window, true);
        set_cloak(window, false);
    }

    pub fn come_forward(window: HWND, wake: &dyn Fn()) {
        let drawn = super::DRAWN.load(Ordering::SeqCst);
        if super::HIDDEN.swap(false, Ordering::SeqCst) {
            wake();
            super::wait_for_a_picture(drawn);
        }
        reveal(window);
        unsafe {
            if IsIconic(window) != 0 {
                ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window);
        }
    }

    fn apply(handler: &Handler, choice: Choice) {
        let window = handler.window as HWND;
        unsafe {
            match choice {
                Choice::Show => come_forward(window, &handler.wake),
                Choice::Quit => {
                    begin_quit();
                    PostMessageW(window, WM_CLOSE, 0, 0);
                }
            }
        }
        (handler.wake)();
    }

    pub fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    unsafe fn pick_from_menu(window: HWND) -> Option<Choice> {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return None;
            }
            AppendMenuW(menu, MF_STRING, SHOW_ID, wide("Show Nightboat").as_ptr());
            AppendMenuW(menu, MF_STRING, QUIT_ID, wide("Quit").as_ptr());
            let mut cursor = POINT { x: 0, y: 0 };
            GetCursorPos(&mut cursor);
            SetForegroundWindow(window);
            let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, cursor.x, cursor.y, 0, window, null());
            PostMessageW(window, WM_NULL, 0, 0);
            DestroyMenu(menu);
            match picked as usize {
                SHOW_ID => Some(Choice::Show),
                QUIT_ID => Some(Choice::Quit),
                _ => None,
            }
        }
    }

    unsafe extern "system" fn window_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if message == TRAY_MESSAGE {
            let choice = match lparam as u32 {
                WM_LBUTTONUP => Some(Choice::Show),
                WM_RBUTTONUP => unsafe { pick_from_menu(window) },
                _ => None,
            };
            if let Some(choice) = choice {
                HANDLER.with(|handler| {
                    if let Some(handler) = handler.borrow().as_ref() {
                        apply(handler, choice);
                    }
                });
            }
            return 0;
        }
        if message == TASKBAR_CREATED.get() {
            unsafe { add_icon(window) };
            return 0;
        }
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    pub unsafe fn create_window() -> HWND {
        unsafe {
            let instance = GetModuleHandleW(null());
            let class_name = wide("TubefastTray");
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_procedure),
                hInstance: instance,
                lpszClassName: class_name.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&class);
            TASKBAR_CREATED.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                null(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        }
    }

    fn icon_data(window: HWND) -> NOTIFYICONDATAW {
        unsafe {
            let mut data: NOTIFYICONDATAW = std::mem::zeroed();
            data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = window;
            data.uID = ICON_ID;
            data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            data.uCallbackMessage = TRAY_MESSAGE;
            data.hIcon = LoadIconW(GetModuleHandleW(null()), ICON_RESOURCE as *const u16);
            for (slot, unit) in data.szTip.iter_mut().zip(wide(crate::APP_NAME)) {
                *slot = unit;
            }
            data
        }
    }

    pub unsafe fn add_icon(window: HWND) -> bool {
        unsafe { Shell_NotifyIconW(NIM_ADD, &icon_data(window)) != 0 }
    }

    pub unsafe fn remove_icon(window: HWND) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &icon_data(window));
            DestroyWindow(window);
        }
    }
}

#[cfg(windows)]
pub fn come_forward(window: isize) {
    native::come_forward(window as _, &crate::wake::wake);
}

#[cfg(not(windows))]
pub fn come_forward(_: isize) {
    show();
}

#[cfg(windows)]
pub struct Tray {
    window: isize,
    thread: u32,
    finished: std::sync::mpsc::Receiver<()>,
}

#[cfg(windows)]
impl Tray {
    pub fn start(window: isize) -> Option<Self> {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG};

        let (ready, started) = std::sync::mpsc::channel();
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || unsafe {
                native::HANDLER.with(|handler| {
                    *handler.borrow_mut() = Some(native::Handler {
                        window,
                        wake: Box::new(crate::wake::wake),
                    })
                });
                let tray_window = native::create_window();
                let added = !tray_window.is_null() && native::add_icon(tray_window);
                let _ = ready.send(added.then(|| GetCurrentThreadId()));
                if !added {
                    return;
                }
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                    windows_sys::Win32::UI::WindowsAndMessaging::DispatchMessageW(&message);
                }
                native::remove_icon(tray_window);
                let _ = done.send(());
            })
            .ok()?;
        let thread = started.recv().ok()??;
        Some(Self { window, thread, finished })
    }
}

#[cfg(windows)]
impl Tray {
    pub fn hide(&self) {
        native::hide(self.window as _);
    }
}

#[cfg(windows)]
impl Drop for Tray {
    fn drop(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
        let _ = self.finished.recv_timeout(std::time::Duration::from_millis(300));
    }
}

#[cfg(not(windows))]
const SHOW_ID: &str = "show";
#[cfg(not(windows))]
const QUIT_ID: &str = "quit";

#[cfg(not(windows))]
pub struct Tray {
    _icon: tray_icon::TrayIcon,
}

#[cfg(not(windows))]
fn show() {
    HIDDEN.store(false, Ordering::SeqCst);
    let _ = slint::invoke_from_event_loop(crate::window::reveal);
}

#[cfg(not(windows))]
fn quit() {
    begin_quit();
    crate::wake::wake();
}

#[cfg(not(windows))]
impl Tray {
    pub fn start(_: isize) -> Option<Self> {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem};
        use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        let menu = Menu::new();
        menu.append_items(&[
            &MenuItem::with_id(SHOW_ID, "Show Nightboat", true, None),
            &MenuItem::with_id(QUIT_ID, "Quit", true, None),
        ])
        .ok()?;
        let art = crate::look::app_icon();
        let (width, height) = art.dimensions();
        let icon = TrayIconBuilder::new()
            .with_id("tubefast")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(crate::APP_NAME)
            .with_icon(Icon::from_rgba(art.into_raw(), width, height).ok()?)
            .build()
            .ok()?;
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| match event.id.as_ref() {
            SHOW_ID => show(),
            QUIT_ID => quit(),
            _ => {}
        }));
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show();
            }
        }));
        Some(Self { _icon: icon })
    }

    pub fn hide(&self) {
        HIDDEN.store(true, Ordering::SeqCst);
        crate::window::conceal();
    }
}

#[cfg(not(windows))]
impl Drop for Tray {
    fn drop(&mut self) {
        tray_icon::menu::MenuEvent::set_event_handler(None::<fn(tray_icon::menu::MenuEvent)>);
        tray_icon::TrayIconEvent::set_event_handler(None::<fn(tray_icon::TrayIconEvent)>);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_hides_only_while_the_tray_runs_and_not_quitting() {
        assert_eq!(closing(true, false), Closing::Hide);
        for (tray, leaving) in [(false, false), (true, true), (false, true)] {
            assert_eq!(closing(tray, leaving), Closing::Quit);
        }
    }
}
