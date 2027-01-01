use crate::art;
use crate::cache::Store;
use crate::guard::{self, Part};
use crate::ytm::Item;
use egui::{self, Color32, ColorImage, Pos2, Rect, Vec2, pos2, vec2};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[cfg(windows)]
pub fn hide_from_capture(window: isize, hidden: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
    let wanted = if hidden { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    window != 0 && unsafe { SetWindowDisplayAffinity(window as _, wanted) != 0 }
}

#[cfg(not(windows))]
pub fn hide_from_capture(_: isize, _: bool) -> bool {
    false
}

pub const CORNERS: u8 = 4;
const COVER_PX: u32 = 128;
const HEIGHT: f32 = 68.0;
const PAD: f32 = 10.0;
const COVER: f32 = 48.0;
const TEXT_GAP: f32 = 12.0;
const TEXT_WIDTH: f32 = 216.0;
const RADIUS: f32 = 13.0;
const COVER_RADIUS: f32 = 7.0;
const MARGIN: f32 = 20.0;
const TRAVEL: f32 = 44.0;
const SLIDE: f32 = 0.32;
const LEAVE: f32 = 0.24;
const STAY: f32 = 4.0;
const LATEST: Duration = Duration::from_secs(8);

static TURN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub fill: Color32,
    pub text: Color32,
    pub faint: Color32,
}

pub struct Words {
    title: ColorImage,
    credit: ColorImage,
}

pub struct Card {
    pub size: [usize; 2],
    pub pixels: Vec<Color32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

pub struct Songs {
    pub agent: ureq::Agent,
    pub disk: Option<Arc<Store>>,
}

pub fn lettering(ctx: &egui::Context, text: &str, font: egui::FontId, scale: f32, width: f32, rows: usize) -> ColorImage {
    let points = ctx.pixels_per_point();
    let font = egui::FontId::new(font.size * scale / points, font.family);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, Color32::WHITE);
    job.wrap = egui::text::TextWrapping {
        max_rows: rows,
        ..egui::text::TextWrapping::truncate_at_width(width * scale / points)
    };
    if rows > 1 {
        job.wrap.break_anywhere = false;
        job.halign = egui::Align::Center;
    }
    inked(ctx, job).0
}

