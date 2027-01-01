use super::shelf::counted;
use super::strip::settle;
use super::{Entry, EntryKind, MainWindow, Prefs, StyleTile, menus, tone};
use crate::app::{Accent, AccentFrom, Action, App, OVERLAY_OPACITY_MIN, Route, Words, usable_opacity};
use crate::discord::Headline;
use crate::eq;
use crate::guard::{self, Part};
use crate::hotkeys::{self, Command};
use crate::icons as icon;
use crate::look;
use crate::pins;
use crate::plugins::{CROSSFADE_LONGEST, CROSSFADE_SHORTEST, DJ_LONGEST, DJ_SHORTEST, Plugins};
use crate::scale;
use crate::scene;
use crate::songs::LIMITS;
use crate::translate;
use crate::window;
use crate::{APP_NAME, VERSION};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::Cell;
use std::rc::Rc;

pub const TWO_COLUMNS: f32 = 940.0;
const HUES: usize = 24;
const NAME_SHOWN: usize = 24;
const ACCENTS: [(AccentFrom, &str); 3] = [
    (AccentFrom::Cover, "Album cover"),
    (AccentFrom::Style, "Style"),
    (AccentFrom::Own, "My own"),
];
const HEADLINES: [(Headline, &str); 4] = [
    (Headline::App, "Nightboat"),
    (Headline::Artist, "The artist"),
    (Headline::Song, "The song"),
    (Headline::Custom, "My own text"),
];

#[derive(Default)]
struct List {
    entries: Vec<Entry>,
    opened: Option<usize>,
}

fn entry(kind: EntryKind, id: &str, icon: &str, title: &str) -> Entry {
    Entry {
        kind,
        id: id.into(),
        icon: icon.into(),
        title: title.into(),
        ..Entry::default()
    }
}

fn words(list: &[&str]) -> ModelRc<SharedString> {
    let list: Vec<SharedString> = list.iter().map(|word| (*word).into()).collect();
    ModelRc::from(Rc::new(VecModel::from(list)))
}

impl List {
    fn group(&mut self, title: &str) {
        self.group_with(title, "", "");
    }

    fn group_with(&mut self, title: &str, id: &str, action: &str) {
        self.close();
        if !self.entries.is_empty() {
            self.entries.push(entry(EntryKind::Gap, "", "", ""));
        }
        self.entries.push(Entry {
            action: action.into(),
            ..entry(EntryKind::Title, id, "", title)
        });
        self.opened = Some(self.entries.len());
    }

    fn close(&mut self) {
        let Some(from) = self.opened.take() else { return };
        if let Some(first) = self.entries.get_mut(from) {
            first.first = true;
        }
        if let Some(last) = self.entries.get_mut(from..).and_then(<[Entry]>::last_mut) {
            last.last = true;
        }
    }

    fn foot(&mut self, text: &str) {
        self.close();
        self.entries.push(entry(EntryKind::Foot, "", "", text));
    }

    fn add(&mut self, row: Entry) -> &mut Entry {
        self.entries.push(row);
        let last = self.entries.len() - 1;
        &mut self.entries[last]
    }

    fn switch(&mut self, id: &str, icon: &str, title: &str, on: bool) -> &mut Entry {
        let row = self.add(entry(EntryKind::Switch, id, icon, title));
        row.on = on;
        row
    }

    fn plug(&mut self, id: &str, icon: &str, title: &str, detail: &str, on: bool, part: Option<Part>) {
        let row = self.switch(id, icon, title, on);
        row.detail = detail.into();
        if on && part.is_some_and(guard::stopped) {
            row.detail = "Stopped after a problem. Turn it off and on to try again".into();
            row.warm = false;
        }
    }

    fn slider(&mut self, id: &str, icon: &str, title: &str, value: f32, shown: String) -> &mut Entry {
        let row = self.add(entry(EntryKind::Slider, id, icon, title));
        (row.value, row.shown) = (value, shown.into());
        row
    }

    fn level(&mut self, id: &str, icon: &str, title: &str, value: f32) {
        let shown = format!("{}%", (value * 100.0).round());
        self.slider(id, icon, title, value, shown).inner = true;
    }

    fn choice(&mut self, id: &str, icon: &str, title: &str, options: &[&str], at: usize) -> &mut Entry {
        let row = self.add(entry(EntryKind::Choice, id, icon, title));
        (row.options, row.at) = (words(options), at as i32);
        row
    }

    fn note(&mut self, id: &str, icon: &str, title: &str, action: &str) -> &mut Entry {
        let row = self.add(entry(EntryKind::Note, id, icon, title));
        row.action = action.into();
        row
    }

    fn done(mut self) -> Vec<Entry> {
        self.close();
        self.entries
    }
}

