use crate::effects::Controls;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

const LOUD: f32 = 0.02;
const HOLD: Duration = Duration::from_millis(1500);

#[cfg_attr(not(windows), allow(dead_code))]
fn is_game(program: &str) -> bool {
    let name = program.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    name.starts_with("robloxplayer") || name == "windows10universal.exe"
}

#[derive(Default)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Listening {
    loud_at: Option<Instant>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Listening {
    fn hear(&mut self, peak: f32, now: Instant) -> bool {
        if peak >= LOUD {
            self.loud_at = Some(now);
        }
        self.loud_at.is_some_and(|at| now.duration_since(at) < HOLD)
    }
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    in_front: AtomicBool,
    level: AtomicU32,
}

pub struct Watch {
    shared: Arc<Shared>,
    controls: Arc<Controls>,
}

impl Watch {
    pub fn start(controls: Arc<Controls>, level: f32) -> Self {
        let watch = Self {
            shared: Arc::default(),
            controls,
        };
        watch.set_level(level);
        #[cfg(windows)]
        {
            let (shared, controls) = (watch.shared.clone(), watch.controls.clone());
            std::thread::spawn(move || native::run(&shared, &controls));
        }
        watch
    }

    pub fn set_level(&self, level: f32) {
        self.shared.level.store(level.to_bits(), Relaxed);
    }

    pub fn in_front(&self) -> bool {
        self.shared.in_front.load(Relaxed)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.controls.set_duck(1.0);
    }
}

#[cfg(windows)]
mod native {
    use super::{Controls, Listening, Shared, is_game};
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{Duration, Instant};
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender,
    };
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
    use windows::core::Interface;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    const LISTEN_EVERY: Duration = Duration::from_millis(120);
    const LOOK_EVERY: Duration = Duration::from_secs(3);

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

    fn game_in_front() -> bool {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
        process != 0 && program_of(process).is_some_and(|program| is_game(&program))
    }

    fn game_meters() -> windows::core::Result<Vec<IAudioMeterInformation>> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let manager: IAudioSessionManager2 = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            let mut meters = Vec::new();
            for index in 0..sessions.GetCount()? {
                let Ok(session) = sessions.GetSession(index) else { continue };
                let owner = session.cast::<IAudioSessionControl2>().and_then(|session| session.GetProcessId());
                if owner.ok().and_then(program_of).is_some_and(|program| is_game(&program))
                    && let Ok(meter) = session.cast()
                {
                    meters.push(meter);
                }
            }
            Ok(meters)
        }
    }

    pub fn run(shared: &Shared, controls: &Controls) {
        let ready = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let mut meters = Vec::new();
        let mut looked: Option<Instant> = None;
        let mut listening = Listening::default();
        while !shared.stop.load(Relaxed) {
            let now = Instant::now();
            if looked.is_none_or(|at| now.duration_since(at) >= LOOK_EVERY) {
                looked = Some(now);
                shared.in_front.store(game_in_front(), Relaxed);
                meters = game_meters().unwrap_or_default();
            }
            let peak = meters
                .iter()
                .filter_map(|meter: &IAudioMeterInformation| unsafe { meter.GetPeakValue() }.ok())
                .fold(0.0, f32::max);
            let level = f32::from_bits(shared.level.load(Relaxed));
            controls.set_duck(if listening.hear(peak, now) { level } else { 1.0 });
            if shared.stop.load(Relaxed) {
                break;
            }
            std::thread::sleep(if meters.is_empty() { LOOK_EVERY / 3 } else { LISTEN_EVERY });
        }
        controls.set_duck(1.0);
        drop(meters);
        if ready {
            unsafe { CoUninitialize() };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn looking_for_a_game_works_on_a_computer_without_one() {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            assert!(game_meters().unwrap_or_default().is_empty());
            assert!(program_of(std::process::id()).is_some_and(|program| !is_game(&program)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_roblox_counts_as_the_game() {
        assert!(is_game(r"C:\Users\me\AppData\Local\Froststrap\Versions\v1\RobloxPlayerBeta.exe"));
        assert!(!is_game(r"C:\Roblox\ReelPilot.exe"));
        assert!(!is_game(""));
    }

    #[test]
    fn a_short_silence_in_the_game_does_not_bring_the_music_back() {
        let (mut listening, start) = (Listening::default(), Instant::now());
        assert!(!listening.hear(0.001, start));
        assert!(listening.hear(0.3, start));
        assert!(listening.hear(0.0, start + Duration::from_secs(1)));
        assert!(!listening.hear(0.0, start + Duration::from_secs(2)));
    }
}
