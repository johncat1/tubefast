use crate::app::{Accent, AccentFrom, App, usable_opacity};
use crate::mini;
use crate::popup;
use crate::scene::Scene;
use egui::ecolor::Hsva;
use egui::{Color32, Rgba, lerp};

const ACCENT_LUMINANCE: f32 = 0.58;
const TIDE_LUMINANCE: f32 = 0.5;
const TIDE_TURN: f32 = 0.014;
const STYLE_SHARE: f32 = 0.28;
const GREY_BELOW: f32 = 0.16;

#[derive(Clone, Copy)]
pub struct Theme {
    pub name: &'static str,
    pub scene: Scene,
    pub base: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub text: Color32,
    pub accent: Color32,
    pub tide: Color32,
    pub on_accent: Color32,
    pub glow: Color32,
    pub veil: f32,
    pub dusk: f32,
}

pub const THEMES: [Theme; 4] = [
    Theme {
        name: "Rain room",
        scene: Scene::Rain,
        base: rgb(0x14151B),
        panel: rgb(0x1B1A1E),
        raised: rgb(0x2C2826),
        text: rgb(0xF3E9DB),
        accent: rgb(0xEDCB96),
        tide: rgb(0xE6BE86),
        on_accent: rgb(0x2A2018),
        glow: rgb(0x3A3550),
        veil: 0.36,
        dusk: 0.42,
    },
    Theme {
        name: "Midnight",
        scene: Scene::Midnight,
        base: rgb(0x0F0C1F),
        panel: rgb(0x181430),
        raised: rgb(0x292248),
        text: rgb(0xF3F1FC),
        accent: rgb(0xB0A0FF),
        tide: rgb(0x7FD8F2),
        on_accent: rgb(0x15102E),
        glow: rgb(0x24567C),
        veil: 0.34,
        dusk: 0.0,
    },
    Theme {
        name: "Night harbour",
        scene: Scene::Harbour,
        base: rgb(0x0B151D),
        panel: rgb(0x101D27),
        raised: rgb(0x1D2D38),
        text: rgb(0xEFEBE1),
        accent: rgb(0xF1DDB4),
        tide: rgb(0xEBD09E),
        on_accent: rgb(0x1D232A),
        glow: rgb(0x24445A),
        veil: 0.34,
        dusk: 0.34,
    },
    Theme {
        name: "Afterglow",
        scene: Scene::Afterglow,
        base: rgb(0x1E1416),
        panel: rgb(0x241819),
        raised: rgb(0x382726),
        text: rgb(0xFFF3E2),
        accent: rgb(0xFFD9A8),
        tide: rgb(0xF7C48C),
        on_accent: rgb(0x40241E),
        glow: rgb(0x70404A),
        veil: 0.4,
        dusk: 0.5,
    },
];

pub const STYLE_ORDER: [usize; THEMES.len()] = [0, 2, 3, 1];

pub fn style(index: u8) -> &'static Theme {
    static ALL: [Theme; THEMES.len()] = THEMES;
    &ALL[usize::from(index) % ALL.len()]
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn lit_to(hue: f32, strength: f32, luminance: f32) -> Color32 {
    let pure = Rgba::from(Color32::from(Hsva::new(hue.rem_euclid(1.0), strength.clamp(0.0, 1.0), 1.0, 1.0)));
    let now = luminance_of(pure);
    if now >= luminance {
        let dim = luminance / now;
        return Color32::from(Rgba::from_rgb(pure.r() * dim, pure.g() * dim, pure.b() * dim));
    }
    let white = (luminance - now) / (1.0 - now);
    Color32::from(Rgba::from_rgb(
        lerp(pure.r()..=1.0, white),
        lerp(pure.g()..=1.0, white),
        lerp(pure.b()..=1.0, white),
    ))
}

pub fn inks_of(hue: f32, strength: f32) -> [Color32; 3] {
    [
        lit_to(hue, strength, ACCENT_LUMINANCE),
        lit_to(hue + TIDE_TURN, strength, TIDE_LUMINANCE),
        lit_to(hue, strength * 0.6, 0.012),
    ]
}

