#![windows_subsystem = "windows"]
slint::include_modules!();
use slint::{ComponentHandle, ModelRc, VecModel, Timer, TimerMode, SharedPixelBuffer, Rgba8Pixel};
fn cover(i: u32, s: u32) -> slint::Image { let mut b = SharedPixelBuffer::<Rgba8Pixel>::new(s, s); for (n, p) in b.make_mut_slice().iter_mut().enumerate() { let (x, y) = (n as u32 % s, n as u32 / s); *p = Rgba8Pixel { r: (x * 200 / s + i * 20) as u8, g: (y * 200 / s) as u8, b: (i * 37) as u8, a: 255 }; } slint::Image::from_rgba8_premultiplied(b) }
fn main() {
    let ui = Main::new().unwrap();
    ui.set_covers(ModelRc::new(VecModel::from((0..18).map(|i| cover(i, 270)).collect::<Vec<_>>())));
    let w = ui.as_weak(); let t = Timer::default(); let mut n = 0u32;
    let quick = std::env::args().any(|a| a == "--busy");
    t.start(TimerMode::Repeated, std::time::Duration::from_millis(if quick { 41 } else { 1000 }), move || { n += 1; let u = w.unwrap(); u.set_progress((n % 200) as f32 / 200.0); u.set_clock(format!("{}:{:02}", n / 60, n % 60).into());
        if std::env::args().any(|a| a == "--back") { slint::Timer::single_shot(std::time::Duration::from_millis(300), softbuffer::hand_back); }
        #[cfg(windows)] if n == 12 && std::env::args().any(|a| a == "--trim") { unsafe { use windows_sys::Win32::System::Threading::*; SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX); } }
    });
    ui.run().unwrap();
}
