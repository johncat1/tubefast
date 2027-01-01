use std::sync::atomic::{AtomicBool, Ordering};

static RUNG: AtomicBool = AtomicBool::new(false);

pub fn wake() {
    if RUNG.swap(true, Ordering::SeqCst) {
        return;
    }
    let heard = slint::invoke_from_event_loop(|| {
        RUNG.store(false, Ordering::SeqCst);
        crate::window::tick();
    });
    if heard.is_err() {
        RUNG.store(false, Ordering::SeqCst);
    }
}
