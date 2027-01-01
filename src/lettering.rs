use crate::popup;
use crate::ytm::Item;
use egui::{FontData, FontDefinitions, FontFamily, FontId};
use std::sync::{Arc, LazyLock, Mutex};

static FAMILIES: LazyLock<[FontFamily; 8]> =
    LazyLock::new(|| ["medium", "bold", "icons", "icons-fill", "loud", "plain", "heavy", "soft"].map(|name| FontFamily::Name(name.into())));
static PAGE: Mutex<Option<egui::Context>> = Mutex::new(None);

pub fn page() -> egui::Context {
    let mut page = PAGE.lock().unwrap();
    page.get_or_insert_with(|| {
        let page = egui::Context::default();
        install(&page);
        let _ = page.run(egui::RawInput::default(), |_| {});
        page
    })
    .clone()
}

pub fn put_away() {
    PAGE.lock().unwrap().take();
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
    [FAMILIES[3].clone(), FAMILIES[2].clone()]
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn verse_font(voice: crate::verse::Voice) -> FontId {
    FontId::new(voice.size(), FAMILIES[4 + voice as usize].clone())
}

pub fn caption_font(size: f32) -> FontId {
    bold(size)
}

pub fn popup_words(item: &Item, scale: f32) -> popup::Words {
    popup::words(&page(), item, [bold(15.0), medium(12.5)], scale)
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

const FALLBACK_FONTS: [&str; 45] = [
    "NotoSansCJK-Regular.ttc",
    "NotoSansCJK-VF.ttc",
    "DroidSansFallbackFull.ttf",
    "wqy-microhei.ttc",
    "NanumGothic.ttf",
    "Loma.ttf",
    "Lohit-Devanagari.ttf",
    "DejaVuSans.ttf",
    "FreeSans.ttf",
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

fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    let embedded: [(&str, &'static [u8]); 7] = [
        ("gabarito-400", include_bytes!("../assets/fonts/gabarito-400.ttf")),
        ("gabarito-500", include_bytes!("../assets/fonts/gabarito-500.ttf")),
        ("gabarito-600", include_bytes!("../assets/fonts/gabarito-600.ttf")),
        ("loud", include_bytes!("../assets/fonts/intertight-800.ttf")),
        ("plain", include_bytes!("../assets/fonts/arimo-400.ttf")),
        ("heavy", include_bytes!("../assets/fonts/anton-400.ttf")),
        ("soft", include_bytes!("../assets/fonts/intertight-500.ttf")),
    ];
    for (name, bytes) in embedded {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    fonts
        .font_data
        .insert("phosphor".to_owned(), Arc::new(FontData::from_static(crate::icons::REGULAR)));
    fonts
        .font_data
        .insert("phosphor-fill".to_owned(), Arc::new(FontData::from_static(crate::icons::FILLED)));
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
    let stack = |own: [&str; 1], system: &str| -> Vec<String> {
        let fallbacks = [system, "yahei", "malgun", "thai", "indic", "indic-legacy", "symbols"];
        own.into_iter()
            .chain(fallbacks)
            .chain(fallback.iter().map(|(name, _)| name.as_str()))
            .filter(|name| known.contains_key(*name))
            .map(str::to_owned)
            .collect()
    };
    fonts.families.insert(FontFamily::Proportional, stack(["gabarito-400"], "segoe"));
    fonts.families.insert(FAMILIES[0].clone(), stack(["gabarito-500"], "segoe"));
    fonts.families.insert(FAMILIES[1].clone(), stack(["gabarito-600"], "segoe-bold"));
    for (at, (name, system)) in [
        ("loud", "segoe-bold"),
        ("plain", "segoe"),
        ("heavy", "segoe-bold"),
        ("soft", "segoe"),
    ]
    .into_iter()
    .enumerate()
    {
        fonts.families.insert(FAMILIES[4 + at].clone(), stack([name], system));
    }
    fonts.families.insert(FAMILIES[2].clone(), vec!["phosphor".to_owned()]);
    fonts.families.insert(FAMILIES[3].clone(), vec!["phosphor-fill".to_owned()]);
    ctx.set_fonts(fonts);
}
