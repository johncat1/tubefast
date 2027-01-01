use crate::eq::{Filters, Levels};
use rodio::Source;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::Duration;

pub const BANDS: usize = 28;
const SLOWED_SPEED: f32 = 0.85;
const USUAL_SPEED: u32 = 1000;
const FULL: u32 = 1000;
const BLOCK: usize = 512;
const WINDOW: usize = 1024;
const DUCK_DOWN_MS: f32 = 250.0;
const DUCK_UP_MS: f32 = 900.0;
const SLOWED_WET: f32 = 0.34;
const FULL_WET: f32 = 0.62;
const DRY_GIVEN_UP: f32 = 0.55;
const TONES: usize = 4;
const TONE_EDGES_HZ: [f32; TONES + 1] = [40.0, 150.0, 600.0, 4_000.0, 14_000.0];
const TONE_TARGET_DB: [f32; TONES] = [2.5, 0.0, -7.0, -17.0];
const TONE_LIMIT_DB: f32 = 4.5;
const TONE_SHARE: f32 = 0.6;
const TONE_SPEED: f32 = 0.02;
const REVERB_IN: f32 = 0.16;
const REVERB_LOW_CUT_HZ: f32 = 260.0;
const KNEE: f32 = 0.88;
const COMBS: [usize; 4] = [1557, 1617, 1491, 1422];
const ALLPASSES: [usize; 2] = [225, 556];
const REVERB_RATE: f32 = 44_100.0;
const SPREAD: usize = 23;
const FEEDBACK: f32 = 0.82;
const DAMPING: f32 = 0.35;
const WEATHER_RATE: f32 = 32_000.0;
const LOWEST_HZ: f32 = 45.0;
const HIGHEST_HZ: f32 = 13_000.0;
const QUIETEST_DB: f32 = -62.0;
const GLIDE_MS: f32 = 60.0;
const SETTLED: f32 = 1e-4;

#[derive(Clone, Copy, Default)]
struct Level {
    at: f32,
    to: f32,
}

impl Level {
    fn glide(&mut self, share: f32) {
        self.at += (self.to - self.at) * share;
        if (self.to - self.at).abs() < SETTLED {
            self.at = self.to;
        }
    }

    fn silent(self) -> bool {
        self.at == 0.0 && self.to == 0.0
    }
}

pub struct Controls {
    pub eq: Levels,
    slowed: AtomicBool,
    nightcore: AtomicU32,
    reverb: AtomicU32,
    polish: AtomicU32,
    rain: AtomicU32,
    waves: AtomicU32,
    duck: AtomicU32,
    fade_ms: AtomicU32,
    watched: AtomicBool,
    mini_watched: AtomicBool,
    bands: [AtomicU32; BANDS],
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            eq: Levels::default(),
            slowed: AtomicBool::new(false),
            nightcore: AtomicU32::new(USUAL_SPEED),
            reverb: AtomicU32::new(0),
            polish: AtomicU32::new(0),
            rain: AtomicU32::new(0),
            waves: AtomicU32::new(0),
            duck: AtomicU32::new(FULL),
            fade_ms: AtomicU32::new(0),
            watched: AtomicBool::new(false),
            mini_watched: AtomicBool::new(false),
            bands: std::array::from_fn(|_| AtomicU32::new(0)),
        }
    }
}

fn thousandths(level: f32) -> u32 {
    (level.clamp(0.0, 1.0) * FULL as f32) as u32
}

impl Controls {
    pub fn set_slowed(&self, slowed: bool) {
        self.slowed.store(slowed, Relaxed);
    }

    pub fn set_nightcore(&self, speed: Option<f32>) {
        let speed = speed.map_or(USUAL_SPEED, |speed| (speed * USUAL_SPEED as f32).round() as u32);
        self.nightcore.store(speed, Relaxed);
    }

    pub fn speed(&self) -> f32 {
        if self.slowed.load(Relaxed) {
            SLOWED_SPEED
        } else {
            self.nightcore.load(Relaxed) as f32 / USUAL_SPEED as f32
        }
    }

    pub fn set_reverb(&self, amount: f32) {
        self.reverb.store(thousandths(amount), Relaxed);
    }

    pub fn set_polish(&self, strength: f32) {
        self.polish.store(thousandths(strength), Relaxed);
    }

    pub fn set_weather(&self, rain: f32, waves: f32) {
        self.rain.store(thousandths(rain), Relaxed);
        self.waves.store(thousandths(waves), Relaxed);
    }

    pub fn set_duck(&self, level: f32) {
        self.duck.store(thousandths(level), Relaxed);
    }

    pub fn quieted(&self) -> bool {
        self.duck.load(Relaxed) < FULL
    }

