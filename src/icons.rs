macro_rules! icons {
    ($($name:ident)*) => {
        $(pub const $name: &str = egui_phosphor::regular::$name;)*

        #[cfg(test)]
        const EVERY: &[&str] = &[$($name),*];
    };
}

icons! {
    APP_WINDOW
    ARROWS_COUNTER_CLOCKWISE
    ARROWS_DOWN_UP
    ARROWS_IN
    ARROWS_OUT
    ARROWS_OUT_SIMPLE
    ARROW_BEND_DOWN_RIGHT
    ARROW_CIRCLE_UP
    ARROW_CLOCKWISE
    ARROW_DOWN
    ARROW_ELBOW_DOWN_LEFT
    ARROW_LINE_DOWN
    ARROW_UP
    ARROW_UP_RIGHT
    BOAT
    BOOKMARK_SIMPLE
    BOOKS
    CARET_DOWN
    CARET_LEFT
    CARET_LINE_LEFT
    CARET_LINE_RIGHT
    CARET_RIGHT
    CARET_UP
    CELL_TOWER
    CHART_BAR
    CHART_PIE_SLICE
    CHECK
    CIRCLE_HALF
    CLIPBOARD_TEXT
    CLOCK_COUNTER_CLOCKWISE
    CLOUD_ARROW_DOWN
    CLOUD_RAIN
    DEVICE_MOBILE
    DISC
    DISCORD_LOGO
    DOTS_SIX_VERTICAL
    DOTS_THREE
    DROP
    FADERS
    FLASK
    FOLDER_OPEN
    FOLDER_SIMPLE
    FOLDER_SIMPLE_MINUS
    FOLDER_SIMPLE_PLUS
    FUNNEL_SIMPLE
    GAME_CONTROLLER
    GAUGE
    GEAR_SIX
    GLOBE
    HARD_DRIVES
    HEART
    HOUSE
    INTERSECT
    KEY
    KEYBOARD
    LIGHTNING
    LIST_BULLETS
    LIST_PLUS
    MAGIC_WAND
    MAGNIFYING_GLASS
    MICROPHONE_STAGE
    MOON
    MOON_STARS
    MUSIC_NOTE
    PAUSE
    PENCIL_SIMPLE
    PICTURE_IN_PICTURE
    PIGGY_BANK
    PLAY
    PLAYLIST
    PLAY_CIRCLE
    PLAY_PAUSE
    PLUS
    PUSH_PIN
    PUSH_PIN_SLASH
    PUZZLE_PIECE
    QUEUE
    REPEAT
    REPEAT_ONCE
    SHARE_NETWORK
    SHUFFLE
    SIDEBAR_SIMPLE
    SIGN_OUT
    SKIP_BACK
    SKIP_FORWARD
    SLIDERS_HORIZONTAL
    SPEAKER_HIFI
    SPEAKER_HIGH
    SPEAKER_LOW
    SPEAKER_X
    SQUARES_FOUR
    SUBTITLES
    TAG
    TEXT_AA
    THUMBS_DOWN
    TIMER
    TRANSLATE
    TRASH
    USER
    USER_CIRCLE
    VINYL_RECORD
    WARNING
    WARNING_CIRCLE
    WAVEFORM
    WAVES
    WIFI_HIGH
    WIND
    X
}

pub const REGULAR: &[u8] = include_bytes!("../assets/fonts/phosphor-used.ttf");
pub const FILLED: &[u8] = include_bytes!("../assets/fonts/phosphor-fill-used.ttf");

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};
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
