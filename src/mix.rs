const HOPS_PER_SECOND: u32 = 100;
const HOP: f64 = 1.0 / HOPS_PER_SECOND as f64;
const EDGES_HZ: [f32; 4] = [150.0, 600.0, 2_400.0, 7_000.0];
const EDGE_WEIGHTS: [f32; 5] = [1.6, 0.7, 0.8, 0.9, 0.7];
const QUIET: f32 = 3e-6;
const SHORTEST_BEAT: f64 = 0.33;
const LONGEST_BEAT: f64 = 1.0;
const USUAL_BEAT: f64 = 0.5;
const TEMPO_SPREAD: f64 = 0.75;
const FOLD: usize = 64;
const LISTEN: f64 = 24.0;
const LEAST_HEARD: f64 = 8.0;
const CLEAR_BEAT: f32 = 2.6;
const KIN: [(f64, f64); 7] = [
    (1.0, 1.0),
    (0.75, 1.0),
    (4.0 / 3.0, 1.0),
    (2.0 / 3.0, 1.0),
    (1.5, 1.0),
    (0.5, 0.8),
    (2.0, 0.8),
];
const STEADY_WITHIN: f64 = 0.09;
const AUDIBLE: f32 = 0.16;
const FARTHEST_SPEED: f64 = 0.1;
const LONGEST_MIX: f64 = 10.0;
const SHORTEST_GLIDE: f64 = 1.5;
const GLIDE: f64 = 5.0;
const CUT_BEATS: f64 = 4.0;
const PLAIN_MIX: f64 = 6.0;
const SHORTEST_MIX: f64 = 0.5;
const WHOLE_BEAT: f32 = 0.12;
const BASS_HZ: f32 = 180.0;
const TAPS: usize = 16;
const PHASES: usize = 512;

pub const TAIL_MS: u64 = 14_000;
pub const LISTEN_MS: u64 = 40_000;
pub const OPENING_MS: u64 = 12_000;

#[derive(Clone, Copy)]
struct OnePole {
    share: f32,
    held: f32,
}

impl OnePole {
    fn new(hz: f32, rate: u32) -> Self {
        Self {
            share: 1.0 - (-std::f32::consts::TAU * hz / rate.max(1) as f32).exp(),
            held: 0.0,
        }
    }

    fn step(&mut self, input: f32) -> f32 {
        self.held += (input - self.held) * self.share;
        self.held
    }
}

pub struct Ear {
    rate: u32,
    hop: usize,
    filled: usize,
    filters: [[OnePole; 2]; 4],
    energy: [f32; 5],
    before: [f32; 5],
    onsets: Vec<f32>,
    lows: Vec<f32>,
    loudness: Vec<f32>,
}

impl Ear {
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            hop: (rate / HOPS_PER_SECOND).max(1) as usize,
            filled: 0,
            filters: EDGES_HZ.map(|hz| [OnePole::new(hz, rate); 2]),
            energy: [0.0; 5],
            before: [f32::NAN; 5],
            onsets: Vec::new(),
            lows: Vec::new(),
            loudness: Vec::new(),
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn seconds(&self) -> f64 {
        (self.onsets.len() * self.hop + self.filled) as f64 / f64::from(self.rate.max(1))
    }

    pub fn hear(&mut self, samples: &[f32], channels: usize) {
        for frame in samples.chunks_exact(channels.max(1)) {
            let sound = frame.iter().sum::<f32>() / frame.len() as f32;
            let mut under = 0.0;
            for (band, filter) in self.filters.iter_mut().enumerate() {
                let [first, second] = filter;
                let below = second.step(first.step(sound));
                self.energy[band] += (below - under).powi(2);
                under = below;
            }
            self.energy[4] += (sound - under).powi(2);
            self.filled += 1;
            if self.filled == self.hop {
                self.finish_hop();
            }
        }
    }

    fn finish_hop(&mut self) {
        let mean = self.energy.map(|energy| energy / self.hop as f32);
        let level = mean.map(|energy| (energy + QUIET).ln());
        let mut onset = 0.0;
        for band in 0..5 {
            let rise = level[band] - self.before[band];
            if rise > 0.0 {
                onset += rise.min(3.0) * EDGE_WEIGHTS[band];
            }
        }
        let low = (level[0] - self.before[0]).clamp(0.0, 3.0);
        self.onsets.push(onset);
        self.lows.push(if low.is_finite() { low * mean[0].sqrt() } else { 0.0 });
        self.loudness.push(mean.iter().sum::<f32>().sqrt());
        for (before, level) in self.before.iter_mut().zip(level) {
            *before = if before.is_nan() { level } else { level.max(*before - 0.35) };
        }
        (self.energy, self.filled) = ([0.0; 5], 0);
    }