fn short(name: &str) -> String {
    match name.char_indices().nth(NAME_SHOWN) {
        Some((end, _)) => format!("{}…", name[..end].trim_end()),
        None => name.to_owned(),
    }
}

pub fn tiles(pictures: Option<Vec<slint::Image>>) -> ModelRc<StyleTile> {
    let mut pictures = pictures.unwrap_or_default().into_iter();
    let rows = look::STYLE_ORDER.iter().map(|at| {
        let style = look::THEMES[*at];
        StyleTile {
            name: style.name.into(),
            picture: pictures.next().unwrap_or_default(),
            base: tone(style.base),
            panel: tone(style.panel),
            accent: tone(style.accent),
            index: *at as i32,
        }
    });
    ModelRc::from(Rc::new(VecModel::from(rows.collect::<Vec<_>>())))
}

fn paint_tiles() {
    let work = || {
        let small = look::STYLE_ORDER.map(|at| scene::thumbnail(&look::THEMES[at]));
        let _ = slint::invoke_from_event_loop(move || {
            window::with_app(|app, screen| {
                if *app.route() == Route::Settings {
                    let pictures = small.map(|picture| picture.map(slint::Image::from_rgb8).unwrap_or_default());
                    screen.ui.global::<Prefs>().set_styles(tiles(Some(pictures.to_vec())));
                }
            });
        });
    };
    let _ = std::thread::Builder::new().name("styles".into()).spawn(work);
}

pub struct PrefsView {
    left: Rc<VecModel<Entry>>,
    right: Rc<VecModel<Entry>>,
    painted: Cell<bool>,
    pub wide: bool,
}

impl PrefsView {
    pub fn new(ui: &MainWindow) -> Self {
        let view = Self {
            left: Rc::default(),
            right: Rc::default(),
            painted: Cell::new(false),
            wide: true,
        };
        let prefs = ui.global::<Prefs>();
        prefs.set_left(ModelRc::from(view.left.clone()));
        prefs.set_right(ModelRc::from(view.right.clone()));
        prefs.set_band_names(words(&eq::NAMES));
        prefs.set_band_range(eq::RANGE);
        view
    }

    pub fn clear(&self, ui: &MainWindow) {
        if self.painted.take() {
            ui.global::<Prefs>().set_styles(tiles(None));
        }
        self.left.set_vec(Vec::new());
        self.right.set_vec(Vec::new());
    }

    pub fn refresh(&self, app: &App, ui: &MainWindow) {
        let prefs = ui.global::<Prefs>();
        let (title, reset, [mut left, right]) = match app.route() {
            Route::Settings => ("Settings", "", settings(app)),
            Route::Plugins => {
                let usual = app.saved.plugins == app.saved.plugins.reset();
                ("Plugins", if usual { "" } else { "Reset all" }, plugins(app))
            }
            _ => return self.clear(ui),
        };
        prefs.set_title(title.into());
        prefs.set_style(i32::from(app.saved.style));
        if *app.route() == Route::Settings && !self.painted.replace(true) {
            paint_tiles();
        }
        prefs.set_reset(reset.into());
        if *app.route() == Route::Plugins {
            let gains = app.saved.equalizer.tune(&app.device()).gains();
            prefs.set_bands(ModelRc::from(Rc::new(VecModel::from(gains.to_vec()))));
        }
        let right = if self.wide {
            right
        } else {
            left.push(entry(EntryKind::Gap, "", "", ""));
            left.extend(right);
            Vec::new()
        };
        keep_lists(&self.left, left);
        keep_lists(&self.right, right);
    }
}

fn keep_lists(model: &Rc<VecModel<Entry>>, mut wanted: Vec<Entry>) {
    use slint::Model;
    for (at, row) in wanted.iter_mut().enumerate() {
        let Some(known) = model.row_data(at) else { break };
        if known.options != row.options && known.options.iter().eq(row.options.iter()) {
            row.options = known.options;
        }
        if known.colors != row.colors && known.colors.iter().eq(row.colors.iter()) {
            row.colors = known.colors;
        }
    }
    settle(model, wanted);
}

fn settings(app: &App) -> [Vec<Entry>; 2] {
    let (mut left, mut right) = (List::default(), List::default());
    style(app, &mut left);
    account_safety(app, &mut left);
    privacy(app, &mut left);
    mini(app, &mut left);
    audio(app, &mut left);
    storage(app, &mut left);
    updates(app, &mut right);
    hotkey_list(app, &mut right);
    discord(app, &mut right);
    translation(app, &mut right);
    frame(app, &mut right);
    performance(app, &mut right);
    about(&mut right);
    [left.done(), right.done()]
}

