#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod alphabets;
mod app;
mod art;
mod auth;
mod beat;
mod cache;
#[cfg_attr(not(windows), allow(dead_code))]
mod captions;
mod deal;
#[cfg(feature = "demo")]
mod demo;
mod diary;
mod discord;
mod effects;
mod eq;
mod finder;
mod game;
mod guard;
mod heard;
mod hotkeys;
mod icons;
mod keep;
mod lettering;
mod library;
mod links;
mod look;
mod media;
#[cfg(target_os = "macos")]
mod memory;
mod meter;
#[cfg_attr(not(windows), allow(dead_code))]
mod mini;
mod mix;
mod moment;
mod network;
mod opus;
mod pins;
mod playback;
mod player;
mod plugins;
mod popup;
mod remote;
mod requests;
mod romanize;
mod scale;
mod scene;
mod screen;
mod sight;
#[cfg_attr(not(windows), allow(dead_code))]
mod sign;
mod songs;
#[cfg_attr(not(windows), allow(dead_code))]
mod stage;
mod tapping;
mod telemetry;
mod translate;
mod tray;
mod update;
#[cfg_attr(not(windows), allow(dead_code))]
mod verse;
mod wake;
mod window;
mod ytm;

use std::io::Write;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(all(target_os = "macos", not(test)))]
#[global_allocator]
static ALLOCATOR: memory::ReturnsLargeBlocks = memory::ReturnsLargeBlocks;

pub const APP_NAME: &str = "Nightboat";
pub const VERSION: &str = env!("TUBEFAST_VERSION");
const APP_ID: &str = "tubefast";
const CRASH_LOG: &str = "crash.log";
const CRASH_LOG_BYTES: u64 = 64 * 1024;
const PROFILE_FLAG: &str = "--profile";
const PREVIOUS_VERSION_EXIT: Duration = Duration::from_millis(800);
static RESUME: AtomicBool = AtomicBool::new(false);
static PROFILE: OnceLock<String> = OnceLock::new();

pub fn app_id() -> &'static str {
    PROFILE.get().map_or(APP_ID, String::as_str)
}

fn take_profile(arguments: &mut Vec<String>) {
    let Some(at) = arguments.iter().position(|argument| argument == PROFILE_FLAG) else {
        return;
    };
    let name = arguments.drain(at..(at + 2).min(arguments.len())).nth(1).unwrap_or_default();
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        let _ = PROFILE.set(format!("{APP_ID}-{name}"));
    }
}

pub fn profile_arguments() -> Vec<String> {
    let name = PROFILE.get().and_then(|id| id.strip_prefix(APP_ID)?.strip_prefix('-'));
    name.map(|name| vec![PROFILE_FLAG.to_owned(), name.to_owned()]).unwrap_or_default()
}

pub fn resuming() -> bool {
    RESUME.load(Relaxed)
}

fn take_flag(arguments: &mut Vec<String>, flag: &str) -> bool {
    let before = arguments.len();
    arguments.retain(|argument| argument != flag);
    arguments.len() < before
}

#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

#[cfg(not(windows))]
fn attach_console() {}

fn log_crashes() {
    let Some(folder) = keep::folder(app_id()) else { return };
    std::panic::set_hook(Box::new(move |panic| {
        let file = folder.join(CRASH_LOG);
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
        let grown = std::fs::metadata(&file).is_ok_and(|log| log.len() > CRASH_LOG_BYTES);
        let _ = std::fs::create_dir_all(&folder);
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(!grown)
            .write(true)
            .truncate(grown)
            .open(file);
        if let Ok(mut log) = log {
            let _ = writeln!(log, "{APP_NAME} {VERSION} at unix {seconds}: {panic}");
        }
        if !guard::apart() {
            std::process::abort();
        }
    }));
}

fn main() {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    take_profile(&mut arguments);
    log_crashes();
    let updated = take_flag(&mut arguments, update::UPDATED_FLAG);
    RESUME.store(take_flag(&mut arguments, update::RESUME_FLAG), Relaxed);
    if updated {
        std::thread::sleep(PREVIOUS_VERSION_EXIT);
    }
    update::clear_leftovers();
    let mut arguments = arguments.into_iter();
    let (flag, value) = (arguments.next(), arguments.next());
    if flag.as_deref() == Some("--selftest") {
        attach_console();
        match player::selftest(value.as_deref().unwrap_or("daft punk get lucky")) {
            Ok(report) => println!("{report}"),
            Err(error) => {
                eprintln!("selftest failed: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    let (query, autoplay) = match (flag, value) {
        (Some(flag), Some(query)) if flag == "--play" => (Some(query), true),
        (Some(query), None) if !query.starts_with("--") => (Some(query), false),
        _ => (None, false),
    };
    if let Err(problem) = window::run(query, autoplay, updated) {
        attach_console();
        eprintln!("{APP_NAME} could not open its window: {problem}");
        std::process::exit(1);
    }
}
