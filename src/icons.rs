macro_rules! icons {
    ($($name:ident $code:literal)*) => {
        $(pub const $name: &str = $code;)*

        #[cfg(test)]
        const EVERY: &[&str] = &[$($name),*];
    };
}

icons! {
    APP_WINDOW "\u{e5da}"
    ARROWS_COUNTER_CLOCKWISE "\u{e096}"
    ARROW_BEND_DOWN_RIGHT "\u{e01a}"
    ARROW_CIRCLE_UP "\u{e030}"
    ARROW_CLOCKWISE "\u{e036}"
    ARROW_COUNTER_CLOCKWISE "\u{e038}"
    ARROW_DOWN "\u{e03e}"
    ARROW_UP "\u{e08e}"
    ARROW_UP_RIGHT "\u{e092}"
    BOOKMARK_SIMPLE "\u{e0ea}"
    BOOKS "\u{e758}"
    CARET_DOWN "\u{e136}"
    CARET_UP "\u{e13c}"
    CELL_TOWER "\u{ebaa}"
    CHART_BAR "\u{e150}"
    CHART_PIE_SLICE "\u{e15a}"
    CHAT_TEXT "\u{e17a}"
    CHECK "\u{e182}"
    CIRCLE_HALF "\u{e18c}"
    CLOCK_COUNTER_CLOCKWISE "\u{e1a0}"
    CLOUD_ARROW_DOWN "\u{e1ac}"
    CLOUD_RAIN "\u{e1b4}"
    DISC "\u{e564}"
    DISCORD_LOGO "\u{e61a}"
    DROP "\u{e210}"
    EYE_SLASH "\u{e224}"
    FADERS "\u{e228}"
    FLASK "\u{e79e}"
    FOLDER_OPEN "\u{e256}"
    FOLDER_SIMPLE "\u{e25a}"
    FOLDER_SIMPLE_MINUS "\u{e25c}"
    FOLDER_SIMPLE_PLUS "\u{e25e}"
    FUNNEL_SIMPLE "\u{e268}"
    GAME_CONTROLLER "\u{e26e}"
    GAUGE "\u{e628}"
    HARD_DRIVES "\u{e2a0}"
    HEART "\u{e2a8}"
    INFO "\u{e2ce}"
    INTERSECT "\u{e2d2}"
    KEY "\u{e2d6}"
    KEYBOARD "\u{e2d8}"
    LIGHTNING "\u{e2de}"
    LIST_BULLETS "\u{e2f2}"
    LIST_PLUS "\u{e2f8}"
    MAGIC_WAND "\u{e6b6}"
    MAGNIFYING_GLASS "\u{e30c}"
    MICROPHONE_STAGE "\u{e75c}"
    MOON "\u{e330}"
    MUSIC_NOTE "\u{e33c}"
    PAUSE "\u{e39e}"
    PENCIL_SIMPLE "\u{e3b4}"
    PICTURE_IN_PICTURE "\u{e64c}"
    PIGGY_BANK "\u{ea04}"
    PLAY "\u{e3d0}"
    PLAYLIST "\u{e6aa}"
    PLAY_PAUSE "\u{e8be}"
    PUSH_PIN "\u{e3e2}"
    PUSH_PIN_SLASH "\u{e3e4}"
    PUZZLE_PIECE "\u{e596}"
    REPEAT "\u{e3f6}"
    SHARE_NETWORK "\u{e408}"
    SHIELD_CHECK "\u{e40c}"
    SHUFFLE "\u{e422}"
    SIDEBAR_SIMPLE "\u{ec24}"
    SIGN_OUT "\u{e42a}"
    SKIP_BACK "\u{e5a4}"
    SKIP_FORWARD "\u{e5a6}"
    SPEAKER_HIFI "\u{ea08}"
    SPEAKER_HIGH "\u{e44a}"
    SPEAKER_LOW "\u{e44c}"
    SQUARES_FOUR "\u{e464}"
    TAG "\u{e478}"
    TEXT_AA "\u{e6ee}"
    THUMBS_DOWN "\u{e48c}"
    TIMER "\u{e492}"
    TRANSLATE "\u{e4a2}"
    TRASH "\u{e4a6}"
    USER_CIRCLE "\u{e4c4}"
    VINYL_RECORD "\u{ecac}"
    WARNING_CIRCLE "\u{e4e2}"
    WAVEFORM "\u{e802}"
    WAVES "\u{e6de}"
    WIND "\u{e5d2}"
    X "\u{e4f6}"
}

pub const REGULAR: &[u8] = include_bytes!("../assets/fonts/phosphor-used.ttf");
pub const FILLED: &[u8] = include_bytes!("../assets/fonts/phosphor-fill-used.ttf");

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{self, FontData, FontDefinitions, FontFamily, FontId};
    use std::sync::Arc;

    #[test]
    fn both_small_icon_fonts_hold_every_icon_run_assets_fonts_subset_icons_py_if_not() {
        for bytes in [REGULAR, FILLED] {
            let ctx = egui::Context::default();
            let mut fonts = FontDefinitions::empty();
            fonts.font_data.insert("icons".to_owned(), Arc::new(FontData::from_static(bytes)));
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.insert(family, vec!["icons".to_owned()]);
            }
            ctx.set_fonts(fonts);
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            for icon in EVERY {
                let found = ctx.fonts_mut(|fonts| fonts.has_glyphs(&FontId::proportional(17.0), icon));
                assert!(found, "{:x}", icon.chars().next().unwrap() as u32);
            }
        }
    }
}
