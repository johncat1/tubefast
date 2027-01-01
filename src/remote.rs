use crate::app::Action;
use crate::guard::{self, Part};
use crate::ytm::Item;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

const STATUS_FILE: &str = "now-playing.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct Status {
    title: String,
    artist: String,
    playing: bool,
}

impl Status {
    fn of(item: Option<&Item>, playing: bool) -> Self {
        item.map_or_else(Self::default, |item| Self {
            title: item.title.clone(),
            artist: item.credit().to_owned(),
            playing,
        })
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn wanted(code: usize) -> Option<Action> {
    match code {
        1 => Some(Action::Toggle),
        2 => Some(Action::Next),
        3 => Some(Action::Previous),
        _ => None,
    }
}

fn write(file: &Path, status: &Status) {
    let part = file.with_extension("part");
    let text = serde_json::to_string(status).unwrap_or_default();
    if std::fs::write(&part, text).is_ok() {
        let _ = std::fs::rename(part, file);
    }
}

pub struct Remote {
    writer: Option<Writer>,
    shown: Option<Status>,
    #[cfg(windows)]
    _window: Option<native::Window>,
}

impl Remote {
    pub fn start(press: impl Fn(Action) + Send + 'static) -> Self {
        #[cfg(not(windows))]
        drop(press);
        #[cfg(windows)]
        let window = native::Window::open(press);
        #[cfg(windows)]
        if window.is_none() {
            guard::contained(Part::Abyss, || panic!("the window Abyss talks to could not be opened"));
        }
        let file = crate::keep::folder(crate::app_id()).map(|folder| folder.join(STATUS_FILE));
        Self {
            writer: file.map(Writer::start),
            shown: None,
            #[cfg(windows)]
            _window: window,
        }
    }

    pub fn show(&mut self, item: Option<&Item>, playing: bool) {
        let status = Status::of(item, playing);
        if self.shown.as_ref() == Some(&status) {
            return;
        }
        if let Some(writer) = &self.writer {
            writer.write(status.clone());
        }
        self.shown = Some(status);
    }
}

struct Writer {
    statuses: Option<Sender<Status>>,
    worker: Option<JoinHandle<()>>,
}

impl Writer {
    fn start(file: PathBuf) -> Self {
        let (statuses, inbox) = channel::<Status>();
        let worker = std::thread::spawn(move || {
            guard::contained(Part::Abyss, || {
                while let Ok(status) = inbox.recv() {
                    write(&file, &inbox.try_iter().last().unwrap_or(status));
                }
            });
            let _ = std::fs::remove_file(&file);
        });
        Self {
            statuses: Some(statuses),
            worker: Some(worker),
        }
    }

    fn write(&self, status: Status) {
        if let Some(statuses) = &self.statuses {
            let _ = statuses.send(status);
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        drop(self.statuses.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(windows)]
mod native {
    use super::{Action, wanted};
    use std::cell::RefCell;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, PostThreadMessageW,
        RegisterClassW, WM_APP, WM_QUIT, WNDCLASSW,
    };

    const CLASS: &str = "DriftRemote";
    const PRESSED: u32 = WM_APP + 11;

    type Press = Box<dyn Fn(Action)>;

    thread_local! {
        static PRESS: RefCell<Option<Press>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn receive(window: HWND, message: u32, code: WPARAM, extra: LPARAM) -> LRESULT {
        if message != PRESSED {
            return unsafe { DefWindowProcW(window, message, code, extra) };
        }
        if let Some(action) = wanted(code) {
            PRESS.with(|press| {
                if let Some(press) = press.borrow().as_ref() {
                    press(action);
                }
            });
        }
        0
    }

    pub struct Window {
        thread: u32,
    }

    impl Window {
        pub fn open(press: impl Fn(Action) + Send + 'static) -> Option<Self> {
            let (ready, started) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name("remote".into())
                .spawn(move || unsafe {
                    PRESS.with(|slot| *slot.borrow_mut() = Some(Box::new(press)));
                    let name: Vec<u16> = CLASS.encode_utf16().chain(Some(0)).collect();
                    let instance = GetModuleHandleW(null());
                    let class = WNDCLASSW {
                        lpfnWndProc: Some(receive),
                        hInstance: instance,
                        lpszClassName: name.as_ptr(),
                        ..std::mem::zeroed()
                    };
                    RegisterClassW(&class);
                    let window = CreateWindowExW(0, name.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), instance, null());
                    let _ = ready.send((!window.is_null()).then(|| GetCurrentThreadId()));
                    if window.is_null() {
                        return;
                    }
                    let mut message: MSG = std::mem::zeroed();
                    while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                        DispatchMessageW(&message);
                    }
                    DestroyWindow(window);
                })
                .ok()?;
            let thread = started.recv().ok()??;
            Some(Self { thread })
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, PostMessageW};

        #[test]
        fn a_press_from_another_program_arrives() {
            let (sender, pressed) = std::sync::mpsc::channel();
            let _window = Window::open(move |action| {
                let _ = sender.send(matches!(action, Action::Next));
            })
            .unwrap();
            let name: Vec<u16> = CLASS.encode_utf16().chain(Some(0)).collect();
            unsafe {
                let found = FindWindowExW(HWND_MESSAGE, null_mut(), name.as_ptr(), null());
                assert!(!found.is_null());
                PostMessageW(found, PRESSED, 2, 0);
            }
            assert!(pressed.recv_timeout(std::time::Duration::from_secs(5)).unwrap());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_is_written_away_from_the_window_and_removed_at_the_end() {
        let file = std::env::temp_dir().join(format!("nightboat-writer-{}.json", std::process::id()));
        let writer = Writer::start(file.clone());
        for title in ["one", "two", "three"] {
            writer.write(Status {
                title: title.to_owned(),
                ..Status::default()
            });
        }
        crate::player::fake::until("the newest status is written", || {
            std::fs::read_to_string(&file).is_ok_and(|text| text.contains("three"))
        });
        drop(writer);
        assert!(!file.exists());
    }

    #[test]
    fn the_status_names_the_song_and_is_replaced_whole() {
        let file = std::env::temp_dir().join(format!("nightboat-remote-{}.json", std::process::id()));
        let item = Item {
            title: "Slow \"Tide\"".into(),
            subtitle: "Paper Lanterns".into(),
            video_id: "a".into(),
            ..Item::default()
        };
        write(&file, &Status::of(Some(&item), true));
        let read: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            read,
            serde_json::json!({ "title": "Slow \"Tide\"", "artist": "Paper Lanterns", "playing": true })
        );
        std::fs::remove_file(file).unwrap();
        assert_eq!(Status::of(None, true), Status::default());
        assert!(wanted(0).is_none() && matches!(wanted(1), Some(Action::Toggle)));
    }
}