fn style(app: &App, list: &mut List) {
    list.group("Look");
    list.add(entry(EntryKind::Styles, "style", "", ""));
    let accent = &app.saved.accent;
    let at = ACCENTS.iter().position(|(from, _)| *from == accent.from).unwrap_or(0);
    list.choice("accent", icon::DROP, "Accent colour", &ACCENTS.map(|(_, name)| name), at);
    if accent.from == AccentFrom::Own {
        let colours = |ink: &dyn Fn(f32) -> egui::Color32| {
            let tones: Vec<slint::Color> = (0..HUES).map(|at| tone(ink(at as f32 / HUES as f32))).collect();
            ModelRc::from(Rc::new(VecModel::from(tones)))
        };
        let row = list.add(entry(EntryKind::Hue, "hue", "", "Colour"));
        row.colors = colours(&|hue| look::inks_of(hue, accent.strength.max(0.45))[0]);
        row.value = accent.hue;
        let row = list.add(entry(EntryKind::Hue, "strength", "", "Strength"));
        row.colors = colours(&|strength| look::inks_of(accent.hue, strength)[0]);
        row.value = accent.strength;
    }
}

fn account_safety(app: &App, list: &mut List) {
    list.group("Strict account protection");
    let signed_out = app.saved.signed_out_playback;
    let row = list.switch("signed-out", icon::SHIELD_CHECK, "Signed-out playback", signed_out);
    row.detail = "Songs play in their own guest session, never linked to your Google account".into();
    if app.saved.account.is_some() {
        list.note("sign-out", icon::SIGN_OUT, "Signed in to YouTube Music", "Sign out");
    } else {
        list.note("sign-in", icon::USER_CIRCLE, "Not signed in", "Sign in");
    }
    list.foot(if signed_out {
        "Your sign-in only loads your own Home, playlists and library."
    } else {
        "Songs still never use your sign-in, but they share one anonymous visitor number with your Home."
    });
}

fn privacy(app: &App, list: &mut List) {
    if !cfg!(windows) {
        return;
    }
    list.group("Screen sharing");
    let row = list.switch(
        "hide-window",
        icon::EYE_SLASH,
        "Hide Nightboat from recordings",
        app.saved.hide_from_capture,
    );
    row.detail = "Discord, OBS and screenshots see what is behind this window".into();
    list.foot("The mini-player, floating lyrics and song pop-up are always hidden from recordings.");
}

fn mini(app: &App, list: &mut List) {
    if !cfg!(windows) {
        return;
    }
    let shown = app.saved.overlay;
    let moved = app.saved.mini_spot.is_some();
    list.group_with("Mini-player", "mini-home", if moved { "Reset position" } else { "" });
    let title = if guard::stopped(Part::Mini) && shown {
        "Stopped after a problem. Turn it off and on to try again"
    } else {
        "Show it over your other windows"
    };
    list.switch("mini", icon::PICTURE_IN_PICTURE, title, shown);
    let opacity = usable_opacity(app.saved.overlay_opacity);
    let part = (opacity - OVERLAY_OPACITY_MIN) / (1.0 - OVERLAY_OPACITY_MIN);
    let shown_as = format!("{}%", (opacity * 100.0).round());
    list.slider("opacity", icon::CIRCLE_HALF, "Opacity", part, shown_as).off = !shown;
    list.switch("mini-bars", icon::CHART_BAR, "Bars that move with the music", app.saved.mini_bars)
        .off = !shown;
    list.foot("Drag it anywhere. Point at it for more buttons, or click the cover to open Nightboat.");
}

fn audio(app: &App, list: &mut List) {
    list.group("Audio");
    let row = list.switch("even", icon::WAVEFORM, "Even volume", app.saved.normalize_volume);
    row.detail = "Turns loud songs down so every song plays at a similar volume".into();
}

fn storage(app: &App, list: &mut List) {
    let Some(songs) = &app.songs else { return };
    let limit = app.saved.song_cache_mb;
    list.group("Saved songs");
    let at = LIMITS.iter().position(|(size, _)| *size == limit).unwrap_or(0);
    list.choice("space", icon::HARD_DRIVES, "Space to use", &LIMITS.map(|(_, name)| name), at);
    let action = if songs.nothing_to_clear() { "" } else { "Clear all" };
    list.note("clear-songs", icon::MUSIC_NOTE, &songs.describe(), action);
    let text = format!("Keep my {} most replayed songs offline", crate::diary::REPLAYS_KEPT);
    list.switch("replays", icon::REPEAT, &text, app.saved.keep_replays).off = limit == 0;
    if app.pin_total.1 > 0 && limit > 0 {
        let words = pins::describe(app.pins.state(), app.pin_total, crate::cache::stamp());
        list.note("", icon::CLOUD_ARROW_DOWN, &words, "");
    }
    list.foot(if songs.short_of_room() {
        "Your drive is nearly full, so new songs aren't kept until there's more room."
    } else if limit == 0 && songs.has_pins() {
        "Off keeps nothing, not even pinned songs."
    } else if limit == 0 {
        "Off keeps nothing, so every replay downloads the song again."
    } else if songs.full_of_pins() {
        "Pinned songs fill this space, so other songs aren't kept. Pick a bigger size to keep more."
    } else {
        "Songs you play all the way through are kept, so replays use no data."
    });
}

