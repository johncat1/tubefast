use crate::effects::Controls;
#[cfg(windows)]
use crate::guard::{self, Part};
use crate::player::Status;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

const LOUD: f32 = 0.02;
const STEADY: Duration = Duration::from_millis(350);
const BLIP_GAP: Duration = Duration::from_millis(300);
const HOLD: Duration = Duration::from_millis(2500);
const OLDEST_ANCESTOR: usize = 8;

const NEVER_GAMES: [&str; 42] = [
    "explorer",
    "applicationframehost",
    "shellexperiencehost",
    "searchhost",
    "startmenuexperiencehost",
    "lockapp",
    "logonui",
    "snippingtool",
    "screenclippinghost",
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "vivaldi",
    "arc",
    "zen",
    "librewolf",
    "vlc",
    "mpv",
    "mpc-hc",
    "mpc-hc64",
    "mpc-be64",
    "potplayermini64",
    "wmplayer",
    "microsoft.media.player",
    "video.ui",
    "photos",
    "powerpnt",
    "obs64",
    "discord",
    "ms-teams",
    "zoom",
    "spotify",
    "netflix",
    "mstsc",
    "code",
    "windowsterminal",
    "claude",
    "abyss",
    "tubefast",
    "drift",
];

#[cfg_attr(not(windows), allow(dead_code))]
fn is_game(program: &str, fullscreen: bool) -> bool {
    let name = program.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    if name.starts_with("robloxplayer") || name == "windows10universal.exe" {
        return true;
    }
    let Some(name) = name.strip_suffix(".exe").filter(|_| fullscreen) else {
        return false;
    };
    !NEVER_GAMES.contains(&name) && !name.starts_with("nightboat") && !name.starts_with("drift-")
}

#[cfg_attr(not(windows), allow(dead_code))]
struct Program {
    parent: u32,
    name: String,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn belongs_to_us(process: u32, own: u32, running: &HashMap<u32, Program>) -> bool {
    let line = std::iter::successors(Some(process), |process| running.get(process).map(|program| program.parent));
    line.take(OLDEST_ANCESTOR).any(|process| {
        let companion = |program: &Program| program.name.to_lowercase().starts_with("abyss");
        process == own || running.get(&process).is_some_and(companion)
    })
}

#[derive(Default)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Listening {
    loud_since: Option<Instant>,
    loud_at: Option<Instant>,
    quieting: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Listening {
    fn hear(&mut self, peak: f32, now: Instant) -> bool {
        if peak >= LOUD {
            self.loud_at = Some(now);
            let since = *self.loud_since.get_or_insert(now);
            self.quieting |= now.duration_since(since) >= STEADY;
        }
        let patience = if self.quieting { HOLD } else { BLIP_GAP };
        if self.loud_at.is_none_or(|at| now.duration_since(at) >= patience) {
            *self = Self::default();
        }
        self.quieting
    }
}

#[cfg(windows)]
pub fn window_in_front() -> Option<isize> {
    native::game_in_front()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wishes {
    pub calm_in_games: bool,
    pub quiet_for_others: bool,
    pub level: f32,
}

impl Wishes {
    pub fn any(self) -> bool {
        self.calm_in_games || self.quiet_for_others
    }
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    calm_in_games: AtomicBool,
    quiet_for_others: AtomicBool,
    in_front: AtomicBool,
    level: AtomicU32,
    #[cfg(all(test, windows))]
    turns: AtomicU32,
}

pub struct Watch {
    shared: Arc<Shared>,
    controls: Arc<Controls>,
    music: Status,
}

impl Watch {
    pub fn start(controls: Arc<Controls>, music: Status, wishes: Wishes) -> Self {
        let watch = Self {
            shared: Arc::default(),
            controls,
            music: music.clone(),
        };
        watch.wish(wishes);
        #[cfg(windows)]
        {
            let (shared, controls) = (watch.shared.clone(), watch.controls.clone());
            guard::run_apart(Part::Volume, move || {
                if !guard::contained(Part::Volume, || native::run(&shared, &controls, &music)) {
                    shared.in_front.store(false, Relaxed);
                    controls.set_duck(1.0);
                }
            });
        }
        watch
    }

    pub fn wish(&self, wishes: Wishes) {
        self.shared.level.store(wishes.level.to_bits(), Relaxed);
        self.shared.calm_in_games.store(wishes.calm_in_games, Relaxed);
        self.shared.quiet_for_others.store(wishes.quiet_for_others, Relaxed);
    }

    pub fn in_front(&self) -> bool {
        self.shared.in_front.load(Relaxed)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.music.stop_waiting();
        self.controls.set_duck(1.0);
    }
}

#[cfg(windows)]
mod native {
    use super::{Controls, Listening, Program, Shared, belongs_to_us, is_game};
    use crate::player::Status;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{Duration, Instant};
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
        eMultimedia, eRender,
    };
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
    use windows::core::Interface;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    const LISTEN_EVERY: Duration = Duration::from_millis(120);
    const WAIT_FOR_SOUND: Duration = Duration::from_millis(500);
    const WAIT_FOR_MUSIC: Duration = Duration::from_secs(60);
    const WAIT_BETWEEN_LOOKS: Duration = Duration::from_secs(1);
    const LOOK_EVERY: Duration = Duration::from_secs(2);

    fn program_of(process: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
            if handle.is_null() {
                return None;
            }
            let mut name = [0u16; 1024];
            let mut length = name.len() as u32;
            let found = QueryFullProcessImageNameW(handle, 0, name.as_mut_ptr(), &mut length) != 0;
            CloseHandle(handle);
            found.then(|| String::from_utf16_lossy(&name[..length as usize]))
        }
    }

