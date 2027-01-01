use crate::app::App;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60);
const FIRST_AFTER: Duration = Duration::from_secs(20);
const FILE: &str = "performance.csv";
const LARGEST: u64 = 256 * 1024;
const HEAD: &str = "time,state,music,private_working_set_mb,working_set_mb,committed_mb,cpu_percent,covers,covers_mb\n";
const MB: f32 = 1_048_576.0;

static LATEST: Mutex<Option<Measure>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measure {
    pub own: u64,
    pub resident: u64,
    pub committed: u64,
    pub cpu: f32,
}

impl Measure {
    pub fn describe(&self) -> String {
        format!("{:.1} MB memory, {:.2}% CPU", self.own as f32 / MB, self.cpu)
    }
}

pub struct Telemetry {
    from: (Instant, Duration),
    due: Instant,
    state: &'static str,
    settled: bool,
}

pub fn latest() -> Option<Measure> {
    *LATEST.lock().unwrap()
}

pub fn file() -> Option<PathBuf> {
    crate::keep::folder(crate::app_id()).map(|folder| folder.join(FILE))
}

fn line(stamp: u64, state: &str, playing: bool, found: &Measure, (covers, bytes): (usize, usize)) -> String {
    format!(
        "{stamp},{state},{},{:.1},{:.1},{:.1},{:.3},{covers},{:.2}\n",
        if playing { "playing" } else { "paused" },
        found.own as f32 / MB,
        found.resident as f32 / MB,
        found.committed as f32 / MB,
        found.cpu,
        bytes as f32 / MB,
    )
}

fn append(file: &Path, line: &str) -> std::io::Result<()> {
    let size = std::fs::metadata(file).map_or(0, |known| known.len());
    if size > LARGEST {
        let old = std::fs::read_to_string(file)?;
        let middle = old.len() / 2;
        let from = old
            .char_indices()
            .find(|(at, letter)| *at > middle && *letter == '\n')
            .map_or(old.len(), |(at, _)| at + 1);
        std::fs::write(file, format!("{HEAD}{}", &old[from..]))?;
    }
    let mut open = std::fs::OpenOptions::new().create(true).append(true).open(file)?;
    if size == 0 {
        open.write_all(HEAD.as_bytes())?;
    }
    open.write_all(line.as_bytes())
}

impl Telemetry {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            from: (now, spent()),
            due: now + FIRST_AFTER,
            state: "open",
            settled: false,
        }
    }

    pub fn note(&mut self, app: &App) {
        let now = Instant::now();
        let state = if app.unseen() { "hidden" } else { "open" };
        if state != self.state {
            self.state = state;
            self.from = (now, spent());
            self.due = now + FIRST_AFTER;
        }
        if now < self.due {
            return;
        }
        if !std::mem::replace(&mut self.settled, true) {
            self.from = (now, spent());
            self.due = now + FIRST_AFTER;
            return;
        }
        self.due = now + EVERY;
        let spent = spent();
        let wall = now.duration_since(self.from.0).as_secs_f32().max(0.001);
        let cores = std::thread::available_parallelism().map_or(1, usize::from) as f32;
        let busy = spent.saturating_sub(self.from.1).as_secs_f32();
        self.from = (now, spent);
        let found = Measure {
            cpu: busy / wall / cores * 100.0,
            ..memory()
        };
        *LATEST.lock().unwrap() = Some(found);
        let Some(file) = file() else { return };
        let line = line(crate::cache::stamp(), state, app.playing(), &found, app.art.held());
        let _ = append(&file, &line);
    }
}

#[cfg(windows)]
fn spent() -> Duration {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut times = [FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    }; 4];
    let [made, ended, system, own] = &mut times;
    if unsafe { GetProcessTimes(GetCurrentProcess(), made, ended, system, own) } == 0 {
        return Duration::ZERO;
    }
    let ticks = |time: &FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Duration::from_nanos((ticks(system) + ticks(own)) * 100)
}

#[cfg(windows)]
fn memory() -> Measure {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut found: PROCESS_MEMORY_COUNTERS_EX2 = unsafe { std::mem::zeroed() };
    let mut ask = |size: usize| {
        found.cb = size as u32;
        unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut found).cast(), size as u32) != 0 }
    };
    let whole = ask(size_of::<PROCESS_MEMORY_COUNTERS_EX2>());
    if !whole && !ask(size_of::<PROCESS_MEMORY_COUNTERS_EX>()) {
        return Measure::default();
    }
    let own = if whole { found.PrivateWorkingSetSize } else { found.WorkingSetSize };
    Measure {
        own: own as u64,
        resident: found.WorkingSetSize as u64,
        committed: found.PrivateUsage as u64,
        cpu: 0.0,
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn spent() -> Duration {
    let mut used: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &raw mut used) };
    let whole = |time: libc::timeval| Duration::new(time.tv_sec as u64, time.tv_usec as u32 * 1000);
    whole(used.ru_utime) + whole(used.ru_stime)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn memory() -> Measure {
    let pages: Vec<u64> = std::fs::read_to_string("/proc/self/statm")
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect();
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
    let at = |index: usize| pages.get(index).copied().unwrap_or(0) * page;
    Measure {
        own: at(1).saturating_sub(at(2)),
        resident: at(1),
        committed: at(5),
        cpu: 0.0,
    }
}

#[cfg(target_os = "macos")]
fn spent() -> Duration {
    Duration::ZERO
}

#[cfg(target_os = "macos")]
fn memory() -> Measure {
    Measure::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_measurement_file_starts_with_its_columns_and_never_grows_without_end() {
        let folder = std::env::temp_dir().join(format!("nightboat-measures-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(FILE);
        let _ = std::fs::remove_file(&file);
        let found = Measure {
            own: 20 * 1_048_576,
            resident: 40 * 1_048_576,
            committed: 30 * 1_048_576,
            cpu: 0.125,
        };
        let row = line(1_800_000_000, "open", true, &found, (12, 1_048_576));
        assert_eq!(row, "1800000000,open,playing,20.0,40.0,30.0,0.125,12,1.00\n");
        assert_eq!(row.matches(',').count(), HEAD.matches(',').count());
        for _ in 0..3 * LARGEST as usize / row.len() {
            append(&file, &row).unwrap();
        }
        let kept = std::fs::read_to_string(&file).unwrap();
        assert!(kept.len() as u64 <= LARGEST + 2 * row.len() as u64);
        assert!(kept.starts_with(HEAD) && kept.ends_with(&row));
        assert!(kept.lines().skip(1).all(|line| line == row.trim_end()));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn this_process_can_be_measured() {
        let found = memory();
        assert!(found.own > 100_000 && found.resident >= found.own && found.committed > 100_000);
        let before = spent();
        let mut sum = 0u64;
        let from = Instant::now();
        while from.elapsed() < Duration::from_millis(60) {
            sum = std::hint::black_box(sum.wrapping_add(1));
        }
        assert!(spent() > before);
    }
}