fn updates(app: &App, list: &mut List) {
    if !app.beta_supported {
        return;
    }
    list.group("Updates");
    list.switch("auto-update", icon::ARROW_CIRCLE_UP, "Automatic updates", app.saved.auto_update);
    let (text, action) = match &app.update {
        _ if app.updating => ("Downloading the new version".to_owned(), ""),
        Some(version) if app.staged.is_some() => (format!("{} is ready", crate::update::title(version)), "Restart now"),
        Some(version) => (format!("{} is out", crate::update::title(version)), "Update now"),
        None if app.checking => ("Looking for a new version".to_owned(), ""),
        None if app.check_failed => ("Couldn't check for a new version".to_owned(), "Try again"),
        None => (format!("You're on {VERSION}"), "Check now"),
    };
    let id = if app.update.is_some() { "update" } else { "check-update" };
    list.note(id, icon::ARROW_CLOCKWISE, &text, action);
    if !crate::update::is_beta(VERSION) || !app.saved.auto_update {
        list.switch("betas", icon::FLASK, "Beta updates", app.saved.beta_updates);
    }
    let row = list.switch("moonlight", icon::MOON, "Moonlight builds", app.saved.moonlight);
    row.detail = "Try new things early".into();
    if app.beta_choice() {
        list.note("leave-beta", icon::ARROW_COUNTER_CLOCKWISE, "This is a beta build", "Go back");
        list.note("stay-beta", icon::CHECK, "Or wait for the next stable release", "Stay");
    }
    list.foot(if app.beta_choice() {
        "Going back installs the latest stable version now, after backing up your data."
    } else if app.saved.moonlight {
        "These are test versions, so expect a bug now and then. Turn them off to go back to normal Nightboat."
    } else if app.saved.auto_update && app.saved.plugins.hotspot_saver {
        "Data Saver is on, so new versions wait for your click before they download."
    } else if app.saved.auto_update {
        "New versions download quietly and open the next time you start Nightboat."
    } else {
        "Nightboat only looks for new versions when it starts, and downloads them when you ask."
    });
}

fn symbol_of(command: Command) -> &'static str {
    match command {
        Command::PlayPause => icon::PLAY_PAUSE,
        Command::Next => icon::SKIP_FORWARD,
        Command::Previous => icon::SKIP_BACK,
        Command::VolumeUp => icon::SPEAKER_HIGH,
        Command::VolumeDown => icon::SPEAKER_LOW,
        Command::Overlay => icon::PICTURE_IN_PICTURE,
        Command::LyricsEarlier | Command::LyricsLater => icon::TIMER,
    }
}

fn hotkey_list(app: &App, list: &mut List) {
    if let Some(reason) = hotkeys::unavailable() {
        list.group("Global hotkeys");
        list.note("", icon::KEYBOARD, reason, "");
        return;
    }
    let portal = hotkeys::through_portal();
    let changed = !portal && app.saved.hotkey_combos != hotkeys::standard_combos();
    list.group_with("Global hotkeys", "hotkeys-home", if changed { "Reset" } else { "" });
    list.switch("hotkeys", icon::KEYBOARD, "Control Nightboat from any app", app.saved.hotkeys);
    for command in hotkeys::listed() {
        let recording = app.recording == Some(command);
        let taken = app.hotkey_taken.contains(&command);
        let row = list.add(entry(
            EntryKind::Keys,
            &format!("key-{}", command as usize),
            symbol_of(command),
            command.name(),
        ));
        (row.off, row.warm) = (!app.saved.hotkeys, recording || taken);
        row.detail = match (recording, taken) {
            (true, _) => "Hold Ctrl, Alt or Shift with a key. Backspace clears",
            (false, true) => "In use by another app",
            (false, false) => "",
        }
        .into();
        let combo = app.saved.hotkey_combos.get(command as usize).copied().flatten();
        match (recording, combo) {
            _ if portal => match hotkeys::portal_trigger(command) {
                Some(trigger) => row.options = words(&trigger.split('+').collect::<Vec<_>>()),
                None => row.shown = "Set in system settings".into(),
            },
            (true, _) => row.shown = "Press keys\u{2026}".into(),
            (false, Some(combo)) => {
                let parts = combo.parts();
                row.options = words(&parts.iter().map(String::as_str).collect::<Vec<_>>());
            }
            (false, None) => row.shown = "Not set".into(),
        }
    }
    list.foot(if portal {
        "The keys are chosen in your desktop's system settings, under Shortcuts."
    } else {
        "They keep working while Nightboat is minimized. Each one needs Ctrl, Alt or Shift."
    });
}