    pub fn fade_weather(&self, over: Option<Duration>) {
        self.fade_ms.store(over.map_or(0, |over| over.as_millis().max(1) as u32), Relaxed);
    }

    pub fn watch(&self, watched: bool) {
        self.watched.store(watched, Relaxed);
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn watch_mini(&self, watched: bool) {
        self.mini_watched.store(watched, Relaxed);
    }

    fn any_watching(&self) -> bool {
        self.watched.load(Relaxed) || self.mini_watched.load(Relaxed)
    }

    #[cfg(feature = "demo")]
    pub fn pretend(&self, time: f32) {
        let beat = 1.0 - (time * 1.6).fract();
        for (at, slot) in self.bands.iter().enumerate() {
            let along = at as f32 / BANDS as f32;
            let wave = 0.5 + 0.5 * (at as f32 * 1.7 + time * (2.0 + along * 5.0)).sin();
            let level = (1.0 - along * 0.75) * (0.25 + 0.45 * wave + 0.4 * beat * (1.0 - along));
            slot.store(level.clamp(0.0, 1.0).to_bits(), Relaxed);
        }
    }

    pub fn bands(&self) -> [f32; BANDS] {
        std::array::from_fn(|band| f32::from_bits(self.bands[band].load(Relaxed)))
    }

    fn busy(&self) -> bool {
        self.slowed.load(Relaxed)
            || self.any_watching()
            || !self.eq.flat()
            || self.reverb.load(Relaxed) > 0
            || self.polish.load(Relaxed) > 0
            || self.rain.load(Relaxed) > 0
            || self.waves.load(Relaxed) > 0
            || self.duck.load(Relaxed) < FULL
    }
}

struct Delay {
    line: Vec<f32>,
    at: usize,
    held: f32,
}

impl Delay {
    fn new(length: usize) -> Self {
        Self {
            line: vec![0.0; length.max(1)],
            at: 0,
            held: 0.0,
        }
    }

    fn step(&mut self, input: f32) -> f32 {
        let out = std::mem::replace(&mut self.line[self.at], input);
        self.at = (self.at + 1) % self.line.len();
        out
    }

    fn comb(&mut self, input: f32) -> f32 {
        let out = self.line[self.at];
        self.held = out * (1.0 - DAMPING) + self.held * DAMPING;
        self.step(input + self.held * FEEDBACK)
    }

    fn allpass(&mut self, input: f32) -> f32 {
        let out = self.line[self.at];
        self.step(input + out * 0.5);
        out - input
    }
}

struct Reverb {
    combs: [Delay; 4],
    allpasses: [Delay; 2],
    bass: f32,
    bass_share: f32,
    open: f32,
}

impl Reverb {
    fn new(rate: u32, side: usize) -> Self {
        let sized = |length: usize| Delay::new(((length + side * SPREAD) as f32 * rate as f32 / REVERB_RATE) as usize);
        Self {
            combs: COMBS.map(sized),
            allpasses: ALLPASSES.map(sized),
            bass: 0.0,
            bass_share: 1.0 - (-TAU * REVERB_LOW_CUT_HZ / rate.max(1) as f32).exp(),
            open: 0.0,
        }
    }

    fn step(&mut self, input: f32, wet_level: f32, glide: f32) -> f32 {
        self.open += (1.0 - self.open) * glide;
        self.bass += self.bass_share * (input - self.bass);
        let send = (input - self.bass) * REVERB_IN * self.open;
        let gathered: f32 = self.combs.iter_mut().map(|comb| comb.comb(send)).sum();
        let wet = self.allpasses.iter_mut().fold(gathered, |sound, allpass| allpass.allpass(sound));
        input * (1.0 - wet_level * DRY_GIVEN_UP) + wet * wet_level
    }
}

#[derive(Clone, Copy)]
struct Filter {
    shape: [f32; 5],
    to: [f32; 5],
    turn: [f32; 5],
    past: [f32; 2],
}

impl Filter {
    fn at_rest((kind, hz): (Curve, f32), rate: u32) -> Self {
        let shape = curve(kind, hz, 0.0, rate as f32);
        Self {
            shape,
            to: shape,
            turn: [0.0; 5],
            past: [0.0; 2],
        }
    }

    fn become_shape(&mut self, shape: [f32; 5]) {
        self.shape = self.to;
        self.to = shape;
        self.turn = std::array::from_fn(|at| (shape[at] - self.shape[at]) / WINDOW as f32);
    }

