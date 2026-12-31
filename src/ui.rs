use crate::app::{
    Accent, AccentFrom, Action, App, Covers, Load, OVERLAY_OPACITY_MIN, QUEUE_WIDTH_DEFAULT, Question, Repeat, Route, Translation, Words,
    usable_opacity, usable_queue_width,
};
use crate::art::Art;
use crate::discord::Headline;
use crate::effects::BANDS;
use crate::eq::{self, Tune};
use crate::guard::{self, Part};
use crate::hotkeys::{self, Command};
use crate::icons as icon;
use crate::library::{
    Catalog, DropTarget, FOLDER_COLORS, Folder, ItemKind, LibrarySort, LibraryTab, LibraryView, SIDEBAR_COLLAPSED_WIDTH,
    SIDEBAR_WIDTH_DEFAULT, SidebarMode, SidebarSlot, usable_sidebar_width,
};
use crate::mini;
use crate::network::Network;
#[cfg(all(unix, not(target_os = "macos")))]
use crate::overlay_wayland;
use crate::pins;
use crate::playback::{Sleep, SleepChoice};
use crate::plugins::{CROSSFADE_LONGEST, DJ_LONGEST, DJ_SHORTEST, Plugins};
use crate::popup;
use crate::scale;
use crate::scene::{self, Scene};
use crate::songs::LIMITS;
use crate::tapping::Tapping;
use crate::translate;
use crate::ytm::{Item, Layout, Section};
use crate::{APP_NAME, VERSION};
use eframe::egui::ecolor::Hsva;
use eframe::egui::epaint::{RectShape, Shadow};
use eframe::egui::style::ScrollStyle;
use eframe::egui::text::{CCursor, LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Galley, Id, Key, Margin, Pos2, Rect,
    Response, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

const DIMMED_RESULTS: f32 = 0.45;
const MUTED: Color32 = Color32::from_rgba_premultiplied(166, 166, 166, 166);
const FAINT: Color32 = Color32::from_rgba_premultiplied(122, 122, 122, 122);

const HEADING_GAP: f32 = 5.0;
const TEXT_OPTICAL_LIFT: f32 = 0.04;
const SIDEBAR_CHIP_INSET: f32 = 14.0;
const SIDEBAR_CHIP_PAD: f32 = 7.0;
const SIDEBAR_CHIP_GAP: f32 = 5.0;
const SIDEBAR_CHIP_PAD_TIGHT: f32 = 4.0;
const SIDEBAR_CHIP_GAP_TIGHT: f32 = 3.0;
const LIBRARY_TAB_PADDING: f32 = 13.0;
const SIDEBAR_ITEM_ROW: f32 = 52.0;
const SIDEBAR_COMPACT_ROW: f32 = 36.0;
const SIDEBAR_FOLDER_ROW: f32 = 38.0;
const SIDEBAR_FOLDER_COMPACT_ROW: f32 = 34.0;
const QUEUE_ROOM: f32 = 828.0;
const QUEUE_DISMISSED: &str = "queue-dismissed";
const PANEL_TOGGLE_TOP: f32 = 36.0;
const PANEL_TOGGLE_INSET: f32 = 30.0;
const PANEL_TOGGLE_SIDE: f32 = 40.0;
const RAIL_BRAND_HEIGHT: f32 = 66.0;
const RAIL_GROUP_GAP: f32 = 18.0;
const BAR_HEIGHT: f32 = 92.0;
const INSET: i8 = 8;
const DISPLAY_SCALE: f32 = 0.8;
const CAPTION_MELT: f32 = 120.0;
const STYLE_TILE: f32 = 116.0;
const SCRUB_INSET: Vec2 = vec2(22.0, 14.0);
const ACCOUNT_HEIGHT: f32 = 68.0;
const UPDATE_HEIGHT: f32 = 50.0;
const NOTES_WIDTH: f32 = 268.0;
const TOPBAR_HEIGHT: f32 = 2.0 * PANEL_TOGGLE_TOP;
const AMBIENT_HEIGHT: f32 = 380.0;
const HERO_ART: f32 = 216.0;
const HERO_TOP: f32 = 24.0;
const BAR_ART: f32 = 56.0;
const BAR_MARGIN: f32 = 20.0;
const VOLUME_WIDTH: f32 = 96.0;
const SKELETON_AFTER: f32 = 0.15;
const SKELETON_FADE: f32 = 0.2;
const VOLUME_NUDGE_SHOWN: Duration = Duration::from_millis(1200);
const SEEK_STEP_MS: i64 = 5_000;
const PLAYHEAD: Vec2 = vec2(3.0, 11.0);
const PLAYHEAD_HELD: f32 = 13.0;
const NAV_GROUP: usize = 2;
const NAV_GROUP_GAP: f32 = 8.0;
const NAV_GLIDE: f32 = 0.14;
const SHELF_SLOT: f32 = 60.0;
const SHELF_SLEEVE: f32 = 40.0;
const ROW_HEIGHT: f32 = 56.0;
const ROWS_BEYOND_VIEW: usize = 4;
const ROW_RADIUS: f32 = 9.0;
const ART_RADIUS: f32 = 6.0;
const HEADLINE_MIN: f32 = 30.0;
const HEADLINE_STEP: f32 = 6.0;
const HEADLINE_KERNING_SLACK: f32 = 0.95;
const SPREAD_RADIUS: u8 = 20;
const SPREAD_FADE: f32 = 0.75;
const SPREAD_TITLE_OVERLAP: f32 = 0.22;
const SPREAD_LINE_OVERLAP: f32 = 0.04;
const PILL_HEIGHT: f32 = 42.0;
const SEARCH_WIDTH: f32 = 520.0;
const SEARCH_CLEARANCE: f32 = PANEL_TOGGLE_INSET + PANEL_TOGGLE_SIDE / 2.0 + 12.0;
const CARD_MIN: f32 = 164.0;
const CARD_GAP: f32 = 20.0;
const CARD_TEXT: f32 = 62.0;
const COMPACT_MIN: f32 = 320.0;
const COMPACT_ROWS: usize = 3;
const PAGE_MARGIN: i8 = 32;
const HOVER_TIME: f32 = 0.1;
const MENU_WIDTH: f32 = 248.0;
const SLEEP_MINUTES: [u64; 4] = [15, 30, 45, 60];
const BAR_CENTER_CLEARANCE: f32 = 132.0;
const QUEUE_ROW: f32 = 52.0;
const QUEUE_ART: f32 = 96.0;
const STICKY_HEIGHT: f32 = 60.0;
const STAGE_ART: f32 = 512.0;
const PRINT_ART: f32 = 340.0;
const PRINT_BESIDE_FROM: f32 = 700.0;
const PRINT_GAP: f32 = 44.0;
const PRINT_LEAN: f32 = -0.024;
const STAGE_LUMINANCE: f32 = 0.045;
const WASH_LUMINANCE: f32 = 0.055;
const AMBIENT_LUMINANCE: f32 = 0.05;
const SIDE_LUMINANCE: f32 = 0.025;
const TOPBAR_FADE: f32 = 26.0;
const PRESS_SCALE: f32 = 0.96;
const PRESS_IN: f32 = 0.07;
const PRESS_OUT: f32 = 0.12;
const LYRIC_SIZE: f32 = 24.0;
const LYRIC_DIM: f32 = 0.5;
const PASTE_WIDTH: f32 = 138.0;
const LYRIC_FADE: f32 = 64.0;
const PAGE_FADE: f64 = 0.16;
const SETTINGS_WIDTH: f32 = 640.0;
const SETTING_ROW: f32 = 48.0;
const HOTKEY_ROW: f32 = 56.0;
const STATUS_ROW: f32 = 26.0;
const SECTION_GAP: f32 = 32.0;
const HOME_SECTION_GAP: f32 = 44.0;
const HOME_CARD_GAP: f32 = 18.0;
const HOME_COMPACT_ROW: f32 = 68.0;
const HOME_COMPACT_ART: f32 = 52.0;
const CONTINUE_ART: f32 = 88.0;
const CONTINUE_HEIGHT: f32 = 120.0;
const CONTINUE_WIDTH: f32 = 560.0;
const OFFLINE_PILL: f32 = 200.0;
const STATS_DAYS: u64 = 14;
const STATS_SONGS: usize = 10;
const STATS_ARTISTS: usize = 6;
const EQ_TALL: f32 = 176.0;
const ACCENT_LUMINANCE: f32 = 0.58;
const TIDE_LUMINANCE: f32 = 0.5;
const TIDE_TURN: f32 = 0.014;
const STYLE_SHARE: f32 = 0.28;
const GREY_BELOW: f32 = 0.16;
const SLIDER_NUDGE: f32 = 0.1;
const FOOTNOTE_GAP: f32 = 18.0;
const PAGE_RISE: f32 = 10.0;
const DRAWER_TIME: f32 = 0.18;
const DRAWER_FOOT: f32 = 6.0;
const PLUG_ROW: f32 = 60.0;
const COLOUR_WIDTH: f32 = 300.0;
const TINGE_TIME: f32 = 0.5;
const NETWORK_NAME_SHOWN: usize = 24;
const OVERLAY_TITLE: &str = "Drift overlay";
const OVERLAY_CLOSE_DIM: f32 = 0.22;
pub const OVERLAY_WIDTH: f32 = 340.0;
const OVERLAY_HOME: [f32; 2] = [24.0, 24.0];
const OVERLAY_ROWS: usize = 4;
const OVERLAY_ROW: f32 = 48.0;
const OVERLAY_PAD: f32 = 14.0;
const OVERLAY_ART: f32 = 56.0;
const SLIDER_WIDTH: f32 = 160.0;
const VISUALIZER_STEP: f32 = 12.0;
const MOTION_FRAME: Duration = Duration::from_millis(41 + FRAME_HEAD_START_MS);
const FRAME_HEAD_START_MS: u64 = 16;
const RIBBON_LINES: usize = 11;
const RIBBON_POINTS: usize = 40;
const RIBBON_GLOW: f32 = 0.2;
const SPECKS: usize = 40;
const CARD_PAD: f32 = 6.0;
const PAINTED_CARD: f32 = 0.9;
const HOME_SHEET: f32 = 0.3;
const CARD_RADIUS: f32 = 12.0;

#[derive(Clone, Copy, PartialEq)]
enum Finish {
    Solid,
    Painted(Scene),
}

#[derive(Clone, Copy)]
struct Theme {
    name: &'static str,
    finish: Finish,
    base: Color32,
    panel: Color32,
    raised: Color32,
    text: Color32,
    accent: Color32,
    tide: Color32,
    haze: Color32,
    on_accent: Color32,
    floating: Color32,
    bar: Color32,
    track: Color32,
    track_buffered: Color32,
    corners: [Color32; 4],
    radius: f32,
    calm: f32,
    own_mood: f32,
    scrim: [f32; 2],
    side: f32,
    sheet: f32,
}

const THEMES: [Theme; 4] = [
    Theme {
        name: "Rain room",
        finish: Finish::Painted(Scene::Rain),
        base: rgb(0x14151B),
        panel: rgb(0x1B1A1E),
        raised: rgb(0x2C2826),
        text: rgb(0xF3E9DB),
        accent: rgb(0xEDCB96),
        tide: rgb(0xE6BE86),
        haze: rgb(0xC98A4A),
        on_accent: rgb(0x2A2018),
        floating: rgb(0x26221F),
        bar: rgb(0x1C1B1F),
        track: rgb(0x4A4238),
        track_buffered: rgb(0x6E6252),
        corners: [rgb(0x10131B), rgb(0x14151C), rgb(0x16151B), rgb(0x2A1D1A)],
        radius: 12.0,
        calm: 0.8,
        own_mood: 0.75,
        scrim: [0.78, 0.3],
        side: 0.0,
        sheet: 0.62,
    },
    Theme {
        name: "Midnight",
        finish: Finish::Solid,
        base: rgb(0x0F0C1F),
        panel: rgb(0x181430),
        raised: rgb(0x292248),
        text: rgb(0xF3F1FC),
        accent: rgb(0xB0A0FF),
        tide: rgb(0x7FD8F2),
        haze: rgb(0x6A4DFF),
        on_accent: rgb(0x15102E),
        floating: rgb(0x231D42),
        bar: rgb(0x211B40),
        track: rgb(0x342D59),
        track_buffered: rgb(0x574E88),
        corners: [rgb(0x0F0C1F); 4],
        radius: 20.0,
        calm: 0.45,
        own_mood: 0.0,
        scrim: [0.0, 0.0],
        side: 1.0,
        sheet: 0.0,
    },
    Theme {
        name: "Night harbour",
        finish: Finish::Painted(Scene::Harbour),
        base: rgb(0x0B151D),
        panel: rgb(0x101D27),
        raised: rgb(0x1D2D38),
        text: rgb(0xEFEBE1),
        accent: rgb(0xF1DDB4),
        tide: rgb(0xEBD09E),
        haze: rgb(0x5A7F92),
        on_accent: rgb(0x1D232A),
        floating: rgb(0x1A2833),
        bar: rgb(0x0C161E),
        track: rgb(0x33434E),
        track_buffered: rgb(0x566975),
        corners: [rgb(0x16181F), rgb(0x1E1B1E), rgb(0x07131E), rgb(0x0A141F)],
        radius: 12.0,
        calm: 0.8,
        own_mood: 0.75,
        scrim: [0.6, 0.14],
        side: 0.0,
        sheet: 0.62,
    },
    Theme {
        name: "Afterglow",
        finish: Finish::Painted(Scene::Afterglow),
        base: rgb(0x1E1416),
        panel: rgb(0x241819),
        raised: rgb(0x382726),
        text: rgb(0xFFF3E2),
        accent: rgb(0xFFD9A8),
        tide: rgb(0xF7C48C),
        haze: rgb(0xC9704A),
        on_accent: rgb(0x40241E),
        floating: rgb(0x2E2021),
        bar: rgb(0x221617),
        track: rgb(0x523C38),
        track_buffered: rgb(0x7C5D54),
        corners: [rgb(0x2A1C1D), rgb(0x241819), rgb(0x1E1C28), rgb(0x23202B)],
        radius: 12.0,
        calm: 0.8,
        own_mood: 0.75,
        scrim: [0.42, 0.42],
        side: 0.84,
        sheet: 0.6,
    },
];

const STYLE_ORDER: [usize; THEMES.len()] = [0, 2, 3, 1];

static STILL: AtomicBool = AtomicBool::new(false);
static CHOSEN: AtomicUsize = AtomicUsize::new(0);

static INKS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];

fn chosen_style() -> &'static Theme {
    static ALL: [Theme; THEMES.len()] = THEMES;
    &ALL[CHOSEN.load(Ordering::Relaxed) % ALL.len()]
}

fn theme() -> Theme {
    let style = chosen_style();
    let ink = |at: usize, usual: Color32| match INKS[at].load(Ordering::Relaxed) {
        0 => usual,
        packed => Color32::from_rgb((packed >> 16) as u8, (packed >> 8) as u8, packed as u8),
    };
    Theme {
        accent: ink(0, style.accent),
        tide: ink(1, style.tide),
        on_accent: ink(2, style.on_accent),
        ..*style
    }
}

fn lit_to(hue: f32, strength: f32, luminance: f32) -> Color32 {
    let pure = egui::Rgba::from(Color32::from(Hsva::new(hue.rem_euclid(1.0), strength.clamp(0.0, 1.0), 1.0, 1.0)));
    let now = luminance_of(pure);
    if now >= luminance {
        let dim = luminance / now;
        return Color32::from(egui::Rgba::from_rgb(pure.r() * dim, pure.g() * dim, pure.b() * dim));
    }
    let white = (luminance - now) / (1.0 - now);
    Color32::from(egui::Rgba::from_rgb(
        egui::lerp(pure.r()..=1.0, white),
        egui::lerp(pure.g()..=1.0, white),
        egui::lerp(pure.b()..=1.0, white),
    ))
}

fn inks_of(hue: f32, strength: f32) -> [Color32; 3] {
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

fn wanted_inks(app: &App, ctx: &egui::Context) -> [Color32; 3] {
    let style = chosen_style();
    let usual = [style.accent, style.tide, style.on_accent];
    let accent = &app.saved.accent;
    match accent.from {
        AccentFrom::Style => usual,
        AccentFrom::Own => inks_of(accent.hue, accent.strength),
        AccentFrom::Cover => app
            .now_playing()
            .and_then(|song| app.art.get(ctx, app.saved.covers.of(song), BAR_ART))
            .and_then(|cover| inks_from_cover(cover.tint))
            .map_or(usual, |inks| settled_into(inks, style)),
    }
}

fn tinge(app: &App, ctx: &egui::Context, seen: bool) {
    let over = if seen { TINGE_TIME } else { 0.0 };
    let mut changed = false;
    for (at, ink) in wanted_inks(app, ctx).into_iter().enumerate() {
        let channel = |index: usize, value: u8| {
            ctx.animate_value_with_time(Id::new(("tinge", at, index)), f32::from(value), over)
                .round() as u32
        };
        let packed = channel(0, ink.r()) << 16 | channel(1, ink.g()) << 8 | channel(2, ink.b()) | 1 << 24;
        changed |= INKS[at].swap(packed, Ordering::Relaxed) != packed;
    }
    if changed {
        dress(ctx);
    }
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn veil(opacity: f32) -> Color32 {
    Color32::from_white_alpha((opacity.clamp(0.0, 1.0) * 255.0) as u8)
}

fn shade(opacity: f32) -> Color32 {
    Color32::from_black_alpha((opacity.clamp(0.0, 1.0) * 255.0) as u8)
}

static FAMILIES: LazyLock<[FontFamily; 5]> =
    LazyLock::new(|| ["medium", "bold", "display", "icons", "icons-fill"].map(|name| FontFamily::Name(name.into())));

fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

fn medium(size: f32) -> FontId {
    FontId::new(size, FAMILIES[0].clone())
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FAMILIES[1].clone())
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn mini_fonts() -> [FontId; 2] {
    [bold(13.5), medium(11.5)]
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn icon_fonts() -> [FontFamily; 2] {
    [FAMILIES[4].clone(), FAMILIES[3].clone()]
}

pub fn mini_view(app: &App) -> mini::View {
    let look = theme();
    let song = app.saved.current.and_then(|at| app.saved.queue.get(at));
    mini::View {
        song: song.map(|song| song.video_id.clone()).unwrap_or_default(),
        title: song.map(|song| song.title.clone()).unwrap_or_default(),
        credit: song.map(|song| song.credit().to_owned()).unwrap_or_default(),
        thumb: song.map(|song| app.saved.covers.of(song).to_owned()).unwrap_or_default(),
        playing: app.playing(),
        paper: popup_paper(),
        accent: look.accent,
        on_accent: look.on_accent,
        opacity: usable_opacity(app.saved.overlay_opacity),
        bars: app.saved.mini_bars,
        spot: app.saved.mini_spot,
    }
}

fn popup_paper() -> popup::Paper {
    let look = theme();
    popup::Paper {
        fill: look.base.lerp_to_gamma(Color32::WHITE, 0.03).to_opaque().gamma_multiply(0.95),
        text: look.text,
        faint: look.text.gamma_multiply(0.68),
    }
}

pub fn caption_font(size: f32) -> FontId {
    bold(size)
}

fn display(size: f32) -> FontId {
    FontId::new(size * DISPLAY_SCALE, FAMILIES[2].clone())
}

fn glyph(size: f32) -> FontId {
    FontId::new(size, FAMILIES[3].clone())
}

fn solid(size: f32) -> FontId {
    FontId::new(size, FAMILIES[4].clone())
}

fn system_font(file: &str) -> Option<&'static [u8]> {
    let fonts = if cfg!(target_os = "macos") {
        std::path::PathBuf::from("/System/Library/Fonts")
    } else {
        std::path::Path::new(&std::env::var_os("WINDIR")?).join("Fonts")
    };
    mapped(&fonts.join(file))
}

fn mapped(path: &std::path::Path) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    Some(&Box::leak(Box::new(map))[..])
}

/// Fonts each system ships for the scripts the fonts above lack, in fallback order. Every Noto font follows them, the sans ones first.
const FALLBACK_FONTS: [&str; 45] = [
    // Linux
    "NotoSansCJK-Regular.ttc",
    "NotoSansCJK-VF.ttc",
    "DroidSansFallbackFull.ttf",
    "wqy-microhei.ttc",
    "NanumGothic.ttf",
    "Loma.ttf",
    "Lohit-Devanagari.ttf",
    "DejaVuSans.ttf",
    "FreeSans.ttf",
    // macOS
    "SFArabic.ttf",
    "GeezaPro.ttc",
    "SFHebrew.ttf",
    "SFArmenian.ttf",
    "SFGeorgian.ttf",
    "KohinoorBangla.ttc",
    "KohinoorGujarati.ttc",
    "KohinoorTelugu.ttc",
    "MuktaMahee.ttc",
    "Tamil Sangam MN.ttc",
    "Kannada Sangam MN.ttc",
    "Malayalam Sangam MN.ttc",
    "Oriya Sangam MN.ttc",
    "Sinhala Sangam MN.ttc",
    "Khmer Sangam MN.ttf",
    "Lao Sangam MN.ttf",
    "Myanmar Sangam MN.ttc",
    "KefaIII.ttf",
    "Kailasa.ttc",
    "Arial Unicode.ttf",
    "STIXTwoMath.otf",
    // Windows
    "msjh.ttc",
    "YuGothR.ttc",
    "ebrima.ttf",
    "mmrtext.ttf",
    "himalaya.ttf",
    "monbaiti.ttf",
    "gadugi.ttf",
    "javatext.ttf",
    "msyi.ttf",
    "taile.ttf",
    "ntailu.ttf",
    "phagspa.ttf",
    "seguihis.ttf",
    "simsunb.ttf",
    "seguisym.ttf",
];

fn fallback_fonts() -> Vec<(String, &'static [u8])> {
    let mut dirs: Vec<std::path::PathBuf> = [
        "/usr/share/fonts",
        "/usr/local/share/fonts",
        "/System/Library/Fonts",
        "/Library/Fonts",
    ]
    .map(Into::into)
    .into();
    for (var, below) in [
        ("HOME", ".local/share/fonts"),
        ("HOME", ".fonts"),
        ("HOME", "Library/Fonts"),
        ("WINDIR", "Fonts"),
    ] {
        dirs.extend(std::env::var_os(var).map(|root| std::path::Path::new(&root).join(below)));
    }
    let mut found = Vec::new();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let noto = name.starts_with("Noto")
                && !name.contains("Italic")
                && ["-Regular.ttf", "-Regular.otf", "[wght].ttf"].iter().any(|end| name.ends_with(end));
            let listed = FALLBACK_FONTS.iter().position(|font| name.eq_ignore_ascii_case(font));
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                dirs.push(entry.path());
            } else if listed.is_some() || noto {
                let rank = listed.unwrap_or(FALLBACK_FONTS.len() + usize::from(!name.starts_with("NotoSans")));
                found.push((rank, name.to_lowercase(), entry.path()));
            }
        }
    }
    found.sort();
    found.dedup_by(|a, b| a.1 == b.1);
    found
        .into_iter()
        .filter_map(|(_, name, path)| Some((name, mapped(&path)?)))
        .collect()
}

const FONT_ATLAS_SIDE: usize = 2048;

struct SameFontAtlasInEveryWindow;

impl egui::Plugin for SameFontAtlasInEveryWindow {
    fn debug_name(&self) -> &'static str {
        "same font atlas in every window"
    }

    fn input_hook(&mut self, input: &mut egui::RawInput) {
        input.max_texture_side = input.max_texture_side.map(|side| side.min(FONT_ATLAS_SIDE));
    }
}

pub fn install(ctx: &egui::Context) {
    ctx.add_plugin(SameFontAtlasInEveryWindow);
    let mut fonts = FontDefinitions::default();
    let embedded: [(&str, &'static [u8]); 6] = [
        ("gabarito-400", include_bytes!("../assets/fonts/gabarito-latin-400.ttf")),
        ("gabarito-400-ext", include_bytes!("../assets/fonts/gabarito-latin-ext-400.ttf")),
        ("gabarito-500", include_bytes!("../assets/fonts/gabarito-latin-500.ttf")),
        ("gabarito-500-ext", include_bytes!("../assets/fonts/gabarito-latin-ext-500.ttf")),
        ("gabarito-600", include_bytes!("../assets/fonts/gabarito-latin-600.ttf")),
        ("gabarito-600-ext", include_bytes!("../assets/fonts/gabarito-latin-ext-600.ttf")),
    ];
    for (name, bytes) in embedded {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    fonts
        .font_data
        .insert("phosphor".to_owned(), Arc::new(FontData::from_static(icon::REGULAR)));
    fonts
        .font_data
        .insert("phosphor-fill".to_owned(), Arc::new(FontData::from_static(icon::FILLED)));
    let system: &[_] = if cfg!(target_os = "macos") {
        &[
            ("segoe", "SFNS.ttf"),
            ("segoe-bold", "SFNS.ttf"),
            ("yahei", "Hiragino Sans GB.ttc"),
            ("malgun", "AppleSDGothicNeo.ttc"),
            ("thai", "ThonburiUI.ttc"),
            ("indic", "Kohinoor.ttc"),
            ("symbols", "Apple Symbols.ttf"),
        ]
    } else {
        &[
            ("segoe", "segoeui.ttf"),
            ("segoe-bold", "segoeuib.ttf"),
            ("yahei", "msyh.ttc"),
            ("malgun", "malgun.ttf"),
            ("thai", "leelawui.ttf"),
            ("indic", "Nirmala.ttc"),
            ("indic-legacy", "Nirmala.ttf"),
            ("symbols", "seguisym.ttf"),
        ]
    };
    for &(name, file) in system {
        if let Some(bytes) = system_font(file) {
            fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        }
    }
    let fallback = fallback_fonts();
    for (name, bytes) in &fallback {
        fonts.font_data.insert(name.clone(), Arc::new(FontData::from_static(bytes)));
    }
    let known = fonts.font_data.clone();
    let stack = |own: [&str; 2], system: &str| -> Vec<String> {
        let fallbacks = [
            system,
            "NotoEmoji-Regular",
            "emoji-icon-font",
            "yahei",
            "malgun",
            "thai",
            "indic",
            "indic-legacy",
            "symbols",
            "Ubuntu-Light",
        ];
        own.into_iter()
            .chain(fallbacks)
            .chain(fallback.iter().map(|(name, _)| name.as_str()))
            .filter(|name| known.contains_key(*name))
            .map(str::to_owned)
            .collect()
    };
    fonts
        .families
        .insert(FontFamily::Proportional, stack(["gabarito-400", "gabarito-400-ext"], "segoe"));
    fonts
        .families
        .insert(FAMILIES[0].clone(), stack(["gabarito-500", "gabarito-500-ext"], "segoe"));
    fonts
        .families
        .insert(FAMILIES[1].clone(), stack(["gabarito-600", "gabarito-600-ext"], "segoe-bold"));
    fonts
        .families
        .insert(FAMILIES[2].clone(), stack(["gabarito-600", "gabarito-600-ext"], "segoe-bold"));
    fonts.families.insert(FAMILIES[3].clone(), vec!["phosphor".to_owned()]);
    fonts.families.insert(FAMILIES[4].clone(), vec!["phosphor-fill".to_owned()]);
    ctx.set_fonts(fonts);
    dress(ctx);
}

pub fn popup_words(ctx: &egui::Context, item: &Item, scale: f32) -> (popup::Paper, popup::Words) {
    (popup_paper(), popup::words(ctx, item, [bold(15.0), medium(12.5)], scale))
}

fn wear(ctx: &egui::Context, style: u8) {
    let wanted = style as usize % THEMES.len();
    if CHOSEN.swap(wanted, Ordering::Relaxed) != wanted {
        dress(ctx);
    }
}

fn dress(ctx: &egui::Context) {
    ctx.style_mut(|style| {
        let visuals = &mut style.visuals;
        *visuals = egui::Visuals::dark();
        visuals.panel_fill = theme().base;
        visuals.window_fill = theme().floating;
        visuals.extreme_bg_color = theme().panel;
        visuals.override_text_color = Some(theme().text);
        visuals.window_stroke = Stroke::new(1.0, veil(0.08));
        visuals.window_corner_radius = 10.into();
        visuals.menu_corner_radius = 13.into();
        visuals.popup_shadow = Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: shade(0.5),
        };
        visuals.selection.bg_fill = theme().accent.gamma_multiply(0.45);
        visuals.selection.stroke = Stroke::new(1.0, theme().text);
        visuals.text_cursor.stroke = Stroke::new(1.5, theme().accent);
        visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        for (widget, fill) in [
            (&mut visuals.widgets.inactive, Color32::TRANSPARENT),
            (&mut visuals.widgets.hovered, veil(0.08)),
            (&mut visuals.widgets.active, veil(0.12)),
            (&mut visuals.widgets.open, veil(0.08)),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::NONE;
            widget.fg_stroke = Stroke::new(1.0, theme().text);
            widget.corner_radius = 6.into();
            widget.expansion = 0.0;
        }
        style.spacing.item_spacing = Vec2::ZERO;
        style.spacing.button_padding = vec2(12.0, 8.0);
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.scroll = ScrollStyle {
            bar_width: 8.0,
            floating_width: 4.0,
            dormant_handle_opacity: 0.0,
            ..ScrollStyle::floating()
        };
        style.interaction.selectable_labels = false;
        style.animation_time = HOVER_TIME;
        style.text_styles = [
            (TextStyle::Body, sans(14.0)),
            (TextStyle::Button, medium(13.5)),
            (TextStyle::Small, sans(12.0)),
            (TextStyle::Heading, bold(20.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
    });
}

fn tide(along: f32) -> Color32 {
    theme().accent.lerp_to_gamma(theme().tide, along.clamp(0.0, 1.0))
}

pub fn app_icon() -> egui::IconData {
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).expect("the bundled icon should open");
    let icon = icon.to_rgba8();
    let (width, height) = icon.dimensions();
    egui::IconData {
        rgba: icon.into_raw(),
        width,
        height,
    }
}

fn bundled(ctx: &egui::Context, name: &'static str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let key = Id::new(("bundled", name));
    if let Some(known) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(key)) {
        return Some(known);
    }
    let texture = ctx.load_texture(name, scene::decoded(bytes)?, egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(key, texture.clone()));
    Some(texture)
}

struct Cx<'a> {
    art: &'a Art,
    covers: &'a Covers,
    playing: &'a str,
    paused: bool,
    liked: &'a [Item],
    disliked: &'a [String],
    single: bool,
    loading_sections: Vec<usize>,
    offline: Option<&'a HashMap<String, (usize, usize)>>,
    aside: Option<String>,
    out: &'a mut Vec<Action>,
}

impl Cx<'_> {
    fn is_liked(&self, item: &Item) -> bool {
        item.is_song() && self.liked.iter().any(|liked| liked.video_id == item.video_id)
    }

    fn is_playing(&self, item: &Item) -> bool {
        item.is_song() && item.video_id == self.playing
    }

    fn activate(&mut self, items: &[Item], index: usize) {
        let item = &items[index];
        if self.is_playing(item) {
            self.out.push(Action::Toggle);
        } else if item.is_song() {
            let (queue, at) = if self.single {
                (vec![item.clone()], 0)
            } else {
                (items.to_vec(), index)
            };
            self.out.push(Action::Play(queue, at));
        } else if !item.browse_id.is_empty() {
            self.out.push(Action::Go(Route::Browse(item.browse_id.clone())));
        }
    }
}

struct Scrub {
    idle: bool,
    bar: Rect,
    played: f32,
    buffered: f32,
    hover: f32,
    aim: Option<(f32, u64)>,
}

#[cfg(windows)]
pub struct TitleBar {
    window: isize,
    painted: Option<Color32>,
}

#[cfg(windows)]
impl TitleBar {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let window = match cc.window_handle().map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Win32(window)) => window.hwnd.get(),
            _ => 0,
        };
        Self { window, painted: None }
    }

    fn paint(&mut self, color: Color32) {
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
        };
        if self.window == 0 || self.painted == Some(color) {
            return;
        }
        self.painted = Some(color);
        let packed = |color: Color32| color.r() as u32 | (color.g() as u32) << 8 | (color.b() as u32) << 16;
        let attributes = [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, 1),
            (DWMWA_CAPTION_COLOR, packed(color)),
            (DWMWA_BORDER_COLOR, packed(color)),
            (DWMWA_TEXT_COLOR, packed(theme().text)),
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
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self
    }

    fn paint(&mut self, _color: Color32) {}
}

fn queue_dismissed(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(Id::new(QUEUE_DISMISSED)).unwrap_or(false))
}

fn toggle_queue(ctx: &egui::Context, out: &mut Vec<Action>) {
    if queue_dismissed(ctx) {
        ctx.data_mut(|data| data.remove_temp::<bool>(Id::new(QUEUE_DISMISSED)));
    } else {
        out.push(Action::ToggleQueue);
    }
}

pub fn watched(ctx: &egui::Context) -> bool {
    !crate::sight::out_of_sight() && ctx.input(|input| input.viewport().minimized != Some(true))
}

pub fn blank(app: &App, ctx: &egui::Context) {
    wear(ctx, app.saved.style);
    tinge(app, ctx, false);
    gradient(&ctx.layer_painter(egui::LayerId::background()), ctx.content_rect(), theme().corners);
}

pub fn draw(app: &mut App, ctx: &egui::Context) -> Vec<Action> {
    wear(ctx, app.saved.style);
    tinge(app, ctx, true);
    STILL.store(app.gaming(), Ordering::Relaxed);
    let mut out = Vec::new();
    let staged = app.expanded && app.now_playing().is_some();
    let flow = flow(app, ctx);
    let bar = backdrop(app, ctx, staged, flow);
    let scrub = egui::TopBottomPanel::bottom("player")
        .exact_height(BAR_HEIGHT + 2.0 * INSET as f32)
        .show_separator_line(false)
        .frame(Frame::new().inner_margin(Margin::same(INSET)))
        .show(ctx, |ui| player_bar(app, ui, &mut out))
        .inner;
    let mut frame = bar;
    let forget_scroll = |heading: bool| ctx.data_mut(|data| data.remove_temp::<String>(Id::new(("queue-scrolled", heading))));
    if staged {
        forget_scroll(true);
        if app.saved.lyrics_open {
            forget_scroll(false);
        }
        frame = egui::CentralPanel::default()
            .frame(Frame::new())
            .show(ctx, |ui| now_playing(app, ui, flow, &mut out))
            .inner;
    } else {
        let target_width = if app.saved.sidebar.collapsed {
            SIDEBAR_COLLAPSED_WIDTH
        } else {
            usable_sidebar_width(app.saved.sidebar.width)
        };
        let resizing = ctx.data(|data| data.get_temp::<bool>(Id::new("sidebar-resizing")).unwrap_or(false));
        let sidebar_width = if resizing {
            ctx.animate_value_with_time(Id::new("sidebar-width"), target_width, 0.0)
        } else {
            ctx.animate_value_with_time(Id::new("sidebar-width"), target_width, 0.14)
        };
        egui::SidePanel::left("sidebar")
            .exact_width(sidebar_width + INSET as f32)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin {
                left: INSET,
                top: INSET,
                ..Margin::ZERO
            }))
            .show(ctx, |ui| {
                pane(ui.painter(), ui.max_rect(), |_| theme().panel.gamma_multiply(theme().side));
                sidebar(app, ui, &mut out);
            });
        let queue_wanted = app.queue_shown();
        let queue_width = usable_queue_width(app.saved.queue_width);
        let queue_fits = queue_wanted && ctx.content_rect().width() >= QUEUE_ROOM + queue_width;
        let route_seen = Id::new("queue-route");
        let route_now = Id::new(app.route());
        let moved = ctx.data_mut(|data| data.get_temp::<Id>(route_seen).is_some_and(|seen| seen != route_now));
        ctx.data_mut(|data| data.insert_temp(route_seen, route_now));
        if queue_fits || !queue_wanted {
            ctx.data_mut(|data| data.remove_temp::<bool>(Id::new(QUEUE_DISMISSED)));
        } else if moved {
            ctx.data_mut(|data| data.insert_temp(Id::new(QUEUE_DISMISSED), true));
        }
        let queue_instead = queue_wanted && !queue_fits && !queue_dismissed(ctx);
        forget_scroll(false);
        let beside = Id::new("queue-beside");
        if !queue_wanted || ctx.data(|data| data.get_temp::<bool>(beside)) != Some(queue_fits) {
            ctx.data_mut(|data| data.insert_temp(beside, queue_fits));
            forget_scroll(true);
        }
        egui::SidePanel::right("queue")
            .exact_width(queue_width + INSET as f32)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin {
                right: INSET,
                top: INSET,
                ..Margin::ZERO
            }))
            .show_animated(ctx, queue_fits, |ui| queue_panel(app, ui, true, &mut out));
        let window_right = ctx.content_rect().right() - INSET as f32;
        let center = Margin {
            bottom: 0,
            ..Margin::same(INSET)
        };
        egui::CentralPanel::default()
            .frame(Frame::new().inner_margin(center))
            .show(ctx, |ui| {
                if queue_instead {
                    queue_panel(app, ui, false, &mut out);
                } else {
                    content(app, ui, &mut out);
                }
                if !queue_fits && !queue_instead {
                    let slot = panel_toggle_slot(ui.max_rect().top(), window_right);
                    if panel_toggle(ui, slot, Id::new("queue-expand"), icon::CARET_LINE_LEFT, "Show now playing panel").clicked() {
                        toggle_queue(ctx, &mut out);
                    }
                }
            });
    }
    app.title_bar.paint(frame);
    paint_scrubber(ctx, &scrub);
    sign_in_dialog(app, ctx, &mut out);
    folder_dialog(app, ctx, &mut out);
    question_dialog(app, ctx, &mut out);
    tag_dialog(app, ctx, &mut out);
    notice(app, ctx, &mut out);
    release_notes(app, ctx, &mut out);
    out
}

#[derive(Clone, PartialEq)]
pub struct OverlayEntry {
    pub index: usize,
    pub title: String,
    pub subtitle: String,
    pub cover: String,
}

#[derive(Clone, PartialEq)]
pub struct OverlayView {
    pub controls: bool,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub track: Option<OverlayEntry>,
    pub next_up: Vec<OverlayEntry>,
}

impl OverlayView {
    fn of(app: &App) -> Self {
        let entry = |index: usize, item: &Item| OverlayEntry {
            index,
            title: item.title.clone(),
            subtitle: item.subtitle.clone(),
            cover: app.saved.covers.of(item).to_owned(),
        };
        let upcoming = overlay_upcoming(app);
        let rows = if app.saved.overlay_next_up {
            app.saved.queue.len().saturating_sub(upcoming).min(OVERLAY_ROWS)
        } else {
            0
        };
        Self {
            controls: app.saved.overlay_controls,
            playing: app.playing(),
            position_ms: app.player.position_ms(),
            duration_ms: app.player.duration_ms(),
            track: app
                .saved
                .current
                .and_then(|current| Some(entry(current, app.saved.queue.get(current)?))),
            next_up: (upcoming..upcoming + rows)
                .map(|index| entry(index, &app.saved.queue[index]))
                .collect(),
        }
    }

    pub fn height(&self) -> f32 {
        overlay_height(self.next_up.len(), self.controls)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn draw_overlay_card(ctx: &egui::Context, view: &OverlayView, art: &Art, opacity: f32) -> Vec<Action> {
    let mut out = Vec::new();
    egui::CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
        ui.multiply_opacity(opacity);
        overlay_card(view, art, ui, &mut out);
    });
    out
}

pub fn overlay(app: &App, ctx: &egui::Context) -> Vec<Action> {
    let mut out = Vec::new();
    let open = app.saved.overlay && app.overlay_open;
    #[cfg(all(unix, not(target_os = "macos")))]
    if hotkeys::layer_overlay() {
        return layer_overlay(app, open);
    }
    if !open {
        forget_overlay_window();
        return out;
    }
    let home = app.overlay_origin.unwrap_or(OVERLAY_HOME);
    let saved = app.saved.overlay_position.unwrap_or(OVERLAY_HOME);
    let builder = egui::ViewportBuilder::default()
        .with_title(OVERLAY_TITLE)
        .with_inner_size([OVERLAY_WIDTH, OverlayView::of(app).height()])
        .with_position(home)
        .with_decorations(false)
        .with_always_on_top()
        .with_transparent(!cfg!(windows))
        .with_taskbar(false)
        .with_resizable(false)
        .with_active(false);
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("overlay"), builder, |ctx, _| {
        style_overlay_window(ctx, usable_opacity(app.saved.overlay_opacity));
        egui::CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            if !cfg!(windows) {
                ui.multiply_opacity(usable_opacity(app.saved.overlay_opacity));
            }
            overlay_card(&OverlayView::of(app), &app.art, ui, &mut out);
        });
        let (outer, closing) = ctx.input(|input| (input.viewport().outer_rect, input.viewport().close_requested()));
        let near = |target: [f32; 2]| outer.is_some_and(|outer| (outer.min - pos2(target[0], target[1])).length() <= 1.0);
        if app.overlay_snapping {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos2(OVERLAY_HOME[0], OVERLAY_HOME[1])));
            ctx.request_repaint();
            if near(OVERLAY_HOME) {
                out.push(Action::OverlaySnapped);
            }
        } else if let (Some(outer), false) = (outer, near(saved)) {
            out.push(Action::OverlayMoved([outer.min.x, outer.min.y]));
        }
        if closing {
            out.push(Action::ToggleOverlay);
        }
    });
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn layer_overlay(app: &App, open: bool) -> Vec<Action> {
    if !open {
        if let Some(Some(handle)) = app.layer_overlay.get() {
            handle.hide();
        }
        return Vec::new();
    }
    let started = app
        .layer_overlay
        .get_or_init(|| overlay_wayland::Handle::start(app.http_agent(), app.art_store()));
    let Some(handle) = started else {
        return vec![Action::ToggleOverlay];
    };
    handle.show(overlay_wayland::Frame {
        view: OverlayView::of(app),
        opacity: usable_opacity(app.saved.overlay_opacity),
        position: app.saved.overlay_position.unwrap_or(OVERLAY_HOME),
    });
    let mut out = handle.actions();
    if app.overlay_snapping {
        out.push(Action::OverlaySnapped);
    }
    out
}

#[cfg(windows)]
static OVERLAY_WINDOW: std::sync::Mutex<(isize, u8)> = std::sync::Mutex::new((0, 0));

#[cfg(windows)]
fn own_overlay_window() -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
    let title: Vec<u16> = OVERLAY_TITLE.encode_utf16().chain([0]).collect();
    let mut window = std::ptr::null_mut();
    loop {
        window = unsafe { FindWindowExW(std::ptr::null_mut(), window, std::ptr::null(), title.as_ptr()) };
        if window.is_null() {
            return None;
        }
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if owner == unsafe { GetCurrentProcessId() } {
            return Some(window);
        }
    }
}

#[cfg(windows)]
fn style_overlay_window(ctx: &egui::Context, opacity: f32) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    };
    let alpha = (opacity * 255.0) as u8;
    let mut styled = OVERLAY_WINDOW.lock().unwrap();
    if styled.0 != 0 && styled.1 == alpha {
        return;
    }
    let window = if styled.0 != 0 { Some(styled.0 as _) } else { own_overlay_window() };
    let Some(window) = window else {
        ctx.request_repaint();
        return;
    };
    unsafe {
        if styled.0 == 0 {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            SetWindowLongPtrW(window, GWL_EXSTYLE, style | (WS_EX_NOACTIVATE | WS_EX_LAYERED) as isize);
            let corners = DWMWCP_ROUND;
            DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const corners).cast(), 4);
        }
        SetLayeredWindowAttributes(window, 0, alpha, LWA_ALPHA);
    }
    *styled = (window as isize, alpha);
}

#[cfg(windows)]
fn forget_overlay_window() {
    *OVERLAY_WINDOW.lock().unwrap() = (0, 0);
}

#[cfg(not(windows))]
fn style_overlay_window(_: &egui::Context, _: f32) {}

#[cfg(not(windows))]
fn forget_overlay_window() {}

#[cfg(windows)]
fn cursor_in_points(ctx: &egui::Context) -> Option<Pos2> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut cursor = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut cursor) } != 0).then(|| pos2(cursor.x as f32, cursor.y as f32) / ctx.pixels_per_point())
}

#[cfg(not(windows))]
fn cursor_in_points(_: &egui::Context) -> Option<Pos2> {
    None
}

fn overlay_upcoming(app: &App) -> usize {
    app.saved.current.map_or(0, |current| current + 1)
}

fn overlay_base_height(controls: bool) -> f32 {
    2.0 * OVERLAY_PAD + OVERLAY_ART + 38.0 + if controls { 28.0 } else { 0.0 }
}

fn overlay_height(rows: usize, controls: bool) -> f32 {
    let queue_height = if rows > 0 { 28.0 + rows as f32 * OVERLAY_ROW } else { 0.0 };
    overlay_base_height(controls) + queue_height
}

fn overlay_card(view: &OverlayView, art: &Art, ui: &mut Ui, out: &mut Vec<Action>) {
    let rows = view.next_up.len();
    let controls = view.controls;
    let height = overlay_height(rows, controls);
    let area = ui.max_rect();
    let card = Rect::from_min_size(area.min, vec2(area.width(), height));
    ui.painter()
        .rect(card, 8.0, theme().panel, Stroke::new(1.0, veil(0.1)), StrokeKind::Inside);
    let drag = ui.interact(card, Id::new("overlay-drag"), Sense::drag());
    let grip = Id::new("overlay-grip");
    let outer = ui.ctx().input(|input| input.viewport().outer_rect);
    if drag.drag_started() && !cfg!(windows) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if let (true, Some(cursor), Some(outer)) = (drag.drag_started(), cursor_in_points(ui.ctx()), outer) {
        ui.data_mut(|data| data.insert_temp(grip, cursor - outer.min));
    }
    if let (true, Some(cursor), Some(offset)) = (
        drag.dragged(),
        cursor_in_points(ui.ctx()),
        ui.data(|data| data.get_temp::<Vec2>(grip)),
    ) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::OuterPosition(cursor - offset));
    }
    let inner = card.shrink(OVERLAY_PAD);
    let close = Rect::from_center_size(pos2(inner.right() - 12.0, inner.top() + 12.0), Vec2::splat(28.0));
    let over_card = ui
        .ctx()
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|pointer| card.contains(pointer));
    let seen = ui.ctx().animate_bool_with_time(Id::new("overlay-hover"), over_card, HOVER_TIME);
    let close_tone = MUTED.gamma_multiply(egui::lerp(OVERLAY_CLOSE_DIM..=1.0, seen));
    if icon_button(
        ui,
        close,
        Id::new("overlay-close"),
        icon::X,
        glyph(14.0),
        close_tone,
        "Hide overlay",
    )
    .clicked()
    {
        out.push(Action::ToggleOverlay);
    }
    let cover = Rect::from_min_size(inner.min, Vec2::splat(OVERLAY_ART));
    let (left, width) = (cover.right() + 12.0, inner.right() - cover.right() - 52.0);
    match &view.track {
        Some(track) => {
            artwork(ui, art, &track.cover, cover, 8.0);
            let (title, byline) = (pos2(left, cover.center().y - 10.0), pos2(left, cover.center().y + 10.0));
            label(ui, title, Align2::LEFT_CENTER, &track.title, medium(14.0), theme().text, width);
            label(ui, byline, Align2::LEFT_CENTER, &track.subtitle, sans(12.5), MUTED, width);
        }
        None => {
            ui.painter().rect_filled(cover, 8.0, theme().raised);
            let at = pos2(left, cover.center().y);
            label(ui, at, Align2::LEFT_CENTER, "Nothing playing", medium(14.0), MUTED, width);
        }
    }

    let (duration, position) = (view.duration_ms, view.position_ms);
    let played = if duration > 0 {
        (position as f32 / duration as f32).min(1.0)
    } else {
        0.0
    };
    let bar = Rect::from_min_size(pos2(inner.left(), cover.bottom() + 14.0), vec2(inner.width(), 4.0));
    ui.painter().rect_filled(bar, 2.0, veil(0.16));
    ui.painter().rect_filled(
        Rect::from_min_size(bar.min, vec2(bar.width() * played, bar.height())),
        2.0,
        theme().accent,
    );
    let (start, end) = (pos2(bar.left(), bar.bottom() + 10.0), pos2(bar.right(), bar.bottom() + 10.0));
    label(ui, start, Align2::LEFT_CENTER, &clock(position), sans(11.5), FAINT, 60.0);
    label(ui, end, Align2::RIGHT_CENTER, &clock(duration), sans(11.5), FAINT, 60.0);

    if controls {
        overlay_controls(view, ui, out, pos2(bar.center().x, bar.bottom() + 40.0));
    }

    if rows == 0 {
        return;
    }
    let heading = pos2(inner.left(), card.top() + overlay_base_height(controls) + 14.0);
    label(ui, heading, Align2::LEFT_CENTER, "Next up", bold(12.0), FAINT, inner.width());
    for (at, entry) in view.next_up.iter().enumerate() {
        let top = heading.y + 14.0 + at as f32 * OVERLAY_ROW;
        let slot = Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), OVERLAY_ROW));
        let response = ui.interact(slot, Id::new(("overlay-row", entry.index)), Sense::click());
        let hover = hover_of(ui, &response);
        let (below, width) = queue_row(
            ui,
            art,
            &entry.cover,
            &entry.title,
            slot.shrink2(vec2(0.0, 4.0)),
            hover,
            theme().text,
        );
        label(ui, below, Align2::LEFT_CENTER, &entry.subtitle, sans(12.5), MUTED, width);
        describe(&response, &entry.title);
        if response.clicked() {
            out.push(Action::Jump(entry.index));
        }
    }
}

fn overlay_controls(view: &OverlayView, ui: &Ui, out: &mut Vec<Action>, middle: Pos2) {
    let around = |offset: f32, size: f32| Rect::from_center_size(middle + vec2(offset, 0.0), Vec2::splat(size));
    let tone = if view.track.is_some() { theme().text } else { FAINT };
    if icon_button(
        ui,
        around(-52.0, 36.0),
        Id::new("overlay-previous"),
        icon::SKIP_BACK,
        solid(18.0),
        tone,
        "Previous",
    )
    .clicked()
    {
        out.push(Action::Previous);
    }
    let (symbol, hint) = if view.playing {
        (icon::PAUSE, "Pause")
    } else {
        (icon::PLAY, "Play")
    };
    if icon_button(ui, around(0.0, 40.0), Id::new("overlay-toggle"), symbol, solid(22.0), tone, hint).clicked() {
        out.push(Action::Toggle);
    }
    if icon_button(
        ui,
        around(52.0, 36.0),
        Id::new("overlay-next"),
        icon::SKIP_FORWARD,
        solid(18.0),
        tone,
        "Next",
    )
    .clicked()
    {
        out.push(Action::Next);
    }
}

fn fit(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32, rows: usize) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping {
        max_width: width.max(1.0),
        max_rows: rows,
        break_anywhere: rows == 1,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

fn label(ui: &Ui, at: Pos2, anchor: Align2, text: &str, font: FontId, color: Color32, width: f32) -> Rect {
    let galley = fit(ui, text, font, color, width, 1);
    let rect = anchor.anchor_size(at, galley.size());
    ui.painter().galley(rect.min, galley, color);
    rect
}

fn centered_text_origin(center: Pos2, size: Vec2, scale: f32) -> Pos2 {
    let at = center - size / 2.0 - vec2(0.0, size.y * TEXT_OPTICAL_LIFT);
    pos2((at.x * scale).round() / scale, (at.y * scale).round() / scale)
}

fn centered_galley(ui: &Ui, rect: Rect, galley: Arc<Galley>, color: Color32) {
    let origin = centered_text_origin(rect.center(), galley.size(), ui.ctx().pixels_per_point());
    ui.painter().galley_with_override_text_color(origin, galley, color);
}

fn artist_spans<'a>(item: &'a Item, subtitle: &str) -> Vec<(Range<usize>, &'a str)> {
    if item.artists.is_empty() && !item.artist_id.is_empty() {
        return vec![(0..subtitle.chars().count(), &item.artist_id)];
    }
    let mut searched = 0;
    let mut spans = Vec::new();
    for (name, browse_id) in &item.artists {
        let later = subtitle[searched..].find(name.as_str()).map(|at| searched + at);
        let Some(start) = later.or_else(|| subtitle.find(name.as_str())) else {
            continue;
        };
        searched = start + name.len();
        let first = subtitle[..start].chars().count();
        spans.push((first..first + name.chars().count(), browse_id.as_str()));
    }
    spans
}

fn text_link(ui: &Ui, id: Id, rect: Rect, origin: Pos2, galley: &Arc<Galley>, hint: &str) -> bool {
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    if hover > 0.0 {
        ui.painter()
            .with_clip_rect(rect)
            .galley_with_override_text_color(origin, galley.clone(), MUTED.lerp_to_gamma(theme().text, hover));
        let line = Stroke::new(1.0, theme().text.gamma_multiply(hover));
        ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, line);
    }
    describe(&response, hint);
    response.clicked()
}

fn span_rect(galley: &Galley, origin: Pos2, chars: Range<usize>) -> Rect {
    let edge = |at: usize| galley.pos_from_cursor(CCursor::new(at));
    Rect::from_min_max(edge(chars.start).min, edge(chars.end).max).translate(origin.to_vec2() + galley.rect.min.to_vec2())
}

fn album_span(extra: &str, shown: usize) -> Option<Range<usize>> {
    let total = extra.chars().count();
    let start = extra.rfind(" • ").map_or(0, |at| extra[..at + " • ".len()].chars().count());
    let visible = if shown < total { shown.saturating_sub(1) } else { total };
    (start < visible).then_some(start..visible)
}

fn artist_links(ui: &Ui, out: &mut Vec<Action>, item: &Item, id: Id, origin: Pos2, galley: &Arc<Galley>, text: &str) {
    if item.is_artist {
        return;
    }
    for (index, (chars, browse_id)) in artist_spans(item, text).into_iter().enumerate() {
        let rect = span_rect(galley, origin, chars);
        if rect.width() < 1.0 {
            continue;
        }
        if text_link(ui, id.with(index), rect, origin, galley, "Go to artist") {
            out.push(Action::Go(Route::Browse(browse_id.to_owned())));
        }
    }
}

fn byline(ui: &Ui, out: &mut Vec<Action>, item: &Item, id: Id, at: Pos2, font: FontId, width: f32) -> Rect {
    let galley = fit(ui, &item.subtitle, font, MUTED, width, 1);
    let rect = Align2::LEFT_CENTER.anchor_size(at, galley.size());
    ui.painter().galley(rect.min, galley.clone(), MUTED);
    artist_links(ui, out, item, id, rect.min, &galley, &item.subtitle);
    rect
}

fn paragraph(ui: &mut Ui, text: &str, font: FontId, color: Color32, rows: usize) {
    let galley = fit(ui, text, font, color, ui.available_width(), rows);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), galley.size().y), Sense::hover());
    ui.painter().galley(rect.min, galley, color);
}

fn eyebrow(ui: &mut Ui, text: &str, inset: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let at = pos2(rect.left() + inset, rect.center().y);
    label(ui, at, Align2::LEFT_CENTER, text, display(18.0), MUTED, rect.width() - inset);
}

fn hover_of(ui: &Ui, response: &Response) -> f32 {
    ui.ctx()
        .animate_bool_with_time(response.id, response.hovered() || response.has_focus(), HOVER_TIME)
}

fn press(ui: &Ui, response: &Response) -> f32 {
    let down = response.is_pointer_button_down_on();
    let time = if down { PRESS_IN } else { PRESS_OUT };
    ui.ctx()
        .animate_value_with_time(response.id.with("press"), if down { PRESS_SCALE } else { 1.0 }, time)
}

fn scaled(rect: Rect, scale: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * scale)
}

fn pressed_symbol(ui: &Ui, center: Pos2, symbol: &str, font: FontId, color: Color32, squeeze: f32) {
    let galley = ui.painter().layout_no_wrap(symbol.to_owned(), font, color);
    let origin = Align2::CENTER_CENTER.anchor_size(center, galley.size()).min;
    let mut shape = Shape::galley(origin, galley, color);
    if squeeze != 1.0 {
        let about_center = egui::emath::TSTransform::new(center.to_vec2() * (1.0 - squeeze), squeeze);
        shape.transform(about_center);
    }
    ui.painter().add(shape);
}

fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: f32) {
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(1.5, theme().accent), StrokeKind::Inside);
    }
}

fn arrow_steps(ui: &Ui, response: &Response) -> i64 {
    steps_along(ui, response, [Key::ArrowRight, Key::ArrowLeft])
}

fn steps_along(ui: &Ui, response: &Response, [more, less]: [Key; 2]) -> i64 {
    if !response.has_focus() {
        return 0;
    }
    let sideways = more == Key::ArrowRight;
    let filter = egui::EventFilter {
        horizontal_arrows: sideways,
        vertical_arrows: !sideways,
        ..Default::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
    ui.input(|input| {
        let pressed = |key: Key| {
            if input.modifiers.is_none() {
                input.num_presses(key) as i64
            } else {
                0
            }
        };
        pressed(more) - pressed(less)
    })
}

fn selection(rect: Rect, hover: f32) -> Shape {
    Shape::rect_filled(rect, ROW_RADIUS, theme().accent.gamma_multiply(0.17 + 0.04 * hover))
}

fn playhead(painter: &egui::Painter, at: Pos2, held: f32, color: Color32) {
    let size = PLAYHEAD + (Vec2::splat(PLAYHEAD_HELD) - PLAYHEAD) * held;
    let rect = Rect::from_center_size(at, size);
    painter.rect_filled(rect.expand(1.5), size.x / 2.0 + 1.5, shade(0.45));
    painter.rect_filled(rect, size.x / 2.0, color);
}

fn value_bubble(ctx: &egui::Context, id: Id, tip: Pos2, text: String, opacity: f32) {
    if opacity <= 0.0 {
        return;
    }
    let mut painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, id));
    painter.set_opacity(opacity);
    let text = painter.layout_no_wrap(text, medium(12.5), theme().text);
    let size = text.size() + vec2(20.0, 12.0);
    let room = ctx.content_rect().x_range().shrink(size.x / 2.0 + 8.0);
    let bubble = Rect::from_center_size(pos2(room.clamp(tip.x), tip.y - size.y / 2.0), size);
    painter.rect(bubble, 9.0, theme().floating, Stroke::new(1.0, veil(0.1)), StrokeKind::Inside);
    painter.galley(bubble.center() - text.size() / 2.0, text, theme().text);
}

fn describe(response: &Response, name: &str) {
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    point_at(response);
}

fn point_at(response: &Response) {
    if response.hovered() {
        response.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

fn icon_button(ui: &Ui, rect: Rect, id: Id, symbol: &str, font: FontId, color: Color32, hint: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    let squeeze = press(ui, &response);
    ui.painter()
        .circle_filled(rect.center(), rect.width() / 2.0 * squeeze, veil(0.09 * hover));
    let tone = if color == MUTED || color == FAINT {
        color.lerp_to_gamma(theme().text, hover)
    } else {
        color
    };
    pressed_symbol(ui, rect.center(), symbol, font, tone, squeeze);
    focus_ring(ui, &response, rect, rect.width() / 2.0);
    describe(&response, hint);
    response.on_hover_text(hint)
}

fn text_button(ui: &Ui, right_center: Pos2, id: Id, text: &str) -> Response {
    let galley = fit(ui, text, medium(13.0), MUTED, 120.0, 1);
    let slot = Align2::RIGHT_CENTER
        .anchor_size(right_center, galley.size())
        .expand2(vec2(10.0, 6.0));
    let response = ui.interact(slot, id, Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(slot, 14.0, veil(0.07 * hover));
    ui.painter()
        .galley_with_override_text_color(slot.shrink2(vec2(10.0, 6.0)).min, galley, MUTED.lerp_to_gamma(theme().text, hover));
    describe(&response, text);
    response
}

fn pill(ui: &Ui, at: Pos2, id: Id, symbol: &str, text: &str, primary: bool) -> Response {
    let galley = fit(
        ui,
        text,
        bold(14.0),
        if primary { theme().on_accent } else { theme().text },
        240.0,
        1,
    );
    let (before, after) = if symbol.is_empty() { (20.0, 20.0) } else { (42.0, 20.0) };
    let rect = Rect::from_min_size(at, vec2(galley.size().x + before + after, PILL_HEIGHT));
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    let body = if response.is_pointer_button_down_on() {
        rect.shrink(1.0)
    } else {
        rect
    };
    let ink = if primary { theme().on_accent } else { theme().text };
    if primary {
        rounded(ui.painter(), body, [body.height() / 2.0; 4], |at| {
            tide(at.x).lerp_to_gamma(Color32::WHITE, 0.18 * hover)
        });
    } else {
        ui.painter().rect_filled(body, 21.0, veil(0.09 + 0.05 * hover));
    }
    ui.painter().text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::CENTER_CENTER,
        symbol,
        solid(16.0),
        ink,
    );
    ui.painter()
        .galley(pos2(rect.left() + before, rect.center().y - galley.size().y / 2.0), galley, ink);
    describe(&response, text);
    response
}

fn play_disc(ui: &Ui, center: Pos2, radius: f32, symbol: &str, hover: f32, shown: f32) {
    disc(ui.painter(), center, radius, shown);
    ui.painter().circle_filled(center, radius, veil(0.18 * hover * shown));
    let ink = theme().on_accent.gamma_multiply(shown);
    ui.painter()
        .text(center, Align2::CENTER_CENTER, symbol, solid((radius * 0.86).round()), ink);
}

fn cue(ui: &Ui, cover: Rect, hover: f32) {
    if hover <= 0.0 {
        return;
    }
    ui.painter().rect_filled(cover, 5.0, shade(0.55 * hover));
    let ink = theme().text.gamma_multiply(hover);
    ui.painter()
        .text(cover.center(), Align2::CENTER_CENTER, icon::PLAY, solid(17.0), ink);
}

fn headline_size(title: &str) -> f32 {
    match title.chars().count() {
        0..=16 => 76.0,
        17..=34 => 58.0,
        _ => 44.0,
    }
}

fn headline_surely_overflows(ui: &Ui, title: &str, size: f32, width: f32, room: f32) -> bool {
    let font = display(size);
    let (natural, row) = ui.fonts_mut(|fonts| {
        let natural: f32 = title.chars().map(|letter| fonts.glyph_width(&font, letter)).sum();
        (natural * HEADLINE_KERNING_SLACK, fonts.row_height(&font))
    });
    let rows = if natural > width { 2.0 } else { 1.0 };
    natural > 2.0 * width || rows * row > room + 1.0
}

fn headline(ui: &Ui, title: &str, width: f32, room: f32, lay: impl Fn(f32) -> Arc<Galley>) -> Arc<Galley> {
    let mut size = headline_size(title);
    while size > HEADLINE_MIN && headline_surely_overflows(ui, title, size, width, room) {
        size = (size - HEADLINE_STEP).max(HEADLINE_MIN);
    }
    let mut galley = lay(size);
    while (galley.size().y > room || galley.elided) && size > HEADLINE_MIN {
        size = (size - HEADLINE_STEP).max(HEADLINE_MIN);
        galley = lay(size);
    }
    galley
}

fn artwork(ui: &Ui, art: &Art, url: &str, rect: Rect, radius: impl Into<CornerRadius>) {
    match art.get(ui.ctx(), url, rect.width()) {
        Some(picture) => {
            let radius = radius.into();
            let paint = |id, share: f32| {
                egui::Image::from_texture((id, rect.size()))
                    .corner_radius(radius)
                    .tint(Color32::WHITE.gamma_multiply(share))
                    .paint_at(ui, rect);
            };
            if picture.shown < 1.0 {
                match picture.under {
                    Some(under) => paint(under, 1.0),
                    None => drop(ui.painter().rect_filled(rect, radius, theme().raised)),
                }
                ui.ctx().request_repaint();
            }
            paint(picture.id, picture.shown);
        }
        None => drop(ui.painter().rect_filled(rect, radius, theme().raised)),
    }
}

fn bars(ui: &Ui, center: Pos2, moving: bool) {
    let moving = moving && !STILL.load(Ordering::Relaxed);
    let time = if moving { ui.input(|input| input.time) } else { 0.9 };
    for bar in 0..3 {
        let wave = (time * (5.2 + bar as f64 * 1.9) + bar as f64 * 2.1).sin() as f32;
        let x = center.x + (bar as f32 - 1.0) * 5.0;
        let top = center.y + 7.0 - (4.0 + 5.0 * (1.0 + wave));
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(x - 1.5, top), pos2(x + 1.5, center.y + 7.0)),
            1.0,
            theme().accent,
        );
    }
    if moving && watched(ui.ctx()) {
        ui.ctx().request_repaint_after(Duration::from_millis(66));
    }
}

fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

fn menu_row(ui: &mut Ui, symbol: &str, font: FontId, tint: Color32, text: &str) -> Response {
    wide_row(ui, vec2(MENU_WIDTH, 38.0), symbol, font, tint, text)
}

fn wide_row(ui: &mut Ui, size: Vec2, symbol: &str, font: FontId, tint: Color32, text: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(rect, 7.0, veil(0.08 * hover));
    let tone = if tint == theme().accent {
        tint
    } else {
        tint.lerp_to_gamma(theme().text, hover)
    };
    ui.painter()
        .text(pos2(rect.left() + 22.0, rect.center().y), Align2::CENTER_CENTER, symbol, font, tone);
    label(
        ui,
        pos2(rect.left() + 46.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        medium(13.5),
        theme().text,
        rect.width() - 58.0,
    );
    describe(&response, text);
    response
}

fn switch_row(ui: &mut Ui, size: Vec2, symbol: &str, text: &str, on: bool) -> bool {
    let response = wide_row(ui, size, symbol, glyph(17.0), MUTED, text);
    let lit = ui.ctx().animate_bool_with_time(response.id.with("switch"), on, HOVER_TIME);
    switch(ui, pos2(response.rect.right() - 27.0, response.rect.center().y), lit);
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, text));
    response.clicked()
}

fn menu_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(MENU_WIDTH, 11.0), Sense::hover());
    ui.painter().hline(
        rect.shrink2(vec2(8.0, 0.0)).x_range(),
        rect.center().y,
        Stroke::new(1.0, veil(0.08)),
    );
}

fn song_actions(ui: &mut Ui, cx: &mut Cx, item: &Item) {
    ui.set_width(MENU_WIDTH);
    let (head, _) = ui.allocate_exact_size(vec2(MENU_WIDTH, 56.0), Sense::hover());
    let art = Rect::from_min_size(pos2(head.left() + 8.0, head.center().y - 20.0), Vec2::splat(40.0));
    artwork(ui, cx.art, cx.covers.of(item), art, 5.0);
    let (left, width) = (art.right() + 12.0, head.right() - art.right() - 20.0);
    label(
        ui,
        pos2(left, head.center().y - 9.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(13.5),
        theme().text,
        width,
    );
    label(
        ui,
        pos2(left, head.center().y + 9.0),
        Align2::LEFT_CENTER,
        &item.subtitle,
        sans(12.5),
        MUTED,
        width,
    );
    menu_divider(ui);

    let mut choice = None;
    if menu_row(ui, icon::ARROW_BEND_DOWN_RIGHT, glyph(17.0), MUTED, "Play next").clicked() {
        choice = Some(Action::PlayNext(item.clone()));
    }
    if menu_row(ui, icon::LIST_PLUS, glyph(17.0), MUTED, "Add to queue").clicked() {
        choice = Some(Action::Enqueue(item.clone()));
    }
    let (font, tint, text) = if cx.is_liked(item) {
        (solid(17.0), theme().accent, "Remove from Liked songs")
    } else {
        (glyph(17.0), MUTED, "Add to Liked songs")
    };
    if menu_row(ui, icon::HEART, font, tint, text).clicked() {
        choice = Some(Action::Like(item.clone()));
    }
    let (font, tint, text) = if cx.disliked.contains(&item.video_id) {
        (solid(17.0), theme().accent, "Remove dislike")
    } else {
        (glyph(17.0), MUTED, "Dislike")
    };
    if menu_row(ui, icon::THUMBS_DOWN, font, tint, text).clicked() {
        choice = Some(Action::Dislike(item.clone()));
    }
    if menu_row(ui, icon::SHARE_NETWORK, glyph(17.0), MUTED, "Share").clicked() {
        choice = Some(Action::Share(item.clone()));
    }
    if !item.artist_id.is_empty() || !item.album_id.is_empty() {
        menu_divider(ui);
    }
    if !item.artist_id.is_empty() && menu_row(ui, icon::MICROPHONE_STAGE, glyph(17.0), MUTED, "Go to artist").clicked() {
        choice = Some(Action::Go(Route::Browse(item.artist_id.clone())));
    }
    if !item.album_id.is_empty() && menu_row(ui, icon::VINYL_RECORD, glyph(17.0), MUTED, "Go to album").clicked() {
        choice = Some(Action::Go(Route::Browse(item.album_id.clone())));
    }
    if let Some(action) = choice {
        cx.out.push(action);
        ui.close();
    }
}

fn song_menu(response: &Response, cx: &mut Cx, item: &Item) {
    if item.is_song() {
        response.context_menu(|ui| song_actions(ui, cx, item));
    }
}

#[cfg(test)]
thread_local! {
    pub static EVERY_ROW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn every_row_is_needed(ui: &Ui) -> bool {
    #[cfg(test)]
    if EVERY_ROW.get() {
        return true;
    }
    let read_aloud = ui.ctx().accesskit_node_builder(ui.unique_id(), |_| {}).is_some();
    read_aloud || ui.memory(|memory| memory.focused().is_some())
}

fn rows_in_view(top: f32, pitch: f32, count: usize, view: egui::Rangef) -> std::ops::Range<usize> {
    let row_at = |y: f32| ((y - top) / pitch).clamp(0.0, count as f32);
    let first = (row_at(view.min).floor() as usize).saturating_sub(ROWS_BEYOND_VIEW);
    let last = (row_at(view.max).ceil() as usize + ROWS_BEYOND_VIEW).min(count);
    first.min(last)..last
}

fn skip_rows(ui: &mut Ui, count: usize) {
    if count > 0 {
        let gaps = (count - 1) as f32 * ui.spacing().item_spacing.y;
        ui.skip_ahead_auto_ids(count - 1);
        ui.allocate_space(vec2(ui.available_width(), count as f32 * ROW_HEIGHT + gaps));
    }
}

fn track_rows(ui: &mut Ui, indices: std::ops::Range<usize>, mut row: impl FnMut(&mut Ui, usize)) {
    let pitch = ROW_HEIGHT + ui.spacing().item_spacing.y;
    let drawn = if every_row_is_needed(ui) {
        0..indices.len()
    } else {
        rows_in_view(ui.cursor().top(), pitch, indices.len(), ui.clip_rect().y_range())
    };
    skip_rows(ui, drawn.start);
    for at in drawn.clone() {
        row(ui, indices.start + at);
    }
    skip_rows(ui, indices.len() - drawn.end);
}

fn track_row(ui: &mut Ui, cx: &mut Cx, items: &[Item], index: usize, number: Option<usize>) {
    let item = &items[index];
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let more_slot = Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), Vec2::splat(30.0));
    let more = item
        .is_song()
        .then(|| ui.interact(more_slot, response.id.with("more"), Sense::click()));
    let more_open = more.as_ref().is_some_and(|more| egui::Popup::menu(more).is_open());
    let engaged = response.hovered() || response.context_menu_opened() || more_open;
    let hover = ui.ctx().animate_bool_with_time(response.id, engaged, HOVER_TIME);
    let playing = cx.is_playing(item);
    let mid = rect.center().y;
    let squeeze = press(ui, &response);
    let fill = if playing {
        theme().accent.gamma_multiply(0.1 + 0.05 * hover)
    } else {
        veil(0.06 * hover)
    };
    ui.painter().rect_filled(scaled(rect, squeeze), ROW_RADIUS, fill);
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, ROW_RADIUS, Stroke::new(1.0, MUTED), StrokeKind::Inside);
    }

    let mut left = rect.left() + 12.0;
    match number {
        Some(number) => {
            let slot = pos2(left + 12.0, mid);
            if playing {
                bars(ui, slot, !cx.paused);
            } else {
                let resting = if item.is_song() { 1.0 - hover } else { 1.0 };
                let (count, ink) = (number.to_string(), FAINT.gamma_multiply(resting));
                ui.painter().text(slot, Align2::CENTER_CENTER, count, display(19.0), ink);
                if resting < 1.0 {
                    let ink = theme().text.gamma_multiply(hover);
                    ui.painter().text(slot, Align2::CENTER_CENTER, icon::PLAY, solid(15.0), ink);
                }
            }
            left += 40.0;
        }
        None => {
            let art = scaled(Rect::from_min_size(pos2(left, mid - 20.0), Vec2::splat(40.0)), squeeze);
            artwork(ui, cx.art, cx.covers.of(item), art, if item.is_artist { 20.0 } else { 5.0 });
            if playing {
                ui.painter().rect_filled(art, 5.0, shade(0.6));
                bars(ui, art.center(), !cx.paused);
            } else if item.is_song() {
                cue(ui, art, hover);
            }
            left += 54.0;
        }
    }

    let mut right = rect.right() - 14.0;
    if let Some(more) = &more {
        if hover > 0.0 {
            let lift = hover_of(ui, more);
            ui.painter().circle_filled(more_slot.center(), 15.0, veil(0.09 * lift));
            ui.painter().text(
                more_slot.center(),
                Align2::CENTER_CENTER,
                icon::DOTS_THREE,
                glyph(19.0),
                MUTED.gamma_multiply(hover).lerp_to_gamma(theme().text, lift),
            );
        }
        describe(more, "More");
        egui::Popup::menu(more).gap(4.0).show(|ui| song_actions(ui, cx, item));
        right -= 36.0;
        label(ui, pos2(right, mid), Align2::RIGHT_CENTER, &item.duration, sans(13.0), MUTED, 60.0);
        right -= 52.0;
        let liked = cx.is_liked(item);
        if liked || hover > 0.0 {
            let slot = Rect::from_center_size(pos2(right - 14.0, mid), Vec2::splat(30.0));
            let (font, color) = if liked {
                (solid(16.0), theme().accent)
            } else {
                (glyph(16.0), MUTED.gamma_multiply(hover))
            };
            let hint = if liked { "Remove from Liked songs" } else { "Add to Liked songs" };
            if icon_button(ui, slot, response.id.with("like"), icon::HEART, font, color, hint).clicked() {
                cx.out.push(Action::Like(item.clone()));
            }
        }
        right -= 40.0;
    } else {
        ui.painter()
            .text(pos2(right - 6.0, mid), Align2::CENTER_CENTER, icon::CARET_RIGHT, glyph(14.0), FAINT);
        right -= 28.0;
    }
    if let Some(words) = &cx.aside {
        label(
            ui,
            pos2(right, mid),
            Align2::RIGHT_CENTER,
            words,
            medium(12.5),
            theme().accent,
            90.0,
        );
        right -= 90.0;
    }
    if rect.width() > 700.0 && !item.extra.is_empty() {
        let column = rect.width() * 0.26;
        let galley = fit(ui, &item.extra, sans(13.0), MUTED, column - 12.0, 1);
        let album = Align2::LEFT_CENTER.anchor_size(pos2(right - column, mid), galley.size());
        ui.painter().galley(album.min, galley.clone(), MUTED);
        let shown = galley.rows.iter().map(|row| row.char_count_excluding_newline()).sum();
        let span = album_span(&item.extra, shown).filter(|_| !item.album_id.is_empty() && !item.is_artist);
        if let Some(span) = span {
            let name = span_rect(&galley, album.min, span);
            if text_link(ui, response.id.with("album"), name, album.min, &galley, "Go to album") {
                cx.out.push(Action::Go(Route::Browse(item.album_id.clone())));
            }
        }
        right -= column + 20.0;
    }

    let title = if playing { playing_ink() } else { theme().text };
    label(
        ui,
        pos2(left, mid - 10.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        title,
        right - left,
    );
    let artist = response.id.with("artist");
    byline(ui, cx.out, item, artist, pos2(left, mid + 10.0), sans(13.0), right - left);

    describe(&response, &item.title);
    if response.clicked() {
        cx.activate(items, index);
    }
    song_menu(&response, cx, item);
}

fn shortcut_text(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("\u{2318}{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

fn playing_ink() -> Color32 {
    theme().accent.lerp_to_gamma(theme().text, 0.18)
}

fn card(ui: &Ui, cx: &mut Cx, items: &[Item], index: usize, cell: Rect, id: Id) {
    let item = &items[index];
    let response = ui.interact(cell, id, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        id,
        response.hovered() || response.has_focus() || response.context_menu_opened(),
        0.14,
    );
    let playing = cx.is_playing(item);
    let flat = Rect::from_min_size(cell.min, Vec2::splat(cell.width()));
    let art = scaled(flat, press(ui, &response));
    let radius = if item.is_artist { art.width() / 2.0 } else { ART_RADIUS };
    let lit = if playing { 1.0 } else { hover };
    artwork(ui, cx.art, cx.covers.of(item), art, radius);
    if lit > 0.0 {
        ui.painter().rect_filled(art, radius, shade(0.28 * lit));
        if item.is_song() {
            let badge = pos2(art.right() - 32.0, art.bottom() - 26.0 - 6.0 * lit);
            let symbol = if playing && !cx.paused { icon::PAUSE } else { icon::PLAY };
            play_disc(ui, badge, 22.0, symbol, 0.0, lit);
        }
    }
    if response.has_focus() {
        ui.painter()
            .rect_stroke(art, radius, Stroke::new(1.5, theme().text), StrokeKind::Inside);
    }
    let title = if playing { playing_ink() } else { theme().text };
    label(
        ui,
        pos2(cell.left(), flat.bottom() + 22.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        title,
        cell.width(),
    );
    let below = pos2(cell.left(), flat.bottom() + 42.0);
    byline(ui, cx.out, item, id.with("artist"), below, sans(13.0), cell.width());
    describe(&response, &item.title);
    if response.clicked() {
        cx.activate(items, index);
    }
    song_menu(&response, cx, item);
}

fn compact(ui: &Ui, cx: &mut Cx, items: &[Item], index: usize, cell: Rect, id: Id, large: bool) {
    let item = &items[index];
    let response = ui.interact(cell, id, Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        id,
        response.hovered() || response.has_focus() || response.context_menu_opened(),
        HOVER_TIME,
    );
    let playing = cx.is_playing(item);
    let squeeze = press(ui, &response);
    let rest = if large { 0.045 } else { 0.0 };
    let tile = scaled(cell.shrink2(vec2(0.0, if large { 3.0 } else { 0.0 })), squeeze);
    ui.painter().rect_filled(tile, ROW_RADIUS, veil(rest + 0.06 * hover));
    let side = if large { HOME_COMPACT_ART } else { 48.0 };
    let art = scaled(
        Rect::from_min_size(pos2(cell.left() + 8.0, cell.center().y - side / 2.0), Vec2::splat(side)),
        squeeze,
    );
    artwork(ui, cx.art, cx.covers.of(item), art, if item.is_artist { side / 2.0 } else { 6.0 });
    if playing {
        ui.painter().rect_filled(art, 6.0, shade(0.6));
        bars(ui, art.center(), !cx.paused);
    } else if item.is_song() {
        cue(ui, art, hover);
    }
    let (left, width) = (art.right() + 14.0, cell.right() - art.right() - 26.0);
    let title = if playing { playing_ink() } else { theme().text };
    label(
        ui,
        pos2(left, cell.center().y - 10.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        title,
        width,
    );
    let below = pos2(left, cell.center().y + 10.0);
    byline(ui, cx.out, item, id.with("artist"), below, sans(13.0), width);
    describe(&response, &item.title);
    if response.clicked() {
        cx.activate(items, index);
    }
    song_menu(&response, cx, item);
}

fn columns(width: f32, minimum: f32, gap: f32) -> (usize, f32) {
    let count = (((width + gap) / (minimum + gap)).floor() as usize).max(1);
    (count, ((width - gap * (count - 1) as f32) / count as f32).floor())
}

fn grid(ui: &mut Ui, count: usize, columns: usize, cell: Vec2, gap: Vec2, mut paint: impl FnMut(&Ui, usize, Rect)) {
    let rows = count.div_ceil(columns);
    let height = rows as f32 * cell.y + rows.saturating_sub(1) as f32 * gap.y;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    for index in 0..count {
        let offset = vec2(
            (index % columns) as f32 * (cell.x + gap.x),
            (index / columns) as f32 * (cell.y + gap.y),
        );
        let rect = Rect::from_min_size(area.min + offset, cell);
        if ui.is_rect_visible(rect) {
            paint(ui, index, rect);
        }
    }
}

#[derive(Clone, Copy)]
struct SectionState {
    numbered: bool,
    fetchable: bool,
    loading: bool,
}

#[derive(Clone, Copy)]
struct SectionLook {
    title: f32,
    home: bool,
    lead: bool,
}

impl SectionLook {
    const PLAIN: Self = Self {
        title: 26.0,
        home: false,
        lead: false,
    };

    fn gap(self) -> f32 {
        if self.home { HOME_CARD_GAP } else { CARD_GAP }
    }
}

fn continue_card(ui: &Ui, cx: &mut Cx, items: &[Item], cell: Rect, id: Id) {
    let item = &items[0];
    let response = ui.interact(cell, id, Sense::click());
    let hover = hover_of(ui, &response);
    let playing = cx.is_playing(item);
    ui.painter().rect_filled(cell, CARD_RADIUS + 2.0, veil(0.05 + 0.04 * hover));
    ui.painter().rect_stroke(
        cell,
        CARD_RADIUS + 2.0,
        Stroke::new(1.0, veil(0.06 + 0.05 * hover)),
        StrokeKind::Inside,
    );
    let art = Rect::from_min_size(cell.min + vec2(16.0, 16.0), Vec2::splat(CONTINUE_ART));
    artwork(
        ui,
        cx.art,
        cx.covers.of(item),
        art,
        if item.is_artist { CONTINUE_ART / 2.0 } else { ART_RADIUS },
    );
    let button = Rect::from_center_size(pos2(cell.right() - 16.0 - 20.0, cell.center().y), Vec2::splat(40.0));
    let left = art.right() + 18.0;
    let width = (button.left() - left - 14.0).max(60.0);
    let title = if playing { playing_ink() } else { theme().text };
    label(
        ui,
        pos2(left, cell.center().y - 12.0),
        Align2::LEFT_CENTER,
        &item.title,
        display(30.0),
        title,
        width,
    );
    byline(
        ui,
        cx.out,
        item,
        id.with("artist"),
        pos2(left, cell.center().y + 14.0),
        sans(14.0),
        width,
    );
    let symbol = if playing && !cx.paused { icon::PAUSE } else { icon::PLAY };
    play_disc(ui, button.center(), 20.0, symbol, hover, 1.0);
    describe(&response, &item.title);
    if response.clicked() {
        cx.activate(items, 0);
    }
    song_menu(&response, cx, &items[0]);
}

fn section_view(ui: &mut Ui, cx: &mut Cx, section: &Section, id: Id, state: SectionState, look: SectionLook) -> bool {
    let SectionState {
        numbered,
        fetchable,
        loading,
    } = state;
    let (title, layout, items) = (section.title.as_str(), section.layout, section.items.as_slice());
    let width = ui.available_width();
    let (cards, card_width) = columns(width, CARD_MIN, look.gap());
    let (cells, cell_width) = columns(width, COMPACT_MIN, 12.0);
    let visible = match layout {
        Layout::Cards => cards,
        Layout::Compact => cells * COMPACT_ROWS,
        Layout::Tracks | Layout::Top => section.brief.unwrap_or(usize::MAX),
    };
    let lead = look.lead && layout != Layout::Top && !items.is_empty();
    let skip = usize::from(lead);
    let rest = items.len() - skip;
    let remote = fetchable && section.all.is_some();
    let foldable = remote || rest > visible;
    let mut open = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    if !title.is_empty() || foldable {
        let (row, _) = ui.allocate_exact_size(vec2(width, look.title + 12.0), Sense::hover());
        label(
            ui,
            row.left_center(),
            Align2::LEFT_CENTER,
            title,
            display(look.title),
            theme().text,
            width - 120.0,
        );
        if loading {
            egui::Spinner::new()
                .color(theme().accent)
                .paint_at(ui, Rect::from_center_size(row.right_center() - vec2(16.0, 0.0), Vec2::splat(16.0)));
        } else if foldable {
            let text = if open { "Show less" } else { "Show all" };
            if text_button(ui, row.right_center(), id.with("fold"), text).clicked() {
                open = !open;
                ui.data_mut(|data| data.insert_temp(id, open));
            }
        }
        ui.add_space(12.0);
    }
    let shown = if open { rest } else { rest.min(visible) };
    if lead {
        let height = lead_height(width);
        spread(ui, cx, items, id.with("lead"), height);
        ui.add_space(if shown > 0 { 20.0 } else { 0.0 });
    }
    match layout {
        Layout::Cards if look.home && !lead && items.len() == 1 => {
            let (cell, _) = ui.allocate_exact_size(vec2(width.min(CONTINUE_WIDTH), CONTINUE_HEIGHT), Sense::hover());
            continue_card(ui, cx, items, cell, id.with(0));
        }
        Layout::Cards => {
            let cell = vec2(card_width, card_width + CARD_TEXT);
            grid(ui, shown, cards, cell, vec2(look.gap(), 14.0), |ui, index, rect| {
                card(ui, cx, items, index + skip, rect, id.with(index + skip))
            });
        }
        Layout::Compact => {
            let cell = vec2(cell_width, if look.home { HOME_COMPACT_ROW } else { 64.0 });
            grid(ui, shown, cells, cell, vec2(12.0, 2.0), |ui, index, rect| {
                compact(ui, cx, items, index + skip, rect, id.with(index + skip), look.home)
            });
        }
        Layout::Tracks => {
            track_rows(ui, skip..skip + shown, |ui, index| {
                track_row(ui, cx, items, index, numbered.then_some(index + 1));
            });
        }
        Layout::Top => {
            let height = top_result_height(width);
            spread(ui, cx, items, id.with("top"), height);
            ui.add_space(8.0);
            track_rows(ui, 1..shown, |ui, index| track_row(ui, cx, items, index, None));
        }
    }
    remote && open
}

struct Spread {
    art: Rect,
    left: f32,
    top: f32,
    bottom: f32,
    title_width: f32,
    line_width: f32,
}

impl Spread {
    fn of(panel: Rect) -> Self {
        let pad = if panel.height() < 230.0 { 20.0 } else { 28.0 };
        let side = panel.height();
        let art = Rect::from_min_max(pos2(panel.right() - side, panel.top()), panel.max);
        let left = panel.left() + pad;
        Self {
            art,
            left,
            top: panel.top() + pad,
            bottom: panel.bottom() - pad,
            title_width: art.left() + side * SPREAD_TITLE_OVERLAP - left,
            line_width: art.left() + side * SPREAD_LINE_OVERLAP - left,
        }
    }
}

fn lead_height(width: f32) -> f32 {
    (width * 0.41).clamp(216.0, 320.0).round()
}

fn top_result_height(width: f32) -> f32 {
    (width * 0.3).clamp(196.0, 232.0).round()
}

fn spread(ui: &mut Ui, cx: &mut Cx, items: &[Item], id: Id, height: f32) {
    let item = &items[0];
    let (panel, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if !ui.is_rect_visible(panel) {
        return;
    }
    let response = ui.interact(panel, id, Sense::click());
    let engaged = response.hovered() || response.has_focus() || response.context_menu_opened();
    let hover = ui.ctx().animate_bool_with_time(id, engaged, HOVER_TIME);
    let place = Spread::of(panel);
    let cover = cx.covers.of(item);
    let picture = cx.art.get(ui.ctx(), cover, place.art.width());
    let field = mood(ui, "spread", picture.map(|art| art.tint), theme().raised, WASH_LUMINANCE);
    ui.painter().rect_filled(panel, SPREAD_RADIUS, field);
    if let Some(picture) = picture {
        let art = place.art;
        let split = art.left() + art.width() * SPREAD_FADE;
        let mut fade = egui::Mesh::with_texture(picture.id);
        fade.add_rect_with_uv(
            Rect::from_min_max(art.min, pos2(split, art.bottom())),
            Rect::from_min_max(Pos2::ZERO, pos2(SPREAD_FADE, 1.0)),
            Color32::WHITE,
        );
        for vertex in &mut fade.vertices {
            if vertex.pos.x == art.left() {
                vertex.color = Color32::TRANSPARENT;
            }
        }
        ui.painter().add(Shape::mesh(fade));
        let overlap = 1.0 / ui.ctx().pixels_per_point();
        let end = Rect::from_min_max(pos2(split - overlap, art.top()), art.max);
        let uv_left = (end.left() - art.left()) / art.width();
        egui::Image::from_texture((picture.id, art.size()))
            .uv(Rect::from_min_max(pos2(uv_left, 0.0), pos2(1.0, 1.0)))
            .corner_radius(CornerRadius {
                ne: SPREAD_RADIUS,
                se: SPREAD_RADIUS,
                ..CornerRadius::ZERO
            })
            .paint_at(ui, end);
    }
    ui.painter().rect_filled(panel, SPREAD_RADIUS, veil(0.04 * hover));
    let edge = if response.has_focus() {
        Stroke::new(1.5, theme().text)
    } else {
        Stroke::new(1.0, veil(0.06 + 0.08 * hover))
    };
    ui.painter().rect_stroke(panel, SPREAD_RADIUS, edge, StrokeKind::Inside);

    let (symbol, text) = if !item.is_song() {
        (icon::CARET_RIGHT, "Open")
    } else if cx.is_playing(item) && !cx.paused {
        (icon::PAUSE, "Pause")
    } else {
        (icon::PLAY, "Play")
    };
    let button_top = place.bottom - PILL_HEIGHT;
    let button = pill(ui, pos2(place.left, button_top), id.with("open"), symbol, text, item.is_song());
    if item.is_song() {
        let slot = Rect::from_center_size(button.rect.right_center() + vec2(30.0, 0.0), Vec2::splat(PILL_HEIGHT));
        ui.painter().circle_filled(slot.center(), PILL_HEIGHT / 2.0, veil(0.09));
        let more = icon_button(ui, slot, id.with("more"), icon::DOTS_THREE, glyph(21.0), theme().text, "More");
        egui::Popup::menu(&more).gap(4.0).show(|ui| song_actions(ui, cx, item));
        song_menu(&button, cx, item);
    }
    let line = pos2(place.left, button_top - 26.0);
    byline(ui, cx.out, item, id.with("artist"), line, sans(14.5), place.line_width);
    let title_bottom = line.y - 14.0;
    let title = headline(ui, &item.title, place.title_width, title_bottom - place.top, |size| {
        fit(ui, &item.title, display(size), theme().text, place.title_width, 2)
    });
    ui.painter()
        .galley(pos2(place.left, title_bottom - title.size().y), title, theme().text);
    describe(&response, &item.title);
    if response.clicked() || button.clicked() {
        cx.activate(items, 0);
    }
    song_menu(&response, cx, item);
}

fn hero(ui: &mut Ui, cx: &mut Cx, item: &Item, symbol: Option<&str>, playable: bool, saved: Option<(bool, bool)>) -> bool {
    ui.add_space(HERO_TOP);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HERO_ART), Sense::hover());
    let art = Rect::from_min_size(rect.min, Vec2::splat(HERO_ART));
    match symbol {
        Some(symbol) => {
            rounded(ui.painter(), art, [18.0; 4], |at| tide((at.x + at.y) / 2.0));
            ui.painter()
                .text(art.center(), Align2::CENTER_CENTER, symbol, solid(80.0), theme().on_accent);
        }
        None => artwork(ui, cx.art, &item.thumb, art, if item.is_artist { HERO_ART / 2.0 } else { 18.0 }),
    }
    let left = art.right() + 30.0;
    let width = (rect.right() - left).max(120.0);
    let mut bottom = rect.bottom();

    let mut at = pos2(left, bottom - 42.0);
    let mut play_clicked = false;
    if playable {
        let play = pill(ui, at, ui.id().with("hero-play"), icon::PLAY, "Play", true);
        at.x = play.rect.right() + 10.0;
        play_clicked = play.clicked();
    }
    if let Some((in_library, in_sidebar)) = saved {
        let slot = Rect::from_min_size(at, Vec2::splat(42.0));
        let (font, color, hint) = if in_library {
            (solid(19.0), theme().accent, "Remove from library")
        } else {
            (glyph(19.0), MUTED, "Save to library")
        };
        if icon_button(ui, slot, ui.id().with("hero-pin"), icon::BOOKMARK_SIMPLE, font, color, hint).clicked() {
            cx.out.push(Action::Pin(item.clone()));
        }
        at.x = slot.right() + 10.0;
        let pin_slot = Rect::from_min_size(at, Vec2::splat(42.0));
        let (pin_font, pin_color, pin_hint) = if in_sidebar {
            (solid(18.0), theme().accent, "Remove from sidebar")
        } else {
            (glyph(18.0), MUTED, "Add to sidebar")
        };
        if icon_button(
            ui,
            pin_slot,
            ui.id().with("hero-sidebar-pin"),
            icon::PUSH_PIN,
            pin_font,
            pin_color,
            pin_hint,
        )
        .clicked()
        {
            cx.out.push(Action::ToggleSidebarPin(item.clone()));
        }
        at.x = pin_slot.right() + 10.0;
    }
    let share = Rect::from_min_size(at, Vec2::splat(42.0));
    if symbol.is_none()
        && icon_button(
            ui,
            share,
            ui.id().with("hero-share"),
            icon::SHARE_NETWORK,
            glyph(19.0),
            MUTED,
            "Copy link",
        )
        .clicked()
    {
        cx.out.push(Action::Share(item.clone()));
    }
    if symbol.is_none() {
        at.x = share.right() + 10.0;
    }
    if playable
        && !item.is_artist
        && !item.browse_id.is_empty()
        && let Some(pinned) = cx.offline
    {
        offline_button(ui, cx.out, item, pinned.get(&item.browse_id).copied(), at, rect.right());
    }
    bottom -= 60.0;

    for (text, font, color, linked) in [
        (&item.subtitle, sans(14.0), MUTED, false),
        (&item.extra, medium(15.0), theme().text, true),
    ] {
        if !text.is_empty() {
            let galley = fit(ui, text, font, color, width, 1);
            let line = Align2::LEFT_BOTTOM.anchor_size(pos2(left, bottom), galley.size());
            ui.painter().galley(line.min, galley.clone(), color);
            if linked {
                artist_links(ui, cx.out, item, ui.id().with("hero-artist"), line.min, &galley, text);
            }
            bottom = line.top() - 5.0;
        }
    }
    let room = bottom - rect.top();
    let title = headline(ui, &item.title, width, room, |size| {
        fit(ui, &item.title, display(size), theme().text, width, 2)
    });
    ui.painter().galley(pos2(left, bottom - title.size().y), title, theme().text);
    play_clicked
}

fn offline_button(ui: &Ui, out: &mut Vec<Action>, item: &Item, pinned: Option<(usize, usize)>, at: Pos2, right: f32) {
    let id = ui.id().with("hero-offline");
    let (words, hint) = match pinned {
        None => ("Pin offline".to_owned(), "Save these songs so they play without data".to_owned()),
        Some((saved, all)) if saved == all => ("Offline".to_owned(), "Every song is saved. Click to unpin".to_owned()),
        Some((saved, all)) => (
            format!("{saved} of {all} offline"),
            format!("{saved} of {all} saved. Click to unpin"),
        ),
    };
    let response = if right - at.x >= OFFLINE_PILL {
        let whole = pinned.is_some_and(|(saved, all)| saved == all);
        let symbol = if whole { icon::CHECK } else { icon::CLOUD_ARROW_DOWN };
        pill(ui, at, id, symbol, &words, false).on_hover_text(hint)
    } else {
        let (font, tone) = if pinned.is_some() {
            (solid(19.0), theme().accent)
        } else {
            (glyph(19.0), MUTED)
        };
        let slot = Rect::from_min_size(at, Vec2::splat(42.0));
        icon_button(ui, slot, id, icon::CLOUD_ARROW_DOWN, font, tone, &hint)
    };
    if response.clicked() {
        out.push(Action::KeepOffline(item.clone()));
    }
}

fn waited(ui: &Ui, what: &str) -> f32 {
    let (memory, frame) = (Id::new(("waiting", what)), ui.ctx().cumulative_frame_nr());
    let now = ui.input(|input| input.time);
    let known = ui.data(|data| data.get_temp::<(u64, f64)>(memory));
    let since = known.filter(|(last, _)| last + 1 >= frame).map_or(now, |(_, since)| since);
    ui.data_mut(|data| data.insert_temp(memory, (frame, since)));
    patience((now - since) as f32)
}

fn patience(waited: f32) -> f32 {
    ((waited - SKELETON_AFTER) / SKELETON_FADE).clamp(0.0, 1.0)
}

fn skeleton(ui: &mut Ui, lead: bool) {
    let breath = 0.05 + 0.025 * (ui.input(|input| input.time) * 3.2).sin() as f32;
    let pulse = veil(breath * waited(ui, "page"));
    ui.ctx().request_repaint_after(Duration::from_millis(60));
    let (count, side) = columns(ui.available_width(), CARD_MIN, CARD_GAP);
    for block in 0..2 {
        let (heading, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
        ui.painter()
            .rect_filled(Rect::from_min_size(heading.min + vec2(0.0, 5.0), vec2(190.0, 22.0)), 6.0, pulse);
        ui.add_space(12.0);
        if lead && block == 0 {
            let height = lead_height(ui.available_width());
            let (panel, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            ui.painter().rect_filled(panel, SPREAD_RADIUS, pulse);
            ui.add_space(HOME_SECTION_GAP);
            continue;
        }
        grid(
            ui,
            count,
            count,
            vec2(side, side + CARD_TEXT),
            vec2(CARD_GAP, 0.0),
            |ui, _, cell| {
                ui.painter()
                    .rect_filled(Rect::from_min_size(cell.min, Vec2::splat(side)), ART_RADIUS, pulse);
                ui.painter().rect_filled(
                    Rect::from_min_size(cell.min + vec2(0.0, side + 14.0), vec2(side * 0.7, 13.0)),
                    4.0,
                    pulse,
                );
                ui.painter().rect_filled(
                    Rect::from_min_size(cell.min + vec2(0.0, side + 35.0), vec2(side * 0.45, 12.0)),
                    4.0,
                    pulse,
                );
            },
        );
        ui.add_space(32.0);
    }
}

fn message(ui: &mut Ui, symbol: &str, title: &str, hint: &str) -> Rect {
    ui.add_space(72.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 132.0), Sense::hover());
    let center = rect.center_top();
    ui.painter().circle_filled(center + vec2(0.0, 34.0), 34.0, veil(0.06));
    ui.painter()
        .circle_stroke(center + vec2(0.0, 34.0), 28.0, Stroke::new(1.0, veil(0.08)));
    ui.painter()
        .text(center + vec2(0.0, 34.0), Align2::CENTER_CENTER, symbol, glyph(30.0), MUTED);
    label(
        ui,
        center + vec2(0.0, 92.0),
        Align2::CENTER_CENTER,
        title,
        display(28.0),
        theme().text,
        rect.width(),
    );
    label(
        ui,
        center + vec2(0.0, 121.0),
        Align2::CENTER_CENTER,
        hint,
        sans(14.0),
        MUTED,
        rect.width(),
    );
    rect
}

fn local(ui: &mut Ui, cx: &mut Cx, title: &str, symbol: &str, items: &[Item], empty: [&str; 2], clearable: bool) {
    let count = if items.len() == 1 {
        "1 song".to_owned()
    } else {
        format!("{} songs", items.len())
    };
    let header = Item {
        title: title.to_owned(),
        subtitle: count,
        browse_id: if clearable { String::new() } else { pins::LIKED.to_owned() },
        ..Item::default()
    };
    let play_row_end = pos2(ui.max_rect().right(), ui.cursor().top() + HERO_TOP + HERO_ART - 21.0);
    if hero(ui, cx, &header, Some(symbol), !items.is_empty(), None) {
        cx.out.push(Action::Play(items.to_vec(), 0));
    }
    if clearable && !items.is_empty() && text_button(ui, play_row_end, ui.id().with("clear"), "Clear history").clicked() {
        cx.out.push(Action::ClearHistory);
    }
    ui.add_space(28.0);
    if items.is_empty() {
        message(ui, symbol, empty[0], empty[1]);
    }
    track_rows(ui, 0..items.len(), |ui, index| track_row(ui, cx, items, index, None));
}

fn page(ui: &mut Ui, cx: &mut Cx, load: Option<&Load>, pinned: &[Item], sidebar: &crate::library::SidebarLayout, query: Option<&str>) {
    match load {
        Some(Load::Ready(page)) => {
            if let Some(header) = &page.header {
                let saved = pinned.iter().any(|item| item.browse_id == header.browse_id);
                let in_sidebar = sidebar.shows_in_sidebar(&header.browse_id);
                let playable = page.sections.iter().flat_map(|section| &section.items).any(Item::is_song);
                if hero(ui, cx, header, None, playable, Some((saved, in_sidebar))) {
                    cx.out.push(Action::Play(page.songs(), 0));
                }
                ui.add_space(8.0);
            }
            if let (true, Some(query)) = (page.sections.is_empty(), query) {
                message(
                    ui,
                    icon::MAGNIFYING_GLASS,
                    &format!("Nothing found for \"{query}\""),
                    "Check the spelling or try fewer words.",
                );
            }
            for (index, section) in page.sections.iter().enumerate() {
                let home = page.header.is_none() && query.is_none();
                ui.add_space(match (index == 0 && page.header.is_none(), home) {
                    (true, _) => 4.0,
                    (false, true) => HOME_SECTION_GAP,
                    _ => 36.0,
                });
                let look = if home {
                    SectionLook {
                        title: if index == 0 { 38.0 } else { 30.0 },
                        home: true,
                        lead: index == 0 && cx.single,
                    }
                } else {
                    SectionLook::PLAIN
                };
                let numbered = section.layout == Layout::Tracks
                    && page
                        .header
                        .as_ref()
                        .is_some_and(|header| !header.is_artist && section.items.iter().all(|item| item.thumb == header.thumb));
                let id = ui.id().with(index);
                let loading = cx.loading_sections.contains(&index);
                if section_view(
                    ui,
                    cx,
                    section,
                    id,
                    SectionState {
                        numbered,
                        fetchable: page.header.as_ref().is_some_and(|header| header.is_artist),
                        loading,
                    },
                    look,
                ) {
                    cx.out.push(Action::ShowAll(index));
                }
            }
            if page.partial {
                ui.add_space(30.0);
                skeleton(ui, false);
            }
        }
        Some(Load::Failed(error)) => {
            let rect = message(ui, icon::WARNING_CIRCLE, "This page did not load", error);
            ui.add_space(12.0);
            let (row, _) = ui.allocate_exact_size(vec2(rect.width(), 42.0), Sense::hover());
            if pill(
                ui,
                pos2(row.center().x - 70.0, row.top()),
                ui.id().with("retry"),
                icon::ARROW_CLOCKWISE,
                "Try again",
                false,
            )
            .clicked()
            {
                cx.out.push(Action::Reload);
            }
        }
        _ => skeleton(ui, cx.single && query.is_none()),
    }
}

fn mood_target(tint: Option<Color32>, floor: Color32, luminance: f32) -> Color32 {
    let target = tint.map_or(floor, |tint| {
        let mut color = Hsva::from(tint);
        if color.v < 0.2 || color.s < 0.08 {
            return floor.lerp_to_gamma(tint, 0.6);
        }
        color.s = color.s.clamp(0.55, 0.8);
        color.v = 1.0;
        let linear = egui::Rgba::from(Color32::from(color));
        let scale = luminance.min(WASH_LUMINANCE) / luminance_of(linear);
        Color32::from(egui::Rgba::from_rgb(
            (linear.r() * scale).min(1.0),
            (linear.g() * scale).min(1.0),
            (linear.b() * scale).min(1.0),
        ))
    });
    dimmed(target, WASH_LUMINANCE)
}

fn mood(ui: &Ui, name: &str, tint: Option<Color32>, floor: Color32, brightness: f32) -> Color32 {
    let target = mood_target(tint, floor, brightness);
    let channel = |index: usize, value: u8| ui.ctx().animate_value_with_time(Id::new((name, index)), value as f32, 0.6) as u8;
    Color32::from_rgb(channel(0, target.r()), channel(1, target.g()), channel(2, target.b()))
}

fn luminance_of(linear: egui::Rgba) -> f32 {
    0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
}

fn luminance(color: Color32) -> f32 {
    luminance_of(egui::Rgba::from(color))
}

fn dimmed(color: Color32, limit: f32) -> Color32 {
    let scale = limit / luminance(color);
    if scale >= 1.0 {
        return color;
    }
    let linear = egui::Rgba::from(color);
    Color32::from(egui::Rgba::from_rgb(linear.r() * scale, linear.g() * scale, linear.b() * scale))
}

fn wash(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    if top != bottom {
        gradient(painter, rect, [top, top, bottom, bottom]);
    }
}

fn rounded(painter: &egui::Painter, rect: Rect, radii: [f32; 4], color: impl Fn(Vec2) -> Color32) {
    const ARC: usize = 10;
    let feather = 0.5 / painter.ctx().pixels_per_point();
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), color(Vec2::splat(0.5)));
    let corners = [
        (rect.left_top(), vec2(1.0, 1.0)),
        (rect.right_top(), vec2(-1.0, 1.0)),
        (rect.right_bottom(), vec2(-1.0, -1.0)),
        (rect.left_bottom(), vec2(1.0, -1.0)),
    ];
    for (corner, ((point, inward), radius)) in corners.into_iter().zip(radii).enumerate() {
        for step in 0..=ARC {
            let quarter = corner as f32 + step as f32 / ARC as f32;
            let outward = Vec2::angled(std::f32::consts::PI + quarter * std::f32::consts::FRAC_PI_2);
            let edge = point + inward * radius + outward * radius;
            let ink = color((edge - rect.min) / rect.size());
            mesh.colored_vertex(edge - outward * feather, ink);
            mesh.colored_vertex(edge + outward * feather, Color32::TRANSPARENT);
        }
    }
    let points = 4 * (ARC as u32 + 1);
    for point in 0..points {
        let (inner, next) = (1 + 2 * point, 1 + 2 * ((point + 1) % points));
        mesh.add_triangle(0, inner, next);
        mesh.add_triangle(inner, inner + 1, next);
        mesh.add_triangle(inner + 1, next, next + 1);
    }
    painter.add(Shape::mesh(mesh));
}

fn disc(painter: &egui::Painter, center: Pos2, radius: f32, shown: f32) {
    let rect = Rect::from_center_size(center, Vec2::splat(2.0 * radius));
    rounded(painter, rect, [radius; 4], |at| tide((at.x + at.y) / 2.0).gamma_multiply(shown));
}

fn rim(painter: &egui::Painter, rect: Rect, radius: f32, width: f32, blur: f32, color: impl Fn(Vec2) -> Color32) {
    const ARC: usize = 10;
    let mut mesh = egui::Mesh::default();
    let corners = [
        (rect.left_top(), vec2(1.0, 1.0)),
        (rect.right_top(), vec2(-1.0, 1.0)),
        (rect.right_bottom(), vec2(-1.0, -1.0)),
        (rect.left_bottom(), vec2(1.0, -1.0)),
    ];
    for (corner, (point, inward)) in corners.into_iter().enumerate() {
        for step in 0..=ARC {
            let quarter = corner as f32 + step as f32 / ARC as f32;
            let outward = Vec2::angled(std::f32::consts::PI + quarter * std::f32::consts::FRAC_PI_2);
            let edge = point + inward * radius + outward * radius;
            let ink = color((edge - rect.min) / rect.size());
            mesh.colored_vertex(edge + outward * blur, Color32::TRANSPARENT);
            mesh.colored_vertex(edge, ink);
            mesh.colored_vertex(edge - outward * width, ink);
            mesh.colored_vertex(edge - outward * (width + blur), Color32::TRANSPARENT);
        }
    }
    let points = 4 * (ARC as u32 + 1);
    for point in 0..points {
        let (here, next) = (4 * point, 4 * ((point + 1) % points));
        for band in 0..3 {
            mesh.add_triangle(here + band, here + band + 1, next + band);
            mesh.add_triangle(here + band + 1, next + band, next + band + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn finish_edge(painter: &egui::Painter, rect: Rect, look: &Theme, radius: f32) {
    let hair = 0.5 / painter.ctx().pixels_per_point();
    if look.finish == Finish::Solid {
        rim(painter, rect, radius, 1.0 - hair, hair, |_| veil(0.07));
    }
}

fn pane(painter: &egui::Painter, rect: Rect, fill: impl Fn(Vec2) -> Color32) {
    let look = theme();
    rounded(painter, rect, [look.radius; 4], fill);
    finish_edge(painter, rect, &look, look.radius);
}

fn card_pane(painter: &egui::Painter, rect: Rect, fill: impl Fn(Vec2) -> Color32) {
    if painted() {
        pane(painter, rect, |_| theme().panel.gamma_multiply(PAINTED_CARD));
    } else {
        pane(painter, rect, fill);
    }
}

fn painted() -> bool {
    matches!(theme().finish, Finish::Painted(_))
}

fn canopy(painter: &egui::Painter, rect: Rect, top: Color32) {
    let radius = theme().radius;
    rounded(painter, rect, [radius, radius, 0.0, 0.0], |at| {
        top.lerp_to_gamma(Color32::TRANSPARENT, at.y)
    });
}

fn caption(look: &Theme) -> Color32 {
    look.corners[0].lerp_to_gamma(look.corners[1], 0.5)
}

fn backdrop(app: &App, ctx: &egui::Context, staged: bool, flow: Option<Flow>) -> Color32 {
    let look = theme();
    let painter = ctx.layer_painter(egui::LayerId::background());
    let window = ctx.content_rect();
    let bar = caption(&look);
    if let Finish::Painted(scene) = look.finish {
        gradient(&painter, window, look.corners);
        app.scenery.paint(&painter, scene, window, flow.unwrap_or_default().time);
        let [left, right] = look.scrim.map(|depth| look.base.gamma_multiply(depth));
        gradient(&painter, window, [left, right, left, right]);
        melt(&painter, window, bar);
        return bar;
    }
    app.scenery.rest();
    let corners = if staged { [look.panel; 4] } else { look.corners };
    gradient(&painter, window, corners);
    if !staged {
        currents(&painter, window, flow);
        melt(&painter, window, bar);
    }
    bar
}

#[derive(Clone, Copy, Default)]
struct Flow {
    time: f32,
    energy: f32,
}

fn flow(app: &App, ctx: &egui::Context) -> Option<Flow> {
    if !app.saved.plugins.motion {
        return None;
    }
    let memory = Id::new("flow");
    let mut flow = ctx
        .data(|data| data.get_temp::<Flow>(memory))
        .unwrap_or(Flow { time: 20.0, energy: 0.0 });
    let playing = app.playing() && !app.player.loading();
    if playing && watched(ctx) && !STILL.load(Ordering::Relaxed) {
        let elapsed = ctx.input(|input| input.stable_dt).min(0.1);
        let bass = app.effects.bands()[..BANDS / 4].iter().sum::<f32>() / (BANDS / 4) as f32;
        flow.energy += (bass - flow.energy) * (1.0 - (-3.0 * elapsed).exp());
        flow.time = (flow.time + elapsed * (0.7 + 0.8 * flow.energy)) % 10_000.0;
        ctx.data_mut(|data| data.insert_temp(memory, flow));
        ctx.request_repaint_after(MOTION_FRAME);
    }
    Some(flow)
}

fn currents(painter: &egui::Painter, area: Rect, flow: Option<Flow>) {
    let Some(flow) = flow else { return };
    let strength = 0.5;
    ribbon(painter, area, flow, (0.36, 1.0), strength);
    ribbon(painter, area, flow, (0.7, -1.0), strength * 0.8);
    for index in 0..SPECKS {
        let chance = |salt: f32| ((index as f32 * 12.9898 + salt * 78.233).sin() * 43_758.547).rem_euclid(1.0);
        let rise = (chance(1.0) - flow.time * (0.004 + 0.01 * chance(2.0))).rem_euclid(1.0);
        let across = (chance(3.0) + 0.02 * (flow.time * 0.3 + index as f32).sin()).rem_euclid(1.0);
        let glint = 0.5 + 0.5 * (flow.time * (0.5 + chance(4.0)) + index as f32 * 2.4).sin();
        let fade = (rise * (1.0 - rise) * 4.0).min(1.0);
        let ink = tide(chance(5.0)).lerp_to_gamma(Color32::WHITE, 0.5);
        painter.circle_filled(
            area.min + area.size() * vec2(across, rise),
            0.9 + 1.5 * chance(6.0),
            ink.gamma_multiply(strength * fade * (0.25 + 0.75 * glint)),
        );
    }
}

fn ribbon(painter: &egui::Painter, area: Rect, flow: Flow, (height, way): (f32, f32), strength: f32) {
    let mut mesh = egui::Mesh::default();
    mesh.reserve_vertices(RIBBON_LINES * RIBBON_POINTS * 3 + RIBBON_POINTS * 4);
    mesh.reserve_triangles(RIBBON_LINES * RIBBON_POINTS * 4);
    let time = flow.time * 0.32 * way;
    let swell = area.height() * (0.13 + 0.09 * flow.energy);
    let place = |lane: f32, x: f32| {
        let twist = (x * 5.2 + time * 0.8).sin();
        let wave = (x * 4.1 * way + time + lane * 0.9).sin() + 0.45 * (x * 8.7 - time * 1.3 + lane * 1.7).sin();
        let y = height + (wave * swell + twist * (lane - 0.5) * swell * 1.1) / area.height();
        area.min + area.size() * vec2(x, y)
    };
    for point in 0..RIBBON_POINTS {
        let x = point as f32 / (RIBBON_POINTS - 1) as f32;
        let edges = (x * (1.0 - x) * 5.0).min(1.0);
        let shine = 0.35 + 0.65 * (x * 6.0 - time * 1.6 + 0.5).sin().powi(2);
        let (first, last) = (place(0.0, x), place(1.0, x));
        let (first, last) = if first.y <= last.y { (first, last) } else { (last, first) };
        let ink = tide(x).gamma_multiply(strength * edges * shine * RIBBON_GLOW);
        let reach = vec2(0.0, swell * 0.5);
        for (at, color) in [
            (first - reach, Color32::TRANSPARENT),
            (first, ink),
            (last, ink),
            (last + reach, Color32::TRANSPARENT),
        ] {
            mesh.colored_vertex(at, color);
        }
        if point > 0 {
            let here = (point * 4) as u32;
            for band in 0..3 {
                mesh.add_triangle(here - 4 + band, here - 3 + band, here + band);
                mesh.add_triangle(here - 3 + band, here + band, here + 1 + band);
            }
        }
    }
    let body = (RIBBON_POINTS * 4) as u32;
    for line in 0..RIBBON_LINES {
        let lane = line as f32 / (RIBBON_LINES - 1) as f32;
        for point in 0..RIBBON_POINTS {
            let x = point as f32 / (RIBBON_POINTS - 1) as f32;
            let at = place(lane, x);
            let edges = (x * (1.0 - x) * 5.0).min(1.0);
            let shine = 0.45 + 0.55 * (x * 6.0 - time * 1.6 + lane).sin().powi(2);
            let ink = tide(x).gamma_multiply(strength * edges * shine * (1.0 - 0.6 * (lane - 0.5).abs()));
            mesh.colored_vertex(at - vec2(0.0, 1.6), Color32::TRANSPARENT);
            mesh.colored_vertex(at, ink);
            mesh.colored_vertex(at + vec2(0.0, 1.6), Color32::TRANSPARENT);
            if point > 0 {
                let here = body + ((line * RIBBON_POINTS + point) * 3) as u32;
                for (a, b) in [(here - 3, here), (here - 2, here + 1)] {
                    mesh.add_triangle(a, a + 1, b);
                    mesh.add_triangle(a + 1, b, b + 1);
                }
            }
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn melt(painter: &egui::Painter, window: Rect, bar: Color32) {
    let strip = Rect::from_min_size(window.min, vec2(window.width(), CAPTION_MELT));
    wash(painter, strip, bar, Color32::TRANSPARENT);
}

fn gradient(painter: &egui::Painter, rect: Rect, corners: [Color32; 4]) {
    let mut mesh = egui::Mesh::default();
    let places = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()];
    for (place, color) in places.into_iter().zip(corners) {
        mesh.colored_vertex(place, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn entrance(ui: &Ui, scene: Id) -> f32 {
    let now = ui.input(|input| input.time);
    let started = ui.data_mut(|data| {
        let shown = data.get_temp_mut_or_insert_with(Id::new("entrance"), || (scene, f64::NEG_INFINITY));
        if shown.0 != scene {
            *shown = (scene, now);
        }
        shown.1
    });
    let progress = ((now - started) / PAGE_FADE).min(1.0) as f32;
    if progress < 1.0 {
        ui.ctx().request_repaint();
    }
    progress * (2.0 - progress)
}

fn sticky(ui: &Ui, strip: Rect, title: &str, playable: bool) -> bool {
    ui.interact(strip, Id::new("sticky"), Sense::click());
    let mid = strip.bottom() - STICKY_HEIGHT / 2.0;
    let mut left = strip.left() + PAGE_MARGIN as f32;
    let mut clicked = false;
    if playable {
        let slot = Rect::from_center_size(pos2(left + 20.0, mid), Vec2::splat(40.0));
        let play = ui.interact(slot, Id::new("sticky-play"), Sense::click());
        let hover = hover_of(ui, &play);
        let pressed = if play.is_pointer_button_down_on() { 1.0 } else { 0.0 };
        play_disc(ui, slot.center(), 19.0 + hover - pressed, icon::PLAY, hover, 1.0);
        describe(&play, "Play");
        clicked = play.clicked();
        left = slot.right() + 16.0;
    }
    let width = strip.right() - left - PAGE_MARGIN as f32;
    label(ui, pos2(left, mid), Align2::LEFT_CENTER, title, display(28.0), theme().text, width);
    ui.painter()
        .hline(strip.x_range(), strip.bottom() - 0.5, Stroke::new(1.0, veil(0.07)));
    clicked
}

fn topbar(app: &mut App, ui: &mut Ui, out: &mut Vec<Action>) {
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), TOPBAR_HEIGHT), Sense::hover());
    let mid = bar.center().y;
    let mut left = bar.left() + 24.0;
    let steps = [
        (icon::CARET_LEFT, app.at > 0, Action::Back, "Back"),
        (icon::CARET_RIGHT, app.at + 1 < app.history.len(), Action::Forward, "Forward"),
    ];
    for (symbol, enabled, action, hint) in steps {
        let slot = Rect::from_center_size(pos2(left + 18.0, mid), Vec2::splat(36.0));
        if !enabled {
            ui.painter()
                .text(slot.center(), Align2::CENTER_CENTER, symbol, glyph(17.0), FAINT.gamma_multiply(0.5));
        } else if icon_button(ui, slot, Id::new(hint), symbol, glyph(17.0), MUTED, hint).clicked() {
            out.push(action);
        }
        left += 40.0;
    }
    left += 10.0;

    let field = Rect::from_min_size(
        pos2(left, mid - 21.0),
        vec2((bar.right() - SEARCH_CLEARANCE - left).min(SEARCH_WIDTH), 42.0),
    );
    let background = ui.painter().add(Shape::Noop);
    ui.painter().text(
        pos2(field.left() + 22.0, mid),
        Align2::CENTER_CENTER,
        icon::MAGNIFYING_GLASS,
        glyph(17.0),
        MUTED,
    );
    let input = Rect::from_min_max(pos2(field.left() + 44.0, field.top()), pos2(field.right() - 64.0, field.bottom()));
    let layout = egui::Layout::left_to_right(Align::Center);
    let response = ui
        .scope_builder(UiBuilder::new().max_rect(input).layout(layout), |ui| {
            let edit = egui::TextEdit::singleline(&mut app.query)
                .id(Id::new("search"))
                .frame(false)
                .margin(Margin::ZERO)
                .desired_width(input.width())
                .font(sans(14.5))
                .text_color(theme().text)
                .hint_text(RichText::new("Search music or paste a YouTube link").color(FAINT));
            ui.add(edit)
        })
        .inner;
    if std::mem::take(&mut app.focus_search) {
        response.request_focus();
        let id = response.id;
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
            let end = egui::text::CCursor::new(app.query.chars().count());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
            state.store(ui.ctx(), id);
        }
    }
    if response.changed() {
        app.typed = Some(Instant::now());
    }
    let query = app.query.trim();
    if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) && !query.is_empty() {
        app.typed = None;
        out.push(Action::Go(Route::Search(query.to_owned())));
    }
    let focus = ui.ctx().animate_bool_with_time(Id::new("search-focus"), response.has_focus(), 0.12);
    let stroke = Stroke::new(1.0 + 0.5 * focus, veil(0.08).lerp_to_gamma(theme().accent, focus));
    ui.painter().set(
        background,
        RectShape::new(field, 21.0, veil(0.07 + 0.02 * focus), stroke, StrokeKind::Inside),
    );
    if response.has_focus() && crate::links::parse(query).is_some() {
        let key = pos2(field.right() - 52.0, mid);
        ui.painter()
            .text(key, Align2::CENTER_CENTER, icon::ARROW_ELBOW_DOWN_LEFT, glyph(16.0), theme().accent);
    }
    let trailing = pos2(field.right() - 24.0, mid);
    if app.query.is_empty() {
        let hint = ui.painter().layout_no_wrap(shortcut_text("K"), medium(11.5), FAINT);
        let slot = pos2(field.right() - 12.0, mid);
        let cap = Align2::RIGHT_CENTER.anchor_size(slot, vec2(hint.size().x + 14.0, 22.0));
        ui.painter().rect_filled(cap, 6.0, veil(0.07));
        centered_galley(ui, cap, hint, FAINT);
    } else if icon_button(
        ui,
        Rect::from_center_size(trailing, Vec2::splat(30.0)),
        Id::new("search-clear"),
        icon::X,
        glyph(14.0),
        MUTED,
        "Clear",
    )
    .clicked()
    {
        app.query.clear();
        app.typed = None;
        response.request_focus();
    }
    ui.allocate_rect(bar, Sense::hover());
}

fn content(app: &mut App, ui: &mut Ui, out: &mut Vec<Action>) {
    let area = ui.max_rect();
    let route = app.route().clone();
    let header = match app.pages.get(&route) {
        Some(Load::Ready(page)) => match &page.header {
            Some(header) => Some((header.thumb.as_str(), HERO_ART)),
            None if route == Route::Home => {
                let side = lead_height(area.width() - 2.0 * PAGE_MARGIN as f32);
                let lead = page.sections.first().and_then(|section| section.items.first());
                lead.map(|item| (app.saved.covers.of(item), side))
            }
            None => None,
        },
        _ => None,
    };
    let playing = app.now_playing().map(|item| (app.saved.covers.of(item), BAR_ART));
    let picture = |source: Option<(&str, f32)>| source.and_then(|(thumb, size)| app.art.get(ui.ctx(), thumb, size));
    let tint = picture(header)
        .or_else(|| picture(playing))
        .map_or(theme().haze, |picture| picture.tint.lerp_to_gamma(theme().haze, theme().own_mood));
    let glow = mood(ui, "ambient", Some(tint), theme().base, AMBIENT_LUMINANCE);
    let haze = Rect::from_min_size(area.min, vec2(area.width(), AMBIENT_HEIGHT.min(area.height())));
    let over_scene = painted();
    if over_scene {
        let wanted = if route == Route::Home { HOME_SHEET } else { theme().sheet };
        let depth = ui.ctx().animate_value_with_time(Id::new("sheet"), wanted, 0.2);
        pane(ui.painter(), area, |_| theme().base.gamma_multiply(depth));
    } else {
        canopy(ui.painter(), haze, glow);
    }
    topbar(app, ui, out);

    let loading = matches!(app.pages.get(&route), Some(Load::Loading));
    let dimmed = match &route {
        Route::Search(_) if loading => app
            .stale_results
            .clone()
            .filter(|earlier| matches!(app.pages.get(earlier), Some(Load::Ready(_)))),
        _ => None,
    };
    let scene = if matches!(route, Route::Search(_)) && (dimmed.is_some() || !loading) {
        Id::new("search-results")
    } else {
        Id::new((&route, loading))
    };
    let shown = entrance(ui, scene);
    let headline = match (&route, app.pages.get(&route)) {
        (Route::Liked, _) => Some(("Liked songs".to_owned(), !app.saved.liked.is_empty())),
        (Route::Recent, _) => Some(("Recently played".to_owned(), !app.saved.recent.is_empty())),
        (Route::Browse(_), Some(Load::Ready(page))) => page.header.as_ref().map(|header| {
            let playable = page.sections.iter().flat_map(|section| &section.items).any(Item::is_song);
            (header.title.clone(), playable)
        }),
        _ => None,
    };
    let margin = Margin {
        left: PAGE_MARGIN,
        right: PAGE_MARGIN,
        top: 8 + ((1.0 - shown) * PAGE_RISE) as i8,
        bottom: 56,
    };
    let scrolled = egui::ScrollArea::vertical().id_salt(&route).auto_shrink(false).show(ui, |ui| {
        Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_opacity(shown);
            if route == Route::Library {
                library_page(app, ui, out);
                return;
            }
            let mut cx = Cx {
                art: &app.art,
                covers: &app.saved.covers,
                playing: app.now_playing().map_or("", |item| item.video_id.as_str()),
                paused: app.player.paused(),
                liked: &app.saved.liked,
                disliked: &app.saved.disliked,
                single: matches!(route, Route::Search(_) | Route::Home),
                offline: app.songs.as_ref().map(|_| &app.pin_progress),
                aside: None,
                loading_sections: app
                    .fetching_all
                    .iter()
                    .filter(|(fetching, _)| *fetching == route)
                    .map(|(_, at)| *at)
                    .collect(),
                out: &mut *out,
            };
            match &route {
                Route::Library => {}
                Route::Liked => {
                    let empty = ["No liked songs yet", "Tap the heart on any track to keep it here."];
                    local(ui, &mut cx, "Liked songs", icon::HEART, &app.saved.liked, empty, false);
                }
                Route::Recent => {
                    let empty = ["Nothing played yet", "Tracks you listen to are remembered here."];
                    local(
                        ui,
                        &mut cx,
                        "Recently played",
                        icon::CLOCK_COUNTER_CLOCKWISE,
                        &app.saved.recent,
                        empty,
                        true,
                    );
                }
                Route::Settings => settings(ui, app, cx.out),
                Route::Plugins => plugins_page(ui, app, cx.out),
                Route::Stats => stats_page(ui, app, &mut cx),
                Route::Search(_) if dimmed.is_some() => {
                    let earlier = dimmed.as_ref().unwrap_or(&route);
                    let query = match earlier {
                        Route::Search(query) => Some(query.as_str()),
                        _ => None,
                    };
                    ui.set_opacity(shown * DIMMED_RESULTS);
                    page(ui, &mut cx, app.pages.get(earlier), &app.saved.pinned, &app.saved.sidebar, query);
                }
                Route::Search(query) => page(
                    ui,
                    &mut cx,
                    app.pages.get(&route),
                    &app.saved.pinned,
                    &app.saved.sidebar,
                    Some(query),
                ),
                Route::Home | Route::Browse(_) => {
                    page(ui, &mut cx, app.pages.get(&route), &app.saved.pinned, &app.saved.sidebar, None);
                }
            }
        });
    });

    let edge = scrolled.inner_rect.top() - ui.visuals().clip_rect_margin;
    let backdrop = glow.lerp_to_gamma(theme().base, ((edge - haze.top()) / haze.height()).clamp(0.0, 1.0));
    let fade = Rect::from_min_size(
        pos2(area.left(), edge),
        vec2(area.width(), TOPBAR_FADE + ui.visuals().clip_rect_margin),
    );
    if !over_scene {
        wash(ui.painter(), fade, backdrop, Color32::TRANSPARENT);
    }

    let past_hero = scrolled.state.offset.y > HERO_TOP + HERO_ART - 36.0;
    let stuck = ui
        .ctx()
        .animate_bool_with_time(Id::new("sticky"), headline.is_some() && past_hero, 0.16);
    let Some((title, playable)) = headline.filter(|_| stuck > 0.0) else {
        return;
    };
    let overlap = ui.visuals().clip_rect_margin;
    let strip = Rect::from_min_size(
        pos2(area.left(), area.top() + TOPBAR_HEIGHT - overlap),
        vec2(area.width(), STICKY_HEIGHT + overlap),
    );
    let mut pane = ui.new_child(UiBuilder::new().id_salt("sticky").max_rect(strip));
    pane.set_clip_rect(strip);
    pane.set_opacity(stuck);
    pane.painter().rect_filled(strip, 0.0, theme().base);
    if !over_scene {
        wash(pane.painter(), haze, glow, theme().base);
    }
    if sticky(&pane, strip, &title, playable) {
        let songs = match (&route, app.pages.get(&route)) {
            (Route::Liked, _) => app.saved.liked.clone(),
            (Route::Recent, _) => app.saved.recent.clone(),
            (_, Some(Load::Ready(page))) => page.songs(),
            _ => Vec::new(),
        };
        out.push(Action::Play(songs, 0));
    }
}

fn footnote(ui: &mut Ui, card: Rect, text: &str) {
    let at = pos2(card.left() + 4.0, card.bottom() + 16.0);
    label(ui, at, Align2::LEFT_CENTER, text, sans(12.0), FAINT, card.width());
    ui.add_space(FOOTNOTE_GAP);
}

fn section(ui: &mut Ui, title: &str, height: f32, body: impl FnOnce(&mut Ui)) -> Rect {
    let full = ui.available_width();
    let width = full.min(SETTINGS_WIDTH);
    eyebrow(ui, title, (full - width) / 2.0 + 4.0);
    let (slot, _) = ui.allocate_exact_size(vec2(full, height), Sense::hover());
    let card = Rect::from_center_size(slot.center(), vec2(width, height));
    ui.painter().rect_filled(card, CARD_RADIUS, veil(0.05));
    let mut inner = ui.new_child(UiBuilder::new().id_salt(title).max_rect(card.shrink(CARD_PAD)));
    inner.set_clip_rect(card.intersect(ui.clip_rect()));
    body(&mut inner);
    ui.add_space(SECTION_GAP);
    card
}

fn keycaps(ui: &Ui, right_center: Pos2, parts: &[String], tint: Color32) -> f32 {
    let mut right = right_center.x;
    for part in parts.iter().rev() {
        let galley = ui.painter().layout_no_wrap(part.clone(), bold(12.0), tint);
        let size = vec2((galley.size().x + 18.0).max(30.0), 28.0);
        let cap = Rect::from_min_size(pos2(right - size.x, right_center.y - size.y / 2.0), size);
        let (fill, edge) = if tint == theme().accent {
            (theme().accent.gamma_multiply(0.14), theme().accent.gamma_multiply(0.6))
        } else {
            (veil(0.09), veil(0.13))
        };
        ui.painter().rect(cap, 7.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
        ui.painter().galley(cap.center() - galley.size() / 2.0, galley, tint);
        right = cap.left() - 6.0;
    }
    right + 6.0
}

fn hotkey_row(ui: &mut Ui, app: &App, command: Command, enabled: bool, out: &mut Vec<Action>) {
    let portal = hotkeys::through_portal();
    let sense = if enabled && !portal { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HOTKEY_ROW), sense);
    let recording = app.recording == Some(command);
    let taken = app.hotkey_taken.contains(&command);
    let hover = if enabled && !portal { hover_of(ui, &response) } else { 0.0 };
    let lit = ui
        .ctx()
        .animate_bool_with_time(response.id.with("recording"), recording, HOVER_TIME);
    ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.06 * hover.max(lit)));
    let middle = rect.center().y;
    let symbol = match command {
        Command::PlayPause => icon::PLAY_PAUSE,
        Command::Next => icon::SKIP_FORWARD,
        Command::Previous => icon::SKIP_BACK,
        Command::VolumeUp => icon::SPEAKER_HIGH,
        Command::VolumeDown => icon::SPEAKER_LOW,
        Command::Overlay => icon::PICTURE_IN_PICTURE,
        Command::LyricsEarlier | Command::LyricsLater => icon::TIMER,
    };
    let tone = MUTED.lerp_to_gamma(theme().text, hover);
    ui.painter()
        .text(pos2(rect.left() + 22.0, middle), Align2::CENTER_CENTER, symbol, glyph(17.0), tone);
    let edge = pos2(rect.right() - 14.0, middle);
    let caps_left = match (recording, app.saved.hotkey_combos[command as usize]) {
        _ if portal => match hotkeys::portal_trigger(command) {
            Some(trigger) => keycaps(ui, edge, &trigger.split('+').map(str::to_owned).collect::<Vec<_>>(), theme().text),
            None => label(ui, edge, Align2::RIGHT_CENTER, "Set in system settings", sans(13.0), FAINT, 160.0).left(),
        },
        (true, _) => keycaps(ui, edge, &["Press keys\u{2026}".to_owned()], theme().accent),
        (false, Some(combo)) => keycaps(ui, edge, &combo.parts(), theme().text),
        (false, None) => label(ui, edge, Align2::RIGHT_CENTER, "Not set", sans(13.0), FAINT, 120.0).left(),
    };
    let note = match (recording, taken) {
        (true, _) => "Hold Ctrl, Alt or Shift with a key. Esc cancels, Backspace clears.",
        (false, true) => "In use by another app",
        (false, false) => "",
    };
    let shown = ui
        .ctx()
        .animate_bool_with_time(response.id.with("note"), !note.is_empty(), HOVER_TIME);
    let (left, width) = (rect.left() + 46.0, caps_left - rect.left() - 58.0);
    let name = pos2(left, middle - 9.0 * shown);
    label(ui, name, Align2::LEFT_CENTER, command.name(), medium(13.5), theme().text, width);
    if shown > 0.0 {
        let color = if taken && !recording { theme().accent } else { MUTED };
        let at = pos2(left, middle + 11.0);
        label(ui, at, Align2::LEFT_CENTER, note, sans(12.0), color.gamma_multiply(shown), width);
    }
    if enabled {
        describe(&response, command.name());
        if response.clicked() {
            out.push(Action::Record((!recording).then_some(command)));
        }
    }
}

fn discord_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let open = ui.ctx().animate_bool_with_time(Id::new("discord-open"), app.saved.discord, 0.16);
    let extra = STATUS_ROW + 4.0 * SETTING_ROW;
    let height = 2.0 * CARD_PAD + SETTING_ROW + extra * open;
    section(ui, "Discord", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::DISCORD_LOGO, "Show on Discord", app.saved.discord) {
            out.push(Action::ShowOnDiscord(!app.saved.discord));
        }
        if open == 0.0 {
            return;
        }
        ui.multiply_opacity(open);
        let status = match app.discord_linked {
            Some(true) if app.playing() => "Connected to Discord",
            Some(true) => "Shows while a song is playing",
            Some(false) => "Discord is not running",
            None => "",
        };
        let (line, response) = ui.allocate_exact_size(vec2(size.x, STATUS_ROW), Sense::hover());
        let at = pos2(line.left() + 46.0, line.center().y);
        label(ui, at, Align2::LEFT_CENTER, status, sans(12.0), MUTED, size.x - 58.0);
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, status));
        for (headline, text) in [
            (Headline::App, "Listening to Tubefast"),
            (Headline::Artist, "Listening to the artist"),
            (Headline::Song, "Listening to the song"),
        ] {
            let chosen = app.saved.discord_headline == headline;
            let symbol = if chosen { icon::CHECK } else { "" };
            let row = wide_row(ui, size, symbol, glyph(15.0), theme().accent, text);
            row.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, text));
            if row.clicked() {
                out.push(Action::DiscordHeadline(headline));
            }
        }
        let (row, _) = ui.allocate_exact_size(size, Sense::hover());
        if app.saved.discord_headline == Headline::Custom {
            let at = pos2(row.left() + 22.0, row.center().y);
            ui.painter()
                .text(at, Align2::CENTER_CENTER, icon::CHECK, glyph(15.0), theme().accent);
        }
        let field = Rect::from_min_max(
            pos2(row.left() + 38.0, row.top() + 5.0),
            pos2(row.right() - 8.0, row.bottom() - 5.0),
        );
        ui.painter().rect_filled(field, 7.0, veil(0.07));
        let mut name = app.saved.discord_name.clone();
        let edit = egui::TextEdit::singleline(&mut name)
            .id(Id::new("discord-name"))
            .frame(false)
            .margin(Margin::ZERO)
            .font(medium(13.5))
            .text_color(theme().text)
            .vertical_align(Align::Center)
            .hint_text(RichText::new("Your own text").color(FAINT));
        let typed = ui.put(field.shrink2(vec2(10.0, 0.0)), edit);
        typed.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Your own text"));
        if typed.changed() || typed.gained_focus() {
            out.push(Action::DiscordName(name));
        }
    });
}

fn translation_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let height = 2.0 * CARD_PAD + 2.0 * SETTING_ROW;
    let card = section(ui, "Lyrics translation", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        let (row, _) = ui.allocate_exact_size(size, Sense::hover());
        let field_id = Id::new("deepl-key");
        let focused = ui.memory(|memory| memory.has_focus(field_id));
        let lit = ui
            .ctx()
            .animate_bool_with_time(field_id.with("lit"), focused || ui.rect_contains_pointer(row), HOVER_TIME);
        ui.painter().rect_filled(row, 7.0, veil(0.08 * lit));
        ui.painter().text(
            pos2(row.left() + 22.0, row.center().y),
            Align2::CENTER_CENTER,
            icon::KEY,
            glyph(17.0),
            MUTED,
        );
        let field = Rect::from_min_max(pos2(row.left() + 46.0, row.top()), pos2(row.right() - 12.0, row.bottom()));
        let mut key = app.translation_draft.clone();
        let edit = egui::TextEdit::singleline(&mut key)
            .id(field_id)
            .password(true)
            .frame(false)
            .margin(Margin::ZERO)
            .font(medium(13.5))
            .text_color(theme().text)
            .vertical_align(Align::Center)
            .hint_text(RichText::new("DeepL API key").color(FAINT));
        let typed = ui.put(field, edit);
        typed.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "DeepL API key"));
        if typed.changed() {
            out.push(Action::TranslationKeyTyped(key));
        }
        if typed.lost_focus() {
            out.push(Action::TranslationKeyKept);
        }
        let chosen = app.saved.translation_language.as_str();
        let name = format!("Translate to {}", translate::language_name(chosen));
        let picker = wide_row(ui, size, icon::TRANSLATE, glyph(17.0), MUTED, &name);
        ui.painter().text(
            pos2(picker.rect.right() - 22.0, picker.rect.center().y),
            Align2::CENTER_CENTER,
            icon::CARET_DOWN,
            glyph(14.0),
            FAINT,
        );
        egui::Popup::menu(&picker).gap(4.0).show(|ui| {
            ui.set_width(MENU_WIDTH);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (code, language) in translate::LANGUAGES {
                    let selected = code == chosen;
                    let symbol = if selected { icon::CHECK } else { "" };
                    let row = menu_row(ui, symbol, glyph(15.0), theme().accent, language);
                    row.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, language));
                    if row.clicked() && !selected {
                        out.push(Action::TranslationLanguage(code.to_owned()));
                    }
                }
            });
        });
    });
    let text = "Your own DeepL key. Lyrics go to DeepL only while Show translation is on in the lyrics panel.";
    footnote(ui, card, text);
}

fn notice_section(ui: &mut Ui, title: &str, symbol: &str, reason: &str) {
    let text_width = ui.available_width().min(SETTINGS_WIDTH) - 2.0 * CARD_PAD - 58.0;
    let galley = fit(ui, reason, medium(13.5), MUTED, text_width, 8);
    let row_height = SETTING_ROW.max(galley.size().y + 24.0);
    section(ui, title, 2.0 * CARD_PAD + row_height, |ui| {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::hover());
        let at = pos2(row.left() + 22.0, row.center().y);
        ui.painter().text(at, Align2::CENTER_CENTER, symbol, glyph(17.0), MUTED);
        let at = pos2(row.left() + 46.0, row.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, MUTED);
    });
}

fn hotkey_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    if let Some(reason) = hotkeys::unavailable() {
        notice_section(ui, "Global hotkeys", icon::KEYBOARD, reason);
        return;
    }
    let height = 2.0 * CARD_PAD + SETTING_ROW + hotkeys::listed().len() as f32 * HOTKEY_ROW;
    let card = section(ui, "Global hotkeys", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::KEYBOARD, "Enable global hotkeys", app.saved.hotkeys) {
            out.push(Action::GlobalHotkeys(!app.saved.hotkeys));
        }
        let on = ui.ctx().animate_bool_with_time(Id::new("hotkeys-on"), app.saved.hotkeys, 0.16);
        ui.multiply_opacity(egui::lerp(0.4..=1.0, on));
        for command in hotkeys::listed() {
            hotkey_row(ui, app, command, app.saved.hotkeys, out);
        }
    });
    let reset_at = pos2(card.right() - 10.0, card.top() - 15.0);
    if !hotkeys::through_portal()
        && app.saved.hotkey_combos != hotkeys::standard_combos()
        && text_button(ui, reset_at, Id::new("hotkeys-reset"), "Reset to defaults").clicked()
    {
        out.push(Action::ResetHotkeys);
    }
    let text = if hotkeys::through_portal() {
        "The keys are chosen in your desktop's system settings, under Shortcuts. Hotkeys keep working while Drift is minimized."
    } else {
        "Hotkeys keep working while Drift is minimized. Each one needs Ctrl, Alt or Shift."
    };
    footnote(ui, card, text);
}

fn audio_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let card = section(ui, "Audio", 2.0 * CARD_PAD + SETTING_ROW, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::WAVEFORM, "Even volume", app.saved.normalize_volume) {
            out.push(Action::EvenVolume(!app.saved.normalize_volume));
        }
    });
    let text = "Turns loud songs down so every song plays at a similar volume.";
    footnote(ui, card, text);
}

fn style_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    section(ui, "Style", 2.0 * CARD_PAD + STYLE_TILE, |ui| {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), STYLE_TILE), Sense::hover());
        let gap = 6.0;
        let width = (row.width() - gap * (THEMES.len() - 1) as f32) / THEMES.len() as f32;
        for (spot, index) in STYLE_ORDER.into_iter().enumerate() {
            let look = &THEMES[index];
            let tile = Rect::from_min_size(row.min + vec2(spot as f32 * (width + gap), 0.0), vec2(width, STYLE_TILE));
            let response = ui.interact(tile, Id::new(("style", index)), Sense::click());
            let hover = hover_of(ui, &response);
            let chosen = app.saved.style as usize == index;
            let lit = if chosen { 0.1 } else { 0.05 * hover };
            ui.painter().rect_filled(tile, ROW_RADIUS, veil(lit));
            style_preview(ui, Rect::from_min_max(tile.min + vec2(8.0, 8.0), tile.max - vec2(8.0, 32.0)), look);
            let ink = if chosen {
                theme().text
            } else {
                MUTED.lerp_to_gamma(theme().text, hover)
            };
            let galley = fit(ui, look.name, if chosen { bold(13.0) } else { medium(13.0) }, ink, width - 12.0, 1);
            let name = Rect::from_center_size(pos2(tile.center().x, tile.bottom() - 16.0), galley.size());
            ui.painter().galley(name.min, galley, ink);
            if chosen {
                let edge = Stroke::new(1.5, theme().accent);
                ui.painter().rect_stroke(tile, ROW_RADIUS, edge, StrokeKind::Inside);
            }
            focus_ring(ui, &response, tile, ROW_RADIUS);
            response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, look.name));
            if response.clicked() && !chosen {
                out.push(Action::Style(index as u8));
            }
        }
    });
}

fn accent_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    const SOURCES: [(AccentFrom, &str); 3] = [
        (AccentFrom::Cover, "Album cover"),
        (AccentFrom::Style, "Style"),
        (AccentFrom::Own, "My own"),
    ];
    let accent = app.saved.accent.clone();
    let own = accent.from == AccentFrom::Own;
    let open = ui.ctx().animate_bool_with_time(Id::new("accent-own"), own, DRAWER_TIME);
    let height = 2.0 * CARD_PAD + (1.0 + 2.0 * open) * SETTING_ROW;
    section(ui, "Accent colour", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        let options = SOURCES.map(|(from, text)| Choice {
            text,
            allowed: true,
            lit: from == accent.from,
        });
        if let Some(index) = choice_row(ui, size, icon::DROP, "Taken from", 100.0, &options, "") {
            out.push(Action::Accent(Accent {
                from: SOURCES[index].0,
                ..accent.clone()
            }));
        }
        if open <= 0.0 {
            return;
        }
        ui.set_opacity(open);
        let hue = |at: f32| lit_to(at, accent.strength.max(0.45), ACCENT_LUMINANCE);
        if let Some(hue) = colour_row(ui, size, "Colour", accent.hue, own, hue) {
            out.push(Action::Accent(Accent { hue, ..accent.clone() }));
        }
        let strength = |at: f32| lit_to(accent.hue, at, ACCENT_LUMINANCE);
        if let Some(strength) = colour_row(ui, size, "Strength", accent.strength, own, strength) {
            out.push(Action::Accent(Accent { strength, ..accent }));
        }
    });
}

fn colour_row(ui: &mut Ui, size: Vec2, text: &str, value: f32, enabled: bool, ink: impl Fn(f32) -> Color32) -> Option<f32> {
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let middle = row.center().y;
    label(
        ui,
        pos2(row.left() + 46.0, middle),
        Align2::LEFT_CENTER,
        text,
        medium(13.5),
        theme().text,
        100.0,
    );
    let track = Rect::from_min_max(
        pos2(row.right() - 27.0 - COLOUR_WIDTH, middle - 5.0),
        pos2(row.right() - 27.0, middle + 5.0),
    );
    let steps = 24;
    let mut strip = egui::Mesh::default();
    for step in 0..=steps {
        let share = step as f32 / steps as f32;
        let at = track.left() + track.width() * share;
        strip.colored_vertex(pos2(at, track.top()), ink(share));
        strip.colored_vertex(pos2(at, track.bottom()), ink(share));
        if step > 0 {
            let last = strip.vertices.len() as u32 - 1;
            strip.add_triangle(last - 3, last - 2, last - 1);
            strip.add_triangle(last - 2, last - 1, last);
        }
    }
    ui.painter().circle_filled(track.left_center(), 5.0, ink(0.0));
    ui.painter().circle_filled(track.right_center(), 5.0, ink(1.0));
    ui.painter().add(Shape::mesh(strip));
    let knob = pos2(track.left() + track.width() * value.clamp(0.0, 1.0), middle);
    ui.painter().circle_filled(knob, 8.5, theme().text);
    ui.painter().circle_filled(knob, 6.0, ink(value));
    if !enabled {
        return None;
    }
    let grab = ui.interact(track.expand2(vec2(10.0, 12.0)), Id::new(("colour", text)), Sense::click_and_drag());
    describe(&grab, text);
    focus_ring(ui, &grab, track.expand2(vec2(10.0, 7.0)), 12.0);
    let steps = arrow_steps(ui, &grab);
    if steps != 0 {
        return Some((value + steps as f32 * 0.02).clamp(0.0, 1.0));
    }
    let pointer = grab.interact_pointer_pos().filter(|_| grab.dragged() || grab.clicked())?;
    Some(((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0))
}

fn style_preview(ui: &Ui, rect: Rect, look: &Theme) {
    if let Finish::Painted(scene) = look.finish
        && let Some(picture) = bundled(ui.ctx(), look.name, scene.thumbnail())
    {
        let trim = ((1.0 - rect.width() / rect.height() / 1.6) / 2.0).clamp(0.0, 0.45);
        egui::Image::from_texture((picture.id(), rect.size()))
            .uv(Rect::from_min_max(pos2(trim, 0.0), pos2(1.0 - trim, 1.0)))
            .corner_radius(ROW_RADIUS - 2.0)
            .paint_at(ui, rect);
        return;
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let mix = |at: Vec2| {
        let top = look.corners[0].lerp_to_gamma(look.corners[1], at.x);
        top.lerp_to_gamma(look.corners[2].lerp_to_gamma(look.corners[3], at.x), at.y)
    };
    rounded(&painter, rect, [10.0; 4], mix);
    let side = Rect::from_min_size(rect.min + vec2(7.0, 7.0), vec2(rect.width() * 0.3, rect.height() - 14.0));
    let main = Rect::from_min_max(pos2(side.right() + 6.0, side.top()), rect.max - vec2(7.0, 7.0));
    let radius = (look.radius * 0.35).max(3.0);
    for card in [side, main] {
        rounded(&painter, card, [radius; 4], |_| look.panel);
        finish_edge(&painter, card, look, radius);
    }
    let button = Rect::from_min_size(main.left_bottom() + vec2(7.0, -17.0), vec2((main.width() - 14.0).min(34.0), 10.0));
    rounded(&painter, button, [5.0; 4], |at| look.accent.lerp_to_gamma(look.tide, at.x));
    let line = Rect::from_min_size(main.min + vec2(7.0, 8.0), vec2((main.width() - 14.0) * 0.7, 5.0));
    painter.rect_filled(line, 2.5, look.text.gamma_multiply(0.85));
}

fn window_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let card = section(ui, "Window", 2.0 * CARD_PAD + 2.0 * SETTING_ROW, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::APP_WINDOW, "Minimize to tray on close", app.saved.hide_on_close) {
            out.push(Action::HideOnClose(!app.saved.hide_on_close));
        }
        if let Some(scale) = scale_row(ui, size, app.saved.ui_scale.unwrap_or(1.0), app.relative_fit()) {
            out.push(Action::UiScale(scale));
        }
    });
    let text = "Window scale is relative to your desktop's scaling.";
    footnote(ui, card, text);
}

fn scale_row(ui: &mut Ui, size: Vec2, chosen: f32, fit: f32) -> Option<f32> {
    let labels = scale::RELATIVE.map(scale::label);
    let options: Vec<Choice> = scale::RELATIVE
        .iter()
        .zip(&labels)
        .map(|(value, text)| Choice {
            text,
            allowed: *value <= fit + 0.01,
            lit: *value <= fit + 0.01 && (chosen - value).abs() < 0.01,
        })
        .collect();
    let refusal = "not enough room on this screen";
    choice_row(ui, size, icon::TEXT_AA, "Scale", 54.0, &options, refusal).map(|index| scale::RELATIVE[index])
}

struct Choice<'a> {
    text: &'a str,
    allowed: bool,
    lit: bool,
}

fn choice_row(ui: &mut Ui, size: Vec2, symbol: &str, name: &str, each: f32, options: &[Choice], refusal: &str) -> Option<usize> {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let middle = rect.center().y;
    ui.painter()
        .text(pos2(rect.left() + 22.0, middle), Align2::CENTER_CENTER, symbol, glyph(17.0), MUTED);
    let row_width = each * options.len() as f32;
    let name_width = rect.right() - row_width - 70.0 - rect.left();
    label(
        ui,
        pos2(rect.left() + 46.0, middle),
        Align2::LEFT_CENTER,
        name,
        medium(13.5),
        theme().text,
        name_width.max(0.0),
    );
    let right = rect.right() - 12.0;
    for (index, Choice { text, allowed, lit }) in options.iter().enumerate() {
        let (allowed, lit) = (*allowed, *lit);
        let segment =
            Rect::from_min_size(pos2(right - row_width + each * index as f32, middle - 14.0), vec2(each, 28.0)).shrink2(vec2(2.0, 0.0));
        let response = ui.interact(
            segment,
            Id::new((name, index)),
            if allowed { Sense::click() } else { Sense::hover() },
        );
        let hover = hover_of(ui, &response);
        let fill = match (allowed, lit) {
            (false, _) => veil(0.03),
            (_, true) => theme().accent.lerp_to_gamma(Color32::WHITE, 0.12 * hover),
            (_, false) => veil(0.09 + 0.05 * hover),
        };
        ui.painter().rect_filled(segment, 8.0, fill);
        let ink = match (allowed, lit) {
            (false, _) => FAINT,
            (_, true) => theme().on_accent,
            (_, false) => theme().text,
        };
        ui.painter().text(segment.center(), Align2::CENTER_CENTER, text, sans(12.5), ink);
        if allowed {
            response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, lit, text));
            if response.clicked() {
                return Some(index);
            }
        } else {
            let reason = format!("{text}, {refusal}");
            response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, false, false, &reason));
        }
    }
    None
}

fn storage_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let Some(songs) = &app.songs else { return };
    let limit = app.saved.song_cache_mb;
    let pinned = app.pin_total;
    let has_pins = pinned.1 > 0 && limit > 0;
    let rows = if has_pins { 4 } else { 3 };
    let card = section(ui, "Saved songs", 2.0 * CARD_PAD + rows as f32 * SETTING_ROW, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        let options = LIMITS.map(|(megabytes, text)| Choice {
            text,
            allowed: true,
            lit: megabytes == limit,
        });
        if let Some(index) = choice_row(ui, size, icon::HARD_DRIVES, "Space to use", 66.0, &options, "") {
            out.push(Action::SongCache(LIMITS[index].0));
        }
        let (row, _) = ui.allocate_exact_size(size, Sense::hover());
        let middle = row.center().y;
        ui.painter().text(
            pos2(row.left() + 22.0, middle),
            Align2::CENTER_CENTER,
            icon::MUSIC_NOTE,
            glyph(17.0),
            MUTED,
        );
        let at = pos2(row.left() + 46.0, middle);
        label(
            ui,
            at,
            Align2::LEFT_CENTER,
            &songs.describe(),
            medium(13.5),
            theme().text,
            row.width() - 140.0,
        );
        if !songs.nothing_to_clear() && text_button(ui, pos2(row.right() - 14.0, middle), Id::new("songs-clear"), "Clear").clicked() {
            out.push(Action::Ask(Some(Question::ClearSongs)));
        }
        ui.add_enabled_ui(limit > 0, |ui| {
            let text = format!("Keep my {} most replayed songs offline", crate::diary::REPLAYS_KEPT);
            if switch_row(ui, size, icon::REPEAT, &text, app.saved.keep_replays) {
                out.push(Action::KeepReplays(!app.saved.keep_replays));
            }
        });
        if has_pins {
            let words = pins::describe(app.pins.state(), pinned, crate::cache::stamp());
            note_row(ui, size, icon::CLOUD_ARROW_DOWN, &words);
        }
    });
    let text = if songs.short_of_room() {
        "Your drive is nearly full, so new songs aren't kept until there's more room."
    } else if limit == 0 && songs.has_pins() {
        "Off keeps nothing, not even pinned songs."
    } else if limit == 0 {
        "Off keeps nothing, so every replay downloads the song again."
    } else if songs.full_of_pins() {
        "Pinned songs fill this space, so other songs aren't kept. Pick a bigger size to keep more."
    } else {
        "Songs you play all the way through are kept, so replays use no data."
    };
    footnote(ui, card, text);
}

fn update_status(app: &App, ui: &mut Ui, size: Vec2, out: &mut Vec<Action>) {
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let middle = row.center().y;
    let ready = app.staged.is_some();
    let (text, button) = match &app.update {
        _ if app.updating => ("Downloading the new version".to_owned(), None),
        Some(version) if ready => (format!("Version {version} is ready"), Some(("Restart now", Action::GetUpdate))),
        Some(version) => (format!("Version {version} is out"), Some(("Update now", Action::GetUpdate))),
        None if app.checking => ("Looking for a new version".to_owned(), None),
        None if app.check_failed => (
            "Couldn't check for a new version".to_owned(),
            Some(("Try again", Action::CheckForUpdate)),
        ),
        None => (
            format!("You're on {VERSION}, the newest version"),
            Some(("Check now", Action::CheckForUpdate)),
        ),
    };
    ui.painter().text(
        pos2(row.left() + 22.0, middle),
        Align2::CENTER_CENTER,
        icon::ARROW_CLOCKWISE,
        glyph(17.0),
        MUTED,
    );
    let at = pos2(row.left() + 46.0, middle);
    label(ui, at, Align2::LEFT_CENTER, &text, medium(13.5), theme().text, row.width() - 170.0);
    if let Some((name, action)) = button
        && text_button(ui, pos2(row.right() - 14.0, middle), Id::new("update-status"), name).clicked()
    {
        out.push(action);
    }
}

fn updates_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    if !app.beta_supported {
        return;
    }
    let choice = if app.beta_choice() { SETTING_ROW } else { 0.0 };
    let betas = !crate::update::is_beta(VERSION) || !app.saved.auto_update;
    let rows = if betas { 3.0 } else { 2.0 };
    let card = section(ui, "Updates", 2.0 * CARD_PAD + rows * SETTING_ROW + choice, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::ARROW_CIRCLE_UP, "Automatic updates", app.saved.auto_update) {
            out.push(Action::AutoUpdate(!app.saved.auto_update));
        }
        update_status(app, ui, size, out);
        if betas && switch_row(ui, size, icon::FLASK, "Beta updates", app.saved.beta_updates) {
            out.push(Action::BetaUpdates(!app.saved.beta_updates));
        }
        if app.beta_choice() {
            let (row, _) = ui.allocate_exact_size(size, Sense::hover());
            let middle = row.center().y;
            let stay = text_button(ui, pos2(row.right() - 14.0, middle), Id::new("beta-stay"), "Stay on this build");
            let leave = text_button(ui, pos2(row.right() - 154.0, middle), Id::new("beta-leave"), "Go back to stable");
            if stay.clicked() {
                out.push(Action::StayOnBeta);
            }
            if leave.clicked() {
                out.push(Action::LeaveBeta);
            }
            let text = "This is a beta build. Stay on it, or go back now?";
            label(
                ui,
                pos2(row.left() + 46.0, middle),
                Align2::LEFT_CENTER,
                text,
                medium(13.5),
                MUTED,
                row.width() - 340.0,
            );
        }
    });
    let text = if app.beta_choice() {
        "Staying waits for the next stable release. Going back installs the latest stable now, after backing up your data.".to_owned()
    } else if app.saved.auto_update && app.saved.plugins.hotspot_saver {
        "Data Saver is on, so new versions wait for your click before they download.".to_owned()
    } else if app.saved.auto_update {
        "New versions download quietly and open the next time you start Drift.".to_owned()
    } else {
        "Drift only looks for new versions when it starts, and downloads them when you ask.".to_owned()
    };
    footnote(ui, card, &text);
}

fn slider_row(ui: &mut Ui, size: Vec2, symbol: &str, text: &str, value: f32, enabled: bool) -> Option<f32> {
    let fraction = (value - OVERLAY_OPACITY_MIN) / (1.0 - OVERLAY_OPACITY_MIN);
    let percent = format!("{}%", (value * 100.0).round());
    amount_row(ui, size, symbol, text, (fraction, &percent), enabled).map(|fraction| egui::lerp(OVERLAY_OPACITY_MIN..=1.0, fraction))
}

fn amount_row(ui: &mut Ui, size: Vec2, symbol: &str, text: &str, (fraction, shown): (f32, &str), enabled: bool) -> Option<f32> {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let middle = rect.center().y;
    ui.painter()
        .text(pos2(rect.left() + 22.0, middle), Align2::CENTER_CENTER, symbol, glyph(17.0), MUTED);
    let track = Rect::from_center_size(pos2(rect.right() - 27.0 - SLIDER_WIDTH / 2.0, middle), vec2(SLIDER_WIDTH, 4.0));
    let name_width = track.left() - rect.left() - 100.0;
    label(
        ui,
        pos2(rect.left() + 46.0, middle),
        Align2::LEFT_CENTER,
        text,
        medium(13.5),
        theme().text,
        name_width,
    );
    let reach = pos2(track.left() + track.width() * fraction, middle);
    ui.painter().rect_filled(track, 2.0, veil(0.16));
    ui.painter()
        .rect_filled(Rect::from_min_max(track.min, pos2(reach.x, track.bottom())), 2.0, theme().accent);
    ui.painter().circle_filled(reach, 7.0, theme().text);
    label(
        ui,
        pos2(track.left() - 14.0, middle),
        Align2::RIGHT_CENTER,
        shown,
        sans(12.5),
        MUTED,
        80.0,
    );
    if !enabled {
        return None;
    }
    let grab = ui.interact(track.expand2(vec2(10.0, 12.0)), Id::new(("slider", text)), Sense::click_and_drag());
    describe(&grab, text);
    focus_ring(ui, &grab, track.expand2(vec2(10.0, 10.0)), 12.0);
    let steps = arrow_steps(ui, &grab);
    if steps != 0 {
        return Some((fraction + steps as f32 * SLIDER_NUDGE).clamp(0.0, 1.0));
    }
    let pointer = grab.interact_pointer_pos().filter(|_| grab.dragged() || grab.clicked())?;
    Some(((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0))
}

fn overlay_unavailable() -> Option<&'static str> {
    let forced_x11 = std::env::var("WINIT_UNIX_BACKEND").is_ok_and(|backend| backend == "x11");
    let on_wayland = cfg!(all(unix, not(target_os = "macos"))) && std::env::var_os("WAYLAND_DISPLAY").is_some() && !forced_x11;
    (on_wayland && !hotkeys::layer_overlay())
        .then_some("This desktop does not let apps stay on top of other windows on Wayland, so the overlay is not available here")
}

fn mini_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let height = 2.0 * CARD_PAD + 3.0 * SETTING_ROW;
    let shown = app.saved.overlay;
    let card = section(ui, "Mini-player", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        let (symbol, text) = if guard::stopped(Part::Mini) && shown {
            (icon::WARNING, "Stopped after a problem. Turn it off and on to try again")
        } else {
            (icon::PICTURE_IN_PICTURE, "Show the mini-player over your other windows")
        };
        if switch_row(ui, size, symbol, text, shown) {
            out.push(Action::OverlayEnabled(!shown));
        }
        let on = ui.ctx().animate_bool_with_time(Id::new("mini-on"), shown, 0.16);
        ui.multiply_opacity(egui::lerp(0.4..=1.0, on));
        let opacity = usable_opacity(app.saved.overlay_opacity);
        if let Some(opacity) = slider_row(ui, size, icon::CIRCLE_HALF, "Opacity", opacity, shown) {
            out.push(Action::OverlayOpacity(opacity));
        }
        if switch_row(ui, size, icon::CHART_BAR, "Bars that move with the music", app.saved.mini_bars) {
            out.push(Action::MiniBars(!app.saved.mini_bars));
        }
    });
    let reset_at = pos2(card.right() - 10.0, card.top() - 15.0);
    if app.saved.mini_spot.is_some() && text_button(ui, reset_at, Id::new("mini-reset"), "Reset position").clicked() {
        out.push(Action::OverlayResetPosition);
    }
    let text = "Drag it anywhere. Point at it for more buttons, or click the cover to open Drift.";
    footnote(ui, card, text);
}

fn overlay_section(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    if let Some(reason) = overlay_unavailable() {
        notice_section(ui, "Overlay", icon::PICTURE_IN_PICTURE, reason);
        return;
    }
    let height = 2.0 * CARD_PAD + 4.0 * SETTING_ROW;
    let card = section(ui, "Overlay", height, |ui| {
        let size = vec2(ui.available_width(), SETTING_ROW);
        if switch_row(ui, size, icon::PICTURE_IN_PICTURE, "Enable overlay", app.saved.overlay) {
            out.push(Action::OverlayEnabled(!app.saved.overlay));
        }
        let on = ui.ctx().animate_bool_with_time(Id::new("overlay-on"), app.saved.overlay, 0.16);
        ui.multiply_opacity(egui::lerp(0.4..=1.0, on));
        if let Some(opacity) = slider_row(
            ui,
            size,
            icon::CIRCLE_HALF,
            "Opacity",
            usable_opacity(app.saved.overlay_opacity),
            app.saved.overlay,
        ) {
            out.push(Action::OverlayOpacity(opacity));
        }
        if switch_row(ui, size, icon::PLAY_CIRCLE, "Show playback controls", app.saved.overlay_controls) {
            out.push(Action::OverlayControls(!app.saved.overlay_controls));
        }
        if switch_row(ui, size, icon::LIST_BULLETS, "Show next up", app.saved.overlay_next_up) {
            out.push(Action::OverlayNextUp(!app.saved.overlay_next_up));
        }
    });
    let reset_at = pos2(card.right() - 10.0, card.top() - 15.0);
    if app.saved.overlay_position.is_some() && text_button(ui, reset_at, Id::new("overlay-reset"), "Reset position").clicked() {
        out.push(Action::OverlayResetPosition);
    }
    let text = "Opens with the Show / hide overlay hotkey, which needs global hotkeys on. Drag it to move it.";
    footnote(ui, card, text);
}

fn library_card(ui: &Ui, app: &App, item: &Item, cell: Rect, id: Id, out: &mut Vec<Action>) {
    let art = Rect::from_min_size(cell.min, Vec2::splat(cell.width()));
    let radius = if item.is_artist { art.width() / 2.0 } else { ART_RADIUS };
    let pinned = app.saved.sidebar.shows_in_sidebar(&item.browse_id);
    let pin_rect = Rect::from_center_size(pos2(art.right() - 22.0, art.top() + 22.0), Vec2::splat(32.0));
    let response = ui.interact(cell, id, Sense::click());
    let pin_hover = ui.rect_contains_pointer(pin_rect);
    let hover = ui.ctx().animate_bool_with_time(
        id,
        response.hovered() || response.has_focus() || response.context_menu_opened() || pin_hover,
        0.14,
    );

    artwork(ui, &app.art, &item.thumb, art, radius);
    if hover > 0.0 {
        ui.painter().rect_filled(art, radius, shade(0.24 * hover));
    }
    if response.has_focus() {
        ui.painter()
            .rect_stroke(art, radius, Stroke::new(1.5, theme().text), StrokeKind::Inside);
    }

    let badge_alpha = if pinned { 1.0 } else { hover };
    let mut pin_clicked = false;
    if badge_alpha > 0.01 {
        let pin_resp = ui.interact(pin_rect, id.with("pin"), Sense::click());
        let p_hover = hover_of(ui, &pin_resp);
        let bg = if pinned {
            theme().accent.lerp_to_gamma(Color32::WHITE, 0.12 * p_hover)
        } else {
            shade(0.68).lerp_to_gamma(theme().floating, 0.25 * p_hover)
        };
        ui.painter().circle_filled(pin_rect.center(), 15.0, bg.gamma_multiply(badge_alpha));
        let (font, ink, hint) = if pinned {
            (solid(14.0), theme().on_accent, "Remove from sidebar")
        } else {
            (glyph(14.0), theme().text, "Add to sidebar")
        };
        ui.painter().text(
            pin_rect.center(),
            Align2::CENTER_CENTER,
            icon::PUSH_PIN,
            font,
            ink.gamma_multiply(badge_alpha),
        );
        describe(&pin_resp, hint);
        if pin_resp.on_hover_text(hint).clicked() {
            pin_clicked = true;
            out.push(Action::ToggleSidebarPin(item.clone()));
        }
    }

    label(
        ui,
        pos2(cell.left(), art.bottom() + 20.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        theme().text,
        cell.width(),
    );
    let kind_text = if item.is_artist {
        "Artist"
    } else if item.subtitle.is_empty() {
        ItemKind::of(item).label()
    } else {
        item.subtitle.as_str()
    };
    let tags = app.saved.sidebar.tags_of(&item.browse_id);
    let sub_line = if tags.is_empty() {
        kind_text.to_owned()
    } else {
        let joined: Vec<String> = tags.iter().take(2).map(|tag| format!("#{tag}")).collect();
        format!("{kind_text} · {}", joined.join(" "))
    };
    label(
        ui,
        pos2(cell.left(), art.bottom() + 40.0),
        Align2::LEFT_CENTER,
        &sub_line,
        sans(12.5),
        MUTED,
        cell.width(),
    );
    describe(&response, &item.title);
    if response.clicked() && !pin_clicked {
        out.push(Action::Go(Route::Browse(item.browse_id.clone())));
    }
    response.context_menu(|ui| sidebar_item_menu(ui, app, item, None, out));
}

fn library_row(ui: &mut Ui, app: &App, item: &Item, id: Id, out: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let pin_slot = Rect::from_center_size(pos2(rect.right() - 22.0, rect.center().y), Vec2::splat(32.0));
    let tag_slot = Rect::from_center_size(pos2(rect.right() - 58.0, rect.center().y), Vec2::splat(32.0));
    let buttons_hot = ui.rect_contains_pointer(pin_slot) || ui.rect_contains_pointer(tag_slot);
    let hover = ui.ctx().animate_bool_with_time(
        id,
        response.hovered() || response.has_focus() || response.context_menu_opened() || buttons_hot,
        HOVER_TIME,
    );
    ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.055 * hover));
    let art = Rect::from_min_size(pos2(rect.left() + 10.0, rect.center().y - 20.0), Vec2::splat(40.0));
    artwork(ui, &app.art, &item.thumb, art, if item.is_artist { 20.0 } else { 5.0 });

    let mut right_bound = tag_slot.left() - 10.0;
    let tags = app.saved.sidebar.tags_of(&item.browse_id);
    for tag in tags.iter().rev().take(3) {
        let text = format!("#{tag}");
        let galley = fit(ui, &text, sans(11.5), MUTED, 100.0, 1);
        let pill_w = galley.size().x + 14.0;
        if right_bound - pill_w < art.right() + 180.0 {
            break;
        }
        let pill_rect = Rect::from_min_size(pos2(right_bound - pill_w, rect.center().y - 11.0), vec2(pill_w, 22.0));
        ui.painter().rect_filled(pill_rect, 11.0, veil(0.07));
        centered_galley(ui, pill_rect, galley, MUTED);
        right_bound = pill_rect.left() - 6.0;
    }
    if let Some(folder_id) = app.saved.sidebar.folder_of(&item.browse_id)
        && let Some(folder) = app.saved.sidebar.folder(folder_id)
    {
        let tint = folder_color(folder.color);
        let galley = fit(ui, &folder.name, medium(11.5), tint, 110.0, 1);
        let pill_w = galley.size().x + 26.0;
        if right_bound - pill_w >= art.right() + 140.0 {
            let pill_rect = Rect::from_min_size(pos2(right_bound - pill_w, rect.center().y - 11.0), vec2(pill_w, 22.0));
            ui.painter().rect_filled(pill_rect, 11.0, tint.gamma_multiply(0.14));
            ui.painter().text(
                pos2(pill_rect.left() + 11.0, pill_rect.center().y),
                Align2::CENTER_CENTER,
                icon::FOLDER_SIMPLE,
                solid(11.0),
                tint,
            );
            ui.painter().galley(
                pos2(pill_rect.left() + 20.0, pill_rect.center().y - galley.size().y / 2.0),
                galley,
                tint,
            );
            right_bound = pill_rect.left() - 8.0;
        }
    }

    let left = art.right() + 14.0;
    let width = (right_bound - left).max(60.0);
    label(
        ui,
        pos2(left, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(14.0),
        theme().text,
        width,
    );
    let kind = ItemKind::of(item).label();
    let sub = if item.subtitle.is_empty() || item.subtitle.eq_ignore_ascii_case(kind) {
        kind.to_owned()
    } else {
        format!("{kind} · {}", item.subtitle)
    };
    label(
        ui,
        pos2(left, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        &sub,
        sans(12.5),
        MUTED,
        width,
    );

    let mut action_clicked = false;
    if hover > 0.05 || !tags.is_empty() {
        let tag_alpha = if tags.is_empty() { hover } else { 0.65 + 0.35 * hover };
        let tag_tone = if tags.is_empty() { MUTED } else { theme().text }.gamma_multiply(tag_alpha);
        if icon_button(ui, tag_slot, id.with("tag"), icon::TAG, glyph(15.0), tag_tone, "Edit tags").clicked() {
            action_clicked = true;
            out.push(Action::OpenTagEditor(item.clone()));
        }
    }
    let pinned = app.saved.sidebar.shows_in_sidebar(&item.browse_id);
    if pinned || hover > 0.05 {
        let (font, tone, hint) = if pinned {
            (solid(16.0), theme().accent, "Remove from sidebar")
        } else {
            (glyph(16.0), MUTED.gamma_multiply(hover), "Add to sidebar")
        };
        if icon_button(ui, pin_slot, id.with("pin"), icon::PUSH_PIN, font, tone, hint).clicked() {
            action_clicked = true;
            out.push(Action::ToggleSidebarPin(item.clone()));
        }
    }

    describe(&response, &item.title);
    if response.clicked() && !action_clicked {
        out.push(Action::Go(Route::Browse(item.browse_id.clone())));
    }
    response.context_menu(|ui| sidebar_item_menu(ui, app, item, None, out));
}

fn library_items_view(ui: &mut Ui, app: &App, items: &[&Item], salt: &str, out: &mut Vec<Action>) {
    match app.saved.sidebar.library_view {
        LibraryView::Grid => {
            let (cols, card_w) = columns(ui.available_width(), CARD_MIN, CARD_GAP);
            grid(
                ui,
                items.len(),
                cols,
                vec2(card_w, card_w + CARD_TEXT),
                vec2(CARD_GAP, 26.0),
                |ui, index, cell| {
                    library_card(
                        ui,
                        app,
                        items[index],
                        cell,
                        Id::new(("lib-card", salt, index, &items[index].browse_id)),
                        out,
                    );
                },
            );
        }
        LibraryView::List => {
            for (index, item) in items.iter().copied().enumerate() {
                library_row(ui, app, item, Id::new(("lib-row", salt, index, &item.browse_id)), out);
            }
        }
    }
}

fn library_section_header(ui: &mut Ui, title: &str, count: usize, action_text: Option<&str>, id: Id) -> bool {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let title_galley = fit(ui, title, display(28.0), theme().text, row.width() - 120.0, 1);
    let title_width = title_galley.size().x;
    ui.painter().galley(
        pos2(row.left(), row.center().y - title_galley.size().y / 2.0),
        title_galley,
        theme().text,
    );
    label(
        ui,
        pos2(row.left() + title_width + 10.0, row.center().y + 1.0),
        Align2::LEFT_CENTER,
        &count.to_string(),
        sans(14.0),
        FAINT,
        48.0,
    );
    action_text.is_some_and(|text| text_button(ui, row.right_center(), id, text).clicked())
}

fn quick_tile(ui: &Ui, rect: Rect, id: Id, symbol: &str, tint: Color32, title: &str, subtitle: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(rect, 10.0, veil(0.05 + 0.04 * hover));
    ui.painter()
        .rect_stroke(rect, 10.0, Stroke::new(1.0, veil(0.06 + 0.06 * hover)), StrokeKind::Inside);
    let badge = Rect::from_min_size(pos2(rect.left() + 12.0, rect.center().y - 20.0), Vec2::splat(40.0));
    ui.painter().rect_filled(badge, 8.0, tint.gamma_multiply(0.16));
    ui.painter().text(badge.center(), Align2::CENTER_CENTER, symbol, solid(19.0), tint);
    let (left, width) = (badge.right() + 12.0, (rect.right() - badge.right() - 22.0).max(40.0));
    label(
        ui,
        pos2(left, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        title,
        medium(14.0),
        theme().text,
        width,
    );
    label(
        ui,
        pos2(left, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        subtitle,
        sans(12.5),
        MUTED,
        width,
    );
    describe(&response, title);
    response
}

fn library_page(app: &mut App, ui: &mut Ui, out: &mut Vec<Action>) {
    let catalog = app.catalog();
    let filter = app.library_filter.clone();
    let active_tag = app.library_tag.clone();
    let mut playlists: Vec<&Item> = Vec::new();
    let mut albums: Vec<&Item> = Vec::new();
    let mut artists: Vec<&Item> = Vec::new();
    for item in catalog.iter() {
        if !app.saved.sidebar.matches_item(item, &filter, None, active_tag.as_deref()) {
            continue;
        }
        match ItemKind::of(item) {
            ItemKind::Playlist => playlists.push(item),
            ItemKind::Album => albums.push(item),
            ItemKind::Artist => artists.push(item),
        }
    }
    app.saved.sidebar.sort_items(&mut playlists);
    app.saved.sidebar.sort_items(&mut albums);
    app.saved.sidebar.sort_items(&mut artists);

    let total_playlists = catalog.iter().filter(|item| ItemKind::of(item) == ItemKind::Playlist).count();
    let total_albums = catalog.iter().filter(|item| ItemKind::of(item) == ItemKind::Album).count();
    let total_artists = catalog.iter().filter(|item| ItemKind::of(item) == ItemKind::Artist).count();

    ui.add_space(6.0);
    let stats = format!(
        "{total_playlists} playlists · {total_albums} albums · {total_artists} artists · {} liked",
        app.saved.liked.len()
    );
    let title_galley = fit(ui, "Library", display(56.0), theme().text, 240.0, 1);
    let stats_galley = fit(ui, &stats, sans(13.5), MUTED, (ui.available_width() - 320.0).max(120.0), 1);
    let head_height = title_galley.size().y + HEADING_GAP + stats_galley.size().y;
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), head_height), Sense::hover());
    let stats_top = head.top() + title_galley.size().y + HEADING_GAP;
    ui.painter().galley(head.left_top(), title_galley, theme().text);
    ui.painter().galley(pos2(head.left(), stats_top), stats_galley, MUTED);

    let mut right = head.right();
    let toggle_rect = Rect::from_min_size(pos2(right - 72.0, head.center().y - 18.0), vec2(72.0, 36.0));
    ui.painter().rect_filled(toggle_rect, 18.0, veil(0.06));
    let views = [
        (LibraryView::Grid, icon::SQUARES_FOUR, "Grid view", toggle_rect.left() + 18.0),
        (LibraryView::List, icon::LIST_BULLETS, "List view", toggle_rect.right() - 18.0),
    ];
    for (view, symbol, hint, cx_pos) in views {
        let active = app.saved.sidebar.library_view == view;
        let slot = Rect::from_center_size(pos2(cx_pos, toggle_rect.center().y), Vec2::splat(30.0));
        if active {
            ui.painter().circle_filled(slot.center(), 14.0, veil(0.14));
        }
        let tone = if active { theme().text } else { MUTED };
        if icon_button(ui, slot, Id::new(("lib-view", hint)), symbol, glyph(16.0), tone, hint).clicked() {
            out.push(Action::LibraryView(view));
        }
    }
    right = toggle_rect.left() - 10.0;

    let sort_label = app.saved.sidebar.library_sort.label();
    let sort_galley = fit(ui, sort_label, medium(13.0), theme().text, 140.0, 1);
    let sort_w = sort_galley.size().x + 42.0;
    let sort_rect = Rect::from_min_size(pos2(right - sort_w, head.center().y - 18.0), vec2(sort_w, 36.0));
    let sort_btn = ui.interact(sort_rect, Id::new("lib-sort"), Sense::click());
    let sort_hover = hover_of(ui, &sort_btn);
    ui.painter().rect_filled(sort_rect, 18.0, veil(0.06 + 0.05 * sort_hover));
    ui.painter().text(
        pos2(sort_rect.left() + 18.0, sort_rect.center().y),
        Align2::CENTER_CENTER,
        icon::ARROWS_DOWN_UP,
        glyph(14.0),
        MUTED.lerp_to_gamma(theme().text, sort_hover),
    );
    ui.painter().galley(
        pos2(sort_rect.left() + 30.0, sort_rect.center().y - sort_galley.size().y / 2.0),
        sort_galley,
        theme().text,
    );
    describe(&sort_btn, "Sort library");
    egui::Popup::menu(&sort_btn).gap(4.0).align(egui::RectAlign::BOTTOM_END).show(|ui| {
        ui.set_width(MENU_WIDTH);
        for option in LibrarySort::EVERY {
            let active = app.saved.sidebar.library_sort == option;
            if menu_row(
                ui,
                if active { icon::CHECK } else { "" },
                glyph(15.0),
                theme().accent,
                option.label(),
            )
            .clicked()
            {
                out.push(Action::LibrarySort(option));
                ui.close();
            }
        }
    });
    right = sort_rect.left() - 10.0;

    let folder_galley = fit(ui, "New folder", medium(13.0), theme().text, 110.0, 1);
    let folder_w = folder_galley.size().x + 42.0;
    let folder_rect = Rect::from_min_size(pos2(right - folder_w, head.center().y - 18.0), vec2(folder_w, 36.0));
    let folder_btn = ui.interact(folder_rect, Id::new("lib-new-folder"), Sense::click());
    let folder_hover = hover_of(ui, &folder_btn);
    ui.painter().rect_filled(folder_rect, 18.0, veil(0.08 + 0.05 * folder_hover));
    ui.painter().text(
        pos2(folder_rect.left() + 18.0, folder_rect.center().y),
        Align2::CENTER_CENTER,
        icon::FOLDER_SIMPLE_PLUS,
        glyph(15.0),
        theme().accent,
    );
    ui.painter().galley(
        pos2(folder_rect.left() + 30.0, folder_rect.center().y - folder_galley.size().y / 2.0),
        folder_galley,
        theme().text,
    );
    describe(&folder_btn, "New folder");
    if folder_btn.clicked() {
        out.push(Action::OpenFolderEditor(None));
    }

    ui.add_space(16.0);
    let (tabs_row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let mut tx = tabs_row.left() - LIBRARY_TAB_PADDING;
    let captions: Vec<(LibraryTab, String)> = LibraryTab::EVERY
        .into_iter()
        .map(|kind| {
            let badge = match kind {
                LibraryTab::All => None,
                LibraryTab::Playlists => Some(total_playlists),
                LibraryTab::Albums => Some(total_albums),
                LibraryTab::Artists => Some(total_artists),
                LibraryTab::Liked => Some(app.saved.liked.len()),
                LibraryTab::Folders => Some(app.saved.sidebar.folders.len()),
            };
            let caption = match badge {
                Some(n) if n > 0 => format!("{}  {n}", kind.label()),
                _ => kind.label().to_owned(),
            };
            (kind, caption)
        })
        .collect();
    let galleys: Vec<_> = captions
        .iter()
        .map(|(_, caption)| fit(ui, caption, medium(13.5), theme().text, 170.0, 1))
        .collect();
    let tabs_width: f32 = galleys.iter().map(|galley| galley.size().x + 2.0 * LIBRARY_TAB_PADDING + 6.0).sum();
    let wanted_filter_w = 210.0_f32.min((tabs_row.width() * 0.28).max(140.0));
    let filter_beside = tabs_row.width() - tabs_width - 14.0 >= wanted_filter_w.min(160.0);
    let field = if filter_beside {
        let filter_w = wanted_filter_w.min(tabs_row.width() - tabs_width - 14.0);
        Rect::from_min_size(pos2(tabs_row.right() - filter_w, tabs_row.center().y - 17.0), vec2(filter_w, 34.0))
    } else {
        ui.add_space(8.0);
        let (filter_row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        Rect::from_min_size(
            pos2(filter_row.left(), filter_row.center().y - 17.0),
            vec2(260.0_f32.min(filter_row.width()), 34.0),
        )
    };
    for ((kind, caption), galley) in captions.iter().zip(galleys) {
        let kind = *kind;
        let active = app.library_tab == kind;
        let pill_w = galley.size().x + 2.0 * LIBRARY_TAB_PADDING;
        let rect = Rect::from_min_size(pos2(tx, tabs_row.center().y - 16.0), vec2(pill_w, 32.0));
        let response = ui.interact(rect, Id::new(("lib-tab", kind)), Sense::click());
        let hover = hover_of(ui, &response);
        let fill = if active {
            theme().accent.gamma_multiply(0.18)
        } else {
            veil(0.06 * hover)
        };
        let ink = if active {
            theme().accent
        } else {
            MUTED.lerp_to_gamma(theme().text, hover)
        };
        ui.painter().rect_filled(rect, 16.0, fill);
        centered_galley(ui, rect, galley, ink);
        describe(&response, caption);
        if response.clicked() {
            out.push(Action::LibraryTab(kind));
        }
        tx += pill_w + 6.0;
    }

    let bg = ui.painter().add(Shape::Noop);
    ui.painter().text(
        pos2(field.left() + 16.0, field.center().y),
        Align2::CENTER_CENTER,
        icon::MAGNIFYING_GLASS,
        glyph(14.0),
        FAINT,
    );
    let input = Rect::from_min_max(pos2(field.left() + 32.0, field.top()), pos2(field.right() - 28.0, field.bottom()));
    let filter_resp = ui
        .scope_builder(
            UiBuilder::new().max_rect(input).layout(egui::Layout::left_to_right(Align::Center)),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.library_filter)
                        .id(Id::new("library-filter"))
                        .frame(false)
                        .margin(Margin::ZERO)
                        .desired_width(input.width())
                        .font(sans(13.5))
                        .text_color(theme().text)
                        .hint_text(RichText::new("Filter library...").color(FAINT)),
                )
            },
        )
        .inner;
    let focus = ui
        .ctx()
        .animate_bool_with_time(Id::new("library-filter-focus"), filter_resp.has_focus(), 0.12);
    ui.painter().set(
        bg,
        RectShape::new(
            field,
            17.0,
            veil(0.06 + 0.02 * focus),
            Stroke::new(1.0, veil(0.08 + 0.32 * focus)),
            StrokeKind::Inside,
        ),
    );
    if !app.library_filter.is_empty() {
        let clear = Rect::from_center_size(pos2(field.right() - 14.0, field.center().y), Vec2::splat(24.0));
        if icon_button(
            ui,
            clear,
            Id::new("library-filter-clear"),
            icon::X,
            glyph(12.0),
            MUTED,
            "Clear filter",
        )
        .clicked()
        {
            app.library_filter.clear();
        }
    }

    let all_tags = app.saved.sidebar.all_tags();
    if !all_tags.is_empty() && app.library_tab != LibraryTab::Liked {
        ui.add_space(10.0);
        let mut chips: Vec<(String, bool, Action, String)> = vec![(
            "All tags".to_owned(),
            app.library_tag.is_none(),
            Action::LibraryTag(None),
            "all".to_owned(),
        )];
        for tag in &all_tags {
            let selected = app.library_tag.as_deref().is_some_and(|current| current.eq_ignore_ascii_case(tag));
            let next = if selected { None } else { Some(tag.clone()) };
            chips.push((format!("#{tag}"), selected, Action::LibraryTag(next), tag.clone()));
        }
        let galleys: Vec<_> = chips
            .iter()
            .map(|(text, ..)| fit(ui, text, medium(12.0), theme().text, 140.0, 1))
            .collect();
        let bar_width = ui.available_width();
        let (mut x, mut line) = (0.0_f32, 0_usize);
        let mut places = Vec::with_capacity(chips.len());
        for galley in &galleys {
            let w = galley.size().x + 20.0;
            if x > 0.0 && x + w > bar_width {
                x = 0.0;
                line += 1;
            }
            places.push((x, line, w));
            x += w + 6.0;
        }
        let (tag_bar, _) = ui.allocate_exact_size(vec2(bar_width, 30.0 * (line + 1) as f32 - 2.0), Sense::hover());
        for (((text, selected, action, key), galley), (x, line, w)) in chips.into_iter().zip(galleys).zip(places) {
            let rect = Rect::from_min_size(pos2(tag_bar.left() + x, tag_bar.top() + 30.0 * line as f32 + 2.0), vec2(w, 24.0));
            let resp = ui.interact(rect, Id::new(("lib-tag-chip", key)), Sense::click());
            let hover = hover_of(ui, &resp);
            let fill = if selected {
                theme().accent.gamma_multiply(0.2)
            } else {
                veil(0.05 + 0.04 * hover)
            };
            let ink = if selected {
                theme().accent
            } else {
                MUTED.lerp_to_gamma(theme().text, hover)
            };
            ui.painter().rect_filled(rect, 12.0, fill);
            centered_galley(ui, rect, galley, ink);
            describe(&resp, &text);
            if resp.clicked() {
                out.push(action);
            }
        }
    }

    ui.add_space(16.0);
    match app.library_tab {
        LibraryTab::All => {
            let shortcut_count = 2 + app.saved.sidebar.folders.len();
            let (cols, tile_w) = columns(ui.available_width(), 220.0, 14.0);
            grid(ui, shortcut_count, cols, vec2(tile_w, 64.0), vec2(14.0, 12.0), |ui, index, cell| {
                if index == 0 {
                    let sub = format!("{} songs", app.saved.liked.len());
                    if quick_tile(
                        ui,
                        cell,
                        Id::new("lib-quick-liked"),
                        icon::HEART,
                        theme().accent,
                        "Liked songs",
                        &sub,
                    )
                    .clicked()
                    {
                        out.push(Action::Go(Route::Liked));
                    }
                } else if index == 1 {
                    let sub = format!("{} tracks", app.saved.recent.len());
                    if quick_tile(
                        ui,
                        cell,
                        Id::new("lib-quick-recent"),
                        icon::CLOCK_COUNTER_CLOCKWISE,
                        MUTED,
                        "Recently played",
                        &sub,
                    )
                    .clicked()
                    {
                        out.push(Action::Go(Route::Recent));
                    }
                } else if let Some(folder) = app.saved.sidebar.folders.get(index - 2) {
                    let sub = if folder.items.len() == 1 {
                        "1 item".to_owned()
                    } else {
                        format!("{} items", folder.items.len())
                    };
                    let resp = quick_tile(
                        ui,
                        cell,
                        Id::new(("lib-quick-folder", &folder.id)),
                        icon::FOLDER_SIMPLE,
                        folder_color(folder.color),
                        &folder.name,
                        &sub,
                    );
                    if resp.clicked() {
                        out.push(Action::LibraryFolder(Some(folder.id.clone())));
                    }
                    resp.context_menu(|ui| folder_menu(ui, folder, None, out));
                }
            });

            if playlists.is_empty() && albums.is_empty() && artists.is_empty() {
                ui.add_space(32.0);
                if filter.trim().is_empty() && active_tag.is_none() {
                    let hint = if app.saved.account.is_some() {
                        "Bookmark any playlist, album, or artist to save it here, then pin your favorites to the sidebar."
                    } else {
                        "Sign in to sync your YouTube Music library, or bookmark albums, playlists, and artists locally."
                    };
                    message(ui, icon::BOOKS, "No saved collections yet", hint);
                } else {
                    message(
                        ui,
                        icon::MAGNIFYING_GLASS,
                        "Nothing matches this filter",
                        "Try another keyword or clear active tags.",
                    );
                }
                return;
            }

            let sections = [
                ("Playlists", &playlists, LibraryTab::Playlists, "playlists"),
                ("Albums", &albums, LibraryTab::Albums, "albums"),
                ("Artists", &artists, LibraryTab::Artists, "artists"),
            ];
            for (title, items, target_tab, salt) in sections {
                if items.is_empty() {
                    continue;
                }
                ui.add_space(28.0);
                let show_more = (items.len() > 12).then_some("See all");
                if library_section_header(ui, title, items.len(), show_more, Id::new(("lib-more", salt))) {
                    out.push(Action::LibraryTab(target_tab));
                }
                ui.add_space(10.0);
                let preview = &items[..items.len().min(12)];
                library_items_view(ui, app, preview, salt, out);
            }
        }
        LibraryTab::Playlists => {
            if playlists.is_empty() {
                message(
                    ui,
                    icon::PLAYLIST,
                    "No playlists here",
                    "Save playlists or adjust your filters to see them.",
                );
            } else {
                library_items_view(ui, app, &playlists, "tab-playlists", out);
            }
        }
        LibraryTab::Albums => {
            if albums.is_empty() {
                message(
                    ui,
                    icon::VINYL_RECORD,
                    "No albums here",
                    "Save albums or adjust your filters to see them.",
                );
            } else {
                library_items_view(ui, app, &albums, "tab-albums", out);
            }
        }
        LibraryTab::Artists => {
            if artists.is_empty() {
                message(
                    ui,
                    icon::MICROPHONE_STAGE,
                    "No artists here",
                    "Save artists or adjust your filters to see them.",
                );
            } else {
                library_items_view(ui, app, &artists, "tab-artists", out);
            }
        }
        LibraryTab::Liked => {
            let q = filter.trim().to_ascii_lowercase();
            let songs: Vec<Item> = app
                .saved
                .liked
                .iter()
                .filter(|song| {
                    q.is_empty() || song.title.to_ascii_lowercase().contains(&q) || song.subtitle.to_ascii_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            if songs.is_empty() {
                let (title, hint) = if app.saved.liked.is_empty() {
                    ("No liked songs yet", "Tap the heart on any track to keep it here.")
                } else {
                    ("No matching liked songs", "Try another search word.")
                };
                message(ui, icon::HEART, title, hint);
            } else {
                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                if pill(ui, bar.min, Id::new("lib-liked-play"), icon::PLAY, "Play", true).clicked() {
                    out.push(Action::Play(songs.clone(), 0));
                }
                label(
                    ui,
                    pos2(bar.left() + 124.0, bar.center().y),
                    Align2::LEFT_CENTER,
                    &format!("{} songs", songs.len()),
                    sans(13.5),
                    MUTED,
                    160.0,
                );
                ui.add_space(12.0);
                let mut cx = Cx {
                    art: &app.art,
                    covers: &app.saved.covers,
                    playing: app.now_playing().map_or("", |item| item.video_id.as_str()),
                    paused: app.player.paused(),
                    liked: &app.saved.liked,
                    disliked: &app.saved.disliked,
                    single: false,
                    loading_sections: Vec::new(),
                    offline: None,
                    aside: None,
                    out,
                };
                track_rows(ui, 0..songs.len(), |ui, index| track_row(ui, &mut cx, &songs, index, None));
            }
        }
        LibraryTab::Folders => {
            if let Some(folder_id) = app.library_folder.clone()
                && let Some(folder) = app.saved.sidebar.folder(&folder_id).cloned()
            {
                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                let back_rect = Rect::from_min_size(pos2(bar.left(), bar.center().y - 16.0), vec2(118.0, 32.0));
                let back = ui.interact(back_rect, Id::new("folder-back"), Sense::click());
                let back_hover = hover_of(ui, &back);
                ui.painter().rect_filled(back_rect, 16.0, veil(0.06 * back_hover));
                ui.painter().text(
                    pos2(back_rect.left() + 14.0, back_rect.center().y),
                    Align2::CENTER_CENTER,
                    icon::CARET_LEFT,
                    glyph(14.0),
                    MUTED.lerp_to_gamma(theme().text, back_hover),
                );
                label(
                    ui,
                    pos2(back_rect.left() + 26.0, back_rect.center().y),
                    Align2::LEFT_CENTER,
                    "All folders",
                    medium(13.0),
                    MUTED.lerp_to_gamma(theme().text, back_hover),
                    88.0,
                );
                describe(&back, "All folders");
                if back.clicked() {
                    out.push(Action::LibraryFolder(None));
                }

                ui.add_space(8.0);
                let (fhead, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
                let tint = folder_color(folder.color);
                let badge = Rect::from_min_size(pos2(fhead.left(), fhead.center().y - 24.0), Vec2::splat(48.0));
                ui.painter().rect_filled(badge, 10.0, tint.gamma_multiply(0.16));
                ui.painter()
                    .text(badge.center(), Align2::CENTER_CENTER, icon::FOLDER_OPEN, solid(24.0), tint);
                label(
                    ui,
                    pos2(badge.right() + 16.0, fhead.center().y - 9.0),
                    Align2::LEFT_CENTER,
                    &folder.name,
                    bold(22.0),
                    theme().text,
                    (fhead.width() - 320.0).max(120.0),
                );
                label(
                    ui,
                    pos2(badge.right() + 16.0, fhead.center().y + 12.0),
                    Align2::LEFT_CENTER,
                    &format!("{} items in this folder", folder.items.len()),
                    sans(13.0),
                    MUTED,
                    240.0,
                );

                let del_slot = Rect::from_center_size(pos2(fhead.right() - 18.0, fhead.center().y), Vec2::splat(34.0));
                if icon_button(
                    ui,
                    del_slot,
                    Id::new("folder-del"),
                    icon::TRASH,
                    glyph(16.0),
                    MUTED,
                    "Delete folder",
                )
                .clicked()
                {
                    out.push(Action::DeleteFolder(folder.id.clone()));
                }
                let edit_slot = Rect::from_center_size(pos2(del_slot.left() - 22.0, fhead.center().y), Vec2::splat(34.0));
                if icon_button(
                    ui,
                    edit_slot,
                    Id::new("folder-edit"),
                    icon::PENCIL_SIMPLE,
                    glyph(16.0),
                    MUTED,
                    "Rename / color",
                )
                .clicked()
                {
                    out.push(Action::OpenFolderEditor(Some(folder.id.clone())));
                }
                let add_rect = Rect::from_min_size(pos2(edit_slot.left() - 122.0, fhead.center().y - 17.0), vec2(110.0, 34.0));
                let add_btn = ui.interact(add_rect, Id::new("folder-add-item"), Sense::click());
                let add_hover = hover_of(ui, &add_btn);
                ui.painter()
                    .rect_filled(add_rect, 17.0, theme().accent.gamma_multiply(0.16 + 0.08 * add_hover));
                ui.painter().text(
                    pos2(add_rect.left() + 18.0, add_rect.center().y),
                    Align2::CENTER_CENTER,
                    icon::PLUS,
                    glyph(14.0),
                    theme().accent,
                );
                label(
                    ui,
                    pos2(add_rect.left() + 30.0, add_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Add item",
                    medium(13.0),
                    theme().accent,
                    72.0,
                );
                describe(&add_btn, "Add item to folder");
                egui::Popup::menu(&add_btn).gap(4.0).align(egui::RectAlign::BOTTOM_END).show(|ui| {
                    ui.set_width(MENU_WIDTH);
                    let available: Vec<&Item> = catalog
                        .iter()
                        .filter(|item| !folder.items.iter().any(|id| id == &item.browse_id))
                        .collect();
                    if available.is_empty() {
                        Frame::new().inner_margin(Margin::same(10)).show(ui, |ui| {
                            paragraph(ui, "Every library item is already in this folder.", sans(12.5), FAINT, 2);
                        });
                        return;
                    }
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for candidate in available {
                            let symbol = match ItemKind::of(candidate) {
                                ItemKind::Playlist => icon::PLAYLIST,
                                ItemKind::Album => icon::VINYL_RECORD,
                                ItemKind::Artist => icon::MICROPHONE_STAGE,
                            };
                            if menu_row(ui, symbol, glyph(15.0), MUTED, &candidate.title).clicked() {
                                out.push(Action::AddToFolder(folder.id.clone(), candidate.clone()));
                                ui.close();
                            }
                        }
                    });
                });

                ui.add_space(18.0);
                let mut folder_items: Vec<&Item> = folder
                    .items
                    .iter()
                    .filter_map(|id| app.saved.sidebar.resolve(id, &catalog))
                    .filter(|item| app.saved.sidebar.matches_item(item, &filter, None, active_tag.as_deref()))
                    .collect();
                app.saved.sidebar.sort_items(&mut folder_items);
                if folder_items.is_empty() {
                    message(
                        ui,
                        icon::FOLDER_SIMPLE,
                        "This folder is empty",
                        "Drag items onto it in the sidebar or click Add item above.",
                    );
                } else {
                    library_items_view(ui, app, &folder_items, &folder.id, out);
                }
                return;
            }

            if app.saved.sidebar.folders.is_empty() {
                message(
                    ui,
                    icon::FOLDER_SIMPLE_PLUS,
                    "No folders yet",
                    "Group playlists, albums, and artists into folders to keep your sidebar organized.",
                );
            } else {
                let folders = app.saved.sidebar.folders.clone();
                let (cols, tile_w) = columns(ui.available_width(), 240.0, 16.0);
                grid(
                    ui,
                    folders.len() + 1,
                    cols,
                    vec2(tile_w, 76.0),
                    vec2(16.0, 14.0),
                    |ui, index, cell| {
                        if let Some(folder) = folders.get(index) {
                            let sub = if folder.items.len() == 1 {
                                "1 item".to_owned()
                            } else {
                                format!("{} items", folder.items.len())
                            };
                            let resp = quick_tile(
                                ui,
                                cell,
                                Id::new(("lib-folder-card", &folder.id)),
                                icon::FOLDER_SIMPLE,
                                folder_color(folder.color),
                                &folder.name,
                                &sub,
                            );
                            if resp.clicked() {
                                out.push(Action::LibraryFolder(Some(folder.id.clone())));
                            }
                            resp.context_menu(|ui| folder_menu(ui, folder, None, out));
                        } else if quick_tile(
                            ui,
                            cell,
                            Id::new("lib-folder-create-tile"),
                            icon::FOLDER_SIMPLE_PLUS,
                            theme().accent,
                            "New folder",
                            "Create a sidebar group",
                        )
                        .clicked()
                        {
                            out.push(Action::OpenFolderEditor(None));
                        }
                    },
                );
            }
        }
    }
}

fn folder_dialog(app: &mut App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(editor) = &mut app.folder_editor else { return };
    let frame = Frame::new()
        .fill(rgb(0x15161A))
        .stroke(Stroke::new(1.0, veil(0.08)))
        .corner_radius(18)
        .inner_margin(Margin::same(28));
    let title = if editor.id.is_some() { "Edit folder" } else { "New folder" };
    let modal = egui::Modal::new(Id::new("folder-dialog"))
        .frame(frame)
        .backdrop_color(shade(0.6))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
            ui.painter()
                .text(head.left_center(), Align2::LEFT_CENTER, title, bold(20.0), theme().text);
            let close_slot = Rect::from_center_size(pos2(head.right() - 14.0, head.center().y), Vec2::splat(30.0));
            let closed = icon_button(ui, close_slot, Id::new("folder-close"), icon::X, glyph(15.0), MUTED, "Close").clicked();
            ui.add_space(16.0);

            let (field_rect, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
            let bg = ui.painter().add(Shape::Noop);
            let input_rect = field_rect.shrink2(vec2(14.0, 0.0));
            let response = ui
                .scope_builder(
                    UiBuilder::new()
                        .max_rect(input_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut editor.name)
                                .id(Id::new("folder-name-input"))
                                .frame(false)
                                .margin(Margin::ZERO)
                                .desired_width(input_rect.width())
                                .font(sans(14.0))
                                .text_color(theme().text)
                                .hint_text(RichText::new("Folder name (e.g. Chill, Workout)").color(FAINT)),
                        )
                    },
                )
                .inner;
            if std::mem::take(&mut editor.focus) {
                response.request_focus();
            }
            let focus = ui
                .ctx()
                .animate_bool_with_time(Id::new("folder-input-focus"), response.has_focus(), 0.12);
            ui.painter().set(
                bg,
                RectShape::new(
                    field_rect,
                    10.0,
                    veil(0.06),
                    Stroke::new(1.0, veil(0.08 + 0.35 * focus)),
                    StrokeKind::Inside,
                ),
            );
            let submitted = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));

            ui.add_space(16.0);
            eyebrow(ui, "Color", 0.0);
            if let Some(color) = color_swatches(ui, width, editor.color, Id::new("folder-dialog-color")) {
                editor.color = color;
            }
            ui.add_space(20.0);
            let (actions, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
            let save = pill(ui, actions.min, Id::new("folder-save"), icon::CHECK, "Save", true);
            let cancel = pill(
                ui,
                pos2(save.rect.right() + 10.0, actions.top()),
                Id::new("folder-cancel"),
                icon::X,
                "Cancel",
                false,
            );
            (closed || cancel.clicked(), save.clicked() || submitted)
        });
    let (closed, saved) = modal.inner;
    if saved {
        out.push(Action::SaveFolder {
            id: editor.id.clone(),
            name: editor.name.clone(),
            color: editor.color,
        });
    } else if closed || modal.should_close() {
        out.push(Action::CloseFolderEditor);
    }
}

fn tag_dialog(app: &mut App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(editor) = &mut app.tag_editor else { return };
    let browse_id = editor.item.browse_id.clone();
    let title = editor.item.title.clone();
    let current_tags = app.saved.sidebar.tags_of(&browse_id).to_vec();
    let suggestions: Vec<String> = app
        .saved
        .sidebar
        .all_tags()
        .into_iter()
        .filter(|tag| !current_tags.iter().any(|existing| existing.eq_ignore_ascii_case(tag)))
        .collect();

    let frame = Frame::new()
        .fill(rgb(0x15161A))
        .stroke(Stroke::new(1.0, veil(0.08)))
        .corner_radius(18)
        .inner_margin(Margin::same(28));
    let modal = egui::Modal::new(Id::new("tag-dialog"))
        .frame(frame)
        .backdrop_color(shade(0.6))
        .show(ctx, |ui| {
            ui.set_width(380.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
            ui.painter()
                .text(head.left_center(), Align2::LEFT_CENTER, "Tags", bold(20.0), theme().text);
            let close_slot = Rect::from_center_size(pos2(head.right() - 14.0, head.center().y), Vec2::splat(30.0));
            let closed = icon_button(ui, close_slot, Id::new("tag-close"), icon::X, glyph(15.0), MUTED, "Close").clicked();
            paragraph(ui, &title, sans(13.5), MUTED, 1);
            ui.add_space(14.0);

            let (row, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
            let field = Rect::from_min_max(row.min, pos2(row.right() - 78.0, row.bottom()));
            let bg = ui.painter().add(Shape::Noop);
            let input_rect = field.shrink2(vec2(12.0, 0.0));
            let response = ui
                .scope_builder(
                    UiBuilder::new()
                        .max_rect(input_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut editor.draft)
                                .id(Id::new("tag-input"))
                                .frame(false)
                                .margin(Margin::ZERO)
                                .desired_width(input_rect.width())
                                .font(sans(13.5))
                                .text_color(theme().text)
                                .hint_text(RichText::new("Add a tag (e.g. focus, chill)").color(FAINT)),
                        )
                    },
                )
                .inner;
            if std::mem::take(&mut editor.focus) {
                response.request_focus();
            }
            let focus = ui
                .ctx()
                .animate_bool_with_time(Id::new("tag-input-focus"), response.has_focus(), 0.12);
            ui.painter().set(
                bg,
                RectShape::new(
                    field,
                    10.0,
                    veil(0.06),
                    Stroke::new(1.0, veil(0.08 + 0.35 * focus)),
                    StrokeKind::Inside,
                ),
            );
            let add_rect = Rect::from_min_max(pos2(field.right() + 8.0, row.top()), row.max);
            let add_btn = ui.interact(add_rect, Id::new("tag-add-btn"), Sense::click());
            let add_hover = hover_of(ui, &add_btn);
            ui.painter()
                .rect_filled(add_rect, 10.0, theme().accent.lerp_to_gamma(Color32::WHITE, 0.12 * add_hover));
            label(
                ui,
                add_rect.center(),
                Align2::CENTER_CENTER,
                "Add",
                bold(13.0),
                theme().on_accent,
                add_rect.width(),
            );
            describe(&add_btn, "Add tag");
            let enter = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let has_draft = !editor.draft.trim().is_empty();
            if enter && !has_draft {
                response.request_focus();
            }
            if (add_btn.clicked() || enter) && has_draft {
                out.push(Action::AddTag(browse_id.clone(), editor.draft.clone()));
            }

            if !current_tags.is_empty() {
                ui.add_space(16.0);
                eyebrow(ui, "Applied tags", 0.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for tag in &current_tags {
                        let text = format!("#{tag}  ×");
                        let galley = fit(ui, &text, medium(12.5), theme().accent, 160.0, 1);
                        let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 20.0, 28.0), Sense::click());
                        let hover = hover_of(ui, &resp);
                        ui.painter()
                            .rect_filled(rect, 14.0, theme().accent.gamma_multiply(0.16 + 0.08 * hover));
                        centered_galley(ui, rect, galley, theme().accent);
                        describe(&resp, &format!("Remove tag {tag}"));
                        if resp.clicked() {
                            out.push(Action::RemoveTag(browse_id.clone(), tag.clone()));
                        }
                    }
                });
            }

            if !suggestions.is_empty() {
                ui.add_space(14.0);
                eyebrow(ui, "Quick add", 0.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for tag in suggestions.iter().take(12) {
                        let text = format!("+ #{tag}");
                        let galley = fit(ui, &text, sans(12.0), MUTED, 150.0, 1);
                        let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 18.0, 26.0), Sense::click());
                        let hover = hover_of(ui, &resp);
                        ui.painter().rect_filled(rect, 13.0, veil(0.06 + 0.05 * hover));
                        centered_galley(ui, rect, galley, MUTED.lerp_to_gamma(theme().text, hover));
                        describe(&resp, &format!("Add tag {tag}"));
                        if resp.clicked() {
                            out.push(Action::AddTag(browse_id.clone(), tag.clone()));
                        }
                    }
                });
            }
            closed
        });
    if modal.inner || modal.should_close() {
        out.push(Action::CloseTagEditor);
    }
}

struct Plug<'a> {
    title: &'a str,
    symbol: &'a str,
    text: &'a str,
    part: Option<Part>,
    rows: usize,
    always_open: bool,
}

impl Plug<'_> {
    fn show(self, ui: &mut Ui, on: &mut bool, more: impl FnOnce(&mut Ui, Vec2)) {
        let stopped = *on && self.part.is_some_and(guard::stopped);
        let (symbol, text) = if stopped {
            (icon::WARNING, "Stopped after a problem. Turn it off and on to try again")
        } else {
            (self.symbol, self.text)
        };
        *on ^= plug_row(ui, symbol, self.title, text, *on);
        let open = self.always_open || *on;
        drawer(ui, self.title, open, self.rows as f32 * SETTING_ROW, |ui| {
            more(ui, vec2(ui.available_width(), SETTING_ROW));
        });
    }
}

fn plug_row(ui: &mut Ui, symbol: &str, title: &str, text: &str, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), PLUG_ROW), Sense::click());
    let first = rect.top() <= ui.max_rect().top() + 1.0;
    if !first {
        let line = rect.left() + 46.0..=rect.right() - 14.0;
        ui.painter().hline(line, rect.top(), Stroke::new(1.0_f32, veil(0.05)));
    }
    let hover = hover_of(ui, &response);
    ui.painter()
        .rect_filled(rect.shrink2(vec2(0.0, 2.0)), ROW_RADIUS, veil(0.045 * hover));
    focus_ring(ui, &response, rect.shrink2(vec2(0.0, 2.0)), ROW_RADIUS);
    let lit = ui.ctx().animate_bool_with_time(response.id.with("switch"), on, HOVER_TIME);
    let tone = MUTED.lerp_to_gamma(theme().accent, lit);
    let middle = rect.center().y;
    ui.painter()
        .text(pos2(rect.left() + 22.0, middle), Align2::CENTER_CENTER, symbol, glyph(18.0), tone);
    let width = rect.width() - 46.0 - 66.0;
    let left = rect.left() + 46.0;
    label(
        ui,
        pos2(left, middle - 9.0),
        Align2::LEFT_CENTER,
        title,
        medium(14.0),
        theme().text,
        width,
    );
    label(ui, pos2(left, middle + 10.0), Align2::LEFT_CENTER, text, sans(12.5), MUTED, width);
    switch(ui, pos2(rect.right() - 27.0, middle), lit);
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, title));
    response.clicked()
}

fn switch(ui: &Ui, middle: Pos2, lit: f32) {
    let track = Rect::from_center_size(middle, vec2(30.0, 18.0));
    ui.painter().rect_filled(track, 9.0, veil(0.16).lerp_to_gamma(theme().accent, lit));
    let knob = pos2(egui::lerp(track.left() + 9.0..=track.right() - 9.0, lit), track.center().y);
    ui.painter()
        .circle_filled(knob, 6.0, theme().text.lerp_to_gamma(theme().on_accent, lit));
}

fn drawer(ui: &mut Ui, name: &str, open: bool, height: f32, more: impl FnOnce(&mut Ui)) {
    if height <= 0.0 {
        return;
    }
    let along = ui.ctx().animate_bool_with_time(Id::new(("drawer", name)), open, DRAWER_TIME);
    if along <= 0.0 {
        return;
    }
    let eased = 1.0 - (1.0 - along).powi(3);
    let whole = height + DRAWER_FOOT;
    let (slot, _) = ui.allocate_exact_size(vec2(ui.available_width(), whole * eased), Sense::hover());
    let inside = Rect::from_min_size(pos2(slot.left(), slot.bottom() - whole), vec2(slot.width(), height));
    let mut inner = ui.new_child(UiBuilder::new().id_salt(("drawer", name)).max_rect(inside));
    inner.set_clip_rect(slot.intersect(ui.clip_rect()));
    inner.set_opacity(eased);
    more(&mut inner);
}

fn group(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    let full = ui.available_width();
    let width = full.min(SETTINGS_WIDTH);
    let inset = (full - width) / 2.0;
    eyebrow(ui, title, inset + 4.0);
    let paper = ui.painter().add(Shape::Noop);
    let corner = pos2(ui.cursor().left() + inset, ui.cursor().top());
    let room = Rect::from_min_size(corner + Vec2::splat(CARD_PAD), vec2(width - 2.0 * CARD_PAD, f32::INFINITY));
    let mut inner = ui.new_child(UiBuilder::new().id_salt(title).max_rect(room));
    body(&mut inner);
    let bottom = inner.min_rect().bottom() + CARD_PAD;
    let card = Rect::from_min_max(corner, pos2(corner.x + width, bottom));
    ui.painter().set(paper, RectShape::filled(card, CARD_RADIUS, veil(0.05)));
    ui.allocate_rect(
        Rect::from_min_max(ui.cursor().min, pos2(ui.cursor().left() + full, bottom)),
        Sense::hover(),
    );
    ui.add_space(SECTION_GAP);
}

fn level_row(ui: &mut Ui, size: Vec2, symbol: &str, text: &str, level: &mut f32) {
    let percent = format!("{}%", (*level * 100.0).round());
    if let Some(moved) = amount_row(ui, size, symbol, text, (*level, &percent), true) {
        *level = moved;
    }
}

fn note_row(ui: &mut Ui, size: Vec2, symbol: &str, words: &str) {
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let middle = row.center().y;
    ui.painter()
        .text(pos2(row.left() + 22.0, middle), Align2::CENTER_CENTER, symbol, glyph(17.0), MUTED);
    let at = pos2(row.left() + 46.0, middle);
    label(ui, at, Align2::LEFT_CENTER, words, medium(13.5), theme().text, row.width() - 60.0);
}

fn short(name: &str) -> String {
    match name.char_indices().nth(NETWORK_NAME_SHOWN) {
        Some((end, _)) => format!("{}…", name[..end].trim_end()),
        None => name.to_owned(),
    }
}

fn hotspot_row<'a>(ui: &mut Ui, size: Vec2, network: Option<&'a Network>, plugins: &Plugins, flipped: &mut Option<&'a str>) {
    let Some(network) = network else {
        note_row(ui, size, icon::DEVICE_MOBILE, "Not connected to a network");
        return;
    };
    let marked = network.marked(&plugins.hotspots);
    if network.metered == Some(true) && !marked {
        let words = format!("Windows says {} is a hotspot", short(&network.name));
        note_row(ui, size, icon::DEVICE_MOBILE, &words);
        return;
    }
    ui.add_enabled_ui(plugins.auto_saver, |ui| {
        let words = format!("This network is a hotspot ({})", short(&network.name));
        if switch_row(ui, size, icon::DEVICE_MOBILE, &words, marked) {
            *flipped = Some(&network.name);
        }
    });
}

fn corner_row(ui: &mut Ui, size: Vec2, corner: &mut u8) -> bool {
    const NAMES: [&str; popup::CORNERS as usize] = ["Top left", "Top right", "Bottom left", "Bottom right"];
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let middle = row.center().y;
    ui.painter().text(
        pos2(row.left() + 22.0, middle),
        Align2::CENTER_CENTER,
        icon::ARROWS_OUT,
        glyph(17.0),
        MUTED,
    );
    let at = pos2(row.left() + 46.0, middle);
    label(ui, at, Align2::LEFT_CENTER, "Corner", medium(13.5), theme().text, 120.0);
    let screen = Rect::from_center_size(pos2(row.right() - 46.0, middle), vec2(54.0, 34.0));
    ui.painter()
        .rect_stroke(screen, 6.0, Stroke::new(1.0_f32, veil(0.22)), StrokeKind::Inside);
    for (index, name) in NAMES.into_iter().enumerate() {
        let side = if index % 2 == 0 { screen.left() } else { screen.center().x };
        let level = if index < 2 { screen.top() } else { screen.center().y };
        let slot = Rect::from_min_size(pos2(side, level), screen.size() / 2.0);
        let response = ui.interact(slot, Id::new(("popup-corner", index)), Sense::click());
        describe(&response, name);
        let hover = hover_of(ui, &response);
        let ink = if usize::from(*corner) == index {
            theme().accent
        } else {
            veil(0.1 + 0.25 * hover)
        };
        ui.painter()
            .rect_filled(Rect::from_center_size(slot.center(), vec2(15.0, 6.0)), 3.0, ink);
        if response.clicked() {
            *corner = index as u8;
        }
    }
    text_button(ui, pos2(screen.left() - 22.0, middle), Id::new("popup-try"), "Try it").clicked()
}

fn hours(ms: u64) -> (String, &'static str) {
    match ms / 60_000 {
        minutes @ 0..60 => (
            minutes.to_string(),
            if minutes == 1 { "minute listened" } else { "minutes listened" },
        ),
        minutes @ 60..600 => (format!("{:.1}", minutes as f32 / 60.0), "hours listened"),
        minutes => ((minutes / 60).to_string(), "hours listened"),
    }
}

fn short_hours(ms: u64) -> String {
    match ms / 60_000 {
        minutes @ 0..60 => format!("{minutes} min"),
        minutes => format!("{} h {:02}", minutes / 60, minutes % 60),
    }
}

fn since_words(from: u64, now: u64) -> String {
    match now.saturating_sub(from) / 86_400 {
        0 => "Since today".to_owned(),
        1 => "Since yesterday".to_owned(),
        days @ 2..60 => format!("The last {days} days"),
        days => format!("The last {} months", days / 30),
    }
}

fn rule(ui: &mut Ui, space: f32) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), space * 2.0), Sense::hover());
    ui.painter().hline(row.x_range(), row.center().y, Stroke::new(1.0_f32, veil(0.08)));
}

fn stats_page(ui: &mut Ui, app: &App, cx: &mut Cx) {
    ui.add_space(8.0);
    let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 76.0), Sense::hover());
    let at = pos2(title.left(), title.bottom() - 12.0);
    label(
        ui,
        at,
        Align2::LEFT_BOTTOM,
        "Your stats",
        display(56.0),
        theme().text,
        title.width() - 90.0,
    );
    let diary = &app.diary;
    if diary.plays() == 0 && diary.listened_ms() < 60_000 {
        let hint = "Play a few songs and your top songs, artists and hours show up here. It all stays on this computer.";
        message(ui, icon::CHART_BAR, "Nothing to count yet", hint);
        ui.add_space(28.0);
        spending(ui, app);
        return;
    }
    let reset_at = pos2(title.right(), title.bottom() - 26.0);
    if text_button(ui, reset_at, Id::new("stats-reset"), "Start again").clicked() {
        cx.out.push(Action::Ask(Some(Question::ResetStats)));
    }
    let (caption, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let since = format!("{}, kept only on this computer", since_words(diary.since(), crate::cache::stamp()));
    label(
        ui,
        caption.left_center(),
        Align2::LEFT_CENTER,
        &since,
        sans(13.5),
        MUTED,
        caption.width(),
    );
    ui.add_space(22.0);

    let (listened, unit) = hours(diary.listened_ms());
    let figures = [
        (listened, unit),
        (diary.plays().to_string(), "plays"),
        (diary.songs().to_string(), "different songs"),
    ];
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
    let column = row.width() / figures.len() as f32;
    for (index, (figure, caption)) in figures.iter().enumerate() {
        let left = row.left() + column * index as f32;
        let tone = if index == 0 { theme().accent } else { theme().text };
        label(
            ui,
            pos2(left, row.top() + 26.0),
            Align2::LEFT_CENTER,
            figure,
            display(46.0),
            tone,
            column - 16.0,
        );
        label(
            ui,
            pos2(left, row.bottom() - 9.0),
            Align2::LEFT_CENTER,
            caption,
            sans(13.0),
            MUTED,
            column - 16.0,
        );
    }
    ui.add_space(26.0);
    fortnight(ui, &diary.last_days(STATS_DAYS));
    rule(ui, 26.0);

    let best = diary.best(STATS_SONGS, STATS_ARTISTS);
    let (songs, times) = (&best.songs, &best.times);
    if !songs.is_empty() {
        eyebrow(ui, "Most played", 0.0);
        ui.add_space(4.0);
        track_rows(ui, 0..songs.len(), |ui, index| {
            let words = if times[index] == 1 {
                "1 play".to_owned()
            } else {
                format!("{} plays", times[index])
            };
            cx.aside = Some(words);
            track_row(ui, cx, songs, index, Some(index + 1));
            cx.aside = None;
        });
        rule(ui, 26.0);
    }
    let artists = &best.artists;
    if !artists.is_empty() {
        eyebrow(ui, "Artists you keep coming back to", 0.0);
        ui.add_space(6.0);
        let most = artists[0].ms.max(1);
        for (index, artist) in artists.iter().enumerate() {
            artist_line(ui, cx.out, index, artist, artist.ms as f32 / most as f32);
        }
        rule(ui, 26.0);
    }
    spending(ui, app);
}

fn fortnight(ui: &mut Ui, days: &[u64]) {
    let most = days.iter().copied().max().unwrap_or(0);
    if most < 60_000 {
        return;
    }
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 104.0), Sense::hover());
    let floor = area.bottom() - 22.0;
    let step = area.width() / days.len() as f32;
    for (index, day) in days.iter().enumerate() {
        let slot = Rect::from_min_max(
            pos2(area.left() + step * index as f32, area.top()),
            pos2(area.left() + step * (index + 1) as f32, floor),
        );
        let response = ui.interact(slot, Id::new(("stats-day", index)), Sense::hover());
        let back = days.len() - 1 - index;
        let name = match back {
            0 => "Today".to_owned(),
            1 => "Yesterday".to_owned(),
            back => format!("{back} days ago"),
        };
        let hover = hover_of(ui, &response);
        let tall = (*day as f32 / most as f32 * (slot.height() - 16.0)).max(2.0);
        let bar = Rect::from_min_max(pos2(slot.left(), floor - tall), pos2(slot.right() - 6.0, floor));
        let ink = if *day == most {
            theme().accent
        } else {
            veil(0.2).lerp_to_gamma(theme().accent, hover * 0.7)
        };
        ui.painter().rect_filled(bar, 3.0, ink);
        if *day == most {
            let at = pos2(bar.center().x, bar.top() - 9.0);
            label(ui, at, Align2::CENTER_CENTER, &short_hours(*day), medium(12.0), theme().text, 90.0);
        }
        response.on_hover_text(format!("{name}: {}", short_hours(*day)));
    }
    let at = pos2(area.left(), area.bottom() - 7.0);
    label(ui, at, Align2::LEFT_CENTER, "Two weeks ago", sans(12.0), FAINT, 120.0);
    let at = pos2(area.right() - 6.0, area.bottom() - 7.0);
    label(ui, at, Align2::RIGHT_CENTER, "Today", sans(12.0), FAINT, 120.0);
}

fn artist_line(ui: &mut Ui, out: &mut Vec<Action>, index: usize, artist: &crate::diary::Artist, share: f32) {
    let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    let opens = !artist.browse_id.is_empty();
    let hover = if opens { hover_of(ui, &response) } else { 0.0 };
    let place = (index + 1).to_string();
    label(
        ui,
        pos2(row.left() + 14.0, row.center().y - 4.0),
        Align2::CENTER_CENTER,
        &place,
        medium(13.0),
        FAINT,
        28.0,
    );
    let left = row.left() + 40.0;
    let tone = theme().text.lerp_to_gamma(theme().accent, hover);
    let name = pos2(left, row.center().y - 4.0);
    label(ui, name, Align2::LEFT_CENTER, &artist.name, medium(15.0), tone, row.width() - 170.0);
    let time = pos2(row.right(), row.center().y - 4.0);
    label(ui, time, Align2::RIGHT_CENTER, &short_hours(artist.ms), sans(13.0), MUTED, 110.0);
    let line = Rect::from_min_size(pos2(left, row.bottom() - 9.0), vec2((row.right() - left) * share, 2.0));
    ui.painter()
        .rect_filled(line, 1.0, veil(0.18).lerp_to_gamma(theme().accent, 0.35 + 0.5 * hover));
    describe(&response, &artist.name);
    if opens && response.clicked() {
        out.push(Action::Go(Route::Browse(artist.browse_id.clone())));
    }
}

fn spending(ui: &mut Ui, app: &App) {
    let used = app.saved.data_used.with(&crate::meter::used());
    let everywhere = used.everywhere();
    if everywhere.used + everywhere.saved() < 1_000_000 {
        return;
    }
    eyebrow(ui, "Data", 0.0);
    ui.add_space(6.0);
    let hotspots = used.on_hotspots();
    if hotspots.used + hotspots.saved() >= 1_000_000 {
        spending_line(ui, "On hotspots", &hotspots);
        ui.add_space(18.0);
    }
    spending_line(ui, "Everywhere", &everywhere);
    ui.add_space(12.0);
    let words = "Used is counted exactly. Saved is an estimate of what streaming the same songs at full quality would have cost.";
    paragraph(ui, words, sans(12.5), FAINT, 2);
}

fn spending_line(ui: &mut Ui, name: &str, spent: &crate::plugins::Spending) {
    use crate::plugins::amount;
    let whole = (spent.used + spent.saved()).max(1) as f32;
    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    label(
        ui,
        head.left_center(),
        Align2::LEFT_CENTER,
        name,
        medium(15.0),
        theme().text,
        head.width() / 2.0,
    );
    let words = match (spent.used, spent.saved()) {
        (used, 0..1_000_000) => format!("{} used", amount(used)),
        (0..1_000_000, saved) => format!("About {} saved", amount(saved)),
        (used, saved) => format!("{} used, about {} saved", amount(used), amount(saved)),
    };
    label(
        ui,
        head.right_center(),
        Align2::RIGHT_CENTER,
        &words,
        medium(13.5),
        theme().text,
        head.width() / 2.0,
    );
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
    let parts = [
        ("Used", spent.used, veil(0.32)),
        ("Pinned", spent.pinned, theme().accent),
        ("Replays", spent.replayed, theme().accent.lerp_to_gamma(theme().text, 0.72)),
        ("Data Saver", spent.shrunk, theme().accent.lerp_to_gamma(theme().base, 0.5)),
    ];
    ui.painter().rect_filled(bar, 6.0, veil(0.06));
    let mut left = bar.left();
    let shown = parts.iter().filter(|(_, bytes, _)| *bytes > 0).count();
    let room = bar.width() - 2.0 * shown.saturating_sub(1) as f32;
    for (_, bytes, ink) in parts.iter().filter(|(_, bytes, _)| *bytes > 0) {
        let wide = (room * *bytes as f32 / whole).max(3.0);
        let piece = Rect::from_min_size(pos2(left, bar.top()), vec2(wide.min(bar.right() - left), bar.height()));
        ui.painter().rect_filled(piece, 3.0, *ink);
        left = piece.right() + 2.0;
    }
    let (legend, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let step = legend.width() / parts.len() as f32;
    for (index, (part, bytes, ink)) in parts.iter().filter(|(_, bytes, _)| *bytes >= 1_000_000).enumerate() {
        let at = pos2(legend.left() + step * index as f32 + 4.0, legend.center().y + 2.0);
        ui.painter().circle_filled(at, 4.0, *ink);
        let words = format!("{part} {}", amount(*bytes));
        label(
            ui,
            at + vec2(11.0, 0.0),
            Align2::LEFT_CENTER,
            &words,
            sans(12.5),
            MUTED,
            step - 18.0,
        );
    }
}

fn equalizer_plug(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let on = app.saved.equalizer.on;
    let device = app.device();
    let tune = app.saved.equalizer.tune(&device);
    let words = if device.is_empty() {
        "Ten bands, kept for each speaker or headphone".to_owned()
    } else {
        format!("Ten bands, kept for {}", short(&device))
    };
    if plug_row(ui, icon::FADERS, "Equalizer", &words, on) {
        out.push(Action::Equalize(!on));
    }
    drawer(ui, "Equalizer", on, SETTING_ROW + EQ_TALL, |ui| {
        preset_row(ui, vec2(ui.available_width(), SETTING_ROW), &tune, on, out);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), EQ_TALL), Sense::hover());
        band_sliders(ui, area.shrink2(vec2(10.0, 6.0)), &tune, out);
    });
}

fn preset_row(ui: &mut Ui, size: Vec2, tune: &Tune, on: bool, out: &mut Vec<Action>) {
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let gap = 6.0;
    let each = (row.width() - 24.0 - gap * (eq::PRESETS.len() as f32 - 1.0)) / eq::PRESETS.len() as f32;
    for (index, name) in eq::PRESETS.into_iter().enumerate() {
        let left = row.left() + 12.0 + (each + gap) * index as f32;
        let chip = Rect::from_min_size(pos2(left, row.center().y - 15.0), vec2(each, 30.0));
        let response = ui.interact(chip, Id::new(("eq-preset", index)), Sense::click());
        let chosen = on && usize::from(tune.preset) == index;
        let lit = ui.ctx().animate_bool_with_time(response.id.with("lit"), chosen, HOVER_TIME);
        let hover = hover_of(ui, &response);
        let fill = veil(0.06 + 0.05 * hover).lerp_to_gamma(theme().accent, lit);
        ui.painter().rect_filled(chip, 8.0, fill);
        focus_ring(ui, &response, chip, 8.0);
        let ink = theme().text.lerp_to_gamma(theme().on_accent, lit);
        label(ui, chip.center(), Align2::CENTER_CENTER, name, medium(12.5), ink, each - 8.0);
        response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, name));
        if response.clicked() {
            out.push(Action::Tune(Tune {
                preset: index as u8,
                ..tune.clone()
            }));
        }
    }
}

fn band_sliders(ui: &mut Ui, area: Rect, tune: &Tune, out: &mut Vec<Action>) {
    let gains = tune.gains();
    let step = area.width() / eq::BANDS as f32;
    let (top, bottom) = (area.top() + 22.0, area.bottom() - 24.0);
    let middle = (top + bottom) / 2.0;
    let reach = (bottom - top) / 2.0;
    let at = |band: usize| area.left() + step * (band as f32 + 0.5);
    ui.painter()
        .hline(area.left() + 8.0..=area.right() - 8.0, middle, Stroke::new(1.0_f32, veil(0.08)));
    let shown: [f32; eq::BANDS] =
        std::array::from_fn(|band| ui.ctx().animate_value_with_time(Id::new(("eq-band", band)), gains[band], 0.16));
    for (band, name) in eq::NAMES.into_iter().enumerate() {
        let slot = Rect::from_min_max(pos2(at(band) - step / 2.0, top - 10.0), pos2(at(band) + step / 2.0, bottom + 10.0));
        let grab = ui.interact(slot, Id::new(("eq-slider", band)), Sense::click_and_drag());
        let hover = ui
            .ctx()
            .animate_bool_with_time(grab.id, grab.hovered() || grab.dragged() || grab.has_focus(), HOVER_TIME);
        let track = Rect::from_min_max(pos2(at(band) - 1.5, top), pos2(at(band) + 1.5, bottom));
        ui.painter().rect_filled(track, 1.5, veil(0.12 + 0.06 * hover));
        let knob = pos2(at(band), middle - shown[band] / eq::RANGE * reach);
        let fill = Rect::from_two_pos(pos2(at(band) - 1.5, middle), pos2(at(band) + 1.5, knob.y));
        ui.painter().rect_filled(fill, 1.5, theme().accent);
        ui.painter().circle_filled(knob, 6.0 + hover, theme().text);
        let words = if gains[band] == 0.0 {
            "0".to_owned()
        } else {
            format!("{:+}", gains[band])
        };
        let ink = FAINT.lerp_to_gamma(theme().text, if gains[band] == 0.0 { hover } else { 0.6 + 0.4 * hover });
        label(
            ui,
            pos2(at(band), area.top() + 4.0),
            Align2::CENTER_CENTER,
            &words,
            medium(11.5),
            ink,
            step,
        );
        label(
            ui,
            pos2(at(band), area.bottom() - 6.0),
            Align2::CENTER_CENTER,
            name,
            sans(11.5),
            MUTED,
            step,
        );
        describe(&grab, &format!("{name} hertz"));
        focus_ring(ui, &grab, slot.shrink2(vec2(6.0, 0.0)), 8.0);
        let nudge = steps_along(ui, &grab, [Key::ArrowUp, Key::ArrowDown]) as f32;
        let wanted = if grab.double_clicked() {
            Some(0.0)
        } else if nudge != 0.0 {
            Some(gains[band] + nudge)
        } else {
            grab.interact_pointer_pos()
                .filter(|_| grab.dragged() || grab.clicked())
                .map(|pointer| (middle - pointer.y) / reach * eq::RANGE)
        };
        if let Some(gain) = wanted {
            let mut next = tune.clone();
            next.set(band, gain);
            if next != *tune {
                out.push(Action::Tune(next));
            }
        }
    }
}

fn plugins_page(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let full = ui.available_width();
    let width = full.min(SETTINGS_WIDTH);
    ui.add_space(8.0);
    let (title, _) = ui.allocate_exact_size(vec2(full, 76.0), Sense::hover());
    let at = pos2(title.left() + (full - width) / 2.0, title.bottom() - 12.0);
    label(ui, at, Align2::LEFT_BOTTOM, "Plugins", display(56.0), theme().text, width - 90.0);

    let now = &app.saved.plugins;
    let reset_at = pos2(at.x + width, title.bottom() - 26.0);
    if *now != now.reset() && text_button(ui, reset_at, Id::new("plugins-reset"), "Reset all").clicked() {
        out.push(Action::ResetPlugins);
    }
    let mut next = now.clone();
    group(ui, "Sound", |ui| {
        equalizer_plug(ui, app, out);
        let auto = Plug {
            title: "Auto sound",
            symbol: icon::MAGIC_WAND,
            text: "Tunes bass, vocals and treble to suit each song",
            part: None,
            rows: 1,
            always_open: false,
        };
        let strength = &mut next.auto_strength;
        auto.show(ui, &mut next.auto_sound, |ui, size| {
            level_row(ui, size, icon::FADERS, "Strength", strength)
        });
        let slowed = Plug {
            title: "Slowed + reverb",
            symbol: icon::WAVES,
            text: "Slower and deeper, with an echo",
            part: None,
            rows: 0,
            always_open: false,
        };
        slowed.show(ui, &mut next.slowed, |_, _| {});
        let nightcore = Plug {
            title: "Nightcore",
            symbol: icon::LIGHTNING,
            text: "Faster and higher, for more energy",
            part: None,
            rows: 1,
            always_open: false,
        };
        let speed = format!("{:.2}x", next.nightcore_speed());
        let level = &mut next.nightcore_level;
        nightcore.show(ui, &mut next.nightcore, |ui, size| {
            if let Some(moved) = amount_row(ui, size, icon::GAUGE, "Speed", (*level, &speed), true) {
                *level = moved;
            }
        });
        if next.slowed && next.nightcore {
            (next.slowed, next.nightcore) = (!now.slowed, !now.nightcore);
        }
        let reverb = Plug {
            title: "Reverb",
            symbol: icon::SPEAKER_HIFI,
            text: "Like hearing it in a bigger room",
            part: None,
            rows: 1,
            always_open: false,
        };
        let amount = &mut next.reverb_amount;
        reverb.show(ui, &mut next.reverb, |ui, size| {
            level_row(ui, size, icon::ARROWS_OUT, "Room size", amount)
        });
        let weather = Plug {
            title: "Rain mixer",
            symbol: icon::CLOUD_RAIN,
            text: "Rain and waves under your music",
            part: None,
            rows: 2,
            always_open: false,
        };
        let (rain, waves) = (&mut next.rain, &mut next.waves);
        weather.show(ui, &mut next.weather, |ui, size| {
            level_row(ui, size, icon::DROP, "Rain", rain);
            level_row(ui, size, icon::BOAT, "Waves", waves);
        });
    });
    group(ui, "Between songs", |ui| {
        let dj = Plug {
            title: "DJ mode",
            symbol: icon::DISC,
            text: "Mixes each song into the next on the beat",
            part: None,
            rows: 1,
            always_open: false,
        };
        let seconds = &mut next.dj_seconds;
        dj.show(ui, &mut next.dj, |ui, size| {
            let steps = DJ_LONGEST - DJ_SHORTEST;
            let shown = format!("{seconds:.0} sec");
            if let Some(fraction) = amount_row(
                ui,
                size,
                icon::TIMER,
                "Mix length",
                ((*seconds - DJ_SHORTEST) / steps, &shown),
                true,
            ) {
                *seconds = (DJ_SHORTEST + fraction * steps).round();
            }
        });
        let crossfade = Plug {
            title: "Crossfade",
            symbol: icon::INTERSECT,
            text: "Blend the end of a song into the next",
            part: None,
            rows: 1,
            always_open: false,
        };
        let seconds = &mut next.crossfade_seconds;
        crossfade.show(ui, &mut next.crossfade, |ui, size| {
            let steps = CROSSFADE_LONGEST - 1.0;
            let shown = format!("{seconds:.0} sec");
            if let Some(fraction) = amount_row(ui, size, icon::TIMER, "Length", ((*seconds - 1.0) / steps, &shown), true) {
                *seconds = (1.0 + fraction * steps).round();
            }
        });
        if next.dj && next.crossfade {
            (next.dj, next.crossfade) = (!now.dj, !now.crossfade);
        }
        let shuffle = Plug {
            title: "Smart shuffle",
            symbol: icon::SHUFFLE,
            text: "Spreads artists out and saves songs you just heard for later",
            part: None,
            rows: 0,
            always_open: false,
        };
        shuffle.show(ui, &mut next.smart_shuffle, |_, _| {});
        let skipped = match app.saved.disliked.len() {
            0 => "Thumbs-down a song and it won't come up again".to_owned(),
            1 => "1 disliked song won't come up again".to_owned(),
            count => format!("{count} disliked songs won't come up again"),
        };
        let dislikes = Plug {
            title: "Skip disliked songs",
            symbol: icon::THUMBS_DOWN,
            text: &skipped,
            part: None,
            rows: 0,
            always_open: false,
        };
        dislikes.show(ui, &mut next.skip_disliked, |_, _| {});
    });
    group(ui, "On your screen", |ui| {
        let lyrics = Plug {
            title: "Floating lyrics",
            symbol: icon::MICROPHONE_STAGE,
            text: match &app.lyrics {
                Some((_, Words::Ready(lyrics))) if now.game_lyrics && !lyrics.synced => {
                    "No timing for this song, so they scroll at a guess"
                }
                Some((_, Words::Missing)) if now.game_lyrics => "This song has no lyrics",
                Some((_, Words::Failed)) if now.game_lyrics => "Couldn't load this song's lyrics",
                _ => "Lyrics that float over your games and apps",
            },
            part: Some(Part::Lyrics),
            rows: 6,
            always_open: false,
        };
        let shown = now.game_lyrics;
        let (look, low, spot) = (&mut next.lyrics_look, &mut next.lyrics_low, &mut next.lyrics_spot);
        let (everywhere, big) = (&mut next.lyrics_everywhere, &mut next.lyrics_size);
        lyrics.show(ui, &mut next.game_lyrics, |ui, size| {
            let options: Vec<Choice> = crate::captions::STYLES
                .iter()
                .enumerate()
                .map(|(index, text)| Choice {
                    text,
                    allowed: true,
                    lit: usize::from(*look) == index,
                })
                .collect();
            if let Some(index) = choice_row(ui, size, icon::MAGIC_WAND, "Style", 62.0, &options, "") {
                *look = index as u8;
            }
            note_row(
                ui,
                size,
                icon::PLAY_CIRCLE,
                if shown { "See it over this window" } else { "Turn it on to see it" },
            );
            let beside = |ui: &Ui| pos2(ui.min_rect().right() - 14.0, ui.min_rect().bottom() - size.y / 2.0);
            if shown && text_button(ui, beside(ui), Id::new("try-lyrics"), "Try it").clicked() {
                out.push(Action::TryLyrics);
            }
            let moving = app.moving_lyrics;
            let words = if moving {
                "Drag the lyrics on your screen. Scroll on them to resize"
            } else {
                "Put them anywhere on your screen"
            };
            note_row(ui, size, icon::DOTS_SIX_VERTICAL, words);
            if shown && text_button(ui, beside(ui), Id::new("move-lyrics"), if moving { "Done" } else { "Move" }).clicked() {
                out.push(Action::MoveLyrics(!moving));
            }
            level_row(ui, size, icon::ARROWS_OUT_SIMPLE, "Size", big);
            *everywhere ^= switch_row(ui, size, icon::APP_WINDOW, "Over every app, not only Roblox", *everywhere);
            if switch_row(ui, size, icon::ARROW_LINE_DOWN, "Near the bottom instead of the top", *low) {
                *low = !*low;
                *spot = None;
            }
        });
        let popup = Plug {
            title: "Song pop-up",
            symbol: icon::APP_WINDOW,
            text: "Shows the new song for a moment over any app",
            part: Some(Part::Popup),
            rows: 1,
            always_open: false,
        };
        let corner = &mut next.popup_corner;
        popup.show(ui, &mut next.song_popup, |ui, size| {
            if corner_row(ui, size, corner) {
                out.push(Action::TryPopup);
            }
        });
        let visualizer = Plug {
            title: "Visualizer",
            symbol: icon::CHART_BAR,
            text: "Bars that move with the music",
            part: None,
            rows: 0,
            always_open: false,
        };
        visualizer.show(ui, &mut next.visualizer, |_, _| {});
        let motion = Plug {
            title: "Moving background",
            symbol: icon::WIND,
            text: "The scene moves while music plays, and rests when you can't see it",
            part: Some(Part::Background),
            rows: 0,
            always_open: false,
        };
        motion.show(ui, &mut next.motion, |_, _| {});
    });
    group(ui, "With games and other apps", |ui| {
        let smart = Plug {
            title: "Smart volume",
            symbol: icon::SPEAKER_LOW,
            text: if now.smart_volume && app.playing() && app.effects.quieted() {
                "Music is turned down now, because something else has sound"
            } else {
                "Turns the music down while a video, game or call has sound"
            },
            part: Some(Part::Volume),
            rows: 1,
            always_open: false,
        };
        let level = &mut next.game_level;
        smart.show(ui, &mut next.smart_volume, |ui, size| {
            level_row(ui, size, icon::SPEAKER_LOW, "Music level", level);
        });
        let game = Plug {
            title: "Game mode",
            symbol: icon::GAME_CONTROLLER,
            text: "No animations while Roblox is in front",
            part: None,
            rows: 0,
            always_open: false,
        };
        game.show(ui, &mut next.game_mode, |_, _| {});
        let abyss = Plug {
            title: "Abyss controls",
            symbol: icon::PUZZLE_PIECE,
            text: "Play, pause and skip from Abyss",
            part: Some(Part::Abyss),
            rows: 0,
            always_open: false,
        };
        abyss.show(ui, &mut next.abyss, |_, _| {});
    });
    group(ui, "Data", |ui| {
        let follows = cfg!(windows) || app.network.is_some();
        let saver = Plug {
            title: "Data Saver",
            symbol: icon::CELL_TOWER,
            text: if now.chosen_by_hand() {
                "Your choice, until you move between hotspot and Wi-Fi"
            } else {
                "Smaller audio and covers, from the next song"
            },
            part: None,
            rows: if follows { 6 } else { 4 },
            always_open: true,
        };
        let used = app.saved.data_used.with(&crate::meter::used());
        let (went_on, spared) = (used.went_on(), used.spared());
        let (saving, network) = (now.hotspot_saver, app.network.as_ref().filter(|network| !network.name.is_empty()));
        let (mut extreme, mut auto, mut marked) = (now.extreme_saver, now.auto_saver, None);
        saver.show(ui, &mut next.hotspot_saver, |ui, size| {
            ui.scope(|ui| {
                if !saving {
                    ui.disable();
                }
                extreme ^= switch_row(ui, size, icon::ARROWS_IN, "Extreme, with noticeably lower sound quality", extreme);
            });
            if follows {
                auto ^= switch_row(ui, size, icon::WIFI_HIGH, "Turn on by itself on a hotspot, and off on Wi-Fi", auto);
                hotspot_row(ui, size, network, now, &mut marked);
            }
            let (row, _) = ui.allocate_exact_size(size, Sense::hover());
            let mid = row.center().y;
            ui.painter()
                .text(pos2(row.left() + 22.0, mid), Align2::CENTER_CENTER, icon::GAUGE, glyph(17.0), MUTED);
            let used = used.describe();
            let at = pos2(row.left() + 46.0, mid);
            label(ui, at, Align2::LEFT_CENTER, &used, medium(13.5), theme().text, row.width() - 140.0);
            if text_button(ui, pos2(row.right() - 10.0, mid), Id::new("data-reset"), "Reset").clicked() {
                out.push(Action::ResetData);
            }
            for (symbol, words) in [(icon::CHART_PIE_SLICE, went_on), (icon::PIGGY_BANK, spared)] {
                note_row(ui, size, symbol, &words);
            }
        });
        (next.extreme_saver, next.auto_saver) = (extreme, auto);
        if let Some(name) = marked {
            next.mark_hotspot(name);
        }
    });
    if next != *now {
        out.push(Action::Plugins(next));
    }
}

fn visualizer(app: &App, ui: &Ui, rect: Rect, strength: f32) {
    if !app.saved.plugins.visualizer || STILL.load(Ordering::Relaxed) {
        return;
    }
    let memory = Id::new("visualizer");
    let mut shown = ui.data(|data| data.get_temp::<[f32; BANDS]>(memory)).unwrap_or([0.0; BANDS]);
    let playing = app.playing() && !app.player.loading();
    let heard = if playing { app.effects.bands() } else { [0.0; BANDS] };
    let elapsed = ui.input(|input| input.stable_dt).min(0.1);
    for (level, target) in shown.iter_mut().zip(heard) {
        let speed = if target > *level { 22.0 } else { 7.0 };
        *level += (target - *level) * (1.0 - (-speed * elapsed).exp());
    }
    let count = ((rect.width() / VISUALIZER_STEP) as usize).max(BANDS);
    let step = rect.width() / count as f32;
    let bar = (step * 0.42).max(2.0);
    for index in 0..count {
        let across = index as f32 / (count - 1) as f32;
        let place = across * (BANDS - 1) as f32;
        let (band, share) = (place as usize, place.fract());
        let level = egui::lerp(shown[band]..=shown[(band + 1).min(BANDS - 1)], share);
        let height = (rect.height() * level * level).max(bar);
        let middle = rect.left() + (index as f32 + 0.5) * step;
        let body = Rect::from_min_max(
            pos2(middle - bar / 2.0, rect.bottom() - height),
            pos2(middle + bar / 2.0, rect.bottom()),
        );
        ui.painter().rect_filled(body, bar / 2.0, tide(across).gamma_multiply(strength));
    }
    let moving = playing || shown.iter().any(|level| *level > 0.01);
    ui.data_mut(|data| data.insert_temp(memory, shown));
    if moving && watched(ui.ctx()) {
        ui.ctx().request_repaint_after(MOTION_FRAME);
    }
}

fn settings(ui: &mut Ui, app: &App, out: &mut Vec<Action>) {
    let full = ui.available_width();
    let width = full.min(SETTINGS_WIDTH);
    ui.add_space(8.0);
    let (title, _) = ui.allocate_exact_size(vec2(full, 76.0), Sense::hover());
    let at = pos2(title.left() + (full - width) / 2.0, title.bottom() - 12.0);
    label(ui, at, Align2::LEFT_BOTTOM, "Settings", display(56.0), theme().text, width);
    style_section(ui, app, out);
    accent_section(ui, app, out);
    audio_section(ui, app, out);
    discord_section(ui, app, out);
    translation_section(ui, app, out);
    hotkey_section(ui, app, out);
    window_section(ui, app, out);
    if cfg!(windows) {
        mini_section(ui, app, out);
    } else {
        overlay_section(ui, app, out);
    }
    storage_section(ui, app, out);
    updates_section(ui, app, out);
}

fn nav_item(ui: &mut Ui, symbol: &str, text: &str, active: bool, trailing: &str) -> Response {
    let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    let rect = nav_plate(slot);
    let hover = hover_of(ui, &response);
    if !active {
        ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.045 * hover));
    }
    let tone = if active {
        theme().text
    } else {
        MUTED.lerp_to_gamma(theme().text, hover)
    };
    let font = if active { solid(19.0) } else { glyph(19.0) };
    ui.painter()
        .text(pos2(rect.left() + 24.0, rect.center().y), Align2::CENTER_CENTER, symbol, font, tone);
    label(
        ui,
        pos2(rect.left() + 48.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        if active { bold(14.0) } else { medium(14.0) },
        tone,
        rect.width() - 96.0,
    );
    label(
        ui,
        pos2(rect.right() - 11.0, rect.center().y),
        Align2::RIGHT_CENTER,
        trailing,
        sans(12.0),
        FAINT.lerp_to_gamma(MUTED, hover),
        40.0,
    );
    focus_ring(ui, &response, rect, ROW_RADIUS);
    describe(&response, text);
    response
}

fn nav_plate(slot: Rect) -> Rect {
    slot.shrink2(vec2(12.0, 2.0))
}

fn mark(ui: &Ui, center: Pos2, radius: f32, shown: f32) {
    if let Some(texture) = bundled(ui.ctx(), "mark", include_bytes!("../assets/mark.png")) {
        let place = Rect::from_center_size(center, Vec2::splat(2.0 * radius));
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        ui.painter().image(texture.id(), place, whole, Color32::WHITE.gamma_multiply(shown));
    }
}

fn folder_color(index: u8) -> Color32 {
    let palette: [Color32; FOLDER_COLORS] = [MUTED, theme().accent, rgb(0xE8B949), rgb(0x4EC286), rgb(0x5A9CF8), rgb(0xB383F5)];
    palette[(index as usize) % palette.len()]
}

fn sidebar_drop_target(
    slots: &[SidebarSlot],
    rects: &[Rect],
    from: usize,
    pointer_y: f32,
) -> (DropTarget, Option<(f32, bool)>, Option<usize>) {
    let dragging_folder = slots[from].is_folder();
    if !dragging_folder {
        for (index, slot) in slots.iter().enumerate() {
            if let SidebarSlot::Folder { folder_id, .. } = slot {
                let rect = rects[index];
                let pad = rect.height() * 0.22;
                if pointer_y >= rect.top() + pad && pointer_y <= rect.bottom() - pad {
                    return (DropTarget::IntoFolder(folder_id.clone()), None, Some(index));
                }
            }
        }
    }
    let gap = rects.iter().position(|rect| pointer_y < rect.center().y).unwrap_or(slots.len());
    let line_y = if gap == 0 {
        rects[0].top()
    } else if gap == slots.len() {
        rects[slots.len() - 1].bottom()
    } else {
        (rects[gap - 1].bottom() + rects[gap].top()) / 2.0
    };
    if !dragging_folder {
        if let Some(SidebarSlot::FolderItem { folder_id, item_index, .. }) = slots.get(gap) {
            return (DropTarget::InFolder(folder_id.clone(), *item_index), Some((line_y, true)), None);
        }
        if gap > 0
            && let SidebarSlot::FolderItem { folder_id, item_index, .. } = &slots[gap - 1]
            && pointer_y <= rects[gap - 1].bottom() - 2.0
        {
            return (DropTarget::InFolder(folder_id.clone(), item_index + 1), Some((line_y, true)), None);
        }
    }
    let next_root = slots[gap..].iter().enumerate().find_map(|(offset, slot)| match slot {
        SidebarSlot::Folder { root_index, .. } | SidebarSlot::RootItem { root_index, .. } => Some((gap + offset, *root_index)),
        SidebarSlot::FolderItem { .. } => None,
    });
    let dest = next_root.map(|(_, root)| root).unwrap_or_else(|| {
        slots[..gap]
            .iter()
            .rev()
            .find_map(|slot| match slot {
                SidebarSlot::Folder { root_index, .. } | SidebarSlot::RootItem { root_index, .. } => Some(*root_index + 1),
                SidebarSlot::FolderItem { .. } => None,
            })
            .unwrap_or(0)
    });
    let root_line_y = if dragging_folder && matches!(slots.get(gap), Some(SidebarSlot::FolderItem { .. })) {
        match next_root {
            Some((slot_idx, _)) => (rects[slot_idx - 1].bottom() + rects[slot_idx].top()) / 2.0,
            None => rects[slots.len() - 1].bottom(),
        }
    } else {
        line_y
    };
    (DropTarget::Root(dest), Some((root_line_y, false)), None)
}

fn panel_toggle_slot(top: f32, right: f32) -> Rect {
    Rect::from_center_size(
        pos2(right - PANEL_TOGGLE_INSET, top + PANEL_TOGGLE_TOP),
        Vec2::splat(PANEL_TOGGLE_SIDE),
    )
}

fn panel_toggle(ui: &Ui, rect: Rect, id: Id, symbol: &str, hint: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(rect, 10.0, veil(0.06 * hover));
    let tone = MUTED.lerp_to_gamma(theme().text, hover);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, symbol, glyph(20.0), tone);
    focus_ring(ui, &response, rect, 10.0);
    describe(&response, hint);
    response.on_hover_text(hint)
}

fn nav_rail_item(ui: &mut Ui, symbol: &str, text: &str, active: bool) -> Response {
    let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    let rect = Rect::from_center_size(slot.center(), Vec2::splat(40.0));
    let hover = hover_of(ui, &response);
    if active {
        ui.painter().add(selection(rect, hover));
    } else {
        ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.06 * hover));
    }
    let tone = if active {
        theme().text
    } else {
        MUTED.lerp_to_gamma(theme().text, hover)
    };
    let font = if active { solid(20.0) } else { glyph(20.0) };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, symbol, font, tone);
    focus_ring(ui, &response, rect, ROW_RADIUS);
    describe(&response, text);
    response.on_hover_text(text)
}

fn sidebar_item_menu(ui: &mut Ui, app: &App, item: &Item, slot: Option<&SidebarSlot>, out: &mut Vec<Action>) {
    ui.set_width(MENU_WIDTH);
    let (head, _) = ui.allocate_exact_size(vec2(MENU_WIDTH, 52.0), Sense::hover());
    let art = Rect::from_min_size(pos2(head.left() + 8.0, head.center().y - 18.0), Vec2::splat(36.0));
    artwork(ui, &app.art, &item.thumb, art, if item.is_artist { 18.0 } else { 5.0 });
    let (left, width) = (art.right() + 10.0, head.right() - art.right() - 18.0);
    label(
        ui,
        pos2(left, head.center().y - 8.0),
        Align2::LEFT_CENTER,
        &item.title,
        medium(13.5),
        theme().text,
        width,
    );
    let kind = ItemKind::of(item).label();
    label(
        ui,
        pos2(left, head.center().y + 9.0),
        Align2::LEFT_CENTER,
        if item.subtitle.is_empty() { kind } else { &item.subtitle },
        sans(12.0),
        MUTED,
        width,
    );
    menu_divider(ui);

    let mut action = None;
    if menu_row(ui, icon::ARROW_UP_RIGHT, glyph(16.0), MUTED, "Open").clicked() {
        action = Some(Action::Go(Route::Browse(item.browse_id.clone())));
    }
    let in_sidebar = app.saved.sidebar.shows_in_sidebar(&item.browse_id);
    let (pin_symbol, pin_tint, pin_text) = if in_sidebar {
        (icon::PUSH_PIN_SLASH, theme().accent, "Remove from sidebar")
    } else {
        (icon::PUSH_PIN, MUTED, "Add to sidebar")
    };
    if menu_row(ui, pin_symbol, glyph(16.0), pin_tint, pin_text).clicked() {
        action = Some(Action::ToggleSidebarPin(item.clone()));
    }
    if let Some(slot) = slot {
        if menu_row(ui, icon::ARROW_UP, glyph(16.0), MUTED, "Move up").clicked() {
            action = Some(Action::SidebarMoveStep(slot.clone(), -1));
        }
        if menu_row(ui, icon::ARROW_DOWN, glyph(16.0), MUTED, "Move down").clicked() {
            action = Some(Action::SidebarMoveStep(slot.clone(), 1));
        }
    }
    let current_folder = app.saved.sidebar.folder_of(&item.browse_id);
    if let Some(folder_id) = current_folder
        && menu_row(ui, icon::FOLDER_SIMPLE_MINUS, glyph(16.0), MUTED, "Remove from folder").clicked()
    {
        action = Some(Action::RemoveFromFolder(folder_id.to_owned(), item.browse_id.clone()));
    }
    if !app.saved.sidebar.folders.is_empty() {
        menu_divider(ui);
        for folder in &app.saved.sidebar.folders {
            let inside = current_folder == Some(folder.id.as_str());
            let symbol = if inside { icon::CHECK } else { icon::FOLDER_SIMPLE };
            let tint = if inside { theme().accent } else { folder_color(folder.color) };
            let text = format!("Folder: {}", folder.name);
            if menu_row(ui, symbol, glyph(16.0), tint, &text).clicked() && !inside {
                action = Some(Action::AddToFolder(folder.id.clone(), item.clone()));
            }
        }
    }
    menu_divider(ui);
    if menu_row(ui, icon::TAG, glyph(16.0), MUTED, "Edit tags").clicked() {
        action = Some(Action::OpenTagEditor(item.clone()));
    }
    if menu_row(ui, icon::SHARE_NETWORK, glyph(16.0), MUTED, "Share").clicked() {
        action = Some(Action::Share(item.clone()));
    }
    let saved_locally = app.saved.pinned.iter().any(|saved| saved.browse_id == item.browse_id);
    if saved_locally && menu_row(ui, icon::BOOKMARK_SIMPLE, solid(16.0), theme().accent, "Remove from library").clicked() {
        action = Some(Action::Pin(item.clone()));
    }
    if let Some(chosen) = action {
        out.push(chosen);
        ui.close();
    }
}

fn color_swatches(ui: &mut Ui, width: f32, active: u8, id: Id) -> Option<u8> {
    let (row, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    let mut picked = None;
    let step = 30.0;
    let start = row.left() + 20.0;
    for index in 0..FOLDER_COLORS {
        let center = pos2(start + index as f32 * step, row.center().y);
        let hit = Rect::from_center_size(center, Vec2::splat(24.0));
        let response = ui.interact(hit, id.with(index), Sense::click());
        let hover = hover_of(ui, &response);
        let swatch = folder_color(index as u8);
        if active as usize == index {
            ui.painter().circle_stroke(center, 10.5, Stroke::new(1.5, theme().text));
        }
        ui.painter().circle_filled(center, 7.0 + 1.0 * hover, swatch);
        point_at(&response);
        if response.clicked() {
            picked = Some(index as u8);
        }
    }
    picked
}

fn folder_menu(ui: &mut Ui, folder: &Folder, slot: Option<&SidebarSlot>, out: &mut Vec<Action>) {
    ui.set_width(MENU_WIDTH);
    let mut action = None;
    let toggle_text = if folder.open { "Collapse folder" } else { "Expand folder" };
    let toggle_icon = if folder.open { icon::CARET_UP } else { icon::CARET_DOWN };
    if menu_row(ui, toggle_icon, glyph(16.0), MUTED, toggle_text).clicked() {
        action = Some(Action::ToggleFolder(folder.id.clone()));
    }
    if menu_row(ui, icon::FOLDER_OPEN, glyph(16.0), folder_color(folder.color), "Open in Library").clicked() {
        out.push(Action::LibraryFolder(Some(folder.id.clone())));
        action = Some(Action::Go(Route::Library));
    }
    if menu_row(ui, icon::PENCIL_SIMPLE, glyph(16.0), MUTED, "Rename / customize").clicked() {
        action = Some(Action::OpenFolderEditor(Some(folder.id.clone())));
    }
    if let Some(slot) = slot {
        if menu_row(ui, icon::ARROW_UP, glyph(16.0), MUTED, "Move up").clicked() {
            action = Some(Action::SidebarMoveStep(slot.clone(), -1));
        }
        if menu_row(ui, icon::ARROW_DOWN, glyph(16.0), MUTED, "Move down").clicked() {
            action = Some(Action::SidebarMoveStep(slot.clone(), 1));
        }
    }
    menu_divider(ui);
    if let Some(color) = color_swatches(ui, MENU_WIDTH, folder.color, Id::new(("folder-color", &folder.id))) {
        action = Some(Action::SetFolderColor(folder.id.clone(), color));
    }
    menu_divider(ui);
    if menu_row(ui, icon::TRASH, glyph(16.0), theme().accent, "Delete folder").clicked() {
        action = Some(Action::DeleteFolder(folder.id.clone()));
    }
    if let Some(chosen) = action {
        out.push(chosen);
        ui.close();
    }
}

struct SidebarRowStyle {
    active: bool,
    compact: bool,
    indented: bool,
    hover: f32,
    folder_tint: Option<Color32>,
    ghost: bool,
}

fn paint_sidebar_row(ui: &Ui, art: &Art, rect: Rect, item: &Item, style: SidebarRowStyle) {
    let shift = if style.indented { 14.0 } else { 0.0 };
    if style.indented
        && let Some(tint) = style.folder_tint
    {
        ui.painter()
            .vline(rect.left() + 10.0, rect.y_range(), Stroke::new(1.5, tint.gamma_multiply(0.35)));
    }
    let body = Rect::from_min_max(pos2(rect.left() + shift, rect.top()), rect.max);
    if !style.ghost {
        if style.active {
            ui.painter().add(selection(body, style.hover));
        } else {
            ui.painter().rect_filled(body, ROW_RADIUS, veil(0.045 * style.hover));
        }
    }
    let art_side = if style.compact { 24.0 } else { 38.0 };
    let frame = Rect::from_min_size(pos2(body.left() + 8.0, body.center().y - art_side / 2.0), Vec2::splat(art_side));
    let radius = if item.is_artist {
        art_side / 2.0
    } else if style.compact {
        4.0
    } else {
        5.0
    };
    artwork(ui, art, &item.thumb, frame, radius);
    let grip_space = if style.hover > 0.05 && !style.ghost { 22.0 } else { 10.0 };
    let (left, width) = (frame.right() + 10.0, (body.right() - frame.right() - 10.0 - grip_space).max(20.0));
    if style.compact {
        label(
            ui,
            pos2(left, body.center().y),
            Align2::LEFT_CENTER,
            &item.title,
            medium(13.0),
            theme().text,
            width,
        );
    } else {
        label(
            ui,
            pos2(left, body.center().y - 8.5),
            Align2::LEFT_CENTER,
            &item.title,
            medium(13.5),
            theme().text,
            width,
        );
        let subtitle = if item.is_artist {
            "Artist"
        } else if item.subtitle.is_empty() {
            ItemKind::of(item).label()
        } else {
            item.subtitle.as_str()
        };
        label(
            ui,
            pos2(left, body.center().y + 8.5),
            Align2::LEFT_CENTER,
            subtitle,
            sans(12.0),
            MUTED,
            width,
        );
    }
    if style.hover > 0.05 && !style.ghost {
        ui.painter().text(
            pos2(body.right() - 12.0, body.center().y),
            Align2::CENTER_CENTER,
            icon::DOTS_SIX_VERTICAL,
            glyph(13.0),
            FAINT.gamma_multiply(style.hover),
        );
    }
}

fn paint_sidebar_folder(ui: &Ui, rect: Rect, folder: &Folder, hover: f32, drop_highlight: bool, ghost: bool) {
    let tint = folder_color(folder.color);
    if !ghost {
        let fill = if drop_highlight {
            theme().accent.gamma_multiply(0.16)
        } else {
            veil(0.05 * hover)
        };
        ui.painter().rect_filled(rect, ROW_RADIUS, fill);
        if drop_highlight {
            ui.painter()
                .rect_stroke(rect, ROW_RADIUS, Stroke::new(1.5, theme().accent), StrokeKind::Inside);
        }
    }
    let caret = if folder.open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::CENTER_CENTER,
        caret,
        glyph(12.0),
        FAINT.lerp_to_gamma(theme().text, hover),
    );
    let icon_glyph = if folder.open { icon::FOLDER_OPEN } else { icon::FOLDER_SIMPLE };
    ui.painter().text(
        pos2(rect.left() + 30.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon_glyph,
        solid(17.0),
        tint,
    );
    let right_space = if drop_highlight { 56.0 } else { 36.0 };
    let (left, width) = (rect.left() + 46.0, (rect.right() - rect.left() - 46.0 - right_space).max(20.0));
    label(
        ui,
        pos2(left, rect.center().y),
        Align2::LEFT_CENTER,
        &folder.name,
        medium(13.5),
        theme().text,
        width,
    );
    if drop_highlight {
        label(
            ui,
            pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "Drop in",
            bold(11.0),
            theme().accent,
            48.0,
        );
    } else if hover > 0.35 && !ghost {
        ui.painter().text(
            pos2(rect.right() - 12.0, rect.center().y),
            Align2::CENTER_CENTER,
            icon::DOTS_SIX_VERTICAL,
            glyph(13.0),
            FAINT.gamma_multiply(hover),
        );
    } else if !folder.items.is_empty() {
        label(
            ui,
            pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            &folder.items.len().to_string(),
            sans(12.0),
            FAINT,
            26.0,
        );
    }
}

fn sidebar_collapsed(app: &App, ui: &mut Ui, area: Rect, catalog: &Catalog, out: &mut Vec<Action>) {
    let (brand, _) = ui.allocate_exact_size(vec2(area.width(), RAIL_BRAND_HEIGHT), Sense::hover());
    mark(ui, pos2(brand.center().x, brand.top() + PANEL_TOGGLE_TOP), 15.0, 1.0);
    if nav_rail_item(ui, icon::SIDEBAR_SIMPLE, &format!("Expand sidebar ({})", shortcut_text("B")), false).clicked() {
        out.push(Action::SidebarCollapsed(false));
    }
    ui.add_space(RAIL_GROUP_GAP);

    let mut links = vec![(icon::HOUSE, "Home", Route::Home), (icon::BOOKS, "Library", Route::Library)];
    if app.saved.sidebar.show_liked {
        links.push((icon::HEART, "Liked songs", Route::Liked));
    }
    if app.saved.sidebar.show_recent {
        links.push((icon::CLOCK_COUNTER_CLOCKWISE, "Recently played", Route::Recent));
    }
    links.push((icon::CHART_BAR, "Your stats", Route::Stats));
    links.push((icon::PUZZLE_PIECE, "Plugins", Route::Plugins));
    for (symbol, text, route) in links {
        if nav_rail_item(ui, symbol, text, *app.route() == route).clicked() {
            out.push(Action::Go(route));
        }
    }

    let (sep, _) = ui.allocate_exact_size(vec2(area.width(), 14.0), Sense::hover());
    ui.painter().hline(
        (sep.left() + 18.0)..=(sep.right() - 18.0),
        sep.center().y,
        Stroke::new(1.0, veil(0.08)),
    );

    let foot_height = 96.0;
    let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - foot_height), area.max);
    ui.painter().hline(foot.x_range(), foot.top(), Stroke::new(1.0, veil(0.06)));
    let avatar_slot = Rect::from_center_size(pos2(foot.center().x, foot.top() + 26.0), Vec2::splat(36.0));
    match &app.saved.account {
        Some(account) => {
            let response = ui.interact(avatar_slot, Id::new("rail-account"), Sense::click());
            artwork(
                ui,
                &app.art,
                &account.photo,
                Rect::from_center_size(avatar_slot.center(), Vec2::splat(30.0)),
                15.0,
            );
            describe(&response, &account.name);
            let response = response.on_hover_text(&account.name);
            egui::Popup::menu(&response).gap(4.0).align(egui::RectAlign::TOP_START).show(|ui| {
                ui.set_width(MENU_WIDTH);
                if app.accounts.len() > 1 {
                    for channel in &app.accounts {
                        let chosen = channel.page == account.page;
                        let symbol = if chosen { icon::CHECK } else { "" };
                        let row = menu_row(ui, symbol, glyph(15.0), theme().accent, &channel.name);
                        row.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, &channel.name));
                        if row.clicked() && !chosen {
                            out.push(Action::SwitchAccount(channel.clone()));
                            ui.close();
                        }
                    }
                    menu_divider(ui);
                }
                if menu_row(ui, icon::SIGN_OUT, glyph(16.0), MUTED, "Sign out").clicked() {
                    out.push(Action::Ask(Some(Question::SignOut)));
                    ui.close();
                }
            });
        }
        None => {
            if icon_button(
                ui,
                avatar_slot,
                Id::new("rail-sign-in"),
                icon::USER_CIRCLE,
                glyph(24.0),
                MUTED,
                "Sign in",
            )
            .clicked()
            {
                out.push(Action::OpenSignIn);
            }
        }
    }
    let settings_slot = Rect::from_center_size(pos2(foot.center().x, foot.bottom() - 26.0), Vec2::splat(36.0));
    let settings_tone = if *app.route() == Route::Settings { theme().accent } else { MUTED };
    if icon_button(
        ui,
        settings_slot,
        Id::new("rail-settings"),
        icon::GEAR_SIX,
        glyph(18.0),
        settings_tone,
        "Settings",
    )
    .clicked()
    {
        out.push(Action::Go(Route::Settings));
    }

    let lift = if app.update.is_some() { 42.0 } else { 0.0 };
    if let Some(version) = &app.update {
        let slot = Rect::from_center_size(pos2(area.center().x, foot.top() - 21.0), Vec2::splat(34.0));
        if icon_button(
            ui,
            slot,
            Id::new("rail-update"),
            icon::ARROW_CIRCLE_UP,
            solid(20.0),
            theme().accent,
            &if app.staged.is_some() {
                "Restart to update".to_owned()
            } else {
                format!("Update to {version}")
            },
        )
        .clicked()
        {
            out.push(Action::GetUpdate);
        }
    }

    let slots = app.saved.sidebar.visible_slots(catalog, "", None);
    let height = (foot.top() - lift - ui.cursor().top()).max(0.0);
    egui::ScrollArea::vertical()
        .id_salt("sidebar-rail")
        .max_height(height)
        .auto_shrink(false)
        .show(ui, |ui| {
            for slot in &slots {
                match slot {
                    SidebarSlot::Folder { folder_id, .. } => {
                        let Some(folder) = app.saved.sidebar.folder(folder_id) else {
                            continue;
                        };
                        let (row, response) = ui.allocate_exact_size(vec2(area.width(), 46.0), Sense::click());
                        let box_rect = Rect::from_center_size(row.center(), Vec2::splat(38.0));
                        let hover = hover_of(ui, &response);
                        let tint = folder_color(folder.color);
                        ui.painter().rect_filled(box_rect, 8.0, tint.gamma_multiply(0.14 + 0.08 * hover));
                        ui.painter()
                            .text(box_rect.center(), Align2::CENTER_CENTER, icon::FOLDER_SIMPLE, solid(19.0), tint);
                        describe(&response, &folder.name);
                        let response = response.on_hover_text(format!("{} ({})", folder.name, folder.items.len()));
                        if response.clicked() {
                            out.push(Action::LibraryFolder(Some(folder.id.clone())));
                            out.push(Action::Go(Route::Library));
                        }
                        response.context_menu(|ui| folder_menu(ui, folder, Some(slot), out));
                    }
                    SidebarSlot::RootItem { browse_id, .. } | SidebarSlot::FolderItem { browse_id, .. } => {
                        let Some(item) = app.saved.sidebar.resolve(browse_id, catalog) else {
                            continue;
                        };
                        let (row, response) = ui.allocate_exact_size(vec2(area.width(), 46.0), Sense::click());
                        let active = matches!(app.route(), Route::Browse(id) if *id == item.browse_id);
                        let hover = hover_of(ui, &response);
                        let art = Rect::from_center_size(row.center(), Vec2::splat(38.0));
                        let radius = if item.is_artist { 19.0 } else { 7.0 };
                        if active || hover > 0.0 {
                            let stroke = if active { theme().accent } else { veil(0.25 * hover) };
                            ui.painter()
                                .rect_stroke(art.expand(2.5), radius + 2.0, Stroke::new(1.5, stroke), StrokeKind::Outside);
                        }
                        artwork(ui, &app.art, &item.thumb, art, radius);
                        describe(&response, &item.title);
                        let hint = if item.subtitle.is_empty() {
                            item.title.clone()
                        } else {
                            format!("{}\n{}", item.title, item.subtitle)
                        };
                        let response = response.on_hover_text(hint);
                        if response.clicked() {
                            out.push(Action::Go(Route::Browse(item.browse_id.clone())));
                        }
                        response.context_menu(|ui| sidebar_item_menu(ui, app, item, Some(slot), out));
                    }
                }
            }
            ui.add_space(10.0);
        });
}

fn sidebar(app: &mut App, ui: &mut Ui, out: &mut Vec<Action>) {
    let area = ui.max_rect();
    let catalog = app.catalog();
    let collapsed = app.saved.sidebar.collapsed;

    if collapsed {
        sidebar_collapsed(app, ui, area, &catalog, out);
        return;
    }

    let edge = Rect::from_min_max(pos2(area.right() - 4.0, area.top()), pos2(area.right() + 3.0, area.bottom()));
    let resize = ui.interact(edge, Id::new("sidebar-resize"), Sense::click_and_drag());
    let resize_hover = hover_of(ui, &resize);
    let resizing = resize.dragged();
    ui.ctx().data_mut(|data| data.insert_temp(Id::new("sidebar-resizing"), resizing));
    if resize.hovered() || resizing {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if resizing && let Some(pointer) = ui.ctx().pointer_interact_pos() {
        out.push(Action::SidebarWidth(pointer.x - area.left()));
    }
    if resize.double_clicked() {
        out.push(Action::SidebarWidth(SIDEBAR_WIDTH_DEFAULT));
    }
    let line_color = if resizing {
        theme().accent.gamma_multiply(0.75)
    } else {
        theme().accent.gamma_multiply(0.5 * resize_hover)
    };
    ui.painter().vline(
        area.right() - 0.5,
        area.y_range().shrink(theme().radius),
        Stroke::new(1.0, line_color),
    );

    let (brand, _) = ui.allocate_exact_size(vec2(area.width(), 78.0), Sense::hover());
    let center = pos2(brand.left() + 36.0, brand.top() + PANEL_TOGGLE_TOP);
    mark(ui, center, 16.0, 1.0);
    ui.painter().text(
        pos2(center.x + 27.0, center.y),
        Align2::LEFT_CENTER,
        APP_NAME,
        display(29.0),
        theme().text,
    );
    let collapse_slot = Rect::from_center_size(pos2(brand.right() - PANEL_TOGGLE_INSET, center.y), Vec2::splat(PANEL_TOGGLE_SIDE));
    if panel_toggle(
        ui,
        collapse_slot,
        Id::new("sidebar-collapse"),
        icon::SIDEBAR_SIMPLE,
        &format!("Collapse sidebar ({})", shortcut_text("B")),
    )
    .clicked()
    {
        out.push(Action::SidebarCollapsed(true));
    }

    let count = |n: usize| if n == 0 { String::new() } else { n.to_string() };
    let mut links = vec![
        (icon::HOUSE, "Home", Route::Home, String::new()),
        (icon::BOOKS, "Library", Route::Library, count(catalog.len())),
    ];
    if app.saved.sidebar.show_liked {
        links.push((icon::HEART, "Liked songs", Route::Liked, count(app.saved.liked.len())));
    }
    if app.saved.sidebar.show_recent {
        links.push((
            icon::CLOCK_COUNTER_CLOCKWISE,
            "Recently played",
            Route::Recent,
            count(app.saved.recent.len()),
        ));
    }
    links.push((icon::CHART_BAR, "Your stats", Route::Stats, String::new()));
    links.push((icon::PUZZLE_PIECE, "Plugins", Route::Plugins, String::new()));
    let plate = ui.painter().add(Shape::Noop);
    for (index, (symbol, text, route, trailing)) in links.into_iter().enumerate() {
        if index == NAV_GROUP {
            ui.add_space(NAV_GROUP_GAP);
        }
        let active = *app.route() == route;
        let response = nav_item(ui, symbol, text, active, &trailing);
        if active {
            let rect = nav_plate(response.rect);
            let resting = rect.center().y - area.top();
            let glide = ui.ctx().animate_value_with_time(Id::new("nav-plate"), resting, NAV_GLIDE);
            let hover = hover_of(ui, &response);
            ui.painter()
                .set(plate, selection(rect.translate(vec2(0.0, glide - resting)), hover));
        }
        if response.clicked() {
            out.push(Action::Go(route));
        }
    }

    ui.add_space(18.0);
    let (header_row, _) = ui.allocate_exact_size(vec2(area.width(), 32.0), Sense::hover());
    let section_title = match app.saved.sidebar.mode {
        SidebarMode::Pinned => "Pinned",
        SidebarMode::All => "Library",
    };
    let title_hit = Rect::from_min_max(
        pos2(header_row.left() + 18.0, header_row.top()),
        pos2(header_row.right() - 102.0, header_row.bottom()),
    );
    let title_resp = ui.interact(title_hit, Id::new("sidebar-section-link"), Sense::click());
    let title_hover = hover_of(ui, &title_resp);
    let title_tone = MUTED.lerp_to_gamma(theme().text, title_hover);
    label(
        ui,
        pos2(header_row.left() + 24.0, header_row.center().y),
        Align2::LEFT_CENTER,
        section_title,
        display(18.0),
        title_tone,
        title_hit.width() - 6.0,
    );
    describe(&title_resp, "Open Library");
    if title_resp.on_hover_text("Open Library").clicked() {
        out.push(Action::Go(Route::Library));
    }

    let mut btn_x = header_row.right() - PANEL_TOGGLE_INSET;
    let customize_slot = Rect::from_center_size(pos2(btn_x, header_row.center().y), Vec2::splat(26.0));
    let customize_btn = icon_button(
        ui,
        customize_slot,
        Id::new("sidebar-customize"),
        icon::SLIDERS_HORIZONTAL,
        glyph(14.0),
        MUTED,
        "Customize sidebar",
    );
    egui::Popup::menu(&customize_btn)
        .gap(4.0)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            ui.set_width(MENU_WIDTH);
            let pinned_mode = app.saved.sidebar.mode == SidebarMode::Pinned;
            if menu_row(
                ui,
                if pinned_mode { icon::CHECK } else { "" },
                glyph(15.0),
                theme().accent,
                "Pinned only (whitelist)",
            )
            .clicked()
            {
                out.push(Action::SidebarMode(SidebarMode::Pinned));
                ui.close();
            }
            if menu_row(
                ui,
                if !pinned_mode { icon::CHECK } else { "" },
                glyph(15.0),
                theme().accent,
                "All library items",
            )
            .clicked()
            {
                out.push(Action::SidebarMode(SidebarMode::All));
                ui.close();
            }
            menu_divider(ui);
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::LIST_BULLETS,
                "Compact rows",
                app.saved.sidebar.compact,
            ) {
                out.push(Action::SidebarCompact(!app.saved.sidebar.compact));
            }
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::FUNNEL_SIMPLE,
                "Type filter bar",
                app.saved.sidebar.show_filters,
            ) {
                out.push(Action::SidebarShowFilters(!app.saved.sidebar.show_filters));
            }
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::SIDEBAR_SIMPLE,
                "Collapse to rail",
                app.saved.sidebar.collapsed,
            ) {
                out.push(Action::SidebarCollapsed(!app.saved.sidebar.collapsed));
                ui.close();
            }
            menu_divider(ui);
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::HEART,
                "Show Liked songs",
                app.saved.sidebar.show_liked,
            ) {
                out.push(Action::SidebarShowLiked(!app.saved.sidebar.show_liked));
            }
            if switch_row(
                ui,
                vec2(MENU_WIDTH, 38.0),
                icon::CLOCK_COUNTER_CLOCKWISE,
                "Show Recently played",
                app.saved.sidebar.show_recent,
            ) {
                out.push(Action::SidebarShowRecent(!app.saved.sidebar.show_recent));
            }
            menu_divider(ui);
            if menu_row(ui, icon::BOOKS, glyph(16.0), MUTED, "Manage library").clicked() {
                out.push(Action::Go(Route::Library));
                ui.close();
            }
            if menu_row(ui, icon::ARROWS_COUNTER_CLOCKWISE, glyph(16.0), MUTED, "Reset sidebar").clicked() {
                out.push(Action::SidebarReset);
                ui.close();
            }
        });

    btn_x -= 28.0;
    let folder_slot = Rect::from_center_size(pos2(btn_x, header_row.center().y), Vec2::splat(26.0));
    if icon_button(
        ui,
        folder_slot,
        Id::new("sidebar-new-folder"),
        icon::FOLDER_SIMPLE_PLUS,
        glyph(15.0),
        MUTED,
        "New folder",
    )
    .clicked()
    {
        out.push(Action::OpenFolderEditor(None));
    }

    btn_x -= 28.0;
    let search_active = app.sidebar_search_open || !app.sidebar_filter.is_empty();
    let search_slot = Rect::from_center_size(pos2(btn_x, header_row.center().y), Vec2::splat(26.0));
    if icon_button(
        ui,
        search_slot,
        Id::new("sidebar-search-toggle"),
        icon::MAGNIFYING_GLASS,
        glyph(14.0),
        if search_active { theme().accent } else { MUTED },
        "Filter sidebar",
    )
    .clicked()
    {
        out.push(Action::SidebarToggleSearch);
    }

    if app.sidebar_search_open {
        let (bar, _) = ui.allocate_exact_size(vec2(area.width(), 36.0), Sense::hover());
        let field = bar.shrink2(vec2(14.0, 3.0));
        let background = ui.painter().add(Shape::Noop);
        ui.painter().text(
            pos2(field.left() + 14.0, field.center().y),
            Align2::CENTER_CENTER,
            icon::MAGNIFYING_GLASS,
            glyph(13.0),
            FAINT,
        );
        let input = Rect::from_min_max(pos2(field.left() + 28.0, field.top()), pos2(field.right() - 28.0, field.bottom()));
        let response = ui
            .scope_builder(
                UiBuilder::new().max_rect(input).layout(egui::Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.sidebar_filter)
                            .id(Id::new("sidebar-filter"))
                            .frame(false)
                            .margin(Margin::ZERO)
                            .desired_width(input.width())
                            .font(sans(13.0))
                            .text_color(theme().text)
                            .hint_text(RichText::new("Filter sidebar...").color(FAINT)),
                    )
                },
            )
            .inner;
        if std::mem::take(&mut app.sidebar_search_focus) {
            response.request_focus();
        }
        if response.has_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
            app.sidebar_filter.clear();
            app.sidebar_search_open = false;
        }
        let focus = ui
            .ctx()
            .animate_bool_with_time(Id::new("sidebar-filter-focus"), response.has_focus(), 0.12);
        ui.painter().set(
            background,
            RectShape::new(
                field,
                15.0,
                veil(0.06 + 0.02 * focus),
                Stroke::new(1.0, veil(0.08 + 0.32 * focus)),
                StrokeKind::Inside,
            ),
        );
        let clear = Rect::from_center_size(pos2(field.right() - 14.0, field.center().y), Vec2::splat(22.0));
        if icon_button(
            ui,
            clear,
            Id::new("sidebar-filter-clear"),
            icon::X,
            glyph(11.0),
            MUTED,
            "Close filter",
        )
        .clicked()
        {
            app.sidebar_filter.clear();
            app.sidebar_search_open = false;
        }
    }

    if app.saved.sidebar.show_filters {
        let (bar, _) = ui.allocate_exact_size(vec2(area.width(), 32.0), Sense::hover());
        let choices = [
            (None, "All"),
            (Some(ItemKind::Playlist), "Playlists"),
            (Some(ItemKind::Album), "Albums"),
            (Some(ItemKind::Artist), "Artists"),
        ];
        let galleys: Vec<_> = choices
            .iter()
            .map(|(_, text)| fit(ui, text, medium(11.5), theme().text, 80.0, 1))
            .collect();
        let room = bar.width() - 2.0 * SIDEBAR_CHIP_INSET;
        let roomy =
            |pad: f32, gap: f32| galleys.iter().map(|galley| galley.size().x + 2.0 * pad).sum::<f32>() + gap * (galleys.len() - 1) as f32;
        let (pad, gap) = if roomy(SIDEBAR_CHIP_PAD, SIDEBAR_CHIP_GAP) <= room {
            (SIDEBAR_CHIP_PAD, SIDEBAR_CHIP_GAP)
        } else {
            (SIDEBAR_CHIP_PAD_TIGHT, SIDEBAR_CHIP_GAP_TIGHT)
        };
        let mut x = bar.left() + SIDEBAR_CHIP_INSET;
        for ((kind, text), galley) in choices.into_iter().zip(galleys) {
            let active = app.sidebar_kind == kind;
            let width = galley.size().x + 2.0 * pad;
            let chip = Rect::from_min_size(pos2(x, bar.center().y - 12.0), vec2(width, 24.0));
            let response = ui.interact(chip, Id::new(("sidebar-kind", text)), Sense::click());
            let hover = hover_of(ui, &response);
            let fill = if active {
                theme().accent.gamma_multiply(0.2)
            } else {
                veil(0.05 + 0.04 * hover)
            };
            let ink = if active {
                theme().accent
            } else {
                MUTED.lerp_to_gamma(theme().text, hover)
            };
            ui.painter().rect_filled(chip, 12.0, fill);
            centered_galley(ui, chip, galley, ink);
            describe(&response, text);
            if response.clicked() {
                out.push(Action::SidebarKindFilter(kind));
            }
            x += width + gap;
        }
    }

    let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - ACCOUNT_HEIGHT), area.max);
    account(app, ui, foot, out);
    let lift = if app.update.is_some() { UPDATE_HEIGHT } else { 0.0 };
    let offer = Rect::from_min_max(pos2(area.left(), foot.top() - lift), foot.right_top());
    update_offer(app, ui, offer, out);

    let slots = app.saved.sidebar.visible_slots(&catalog, &app.sidebar_filter, app.sidebar_kind);
    let filtering = !app.sidebar_filter.trim().is_empty() || app.sidebar_kind.is_some();

    if slots.is_empty() {
        empty_shelf(app, ui, filtering, !catalog.is_empty(), out);
        return;
    }

    let compact = app.saved.sidebar.compact;
    let item_height = if compact { SIDEBAR_COMPACT_ROW } else { SIDEBAR_ITEM_ROW };
    let folder_height = if compact { SIDEBAR_FOLDER_COMPACT_ROW } else { SIDEBAR_FOLDER_ROW };
    let height = (offer.top() - ui.cursor().top()).max(0.0);
    let can_drag = !filtering;

    egui::ScrollArea::vertical()
        .id_salt("sidebar-list")
        .max_height(height)
        .auto_shrink(false)
        .show(ui, |ui| {
            let pointer = ui.ctx().pointer_interact_pos();
            let grab_id = Id::new("sidebar-drag-grab");
            let sense = if can_drag { Sense::click_and_drag() } else { Sense::click() };
            let rows: Vec<(Rect, Response)> = slots
                .iter()
                .map(|slot| {
                    let h = if slot.is_folder() { folder_height } else { item_height };
                    ui.allocate_exact_size(vec2(ui.available_width(), h), sense)
                })
                .collect();
            let rects: Vec<Rect> = rows.iter().map(|(rect, _)| *rect).collect();

            let carried = can_drag
                .then(|| rows.iter().position(|(_, response)| response.dragged() || response.drag_stopped()))
                .flatten();
            if let (Some((slot_rect, _)), Some(pointer)) = (rows.iter().find(|(_, response)| response.drag_started()), pointer) {
                ui.data_mut(|data| data.insert_temp(grab_id, pointer.y - slot_rect.top()));
            }
            let held = ui.data(|data| data.get_temp::<f32>(grab_id)).unwrap_or(item_height / 2.0);
            let drag = carried.zip(pointer).map(|(from, pointer)| {
                let lifted_top = pointer.y - held;
                let lifted_mid = lifted_top + rects[from].height() / 2.0;
                let (target, line, folder_hit) = sidebar_drop_target(&slots, &rects, from, lifted_mid);
                (from, lifted_top, target, line, folder_hit)
            });

            let drop_folder = drag.as_ref().and_then(|(_, _, _, _, hit)| *hit);
            for (index, (slot_rect, response)) in rows.iter().enumerate() {
                if !ui.is_rect_visible(*slot_rect) {
                    continue;
                }
                let is_dragged = drag.as_ref().is_some_and(|(from, ..)| *from == index);
                let rect = slot_rect.shrink2(vec2(10.0, 1.0));
                let hover = if drag.is_some() { 0.0 } else { hover_of(ui, response) };
                match &slots[index] {
                    SidebarSlot::Folder { folder_id, .. } => {
                        let Some(folder) = app.saved.sidebar.folder(folder_id) else {
                            continue;
                        };
                        let highlight = drop_folder == Some(index);
                        if is_dragged {
                            ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.03));
                        } else {
                            paint_sidebar_folder(ui, rect, folder, hover, highlight, false);
                        }
                        describe(response, &folder.name);
                        if response.clicked() {
                            out.push(Action::ToggleFolder(folder.id.clone()));
                        }
                        response.context_menu(|ui| folder_menu(ui, folder, Some(&slots[index]), out));
                    }
                    SidebarSlot::RootItem { browse_id, .. } => {
                        let Some(item) = app.saved.sidebar.resolve(browse_id, &catalog) else {
                            continue;
                        };
                        let active = matches!(app.route(), Route::Browse(id) if *id == item.browse_id);
                        if is_dragged {
                            ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.03));
                        } else {
                            paint_sidebar_row(
                                ui,
                                &app.art,
                                rect,
                                item,
                                SidebarRowStyle {
                                    active,
                                    compact,
                                    indented: false,
                                    hover,
                                    folder_tint: None,
                                    ghost: false,
                                },
                            );
                        }
                        describe(response, &item.title);
                        if response.clicked() {
                            out.push(Action::Go(Route::Browse(item.browse_id.clone())));
                        }
                        response.context_menu(|ui| sidebar_item_menu(ui, app, item, Some(&slots[index]), out));
                    }
                    SidebarSlot::FolderItem { folder_id, browse_id, .. } => {
                        let Some(item) = app.saved.sidebar.resolve(browse_id, &catalog) else {
                            continue;
                        };
                        let tint = app.saved.sidebar.folder(folder_id).map(|folder| folder_color(folder.color));
                        let active = matches!(app.route(), Route::Browse(id) if *id == item.browse_id);
                        if is_dragged {
                            ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.03));
                        } else {
                            paint_sidebar_row(
                                ui,
                                &app.art,
                                rect,
                                item,
                                SidebarRowStyle {
                                    active,
                                    compact,
                                    indented: true,
                                    hover,
                                    folder_tint: tint,
                                    ghost: false,
                                },
                            );
                        }
                        describe(response, &item.title);
                        if response.clicked() {
                            out.push(Action::Go(Route::Browse(item.browse_id.clone())));
                        }
                        response.context_menu(|ui| sidebar_item_menu(ui, app, item, Some(&slots[index]), out));
                    }
                }
            }

            if let Some((from, lifted_top, target, line, _)) = drag {
                let (slot_rect, response) = &rows[from];
                if response.drag_stopped() {
                    out.push(Action::SidebarReorder(slots[from].clone(), target));
                    return;
                }
                if let Some((line_y, indented)) = line {
                    let left = slot_rect.left() + if indented { 28.0 } else { 14.0 };
                    let right = slot_rect.right() - 14.0;
                    ui.painter().hline(left..=right, line_y, Stroke::new(2.0, theme().accent));
                    ui.painter().circle_filled(pos2(left, line_y), 3.0, theme().accent);
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                let lifted = slot_rect
                    .translate(vec2(0.0, lifted_top - slot_rect.top()))
                    .shrink2(vec2(10.0, 1.0));
                let layer = egui::LayerId::new(egui::Order::Tooltip, grab_id);
                let ghost = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(lifted));
                let shadow = Shadow {
                    offset: [0, 8],
                    blur: 22,
                    spread: 0,
                    color: shade(0.55),
                };
                ghost.painter().add(shadow.as_shape(lifted, ROW_RADIUS));
                ghost.painter().rect_filled(lifted, ROW_RADIUS, theme().floating);
                ghost
                    .painter()
                    .rect_stroke(lifted, ROW_RADIUS, Stroke::new(1.0, veil(0.12)), StrokeKind::Inside);
                match &slots[from] {
                    SidebarSlot::Folder { folder_id, .. } => {
                        if let Some(folder) = app.saved.sidebar.folder(folder_id) {
                            paint_sidebar_folder(&ghost, lifted, folder, 0.0, false, true);
                        }
                    }
                    SidebarSlot::RootItem { browse_id, .. } | SidebarSlot::FolderItem { browse_id, .. } => {
                        if let Some(item) = app.saved.sidebar.resolve(browse_id, &catalog) {
                            paint_sidebar_row(
                                &ghost,
                                &app.art,
                                lifted,
                                item,
                                SidebarRowStyle {
                                    active: false,
                                    compact,
                                    indented: false,
                                    hover: 0.0,
                                    folder_tint: None,
                                    ghost: true,
                                },
                            );
                        }
                    }
                }
            }
            ui.add_space(12.0);
        });
}

fn empty_shelf(app: &App, ui: &mut Ui, filtering: bool, has_items: bool, out: &mut Vec<Action>) {
    let pinned = app.saved.sidebar.mode == SidebarMode::Pinned;
    if filtering || !pinned {
        let text = if filtering {
            "No matches"
        } else {
            "Albums, playlists and artists you save line up here."
        };
        Frame::new()
            .inner_margin(Margin::symmetric(24, 8))
            .show(ui, |ui| paragraph(ui, text, sans(12.5), FAINT, 3));
        return;
    }

    let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), SHELF_SLOT), Sense::click());
    let row = slot.shrink2(vec2(12.0, 2.0));
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(row, ROW_RADIUS, veil(0.045 * hover));
    let sleeve = Rect::from_center_size(
        pos2(row.left() + 8.0 + SHELF_SLEEVE / 2.0, row.center().y),
        Vec2::splat(SHELF_SLEEVE),
    );
    ui.painter().rect_filled(sleeve, ART_RADIUS, theme().raised);
    ui.painter().text(
        sleeve.center(),
        Align2::CENTER_CENTER,
        icon::PUSH_PIN,
        glyph(17.0),
        MUTED.lerp_to_gamma(theme().accent, hover),
    );
    let left = sleeve.right() + 12.0;
    let width = row.right() - left - 6.0;
    let mid = row.center().y;
    label(
        ui,
        pos2(left, mid - 9.0),
        Align2::LEFT_CENTER,
        "Pin a favourite",
        medium(13.5),
        theme().text,
        width,
    );
    label(
        ui,
        pos2(left, mid + 9.0),
        Align2::LEFT_CENTER,
        "From your Library",
        sans(12.0),
        MUTED,
        width,
    );
    focus_ring(ui, &response, row, ROW_RADIUS);
    describe(&response, "Pin a favourite from your Library");
    if response.clicked() {
        out.push(Action::Go(Route::Library));
    }

    if has_items {
        let (slot, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
        let hover = hover_of(ui, &response);
        label(
            ui,
            pos2(left, slot.center().y),
            Align2::LEFT_CENTER,
            "Show all saved",
            sans(12.0),
            FAINT.lerp_to_gamma(theme().text, hover),
            width,
        );
        focus_ring(ui, &response, slot.shrink2(vec2(12.0, 1.0)), ROW_RADIUS);
        describe(&response, "Show all saved");
        if response.clicked() {
            out.push(Action::SidebarMode(SidebarMode::All));
        }
    }
}

fn update_offer(app: &App, ui: &Ui, slot: Rect, out: &mut Vec<Action>) {
    let Some(version) = &app.update else { return };
    let row = slot.shrink2(vec2(12.0, 4.0));
    let response = ui.interact(row, Id::new("update-offer"), Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter()
        .rect_filled(row, ROW_RADIUS, theme().accent.gamma_multiply(0.14 + 0.08 * hover));
    let mark = pos2(row.left() + 24.0, row.center().y);
    if app.updating {
        egui::Spinner::new()
            .color(theme().accent)
            .paint_at(ui, Rect::from_center_size(mark, Vec2::splat(16.0)));
    } else {
        ui.painter()
            .text(mark, Align2::CENTER_CENTER, icon::ARROW_CIRCLE_UP, solid(19.0), theme().accent);
    }
    let text = if app.updating {
        if app.restart_when_staged {
            "Updating"
        } else {
            "Downloading update"
        }
        .to_owned()
    } else if app.staged.is_some() {
        "Restart to update".to_owned()
    } else {
        format!("Update to {version}")
    };
    label(
        ui,
        pos2(row.left() + 48.0, row.center().y),
        Align2::LEFT_CENTER,
        &text,
        medium(13.5),
        theme().text,
        row.width() - 60.0,
    );
    describe(&response, &text);
    if response.clicked() {
        out.push(Action::GetUpdate);
    }
}

fn account(app: &App, ui: &Ui, foot: Rect, out: &mut Vec<Action>) {
    let rule = foot.x_range().shrink(BAR_MARGIN);
    ui.painter().hline(rule, foot.top(), Stroke::new(1.0, veil(0.07)));
    let mut row = foot.shrink2(vec2(12.0, 8.0));
    let slot = Rect::from_center_size(pos2(foot.right() - PANEL_TOGGLE_INSET, row.center().y), Vec2::splat(34.0));
    let tone = if *app.route() == Route::Settings { theme().accent } else { MUTED };
    if icon_button(ui, slot, Id::new("settings"), icon::GEAR_SIX, glyph(17.0), tone, "Settings").clicked() {
        out.push(Action::Go(Route::Settings));
    }
    row.max.x -= 38.0;
    let avatar = Rect::from_center_size(pos2(row.left() + 25.0, row.center().y), Vec2::splat(34.0));
    let (left, mid) = (avatar.right() + 12.0, row.center().y);
    match &app.saved.account {
        Some(account) => {
            let width = row.right() - left - 44.0;
            let switchable = app.accounts.len() > 1;
            if switchable {
                let area = Rect::from_min_max(row.min, pos2(row.right() - 40.0, row.bottom()));
                let response = ui.interact(area, Id::new("switch-account"), Sense::click());
                let hover = hover_of(ui, &response);
                ui.painter().rect_filled(area, ROW_RADIUS, veil(0.05 * hover));
                describe(&response, "Switch channel");
                egui::Popup::menu(&response).gap(4.0).align(egui::RectAlign::TOP_START).show(|ui| {
                    ui.set_width(MENU_WIDTH);
                    for channel in &app.accounts {
                        let chosen = channel.page == account.page;
                        let symbol = if chosen { icon::CHECK } else { "" };
                        let row = menu_row(ui, symbol, glyph(15.0), theme().accent, &channel.name);
                        row.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, &channel.name));
                        if row.clicked() && !chosen {
                            out.push(Action::SwitchAccount(channel.clone()));
                        }
                    }
                });
            }
            artwork(ui, &app.art, &account.photo, avatar, 17.0);
            label(
                ui,
                pos2(left, mid - 9.0),
                Align2::LEFT_CENTER,
                &account.name,
                medium(13.5),
                theme().text,
                width,
            );
            label(
                ui,
                pos2(left, mid + 9.0),
                Align2::LEFT_CENTER,
                if switchable { "Switch channel" } else { "Signed in" },
                sans(12.0),
                MUTED,
                width,
            );
            let slot = Rect::from_center_size(pos2(row.right() - 20.0, mid), Vec2::splat(34.0));
            if icon_button(ui, slot, Id::new("sign-out"), icon::SIGN_OUT, glyph(17.0), MUTED, "Sign out").clicked() {
                out.push(Action::Ask(Some(Question::SignOut)));
            }
        }
        None => {
            let response = ui.interact(row, Id::new("sign-in"), Sense::click());
            let hover = hover_of(ui, &response);
            let width = row.right() - left - 8.0;
            ui.painter().rect_filled(row, ROW_RADIUS, veil(0.05 * hover));
            ui.painter()
                .circle_filled(avatar.center(), avatar.width() / 2.0, veil(0.08 + 0.04 * hover));
            ui.painter().text(
                avatar.center(),
                Align2::CENTER_CENTER,
                icon::USER,
                solid(17.0),
                MUTED.lerp_to_gamma(theme().text, hover),
            );
            focus_ring(ui, &response, row, ROW_RADIUS);
            label(
                ui,
                pos2(left, mid - 9.0),
                Align2::LEFT_CENTER,
                "Sign in",
                medium(13.5),
                theme().text,
                width,
            );
            label(
                ui,
                pos2(left, mid + 9.0),
                Align2::LEFT_CENTER,
                "Mixes and playlists",
                sans(12.0),
                MUTED,
                width,
            );
            describe(&response, "Sign in");
            if response.clicked() {
                out.push(Action::OpenSignIn);
            }
        }
    }
}

fn question_dialog(app: &App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(question) = app.asking else { return };
    let (title, words, glyph, yes, action) = match question {
        Question::SignOut => (
            "Sign out of YouTube Music?",
            if app.pins.has_lists() {
                "Your playlists and Home leave this computer until you sign in again. This account's offline pins are removed for good."
            } else {
                "Your playlists and Home leave this computer until you sign in again."
            },
            icon::SIGN_OUT,
            "Sign out",
            Action::SignOut,
        ),
        Question::ResetStats => (
            "Start your stats again?",
            "Every play, hour and top song counted so far is forgotten for good. Your playlists and liked songs stay as they are.",
            icon::ARROW_CLOCKWISE,
            "Start again",
            Action::ResetStats,
        ),
        Question::ClearSongs => (
            "Clear the saved songs?",
            if app.pins.is_empty() {
                "Songs you play again are downloaded again, which uses data."
            } else {
                "Your pinned songs and top replays are cleared too. They come back slowly on Wi-Fi, up to 50 songs a day."
            },
            icon::MUSIC_NOTE,
            "Clear",
            Action::ClearSongs,
        ),
    };
    let frame = Frame::new()
        .fill(rgb(0x15161A))
        .stroke(Stroke::new(1.0, veil(0.08)))
        .corner_radius(18)
        .inner_margin(Margin::same(28));
    let modal = egui::Modal::new(Id::new("question-dialog"))
        .frame(frame)
        .backdrop_color(shade(0.6))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
            ui.painter()
                .text(head.left_center(), Align2::LEFT_CENTER, title, bold(20.0), theme().text);
            ui.add_space(8.0);
            paragraph(ui, words, sans(14.0), MUTED, 3);
            ui.add_space(22.0);
            let (actions, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
            let agree = pill(ui, actions.min, Id::new("question-yes"), glyph, yes, false);
            let at = pos2(agree.rect.right() + 10.0, actions.top());
            let stay = pill(ui, at, Id::new("question-no"), "", "Cancel", true);
            (agree.clicked(), stay.clicked())
        });
    let (agree, stay) = modal.inner;
    if agree {
        out.push(action);
    }
    if agree || stay || modal.should_close() {
        out.push(Action::Ask(None));
    }
}

fn sign_in_dialog(app: &mut App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(sign_in) = &mut app.sign_in else { return };
    let frame = Frame::new()
        .fill(rgb(0x15161A))
        .stroke(Stroke::new(1.0, veil(0.08)))
        .corner_radius(18)
        .inner_margin(Margin::same(30));
    let modal = egui::Modal::new(Id::new("sign-in-dialog"))
        .frame(frame)
        .backdrop_color(shade(0.6))
        .show(ctx, |ui| {
            ui.set_width(430.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, 44.0), Sense::hover());
            ui.painter()
                .text(head.left_center(), Align2::LEFT_CENTER, "Sign in", display(38.0), theme().text);
            let slot = Rect::from_center_size(pos2(head.right() - 16.0, head.center().y), Vec2::splat(34.0));
            let closed = icon_button(ui, slot, Id::new("sign-in-close"), icon::X, glyph(16.0), MUTED, "Close").clicked();
            ui.add_space(8.0);
            paragraph(ui, "Your own home feed and playlists from YouTube Music.", sans(14.0), MUTED, 2);
            ui.add_space(24.0);

            let (row, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
            if pill(ui, row.min, Id::new("sign-in-browser"), icon::GLOBE, "Continue in browser", true).clicked() && !sign_in.busy {
                out.push(Action::BrowserSignIn);
            }
            ui.add_space(12.0);
            paragraph(
                ui,
                "Opens a separate Chrome, Edge, Brave, Firefox or a similar browser window. Sign in to Google there and it closes by itself.",
                sans(13.0),
                MUTED,
                3,
            );
            ui.add_space(22.0);

            eyebrow(ui, "Or paste your cookie (harder)", 0.0);
            let steps = [
                "1.  Open a private window, go to music.youtube.com and sign in.",
                "2.  Press F12, open Network and click a request to music.youtube.com.",
                "3.  Copy the whole cookie value under Request Headers, paste it here, then close that window without signing out.",
            ];
            for step in steps {
                paragraph(ui, step, sans(13.0), MUTED, 2);
                ui.add_space(5.0);
            }
            ui.add_space(7.0);
            let background = ui.painter().add(Shape::Noop);
            let field = egui::ScrollArea::vertical().max_height(74.0).auto_shrink(false).show(ui, |ui| {
                let edit = egui::TextEdit::multiline(&mut sign_in.cookie)
                    .frame(false)
                    .margin(Margin::same(10))
                    .desired_width(f32::INFINITY)
                    .desired_rows(3)
                    .font(FontId::monospace(11.5))
                    .text_color(theme().text)
                    .hint_text(RichText::new("SID=...; SAPISID=...; LOGIN_INFO=...").color(FAINT));
                ui.add(edit);
            });
            ui.painter().set(
                background,
                RectShape::new(field.inner_rect, 10.0, veil(0.06), Stroke::new(1.0, veil(0.08)), StrokeKind::Inside),
            );
            ui.add_space(14.0);
            let (row, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
            if pill(
                ui,
                row.min,
                Id::new("sign-in-cookie"),
                icon::CLIPBOARD_TEXT,
                "Use this cookie",
                false,
            )
            .clicked()
                && !sign_in.busy
            {
                out.push(Action::CookieSignIn);
            }

            if !sign_in.status.is_empty() {
                ui.add_space(18.0);
                let indent = if sign_in.busy { 26.0 } else { 0.0 };
                let status = fit(ui, &sign_in.status, medium(13.0), theme().text, width - indent, 3);
                let (row, _) = ui.allocate_exact_size(vec2(width, status.size().y.max(18.0)), Sense::hover());
                if sign_in.busy {
                    egui::Spinner::new()
                        .color(theme().accent)
                        .paint_at(ui, Rect::from_min_size(row.min + vec2(0.0, 1.0), Vec2::splat(16.0)));
                }
                ui.painter().galley(row.min + vec2(indent, 0.0), status, theme().text);
            }
            ui.add_space(20.0);
            paragraph(ui, crate::auth::SESSION_KEPT, sans(12.0), FAINT, 2);
            closed
        });
    if modal.inner || modal.should_close() {
        out.push(Action::CloseSignIn);
    }
    browser_picker(app, ctx, out);
}

fn browser_picker(app: &App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(sign_in) = app.sign_in.as_ref().filter(|sign_in| sign_in.picking) else {
        return;
    };
    let frame = Frame::new()
        .fill(rgb(0x15161A))
        .stroke(Stroke::new(1.0, veil(0.08)))
        .corner_radius(18)
        .inner_margin(Margin::same(26));
    let modal = egui::Modal::new(Id::new("browser-picker"))
        .frame(frame)
        .backdrop_color(shade(0.5))
        .show(ctx, |ui| {
            ui.set_width(340.0);
            let width = ui.available_width();
            let (head, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
            ui.painter().text(
                head.left_center(),
                Align2::LEFT_CENTER,
                "Choose a browser",
                display(30.0),
                theme().text,
            );
            let slot = Rect::from_center_size(pos2(head.right() - 16.0, head.center().y), Vec2::splat(34.0));
            let closed = icon_button(ui, slot, Id::new("browser-picker-close"), icon::X, glyph(16.0), MUTED, "Close").clicked();
            ui.add_space(16.0);
            for (index, browser) in sign_in.browsers.iter().enumerate() {
                let (row, _) = ui.allocate_exact_size(vec2(width, 56.0), Sense::hover());
                let last_used = browser.name == app.saved.browser;
                if browser_tile(ui, row.min, width, browser.name, last_used).clicked() {
                    out.push(Action::PickBrowser(index));
                }
                ui.add_space(8.0);
            }
            closed
        });
    if modal.inner || modal.should_close() {
        out.push(Action::ClosePicker);
    }
}

fn browser_tile(ui: &Ui, at: Pos2, width: f32, name: &str, last_used: bool) -> Response {
    let rect = Rect::from_min_size(at, vec2(width, 56.0));
    let response = ui.interact(rect, Id::new(("browser-tile", name)), Sense::click());
    let hover = hover_of(ui, &response);
    let body = if response.is_pointer_button_down_on() {
        rect.shrink(1.0)
    } else {
        rect
    };
    ui.painter().rect_filled(body, 14.0, veil(0.06 + 0.06 * hover));
    let logo = Rect::from_center_size(pos2(rect.left() + 32.0, rect.center().y), Vec2::splat(28.0));
    browser_logo(ui, name, logo, theme().text);
    label(
        ui,
        pos2(rect.left() + 62.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        medium(14.5),
        theme().text,
        width - 170.0,
    );
    if last_used {
        label(
            ui,
            pos2(rect.right() - 18.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "Last used",
            sans(12.0),
            MUTED,
            90.0,
        );
    }
    describe(&response, name);
    response
}

fn logo_bytes(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "Chrome" => include_bytes!("../assets/browsers/chrome.png"),
        "Brave" | "Brave Origin" => include_bytes!("../assets/browsers/brave.png"),
        "Opera GX" => include_bytes!("../assets/browsers/operagx.png"),
        "Firefox" => include_bytes!("../assets/browsers/firefox.png"),
        "LibreWolf" => include_bytes!("../assets/browsers/librewolf.png"),
        "Zen" => include_bytes!("../assets/browsers/zen.png"),
        "Floorp" => include_bytes!("../assets/browsers/floorp.png"),
        _ => return None,
    })
}

fn browser_logo(ui: &Ui, name: &str, rect: Rect, ink: Color32) {
    let key = Id::new(("browser-logo", name));
    let cached = ui.ctx().data(|data| data.get_temp::<egui::TextureHandle>(key));
    let texture = cached.or_else(|| {
        let decoded = image::load_from_memory(logo_bytes(name)?).ok()?.to_rgba8();
        let size = [decoded.width() as usize, decoded.height() as usize];
        let handle = ui.ctx().load_texture(
            name,
            egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw()),
            egui::TextureOptions::LINEAR,
        );
        ui.ctx().data_mut(|data| data.insert_temp(key, handle.clone()));
        Some(handle)
    });
    match texture {
        Some(texture) => egui::Image::from_texture((texture.id(), rect.size())).tint(ink).paint_at(ui, rect),
        None => drop(
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, icon::GLOBE, solid(24.0), ink),
        ),
    }
}

fn queue_panel(app: &App, ui: &mut Ui, resizable: bool, out: &mut Vec<Action>) {
    let area = ui.max_rect();
    if resizable {
        let edge = Rect::from_min_max(pos2(area.left() - 3.0, area.top()), pos2(area.left() + 4.0, area.bottom()));
        let resize = ui.interact(edge, Id::new("queue-resize"), Sense::click_and_drag());
        if resize.hovered() || resize.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resize.dragged()
            && let Some(pointer) = ui.ctx().pointer_interact_pos()
        {
            out.push(Action::QueueWidth(area.right() - pointer.x));
        }
        if resize.double_clicked() {
            out.push(Action::QueueWidth(QUEUE_WIDTH_DEFAULT));
        }
    }
    queue_contents(app, ui, if resizable { theme().panel } else { theme().base }, out);
    let collapse_slot = panel_toggle_slot(area.top(), area.right());
    if panel_toggle(
        ui,
        collapse_slot,
        Id::new("queue-collapse"),
        icon::CARET_LINE_RIGHT,
        "Hide now playing panel",
    )
    .clicked()
    {
        out.push(Action::ToggleQueue);
    }
}

fn queue_contents(app: &App, ui: &mut Ui, floor: Color32, out: &mut Vec<Action>) {
    let area = ui.max_rect();
    let cover = app.now_playing().map(|item| app.saved.covers.of(item));
    let tint = cover
        .and_then(|cover| app.art.get(ui.ctx(), cover, BAR_ART))
        .map(|picture| picture.tint);
    let glow = mood(
        ui,
        "queue-glow",
        tint,
        floor,
        if floor == theme().base { AMBIENT_LUMINANCE } else { SIDE_LUMINANCE },
    );
    let haze = Rect::from_min_size(area.min, vec2(area.width(), AMBIENT_HEIGHT.min(area.height())));
    if floor != theme().base || painted() {
        let top = glow.lerp_to_gamma(floor, theme().calm);
        card_pane(ui.painter(), area, |at| top.lerp_to_gamma(floor, at.y));
    } else {
        canopy(ui.painter(), haze, glow);
    }
    let Some(item) = app.now_playing() else {
        Frame::new().inner_margin(Margin::same(20)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            message(
                ui,
                icon::VINYL_RECORD,
                "Nothing playing",
                "Pick a song and the queue lines up here.",
            );
        });
        return;
    };
    let header = Margin {
        left: 20,
        right: 20,
        top: 21,
        bottom: 0,
    };
    Frame::new().inner_margin(header).show(ui, |ui| {
        ui.set_width(ui.available_width());
        eyebrow(ui, "Now playing", 0.0);
        let (head, cover) = ui.allocate_exact_size(vec2(ui.available_width(), QUEUE_ART), Sense::click());
        let art = Rect::from_min_size(head.min, Vec2::splat(QUEUE_ART));
        artwork(ui, &app.art, app.saved.covers.of(item), art, ART_RADIUS);
        let lift = hover_of(ui, &cover);
        ui.painter().rect_filled(art, ART_RADIUS, shade(0.4 * lift));
        ui.painter().text(
            art.center(),
            Align2::CENTER_CENTER,
            icon::ARROWS_OUT_SIMPLE,
            glyph(22.0),
            theme().text.gamma_multiply(lift),
        );
        describe(&cover, "Now playing");
        if cover.clicked() {
            out.push(Action::Expand(true));
        }
        let left = art.right() + 16.0;
        let title = fit(ui, &item.title, display(25.0), theme().text, head.right() - left, 2);
        let top = head.center().y - (title.size().y + 22.0) / 2.0;
        let below = pos2(left, top + title.size().y + 12.0);
        ui.painter().galley(pos2(left, top), title, theme().text);
        byline(ui, out, item, Id::new("queue-artist"), below, sans(13.0), head.right() - left);
    });
    ui.add_space(26.0);
    let rows = Margin {
        left: 20,
        right: 20,
        top: 0,
        bottom: 20,
    };
    egui::ScrollArea::vertical()
        .id_salt("queue-rows")
        .auto_shrink(false)
        .show(ui, |ui| {
            Frame::new().inner_margin(rows).show(ui, |ui| {
                ui.set_width(ui.available_width());
                queue_rows(app, ui, true, out);
            });
        });
}

fn tab(ui: &Ui, at: Pos2, text: &str, active: bool) -> Response {
    let galley = fit(ui, text, display(23.0), theme().text, 160.0, 1);
    let rect = Rect::from_min_size(at, vec2(galley.size().x + 24.0, 36.0));
    let response = ui.interact(rect, Id::new(("tab", text)), Sense::click());
    let hover = hover_of(ui, &response);
    ui.painter().rect_filled(rect, ROW_RADIUS, veil(0.06 * hover));
    let ink = if active {
        theme().text
    } else {
        MUTED.lerp_to_gamma(theme().text, hover)
    };
    centered_galley(ui, rect, galley, ink);
    if active {
        let line = Rect::from_min_max(rect.left_bottom() + vec2(12.0, -2.0), rect.right_bottom() - vec2(12.0, 0.0));
        ui.painter().rect_filled(line, 1.0, theme().accent);
    }
    describe(&response, text);
    response
}

fn lyric_heights_key(track: Option<&str>, width: i32, romanized: bool, translated_into: Option<&str>, lines: usize) -> Id {
    Id::new(("lyrics-heights", track, width, romanized, translated_into, lines))
}

fn paste_button(ui: &Ui, at: Pos2, primary: bool, out: &mut Vec<Action>) {
    if pill(ui, at, Id::new("paste-lyrics"), icon::CLIPBOARD_TEXT, "Paste lyrics", primary).clicked() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }
    if ui.memory(|memory| memory.focused().is_none()) {
        let pasted = ui.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
        });
        out.extend(pasted.map(Action::PasteLyrics));
    }
}

fn nudge_row(app: &App, ui: &mut Ui, out: &mut Vec<Action>) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let middle = row.center().y;
    let at = pos2(row.left() + 11.0, middle);
    ui.painter().text(at, Align2::CENTER_CENTER, icon::TIMER, glyph(16.0), MUTED);
    let state = match app.lyrics_nudge_ms {
        0 => "Lyrics out of time?".to_owned(),
        nudge @ ..0 => format!("{:.1} s earlier", -nudge as f32 / 1000.0),
        nudge => format!("{:.1} s later", nudge as f32 / 1000.0),
    };
    label(
        ui,
        pos2(row.left() + 26.0, middle),
        Align2::LEFT_CENTER,
        &state,
        medium(13.0),
        MUTED,
        row.width() - 180.0,
    );
    for (right, id, text, steps, about) in [
        (row.right() - 78.0, "lyrics-earlier", "-0.5 s", -1, "Show lyrics earlier  ["),
        (row.right() - 10.0, "lyrics-later", "+0.5 s", 1, "Show lyrics later  ]"),
    ] {
        let response = text_button(ui, pos2(right, middle), Id::new(id), text);
        describe(&response, about);
        if response.clicked() {
            out.push(Action::NudgeLyrics(steps));
        }
    }
}

fn lyrics_search(app: &App, ui: &mut Ui, out: &mut Vec<Action>) {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    ui.painter().rect_filled(row, 9.0, veil(0.07));
    let at = pos2(row.left() + 20.0, row.center().y);
    ui.painter()
        .text(at, Align2::CENTER_CENTER, icon::MAGNIFYING_GLASS, glyph(16.0), MUTED);
    let field = Rect::from_min_max(row.min + vec2(38.0, 4.0), row.max - vec2(78.0, 4.0));
    let mut words = app.lyrics_query.clone();
    let edit = egui::TextEdit::singleline(&mut words)
        .id(Id::new("lyrics-query"))
        .frame(false)
        .margin(Margin::ZERO)
        .font(medium(13.5))
        .text_color(theme().text)
        .vertical_align(Align::Center)
        .char_limit(120)
        .hint_text(RichText::new("Search artist and song").color(FAINT));
    let typed = ui.put(field, edit);
    typed.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, "Artist and song"));
    let entered = typed.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if typed.changed() {
        out.push(Action::LyricsQuery(words));
    }
    let right = pos2(row.right() - 14.0, row.center().y);
    let clicked = if app.lyrics_searching {
        label(ui, right, Align2::RIGHT_CENTER, "Looking...", medium(13.0), MUTED, 70.0);
        false
    } else {
        text_button(ui, right, Id::new("find-lyrics"), "Find").clicked()
    };
    if (entered || clicked) && !app.lyrics_searching {
        out.push(Action::FindLyrics);
    }
}

fn tapping_view(app: &App, ui: &mut Ui, tapping: &Tapping, out: &mut Vec<Action>) {
    let width = ui.available_width();
    let next = tapping.next();
    paragraph(
        ui,
        "Press Space the moment each line starts. Backspace takes the last one back.",
        sans(13.5),
        MUTED,
        3,
    );
    ui.add_space(14.0);
    let (row, _) = ui.allocate_exact_size(vec2(width, PILL_HEIGHT), Sense::hover());
    let at = pos2(row.left(), row.center().y);
    let tap = pill(ui, row.min, Id::new("tap-line"), icon::MUSIC_NOTE, "Now", true);
    if tap.clicked() {
        out.push(Action::TapLine);
    }
    if text_button(ui, pos2(row.right() - 10.0, at.y), Id::new("stop-tapping"), "Stop").clicked() {
        out.push(Action::StopTapping);
    }
    let count = format!("{} of {}", next + 1, tapping.lines.len());
    label(
        ui,
        pos2(tap.rect.right() + 14.0, at.y),
        Align2::LEFT_CENTER,
        &count,
        medium(13.0),
        MUTED,
        90.0,
    );
    ui.add_space(16.0);
    let first = next.saturating_sub(1);
    for (index, line) in tapping.lines.iter().enumerate().skip(first).take(6) {
        let share = match index.cmp(&next) {
            std::cmp::Ordering::Less => 0.28,
            std::cmp::Ordering::Equal => 1.0,
            std::cmp::Ordering::Greater => 0.5 - 0.07 * (index - next) as f32,
        };
        let lit = ui.ctx().animate_value_with_time(Id::new(("tapped", index)), share, 0.18);
        let galley = fit(ui, line, bold(LYRIC_SIZE), theme().text, width, 3);
        let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y + 14.0), Sense::hover());
        let ink = theme().text.gamma_multiply(lit);
        ui.painter().galley_with_override_text_color(rect.min + vec2(0.0, 7.0), galley, ink);
    }
    if app.playing() {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
}

fn lyrics_view(app: &App, ui: &mut Ui, out: &mut Vec<Action>) {
    let lyrics = match app.lyrics.as_ref().map(|(_, words)| words) {
        Some(Words::Ready(lyrics)) => lyrics,
        Some(Words::Missing) => {
            message(
                ui,
                icon::SUBTITLES,
                "No lyrics for this song",
                "Copy them from anywhere, then paste them here.",
            );
            let at = pos2(ui.max_rect().center().x - PASTE_WIDTH / 2.0, ui.cursor().top() + 28.0);
            paste_button(ui, at, true, out);
            ui.add_space(28.0 + PILL_HEIGHT + 22.0);
            lyrics_search(app, ui, out);
            return;
        }
        Some(Words::Failed) => {
            message(ui, icon::WARNING_CIRCLE, "Lyrics did not load", "Open this tab again to retry.");
            return;
        }
        Some(Words::Loading) | None => {
            let breath = 0.05 + 0.025 * (ui.input(|input| input.time) * 3.2).sin() as f32;
            let pulse = veil(breath * waited(ui, "lyrics"));
            ui.ctx().request_repaint_after(Duration::from_millis(60));
            for share in [0.7, 0.9, 0.55, 0.8, 0.65, 0.4] {
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                let bar = Rect::from_min_size(row.min + vec2(0.0, 10.0), vec2(row.width() * share, 20.0));
                ui.painter().rect_filled(bar, 6.0, pulse);
            }
            return;
        }
    };
    if let Some(tapping) = &app.tapping {
        tapping_view(app, ui, tapping, out);
        return;
    }
    if !lyrics.synced {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), PILL_HEIGHT + 16.0), Sense::hover());
        let at = row.min;
        let time = pill(ui, at, Id::new("time-lyrics"), icon::TIMER, "Time them", true);
        describe(&time, "Tap along once and these lyrics follow the song from then on");
        if time.clicked() {
            out.push(Action::StartTapping);
        }
        paste_button(ui, pos2(time.rect.right() + 10.0, at.y), false, out);
    }
    let nudge = i64::from(app.lyrics_nudge_ms);
    let position = app.player.heard_ms().saturating_add_signed(-nudge);
    let sung = lyrics
        .synced
        .then(|| lyrics.lines.iter().rposition(|(start, _)| *start <= position))
        .flatten();
    let follow = Id::new("lyrics-follow");
    let moved = ui.data(|data| data.get_temp::<Option<usize>>(follow)) != Some(sung);
    ui.data_mut(|data| data.insert_temp(follow, sung));
    let width = ui.available_width();
    let track_key = Id::new(app.lyrics.as_ref().map(|(track, _)| track.as_str()));
    let manual_id = Id::new("lyrics-manual");
    let view = ui
        .data(|data| data.get_temp::<Rect>(Id::new("lyrics-body")))
        .unwrap_or_else(|| ui.clip_rect());
    let scrolling = ui.rect_contains_pointer(view) && ui.input(|input| input.raw_scroll_delta.y != 0.0);
    let on_scrollbar = ui.input(|input| {
        input.pointer.primary_down()
            && input
                .pointer
                .interact_pos()
                .is_some_and(|at| view.contains(at) && at.x > view.right() - 16.0)
    });
    if (scrolling || on_scrollbar) && lyrics.synced {
        ui.data_mut(|data| data.insert_temp(manual_id, Some(track_key)));
    }
    let manual = ui.data(|data| data.get_temp::<Option<Id>>(manual_id)) == Some(Some(track_key));
    let romanized = app.saved.lyrics_romanized;
    if lyrics.romanized.iter().any(Option::is_some) && switch_row(ui, vec2(width, 38.0), icon::TRANSLATE, "Show romanization", romanized) {
        out.push(Action::RomanizeLyrics(!romanized));
    }
    let translated = app.saved.lyrics_translated;
    if !app.translation_key.is_empty() {
        if switch_row(ui, vec2(width, 38.0), icon::GLOBE, "Show translation", translated) {
            out.push(Action::TranslateLyrics(!translated));
        }
        let status = match &app.translation {
            Some((_, _, Translation::Loading)) if translated => Some("Translating...".to_owned()),
            Some((_, _, Translation::Failed(failure))) if translated => Some(failure.message()),
            _ => None,
        };
        if let Some(status) = status {
            ui.add_space(2.0);
            paragraph(ui, &status, sans(12.0), MUTED, 3);
            ui.add_space(6.0);
        }
    }
    let (language, translations) = match &app.translation {
        Some((_, language, Translation::Ready(lines))) if translated && !app.translation_key.is_empty() => {
            (Some(language.as_str()), Some(lines))
        }
        _ => (None, None),
    };
    let sense = if lyrics.synced { Sense::click() } else { Sense::hover() };
    let heights_key = lyric_heights_key(
        app.lyrics.as_ref().map(|(track, _)| track.as_str()),
        width as i32,
        romanized,
        language,
        lyrics.lines.len(),
    );
    let known: Option<Vec<f32>> = ui.data(|data| data.get_temp(heights_key));
    let mut measured = Vec::with_capacity(lyrics.lines.len());
    for (index, (start, line)) in lyrics.lines.iter().enumerate() {
        if line.is_empty() {
            ui.add_space(18.0);
            measured.push(0.0);
            continue;
        }
        let layout = |ui: &Ui| {
            let galley = fit(ui, line, bold(LYRIC_SIZE), theme().text, width, 4);
            let reading = lyrics
                .romanized
                .get(index)
                .and_then(Option::as_deref)
                .filter(|_| romanized)
                .map(|reading| fit(ui, reading, sans(15.0), theme().text, width, 3));
            let meaning = translations
                .and_then(|lines| lines.get(index))
                .and_then(Option::as_deref)
                .map(|meaning| fit(ui, meaning, sans(15.0), theme().text, width, 3));
            let height = galley.size().y
                + reading.as_ref().map_or(0.0, |reading| reading.size().y + 2.0)
                + meaning.as_ref().map_or(0.0, |meaning| meaning.size().y + 2.0)
                + 14.0;
            (galley, reading, meaning, height)
        };
        let remembered = known.as_ref().and_then(|heights| heights.get(index)).copied();
        let (rect, response, parts) = match remembered {
            Some(height) => {
                let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
                let parts = ui.is_rect_visible(rect).then(|| layout(ui));
                (rect, response, parts)
            }
            None => {
                let parts = layout(ui);
                let (rect, response) = ui.allocate_exact_size(vec2(width, parts.3), sense);
                (rect, response, Some(parts))
            }
        };
        measured.push(rect.height());
        let current = sung == Some(index);
        if current && moved && !manual {
            let lower = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.max.y + view.height() * 0.24));
            ui.scroll_to_rect(lower, Some(Align::Center));
        }
        let Some((galley, reading, meaning, _)) = parts else { continue };
        let line_height = galley.size().y;
        let reading_height = reading.as_ref().map_or(0.0, |reading| reading.size().y + 2.0);
        let lit = ui
            .ctx()
            .animate_bool_with_time(response.id.with("lit"), current || !lyrics.synced, 0.25);
        let hover = hover_of(ui, &response);
        let edge = ((rect.center().y - view.top()) / LYRIC_FADE).min((view.bottom() - rect.center().y) / LYRIC_FADE);
        let ink = theme()
            .text
            .gamma_multiply((LYRIC_DIM + (1.0 - LYRIC_DIM) * lit.max(0.5 * hover)) * edge.clamp(0.0, 1.0));
        ui.painter().galley_with_override_text_color(rect.min + vec2(0.0, 7.0), galley, ink);
        if let Some(reading) = reading {
            let tone = ink.gamma_multiply(0.7);
            ui.painter()
                .galley_with_override_text_color(rect.min + vec2(0.0, 9.0 + line_height), reading, tone);
        }
        if let Some(meaning) = meaning {
            let tone = ink.gamma_multiply(0.7);
            let below = 9.0 + line_height + reading_height;
            ui.painter()
                .galley_with_override_text_color(rect.min + vec2(0.0, below), meaning, tone);
        }
        if lyrics.synced {
            point_at(&response);
        }
        if response.clicked() {
            ui.data_mut(|data| data.insert_temp(manual_id, None::<Id>));
            out.push(Action::Seek(start.saturating_add_signed(nudge)));
        }
    }
    if known.is_none() {
        ui.data_mut(|data| data.insert_temp(heights_key, measured));
    }
    if manual && lyrics.synced && sung.is_some() {
        let size = vec2(156.0, 36.0);
        let pill = Rect::from_center_size(pos2(view.center().x, view.bottom() - 16.0 - size.y / 2.0), size);
        let response = ui.interact(pill, Id::new("lyrics-resume"), Sense::click());
        let hover = hover_of(ui, &response);
        let painter = ui.painter();
        painter.add(
            Shadow {
                offset: [0, 4],
                blur: 14,
                spread: 0,
                color: shade(0.5),
            }
            .as_shape(pill, 18.0),
        );
        painter.rect_filled(pill, 18.0, theme().floating.lerp_to_gamma(Color32::WHITE, 0.06 * hover));
        painter.rect_stroke(pill, 18.0, Stroke::new(1.0, veil(0.12)), StrokeKind::Inside);
        painter.text(
            pill.center() + vec2(8.0, 0.0),
            Align2::CENTER_CENTER,
            "Follow lyrics",
            medium(13.5),
            theme().text,
        );
        painter.text(
            pill.left_center() + vec2(18.0, 0.0),
            Align2::CENTER_CENTER,
            icon::CARET_DOWN,
            glyph(14.0),
            theme().accent,
        );
        point_at(&response);
        describe(&response, "Follow lyrics");
        if response.clicked() {
            ui.data_mut(|data| {
                data.insert_temp(manual_id, None::<Id>);
                data.remove_temp::<Option<usize>>(follow);
            });
            ui.ctx().request_repaint();
        }
    }
    ui.add_space(12.0);
    paragraph(ui, &lyrics.source, sans(12.0), FAINT, 2);
    if lyrics.synced {
        ui.add_space(10.0);
        nudge_row(app, ui, out);
    }
    ui.add_space(14.0);
    lyrics_search(app, ui, out);
    let next = sung.map_or(0, |index| index + 1);
    if let (true, Some((start, _))) = (lyrics.synced && app.playing() && watched(ui.ctx()), lyrics.lines.get(next)) {
        let wait = start.saturating_sub(position).max(30);
        ui.ctx().request_repaint_after(Duration::from_millis(wait));
    }
}

fn queue_cover(slot: Rect) -> Rect {
    Rect::from_min_size(pos2(slot.left(), slot.center().y - 20.0), Vec2::splat(40.0))
}

fn queue_row(ui: &Ui, art: &Art, cover: &str, title: &str, slot: Rect, hover: f32, ink: Color32) -> (Pos2, f32) {
    ui.painter()
        .rect_filled(slot.expand2(vec2(8.0, 0.0)), ROW_RADIUS, veil(0.06 * hover));
    let frame = queue_cover(slot);
    artwork(ui, art, cover, frame, 5.0);
    let (left, width) = (frame.right() + 12.0, slot.right() - frame.right() - 44.0);
    label(
        ui,
        pos2(left, slot.center().y - 9.0),
        Align2::LEFT_CENTER,
        title,
        medium(13.5),
        ink,
        width,
    );
    (pos2(left, slot.center().y + 9.0), width)
}

fn queue_rows(app: &App, ui: &mut Ui, heading: bool, out: &mut Vec<Action>) -> bool {
    let queue = &app.saved.queue;
    if queue.is_empty() {
        return false;
    }
    let current = app.saved.current.filter(|current| *current < queue.len());
    let upcoming = current.map_or(0, |current| current + 1);
    if heading {
        eyebrow(ui, "Queue", 0.0);
    }
    let pointer = ui.ctx().pointer_interact_pos();
    let grab = Id::new("queue-grab");
    let carrying = Id::new(("queue-carrying", heading));
    let count = queue.len();
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), count as f32 * QUEUE_ROW), Sense::hover());
    let slot_of = |index: usize| Rect::from_min_size(area.min + vec2(0.0, index as f32 * QUEUE_ROW), vec2(area.width(), QUEUE_ROW));
    let clip = ui.clip_rect();
    let first = (((clip.top() - area.top()) / QUEUE_ROW).floor().max(0.0) as usize).min(count);
    let last = (((clip.bottom() - area.top()) / QUEUE_ROW).ceil().max(0.0) as usize).min(count);
    let held_index = ui.data(|data| data.get_temp::<usize>(carrying)).filter(|index| *index < count);
    let visible = first.saturating_sub(1)..(last + 1).min(count);
    let rows: Vec<(usize, Rect, Response)> = visible
        .clone()
        .chain(held_index.filter(|index| !visible.contains(index)))
        .map(|index| {
            let sense = if index >= upcoming {
                Sense::click_and_drag()
            } else {
                Sense::click()
            };
            let slot = slot_of(index);
            (index, slot, ui.interact(slot, ui.id().with(("queue-row", index)), sense))
        })
        .collect();
    if let Some(current) = current {
        let seen = Id::new(("queue-scrolled", heading));
        let playing = &queue[current].video_id;
        if ui.data(|data| data.get_temp::<String>(seen)).as_ref() != Some(playing) {
            ui.data_mut(|data| data.insert_temp(seen, playing.clone()));
            ui.scroll_to_rect(slot_of(current), Some(Align::TOP));
        }
    }
    let carried = rows
        .iter()
        .find(|(.., row)| row.dragged() || row.drag_stopped())
        .map(|(index, ..)| *index);
    if let Some((index, slot, _)) = rows.iter().find(|(.., row)| row.drag_started())
        && let Some(pointer) = pointer
    {
        ui.data_mut(|data| {
            data.insert_temp(grab, pointer.y - slot.top());
            data.insert_temp(carrying, *index);
        });
    }
    if rows.iter().any(|(.., row)| row.drag_stopped()) || (held_index.is_some() && carried.is_none()) {
        ui.data_mut(|data| data.remove_temp::<usize>(carrying));
    }
    let held = ui.data(|data| data.get_temp::<f32>(grab)).unwrap_or(QUEUE_ROW / 2.0);
    let moving = carried.zip(pointer).filter(|_| upcoming < count).map(|(from, pointer)| {
        let lifted = pointer.y - held;
        let first = slot_of(upcoming).top();
        let over = ((lifted + QUEUE_ROW / 2.0 - first) / QUEUE_ROW).floor().max(0.0) as usize;
        (from, (upcoming + over).min(count - 1), lifted)
    });
    let glide = if moving.is_some() { 0.12 } else { 0.0 };
    for (index, slot, response) in &rows {
        let (index, slot) = (*index, *slot);
        let item = &queue[index];
        let aside = match moving {
            Some((from, to, _)) if from < index && index <= to => -QUEUE_ROW,
            Some((from, to, _)) if to <= index && index < from => QUEUE_ROW,
            _ => 0.0,
        };
        let aside = ui.ctx().animate_value_with_time(response.id.with("aside"), aside, glide);
        let slot = slot.translate(vec2(0.0, aside));
        if moving.is_some_and(|(from, ..)| from == index) || !ui.is_rect_visible(slot) {
            continue;
        }
        let hover = hover_of(ui, response);
        let is_current = current == Some(index);
        let mut row = ui.new_child(UiBuilder::new().id_salt(index).max_rect(slot));
        if index < upcoming && !is_current {
            row.set_opacity(0.55);
        }
        if is_current {
            ui.painter().rect_filled(
                slot.expand2(vec2(8.0, 0.0)),
                ROW_RADIUS,
                theme().accent.gamma_multiply(0.14 + 0.08 * hover),
            );
        }
        let ink = if is_current { playing_ink() } else { theme().text };
        let (below, width) = queue_row(&row, &app.art, app.saved.covers.of(item), &item.title, slot, hover, ink);
        if is_current {
            ui.painter().rect_filled(queue_cover(slot), 5.0, shade(0.6));
            bars(ui, queue_cover(slot).center(), false);
        } else {
            cue(&row, queue_cover(slot), hover);
        }
        byline(&row, out, item, response.id.with("artist"), below, sans(12.5), width);
        describe(response, &item.title);
        if hover > 0.0 && !is_current {
            let close = Rect::from_center_size(pos2(slot.right() - 12.0, slot.center().y), Vec2::splat(28.0));
            let tone = MUTED.gamma_multiply(hover);
            if icon_button(
                ui,
                close,
                response.id.with("remove"),
                icon::X,
                glyph(13.0),
                tone,
                "Remove from queue",
            )
            .clicked()
            {
                out.push(Action::Remove(index));
            }
        }
        if response.clicked() && !is_current {
            out.push(Action::Jump(index));
        }
    }

    let Some((from, to, lifted)) = moving else { return true };
    let slot = slot_of(from);
    let Some((.., response)) = rows.iter().find(|(index, ..)| *index == from) else {
        return true;
    };
    if response.drag_stopped() {
        let gap = if to > from { to + 1 } else { to };
        out.push(Action::Move(from, gap));
        return true;
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    let lifted = slot.translate(vec2(0.0, lifted - slot.top()));
    let plate = lifted.expand2(vec2(8.0, 0.0));
    let layer = egui::LayerId::new(egui::Order::Tooltip, grab);
    let ghost = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(lifted));
    let shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: shade(0.5),
    };
    ghost.painter().add(shadow.as_shape(plate, ROW_RADIUS));
    ghost.painter().rect_filled(plate, ROW_RADIUS, theme().floating);
    let item = &queue[from];
    let (below, width) = queue_row(&ghost, &app.art, app.saved.covers.of(item), &item.title, lifted, 0.0, theme().text);
    label(&ghost, below, Align2::LEFT_CENTER, &item.subtitle, sans(12.5), MUTED, width);
    true
}

fn now_playing(app: &App, ui: &mut Ui, flow: Option<Flow>, out: &mut Vec<Action>) -> Color32 {
    let area = ui.max_rect();
    let Some(item) = app.now_playing() else { return theme().panel };
    let shown = entrance(ui, Id::new("now-playing"));
    ui.set_opacity(shown);
    let cover = app.saved.covers.of(item);
    let column = (area.width() * 0.32).clamp(320.0, 420.0);
    let stage = Rect::from_min_max(area.min, pos2(area.right() - column - 24.0, area.bottom()));
    let printed = theme().finish == Finish::Painted(Scene::Rain);
    let beside = printed && stage.width() >= PRINT_BESIDE_FROM;
    let largest = if beside { (stage.width() * 0.42).min(PRINT_ART) } else { STAGE_ART };
    let side = (stage.width() - 96.0).min(stage.height() - 230.0).clamp(120.0, largest);
    let tint = |size: f32| app.art.get(ui.ctx(), cover, size).map(|picture| picture.tint);
    let stage_tint = tint(side).or_else(|| tint(BAR_ART));
    let glow = mood(ui, "stage", stage_tint, theme().panel, STAGE_LUMINANCE);
    let halo = mood(ui, "stage-halo", stage_tint, theme().panel, WASH_LUMINANCE);
    if !painted() {
        wash(ui.painter(), area, glow, theme().panel);
        currents(ui.painter(), area, flow);
    }

    let strip = Rect::from_min_max(
        pos2(stage.left() + 36.0, stage.bottom() - (stage.height() * 0.45).min(300.0)),
        pos2(stage.right() - 12.0, stage.bottom() - 8.0),
    );
    visualizer(app, ui, strip, 0.4);

    let close = Rect::from_center_size(area.min + vec2(44.0, 42.0), Vec2::splat(38.0));
    if icon_button(ui, close, Id::new("stage-close"), icon::CARET_DOWN, glyph(19.0), MUTED, "Collapse").clicked() {
        out.push(Action::Expand(false));
    }

    let text_width = if beside {
        stage.width() - side - 48.0 - PRINT_GAP - 24.0
    } else {
        (stage.width() - 64.0).min(side.max(440.0))
    };
    let centered = |text: &str, font: FontId, color: Color32, rows: usize| {
        let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.halign = if beside { Align::Min } else { Align::Center };
        job.wrap = TextWrapping {
            max_width: text_width,
            max_rows: rows,
            break_anywhere: false,
            overflow_character: Some('…'),
        };
        ui.painter().layout_job(job)
    };
    let artist = centered(&item.subtitle, sans(16.0), MUTED, 1);
    let room = stage.height() - side - artist.size().y - 110.0;
    let title = headline(ui, &item.title, text_width, room, |size| {
        centered(&item.title, display(size), theme().text, 2)
    });
    let block = side + 30.0 + title.size().y + 8.0 + artist.size().y;
    let top = (stage.center().y - block / 2.0).max(stage.top() + 56.0);
    let art = if beside {
        Rect::from_min_size(pos2(stage.left() + 48.0, stage.center().y - side / 2.0 - 12.0), Vec2::splat(side))
    } else {
        Rect::from_min_size(pos2(stage.center().x - side / 2.0, top), Vec2::splat(side))
    };
    let shadow = Shadow {
        offset: [0, 22],
        blur: 56,
        spread: 0,
        color: shade(0.45),
    };
    let aura = Shadow {
        offset: [0, 0],
        blur: 255,
        spread: 60,
        color: halo,
    };
    if !painted() {
        ui.painter().add(aura.as_shape(art, theme().radius));
    }
    ui.painter().add(shadow.as_shape(art, theme().radius));
    if printed {
        print(ui, app.art.get(ui.ctx(), cover, side).map(|picture| picture.id), art);
    } else {
        artwork(ui, &app.art, cover, art, theme().radius);
    }
    let below = if beside {
        art.bottom() - artist.size().y - 8.0 - title.size().y
    } else {
        art.bottom() + if printed { 58.0 } else { 30.0 }
    };
    let lower = below + title.size().y + 8.0;
    let across = if beside { art.right() + PRINT_GAP } else { stage.center().x };
    ui.painter().galley(pos2(across, below), title, theme().text);
    let origin = pos2(across, lower);
    ui.painter().galley(origin, artist.clone(), MUTED);
    artist_links(ui, out, item, Id::new("stage-artist"), origin, &artist, &item.subtitle);

    let card = Rect::from_min_max(
        pos2(stage.right(), area.top() + 24.0),
        pos2(area.right() - 24.0, area.bottom() - 12.0),
    );
    card_pane(ui.painter(), card, |_| shade(0.28));
    let lyrics = app.saved.lyrics_open;
    let mut at = card.min + vec2(14.0, 14.0);
    for (text, shows_lyrics) in [("Queue", false), ("Lyrics", true)] {
        let tab = tab(ui, at, text, lyrics == shows_lyrics);
        if tab.clicked() {
            out.push(Action::ShowLyrics(shows_lyrics));
        }
        at.x = tab.rect.right() + 6.0;
    }
    let body = Rect::from_min_max(pos2(card.left(), card.top() + 56.0), card.max);
    let side = if lyrics { 24 } else { 20 };
    let margin = Margin {
        left: side,
        right: side,
        top: 6,
        bottom: 14,
    };
    ui.data_mut(|data| data.insert_temp(Id::new("lyrics-body"), body));
    let mut list = ui.new_child(UiBuilder::new().id_salt("stage-card").max_rect(body));
    egui::ScrollArea::vertical()
        .id_salt(lyrics)
        .auto_shrink(false)
        .show(&mut list, |ui| {
            Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if lyrics {
                    lyrics_view(app, ui, out);
                } else if !queue_rows(app, ui, false, out) {
                    message(ui, icon::QUEUE, "Nothing queued", "Songs you add line up here.");
                }
            });
        });
    if painted() {
        return caption(&theme());
    }
    theme().panel.lerp_to_gamma(glow, shown)
}

fn print(ui: &Ui, picture: Option<egui::TextureId>, art: Rect) {
    let paper = Rect::from_min_max(art.min - Vec2::splat(12.0), art.max + vec2(12.0, 42.0));
    let turn = egui::emath::Rot2::from_angle(PRINT_LEAN);
    let turned = |at: Pos2| art.center() + turn * (at - art.center());
    let sheet = rgb(0xE9DFCF);
    let corners = [paper.left_top(), paper.right_top(), paper.right_bottom(), paper.left_bottom()].map(turned);
    ui.painter().add(Shape::convex_polygon(corners.to_vec(), sheet, Stroke::NONE));
    match picture {
        Some(picture) => scene::turned(ui.painter(), picture, art, Vec2::splat(0.5), PRINT_LEAN, Color32::WHITE),
        None => {
            let corners = [art.left_top(), art.right_top(), art.right_bottom(), art.left_bottom()].map(turned);
            ui.painter()
                .add(Shape::convex_polygon(corners.to_vec(), theme().raised, Stroke::NONE));
        }
    }
    let window = art.expand(0.6);
    let edge = [window.left_top(), window.right_top(), window.right_bottom(), window.left_bottom()].map(turned);
    ui.painter().add(Shape::closed_line(edge.to_vec(), Stroke::new(1.6, sheet)));
}

fn player_bar(app: &App, ui: &mut Ui, out: &mut Vec<Action>) -> Scrub {
    let bar = ui.max_rect();
    let mid = bar.center().y + 8.0;
    let duration = app.player.duration_ms();
    let item = app.now_playing();
    let cover = item.map(|item| app.saved.covers.of(item));
    let tint = cover
        .and_then(|cover| app.art.get(ui.ctx(), cover, BAR_ART))
        .map(|picture| picture.tint);
    let near = mood(ui, "bar-cover", tint, theme().bar, WASH_LUMINANCE).lerp_to_gamma(theme().bar, theme().calm);
    card_pane(ui.painter(), bar, |at| near.lerp_to_gamma(theme().bar, (at.x * 1.8).min(1.0)));
    if !app.expanded {
        let strip = Rect::from_min_max(
            pos2(bar.left() + 24.0, bar.top() + 26.0),
            pos2(bar.right() - 24.0, bar.bottom() - 6.0),
        );
        visualizer(app, ui, strip, 0.2);
    }
    let backdrop = ui.interact(bar, Id::new("bar-backdrop"), Sense::CLICK);
    if backdrop.clicked() && item.is_some() {
        out.push(Action::Expand(!app.expanded));
    }

    let rail = Rect::from_min_max(bar.min + SCRUB_INSET, pos2(bar.right() - SCRUB_INSET.x, bar.bottom()));
    let zone = Rect::from_min_size(rail.min - vec2(0.0, 7.0), vec2(rail.width(), 14.0));
    let sense = if duration > 0 { Sense::click_and_drag() } else { Sense::hover() };
    let scrubber = ui.interact(zone, Id::new("scrubber"), sense);
    if duration > 0 {
        point_at(&scrubber);
    }
    let fraction_at = |pointer: Pos2| ((pointer.x - rail.left()) / rail.width()).clamp(0.0, 1.0);
    let pointed = scrubber.interact_pointer_pos().map(fraction_at);
    let aimed = pointed.or(scrubber.hover_pos().map(fraction_at)).filter(|_| duration > 0);
    let mut position = app.player.position_ms().min(duration);
    if let (true, Some(fraction)) = (scrubber.dragged() || scrubber.is_pointer_button_down_on(), pointed) {
        position = (fraction * duration as f32) as u64;
    }
    if let (true, Some(fraction)) = (scrubber.clicked() || scrubber.drag_stopped(), pointed) {
        out.push(Action::Seek((fraction * duration as f32) as u64));
    }
    let steps = arrow_steps(ui, &scrubber);
    if steps != 0 && duration > 0 {
        out.push(Action::Seek(position.saturating_add_signed(steps * SEEK_STEP_MS).min(duration)));
    }
    scrubber.widget_info(|| WidgetInfo::slider(duration > 0, position as f64 / 1000.0, "Seek"));
    let scrub = Scrub {
        bar: rail,
        idle: item.is_none(),
        played: if duration > 0 { position as f32 / duration as f32 } else { 0.0 },
        buffered: if item.is_some() { app.player.buffered() } else { 0.0 },
        hover: ui.ctx().animate_bool_with_time(
            scrubber.id,
            duration > 0 && (scrubber.hovered() || scrubber.dragged() || scrubber.has_focus()),
            HOVER_TIME,
        ),
        aim: aimed.map(|fraction| (fraction, (fraction * duration as f32) as u64)),
    };

    match item {
        Some(item) => {
            let art = Rect::from_min_size(pos2(bar.left() + BAR_MARGIN, mid - BAR_ART / 2.0), Vec2::splat(BAR_ART));
            artwork(ui, &app.art, app.saved.covers.of(item), art, ART_RADIUS);
            let left = art.right() + 16.0;
            let width = (bar.center().x - 142.0 - left - 112.0).max(60.0);
            let title = label(
                ui,
                pos2(left, mid - 11.0),
                Align2::LEFT_CENTER,
                &item.title,
                display(20.0),
                theme().text,
                width,
            );
            let reach = left + fit(ui, &item.subtitle, sans(12.5), MUTED, width, 1).size().x;
            let zone = Rect::from_min_max(art.min, pos2(title.right().max(reach), art.bottom()));
            let open = ui.interact(zone, Id::new("bar-now-playing"), Sense::click());
            let lift = hover_of(ui, &open);
            let symbol = if app.expanded { icon::CARET_DOWN } else { icon::CARET_UP };
            ui.painter().rect_filled(art, ART_RADIUS, shade(0.55 * lift));
            ui.painter().text(
                art.center(),
                Align2::CENTER_CENTER,
                symbol,
                glyph(20.0),
                theme().text.gamma_multiply(lift),
            );
            focus_ring(ui, &open, art, ART_RADIUS);
            describe(&open, "Now playing");
            if open.clicked() {
                out.push(Action::Expand(!app.expanded));
            }
            let below = pos2(left, mid + 12.0);
            let artist = byline(ui, out, item, Id::new("bar-artist"), below, sans(12.5), width);
            let liked = app.saved.liked.iter().any(|liked| liked.video_id == item.video_id);
            let slot = Rect::from_center_size(pos2(title.right().max(artist.right()) + 26.0, mid), Vec2::splat(34.0));
            let (font, color, hint) = if liked {
                (solid(17.0), theme().accent, "Remove from Liked songs")
            } else {
                (glyph(17.0), MUTED, "Add to Liked songs")
            };
            if icon_button(ui, slot, Id::new("bar-like"), icon::HEART, font, color, hint).clicked() {
                out.push(Action::Like(item.clone()));
            }
            let down = Rect::from_center_size(pos2(slot.center().x + 34.0, mid), Vec2::splat(34.0));
            let (font, color, hint) = if app.is_disliked(item) {
                (solid(17.0), theme().accent, "Remove dislike")
            } else {
                (glyph(17.0), MUTED, "Dislike")
            };
            if icon_button(ui, down, Id::new("bar-dislike"), icon::THUMBS_DOWN, font, color, hint).clicked() {
                out.push(Action::Dislike(item.clone()));
            }
            let share = Rect::from_center_size(pos2(down.center().x + 34.0, mid), Vec2::splat(34.0));
            if icon_button(
                ui,
                share,
                Id::new("bar-share"),
                icon::SHARE_NETWORK,
                glyph(16.0),
                MUTED,
                "Copy playback URL",
            )
            .clicked()
            {
                out.push(Action::Share(item.clone()));
            }
        }
        None => {
            let middle = pos2(bar.left() + BAR_MARGIN + BAR_ART / 2.0, mid);
            mark(ui, middle, BAR_ART / 2.0 - 4.0, 0.45);
            let left = middle.x + BAR_ART / 2.0 + 16.0;
            let width = (bar.center().x - 170.0 - left).max(60.0);
            label(
                ui,
                pos2(left, mid - 11.0),
                Align2::LEFT_CENTER,
                "Nothing playing",
                display(20.0),
                MUTED,
                width,
            );
            label(
                ui,
                pos2(left, mid + 12.0),
                Align2::LEFT_CENTER,
                "Pick a cover to start",
                sans(12.5),
                FAINT,
                width,
            );
        }
    }

    let center = pos2(bar.center().x, mid);
    let active = item.is_some();
    let play = Rect::from_center_size(center, Vec2::splat(46.0));
    let sense = if active { Sense::click() } else { Sense::hover() };
    let toggle = ui.interact(play, Id::new("bar-play"), sense);
    let lift = if active { hover_of(ui, &toggle) } else { 0.0 };
    let failed = app.player.failed() && !app.player.loading();
    let busy = app.player.loading() && app.playing();
    let symbol = if busy {
        ""
    } else if failed {
        icon::ARROW_CLOCKWISE
    } else if app.playing() {
        icon::PAUSE
    } else {
        icon::PLAY
    };
    if active {
        let radius = (22.0 + lift) * press(ui, &toggle);
        let shadow = Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: shade(0.4),
        };
        let plate = Rect::from_center_size(center, Vec2::splat(2.0 * radius));
        ui.painter().add(shadow.as_shape(plate, radius));
        play_disc(ui, center, radius, symbol, lift, 1.0);
        focus_ring(ui, &toggle, plate.expand(3.0), radius + 3.0);
    } else {
        ui.painter().circle(center, 22.0, veil(0.03), Stroke::new(1.0, veil(0.1)));
        ui.painter()
            .text(center, Align2::CENTER_CENTER, symbol, solid(19.0), FAINT.gamma_multiply(0.75));
    }
    if busy {
        egui::Spinner::new()
            .color(theme().on_accent)
            .paint_at(ui, Rect::from_center_size(center, Vec2::splat(18.0)));
    }
    let name = if failed {
        "Could not play. Try again"
    } else if app.playing() {
        "Pause"
    } else {
        "Play"
    };
    if active {
        describe(&toggle, name);
        if toggle.on_hover_text(name).clicked() {
            out.push(Action::Toggle);
        }
    } else {
        toggle.widget_info(|| WidgetInfo::labeled(WidgetType::Button, false, name));
    }
    let around = |offset: f32, size: f32| Rect::from_center_size(center + vec2(offset, 0.0), Vec2::splat(size));
    for (offset, id, symbol, hint, action) in [
        (-56.0, "bar-previous", icon::SKIP_BACK, "Previous", Action::Previous),
        (56.0, "bar-next", icon::SKIP_FORWARD, "Next", Action::Next),
    ] {
        let slot = around(offset, 36.0);
        if !active {
            let response = ui.interact(slot, Id::new(id), Sense::hover());
            ui.painter().text(
                slot.center(),
                Align2::CENTER_CENTER,
                symbol,
                solid(18.0),
                FAINT.gamma_multiply(0.75),
            );
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, false, hint));
        } else if icon_button(ui, slot, Id::new(id), symbol, solid(18.0), theme().text, hint).clicked() {
            out.push(action);
        }
    }
    let shuffle = if app.saved.shuffle { theme().accent } else { MUTED };
    if icon_button(
        ui,
        around(-104.0, 34.0),
        Id::new("bar-shuffle"),
        icon::SHUFFLE,
        glyph(17.0),
        shuffle,
        if app.saved.plugins.smart_shuffle {
            "Smart shuffle"
        } else {
            "Shuffle"
        },
    )
    .clicked()
    {
        out.push(Action::ToggleShuffle);
    }
    engaged(ui, around(-104.0, 34.0), app.saved.shuffle);
    let (symbol, repeat, hint) = match app.saved.repeat {
        Repeat::Off => (icon::REPEAT, MUTED, "Repeat"),
        Repeat::All => (icon::REPEAT, theme().accent, "Repeat one"),
        Repeat::One => (icon::REPEAT_ONCE, theme().accent, "Stop repeating"),
    };
    if icon_button(ui, around(104.0, 34.0), Id::new("bar-repeat"), symbol, glyph(17.0), repeat, hint).clicked() {
        out.push(Action::CycleRepeat);
    }
    engaged(ui, around(104.0, 34.0), app.saved.repeat != Repeat::Off);

    let mut right = bar.right() - BAR_MARGIN - 2.0;
    let volume = app.saved.volume;
    let track = Rect::from_min_max(pos2(right - VOLUME_WIDTH, mid - 10.0), pos2(right, mid + 10.0));
    let slider = ui.interact(track, Id::new("bar-volume"), Sense::click_and_drag());
    point_at(&slider);
    let grip = ui
        .ctx()
        .animate_bool_with_time(slider.id, slider.hovered() || slider.dragged() || slider.has_focus(), HOVER_TIME);
    let nudged = app.volume_nudged.map_or(VOLUME_NUDGE_SHOWN, |at| at.elapsed());
    let shown = nudged < VOLUME_NUDGE_SHOWN;
    if shown {
        ui.ctx().request_repaint_after(VOLUME_NUDGE_SHOWN - nudged);
    }
    let grip = grip.max(ui.ctx().animate_bool_with_time(Id::new("volume-nudged"), shown, HOVER_TIME));
    let steps = arrow_steps(ui, &slider);
    if steps != 0 {
        out.push(Action::VolumePercent(steps as i32));
    }
    if let (true, Some(pointer)) = (
        slider.dragged() || slider.is_pointer_button_down_on(),
        slider.interact_pointer_pos(),
    ) {
        out.push(Action::Volume((pointer.x - track.left()) / track.width()));
    }
    let wheel = ui.input(|input| input.smooth_scroll_delta.y);
    if slider.hovered() && wheel != 0.0 {
        out.push(Action::Volume(volume + wheel * 0.002));
    }
    let line = Rect::from_center_size(track.center(), vec2(track.width(), 3.0 + grip));
    let level = Rect::from_min_size(line.min, vec2(line.width() * volume, line.height()));
    ui.painter().rect_filled(line, 2.0, veil(0.14));
    ui.painter().rect_filled(level, 2.0, MUTED.lerp_to_gamma(theme().accent, grip));
    playhead(ui.painter(), pos2(level.right(), mid), grip, theme().text);
    let percent = format!("{:.0}%", volume * 100.0);
    let tip = pos2(level.right(), mid - 16.0);
    value_bubble(ui.ctx(), Id::new("volume-level"), tip, percent, grip);
    slider.widget_info(|| WidgetInfo::slider(true, volume as f64, "Volume"));
    right -= VOLUME_WIDTH + 24.0;

    let symbol = if volume == 0.0 {
        icon::SPEAKER_X
    } else if volume < 0.5 {
        icon::SPEAKER_LOW
    } else {
        icon::SPEAKER_HIGH
    };
    if icon_button(
        ui,
        Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)),
        Id::new("bar-mute"),
        symbol,
        glyph(18.0),
        MUTED,
        "Mute",
    )
    .clicked()
    {
        out.push(Action::Mute);
    }
    right -= 38.0;
    let queue_open = app.queue_shown() && !queue_dismissed(ui.ctx());
    let queue = if queue_open { theme().accent } else { MUTED };
    if icon_button(
        ui,
        Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)),
        Id::new("bar-queue"),
        icon::QUEUE,
        glyph(18.0),
        queue,
        "Queue",
    )
    .clicked()
    {
        toggle_queue(ui.ctx(), out);
    }
    engaged(ui, Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)), queue_open);
    right -= 38.0;
    let singing = app.expanded && app.saved.lyrics_open;
    if icon_button(
        ui,
        Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)),
        Id::new("bar-lyrics"),
        icon::SUBTITLES,
        glyph(18.0),
        if singing { theme().accent } else { MUTED },
        "Lyrics",
    )
    .clicked()
    {
        out.push(Action::ShowLyrics(true));
        out.push(Action::Expand(!singing));
    }
    engaged(ui, Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0)), singing);
    right -= 38.0;
    let plugins = &app.saved.plugins;
    let (symbol, changed, tip) = match (plugins.slowed, plugins.nightcore) {
        (true, _) => (icon::WAVES, true, "Slowed + reverb (click for Nightcore)"),
        (_, true) => (icon::LIGHTNING, true, "Nightcore (click for normal speed)"),
        _ => (icon::WAVES, false, "Slowed + reverb"),
    };
    let slot = Rect::from_center_size(pos2(right, mid), Vec2::splat(34.0));
    let tone = if changed { theme().accent } else { MUTED };
    if icon_button(ui, slot, Id::new("bar-slowed"), symbol, glyph(18.0), tone, tip).clicked() {
        out.push(Action::Plugins(plugins.next_speed()));
    }
    engaged(ui, slot, changed);
    right = sleep_button(app, ui, right - 21.0, mid, out) - 13.0;
    if duration > 0 {
        let total = ui.painter().layout_no_wrap(format!("  /  {}", clock(duration)), sans(12.5), MUTED);
        let elapsed = ui.painter().layout_no_wrap(clock(position), medium(12.5), theme().text);
        let start = right - total.size().x - elapsed.size().x;
        if start > center.x + BAR_CENTER_CLEARANCE {
            let split = right - total.size().x;
            ui.painter()
                .galley(pos2(start, mid - elapsed.size().y / 2.0), elapsed, theme().text);
            ui.painter().galley(pos2(split, mid - total.size().y / 2.0), total, MUTED);
        }
    }
    scrub
}

fn engaged(ui: &Ui, slot: Rect, on: bool) {
    if on {
        ui.painter()
            .circle_filled(slot.center_bottom() - vec2(0.0, 3.5), 1.5, theme().accent);
    }
}

fn sleep_button(app: &App, ui: &mut Ui, edge: f32, mid: f32, out: &mut Vec<Action>) -> f32 {
    let minutes = app.sleep.minutes_left(Instant::now());
    let armed = app.sleep != Sleep::Off;
    let badge = minutes.map(|minutes| ui.painter().layout_no_wrap(minutes.to_string(), medium(12.5), theme().accent));
    let width = 34.0 + badge.as_ref().map_or(0.0, |badge| badge.size().x + 2.0);
    let slot = Rect::from_min_size(pos2(edge - width, mid - 17.0), vec2(width, 34.0));
    let response = ui.interact(slot, Id::new("bar-sleep"), Sense::click());
    let hover = hover_of(ui, &response);
    let squeeze = press(ui, &response);
    ui.painter().rect_filled(scaled(slot, squeeze), 17.0, veil(0.09 * hover));
    let tint = if armed {
        theme().accent
    } else {
        MUTED.lerp_to_gamma(theme().text, hover)
    };
    let symbol = if armed { icon::MOON_STARS } else { icon::MOON };
    pressed_symbol(ui, pos2(slot.left() + 17.0, mid), symbol, glyph(18.0), tint, squeeze);
    if let Some(badge) = badge {
        ui.painter()
            .galley(pos2(slot.left() + 31.0, mid - badge.size().y / 2.0), badge, theme().accent);
    }
    focus_ring(ui, &response, slot, 17.0);
    describe(&response, "Sleep timer");
    let response = response.on_hover_text("Sleep timer");
    egui::Popup::menu(&response).gap(8.0).align(egui::RectAlign::TOP_END).show(|ui| {
        ui.set_width(MENU_WIDTH);
        let mut choice = None;
        for minutes in SLEEP_MINUTES {
            if menu_row(ui, icon::TIMER, glyph(16.0), MUTED, &format!("{minutes} minutes")).clicked() {
                choice = Some(SleepChoice::Minutes(minutes));
            }
        }
        let at_end = app.sleep == Sleep::EndOfSong;
        let symbol = if at_end { icon::CHECK } else { icon::MUSIC_NOTE };
        if menu_row(
            ui,
            symbol,
            glyph(16.0),
            if at_end { theme().accent } else { MUTED },
            "End of this song",
        )
        .clicked()
        {
            choice = Some(SleepChoice::EndOfSong);
        }
        if armed {
            menu_divider(ui);
            if menu_row(ui, icon::X, glyph(16.0), MUTED, "Turn off").clicked() {
                choice = Some(SleepChoice::Off);
            }
        }
        if let Some(choice) = choice {
            out.push(Action::Sleep(choice));
            ui.close();
        }
    });
    slot.left() - 4.0
}

fn paint_scrubber(ctx: &egui::Context, scrub: &Scrub) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    if scrub.idle {
        let rail = Rect::from_center_size(scrub.bar.center_top(), vec2(scrub.bar.width(), 4.0));
        painter.rect_filled(rail, 2.0, veil(0.08));
        return;
    }
    let height = 4.0 + 2.0 * scrub.hover;
    let across = |fraction: f32| scrub.bar.left() + scrub.bar.width() * fraction;
    let span = |from: f32, to: f32| {
        Rect::from_min_max(
            pos2(across(from), scrub.bar.top() - height / 2.0),
            pos2(across(to), scrub.bar.top() + height / 2.0),
        )
    };
    painter.rect_filled(span(0.0, 1.0), height / 2.0, theme().track);
    painter.rect_filled(span(0.0, scrub.buffered), height / 2.0, theme().track_buffered);
    if let Some((aim, _)) = scrub.aim.filter(|(aim, _)| *aim > scrub.played) {
        painter.rect_filled(span(scrub.played, aim), height / 2.0, veil(0.18 * scrub.hover));
    }
    let played = span(0.0, scrub.played);
    if played.width() > height {
        rounded(&painter, played, [height / 2.0; 4], |at| tide(at.x));
    }
    let room = scrub.bar.x_range().shrink(PLAYHEAD_HELD / 2.0);
    playhead(
        &painter,
        pos2(room.clamp(across(scrub.played)), scrub.bar.top()),
        scrub.hover,
        theme().text,
    );

    let Some((fraction, ms)) = scrub.aim else { return };
    let tip = pos2(across(fraction), scrub.bar.top() - 14.0);
    value_bubble(ctx, Id::new("scrub-time"), tip, clock(ms), scrub.hover);
}

fn notice(app: &App, ctx: &egui::Context, out: &mut Vec<Action>) {
    let Some(notice) = &app.notice else { return };
    egui::Area::new(Id::new("notice"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -(BAR_HEIGHT + 22.0)))
        .interactable(notice.action.is_some())
        .show(ctx, |ui| {
            let text = fit(ui, &notice.text, medium(13.5), theme().panel, 420.0, 2);
            let button = notice
                .action
                .as_ref()
                .map(|(name, _)| fit(ui, name, bold(13.0), theme().text, 160.0, 1));
            let button_width = button.as_ref().map_or(0.0, |name| name.size().x + 28.0 + 14.0);
            let height = (text.size().y + 24.0).max(44.0);
            let (toast, _) = ui.allocate_exact_size(vec2(20.0 + text.size().x + button_width + 20.0, height), Sense::hover());
            ui.painter().rect_filled(toast, 22.0, theme().text);
            ui.painter().galley(
                pos2(toast.left() + 20.0, toast.center().y - text.size().y / 2.0),
                text,
                theme().panel,
            );
            let (Some(name), Some((hint, action))) = (button, &notice.action) else {
                return;
            };
            let slot = Rect::from_min_max(
                pos2(toast.right() - 8.0 - name.size().x - 28.0, toast.center().y - 15.0),
                pos2(toast.right() - 8.0, toast.center().y + 15.0),
            );
            let response = ui.interact(slot, Id::new("notice-action"), Sense::click());
            let hover = hover_of(ui, &response);
            ui.painter()
                .rect_filled(slot, 15.0, theme().panel.lerp_to_gamma(theme().accent, hover));
            let ink = theme().text.lerp_to_gamma(theme().on_accent, hover);
            ui.painter()
                .galley_with_override_text_color(slot.center() - name.size() / 2.0, name, ink);
            describe(&response, hint);
            if response.clicked() {
                out.push(action.clone());
            }
        });
}

fn release_notes(app: &App, ctx: &egui::Context, out: &mut Vec<Action>) {
    if app.notes.is_empty() || app.expanded {
        return;
    }
    egui::Area::new(Id::new("release-notes"))
        .order(egui::Order::Foreground)
        .anchor(Align2::LEFT_BOTTOM, vec2(12.0, -(BAR_HEIGHT + ACCOUNT_HEIGHT + 8.0)))
        .show(ctx, |ui| {
            Frame::new()
                .fill(theme().floating)
                .stroke(Stroke::new(1.0, veil(0.1)))
                .corner_radius(12)
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(NOTES_WIDTH);
                    let (head, _) = ui.allocate_exact_size(vec2(NOTES_WIDTH, 24.0), Sense::hover());
                    let title = format!("What's new in {VERSION}");
                    label(
                        ui,
                        head.left_center(),
                        Align2::LEFT_CENTER,
                        &title,
                        bold(14.0),
                        theme().text,
                        NOTES_WIDTH - 32.0,
                    );
                    let slot = Rect::from_center_size(pos2(head.right() - 10.0, head.center().y), Vec2::splat(28.0));
                    if icon_button(ui, slot, Id::new("release-notes-close"), icon::X, glyph(14.0), MUTED, "Close").clicked() {
                        out.push(Action::CloseNotes);
                    }
                    ui.add_space(6.0);
                    for note in &app.notes {
                        paragraph(ui, &format!("•  {note}"), sans(13.0), MUTED, 3);
                        ui.add_space(4.0);
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_stay_out_of_sight_when_a_page_opens_quickly() {
        assert_eq!((patience(0.0), patience(SKELETON_AFTER)), (0.0, 0.0));
        assert!((patience(SKELETON_AFTER + SKELETON_FADE / 2.0) - 0.5).abs() < 1e-3);
        assert_eq!(patience(2.0), 1.0);
    }

    #[test]
    fn a_second_window_keeps_the_font_atlas_of_the_first() {
        let ctx = egui::Context::default();
        install(&ctx);
        let input = || egui::RawInput {
            max_texture_side: Some(16384),
            ..Default::default()
        };
        let _ = ctx.run(input(), |_| {});
        let mut second = input();
        second.viewport_id = egui::ViewportId::from_hash_of("second");
        second.viewports.insert(second.viewport_id, Default::default());
        let _ = ctx.run(second, |ctx| assert_eq!(ctx.input(|input| input.max_texture_side), FONT_ATLAS_SIDE));
        assert_eq!(ctx.fonts(|fonts| fonts.font_image_size()[0]), FONT_ATLAS_SIDE);
    }

    #[test]
    fn lyric_heights_are_measured_again_for_another_translation_language() {
        let turkish = lyric_heights_key(Some("song"), 320, false, Some("TR"), 40);
        assert_ne!(turkish, lyric_heights_key(Some("song"), 320, false, Some("DE"), 40));
        assert_ne!(turkish, lyric_heights_key(Some("song"), 320, false, None, 40));
    }

    #[test]
    fn the_overlay_shrinks_with_what_it_hides() {
        let full = overlay_height(OVERLAY_ROWS, true);
        let no_controls = overlay_height(OVERLAY_ROWS, false);
        let no_queue = overlay_height(0, true);
        let compact = overlay_height(0, false);
        assert!(compact < no_controls && compact < no_queue);
        assert!(no_controls < full && no_queue < full);
        assert_eq!(compact, overlay_base_height(false));
    }

    #[test]
    fn links_only_the_album_name_at_the_end_of_the_extra_column() {
        assert_eq!(album_span("458M plays • Ölürüm Sana", 24), Some(13..24));
        assert_eq!(album_span("Adımı Kalbine Yaz", 17), Some(0..17));
        assert_eq!(album_span("458M plays • Ölürüm Sana", 18), Some(13..17));
        assert_eq!(album_span("458M plays • Ölürüm Sana", 13), None);
        assert_eq!(album_span("458M plays • Ölürüm Sana", 8), None);
        assert_eq!(album_span("", 0), None);
    }

    #[test]
    fn links_each_artist_name_to_its_own_page() {
        let credit = |name: &str, id: &str| (name.to_owned(), id.to_owned());
        let mut song = Item {
            subtitle: "Çağrı Sinci, Şehinşah & Çağrı Sinci Jr • 4.9M plays".to_owned(),
            artists: vec![
                credit("Çağrı Sinci", "UC1"),
                credit("Şehinşah", "UC2"),
                credit("Çağrı Sinci Jr", "UC3"),
            ],
            ..Item::default()
        };
        let line = song.subtitle.clone();
        assert_eq!(artist_spans(&song, &line), [(0..11, "UC1"), (13..21, "UC2"), (24..38, "UC3")]);

        song.artists = vec![credit("Çağrı Sinci Jr", "UC3"), credit("Şehinşah", "UC2"), credit("Nobody", "UC9")];
        assert_eq!(artist_spans(&song, &line), [(24..38, "UC3"), (13..21, "UC2")]);

        song.artists.clear();
        assert!(artist_spans(&song, &line).is_empty());
        song.artist_id = "UC1".to_owned();
        assert_eq!(artist_spans(&song, &line), [(0..51, "UC1")]);
    }

    #[test]
    fn a_drop_among_filtered_rows_targets_the_real_root_position() {
        let make = |id: &str, title: &str| crate::ytm::Item {
            browse_id: id.to_owned(),
            title: title.to_owned(),
            subtitle: "Playlist".to_owned(),
            ..crate::ytm::Item::default()
        };
        let items = [
            make("VL0", "red"),
            make("VL1", "blue one"),
            make("VL2", "green"),
            make("VL3", "blue two"),
        ];
        let mut layout = crate::library::SidebarLayout::default();
        for item in &items {
            layout.pin_item(item);
        }
        let catalog = Catalog::build(&items, &[]);
        let slots = layout.visible_slots(&catalog, "blue", None);
        assert_eq!(slots.len(), 2);
        let rects = vec![
            Rect::from_min_size(pos2(0.0, 0.0), vec2(220.0, 50.0)),
            Rect::from_min_size(pos2(0.0, 50.0), vec2(220.0, 50.0)),
        ];
        let (target, ..) = sidebar_drop_target(&slots, &rects, 1, 10.0);
        assert_eq!(target, DropTarget::Root(1));
        layout.reorder(&slots[1], target, &catalog);
        let order: Vec<String> = layout
            .visible_slots(&catalog, "", None)
            .into_iter()
            .filter_map(|slot| match slot {
                SidebarSlot::RootItem { browse_id, .. } => Some(browse_id),
                _ => None,
            })
            .collect();
        assert_eq!(order, ["VL0", "VL3", "VL1", "VL2"]);
    }

    fn folder_drop_fixture(open: bool) -> (crate::library::SidebarLayout, Catalog, String) {
        let make = |id: &str| crate::ytm::Item {
            browse_id: id.to_owned(),
            title: id.to_owned(),
            subtitle: "Playlist".to_owned(),
            ..crate::ytm::Item::default()
        };
        let items = [make("VLa"), make("VLb"), make("VLc")];
        let mut layout = crate::library::SidebarLayout::default();
        let folder = layout.create_folder("Mix");
        layout.add_to_folder(&folder, &items[0]);
        layout.add_to_folder(&folder, &items[1]);
        layout.pin_item(&items[2]);
        layout.folders[0].open = open;
        (layout, Catalog::build(&items, &[]), folder)
    }

    fn drop_at(pointer_y: f32, open: bool) -> (Vec<String>, DropTarget, bool) {
        let (mut layout, catalog, folder) = folder_drop_fixture(open);
        let slots = layout.visible_slots(&catalog, "", None);
        let rects: Vec<Rect> = (0..slots.len())
            .map(|index| Rect::from_min_size(pos2(0.0, 36.0 * index as f32), vec2(220.0, 36.0)))
            .collect();
        let from = slots.len() - 1;
        let (target, ..) = sidebar_drop_target(&slots, &rects, from, pointer_y);
        layout.reorder(&slots[from], target.clone(), &catalog);
        let folder = layout.folder(&folder).unwrap();
        (folder.items.clone(), target, folder.open)
    }

    #[test]
    fn dropping_on_the_folder_header_appends_and_dropping_on_an_indicator_inserts_there() {
        let (items, target, _) = drop_at(18.0, true);
        assert!(matches!(target, DropTarget::IntoFolder(_)));
        assert_eq!(items, ["VLa", "VLb", "VLc"]);

        let (items, target, _) = drop_at(34.0, true);
        assert!(matches!(target, DropTarget::InFolder(_, 0)));
        assert_eq!(items, ["VLc", "VLa", "VLb"]);

        let (items, target, _) = drop_at(70.0, true);
        assert!(matches!(target, DropTarget::InFolder(_, 1)));
        assert_eq!(items, ["VLa", "VLc", "VLb"]);

        let (items, target, _) = drop_at(106.0, true);
        assert!(matches!(target, DropTarget::InFolder(_, 2)));
        assert_eq!(items, ["VLa", "VLb", "VLc"]);
    }

    #[test]
    fn dropping_on_a_collapsed_folder_appends_and_opens_it_while_its_lower_edge_stays_outside() {
        let (items, target, open) = drop_at(18.0, false);
        assert!(matches!(target, DropTarget::IntoFolder(_)));
        assert_eq!(items, ["VLa", "VLb", "VLc"]);
        assert!(open);

        let (items, target, open) = drop_at(34.0, false);
        assert!(matches!(target, DropTarget::Root(_)));
        assert_eq!(items, ["VLa", "VLb"]);
        assert!(!open);
    }

    #[test]
    fn chip_text_is_centered_on_whole_pixels_and_sits_a_hair_above_the_row_middle() {
        for scale in [1.0_f32, 1.25, 1.5, 2.0] {
            let origin = centered_text_origin(pos2(100.3, 50.6), vec2(41.7, 15.0), scale);
            assert!(((origin.x * scale).fract()).abs() < 1e-3 || ((origin.x * scale).fract() - 1.0).abs() < 1e-3);
            assert!(((origin.y * scale).fract()).abs() < 1e-3 || ((origin.y * scale).fract() - 1.0).abs() < 1e-3);
            let middle = origin.y + 7.5;
            assert!(middle <= 50.6 + 0.5 / scale && middle >= 50.6 - 1.0 - 0.5 / scale);
            assert!((origin.x + 41.7 / 2.0 - 100.3).abs() <= 0.5 / scale + 1e-3);
        }
    }

    #[test]
    fn keeps_the_now_playing_tint_dark_enough_for_white_text() {
        let contrast = |ink: Color32, paper: Color32| (luminance(ink) + 0.05) / (luminance(paper) + 0.05);
        let pale = rgb(0x86917F);
        assert!(contrast(THEMES[1].text, pale) < 3.0);
        let tint = dimmed(pale, STAGE_LUMINANCE);
        assert!(contrast(theme().text, tint) > 4.5);
        assert!(tint.g() > tint.r() && tint.r() > tint.b());
        assert_eq!(dimmed(theme().panel, STAGE_LUMINANCE), theme().panel);
    }

    #[test]
    fn the_title_bar_stays_dark_enough_for_its_text() {
        for look in &THEMES {
            let contrast = (luminance(look.text) + 0.05) / (luminance(caption(look)) + 0.05);
            assert!(contrast >= 7.0, "{} {contrast}", look.name);
        }
    }

    #[test]
    fn text_stays_readable_over_the_brightest_part_of_every_scene() {
        let over = |back: Color32, front: Color32, share: f32| back.lerp_to_gamma(front, share);
        for look in &THEMES {
            let Finish::Painted(scene) = look.finish else { continue };
            let small = image::load_from_memory(scene.thumbnail())
                .unwrap()
                .thumbnail_exact(24, 15)
                .to_rgb8();
            for (x, _, pixel) in small.enumerate_pixels() {
                let across = x as f32 / 23.0;
                let paper = over(
                    Color32::from_rgb(pixel[0], pixel[1], pixel[2]),
                    look.base,
                    egui::lerp(look.scrim[0]..=look.scrim[1], across),
                );
                let contrast = |paper: Color32| (luminance(look.text) + 0.05) / (luminance(paper) + 0.05);
                let sheet = contrast(over(paper, look.base, look.sheet));
                assert!(sheet >= 7.0, "{} {sheet} on a sheet", look.name);
                let home = contrast(over(paper, look.base, HOME_SHEET));
                assert!(home >= 3.0, "{} {home} at home", look.name);
            }
        }
    }

    #[test]
    fn a_colour_from_any_cover_stays_readable_on_every_style_and_keeps_its_hue() {
        let contrast = |ink: Color32, paper: Color32| (luminance(ink) + 0.05) / (luminance(paper) + 0.05);
        for step in 0..36 {
            for strength in [0.2, 0.5, 1.0] {
                let hue = step as f32 / 36.0;
                let cover = Color32::from(Hsva::new(hue, strength, 0.7, 1.0));
                for look in &THEMES {
                    let [accent, tide, on_accent] = settled_into(inks_from_cover(cover).unwrap(), look);
                    assert!(contrast(accent, on_accent) >= 7.0, "{hue}");
                    assert!(
                        contrast(accent, look.panel) >= 7.0 && contrast(tide, look.panel) >= 6.0,
                        "{hue} {}",
                        look.name
                    );
                }
                let turned = (Hsva::from(inks_from_cover(cover).unwrap()[0]).h - hue).rem_euclid(1.0);
                assert!(turned.min(1.0 - turned) < 0.06, "{hue} {turned}");
            }
        }
        assert!(inks_from_cover(Color32::from_gray(140)).is_none() && inks_from_cover(Color32::from_rgb(9, 2, 2)).is_none());
    }

    #[test]
    fn every_style_can_be_chosen_once() {
        let mut order = STYLE_ORDER;
        order.sort_unstable();
        assert_eq!(order, [0, 1, 2, 3]);
        assert_eq!(THEMES.iter().filter(|look| look.finish != Finish::Solid).count(), scene::COUNT);
    }

    #[test]
    fn every_wash_keeps_text_and_accent_readable() {
        let contrast = |ink: Color32, paper: Color32| (luminance(ink) + 0.05) / (luminance(paper) + 0.05);
        let over = |ink: Color32, paper: Color32| {
            let alpha = ink.a() as f32 / 255.0;
            let mix = |front: u8, back: u8| {
                (front as f32 / alpha.max(0.01) * alpha + back as f32 * (1.0 - alpha))
                    .round()
                    .min(255.0) as u8
            };
            Color32::from_rgb(mix(ink.r(), paper.r()), mix(ink.g(), paper.g()), mix(ink.b(), paper.b()))
        };
        let tints = [
            None,
            Some(rgb(0xFFFFFF)),
            Some(rgb(0xFFF200)),
            Some(rgb(0x00FFFF)),
            Some(rgb(0xFF00FF)),
            Some(rgb(0x2040FF)),
            Some(rgb(0xE6AA28)),
            Some(rgb(0x141518)),
        ];
        for look in &THEMES {
            for tint in tints {
                for (floor, brightness) in [
                    (look.base, AMBIENT_LUMINANCE),
                    (look.panel, SIDE_LUMINANCE),
                    (look.panel, WASH_LUMINANCE),
                    (look.bar, SIDE_LUMINANCE),
                    (look.bar, WASH_LUMINANCE),
                    (look.raised, WASH_LUMINANCE),
                ] {
                    let paper = mood_target(tint, floor, brightness);
                    assert!(contrast(look.text, paper) >= 7.0, "{tint:?} text");
                    assert!(contrast(over(MUTED, paper), paper) >= 4.5, "{tint:?} muted");
                    assert!(contrast(look.accent, paper) >= 3.0, "{tint:?} accent");
                }
            }
        }
    }

    #[test]
    fn the_lead_keeps_its_text_inside_and_off_the_clear_part_of_the_cover() {
        for width in [380.0, 516.0, 716.0, 1052.0, 1800.0] {
            for height in [lead_height(width), top_result_height(width)] {
                let panel = Rect::from_min_size(pos2(32.0, 80.0), vec2(width, height));
                let place = Spread::of(panel);
                assert_eq!(place.art.width(), place.art.height());
                assert!(panel.contains_rect(place.art));
                assert!(place.left > panel.left() && place.top > panel.top() && place.bottom < panel.bottom());
                assert!(place.line_width >= 120.0 && place.title_width > place.line_width);
                assert!(place.left + place.title_width < place.art.left() + place.art.width() * SPREAD_FADE);
                assert!(place.bottom - PILL_HEIGHT - 40.0 - place.top >= 2.0 * HEADLINE_MIN * 1.2);
            }
        }
    }

    #[test]
    fn lead_text_stays_readable_over_a_white_cover() {
        let paper = mood_target(Some(Color32::WHITE), theme().raised, WASH_LUMINANCE);
        let behind = |overlap: f32| Color32::WHITE.lerp_to_gamma(paper, 1.0 - overlap / SPREAD_FADE);
        let contrast = |ink: Color32, paper: Color32| (luminance(ink) + 0.05) / (luminance(paper) + 0.05);
        let line = behind(SPREAD_LINE_OVERLAP);
        let muted = line.lerp_to_gamma(Color32::WHITE, MUTED.a() as f32 / 255.0);
        assert!(contrast(theme().text, behind(SPREAD_TITLE_OVERLAP)) >= 3.0);
        assert!(contrast(muted, line) >= 4.5);
    }

    #[test]
    fn draws_text_with_every_system_font_it_finds() {
        for (name, bytes) in fallback_fonts() {
            let mut fonts = FontDefinitions::empty();
            fonts.font_data.insert(name.clone(), Arc::new(FontData::from_static(bytes)));
            fonts.families.insert(FontFamily::Proportional, vec![name.clone()]);
            fonts.families.insert(FontFamily::Monospace, vec![name.clone()]);
            let ctx = egui::Context::default();
            ctx.set_fonts(fonts);
            let _ = ctx.run(Default::default(), |_| {});
            let text: String = "A1中한กकبאঅத"
                .chars()
                .filter(|c| ctx.fonts_mut(|fonts| fonts.has_glyph(&sans(16.0), *c)))
                .collect();
            let galley = ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.clone(), sans(16.0), theme().text));
            let blank = galley
                .rows
                .iter()
                .flat_map(|row| &row.glyphs)
                .any(|glyph| glyph.uv_rect.size == Vec2::ZERO);
            assert!(!blank, "{name} cannot draw {text:?}");
        }
    }

    #[test]
    fn sidebar_drop_target_resolves_root_and_folder_drops() {
        let slots = vec![
            SidebarSlot::Folder {
                root_index: 0,
                folder_id: "f1".to_owned(),
            },
            SidebarSlot::FolderItem {
                folder_id: "f1".to_owned(),
                item_index: 0,
                browse_id: "a".to_owned(),
            },
            SidebarSlot::RootItem {
                root_index: 1,
                browse_id: "b".to_owned(),
            },
        ];
        let rects = vec![
            Rect::from_min_size(pos2(0.0, 0.0), vec2(220.0, 40.0)),
            Rect::from_min_size(pos2(0.0, 40.0), vec2(220.0, 50.0)),
            Rect::from_min_size(pos2(0.0, 90.0), vec2(220.0, 50.0)),
        ];

        let (target, line, hit) = sidebar_drop_target(&slots, &rects, 2, 20.0);
        assert_eq!(target, DropTarget::IntoFolder("f1".to_owned()));
        assert_eq!(line, None);
        assert_eq!(hit, Some(0));

        let (target, line, hit) = sidebar_drop_target(&slots, &rects, 2, 50.0);
        assert_eq!(target, DropTarget::InFolder("f1".to_owned(), 0));
        assert_eq!(line, Some((40.0, true)));
        assert_eq!(hit, None);

        let (target, line, hit) = sidebar_drop_target(&slots, &rects, 1, 130.0);
        assert_eq!(target, DropTarget::Root(2));
        assert_eq!(line, Some((140.0, false)));
        assert_eq!(hit, None);

        let (target, line, hit) = sidebar_drop_target(&slots, &rects, 0, 50.0);
        assert_eq!(target, DropTarget::Root(1));
        assert_eq!(line, Some((90.0, false)));
        assert_eq!(hit, None);
    }

    #[test]
    fn only_rows_near_the_view_are_drawn() {
        let view = egui::Rangef::new(100.0, 700.0);
        assert_eq!(rows_in_view(100.0, 60.0, 500, view), 0..14);
        assert_eq!(rows_in_view(-5_900.0, 60.0, 500, view), 96..114);
        assert_eq!(rows_in_view(-29_900.0, 60.0, 500, view), 496..500);
        assert_eq!(rows_in_view(5_000.0, 60.0, 500, view), 0..4);
        assert_eq!(rows_in_view(100.0, 60.0, 0, view), 0..0);
    }
}
