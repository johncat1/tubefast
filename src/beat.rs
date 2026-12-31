use std::cell::Cell;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const USUAL_WAIT: Duration = Duration::from_millis(25);
const PAST_THE_BUFFER: Duration = Duration::from_millis(10);
const LONGEST_WAIT: Duration = Duration::from_millis(500);
const LONGEST_GUESS_MS: f64 = 400.0;
pub const STEP_FRAMES: usize = 64;

#[derive(Clone, Copy)]
struct Buffer {
    turn: u32,
    heard_at: Option<Instant>,
}

thread_local! {
    static BUFFER: Cell<Buffer> = const { Cell::new(Buffer { turn: 0, heard_at: None }) };
}

pub fn turn() -> u32 {
    BUFFER.get().turn
}

fn heard_at() -> Instant {
    BUFFER.get().heard_at.unwrap_or_else(|| Instant::now() + USUAL_WAIT)
}

pub fn fill(data: &mut [f32], channels: usize, rate: u32, wait: Option<Duration>, mut next: impl FnMut() -> f32) {
    let begins = Instant::now() + wait.unwrap_or(USUAL_WAIT).min(LONGEST_WAIT) + PAST_THE_BUFFER;
    let turn = BUFFER.get().turn.wrapping_add(1).max(1);
    for (step, part) in data.chunks_mut(STEP_FRAMES * channels.max(1)).enumerate() {
        let into = Duration::from_micros((step * STEP_FRAMES) as u64 * 1_000_000 / u64::from(rate.max(1)));
        BUFFER.set(Buffer {
            turn,
            heard_at: Some(begins + into),
        });
        part.iter_mut().for_each(|sample| *sample = next());
    }
}

#[derive(Clone, Copy)]
struct Anchor {
    epoch: u64,
    ms: f64,
    from: f64,
    heard_at: Instant,
    moving: bool,
}

#[derive(Clone, Copy)]
struct Hold {
    epoch: u64,
    ms: f64,
    let_go: Option<Instant>,
}

#[derive(Default)]
pub struct Beat {
    anchor: Mutex<Option<Anchor>>,
    hold: Mutex<Option<Hold>>,
}

impl Beat {
    pub fn mark(&self, epoch: u64, ms: f64, moving: bool) {
        self.mark_at(epoch, ms, moving, heard_at());
    }

    fn mark_at(&self, epoch: u64, ms: f64, moving: bool, heard_at: Instant) {
        if let Ok(mut anchor) = self.anchor.try_lock() {
            let resting = |known: &Anchor| !moving && !known.moving && (known.epoch, known.ms) == (epoch, ms);
            if anchor.as_ref().is_some_and(resting) {
                return;
            }
            let from = anchor.filter(|anchor| anchor.epoch == epoch).map_or(ms, |anchor| anchor.from);
            *anchor = Some(Anchor {
                epoch,
                ms,
                from,
                heard_at,
                moving,
            });
        }
    }

    pub fn hold(&self, epoch: u64, ms: f64) {
        *self.hold.lock().unwrap() = Some(Hold { epoch, ms, let_go: None });
    }

    pub fn let_go(&self) {
        self.let_go_at(Instant::now());
    }

    fn let_go_at(&self, now: Instant) {
        if let Some(hold) = &mut *self.hold.lock().unwrap() {
            hold.let_go.get_or_insert(now);
        }
    }