    fn step(&mut self, input: f32) -> f32 {
        for (part, turn) in self.shape.iter_mut().zip(self.turn) {
            *part += turn;
        }
        let [b0, b1, b2, a1, a2] = self.shape;
        let out = b0 * input + self.past[0];
        self.past[0] = b1 * input - a1 * out + self.past[1];
        self.past[1] = b2 * input - a2 * out;
        out
    }
}

#[derive(Clone, Copy)]
enum Curve {
    LowShelf,
    Bell,
    HighShelf,
}

const TONE_CURVES: [(Curve, f32); TONES] = [
    (Curve::LowShelf, 120.0),
    (Curve::Bell, 320.0),
    (Curve::Bell, 2_400.0),
    (Curve::HighShelf, 6_500.0),
];

fn curve(kind: Curve, hz: f32, db: f32, rate: f32) -> [f32; 5] {
    let gain = 10f32.powf(db / 40.0);
    let turn = TAU * (hz / rate).min(0.45);
    let (sin, cos) = turn.sin_cos();
    let raw = match kind {
        Curve::Bell => {
            let alpha = sin / 1.4;
            [
                1.0 + alpha * gain,
                -2.0 * cos,
                1.0 - alpha * gain,
                1.0 + alpha / gain,
                -2.0 * cos,
                1.0 - alpha / gain,
            ]
        }
        Curve::LowShelf | Curve::HighShelf => {
            let side = if matches!(kind, Curve::LowShelf) { 1.0 } else { -1.0 };
            let (up, down) = (gain + 1.0, gain - 1.0);
            let slope = gain.sqrt() * sin * std::f32::consts::SQRT_2;
            let tilt = side * cos;
            [
                gain * (up - down * tilt + slope),
                side * 2.0 * gain * (down - up * tilt),
                gain * (up - down * tilt - slope),
                up + down * tilt + slope,
                side * -2.0 * (down + up * tilt),
                up + down * tilt - slope,
            ]
        }
    };
    [raw[0] / raw[3], raw[1] / raw[3], raw[2] / raw[3], raw[4] / raw[3], raw[5] / raw[3]]
}

struct Polish {
    heard: [f32; TONES],
    gains: [f32; TONES],
    filters: Vec<[Filter; TONES]>,
    before: f32,
    after: f32,
    trim: f32,
    trim_to: f32,
    trim_turn: f32,
}

impl Polish {
    fn new(channels: usize, rate: u32) -> Self {
        Self {
            heard: [0.0; TONES],
            gains: [0.0; TONES],
            filters: vec![TONE_CURVES.map(|tone| Filter::at_rest(tone, rate)); channels],
            before: 0.0,
            after: 0.0,
            trim: 1.0,
            trim_to: 1.0,
            trim_turn: 0.0,
        }
    }

    fn settled(&self) -> bool {
        self.gains.iter().all(|gain| gain.abs() < 0.004) && (self.trim - 1.0).abs() < 0.001
    }

    fn listen(&mut self, tones: [f32; TONES], strength: f32, rate: u32) {
        if tones.iter().sum::<f32>() > 1e-7 {
            let first = self.heard.iter().sum::<f32>() == 0.0;
            let speed = if first { 1.0 } else { TONE_SPEED };
            for (known, now) in self.heard.iter_mut().zip(tones) {
                *known += (now - *known) * speed;
            }
            let db = self.heard.map(|power| 10.0 * power.max(1e-9).log10());
            let offset: f32 = (0..TONES).map(|tone| db[tone] - TONE_TARGET_DB[tone]).sum::<f32>() / TONES as f32;
            for tone in 0..TONES {
                let missing = TONE_TARGET_DB[tone] + offset - db[tone];
                let wanted = (missing * TONE_SHARE).clamp(-TONE_LIMIT_DB, TONE_LIMIT_DB) * strength;
                self.gains[tone] += (wanted - self.gains[tone]) * TONE_SPEED * 2.0;
            }
        }
        for filters in &mut self.filters {
            for (tone, filter) in filters.iter_mut().enumerate() {
                let (kind, hz) = TONE_CURVES[tone];
                filter.become_shape(curve(kind, hz, self.gains[tone], rate as f32));
            }
        }
        self.trim = self.trim_to;
        if self.after > 1e-6 {
            let even = (self.before / self.after).sqrt().clamp(0.6, 1.3);
            self.trim_to += (even - self.trim) * 0.08;
        }
        self.trim_turn = (self.trim_to - self.trim) / WINDOW as f32;
        (self.before, self.after) = (self.before * 0.95, self.after * 0.95);
    }

