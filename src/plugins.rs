use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CROSSFADE_LONGEST: f32 = 10.0;
const CROSSFADE_SHORTEST: f32 = 1.0;
const NIGHTCORE_SLOWEST: f32 = 1.1;
const NIGHTCORE_FASTEST: f32 = 1.4;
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
    pub game_mode: bool,
    pub game_level: f32,
    pub smart_volume: bool,
    pub hotspot_saver: bool,
    pub extreme_saver: bool,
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
            game_mode: false,
            game_level: 0.35,
            smart_volume: true,
            hotspot_saver: false,
            extreme_saver: false,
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
        self.nightcore &= !self.slowed;
        self.crossfade &= !self.dj;
        self.auto_strength = sound(self.auto_strength, usual.auto_strength);
        self.game_level = sound(self.game_level, usual.game_level);
        self.crossfade_seconds = if self.crossfade_seconds.is_finite() {
            self.crossfade_seconds.clamp(CROSSFADE_SHORTEST, CROSSFADE_LONGEST).round()
        } else {
            usual.crossfade_seconds
        };
        self
    }

    pub fn reset(&self) -> Self {
        Self {
            hotspot_saver: self.hotspot_saver,
            extreme_saver: self.extreme_saver,
            ..Self::default()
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
}

fn today() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() / 86_400)
}

impl DataUsed {
    pub fn fresh() -> Self {
        Self { bytes: 0, since: today() }
    }

    pub fn describe(&self, more: u64) -> String {
        let bytes = self.bytes + more;
        let amount = match bytes {
            0..1_000_000 => "Under 1 MB".to_owned(),
            1_000_000..1_000_000_000 => format!("{} MB", bytes / 1_000_000),
            _ => format!("{:.2} GB", bytes as f64 / 1e9),
        };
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
        let used = DataUsed {
            bytes: 0,
            since: today() - 3,
        };
        assert_eq!(used.describe(500), "Under 1 MB used in 3 days");
        assert_eq!(used.describe(42_500_000), "42 MB used in 3 days");
        assert_eq!(DataUsed::fresh().describe(1_250_000_000), "1.25 GB used today");
    }
}
