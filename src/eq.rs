use crate::effects::soften;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

pub const BANDS: usize = 10;
pub const HZ: [f64; BANDS] = [32.0, 64.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0];
pub const NAMES: [&str; BANDS] = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
pub const RANGE: f32 = 12.0;
pub const PRESETS: [&str; 5] = ["Flat", "Bass Boost", "Vocal Clarity", "Late Night", "Custom"];
const CUSTOM: usize = 4;
const CURVES: [[f32; BANDS]; CUSTOM] = [
    [0.0; BANDS],
    [6.5, 6.0, 4.5, 2.0, 0.0, -0.5, 0.0, 0.0, 0.5, 1.0],
    [-3.5, -3.0, -2.0, -1.0, 0.5, 2.5, 3.5, 3.0, 1.5, 0.5],
    [-3.0, -2.0, 0.0, 1.0, 1.5, 2.0, 1.5, 0.5, -1.5, -3.0],
];
const WIDTH: f64 = 1.41;
const STEP: usize = 64;
const FADE: f64 = 0.045;
const DEVICES_KEPT: usize = 40;
const HEADROOM_SHARE: f64 = 0.85;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tune {
    pub preset: u8,
    pub custom: [f32; BANDS],
}

impl Default for Tune {
    fn default() -> Self {
        Self {
            preset: 0,
            custom: [0.0; BANDS],
        }
    }
}

impl Tune {
    pub fn gains(&self) -> [f32; BANDS] {
        CURVES.get(usize::from(self.preset)).copied().unwrap_or(self.custom)
    }