    fn step(&mut self, side: usize, input: f32) -> f32 {
        let Some(filters) = self.filters.get_mut(side) else { return input };
        let shaped = filters.iter_mut().fold(input, |sound, filter| filter.step(sound));
        self.before += input * input;
        self.after += shaped * shaped;
        if side == 0 {
            self.trim += self.trim_turn;
        }
        shaped * self.trim
    }
}

fn tones(samples: &[f32], rate: u32) -> [f32; TONES] {
    let (real, imaginary) = transform(samples);
    let bin = |hz: f32| ((hz * WINDOW as f32 / rate.max(1) as f32) as usize).clamp(1, WINDOW / 2 - 1);
    std::array::from_fn(|tone| {
        let (from, to) = (
            bin(TONE_EDGES_HZ[tone]),
            bin(TONE_EDGES_HZ[tone + 1]).max(bin(TONE_EDGES_HZ[tone]) + 1),
        );
        (from..to).map(|at| real[at].powi(2) + imaginary[at].powi(2)).sum::<f32>() / (WINDOW * WINDOW) as f32
    })
}

pub fn soften(sound: f32) -> f32 {
    let over = sound.abs() - KNEE;
    if over <= 0.0 {
        return sound;
    }
    let room = 1.0 - KNEE;
    (KNEE + room * (over / room).tanh()).copysign(sound)
}

struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }

    fn signed(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
}

struct Weather {
    noise: Noise,
    speed: f32,
    rain: (f32, f32),
    drop: (f32, f32, f32),
    wave: (f32, f32),
    swell: f32,
}

impl Weather {
    fn new(rate: u32, side: usize) -> Self {
        Self {
            noise: Noise(0x9E37_79B9 ^ (side as u32 + 1).wrapping_mul(0x85EB_CA6B)),
            speed: WEATHER_RATE / rate.max(1) as f32,
            rain: (0.0, 0.0),
            drop: (0.0, 0.0, 0.0),
            wave: (0.0, 0.0),
            swell: side as f32 * 0.35,
        }
    }

    fn smooth(&self, share: f32) -> f32 {
        1.0 - (1.0 - share).powf(self.speed)
    }

    fn step(&mut self, shares: &[f32; 4], rain: f32, waves: f32) -> f32 {
        let mut sound = 0.0;
        if rain > 0.0 {
            self.rain.0 += shares[0] * (self.noise.signed() - self.rain.0);
            self.rain.1 += shares[1] * (self.rain.0 - self.rain.1);
            if self.noise.next() < 0.0011 * self.speed {
                self.drop = (self.noise.next() * 0.34, 0.25 + self.noise.next() * 0.5, 0.0);
            }
            let (loud, pitch, age) = self.drop;
            self.drop.2 += self.speed;
            let tick = if age < 90.0 {
                loud * (age * pitch).sin() * (-age / 18.0).exp()
            } else {
                0.0
            };
            sound += ((self.rain.0 - self.rain.1) * 0.3 + tick) * rain;
        }
        if waves > 0.0 {
            self.swell = (self.swell + self.speed * TAU / (8.0 * WEATHER_RATE)) % TAU;
            let crest = 0.5 + 0.5 * self.swell.sin();
            let height = 0.3 + 0.7 * crest * crest;
            self.wave.0 += shares[2] * (self.noise.signed() - self.wave.0);
            self.wave.1 += shares[3] * (self.wave.0 - self.wave.1);
            sound += (self.wave.1 * 3.1 + (self.wave.0 - self.wave.1) * 0.8 * height) * height * 0.8 * waves;
        }
        sound
    }

    fn shares(&self) -> [f32; 4] {
        [0.42, 0.06, 0.035, 0.1].map(|share| self.smooth(share))
    }
}

fn transform(samples: &[f32]) -> ([f32; WINDOW], [f32; WINDOW]) {
    let mut real = [0.0f32; WINDOW];
    let mut imaginary = [0.0f32; WINDOW];
    let bits = WINDOW.trailing_zeros();
    for (at, sample) in samples.iter().take(WINDOW).enumerate() {
        let shape = 0.5 - 0.5 * (TAU * at as f32 / WINDOW as f32).cos();
        real[(at as u32).reverse_bits() as usize >> (32 - bits)] = sample * shape;
    }
    let mut span = 2;
    while span <= WINDOW {
        let turn = -TAU / span as f32;
        for offset in 0..span / 2 {
            let (sin, cos) = (turn * offset as f32).sin_cos();
            for low in (offset..WINDOW).step_by(span) {
                let high = low + span / 2;
                let (re, im) = (real[high] * cos - imaginary[high] * sin, real[high] * sin + imaginary[high] * cos);
                (real[high], imaginary[high]) = (real[low] - re, imaginary[low] - im);
                (real[low], imaginary[low]) = (real[low] + re, imaginary[low] + im);
            }
        }
        span *= 2;
    }
    (real, imaginary)
}