pub struct Spelled {
    pub ink: ColorImage,
    pub cuts: Vec<f32>,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn spelled(ctx: &egui::Context, word: &str, font: egui::FontId, scale: f32, tracking: f32) -> Spelled {
    let points = ctx.pixels_per_point();
    let size = font.size * scale / points;
    let mut job = egui::text::LayoutJob::simple_singleline(word.to_owned(), egui::FontId::new(size, font.family), Color32::WHITE);
    for section in &mut job.sections {
        section.format.extra_letter_spacing = tracking * size;
    }
    let (ink, cuts) = inked(ctx, job);
    Spelled { ink, cuts }
}

fn inked(ctx: &egui::Context, job: egui::text::LayoutJob) -> (ColorImage, Vec<f32>) {
    let points = ctx.pixels_per_point();
    let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
    let atlas = ctx.fonts(|fonts| fonts.image());
    let size = [
        (galley.size().x * points).ceil() as usize,
        (galley.size().y * points).ceil() as usize,
    ];
    let mut drawn = ColorImage::filled(size, Color32::TRANSPARENT);
    for row in &galley.rows {
        for glyph in row.glyphs.iter().filter(|glyph| !glyph.uv_rect.is_nothing()) {
            let corner = (row.pos - galley.rect.min.to_vec2() + glyph.pos.to_vec2() + glyph.uv_rect.offset) * points;
            let (left, top) = (corner.x.round() as i64, corner.y.round() as i64);
            for from_y in glyph.uv_rect.min[1]..glyph.uv_rect.max[1] {
                for from_x in glyph.uv_rect.min[0]..glyph.uv_rect.max[0] {
                    let x = left + i64::from(from_x - glyph.uv_rect.min[0]);
                    let y = top + i64::from(from_y - glyph.uv_rect.min[1]);
                    if (0..size[0] as i64).contains(&x) && (0..size[1] as i64).contains(&y) {
                        let under = &mut drawn[(x as usize, y as usize)];
                        *under = under.blend(atlas[(from_x as usize, from_y as usize)]);
                    }
                }
            }
        }
    }
    let cuts = galley
        .rows
        .iter()
        .flat_map(|row| &row.glyphs)
        .map(|glyph| (glyph.pos.x * points).max(0.0))
        .collect();
    (drawn, cuts)
}

pub fn words(ctx: &egui::Context, item: &Item, fonts: [egui::FontId; 2], scale: f32) -> Words {
    let [title, credit] = fonts;
    Words {
        title: lettering(ctx, &item.title, title, scale, TEXT_WIDTH, 1),
        credit: lettering(ctx, item.credit(), credit, scale, TEXT_WIDTH, 1),
    }
}

pub fn inside(at: Pos2, rect: Rect, radius: f32) -> f32 {
    let beyond = (at - rect.center()).abs() - rect.size() / 2.0 + Vec2::splat(radius);
    let distance = beyond.max(Vec2::ZERO).length() + beyond.max_elem().min(0.0) - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

pub fn stretched(picture: &ColorImage, at: Vec2) -> Color32 {
    let [width, height] = picture.size;
    let across = (at.x * width as f32 - 0.5).clamp(0.0, width as f32 - 1.0);
    let down = (at.y * height as f32 - 0.5).clamp(0.0, height as f32 - 1.0);
    let (left, top) = (across as usize, down as usize);
    let (right, bottom) = ((left + 1).min(width - 1), (top + 1).min(height - 1));
    let upper = picture[(left, top)].lerp_to_gamma(picture[(right, top)], across.fract());
    let lower = picture[(left, bottom)].lerp_to_gamma(picture[(right, bottom)], across.fract());
    upper.lerp_to_gamma(lower, down.fract())
}

pub fn card(paper: Paper, words: &Words, cover: Option<&ColorImage>, scale: f32) -> Card {
    let text_width = words.title.width().max(words.credit.width()) as f32;
    let width = ((PAD + COVER + TEXT_GAP + PAD * 1.6) * scale + text_width).ceil();
    let size = vec2(width, (HEIGHT * scale).round());
    let sheet = Rect::from_min_size(Pos2::ZERO, size);
    let art = Rect::from_min_size(pos2(PAD, PAD) * scale, Vec2::splat(COVER * scale));
    let (across, down) = (size.x as usize, size.y as usize);
    let mut pixels = Vec::with_capacity(across * down);
    for y in 0..down {
        for x in 0..across {
            let at = pos2(x as f32 + 0.5, y as f32 + 0.5);
            let edge = inside(at, sheet, RADIUS * scale);
            let rim = edge - inside(at, sheet.shrink(scale), (RADIUS - 1.0) * scale);
            let mut ink = paper.fill.blend(paper.text.gamma_multiply(0.12 * rim.max(0.0)));
            let shown = inside(at, art, COVER_RADIUS * scale);
            if shown > 0.0 {
                let picture = cover.map_or(paper.text.gamma_multiply(0.08), |cover| {
                    stretched(cover, (at - art.min) / art.size())
                });
                ink = ink.blend(picture.gamma_multiply(shown));
            }
            pixels.push(ink.gamma_multiply(edge));
        }
    }
    let mut card = Card {
        size: [across, down],
        pixels,
    };
    let left = ((PAD + COVER + TEXT_GAP) * scale).round() as usize;
    let lines = words.title.height() + words.credit.height();
    let top = down.saturating_sub(lines) / 2;
    card.write(&words.title, [left, top], paper.text);
    card.write(&words.credit, [left, top + words.title.height()], paper.faint);
    card
}

impl Card {
    fn write(&mut self, words: &ColorImage, [left, top]: [usize; 2], ink: Color32) {
        for y in 0..words.height().min(self.size[1].saturating_sub(top)) {
            for x in 0..words.width().min(self.size[0].saturating_sub(left)) {
                let covered = f32::from(words[(x, y)].a()) / 255.0;
                if covered > 0.0 {
                    let under = &mut self.pixels[(top + y) * self.size[0] + left + x];
                    *under = under.blend(ink.gamma_multiply(covered));
                }
            }
        }
    }
}

fn pose(shown_for: f32, leaving_for: Option<f32>) -> Option<(f32, f32)> {
    let arrived = 1.0 - (1.0 - (shown_for / SLIDE).clamp(0.0, 1.0)).powi(3);
    let left = (leaving_for.unwrap_or(0.0) / LEAVE).clamp(0.0, 1.0);
    (left < 1.0).then_some((arrived * (1.0 - left), (1.0 - arrived) + left * left * arrived))
}

fn on_the_left(corner: u8) -> bool {
    corner & 1 == 0
}

fn resting_place(area: Spot, size: Vec2, corner: u8, scale: f32) -> Pos2 {
    let margin = MARGIN * scale;
    pos2(
        if on_the_left(corner) {
            area.left + margin
        } else {
            area.right - margin - size.x
        },
        if corner < 2 {
            area.top + margin
        } else {
            area.bottom - margin - size.y
        },
    )
}

fn sideways(corner: u8, away: f32, scale: f32) -> f32 {
    let direction = if on_the_left(corner) { -1.0 } else { 1.0 };
    direction * away * TRAVEL * scale
}

pub fn announce(window: isize, corner: u8, item: &Item, paper: Paper, words: Words, scale: f32, songs: Songs) {
    let turn = TURN.fetch_add(1, Relaxed) + 1;
    let url = item.thumb.clone();
    guard::run_apart(Part::Popup, move || {
        crate::meter::this_thread_loads(crate::meter::Kind::Covers);
        let asked = Instant::now();
        let cover = art::fetch(&songs.agent, songs.disk.as_ref(), &url, COVER_PX);
        if TURN.load(Relaxed) == turn && asked.elapsed() < LATEST {
            let card = card(paper, &words, cover.as_ref(), scale);
            drop((words, cover, songs));
            present(window, corner, &card, scale, turn);
        }
    });
}

#[cfg_attr(not(windows), allow(dead_code))]
fn room(screen: Spot, free: Spot, window: Option<Spot>, desktop: bool) -> Spot {
    let fills = |window: Spot| {
        window.left <= screen.left && window.top <= screen.top && window.right >= screen.right && window.bottom >= screen.bottom
    };
    if !desktop && window.is_some_and(fills) { screen } else { free }
}

#[cfg(not(windows))]
pub fn in_front(_: isize) -> Option<isize> {
    None
}

#[cfg(not(windows))]
pub fn scale_over(_: isize) -> f32 {
    1.0
}

#[cfg(not(windows))]
fn present(_: isize, corner: u8, card: &Card, scale: f32, _: u64) {
    let area = Spot {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };
    let size = vec2(card.size[0] as f32, card.size[1] as f32);
    let _ = (
        resting_place(area, size, corner, scale),
        pose(STAY, None),
        sideways(corner, 0.0, scale),
    );
}

#[cfg(windows)]
use native::present;
#[cfg(windows)]
pub use native::{in_front, scale_over};

#[cfg(windows)]
pub mod native {
    use super::{Card, STAY, Spot, TURN, pose, resting_place, room, sideways};
    use egui::vec2;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::DwmFlush;
    use windows_sys::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, ClientToScreen, CreateCompatibleDC,
        CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetMonitorInfoW, HBITMAP, HDC, HMONITOR, MONITOR_DEFAULTTOPRIMARY,
        MONITORINFO, MonitorFromWindow, SelectObject,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE, GetClassNameW, GetClientRect, GetForegroundWindow,
        GetShellWindow, GetWindowLongPtrW, GetWindowRect, HTCAPTION, HWND_TOPMOST, IDC_SIZEALL, LoadCursorW, MA_NOACTIVATE, MSG,
        MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SetCursor, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow, ULW_ALPHA,
        UPDATELAYEREDWINDOWINFO, UpdateLayeredWindow, UpdateLayeredWindowIndirect, WDA_EXCLUDEFROMCAPTURE, WM_EXITSIZEMOVE,
        WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_SETCURSOR, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows_sys::core::{PCWSTR, w};

    type Behaviour = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

    const LOOK_EVERY_MS: u32 = 200;

    pub fn scale_of(window: isize) -> f32 {
        match unsafe { GetDpiForWindow(window as HWND) } {
            0 => 1.0,
            dpi => dpi as f32 / 96.0,
        }
    }

    fn spot(rect: RECT) -> Spot {
        Spot {
            left: rect.left as f32,
            top: rect.top as f32,
            right: rect.right as f32,
            bottom: rect.bottom as f32,
        }
    }

    pub fn in_front(own: isize) -> Option<isize> {
        let window = unsafe { GetForegroundWindow() } as isize;
        (own == 0 || window != own).then_some(window)
    }

    fn screen_under(window: isize) -> HMONITOR {
        unsafe { MonitorFromWindow(window as HWND, MONITOR_DEFAULTTOPRIMARY) }
    }

    pub fn scale_over(window: isize) -> f32 {
        let (mut across, mut down) = (0, 0);
        let found = unsafe { GetDpiForMonitor(screen_under(window), MDT_EFFECTIVE_DPI, &mut across, &mut down) };
        if found >= 0 && across > 0 { across as f32 / 96.0 } else { 1.0 }
    }

    fn is_desktop(window: HWND) -> bool {
        let mut name = [0_u16; 16];
        let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) }.max(0) as usize;
        let name = String::from_utf16_lossy(&name[..length]);
        window.is_null() || window == unsafe { GetShellWindow() } || name == "Progman" || name == "WorkerW"
    }