    thread_local! {
        static LAST_IN_FRONT: RefCell<(u32, String)> = const { RefCell::new((0, String::new())) };
    }

    pub fn game_in_front() -> Option<isize> {
        let mut process = 0;
        let window = unsafe { GetForegroundWindow() };
        unsafe { GetWindowThreadProcessId(window, &mut process) };
        if process == 0 || process == std::process::id() {
            return None;
        }
        let window = window as isize;
        LAST_IN_FRONT.with_borrow_mut(|(last, program)| {
            if *last != process {
                (*last, *program) = (process, program_of(process).unwrap_or_default());
            }
            is_game(program, crate::sight::fullscreen(window)).then_some(window)
        })
    }

    fn running_programs() -> HashMap<u32, Program> {
        let mut running = HashMap::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return running;
            }
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(snapshot, &mut entry) != 0;
            while more {
                let length = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
                let program = Program {
                    parent: entry.th32ParentProcessID,
                    name: String::from_utf16_lossy(&entry.szExeFile[..length]),
                };
                running.insert(entry.th32ProcessID, program);
                more = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        running
    }

    struct Sound {
        session: IAudioSessionControl2,
        meter: IAudioMeterInformation,
        volume: ISimpleAudioVolume,
    }

    impl Sound {
        fn playing(&self) -> bool {
            unsafe { self.session.GetState() }.is_ok_and(|state| state == AudioSessionStateActive)
        }

        fn peak(&self) -> f32 {
            unsafe {
                let muted = self.volume.GetMute().is_ok_and(|muted| muted.as_bool());
                let volume = if muted { 0.0 } else { self.volume.GetMasterVolume().unwrap_or(1.0) };
                if volume > 0.0 {
                    self.meter.GetPeakValue().unwrap_or(0.0)
                } else {
                    0.0
                }
            }
        }
    }