pub fn spectrum(samples: &[f32], rate: u32) -> [f32; BANDS] {
    let (real, imaginary) = transform(samples);
    let edge = |band: usize| {
        let hz = LOWEST_HZ * (HIGHEST_HZ / LOWEST_HZ).powf(band as f32 / BANDS as f32);
        hz * WINDOW as f32 / rate.max(1) as f32
    };
    std::array::from_fn(|band| {
        let from = (edge(band) as usize).clamp(1, WINDOW / 2 - 1);
        let to = (edge(band + 1).ceil() as usize).clamp(from + 1, WINDOW / 2);
        let peak = (from..to).map(|bin| real[bin].hypot(imaginary[bin])).fold(0.0, f32::max) * 4.0 / WINDOW as f32;
        let tilt = 14.0 * band as f32 / BANDS as f32;
        let db = 20.0 * peak.max(1e-6).log10() + tilt;
        (1.0 - db / QUIETEST_DB).clamp(0.0, 1.0)
    })
}

pub struct Effects<S> {
    inner: S,
    controls: Arc<Controls>,
    left: usize,
    active: bool,
    channels: usize,
    rate: u32,
    channel: usize,
    wet: Level,
    glide: f32,
    reverb: Vec<Reverb>,
    filters: Option<Filters>,
    polish: Option<Polish>,
    strength: f32,
    weather: Vec<Weather>,
    shares: [f32; 4],
    rain: Level,
    waves: Level,
    weather_level: f32,
    weather_step: f32,
    duck: f32,
    duck_target: f32,
    duck_step: f32,
    heard: Vec<f32>,
    frame: f32,
    watched: bool,
}

impl<S: Source> Effects<S> {
    pub fn new(inner: S, controls: Arc<Controls>) -> Self {
        Self {
            inner,
            controls,
            left: 0,
            active: false,
            channels: 2,
            rate: 0,
            channel: 0,
            wet: Level::default(),
            glide: 1.0,
            reverb: Vec::new(),
            filters: None,
            polish: None,
            strength: 0.0,
            weather: Vec::new(),
            shares: [0.0; 4],
            rain: Level::default(),
            waves: Level::default(),
            weather_level: 1.0,
            weather_step: 0.0,
            duck: 1.0,
            duck_target: 1.0,
            duck_step: 0.0,
            heard: Vec::new(),
            frame: 0.0,
            watched: false,
        }
    }

    fn refresh(&mut self) {
        let (channels, rate) = (self.inner.channels().max(1) as usize, self.inner.sample_rate());
        if (channels, rate) != (self.channels, self.rate) {
            (self.channels, self.rate, self.channel) = (channels, rate, 0);
            self.reverb.clear();
            self.weather.clear();
            self.polish = None;
            self.filters = None;
        }
        self.left = BLOCK * channels;
        if !self.controls.eq.flat() {
            self.filters.get_or_insert_with(|| Filters::new(channels, rate));
        } else if self.filters.as_ref().is_some_and(Filters::resting_flat) {
            self.filters = None;
        }
        let heard_rate = (rate as f32 * self.controls.speed()) as u32;
        if let Some(filters) = &mut self.filters {
            filters.heard_at(heard_rate);
        }
        let fading = !self.wet.silent() || !self.rain.silent() || !self.waves.silent() || self.polish.is_some();
        self.active = self.controls.busy() || fading || self.duck < 1.0 || self.filters.is_some();
        if !self.active {
            self.reverb = Vec::new();
            self.weather = Vec::new();
            self.heard = Vec::new();
            self.polish = None;
            self.watched = false;
            return;
        }
        let share = |level: &AtomicU32| level.load(Relaxed) as f32 / FULL as f32;
        let slowed = if self.controls.slowed.load(Relaxed) { SLOWED_WET } else { 0.0 };
        self.glide = 1.0 - (-1000.0 / (GLIDE_MS * rate.max(1) as f32)).exp();
        self.wet.to = (share(&self.controls.reverb) * FULL_WET).max(slowed);
        self.strength = share(&self.controls.polish);
        if self.strength == 0.0 {
            self.polish.take_if(|polish| polish.settled());
        } else if self.polish.is_none() {
            self.polish = Some(Polish::new(channels, rate));
        }
        if self.wet.silent() {
            self.reverb = Vec::new();
        } else if self.reverb.is_empty() {
            self.reverb = (0..channels).map(|side| Reverb::new(rate, side)).collect();
        }
        let loudness = |level: &AtomicU32| (level.load(Relaxed) as f32 / FULL as f32).powi(2) * 1.1;
        (self.rain.to, self.waves.to) = (loudness(&self.controls.rain), loudness(&self.controls.waves));
        if self.rain.silent() && self.waves.silent() {
            self.weather = Vec::new();
        } else if self.weather.is_empty() {
            self.weather = (0..channels).map(|side| Weather::new(rate, side)).collect();
            self.shares = self.weather[0].shares();
        }
        let per_ms = 1000.0 / rate.max(1) as f32;
        self.weather_step = match self.controls.fade_ms.load(Relaxed) {
            0 => per_ms / 400.0,
            fade => -per_ms / fade as f32,
        };
        self.duck_target = self.controls.duck.load(Relaxed) as f32 / FULL as f32;
        self.duck_step = if self.duck_target < self.duck {
            -per_ms / DUCK_DOWN_MS
        } else {
            per_ms / DUCK_UP_MS
        };
        self.watched = self.controls.any_watching();
        if self.watched || self.polish.is_some() {
            self.heard.reserve(WINDOW);
        } else {
            self.heard = Vec::new();
        }
    }