fn discord(app: &App, list: &mut List) {
    list.group("Discord");
    let row = list.switch("discord", icon::DISCORD_LOGO, "Show what I'm playing", app.saved.discord);
    row.detail = match app.discord_linked.filter(|_| app.saved.discord) {
        Some(true) if app.playing() => "Connected to Discord",
        Some(true) => "Shows while a song is playing",
        Some(false) => "Discord is not running",
        None => "",
    }
    .into();
    if !app.saved.discord {
        return;
    }
    let headline = app.saved.discord_headline;
    let at = HEADLINES.iter().position(|(known, _)| *known == headline).unwrap_or(0);
    list.choice("headline", icon::CHAT_TEXT, "Listening to", &HEADLINES.map(|(_, name)| name), at);
    if headline == Headline::Custom {
        list.add(entry(EntryKind::Field, "discord-name", icon::PENCIL_SIMPLE, "Your own text"))
            .shown = app.saved.discord_name.as_str().into();
    }
}

fn translation(app: &App, list: &mut List) {
    list.group("Lyrics translation");
    let row = list.add(entry(EntryKind::Field, "deepl", icon::KEY, "DeepL API key"));
    (row.shown, row.on) = (app.translation_draft.as_str().into(), true);
    let name = format!("Translate to {}", translate::language_name(&app.saved.translation_language));
    list.note("language", icon::TRANSLATE, &name, "Change");
    list.foot("Your own key. Lyrics go to DeepL only while Show translation is on beside the lyrics.");
}

fn frame(app: &App, list: &mut List) {
    list.group("Window");
    list.switch(
        "tray",
        icon::APP_WINDOW,
        "Keep playing in the tray when closed",
        app.saved.hide_on_close,
    );
    let labels = scale::RELATIVE.map(scale::label);
    let names: Vec<&str> = labels.iter().map(String::as_str).collect();
    let chosen = app.saved.ui_scale.unwrap_or(1.0);
    let at = scale::RELATIVE.iter().position(|value| (chosen - value).abs() < 0.01).unwrap_or(1);
    let fit = app.relative_fit();
    let allowed = scale::RELATIVE.iter().filter(|value| **value <= fit + 0.01).count();
    list.choice("scale", icon::TEXT_AA, "Scale", &names, at).most = allowed as i32;
}

fn performance(app: &App, list: &mut List) {
    list.group("Performance");
    let found = crate::telemetry::latest();
    let words = found.map_or_else(|| "Measured once a minute".to_owned(), |found| found.describe());
    list.note("open-measures", icon::GAUGE, &words, "Show file");
    let (covers, bytes) = app.art.held();
    let held = format!("{} held, {:.1} MB", counted(covers, "cover"), bytes as f32 / 1_048_576.0);
    list.note("", icon::SQUARES_FOUR, &held, "");
}

fn about(list: &mut List) {
    list.group("About");
    list.note("", icon::INFO, &format!("{APP_NAME} {VERSION}, built on Tubefast"), "");
    list.add(entry(EntryKind::MadeWith, "", "", ""));
}

fn plugins(app: &App) -> [Vec<Entry>; 2] {
    let (mut left, mut right) = (List::default(), List::default());
    sound(app, &mut left);
    between(app, &mut left);
    picking(app, &mut left);
    floating(app, &mut right);
    games(app, &mut right);
    data(app, &mut right);
    [left.done(), right.done()]
}

fn sound(app: &App, list: &mut List) {
    let now = &app.saved.plugins;
    list.group("Sound");
    let device = app.device();
    let on = app.saved.equalizer.on;
    let detail = if device.is_empty() {
        "Ten bands, kept for each speaker or headphone".to_owned()
    } else {
        format!("Ten bands, kept for {}", short(&device))
    };
    list.plug("equalizer", icon::FADERS, "Equalizer", &detail, on, None);
    if on {
        let tune = app.saved.equalizer.tune(&device);
        let row = list.choice("preset", "", "Preset", &eq::PRESETS, usize::from(tune.preset));
        row.inner = true;
        list.add(entry(EntryKind::Bands, "bands", "", "")).inner = true;
    }
    let detail = "Tunes bass, vocals and treble to suit each song";
    list.plug("auto", icon::MAGIC_WAND, "Auto sound", detail, now.auto_sound, None);
    if now.auto_sound {
        list.level("auto-strength", "", "Strength", now.auto_strength);
    }
    list.plug(
        "slowed",
        icon::WAVES,
        "Slowed + reverb",
        "Slower and deeper, with an echo",
        now.slowed,
        None,
    );
    list.plug(
        "nightcore",
        icon::LIGHTNING,
        "Nightcore",
        "Faster and higher, for more energy",
        now.nightcore,
        None,
    );
    if now.nightcore {
        let speed = format!("{:.2}x", now.nightcore_speed());
        list.slider("nightcore-level", "", "Speed", now.nightcore_level, speed).inner = true;
    }
    list.plug(
        "reverb",
        icon::SPEAKER_HIFI,
        "Reverb",
        "Like hearing it in a bigger room",
        now.reverb,
        None,
    );
    if now.reverb {
        list.level("reverb-amount", "", "Room size", now.reverb_amount);
    }
    list.plug(
        "weather",
        icon::CLOUD_RAIN,
        "Rain mixer",
        "Rain and waves under your music",
        now.weather,
        None,
    );
    if now.weather {
        list.level("rain", "", "Rain", now.rain);
        list.level("waves", "", "Waves", now.waves);
    }
}