    fn other_sounds(own_family: &mut HashMap<u32, bool>) -> windows::core::Result<Vec<Sound>> {
        let mut sounds = Vec::new();
        let mut seen = HashMap::new();
        let mut running = None;
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let manager: IAudioSessionManager2 = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for index in 0..sessions.GetCount()? {
                let Ok(session) = sessions
                    .GetSession(index)
                    .and_then(|session| session.cast::<IAudioSessionControl2>())
                else {
                    continue;
                };
                let system_sounds = session.IsSystemSoundsSession().0 == 0;
                let Some(process) = session.GetProcessId().ok().filter(|process| *process != 0 && !system_sounds) else {
                    continue;
                };
                let own = own_family.get(&process).copied().unwrap_or_else(|| {
                    let running = running.get_or_insert_with(running_programs);
                    belongs_to_us(process, std::process::id(), running)
                });
                seen.insert(process, own);
                if !own && let (Ok(meter), Ok(volume)) = (session.cast(), session.cast()) {
                    sounds.push(Sound { session, meter, volume });
                }
            }
        }
        *own_family = seen;
        Ok(sounds)
    }

    pub fn run(shared: &Shared, controls: &Controls, music: &Status) {
        let ready = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let mut sounds = Vec::new();
        let mut own_family = HashMap::new();
        let mut looked: Option<Instant> = None;
        let mut listening = Listening::default();
        while !shared.stop.load(Relaxed) {
            #[cfg(test)]
            shared.turns.fetch_add(1, Relaxed);
            let now = Instant::now();
            let quiet = shared.quiet_for_others.load(Relaxed);
            let listen = quiet && !music.paused();
            if looked.is_none_or(|at| now.duration_since(at) >= LOOK_EVERY) {
                looked = Some(now);
                shared
                    .in_front
                    .store(shared.calm_in_games.load(Relaxed) && game_in_front().is_some(), Relaxed);
                if listen {
                    sounds = other_sounds(&mut own_family).unwrap_or_default();
                }
            }
            let mut wait = WAIT_BETWEEN_LOOKS;
            if listen {
                let playing: Vec<&Sound> = sounds.iter().filter(|sound| sound.playing()).collect();
                let peak = playing.iter().map(|sound| sound.peak()).fold(0.0, f32::max);
                let level = f32::from_bits(shared.level.load(Relaxed));
                let quieting = listening.hear(peak, now);
                controls.set_duck(if quieting { level } else { 1.0 });
                wait = if playing.is_empty() && !quieting {
                    WAIT_FOR_SOUND
                } else {
                    LISTEN_EVERY
                };
            } else if !quiet {
                listening = Listening::default();
                controls.set_duck(1.0);
            }
            if shared.stop.load(Relaxed) {
                break;
            }
            if music.paused() {
                (sounds, looked, listening) = (Vec::new(), None, Listening::default());
                shared.in_front.store(false, Relaxed);
                controls.set_duck(1.0);
                music.wait_for_music(WAIT_FOR_MUSIC);
            } else {
                std::thread::sleep(wait);
            }
        }
        controls.set_duck(1.0);
        drop(sounds);
        if ready {
            unsafe { CoUninitialize() };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn looking_for_other_sounds_works_and_never_finds_this_program() {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let sounds = other_sounds(&mut HashMap::new()).unwrap_or_default();
            assert!(
                sounds
                    .iter()
                    .all(|sound| unsafe { sound.session.GetProcessId() }.is_ok_and(|process| process != std::process::id()))
            );
            assert!(program_of(std::process::id()).is_some_and(|program| !is_game(&program, false)));
        }

        #[test]
        fn nothing_is_watched_while_the_music_is_paused() {
            let wishes = super::super::Wishes {
                calm_in_games: true,
                quiet_for_others: true,
                level: 0.4,
            };
            let music = Status::of_nothing();
            music.pause_for_test(true);
            let watch = super::super::Watch::start(Default::default(), music.clone(), wishes);
            std::thread::sleep(Duration::from_millis(2_500));
            assert_eq!(watch.shared.turns.load(Relaxed), 1);
            music.pause_for_test(false);
            std::thread::sleep(Duration::from_millis(1_500));
            assert!(watch.shared.turns.load(Relaxed) > 1);
        }

        #[test]
        fn this_program_is_among_the_running_ones_with_its_parent() {
            let running = running_programs();
            let own = &running[&std::process::id()];
            assert!(own.name.to_lowercase().ends_with(".exe") && own.parent != 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_games_count_and_browsers_and_videos_do_not() {
        let roblox = r"C:\Users\me\AppData\Local\Froststrap\Versions\v1\RobloxPlayerBeta.exe";
        assert!(is_game(roblox, false) && is_game(roblox, true));
        assert!(is_game(r"D:\Games\Stardew Valley\Stardew Valley.exe", true));
        assert!(!is_game(r"D:\Games\Stardew Valley\Stardew Valley.exe", false));
        for other in ["chrome.exe", "Explorer.EXE", "vlc.exe", "nightboat-arm64.exe", "Drift.exe", ""] {
            assert!(!is_game(other, true), "{other}");
        }
    }

    fn every_tenth(listening: &mut Listening, start: Instant, tenths: std::ops::Range<u64>, peak: f32) -> bool {
        tenths.fold(false, |_, tenth| listening.hear(peak, start + Duration::from_millis(tenth * 100)))
    }

    #[test]
    fn a_notification_leaves_the_music_alone_but_a_video_turns_it_down() {
        let (mut listening, start) = (Listening::default(), Instant::now());
        assert!(!every_tenth(&mut listening, start, 0..3, 0.5));
        assert!(!every_tenth(&mut listening, start, 3..10, 0.0));
        assert!(!every_tenth(&mut listening, start, 10..13, 0.5));
        assert!(!every_tenth(&mut listening, start, 13..20, 0.001));
        assert!(every_tenth(&mut listening, start, 20..25, 0.5));
    }

    #[test]
    fn a_pause_in_speech_does_not_bring_the_music_back_but_the_end_does() {
        let (mut listening, start) = (Listening::default(), Instant::now());
        assert!(every_tenth(&mut listening, start, 0..10, 0.3));
        assert!(every_tenth(&mut listening, start, 10..30, 0.0));
        assert!(every_tenth(&mut listening, start, 30..32, 0.3));
        assert!(!every_tenth(&mut listening, start, 32..60, 0.0));
    }

    #[test]
    fn sounds_from_nightboat_and_abyss_do_not_count_as_another_app() {
        let program = |parent, name: &str| Program {
            parent,
            name: name.to_owned(),
        };
        let running = HashMap::from([
            (1, program(0, "explorer.exe")),
            (10, program(1, "drift-arm64.exe")),
            (20, program(1, "Abyss.exe")),
            (21, program(20, "msedgewebview2.exe")),
            (22, program(21, "msedgewebview2.exe")),
            (30, program(1, "chrome.exe")),
            (31, program(30, "chrome.exe")),
            (40, program(40, "loop.exe")),
        ]);
        let ours = |process| belongs_to_us(process, 10, &running);
        assert!(ours(10) && ours(20) && ours(22));
        assert!(!ours(31) && !ours(40) && !ours(99));
    }
}