    pub fn set(&mut self, band: usize, gain: f32) {
        self.custom = self.gains();
        self.preset = CUSTOM as u8;
        self.custom[band] = (gain.clamp(-RANGE, RANGE) * 2.0).round() / 2.0;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Equalizer {
    pub on: bool,
    pub devices: BTreeMap<String, Tune>,
}

impl Equalizer {
    pub fn sanitized(mut self) -> Self {
        for tune in self.devices.values_mut() {
            tune.preset = tune.preset.min(CUSTOM as u8);
            for gain in &mut tune.custom {
                *gain = if gain.is_finite() { gain.clamp(-RANGE, RANGE) } else { 0.0 };
            }
        }
        self
    }

    pub fn tune(&self, device: &str) -> Tune {
        self.devices.get(device).cloned().unwrap_or_default()
    }

    pub fn keep(&mut self, device: &str, tune: Tune) {
        self.devices.insert(device.to_owned(), tune);
        while self.devices.len() > DEVICES_KEPT {
            let other = self.devices.keys().find(|known| *known != device).cloned();
            self.devices.remove(&other.unwrap_or_default());
        }
    }

    pub fn wanted(&self, device: &str) -> [f32; BANDS] {
        if self.on { self.tune(device).gains() } else { [0.0; BANDS] }
    }
}

#[derive(Default)]
pub struct Levels([AtomicI32; BANDS]);

impl Levels {
    pub fn set(&self, gains: [f32; BANDS]) {
        for (level, gain) in self.0.iter().zip(gains) {
            level.store((gain * 100.0).round() as i32, Relaxed);
        }
    }

    fn get(&self) -> [f64; BANDS] {
        self.0.each_ref().map(|level| f64::from(level.load(Relaxed)) / 100.0)
    }

    pub fn flat(&self) -> bool {
        self.0.iter().all(|level| level.load(Relaxed) == 0)
    }
}

#[derive(Clone, Copy)]
struct Shape([f64; 5]);

impl Shape {
    fn bell(hz: f64, db: f64, rate: f64) -> Self {
        let gain = 10f64.powf(db / 40.0);
        let (sin, cos) = (TAU * (hz / rate).min(0.46)).sin_cos();
        let alpha = sin / (2.0 * WIDTH);
        let whole = 1.0 + alpha / gain;
        Self([
            (1.0 + alpha * gain) / whole,
            -2.0 * cos / whole,
            (1.0 - alpha * gain) / whole,
            -2.0 * cos / whole,
            (1.0 - alpha / gain) / whole,
        ])
    }

    fn db_at(&self, hz: f64, rate: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.0;
        let turn = TAU * (hz / rate).min(0.5);
        let size = |c0: f64, c1: f64, c2: f64| {
            let re = c0 + c1 * turn.cos() + c2 * (2.0 * turn).cos();
            let im = c1 * turn.sin() + c2 * (2.0 * turn).sin();
            re.hypot(im).max(1e-9)
        };
        20.0 * (size(b0, b1, b2) / size(1.0, a1, a2)).log10()
    }
}

fn headroom(shapes: &[Shape; BANDS], rate: f64) -> f64 {
    let mut loudest = 0.0_f64;
    let mut hz = 24.0;
    while hz < 20_000.0 {
        loudest = loudest.max(shapes.iter().map(|shape| shape.db_at(hz, rate)).sum());
        hz *= 1.19;
    }
    for hz in HZ {
        loudest = loudest.max(shapes.iter().map(|shape| shape.db_at(hz, rate)).sum());
    }
    -loudest * HEADROOM_SHARE
}

struct Curve {
    gains: [f64; BANDS],
    shapes: [Shape; BANDS],
    past: Vec<[[f64; 2]; BANDS]>,
    trim: f64,
}

impl Curve {
    fn new(gains: [f64; BANDS], channels: usize, rate: f64) -> Self {
        let shapes = std::array::from_fn(|band| Shape::bell(HZ[band], gains[band], rate));
        let flat = gains == [0.0; BANDS];
        Self {
            gains,
            trim: if flat { 1.0 } else { 10f64.powf(headroom(&shapes, rate) / 20.0) },
            shapes,
            past: vec![[[0.0; 2]; BANDS]; channels],
        }
    }

    fn forget(&mut self) {
        self.past.fill([[0.0; 2]; BANDS]);
    }

    fn flat(&self) -> bool {
        self.gains == [0.0; BANDS]
    }

    fn step(&mut self, side: usize, sound: f64) -> f64 {
        let mut shaped = sound * self.trim;
        for (band, held) in self.past[side].iter_mut().enumerate() {
            if self.gains[band] == 0.0 {
                continue;
            }
            let [b0, b1, b2, a1, a2] = self.shapes[band].0;
            let out = b0 * shaped + held[0];
            held[0] = b1 * shaped - a1 * out + held[1];
            held[1] = b2 * shaped - a2 * out;
            shaped = out;
        }
        shaped
    }
}

pub struct Filters {
    rate: f64,
    now: Curve,
    next: Option<Curve>,
    fade: usize,
    share: f64,
    left: usize,
}

impl Filters {
    pub fn new(channels: usize, rate: u32) -> Self {
        let rate = f64::from(rate.max(1));
        Self {
            rate,
            now: Curve::new([0.0; BANDS], channels, rate),
            next: None,
            fade: 0,
            share: 0.0,
            left: 0,
        }
    }

    pub fn resting_flat(&self) -> bool {
        self.next.is_none() && self.now.flat()
    }

    pub fn heard_at(&mut self, rate: u32) {
        let rate = f64::from(rate.max(1));
        if rate != self.rate && self.next.is_none() {
            self.rate = rate;
            self.next = Some(Curve::new(self.now.gains, self.now.past.len(), rate));
            (self.fade, self.share) = (0, 0.0);
        }
    }

    fn follow(&mut self, levels: &Levels) {
        self.left = STEP;
        let wanted = levels.get();
        if self.next.is_none() && wanted != self.now.gains {
            self.next = Some(Curve::new(wanted, self.now.past.len(), self.rate));
            (self.fade, self.share) = (0, 0.0);
        }
    }

    fn turn(&mut self) {
        if self.next.is_none() {
            return;
        }
        self.fade += 1;
        let along = self.fade as f64 / (FADE * self.rate);
        self.share = 0.5 - 0.5 * (along * TAU / 2.0).cos();
        if along >= 1.0
            && let Some(next) = self.next.take()
        {
            self.now = next;
        }
    }

    pub fn step(&mut self, side: usize, sound: f32, levels: &Levels) -> f32 {
        if side == 0 {
            if self.left == 0 {
                self.follow(levels);
            }
            self.left -= 1;
            self.turn();
        }
        if side >= self.now.past.len() || self.resting_flat() {
            return sound;
        }
        let sound = f64::from(sound);
        let shaped = self.now.step(side, sound);
        let shaped = match &mut self.next {
            Some(next) => shaped + (next.step(side, sound) - shaped) * self.share,
            None => shaped,
        };
        if !shaped.is_finite() {
            self.now.forget();
            self.next.iter_mut().for_each(Curve::forget);
            return 0.0;
        }
        soften(shaped as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn response(gains: [f32; BANDS], hz: f64) -> f64 {
        let shapes = (0..BANDS).map(|band| Shape::bell(HZ[band], f64::from(gains[band]), 48_000.0));
        shapes.map(|shape| shape.db_at(hz, 48_000.0)).sum()
    }

    #[test]
    fn one_broken_sample_never_silences_the_rest_of_the_song() {
        let levels = Levels::default();
        levels.set(CURVES[1]);
        let mut filters = Filters::new(2, RATE);
        play(&mut filters, &levels, 100.0, 0..9_600, 0.2);
        for side in 0..2 {
            filters.step(side, f32::NAN, &levels);
        }
        let after = play(&mut filters, &levels, 100.0, 9_600..19_200, 0.2);
        assert!(after.iter().all(|sound| sound.is_finite()));
        assert!(after.iter().any(|sound| sound.abs() > 0.1));
    }

    fn play(filters: &mut Filters, levels: &Levels, hz: f64, frames: std::ops::Range<usize>, loud: f64) -> Vec<f32> {
        frames
            .map(|at| {
                let sound = ((at as f64 * hz * TAU / f64::from(RATE)).sin() * loud) as f32;
                let left = filters.step(0, sound, levels);
                let right = filters.step(1, sound, levels);
                assert_eq!(left, right);
                left
            })
            .collect()
    }

    fn loudness(samples: &[f32]) -> f64 {
        (samples.iter().map(|sample| f64::from(sample * sample)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    #[test]
    fn every_band_lifts_its_own_note_by_what_it_says() {
        for (band, hz) in HZ.into_iter().enumerate() {
            let levels = Levels::default();
            let mut gains = [0.0; BANDS];
            gains[band] = 6.0;
            levels.set(gains);
            let mut filters = Filters::new(2, RATE);
            let heard = play(&mut filters, &levels, hz, 0..96_000, 0.2);
            let lifted = 20.0 * (loudness(&heard[48_000..]) / (0.2 / 2f64.sqrt())).log10();
            assert!((lifted - (6.0 - 6.0 * HEADROOM_SHARE)).abs() < 0.3, "{hz}: {lifted}");
            let next = if band > 1 { band - 2 } else { band + 2 };
            assert!(response(gains, HZ[next]).abs() < 0.8, "{hz}");
        }
    }

    #[test]
    fn changing_presets_while_a_song_plays_never_clicks() {
        let levels = Levels::default();
        let mut filters = Filters::new(2, RATE);
        let mut heard = Vec::new();
        for (round, preset) in [1, 3, 0, 2, 1, 0].into_iter().enumerate() {
            levels.set(CURVES[preset]);
            heard.extend(play(&mut filters, &levels, 100.0, round * 9_600..(round + 1) * 9_600, 0.4));
        }
        let bend = |samples: &[f32]| {
            samples
                .windows(3)
                .map(|near| (near[2] - 2.0 * near[1] + near[0]).abs())
                .fold(0.0, f32::max)
        };
        let steady = 0.4 * (100.0 * TAU / f64::from(RATE)).powi(2) as f32;
        assert!(bend(&heard) < steady * 3.0, "{} {steady}", bend(&heard));
    }

    #[test]
    fn a_full_volume_song_stays_clean_with_the_bass_up() {
        let levels = Levels::default();
        levels.set(CURVES[1]);
        let mut filters = Filters::new(2, RATE);
        for hz in [40.0, 60.0, 100.0, 1_000.0] {
            let heard = play(&mut filters, &levels, hz, 0..48_000, 0.98);
            assert!(heard.iter().all(|sample| sample.abs() <= 1.0));
        }
    }

    #[test]
    fn bands_stay_on_their_notes_when_the_song_plays_faster() {
        let levels = Levels::default();
        let mut gains = [0.0; BANDS];
        gains[5] = -9.0;
        levels.set(gains);
        let mut filters = Filters::new(2, RATE);
        play(&mut filters, &levels, 800.0, 0..9_600, 0.3);
        filters.heard_at(60_000);
        let heard = play(&mut filters, &levels, 800.0, 9_600..96_000, 0.3);
        let lowered = 20.0 * (loudness(&heard[48_000..]) / (0.3 / 2f64.sqrt())).log10();
        assert!((lowered + 9.0).abs() < 0.4, "{lowered}");
    }

    #[test]
    fn going_flat_ends_exactly_as_the_song_was() {
        let levels = Levels::default();
        levels.set(CURVES[2]);
        let mut filters = Filters::new(2, RATE);
        play(&mut filters, &levels, 300.0, 0..9_600, 0.3);
        assert!(!filters.resting_flat());
        levels.set([0.0; BANDS]);
        play(&mut filters, &levels, 300.0, 9_600..200_000, 0.3);
        assert!(filters.resting_flat());
        for at in 0..200 {
            let sound = (at as f32 * 0.1).sin() * 0.5;
            assert!((filters.step(0, sound, &levels) - sound).abs() < 1e-6);
            filters.step(1, sound, &levels);
        }
    }

    #[test]
    fn every_device_keeps_its_own_tune_and_touching_a_preset_makes_it_yours() {
        let mut equalizer = Equalizer {
            on: true,
            ..Equalizer::default()
        };
        let mut tune = equalizer.tune("Headphones");
        tune.preset = 1;
        tune.set(9, 3.2);
        assert_eq!((tune.preset, tune.custom[0], tune.custom[9]), (4, 6.5, 3.0));
        equalizer.keep("Headphones", tune);
        assert_eq!(equalizer.wanted("Speakers"), [0.0; BANDS]);
        assert_eq!(equalizer.wanted("Headphones")[9], 3.0);
        equalizer.on = false;
        assert_eq!(equalizer.wanted("Headphones"), [0.0; BANDS]);
        for number in 0..60 {
            equalizer.keep(&format!("{number}"), Tune::default());
        }
        assert_eq!(equalizer.devices.len(), DEVICES_KEPT);
        let odd: Equalizer = serde_json::from_str(r#"{"devices":{"a":{"preset":99,"custom":[90,0,0,0,0,0,0,0,0,-90]}}}"#).unwrap();
        let odd = odd.sanitized().tune("a");
        assert_eq!((odd.preset, odd.custom[0], odd.custom[9]), (4, RANGE, -RANGE));
    }

    #[test]
    #[ignore = "a speed measurement, run it in release"]
    fn a_minute_of_music_costs_little() {
        let levels = Levels::default();
        levels.set(CURVES[2]);
        let mut filters = Filters::new(2, RATE);
        let started = std::time::Instant::now();
        play(&mut filters, &levels, 440.0, 0..RATE as usize * 60, 0.3);
        println!("a minute of sound takes {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
    }
}