    fn finish_frame(&mut self) {
        for level in [&mut self.wet, &mut self.rain, &mut self.waves] {
            level.glide(self.glide);
        }
        self.duck = if self.duck_step < 0.0 {
            (self.duck + self.duck_step).max(self.duck_target)
        } else {
            (self.duck + self.duck_step).min(self.duck_target)
        };
        self.weather_level = (self.weather_level + self.weather_step).clamp(0.0, 1.0);
        if self.watched || self.polish.is_some() {
            self.heard.push(self.frame / self.channels as f32);
            if self.heard.len() >= WINDOW {
                if let Some(polish) = &mut self.polish {
                    polish.listen(tones(&self.heard, self.rate), self.strength, self.rate);
                }
                let bands = if self.watched {
                    spectrum(&self.heard, self.rate)
                } else {
                    [0.0; BANDS]
                };
                for (slot, level) in self.controls.bands.iter().zip(bands) {
                    slot.store(level.to_bits(), Relaxed);
                }
                self.heard.clear();
            }
        }
        self.frame = 0.0;
    }
}

impl<S: Source> Iterator for Effects<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let mut sound = self.inner.next()?;
        if self.left == 0 {
            self.refresh();
        }
        self.left -= 1;
        if !self.active {
            return Some(sound);
        }
        let side = self.channel;
        if let Some(filters) = &mut self.filters {
            sound = filters.step(side, sound, &self.controls.eq);
        }
        self.frame += sound;
        if let Some(polish) = &mut self.polish {
            sound = soften(polish.step(side, sound));
        }
        if let Some(reverb) = self.reverb.get_mut(side) {
            sound = soften(reverb.step(sound, self.wet.at, self.glide));
        }
        sound *= self.duck;
        if let Some(weather) = self.weather.get_mut(side) {
            let level = self.weather_level * self.duck;
            sound = soften(sound + weather.step(&self.shares, self.rain.at, self.waves.at) * level);
        }
        self.channel = (side + 1) % self.channels;
        if self.channel == 0 {
            self.finish_frame();
        }
        Some(sound)
    }
}

impl<S: Source> Source for Effects<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        (self.inner.sample_rate() as f32 * self.controls.speed()) as u32
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