fn between(app: &App, list: &mut List) {
    let now = &app.saved.plugins;
    list.group("Between songs");
    list.plug(
        "dj",
        icon::DISC,
        "DJ mode",
        "Mixes each song into the next on the beat",
        now.dj,
        None,
    );
    if now.dj {
        let part = (now.dj_seconds - DJ_SHORTEST) / (DJ_LONGEST - DJ_SHORTEST);
        list.slider("dj-seconds", "", "Mix length", part, format!("{:.0} sec", now.dj_seconds))
            .inner = true;
    }
    list.plug(
        "crossfade",
        icon::INTERSECT,
        "Crossfade",
        "Blends the end of a song into the next",
        now.crossfade,
        None,
    );
    if now.crossfade {
        let part = (now.crossfade_seconds - CROSSFADE_SHORTEST) / (CROSSFADE_LONGEST - CROSSFADE_SHORTEST);
        list.slider("crossfade-seconds", "", "Length", part, format!("{:.0} sec", now.crossfade_seconds))
            .inner = true;
    }
}

fn picking(app: &App, list: &mut List) {
    let now = &app.saved.plugins;
    list.group("Choosing songs");
    let detail = "Keeps the same artist apart, and songs you just heard for later";
    list.plug("smart-shuffle", icon::SHUFFLE, "Smart shuffle", detail, now.smart_shuffle, None);
    let detail = match app.saved.disliked.len() {
        0 => "Songs you dislike never play by themselves".to_owned(),
        count => format!("{} never play by themselves", counted(count, "disliked song")),
    };
    list.plug(
        "skip-disliked",
        icon::THUMBS_DOWN,
        "Skip disliked",
        &detail,
        now.skip_disliked,
        None,
    );
}

fn floating(app: &App, list: &mut List) {
    let now = &app.saved.plugins;
    list.group("On your screen");
    let on = now.game_lyrics;
    let detail = match &app.lyrics {
        Some((_, Words::Ready(lyrics))) if on && !lyrics.synced => "No timing for this song, so they scroll at a guess",
        Some((_, Words::Missing)) if on => "This song has no lyrics",
        Some((_, Words::Failed)) if on => "Couldn't load this song's lyrics",
        _ => "Lyrics that float over your games and apps",
    };
    list.plug(
        "game-lyrics",
        icon::MICROPHONE_STAGE,
        "Floating lyrics",
        detail,
        on,
        Some(Part::Lyrics),
    );
    if on {
        let look = usize::from(now.lyrics_look);
        list.choice("lyrics-look", "", "Style", &crate::captions::STYLES, look).inner = true;
        list.note("try-lyrics", "", "See it over this window", "Try it").inner = true;
        let (words, action) = if app.moving_lyrics {
            ("Drag them on your screen. Scroll on them to resize", "Done")
        } else {
            ("Put them anywhere on your screen", "Move")
        };
        list.note("move-lyrics", "", words, action).inner = true;
        list.level("lyrics-size", "", "Size", now.lyrics_size);
        list.switch("lyrics-everywhere", "", "Over every app, not only games", now.lyrics_everywhere)
            .inner = true;
        list.switch("lyrics-low", "", "Near the bottom instead of the top", now.lyrics_low)
            .inner = true;
    }
    list.plug(
        "song-popup",
        icon::APP_WINDOW,
        "Song pop-up",
        "Shows the new song for a moment over any app",
        now.song_popup,
        Some(Part::Popup),
    );
    if now.song_popup {
        let row = list.add(entry(EntryKind::Corner, "popup-corner", "", "Corner"));
        (row.at, row.inner) = (i32::from(now.popup_corner), true);
    }
    list.plug(
        "visualizer",
        icon::CHART_BAR,
        "Visualizer",
        "Bars that move with the music, along the player",
        now.visualizer,
        None,
    );
    let detail = "The scene moves while music plays, and rests when you can't see it";
    list.plug(
        "motion",
        icon::WIND,
        "Moving background",
        detail,
        now.motion,
        Some(Part::Background),
    );
}