    pub fn audible_end(&self) -> f64 {
        let mut levels = self.loudness.clone();
        levels.sort_by(f32::total_cmp);
        let usual = levels.get(levels.len() * 3 / 5).copied().unwrap_or(0.0);
        let last = self.loudness.iter().rposition(|level| *level > usual * AUDIBLE && *level > 0.0);
        last.map_or(0.0, |at| (at + 1) as f64 * HOP)
    }

    pub fn beat(&self, until: f64) -> Option<Beat> {
        let end = ((until / HOP) as usize).min(self.onsets.len());
        let start = end.saturating_sub((LISTEN / HOP) as usize);
        if ((end - start) as f64) * HOP < LEAST_HEARD {
            return None;
        }
        let sharp = sharpened(&self.onsets[start..end]);
        let rough = rough_period(&sharp)?;
        let period = KIN
            .into_iter()
            .map(|(kin, trust)| (rough * kin, trust))
            .filter(|(period, _)| (SHORTEST_BEAT / HOP..=LONGEST_BEAT / HOP).contains(period))
            .map(|(period, trust)| (refined(&sharp, period), trust))
            .map(|(period, trust)| (f64::from(strongest(&folded(&sharp, period, 0)).1) * liking(period) * trust, period))
            .max_by(|one, other| one.0.total_cmp(&other.0))?
            .1;
        let (at, clear) = strongest(&folded(&sharp, period, 0));
        let half = sharp.len() / 2;
        let [early, late] = [(&sharp[..half], 0), (&sharp[half..], half)].map(|(part, from)| strongest(&folded(part, period, from)).0);
        let apart = |one: f64, other: f64| {
            let gap = (one - other).rem_euclid(1.0);
            gap.min(1.0 - gap)
        };
        if clear < CLEAR_BEAT || apart(early, at) > STEADY_WITHIN || apart(late, at) > STEADY_WITHIN {
            return None;
        }
        let first = (start as f64 + at * period) * HOP;
        let period = period * HOP;
        Some(Beat {
            period,
            first: first.rem_euclid(period),
            clear,
        })
    }

    pub fn opening(&self) -> Option<Opening> {
        let beat = self.beat(self.seconds())?;
        Some(Opening {
            beat,
            hits: self.hits(0, self.onsets.len()),
        })
    }

    fn hits(&self, from: usize, to: usize) -> [Vec<f32>; 2] {
        let to = to.min(self.onsets.len());
        [&self.onsets, &self.lows].map(|hits| sharpened(&hits[from.min(to)..to]))
    }
}

#[derive(Clone, Debug)]
pub struct Opening {
    beat: Beat,
    hits: [Vec<f32>; 2],
}

fn agreement(old: &[Vec<f32>; 2], new: &[Vec<f32>; 2], from: f64, speed: f64, lasts: f64) -> f32 {
    let alike = |old: &[f32], new: &[f32]| {
        let (mut both, mut one, mut other) = (0.0, 1e-9, 1e-9);
        for (at, there) in new.iter().take((lasts / HOP) as usize).enumerate() {
            let place = ((from + (at as f64 + 0.5) * HOP * speed) / HOP) as usize;
            let around = &old[place.saturating_sub(1).min(old.len())..(place + 2).min(old.len())];
            let here = around.iter().copied().fold(0.0, f32::max);
            both += here * there;
            one += here * here;
            other += there * there;
        }
        both / (one * other).sqrt()
    };
    alike(&old[0], &new[0]) + alike(&old[1], &new[1])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub period: f64,
    pub first: f64,
    pub clear: f32,
}

fn sharpened(onsets: &[f32]) -> Vec<f32> {
    const AROUND: usize = 40;
    let mut sums = vec![0.0_f64; onsets.len() + 1];
    for (at, onset) in onsets.iter().enumerate() {
        let onset = if onset.is_finite() { *onset } else { 0.0 };
        sums[at + 1] = sums[at] + f64::from(onset);
    }
    let above = |at: usize| {
        let (from, to) = (at.saturating_sub(AROUND), (at + AROUND + 1).min(onsets.len()));
        let mean = (sums[to] - sums[from]) / (to - from) as f64;
        ((sums[at + 1] - sums[at]) - mean).max(0.0) as f32
    };
    (0..onsets.len()).map(above).collect()
}

fn liking(period: f64) -> f64 {
    let octaves = (period * HOP / USUAL_BEAT).log2() / TEMPO_SPREAD;
    (-0.5 * octaves * octaves).exp()
}