pub fn blend_levels(progress: f32) -> (f32, f32) {
    let (rising, falling) = (progress.clamp(0.0, 1.0) * PI / 2.0).sin_cos();
    (rising, falling)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    const RATE: u32 = 48_000;

    fn tone(hz: f32, frames: usize) -> Vec<f32> {
        (0..frames * 2)
            .map(|at| (TAU * hz * (at / 2) as f32 / RATE as f32).sin() * 0.5)
            .collect()
    }

    fn through(samples: &[f32], controls: Arc<Controls>) -> Vec<f32> {
        Effects::new(SamplesBuffer::new(2, RATE, samples.to_vec()), controls).collect()
    }

    fn loudness(samples: &[f32]) -> f32 {
        (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn nothing_changes_while_every_effect_is_off() {
        let song = tone(440.0, 4000);
        assert_eq!(through(&song, Arc::default()), song);
    }

    fn sharpest_turn(samples: &[f32]) -> f32 {
        let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
        left.windows(3)
            .map(|near| (near[0] - 2.0 * near[1] + near[2]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn turning_effects_on_and_off_never_clicks_and_leaves_the_song_as_it_was() {
        let second = RATE as usize * 2;
        let song = tone(80.0, RATE as usize * 12);
        let usual = sharpest_turn(&song);
        for turn in [Controls::set_reverb, Controls::set_polish] {
            let controls = Arc::new(Controls::default());
            let mut effects = Effects::new(SamplesBuffer::new(2, RATE, song.clone()), controls.clone());
            let mut heard: Vec<f32> = effects.by_ref().take(second).collect();
            turn(&controls, 1.0);
            heard.extend(effects.by_ref().take(second * 3));
            turn(&controls, 0.0);
            heard.extend(effects.by_ref().take(second * 8));
            assert!(sharpest_turn(&heard) < usual * 6.0, "{} against {usual}", sharpest_turn(&heard));
            assert!(!effects.active && effects.reverb.is_empty() && effects.polish.is_none());
            assert_eq!(heard[second * 12 - 2000..], song[second * 12 - 2000..]);
        }
    }

    #[test]
    fn the_equalizer_reaches_the_sound_and_lets_go_again() {
        let controls = Arc::new(Controls::default());
        let song = tone(1000.0, RATE as usize * 3);
        let mut effects = Effects::new(SamplesBuffer::new(2, RATE, song.clone()), controls.clone());
        let mut gains = [0.0; crate::eq::BANDS];
        gains[5] = -12.0;
        controls.eq.set(gains);
        let quiet: Vec<f32> = effects.by_ref().take(RATE as usize * 2).collect();
        assert!(loudness(&quiet[RATE as usize..]) < loudness(&song) * 0.3);
        controls.eq.set([0.0; crate::eq::BANDS]);
        let after: Vec<f32> = effects.by_ref().take(RATE as usize * 3).collect();
        assert!(effects.filters.is_none() && !effects.active);
        assert_eq!(after[after.len() - 2000..], song[RATE as usize * 5 - 2000..RATE as usize * 5]);
    }

    #[test]
    fn slowed_plays_lower_and_leaves_an_echo() {
        let controls = Arc::new(Controls::default());
        controls.set_slowed(true);
        let mut song = tone(440.0, 24_000);
        song.extend(vec![0.0; 24_000]);
        let effects = Effects::new(SamplesBuffer::new(2, RATE, song.clone()), controls);
        assert_eq!(effects.sample_rate(), 40_800);
        let heard: Vec<f32> = effects.collect();
        assert_eq!(heard.len(), song.len());
        assert!(loudness(&heard[50_000..56_000]) > 0.001);
        assert!(heard.iter().all(|sample| sample.is_finite() && sample.abs() < 1.5));
    }

    #[test]
    fn nightcore_plays_faster_and_higher_without_touching_the_song() {
        let controls = Arc::new(Controls::default());
        controls.set_nightcore(Some(1.25));
        let song = tone(440.0, 24_000);
        let effects = Effects::new(SamplesBuffer::new(2, RATE, song.clone()), controls.clone());
        assert_eq!(effects.sample_rate(), 60_000);
        controls.set_nightcore(None);
        assert_eq!(effects.sample_rate(), RATE);
        controls.set_nightcore(Some(1.25));
        assert_eq!(effects.collect::<Vec<f32>>(), song);
    }

    #[test]
    fn reverb_stays_about_as_loud_as_the_song_and_never_distorts_at_full_volume() {
        for hz in [41.0, 55.0, 82.0, 110.0, 440.0, 1000.0, 3000.0] {
            let controls = Arc::new(Controls::default());
            controls.set_slowed(true);
            let song: Vec<f32> = tone(hz, 48_000).into_iter().map(|sample| sample * 1.9).collect();
            let heard = through(&song, controls);
            let ratio = loudness(&heard[24_000..]) / loudness(&song[24_000..]);
            assert!(heard.iter().all(|sample| sample.abs() <= 1.0), "{hz}");
            assert!((0.55..1.2).contains(&ratio), "{hz} Hz {ratio}");
        }
    }

    fn hum(levels: [f32; 4]) -> Vec<f32> {
        let notes = [80.0, 300.0, 1500.0, 7000.0];
        (0..RATE as usize * 2 * 12)
            .map(|at| {
                let time = (at / 2) as f32 / RATE as f32;
                notes.iter().zip(levels).map(|(hz, level)| (TAU * hz * time).sin() * level).sum()
            })
            .collect()
    }

    fn balance(samples: &[f32]) -> [f32; TONES] {
        let mono: Vec<f32> = samples[samples.len() - WINDOW * 2..].iter().copied().step_by(2).collect();
        tones(&mono, RATE).map(|power| 10.0 * power.max(1e-9).log10())
    }

    #[test]
    fn auto_sound_lifts_what_a_dull_song_lacks_and_tames_a_harsh_one() {
        let polished = |song: &[f32]| {
            let controls = Arc::new(Controls::default());
            controls.set_polish(1.0);
            through(song, controls)
        };
        let brightness = |samples: &[f32]| balance(samples)[3] - balance(samples)[1];
        let (dull, harsh) = (hum([0.3, 0.3, 0.05, 0.004]), hum([0.05, 0.08, 0.2, 0.25]));
        let (better_dull, better_harsh) = (polished(&dull), polished(&harsh));
        assert!(brightness(&better_dull) > brightness(&dull) + 2.0);
        assert!(brightness(&better_harsh) < brightness(&harsh) - 2.0);
        for (song, better) in [(&dull, &better_dull), (&harsh, &better_harsh)] {
            let ratio = loudness(&better[RATE as usize * 16..]) / loudness(&song[RATE as usize * 16..]);
            assert!((0.8..1.25).contains(&ratio), "{ratio}");
            assert!(better.iter().all(|sample| sample.abs() <= 1.0));
        }
    }

    #[test]
    fn more_reverb_leaves_a_longer_echo() {
        let echo = |amount: f32| {
            let controls = Arc::new(Controls::default());
            controls.set_reverb(amount);
            let mut song = tone(440.0, 24_000);
            song.extend(vec![0.0; 24_000]);
            loudness(&through(&song, controls)[50_000..60_000])
        };
        assert_eq!(echo(0.0), 0.0);
        assert!(echo(0.3) > 0.0005 && echo(0.9) > echo(0.3) * 2.0);
    }

    #[test]
    fn rain_and_waves_are_heard_and_fade_with_the_sleep_timer() {
        for (rain, waves) in [(0.6, 0.0), (0.0, 0.6)] {
            let controls = Arc::new(Controls::default());
            controls.set_weather(rain, waves);
            let silence = vec![0.0; RATE as usize * 4];
            let heard = through(&silence, controls.clone());
            let level = loudness(&heard);
            assert!((0.002..0.3).contains(&level), "{rain} {waves} {level}");
            controls.fade_weather(Some(Duration::from_millis(200)));
            let faded = through(&silence, controls);
            assert_eq!(loudness(&faded[RATE as usize..]), 0.0);
        }
    }

    #[test]
    fn ducking_lowers_the_music_smoothly_and_brings_it_back() {
        let controls = Arc::new(Controls::default());
        controls.set_duck(0.3);
        let song = vec![0.5; RATE as usize * 2];
        let mut effects = Effects::new(SamplesBuffer::new(2, RATE, vec![0.5; RATE as usize * 8]), controls.clone());
        let heard: Vec<f32> = effects.by_ref().take(song.len()).collect();
        assert!((heard[song.len() - 1] - 0.15).abs() < 0.001);
        assert!(heard.windows(2).all(|pair| (pair[0] - pair[1]).abs() < 0.001));
        controls.set_duck(1.0);
        let back: Vec<f32> = effects.by_ref().take(RATE as usize * 3).collect();
        assert_eq!(back[back.len() - 1], 0.5);
    }

    #[test]
    fn the_spectrum_puts_a_low_note_left_of_a_high_one() {
        let loudest = |hz: f32| {
            let mono: Vec<f32> = tone(hz, WINDOW).into_iter().step_by(2).collect();
            let bands = spectrum(&mono, RATE);
            (0..BANDS).max_by(|a, b| bands[*a].total_cmp(&bands[*b])).unwrap()
        };
        assert!(loudest(100.0) < loudest(1000.0) && loudest(1000.0) < loudest(8000.0));
        assert_eq!(spectrum(&[0.0; WINDOW], RATE), [0.0; BANDS]);
    }

    #[test]
    #[ignore = "a speed measurement, run it in release"]
    fn every_effect_at_once_costs_little() {
        let song: Vec<f32> = (0..48_000 * 2 * 60).map(|at| 0.4 * (at as f32 * 0.031).sin()).collect();
        for everything in [false, true] {
            let controls = Arc::new(Controls::default());
            if everything {
                controls.set_slowed(true);
                controls.set_reverb(0.8);
                controls.set_polish(1.0);
                controls.set_weather(1.0, 1.0);
                controls.set_duck(0.4);
                controls.watch(true);
            }
            let started = std::time::Instant::now();
            let heard = through(&song, controls).len();
            let share = started.elapsed().as_secs_f64() / 60.0 * 100.0;
            println!("effects on: {everything}, {heard} samples, {share:.2}% of one core");
            assert!(share < 10.0);
        }
    }

    #[test]
    fn a_crossfade_keeps_the_same_loudness_throughout() {
        for step in 0..=10 {
            let (rising, falling) = blend_levels(step as f32 / 10.0);
            assert!((rising * rising + falling * falling - 1.0).abs() < 1e-5);
        }
        assert!(blend_levels(0.0).0 < 1e-6 && blend_levels(1.0).1 < 1e-6);
    }
}