fn games(app: &App, list: &mut List) {
    let now = &app.saved.plugins;
    list.group("With games and other apps");
    let detail = if now.smart_volume && app.playing() && app.effects.quieted() {
        "Music is turned down now, because something else has sound"
    } else {
        "Turns the music down while a video, game or call has sound"
    };
    list.plug(
        "smart-volume",
        icon::SPEAKER_LOW,
        "Smart volume",
        detail,
        now.smart_volume,
        Some(Part::Volume),
    );
    if now.smart_volume {
        list.level("game-level", "", "Music level", now.game_level);
    }
    list.plug(
        "game-mode",
        icon::GAME_CONTROLLER,
        "Game mode",
        "No animations while a game is in front",
        now.game_mode,
        None,
    );
    list.plug(
        "abyss",
        icon::PUZZLE_PIECE,
        "Abyss controls",
        "Play, pause and skip from Abyss",
        now.abyss,
        Some(Part::Abyss),
    );
}

fn data(app: &App, list: &mut List) {
    let now = &app.saved.plugins;
    list.group("Data");
    let detail = if now.chosen_by_hand() {
        "Your choice, until you move between hotspot and Wi-Fi"
    } else {
        "Smaller audio and covers, from the next song"
    };
    list.plug("saver", icon::CELL_TOWER, "Data Saver", detail, now.hotspot_saver, None);
    let row = list.switch("extreme", "", "Extreme, with noticeably lower sound quality", now.extreme_saver);
    (row.inner, row.off) = (true, !now.hotspot_saver);
    if cfg!(windows) || app.network.is_some() {
        list.switch("auto-saver", "", "Turn on by itself on a hotspot, and off on Wi-Fi", now.auto_saver)
            .inner = true;
        hotspot(app, list);
    }
    let used = app.saved.data_used.with(&crate::meter::used());
    list.note("reset-data", icon::GAUGE, &used.describe(), "Reset");
    list.note("", icon::CHART_PIE_SLICE, &used.went_on(), "");
    list.note("", icon::PIGGY_BANK, &used.spared(), "");
}

fn hotspot(app: &App, list: &mut List) {
    let now = &app.saved.plugins;
    let Some(network) = app.network.as_ref().filter(|network| !network.name.is_empty()) else {
        list.note("", "", "Not connected to a network", "").inner = true;
        return;
    };
    let marked = network.marked(&now.hotspots);
    if network.metered == Some(true) && !marked {
        let words = format!("Windows says {} is a hotspot", short(&network.name));
        list.note("", "", &words, "").inner = true;
        return;
    }
    let words = format!("This network is a hotspot ({})", short(&network.name));
    let row = list.switch("mark-hotspot", "", &words, marked);
    (row.inner, row.off) = (true, !now.auto_saver);
}

fn with_plugins(app: &App, change: impl FnOnce(&mut Plugins)) -> Option<Action> {
    let mut next = app.saved.plugins.clone();
    change(&mut next);
    (next != app.saved.plugins).then_some(Action::Plugins(next))
}

pub fn flag(app: &App, name: &str, on: bool) -> Option<Action> {
    Some(match name {
        "signed-out" => Action::SignedOutPlayback(on),
        "hide-window" => Action::HideFromCapture(on),
        "mini" => Action::OverlayEnabled(on),
        "mini-bars" => Action::MiniBars(on),
        "even" => Action::EvenVolume(on),
        "replays" => Action::KeepReplays(on),
        "auto-update" => Action::AutoUpdate(on),
        "betas" => Action::BetaUpdates(on),
        "moonlight" => Action::Moonlight(on),
        "hotkeys" => Action::GlobalHotkeys(on),
        "discord" => Action::ShowOnDiscord(on),
        "tray" => Action::HideOnClose(on),
        "equalizer" => Action::Equalize(on),
        _ => return plug(app, name, on),
    })
}

fn plug(app: &App, name: &str, on: bool) -> Option<Action> {
    let network = app.network.as_ref().map(|network| network.name.clone());
    with_plugins(app, |next| match name {
        "auto" => next.auto_sound = on,
        "slowed" => (next.slowed, next.nightcore) = (on, next.nightcore && !on),
        "nightcore" => (next.nightcore, next.slowed) = (on, next.slowed && !on),
        "reverb" => next.reverb = on,
        "weather" => next.weather = on,
        "dj" => next.dj = on,
        "crossfade" => next.crossfade = on,
        "smart-shuffle" => next.smart_shuffle = on,
        "skip-disliked" => next.skip_disliked = on,
        "game-lyrics" => next.game_lyrics = on,
        "lyrics-everywhere" => next.lyrics_everywhere = on,
        "lyrics-low" => (next.lyrics_low, next.lyrics_spot) = (on, None),
        "song-popup" => next.song_popup = on,
        "visualizer" => next.visualizer = on,
        "motion" => next.motion = on,
        "smart-volume" => next.smart_volume = on,
        "game-mode" => next.game_mode = on,
        "abyss" => next.abyss = on,
        "saver" => next.hotspot_saver = on,
        "extreme" => next.extreme_saver = on,
        "auto-saver" => next.auto_saver = on,
        "mark-hotspot" => {
            if let Some(name) = &network {
                next.mark_hotspot(name);
            }
        }
        _ => {}
    })
}