fn likeness(sharp: &[f32], lag: f64) -> f64 {
    let whole = lag as usize;
    let share = lag.fract() as f32;
    let count = sharp.len().saturating_sub(whole + 1);
    let sum: f32 = (0..count)
        .map(|at| sharp[at] * (sharp[at + whole] * (1.0 - share) + sharp[at + whole + 1] * share))
        .sum();
    f64::from(sum) / count.max(1) as f64
}

fn rough_period(sharp: &[f32]) -> Option<f64> {
    let smooth: Vec<f32> = (0..sharp.len())
        .map(|at| {
            let near = |step: i64| sharp.get((at as i64 + step) as usize).copied().unwrap_or(0.0);
            near(0) + 0.6 * (near(-1) + near(1)) + 0.2 * (near(-2) + near(2))
        })
        .collect();
    let mut best = (0.0, 0.0);
    let mut lag = SHORTEST_BEAT / HOP;
    while lag <= LONGEST_BEAT / HOP {
        let repeats = likeness(&smooth, lag) + likeness(&smooth, lag * 2.0) + likeness(&smooth, lag * 4.0);
        let score = repeats * liking(lag);
        if score > best.0 {
            best = (score, lag);
        }
        lag += 0.25;
    }
    (best.0 > 0.0).then_some(best.1)
}

fn folded(sharp: &[f32], period: f64, from: usize) -> [f32; FOLD] {
    let mut bins = [0.0; FOLD];
    let scale = FOLD as f64 / period;
    for (at, onset) in sharp.iter().enumerate() {
        let place = ((at + from) as f64 + 0.5) * scale;
        bins[place as usize % FOLD] += onset;
    }
    bins
}

fn strongest(bins: &[f32; FOLD]) -> (f64, f32) {
    const NEAR: [(usize, f32); 7] = [
        (FOLD - 3, 0.3),
        (FOLD - 2, 0.6),
        (FOLD - 1, 0.9),
        (0, 1.0),
        (1, 0.9),
        (2, 0.6),
        (3, 0.3),
    ];
    let weight: f32 = NEAR.iter().map(|(_, weight)| weight).sum();
    let level = |bin: usize| NEAR.iter().map(|(step, weight)| bins[(bin + step) % FOLD] * weight).sum::<f32>() / weight;
    let mean = bins.iter().sum::<f32>() / FOLD as f32;
    let best = (0..FOLD).max_by(|one, other| level(*one).total_cmp(&level(*other))).unwrap_or(0);
    let (left, middle, right) = (level((best + FOLD - 1) % FOLD), level(best), level((best + 1) % FOLD));
    let bend = left - 2.0 * middle + right;
    let shift = if bend < 0.0 { 0.5 * (left - right) / bend } else { 0.0 };
    ((best as f64 + 0.5 + f64::from(shift)) / FOLD as f64, middle / mean.max(1e-9))
}

