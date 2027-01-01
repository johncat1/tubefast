use crate::meter::{AWAY, Away, KINDS, Kind, Tally};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CROSSFADE_LONGEST: f32 = 10.0;
const USUAL_LYRICS_SIZE: f32 = 0.33;
pub const DJ_SHORTEST: f32 = 6.0;
pub const DJ_LONGEST: f32 = 14.0;
pub const CROSSFADE_SHORTEST: f32 = 1.0;
const NIGHTCORE_SLOWEST: f32 = 1.1;
const NIGHTCORE_FASTEST: f32 = 1.4;
const HOTSPOTS_KEPT: usize = 50;
pub const DISLIKES_KEPT: usize = 5000;

static SAVING: AtomicU8 = AtomicU8::new(Saving::Off as u8);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Saving {
    Off,
    On,
    Extreme,
}

pub fn saving() -> Saving {
    match SAVING.load(Relaxed) {
        2 => Saving::Extreme,
        1 => Saving::On,
        _ => Saving::Off,
    }
}

pub fn frugal() -> bool {
    saving() != Saving::Off
}

pub fn save_data(how: Saving) -> bool {
    SAVING.swap(how as u8, Relaxed) != how as u8
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plugins {
    pub slowed: bool,
    pub nightcore: bool,
    pub nightcore_level: f32,
    pub reverb: bool,
    pub reverb_amount: f32,
    pub auto_sound: bool,
    pub auto_strength: f32,
    pub motion: bool,
    pub crossfade: bool,
    pub crossfade_seconds: f32,
    pub dj: bool,
    pub dj_seconds: f32,
    pub weather: bool,
    pub rain: f32,
    pub waves: f32,
    pub visualizer: bool,
    pub skip_disliked: bool,
    pub smart_shuffle: bool,
    pub song_popup: bool,
    pub popup_corner: u8,
    pub game_lyrics: bool,
    pub lyrics_low: bool,
    pub lyrics_look: u8,
    pub lyrics_size: f32,
    pub lyrics_spot: Option<[f32; 2]>,
    pub lyrics_everywhere: bool,
    pub game_mode: bool,
    pub game_level: f32,
    pub smart_volume: bool,
    pub hotspot_saver: bool,
    pub extreme_saver: bool,
    pub auto_saver: bool,
    pub saver_followed: Option<bool>,
    pub hotspots: Vec<String>,
    pub abyss: bool,
}

impl Default for Plugins {
    fn default() -> Self {
        Self {
            slowed: false,
            nightcore: false,
            nightcore_level: 0.5,
            reverb: false,
            reverb_amount: 0.3,
            auto_sound: false,
            auto_strength: 0.7,
            motion: true,
            crossfade: false,
            crossfade_seconds: 4.0,
            dj: false,
            dj_seconds: 10.0,
            weather: false,
            rain: 0.5,
            waves: 0.35,
            visualizer: false,
            skip_disliked: true,
            smart_shuffle: true,
            song_popup: true,
            popup_corner: 3,
            game_lyrics: false,
            lyrics_low: false,
            lyrics_look: 0,
            lyrics_size: USUAL_LYRICS_SIZE,
            lyrics_spot: None,
            lyrics_everywhere: true,
            game_mode: false,
            game_level: 0.35,
            smart_volume: true,
            hotspot_saver: false,
            extreme_saver: false,
            auto_saver: true,
            saver_followed: None,
            hotspots: Vec::new(),
            abyss: true,
        }
    }
}

impl Plugins {
    pub fn sanitized(mut self) -> Self {
        let sound = |level: f32, otherwise: f32| if level.is_finite() { level.clamp(0.0, 1.0) } else { otherwise };
        let usual = Self::default();
        self.rain = sound(self.rain, usual.rain);
        self.waves = sound(self.waves, usual.waves);
        self.reverb_amount = sound(self.reverb_amount, usual.reverb_amount);
        self.nightcore_level = sound(self.nightcore_level, usual.nightcore_level);
        self.popup_corner %= crate::popup::CORNERS;
        self.lyrics_look %= crate::captions::STYLES.len() as u8;
        self.lyrics_size = sound(self.lyrics_size, usual.lyrics_size);
        self.lyrics_spot = self.lyrics_spot.filter(|spot| spot.iter().all(|share| (0.0..=1.0).contains(share)));
        self.hotspots.truncate(HOTSPOTS_KEPT);
        self.nightcore &= !self.slowed;
        self.crossfade &= !self.dj;
        self.auto_strength = sound(self.auto_strength, usual.auto_strength);
        self.game_level = sound(self.game_level, usual.game_level);
        self.crossfade_seconds = if self.crossfade_seconds.is_finite() {
            self.crossfade_seconds.clamp(CROSSFADE_SHORTEST, CROSSFADE_LONGEST).round()
        } else {
            usual.crossfade_seconds
        };
        self.dj_seconds = if self.dj_seconds.is_finite() {
            self.dj_seconds.clamp(DJ_SHORTEST, DJ_LONGEST).round()
        } else {
            usual.dj_seconds
        };
        self
    }

    pub fn reset(&self) -> Self {
        Self {
            hotspot_saver: self.hotspot_saver,
            extreme_saver: self.extreme_saver,
            auto_saver: self.auto_saver,
            saver_followed: self.saver_followed,
            hotspots: self.hotspots.clone(),
            ..Self::default()
        }
    }

    pub fn follow(&mut self, hotspot: Option<bool>) -> bool {
        let before = self.hotspot_saver;
        if !self.auto_saver {
            self.saver_followed = None;
        } else if let Some(hotspot) = hotspot {
            let first_look = self.saver_followed.is_none();
            if self.saver_followed.replace(hotspot) != Some(hotspot) {
                self.hotspot_saver = hotspot || first_look && before;
            }
        }
        self.hotspot_saver != before
    }

    pub fn chosen_by_hand(&self) -> bool {
        self.auto_saver && self.saver_followed.is_some_and(|hotspot| hotspot != self.hotspot_saver)
    }

    pub fn mark_hotspot(&mut self, name: &str) {
        if self.hotspots.iter().any(|known| known == name) {
            self.hotspots.retain(|known| known != name);
        } else {
            self.hotspots.insert(0, name.to_owned());
        }
    }

    pub fn saving(&self) -> Saving {
        match (self.hotspot_saver, self.extreme_saver) {
            (false, _) => Saving::Off,
            (true, false) => Saving::On,
            (true, true) => Saving::Extreme,
        }
    }

    pub fn nightcore_speed(&self) -> f32 {
        NIGHTCORE_SLOWEST + (NIGHTCORE_FASTEST - NIGHTCORE_SLOWEST) * self.nightcore_level
    }

    pub fn next_speed(&self) -> Self {
        Self {
            slowed: !self.slowed && !self.nightcore,
            nightcore: self.slowed,
            ..self.clone()
        }
    }

    pub fn dj_length(&self) -> Duration {
        if self.dj {
            Duration::from_secs_f32(self.dj_seconds)
        } else {
            Duration::ZERO
        }
    }

    pub fn crossfade_length(&self) -> Duration {
        if self.crossfade {
            Duration::from_secs_f32(self.crossfade_seconds)
        } else {
            Duration::ZERO
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DataUsed {
    pub bytes: u64,
    pub since: u64,
    pub kinds: [u64; KINDS],
    pub replayed: u64,
    pub pinned: u64,
    pub shrunk: u64,
    pub away: [u64; AWAY],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spending {
    pub used: u64,
    pub pinned: u64,
    pub replayed: u64,
    pub shrunk: u64,
}

impl Spending {
    pub fn saved(&self) -> u64 {
        self.pinned + self.replayed + self.shrunk
    }
}

pub fn amount(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => "Under 1 MB".to_owned(),
        1_000_000..1_000_000_000 => format!("{} MB", bytes / 1_000_000),
        _ => format!("{:.2} GB", bytes as f64 / 1e9),
    }
}

fn today() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() / 86_400)
}

impl DataUsed {
    pub fn fresh() -> Self {
        Self {
            since: today(),
            ..Self::default()
        }
    }

    pub fn with(&self, more: &Tally) -> Self {
        Self {
            bytes: self.bytes + more.used.iter().sum::<u64>(),
            since: self.since,
            kinds: std::array::from_fn(|kind| self.kinds[kind] + more.used[kind]),
            replayed: self.replayed + more.replayed,
            pinned: self.pinned + more.pinned,
            shrunk: self.shrunk + more.shrunk,
            away: std::array::from_fn(|at| self.away[at] + more.away[at]),
        }
    }

    pub fn everywhere(&self) -> Spending {
        Spending {
            used: self.bytes,
            pinned: self.pinned,
            replayed: self.replayed.saturating_sub(self.pinned),
            shrunk: self.shrunk,
        }
    }

    pub fn on_hotspots(&self) -> Spending {
        let away = |what: Away| self.away[what as usize];
        Spending {
            used: away(Away::Used),
            pinned: away(Away::Pinned),
            replayed: away(Away::Replayed).saturating_sub(away(Away::Pinned)),
            shrunk: away(Away::Shrunk),
        }
    }

    pub fn went_on(&self) -> String {
        let named = [
            (Kind::Songs, "Songs"),
            (Kind::Covers, "covers"),
            (Kind::Lyrics, "lyrics"),
            (Kind::Pages, "pages"),
            (Kind::Updates, "updates"),
        ];
        let parts = named.map(|(kind, name)| match self.kinds[kind as usize] {
            bytes @ 0..1_000_000 => format!("{name} {:.1} MB", bytes as f64 / 1e6),
            bytes => format!("{name} {}", amount(bytes)),
        });
        parts.join(", ")
    }

    pub fn spared(&self) -> String {
        let kept = |bytes: u64| Some(amount(bytes)).filter(|_| bytes >= 1_000_000);
        match (kept(self.replayed), kept(self.shrunk)) {
            (Some(replayed), Some(shrunk)) => format!("Saved about {replayed} by replaying, {shrunk} with smaller audio"),
            (Some(replayed), None) => format!("Saved about {replayed} by replaying kept songs and covers"),
            (None, Some(shrunk)) => format!("Saved about {shrunk} with smaller audio"),
            (None, None) => "What replays and smaller audio save shows here".to_owned(),
        }
    }

    pub fn describe(&self) -> String {
        let amount = amount(self.bytes);
        match today().saturating_sub(self.since) {
            _ if self.since == 0 => format!("{amount} used"),
            0 => format!("{amount} used today"),
            1 => format!("{amount} used since yesterday"),
            days => format!("{amount} used in {days} days"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_button_goes_slowed_then_nightcore_then_normal() {
        let states = std::iter::successors(Some(Plugins::default()), |plugins| Some(plugins.next_speed().sanitized()));
        let seen: Vec<_> = states.take(4).map(|plugins| (plugins.slowed, plugins.nightcore)).collect();
        assert_eq!(seen, [(false, false), (true, false), (false, true), (false, false)]);
        assert!((Plugins::default().nightcore_speed() - 1.25).abs() < 1e-6);
    }

    #[test]
    fn hotspot_spending_is_kept_apart_and_nothing_is_counted_as_saved_twice() {
        let more = Tally {
            used: [1, 2, 3, 4, 5],
            replayed: 100,
            pinned: 60,
            shrunk: 7,
            away: [9, 50, 30, 2],
        };
        let used: DataUsed = serde_json::from_str(r#"{"bytes":10,"since":3}"#).unwrap();
        let used = used.with(&more);
        let (all, away) = (used.everywhere(), used.on_hotspots());
        assert_eq!((all.used, all.pinned, all.replayed, all.saved()), (25, 60, 40, 107));
        assert_eq!((away.used, away.pinned, away.replayed, away.saved()), (9, 30, 20, 52));
    }

    #[test]
    fn a_reset_never_turns_the_data_saver_off() {
        let changed = Plugins {
            hotspot_saver: true,
            extreme_saver: true,
            nightcore: true,
            ..Plugins::default()
        };
        let reset = changed.reset();
        assert_eq!((reset.saving(), reset.nightcore), (Saving::Extreme, false));
        assert_eq!(reset.reset(), reset);
    }

    #[test]
    fn the_data_saver_follows_the_network_until_you_choose_yourself() {
        let mut plugins = Plugins::default();
        assert!(!plugins.follow(None) && !plugins.follow(Some(false)));
        assert!(plugins.follow(Some(true)) && plugins.hotspot_saver && !plugins.chosen_by_hand());
        assert!(!plugins.follow(None) && plugins.hotspot_saver);
        plugins.hotspot_saver = false;
        assert!(!plugins.follow(Some(true)) && !plugins.hotspot_saver && plugins.chosen_by_hand());
        let mut reopened: Plugins = serde_json::from_str(&serde_json::to_string(&plugins).unwrap()).unwrap();
        assert!(!reopened.follow(Some(true)) && !reopened.hotspot_saver);
        reopened.follow(Some(false));
        assert!(!reopened.chosen_by_hand());
        assert!(reopened.follow(Some(true)) && reopened.follow(Some(false)) && !reopened.hotspot_saver);
        reopened.auto_saver = false;
        assert!(!reopened.follow(Some(true)) && !reopened.hotspot_saver);
        reopened.auto_saver = true;
        assert!(reopened.follow(Some(true)) && reopened.hotspot_saver);
    }

    #[test]
    fn a_data_saver_that_was_already_on_stays_on_until_the_network_changes() {
        let mut plugins: Plugins = serde_json::from_str(r#"{"hotspot_saver":true}"#).unwrap();
        assert!(plugins.auto_saver && !plugins.follow(Some(false)));
        assert!(plugins.hotspot_saver && plugins.chosen_by_hand());
        plugins.follow(Some(true));
        assert!(plugins.follow(Some(false)) && !plugins.hotspot_saver);
    }

    #[test]
    fn marking_a_network_is_remembered_and_can_be_taken_back() {
        let mut plugins = Plugins::default();
        plugins.mark_hotspot("My iPhone");
        assert_eq!(plugins.reset().hotspots, ["My iPhone"]);
        plugins.mark_hotspot("My iPhone");
        assert!(plugins.hotspots.is_empty());
    }

    #[test]
    fn the_old_hotspot_saver_choice_carries_over_and_extreme_starts_off() {
        for (old, now) in [
            (r#"{"hotspot_saver":true,"rain":0.2}"#, Saving::On),
            (r#"{"hotspot_saver":false}"#, Saving::Off),
            ("{}", Saving::Off),
        ] {
            let plugins: Plugins = serde_json::from_str(old).unwrap();
            assert_eq!(plugins.sanitized().saving(), now, "{old}");
        }
        let extreme = Plugins {
            hotspot_saver: true,
            extreme_saver: true,
            ..Plugins::default()
        };
        let written = serde_json::to_string(&extreme).unwrap();
        assert!(written.contains(r#""hotspot_saver":true"#));
        assert_eq!(serde_json::from_str::<Plugins>(&written).unwrap().saving(), Saving::Extreme);
        let paused = Plugins {
            hotspot_saver: false,
            ..extreme
        };
        assert_eq!(paused.saving(), Saving::Off);
    }

    #[test]
    fn odd_saved_values_become_usable_ones() {
        let odd = Plugins {
            crossfade_seconds: 900.0,
            rain: f32::NAN,
            waves: -3.0,
            ..Plugins::default()
        };
        let usable = odd.sanitized();
        assert_eq!((usable.crossfade_seconds, usable.rain, usable.waves), (10.0, 0.5, 0.0));
        assert_eq!(usable.crossfade_length(), Duration::ZERO);
    }

    #[test]
    fn data_is_described_in_plain_words() {
        let used = |bytes, since| DataUsed {
            bytes,
            since,
            ..DataUsed::default()
        };
        let earlier = today() - 3;
        assert_eq!(used(500, earlier).describe(), "Under 1 MB used in 3 days");
        assert_eq!(used(42_500_000, earlier).describe(), "42 MB used in 3 days");
        assert_eq!(used(1_250_000_000, today()).describe(), "1.25 GB used today");
    }

    #[test]
    fn data_is_split_by_what_it_went_on_and_what_was_spared() {
        let mut more = Tally::default();
        more.used[Kind::Songs as usize] = 30_000_000;
        more.used[Kind::Lyrics as usize] = 40_000;
        more.replayed = 12_000_000;
        let used = DataUsed::fresh().with(&more).with(&more);
        assert_eq!((used.bytes, used.replayed), (60_080_000, 24_000_000));
        assert_eq!(
            used.went_on(),
            "Songs 60 MB, covers 0.0 MB, lyrics 0.1 MB, pages 0.0 MB, updates 0.0 MB"
        );
        assert_eq!(used.spared(), "Saved about 24 MB by replaying kept songs and covers");
        let both = DataUsed { shrunk: 9_000_000, ..used };
        assert_eq!(both.spared(), "Saved about 24 MB by replaying, 9 MB with smaller audio");
    }

    #[test]
    fn data_counted_by_an_older_version_is_kept() {
        let old: DataUsed = serde_json::from_str(r#"{"bytes":7000000,"since":20000}"#).unwrap();
        assert_eq!((old.bytes, old.since, old.kinds), (7_000_000, 20_000, [0; KINDS]));
    }
}