pub fn slide(app: &App, name: &str, value: f32) -> Option<Action> {
    let accent = || app.saved.accent.clone();
    Some(match name {
        "opacity" => Action::OverlayOpacity(OVERLAY_OPACITY_MIN + value * (1.0 - OVERLAY_OPACITY_MIN)),
        "hue" => Action::Accent(Accent { hue: value, ..accent() }),
        "strength" => Action::Accent(Accent {
            strength: value,
            ..accent()
        }),
        _ => {
            return with_plugins(app, |next| match name {
                "auto-strength" => next.auto_strength = value,
                "nightcore-level" => next.nightcore_level = value,
                "reverb-amount" => next.reverb_amount = value,
                "rain" => next.rain = value,
                "waves" => next.waves = value,
                "dj-seconds" => next.dj_seconds = (DJ_SHORTEST + value * (DJ_LONGEST - DJ_SHORTEST)).round(),
                "crossfade-seconds" => {
                    next.crossfade_seconds = (CROSSFADE_SHORTEST + value * (CROSSFADE_LONGEST - CROSSFADE_SHORTEST)).round();
                }
                "lyrics-size" => next.lyrics_size = value,
                "game-level" => next.game_level = value,
                _ => {}
            });
        }
    })
}

pub fn pick(app: &App, name: &str, at: usize) -> Option<Action> {
    Some(match name {
        "style" => Action::Style(at as u8),
        "accent" => Action::Accent(Accent {
            from: ACCENTS.get(at)?.0,
            ..app.saved.accent.clone()
        }),
        "space" => Action::SongCache(LIMITS.get(at)?.0),
        "headline" => Action::DiscordHeadline(HEADLINES.get(at)?.0),
        "scale" => Action::UiScale(*scale::RELATIVE.get(at)?),
        "preset" => Action::Tune(eq::Tune {
            preset: at as u8,
            ..app.saved.equalizer.tune(&app.device())
        }),
        _ => {
            return with_plugins(app, |next| match name {
                "lyrics-look" => next.lyrics_look = at as u8,
                "popup-corner" => next.popup_corner = at as u8,
                _ => {}
            });
        }
    })
}

pub fn band(app: &App, at: usize, gain: f32) -> Option<Action> {
    let tune = app.saved.equalizer.tune(&app.device());
    let mut next = tune.clone();
    next.set(at, gain);
    (next != tune).then_some(Action::Tune(next))
}

pub fn press(app: &App, screen: &super::Screen, name: &str, x: f32, y: f32) -> Option<Action> {
    if let Some(at) = name.strip_prefix("key-").and_then(|at| at.parse::<usize>().ok()) {
        let command = hotkeys::listed().into_iter().find(|command| *command as usize == at)?;
        return (!hotkeys::through_portal()).then(|| Action::Record((app.recording != Some(command)).then_some(command)));
    }
    Some(match name {
        "reset" => Action::ResetPlugins,
        "sign-in" => Action::OpenSignIn,
        "sign-out" => Action::Ask(Some(crate::app::Question::SignOut)),
        "mini-home" => Action::OverlayResetPosition,
        "clear-songs" => Action::Ask(Some(crate::app::Question::ClearSongs)),
        "update" => Action::GetUpdate,
        "check-update" => Action::CheckForUpdate,
        "leave-beta" => Action::LeaveBeta,
        "stay-beta" => Action::StayOnBeta,
        "hotkeys-home" => Action::ResetHotkeys,
        "try-lyrics" => Action::TryLyrics,
        "move-lyrics" => Action::MoveLyrics(!app.moving_lyrics),
        "try-popup" => Action::TryPopup,
        "reset-data" => Action::ResetData,
        "language" => {
            screen.open_menu(menus::languages(app), x, y);
            return None;
        }
        "open-measures" => {
            if let Some(file) = crate::telemetry::file() {
                window::show_in_folder(&file);
            }
            return None;
        }
        _ => return None,
    })
}

pub fn typed(name: &str, text: &str) -> Option<Action> {
    Some(match name {
        "deepl" => Action::TranslationKeyTyped(text.to_owned()),
        "discord-name" => Action::DiscordName(text.to_owned()),
        _ => return None,
    })
}

pub fn left_field(name: &str) -> Option<Action> {
    (name == "deepl").then_some(Action::TranslationKeyKept)
}