    pub fn ms_at(&self, now: Instant, epoch: u64, otherwise: f64, speed: f32) -> f64 {
        let anchor = self.anchor.lock().unwrap().filter(|anchor| anchor.epoch == epoch);
        let mut held = self.hold.lock().unwrap();
        if let Some(hold) = held.filter(|hold| hold.epoch == epoch) {
            let heard_since = |let_go| anchor.is_some_and(|anchor| anchor.moving && anchor.heard_at > let_go);
            if !hold.let_go.is_some_and(heard_since) {
                return hold.ms;
            }
            *held = None;
        }
        let Some(anchor) = anchor else { return otherwise };
        let since = match now.checked_duration_since(anchor.heard_at) {
            Some(_) if !anchor.moving => 0.0,
            Some(after) => (after.as_secs_f64() * 1000.0).min(LONGEST_GUESS_MS),
            None => -(anchor.heard_at - now).as_secs_f64() * 1000.0,
        };
        (anchor.ms + since * f64::from(speed)).max(anchor.from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn the_position_follows_the_clock_between_reports_and_allows_for_sound_still_on_its_way() {
        let (beat, start) = (Beat::default(), Instant::now());
        assert_eq!(beat.ms_at(start, 1, 77.0, 1.0), 77.0);
        beat.mark_at(1, 0.0, true, start + ms(30));
        beat.mark_at(1, 1_000.0, true, start + ms(1_030));
        assert_eq!(beat.ms_at(start + ms(1_000), 1, 0.0, 1.0), 970.0);
        assert_eq!(beat.ms_at(start + ms(1_050), 1, 0.0, 1.0), 1_020.0);
        assert_eq!(beat.ms_at(start + ms(1_130), 1, 0.0, 1.25), 1_125.0);
        assert_eq!(beat.ms_at(start + ms(9_000), 1, 0.0, 1.0), 1_400.0);
        beat.mark_at(1, 1_500.0, false, start + ms(1_530));
        assert_eq!(beat.ms_at(start + ms(1_510), 1, 0.0, 1.0), 1_480.0);
        beat.mark_at(1, 1_500.0, false, start + ms(6_000));
        assert_eq!(beat.ms_at(start + ms(5_000), 1, 0.0, 1.0), 1_500.0);
    }

    #[test]
    fn a_seek_or_a_new_song_shows_at_once_and_never_runs_before_it() {
        let (beat, start) = (Beat::default(), Instant::now());
        beat.mark_at(1, 90_000.0, true, start);
        assert_eq!(beat.ms_at(start + ms(10), 2, 30_000.0, 1.0), 30_000.0);
        beat.mark_at(2, 30_000.0, true, start + ms(60));
        assert_eq!(beat.ms_at(start + ms(20), 2, 0.0, 1.0), 30_000.0);
        assert_eq!(beat.ms_at(start + ms(70), 2, 0.0, 1.0), 30_010.0);
    }

    #[test]
    fn pausing_freezes_it_and_playing_goes_on_from_there() {
        let (beat, start) = (Beat::default(), Instant::now());
        beat.mark_at(1, 5_000.0, true, start);
        beat.hold(1, 5_040.0);
        assert_eq!(beat.ms_at(start + ms(60_000), 1, 0.0, 1.0), 5_040.0);
        beat.let_go_at(start + ms(60_000));
        assert_eq!(beat.ms_at(start + ms(60_010), 1, 0.0, 1.0), 5_040.0);
        beat.mark_at(1, 5_045.0, true, start + ms(60_030));
        assert_eq!(beat.ms_at(start + ms(60_040), 1, 0.0, 1.0), 5_055.0);
        beat.hold(1, 5_060.0);
        assert_eq!(beat.ms_at(start, 2, 100.0, 1.0), 100.0);
    }

    #[test]
    fn each_buffer_tells_when_its_samples_will_be_heard() {
        let (mut data, mut seen) = (vec![0.0; STEP_FRAMES * 2 * 3], Vec::new());
        let asked = Instant::now();
        let before = turn();
        fill(&mut data, 2, 48_000, Some(ms(40)), || {
            seen.push((turn(), heard_at()));
            1.0
        });
        assert!(seen.iter().all(|(now, _)| *now == before + 1) && data.iter().all(|sample| *sample == 1.0));
        assert!(seen[0].1 >= asked + ms(50));
        assert_eq!(
            seen.last().unwrap().1 - seen[0].1,
            Duration::from_micros(2 * STEP_FRAMES as u64 * 1_000_000 / 48_000)
        );
    }
}