    pub fn screen_of(window: isize) -> isize {
        screen_under(window) as isize
    }

    pub fn room_over(window: isize) -> Option<Spot> {
        let mut screen = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let known = unsafe { GetMonitorInfoW(screen_under(window), &mut screen) } != 0;
        let window = window as HWND;
        let mut shape = RECT::default();
        let shape = (unsafe { GetWindowRect(window, &mut shape) } != 0).then(|| spot(shape));
        known.then(|| room(spot(screen.rcMonitor), spot(screen.rcWork), shape, is_desktop(window)))
    }

    pub fn fills_the_screen(window: isize) -> bool {
        let mut screen = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut shape = RECT::default();
        let window = window as HWND;
        let known = !is_desktop(window)
            && unsafe { GetMonitorInfoW(screen_under(window as isize), &mut screen) != 0 && GetWindowRect(window, &mut shape) != 0 };
        let whole = screen.rcMonitor;
        known && shape.left <= whole.left && shape.top <= whole.top && shape.right >= whole.right && shape.bottom >= whole.bottom
    }

    pub fn inside_of(window: HWND) -> Option<Spot> {
        let mut inner = RECT::default();
        let mut origin = POINT::default();
        let found = unsafe { GetClientRect(window, &mut inner) != 0 && ClientToScreen(window, &mut origin) != 0 };
        found.then(|| Spot {
            left: origin.x as f32,
            top: origin.y as f32,
            right: (origin.x + inner.right) as f32,
            bottom: (origin.y + inner.bottom) as f32,
        })
    }