fn refined(sharp: &[f32], rough: f64) -> f64 {
    let step = rough * 0.4 / sharp.len() as f64;
    let reach = (0.02 * rough / step) as i64;
    let sharpness = |period: f64| strongest(&folded(sharp, period, 0)).1;
    (-reach..=reach)
        .map(|index| rough + index as f64 * step)
        .map(|period| (sharpness(period), period))
        .max_by(|one, other| one.0.total_cmp(&other.0))
        .map_or(rough, |(_, period)| period)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meeting {
    pub leave: f64,
    pub speed: f64,
    pub lasts: f64,
}

pub fn meet(old: &Ear, tail: f64, arriving: Option<&Opening>) -> Meeting {
    let end = old.audible_end();
    let plain = Meeting {
        leave: (end - PLAIN_MIX).max(tail),
        speed: 1.0,
        lasts: PLAIN_MIX.min((end - tail).max(SHORTEST_MIX)),
    };
    let (Some(leaving), Some(opening)) = (old.beat(end), arriving) else {
        return plain;
    };
    let new = opening.beat;
    let fits = |factor: f64| leaving.period * factor / new.period;
    let speed = [1.0, 2.0, 0.5]
        .map(fits)
        .into_iter()
        .min_by(|one, other| one.ln().abs().total_cmp(&other.ln().abs()))
        .unwrap_or(1.0);
    let hits = old.hits(0, usize::MAX);
    let best_of = |step: f64, speed: f64, lasts: f64, earliest: f64| {
        let latest = ((end - lasts * speed + new.first * speed - leaving.first) / step * 2.0).floor() as i64;
        (0..8)
            .map(|back| latest - back)
            .map(|half| (half, leaving.first + half as f64 * step / 2.0 - new.first * speed))
            .filter(|(_, leave)| *leave >= earliest)
            .map(|(half, leave)| {
                let whole = if half % 2 == 0 { WHOLE_BEAT } else { 0.0 };
                (agreement(&hits, &opening.hits, leave, speed, lasts) + whole, leave)
            })
            .max_by(|one, other| one.0.total_cmp(&other.0))
            .map(|(_, leave)| Meeting { leave, speed, lasts })
    };
    let matched = || {
        [16.0, 8.0]
            .map(|beats| beats * new.period)
            .into_iter()
            .filter(|lasts| *lasts <= LONGEST_MIX)
            .find_map(|lasts| best_of(new.period * speed, speed, lasts, tail + SHORTEST_GLIDE))
    };
    let cut = || best_of(leaving.period, 1.0, CUT_BEATS * leaving.period, tail);
    (speed.ln().abs() <= FARTHEST_SPEED)
        .then(matched)
        .flatten()
        .or_else(cut)
        .unwrap_or(plain)
}

pub struct Stretcher {
    table: Vec<[f32; TAPS]>,
}

impl Stretcher {
    pub fn new() -> Self {
        let weight = |phase: usize| {
            let mut taps: [f32; TAPS] = std::array::from_fn(|tap| {
                let away = tap as f64 - (TAPS / 2 - 1) as f64 - phase as f64 / PHASES as f64;
                let wave = if away.abs() < 1e-9 {
                    1.0
                } else {
                    (std::f64::consts::PI * away).sin() / (std::f64::consts::PI * away)
                };
                let window = (std::f64::consts::PI * away / TAPS as f64).cos().powi(2);
                (wave * window) as f32
            });
            let sum: f32 = taps.iter().sum();
            taps.iter_mut().for_each(|tap| *tap /= sum);
            taps
        };
        Self {
            table: (0..=PHASES).map(weight).collect(),
        }
    }

    fn frame(&self, samples: &[f32], channels: usize, at: f64, out: &mut Vec<f32>) {
        let whole = at.floor();
        let place = (at - whole) * PHASES as f64;
        let (row, share) = (place as usize, place.fract() as f32);
        let (here, next) = (&self.table[row], &self.table[(row + 1).min(PHASES)]);
        let first = whole as i64 - (TAPS / 2 - 1) as i64;
        let frames = (samples.len() / channels) as i64;
        for channel in 0..channels {
            let sum = (0..TAPS).map(|tap| {
                let frame = (first + tap as i64).clamp(0, frames - 1) as usize;
                samples[frame * channels + channel] * (here[tap] + (next[tap] - here[tap]) * share)
            });
            out.push(sum.sum());
        }
    }

    pub fn glide(&self, samples: &[f32], channels: usize, rate: u32, leave: f64, speed: f64) -> (Vec<f32>, f64) {
        let mut out = Vec::with_capacity(samples.len());
        let frames = (samples.len() / channels) as f64;
        let leave = (leave * f64::from(rate)).clamp(0.0, frames);
        let begin = (leave - GLIDE * f64::from(rate)).max(0.0).floor();
        out.extend_from_slice(&samples[..begin as usize * channels]);
        let mut at = begin;
        while at < leave {
            self.frame(samples, channels, at, &mut out);
            let share = ((at - begin) / (leave - begin)).clamp(0.0, 1.0);
            at += 1.0 + (speed - 1.0) * share * share * (3.0 - 2.0 * share);
        }
        (out, at)
    }

    pub fn steady(&self, samples: &[f32], channels: usize, from: f64, step: f64) -> Vec<f32> {
        let frames = (samples.len() / channels) as f64;
        let mut out = Vec::with_capacity(((frames - from).max(0.0) / step) as usize * channels + channels);
        let mut index = 0.0;
        while from + index * step < frames {
            self.frame(samples, channels, from + index * step, &mut out);
            index += 1.0;
        }
        out
    }
}

#[derive(Clone)]
pub struct Desk {
    arriving: Vec<OnePole>,
    leaving: Vec<OnePole>,
}

impl Desk {
    pub fn new(channels: usize, rate: u32) -> Self {
        let filter = vec![OnePole::new(BASS_HZ, rate); channels];
        Self {
            arriving: filter.clone(),
            leaving: filter,
        }
    }

    pub fn mix(&mut self, side: usize, arriving: f32, leaving: f32, progress: f32) -> f32 {
        let ease = |from: f32, to: f32| {
            let share = ((progress - from) / (to - from)).clamp(0.0, 1.0);
            share * share * (3.0 - 2.0 * share)
        };
        let turn = std::f32::consts::FRAC_PI_2;
        let (rising, falling) = ((ease(0.0, 0.7) * turn).sin(), (ease(0.3, 1.0) * turn).cos());
        let bass = ease(0.46, 0.54);
        let (new_low, old_low) = (self.arriving[side].step(arriving), self.leaving[side].step(leaving));
        (arriving - new_low * (1.0 - bass)) * rising.max(bass) + (leaving - old_low * bass) * falling
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn drums(bpm: f64, first: f64, seconds: f64) -> Vec<f32> {
        let period = 60.0 / bpm;
        (0..(seconds * f64::from(RATE)) as usize)
            .map(|frame| {
                let since = (frame as f64 / f64::from(RATE) - first).rem_euclid(period);
                (0.4 * (-since * 40.0).exp() * (since * 1_000.0 * std::f64::consts::TAU).sin()) as f32
            })
            .collect()
    }

    fn listen(samples: &[f32]) -> Ear {
        let mut ear = Ear::new(RATE);
        ear.hear(samples, 1);
        ear
    }

    #[test]
    fn the_beat_is_found_to_within_a_few_milliseconds() {
        for bpm in [72.0, 98.0, 120.0, 128.5, 150.0, 174.0] {
            let beat = listen(&drums(bpm, 0.2, 20.0)).beat(20.0).unwrap();
            let period = 60.0 / bpm;
            let shape = [0.5, 1.0, 2.0].map(|times| (beat.period / (period * times) - 1.0).abs());
            assert!(shape.iter().any(|off| *off < 0.002), "{bpm}: {beat:?}");
            let off = (beat.first - 0.2).rem_euclid(period.min(beat.period));
            assert!(off < 0.02, "{bpm}: {beat:?}");
        }
    }

    #[test]
    fn noise_and_held_notes_have_no_beat() {
        let mut seed = 7_u32;
        let noise: Vec<f32> = (0..RATE * 20)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 16) as f32 / 65_536.0 - 0.5
            })
            .collect();
        assert_eq!(listen(&noise).beat(20.0), None);
        assert_eq!(listen(&vec![0.3; RATE as usize * 20]).beat(20.0), None);
        assert_eq!(listen(&vec![0.0; RATE as usize * 20]).beat(20.0), None);
        assert_eq!(listen(&drums(120.0, 0.0, 4.0)).beat(4.0), None);
    }

    #[test]
    fn a_quiet_ending_is_left_out_of_the_mix() {
        let mut song = drums(120.0, 0.0, 30.0);
        song.extend(vec![0.0; RATE as usize * 6]);
        let ear = listen(&song);
        assert!((29.0..30.6).contains(&ear.audible_end()));
        let opening = listen(&drums(124.0, 0.0, 12.0)).opening().unwrap();
        let meeting = meet(&ear, 22.0, Some(&opening));
        assert!(
            meeting.leave >= 22.0 && meeting.leave + meeting.lasts * meeting.speed < 30.7,
            "{meeting:?}"
        );
        assert!((meeting.speed - 124.0 / 120.0).abs() < 0.003);
    }

    #[test]
    fn songs_too_far_apart_in_speed_are_swapped_quickly_without_bending_them() {
        let opening = listen(&drums(135.0, 0.1, 12.0)).opening().unwrap();
        let meeting = meet(&listen(&drums(95.0, 0.0, 40.0)), 26.0, Some(&opening));
        assert_eq!(meeting.speed, 1.0);
        assert!(meeting.lasts < 3.0);
    }

    #[test]
    fn an_unchanged_speed_leaves_every_sample_alone() {
        let song = drums(110.0, 0.0, 8.0);
        let stretcher = Stretcher::new();
        let (alone, at) = stretcher.glide(&song, 1, RATE, 6.0, 1.0);
        let together = stretcher.steady(&song, 1, at, 1.0);
        assert_eq!(alone.len() + together.len(), song.len());
        for (played, sample) in alone.iter().chain(&together).zip(&song) {
            assert!((played - sample).abs() < 1e-6);
        }
    }

    #[test]
    fn the_mix_starts_as_the_old_song_and_ends_as_the_new_one() {
        let mut desk = Desk::new(1, RATE);
        assert!((desk.mix(0, 0.4, 0.2, 0.0) - 0.2).abs() < 1e-6);
        assert!((desk.mix(0, 0.4, 0.2, 1.0) - 0.4).abs() < 1e-6);
    }
}