fn inks_from_cover(tint: Color32) -> Option<[Color32; 3]> {
    let color = Hsva::from(tint);
    (color.s >= GREY_BELOW && color.v >= 0.12).then(|| inks_of(color.h, color.s.clamp(0.3, 0.52)))
}

fn settled_into([accent, tide, on_accent]: [Color32; 3], style: &Theme) -> [Color32; 3] {
    [
        accent.lerp_to_gamma(style.accent, STYLE_SHARE),
        tide.lerp_to_gamma(style.tide, STYLE_SHARE),
        on_accent,
    ]
}

fn luminance_of(linear: Rgba) -> f32 {
    0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
}

pub fn luminance(color: Color32) -> f32 {
    luminance_of(Rgba::from(color))
}

pub fn inks(style: &Theme, accent: &Accent, cover: Option<Color32>) -> [Color32; 3] {
    let usual = [style.accent, style.tide, style.on_accent];
    match accent.from {
        AccentFrom::Style => usual,
        AccentFrom::Own => inks_of(accent.hue, accent.strength),
        AccentFrom::Cover => cover.and_then(inks_from_cover).map_or(usual, |inks| settled_into(inks, style)),
    }
}

#[cfg(not(windows))]
pub fn app_icon() -> image::RgbaImage {
    image::load_from_memory(include_bytes!("../assets/icon.png"))
        .map(image::DynamicImage::into_rgba8)
        .unwrap_or_default()
}

pub fn popup_paper(style: &Theme) -> popup::Paper {
    popup::Paper {
        fill: style.base.lerp_to_gamma(Color32::WHITE, 0.03).to_opaque().gamma_multiply(0.95),
        text: style.text,
        faint: style.text.gamma_multiply(0.68),
    }
}

pub fn mini_view(app: &App, [accent, _, on_accent]: [Color32; 3]) -> mini::View {
    let song = app.saved.current.and_then(|at| app.saved.queue.get(at));
    mini::View {
        song: song.map(|song| song.video_id.clone()).unwrap_or_default(),
        title: song.map(|song| song.title.clone()).unwrap_or_default(),
        credit: song.map(|song| song.credit().to_owned()).unwrap_or_default(),
        thumb: song.map(|song| app.saved.covers.of(song).to_owned()).unwrap_or_default(),
        playing: app.playing(),
        paper: popup_paper(style(app.saved.style)),
        accent,
        on_accent,
        opacity: usable_opacity(app.saved.overlay_opacity),
        bars: app.saved.mini_bars,
        spot: app.saved.mini_spot,
    }
}

#[cfg(windows)]
pub struct TitleBar {
    window: isize,
    painted: Option<(Color32, Color32)>,
}

#[cfg(windows)]
impl TitleBar {
    pub fn new(window: isize) -> Self {
        Self { window, painted: None }
    }

    pub fn paint(&mut self, color: Color32, text: Color32) {
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
        };
        if self.window == 0 || self.painted == Some((color, text)) {
            return;
        }
        self.painted = Some((color, text));
        let packed = |color: Color32| color.r() as u32 | (color.g() as u32) << 8 | (color.b() as u32) << 16;
        let attributes = [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, 1),
            (DWMWA_CAPTION_COLOR, packed(color)),
            (DWMWA_BORDER_COLOR, packed(color)),
            (DWMWA_TEXT_COLOR, packed(text)),
        ];
        for (attribute, value) in attributes {
            unsafe { DwmSetWindowAttribute(self.window as _, attribute as u32, (&raw const value).cast(), 4) };
        }
    }
}

#[cfg(not(windows))]
pub struct TitleBar;

#[cfg(not(windows))]
impl TitleBar {
    pub fn new(_window: isize) -> Self {
        Self
    }

    pub fn paint(&mut self, _: Color32, _: Color32) {}
}