    static MOVED: AtomicBool = AtomicBool::new(false);
    static WHEEL: AtomicI32 = AtomicI32::new(0);

    pub fn take_move() -> (bool, i32) {
        (MOVED.swap(false, Relaxed), WHEEL.swap(0, Relaxed))
    }

    unsafe extern "system" fn behave(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
        match message {
            WM_NCHITTEST => HTCAPTION as LRESULT,
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_SETCURSOR => {
                unsafe { SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL)) };
                1
            }
            WM_MOUSEWHEEL => {
                WHEEL.fetch_add(i32::from((wide >> 16) as u16 as i16), Relaxed);
                0
            }
            WM_EXITSIZEMOVE => {
                MOVED.store(true, Relaxed);
                0
            }
            _ => unsafe { DefWindowProcW(window, message, wide, long) },
        }
    }

    pub struct Sheet {
        pub window: HWND,
        canvas: HDC,
        bitmap: HBITMAP,
        size: SIZE,
        drawn: *mut [u8; 4],
    }

    impl Sheet {
        pub fn new(card: &Card) -> Option<Self> {
            let mut sheet = Self::blank(card.size)?;
            for (to, from) in sheet.pixels().iter_mut().zip(&card.pixels) {
                *to = [from.b(), from.g(), from.r(), from.a()];
            }
            Some(sheet)
        }

        pub fn pixels(&mut self) -> &mut [[u8; 4]] {
            unsafe { std::slice::from_raw_parts_mut(self.drawn, self.size.cx as usize * self.size.cy as usize) }
        }

        pub fn blank(size: [usize; 2]) -> Option<Self> {
            Self::with(size, w!("NightboatSong"), w!("Nightboat song"), behave, true)
        }

        pub fn with(size: [usize; 2], class: PCWSTR, title: PCWSTR, behave: Behaviour, through: bool) -> Option<Self> {
            let clicks = if through { WS_EX_TRANSPARENT } else { 0 };
            let size = SIZE {
                cx: size[0] as i32,
                cy: size[1] as i32,
            };
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.cx,
                    biHeight: -size.cy,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            unsafe {
                let program = GetModuleHandleW(null());
                let kind = WNDCLASSW {
                    lpfnWndProc: Some(behave),
                    hInstance: program,
                    lpszClassName: class,
                    ..std::mem::zeroed()
                };
                RegisterClassW(&kind);
                let window = CreateWindowExW(
                    WS_EX_LAYERED | clicks | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                    class,
                    title,
                    WS_POPUP,
                    0,
                    0,
                    size.cx,
                    size.cy,
                    null_mut(),
                    null_mut(),
                    program,
                    null(),
                );
                if window.is_null() {
                    return None;
                }
                SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
                let mut pixels: *mut c_void = null_mut();
                let canvas = CreateCompatibleDC(null_mut());
                let bitmap = CreateDIBSection(canvas, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
                let sheet = Self {
                    window,
                    canvas,
                    bitmap,
                    size,
                    drawn: pixels.cast(),
                };
                if bitmap.is_null() || pixels.is_null() {
                    return None;
                }
                SelectObject(canvas, bitmap);
                Some(sheet)
            }
        }

        pub fn place(&self, left: f32, top: f32, opacity: f32) -> bool {
            let at = POINT {
                x: left.round() as i32,
                y: top.round() as i32,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            unsafe {
                UpdateLayeredWindow(
                    self.window,
                    null_mut(),
                    &at,
                    &self.size,
                    self.canvas,
                    &POINT::default(),
                    0,
                    &blend,
                    ULW_ALPHA,
                ) != 0
            }
        }

        pub fn place_part(&self, left: f32, top: f32, opacity: f32, part: Option<[usize; 4]>) -> bool {
            let at = POINT {
                x: left as i32,
                y: top as i32,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let part = part.map(|[left, top, right, bottom]| RECT {
                left: left as i32,
                top: top as i32,
                right: right as i32,
                bottom: bottom as i32,
            });
            let from = POINT::default();
            let update = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: null_mut(),
                pptDst: &at,
                psize: &self.size,
                hdcSrc: self.canvas,
                pptSrc: &from,
                crKey: 0,
                pblend: &blend,
                dwFlags: ULW_ALPHA,
                prcDirty: part.as_ref().map_or(null(), std::ptr::from_ref),
            };
            unsafe { UpdateLayeredWindowIndirect(self.window, &update) != 0 }
        }

        pub fn let_be_moved(&self, movable: bool) {
            unsafe {
                let style = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
                let through = WS_EX_TRANSPARENT as isize;
                let wanted = if movable { style & !through } else { style | through };
                if wanted != style {
                    SetWindowLongPtrW(self.window, GWL_EXSTYLE, wanted);
                }
            }
        }

        pub fn middle(&self) -> Option<(f32, f32)> {
            let mut shape = RECT::default();
            let known = unsafe { GetWindowRect(self.window, &mut shape) } != 0;
            known.then(|| ((shape.left + shape.right) as f32 / 2.0, (shape.top + shape.bottom) as f32 / 2.0))
        }

        pub fn raise(&self) {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            unsafe { SetWindowPos(self.window, HWND_TOPMOST, 0, 0, 0, 0, flags) };
        }

        pub fn show(&self) {
            unsafe { ShowWindow(self.window, SW_SHOWNOACTIVATE) };
        }
    }

    impl Drop for Sheet {
        fn drop(&mut self) {
            unsafe {
                DestroyWindow(self.window);
                DeleteDC(self.canvas);
                DeleteObject(self.bitmap);
            }
        }
    }

    pub fn answer_messages() {
        let mut message = MSG::default();
        unsafe {
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
    }

    pub fn next_frame() {
        if unsafe { DwmFlush() } != 0 {
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
    }

    pub(super) fn present(under: isize, corner: u8, card: &Card, scale: f32, turn: u64) {
        let Some(area) = room_over(under) else { return };
        let Some(sheet) = Sheet::new(card) else { return };
        let rest = resting_place(area, vec2(card.size[0] as f32, card.size[1] as f32), corner, scale);
        let started = Instant::now();
        let mut leaving: Option<Instant> = None;
        let mut visible = false;
        while let Some((opacity, away)) = pose(started.elapsed().as_secs_f32(), leaving.map(|at| at.elapsed().as_secs_f32())) {
            if !sheet.place(rest.x + sideways(corner, away, scale), rest.y, opacity) {
                return;
            }
            if !std::mem::replace(&mut visible, true) {
                sheet.show();
            }
            answer_messages();
            let unwanted = started.elapsed().as_secs_f32() >= STAY || TURN.load(Relaxed) != turn;
            if leaving.is_none() && unwanted {
                leaving = Some(Instant::now());
            }
            if away == 0.0 && leaving.is_none() {
                unsafe { MsgWaitForMultipleObjects(0, null(), 0, LOOK_EVERY_MS, QS_ALLINPUT) };
            } else {
                next_frame();
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use egui::Color32;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowDisplayAffinity, IsWindow, WindowFromPoint};

        #[test]
        fn there_is_room_over_the_desktop_and_when_nothing_is_in_front() {
            let shell = unsafe { GetShellWindow() } as isize;
            for window in [0, shell] {
                let area = room_over(window).unwrap();
                assert!(area.right - area.left > 200.0 && area.bottom - area.top > 200.0);
                assert!((0.5..6.0).contains(&scale_over(window)));
            }
            let front = unsafe { GetForegroundWindow() } as isize;
            assert_eq!(in_front(0), Some(front));
            assert!(front == 0 || in_front(front).is_none());
        }

        #[test]
        fn the_card_shows_without_taking_clicks_or_focus_and_stays_out_of_captures() {
            let card = Card {
                size: [60, 40],
                pixels: vec![Color32::from_rgb(200, 90, 40); 2400],
            };
            let sheet = Sheet::new(&card).unwrap();
            assert!(sheet.place(30.0, 30.0, 0.8));
            sheet.show();
            answer_messages();
            assert!(sheet.place(34.0, 30.0, 1.0));
            let mut hidden_from = 0;
            unsafe { GetWindowDisplayAffinity(sheet.window, &mut hidden_from) };
            assert_eq!(hidden_from, WDA_EXCLUDEFROMCAPTURE);
            assert_ne!(unsafe { WindowFromPoint(POINT { x: 50, y: 45 }) }, sheet.window);
            assert_ne!(unsafe { GetForegroundWindow() }, sheet.window);
            let window = sheet.window;
            drop(sheet);
            assert_eq!(unsafe { IsWindow(window) }, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_slides_in_rests_and_leaves() {
        let (opacity, away) = pose(0.0, None).unwrap();
        assert_eq!((opacity, away), (0.0, 1.0));
        assert_eq!(pose(SLIDE, None), Some((1.0, 0.0)));
        assert_eq!(pose(STAY, None), Some((1.0, 0.0)));
        let (opacity, away) = pose(STAY, Some(LEAVE / 2.0)).unwrap();
        assert!((opacity - 0.5).abs() < 1e-6 && away > 0.0);
        assert_eq!(pose(STAY, Some(LEAVE)), None);
        let halfway = pose(SLIDE / 4.0, None).unwrap();
        assert_eq!(pose(SLIDE / 4.0, Some(0.0)), Some(halfway));
    }

    #[test]
    fn full_screen_apps_use_the_whole_screen_and_everything_else_stays_off_the_taskbar() {
        let spot = |bottom: f32, right: f32| Spot {
            left: 0.0,
            top: 0.0,
            right,
            bottom,
        };
        let (screen, free) = (spot(1000.0, 1500.0), spot(950.0, 1500.0));
        assert_eq!(room(screen, free, Some(screen), false), screen);
        assert_eq!(room(screen, free, Some(screen), true), free);
        assert_eq!(room(screen, free, Some(spot(700.0, 900.0)), false), free);
        assert_eq!(room(screen, free, None, false), free);
    }

    #[test]
    fn every_corner_keeps_the_card_inside_the_screen() {
        let area = Spot {
            left: 100.0,
            top: 50.0,
            right: 1100.0,
            bottom: 750.0,
        };
        let size = vec2(300.0, 68.0);
        let places: Vec<Pos2> = (0..CORNERS).map(|corner| resting_place(area, size, corner, 1.0)).collect();
        assert_eq!(
            places,
            [pos2(120.0, 70.0), pos2(780.0, 70.0), pos2(120.0, 662.0), pos2(780.0, 662.0)]
        );
        assert!(sideways(0, 1.0, 1.0) < 0.0 && sideways(3, 1.0, 1.0) > 0.0);
    }

    #[test]
    fn the_card_has_round_see_through_corners_and_readable_words() {
        let paper = Paper {
            fill: Color32::from_rgb(20, 20, 24),
            text: Color32::WHITE,
            faint: Color32::from_gray(170),
        };
        let line = |width: usize| ColorImage::filled([width, 18], Color32::WHITE);
        let words = Words {
            title: line(120),
            credit: line(80),
        };
        let cover = ColorImage::filled([4, 4], Color32::RED);
        for scale in [1.0, 1.5, 2.0] {
            let card = card(paper, &words, Some(&cover), scale);
            let [width, height] = card.size;
            assert_eq!(card.pixels.len(), width * height);
            assert_eq!(card.pixels[0], Color32::TRANSPARENT);
            assert_eq!(card.pixels[width * height - 1], Color32::TRANSPARENT);
            let middle = height / 2 * width + ((PAD + COVER / 2.0) * scale) as usize;
            assert_eq!(card.pixels[middle], Color32::RED);
            assert!(card.pixels.contains(&Color32::WHITE));
        }
    }
}
