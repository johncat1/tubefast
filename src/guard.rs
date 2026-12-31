use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Popup,
    Lyrics,
    Volume,
    Abyss,
    Background,
    Mini,
}

const PARTS: usize = 6;

static STOPPED: [AtomicBool; PARTS] = [const { AtomicBool::new(false) }; PARTS];

thread_local! {
    static APART: Cell<bool> = const { Cell::new(false) };
}

pub fn stopped(part: Part) -> bool {
    STOPPED[part as usize].load(Relaxed)
}

pub fn forgive(part: Part) {
    STOPPED[part as usize].store(false, Relaxed);
}

pub fn apart() -> bool {
    APART.get()
}

pub fn attempt<T>(work: impl FnOnce() -> T) -> Option<T> {
    let before = APART.replace(true);
    let result = catch_unwind(AssertUnwindSafe(work)).ok();
    APART.set(before);
    result
}

pub fn contained(part: Part, work: impl FnOnce()) -> bool {
    let survived = attempt(work).is_some();
    if !survived {
        STOPPED[part as usize].store(true, Relaxed);
        crate::wake::wake();
    }
    survived
}

pub fn run_apart(part: Part, work: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || contained(part, work));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_plugin_stops_alone_and_says_so_until_forgiven() {
        assert!(!apart());
        let mut seen = false;
        assert!(contained(Part::Popup, || seen = apart()));
        assert!(seen && !apart() && !stopped(Part::Popup));
        let worker = std::thread::spawn(|| contained(Part::Popup, || panic!("on purpose")));
        assert!(!worker.join().unwrap());
        assert!(stopped(Part::Popup) && !stopped(Part::Abyss));
        forgive(Part::Popup);
        assert!(!stopped(Part::Popup));
        let page: Option<u8> = attempt(|| panic!("on purpose"));
        assert!(page.is_none() && attempt(|| 5) == Some(5) && !apart());
    }
}
