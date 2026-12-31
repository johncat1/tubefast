use crate::beat::{self, Beat};
use crate::effects::{Controls, Effects, blend_levels, soften};
use crate::meter;
use crate::mix::{self, Desk, Ear, Opening, Stretcher};
use crate::opus::OpusStream;
use crate::plugins;
use crate::songs::{Label, Recording, Saving, Songs};
use crate::ytm;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicU64, AtomicUsize,
    Ordering::{AcqRel, Acquire, Relaxed, Release, SeqCst},
};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::Thread;
use std::time::{Duration, Instant};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

const RANGE_BYTES: u64 = 256 * 1024;
const WINDOW_BYTES: u64 = 8 * 1024 * 1024;
const SMALL_WINDOW_BYTES: u64 = 1536 * 1024;
const KEPT_BEHIND: u64 = 1024 * 1024;
const USUAL_BYTES_PER_SECOND: u64 = 16 * 1024;
const AHEAD_SECONDS: u64 = 90;
const FRUGAL_AHEAD_SECONDS: u64 = 30;
const OPENING_SECONDS: u64 = 20;
const OPENING_NEEDED_MS: u64 = 15_000;
const MISSED_BELL: Duration = Duration::from_secs(1);
const SEAM_MS: f32 = 2.5;
const SEAM_CLOSED: f32 = 1e-4;
const WIDEST_SEAM: f32 = 4.0;
const PAUSED_POLL: Duration = Duration::from_millis(250);
const PAUSED_POLL_LONGEST: Duration = Duration::from_secs(4);
const FULLY_BUFFERED: u32 = 1000;
const WINDOW_POLL: Duration = Duration::from_millis(200);
const RESTING_POLL: Duration = Duration::from_secs(30);
const RETRY_STEP: Duration = Duration::from_millis(400);
const RETRY_LONGEST: Duration = Duration::from_secs(2);
const MAX_STALLS: u32 = 5;
const DEAD_LINK: [u16; 2] = [403, 410];
const RENEWAL_WINDOW: Duration = Duration::from_secs(60);
const RENEWAL_BACKOFF: [Duration; 3] = [Duration::ZERO, Duration::from_millis(300), Duration::from_secs(1)];
const QUEUED_CHUNKS: usize = 24;
const REFILL_BELOW: usize = 16;
const PRE_ROLL_MS: u64 = 80;
const SILENCE_SAMPLES: usize = 512;
const URL_LIFETIME: Duration = Duration::from_secs(3 * 60 * 60);
const URL_CACHE_ENTRIES: usize = 64;
const SELFTEST_FAR_SEEK_MS: u64 = 20 * 60 * 1000;
const SELFTEST_PLAY_MS: u64 = 150 * 1000;
const DEVICE_POLL: Duration = Duration::from_secs(2);
const RELEASE_AFTER: Duration = Duration::from_secs(10);
const LOAD_RETRIES: u32 = 3;
const LOAD_TIMEOUT: Duration = Duration::from_secs(25);
const AUDIO_IDLE: Duration = Duration::from_secs(4);
const HOST_RETRY_AFTER: Duration = Duration::from_secs(5 * 60);
const RAMP_MS: u32 = 20;
const STALL_AFTER: Duration = Duration::from_millis(700);
const RECOVERED_AFTER_MS: u64 = 5000;
const NO_OUTPUT: &str = "No audio output device was found";
const PREPARE_AHEAD_MS: u64 = 20_000;
const PREFIX_MS: u64 = 400;
const SPLIT_FRAMES: usize = 960;
const DAMAGED: &str = "This saved song is damaged";
const MOST_DAMAGE: u32 = 3;
const MOST_MISSING_MS: u64 = 5_000;
const MISSED_MEETING_SECONDS: f64 = 4.0;

fn retry_delay(retry: u32) -> Option<Duration> {
    (1..=LOAD_RETRIES).contains(&retry).then(|| Duration::from_secs(1 << (retry - 1)))
}

type Wake = Arc<dyn Fn() + Send + Sync>;
type Gate = Arc<dyn Fn() -> bool + Send + Sync>;
type Chunks = Arc<Mutex<Receiver<Chunk>>>;
type FailedHosts = Arc<Mutex<HashMap<String, Instant>>>;

#[derive(Clone, Default)]
struct Urls {
    streams: Arc<Mutex<HashMap<String, (Instant, ytm::Stream)>>>,
    failed_hosts: FailedHosts,
    songs: Option<Arc<Songs>>,
}

#[cfg(test)]
type Hook = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Shared {
    generation: AtomicU64,
    epoch: AtomicU64,
    position_ms: AtomicU64,
    beat: Beat,
    controls: OnceLock<Arc<Controls>>,
    duration_ms: AtomicU64,
    buffered: AtomicU32,
    loading: AtomicBool,
    buffering: AtomicBool,
    paused: AtomicBool,
    music: (Mutex<u64>, Condvar),
    ended: AtomicU64,
    handed_off: AtomicBool,
    failed: AtomicBool,
    even_volume: AtomicBool,
    fading_out: AtomicBool,
    fade_ms: AtomicU32,
    crossfade_ms: AtomicU32,
    dj_ms: AtomicU32,
    tail: Mutex<Option<Tail>>,
    revision: AtomicU64,
    error: Mutex<Option<ytm::StreamError>>,
    carry: Mutex<Option<Carry>>,
    transition: Mutex<Transition>,
    queued: AtomicUsize,
    decoder_resting: AtomicBool,
    decoder: OnceLock<Thread>,
    #[cfg(test)]
    queued_end: AtomicU64,
    #[cfg(test)]
    rests: AtomicUsize,
    #[cfg(test)]
    before_publish: Mutex<Option<Hook>>,
    #[cfg(feature = "capture")]
    play_pressed: Mutex<Option<Instant>>,
}

impl Shared {
    fn ring_decoder(&self) {
        if let Some(decoder) = self.decoder.get() {
            decoder.unpark();
        }
    }

    fn chunk_taken(&self) {
        if self.queued.fetch_sub(1, SeqCst) <= REFILL_BELOW && self.decoder_resting.swap(false, SeqCst) {
            self.ring_decoder();
        }
    }

    fn wants_more(&self) -> bool {
        self.queued.load(SeqCst) < REFILL_BELOW
    }

    fn set_paused(&self, paused: bool) {
        let heard = self.heard_ms();
        let before = self.paused.swap(paused, Relaxed);
        if paused && !before {
            self.beat.hold(self.epoch.load(Relaxed), heard);
        }
        if before && !paused {
            self.beat.let_go();
        }
        if before != paused {
            self.ring_waiting();
        }
    }

    fn heard_ms(&self) -> f64 {
        let speed = self.controls.get().map_or(1.0, |controls| controls.speed());
        let epoch = self.epoch.load(Acquire);
        let otherwise = self.position_ms.load(Relaxed) as f64;
        self.beat.ms_at(Instant::now(), epoch, otherwise, speed)
    }

    fn ring_waiting(&self) {
        *self.music.0.lock().unwrap() += 1;
        self.music.1.notify_all();
    }

    fn publish_end(&self, epoch: u64) {
        self.ended.store(epoch + 1, Release);
    }

    fn take_end(&self) -> bool {
        self.ended.swap(0, AcqRel) == self.epoch.load(Relaxed) + 1
    }

    fn if_current<T>(&self, generation: u64, publish: impl FnOnce(&mut Transition) -> T) -> Option<T> {
        #[cfg(test)]
        if let Some(hook) = self.before_publish.lock().unwrap().take() {
            hook();
        }
        let mut transition = self.transition.lock().unwrap();
        (self.generation.load(Relaxed) == generation).then(|| publish(&mut transition))
    }
}

#[derive(Default)]
struct Tail {
    epoch: u64,
    chunks: VecDeque<Chunk>,
    meeting: Option<Appointment>,
}

#[derive(Clone, Copy)]
struct Appointment {
    lasts: f64,
    locked: bool,
    revision: u64,
}

fn split_sound(samples: &[f32], like: &Chunk, start_ms: u64) -> impl Iterator<Item = Chunk> {
    let (epoch, rate, channels, gain) = (like.epoch, like.rate, like.channels, like.gain);
    let size = SPLIT_FRAMES * channels.max(1) as usize;
    samples.chunks(size).enumerate().map(move |(index, part)| Chunk {
        samples: part.to_vec(),
        start_ms: start_ms + (index * SPLIT_FRAMES) as u64 * 1000 / u64::from(rate.max(1)),
        epoch,
        rate,
        channels,
        gain,
        end: false,
    })
}

struct Listening {
    epoch: u64,
    ear: Ear,
    tail_from: f64,
}

impl Listening {
    fn arrange(self, tail: Tail, arriving: Option<&Opening>, revision: u64, wish: f64) -> (VecDeque<Chunk>, Tail) {
        let alike = |chunk: &&Chunk| chunk.rate == self.ear.rate() && chunk.channels == tail.chunks[0].channels;
        let Some(first) = tail.chunks.front().filter(alike) else {
            return (VecDeque::new(), tail);
        };
        let samples: Vec<f32> = tail
            .chunks
            .iter()
            .filter(alike)
            .flat_map(|chunk| chunk.samples.iter().copied())
            .collect();
        let (channels, rate) = (first.channels.max(1) as usize, f64::from(first.rate));
        let meeting = mix::meet(&self.ear, self.tail_from, arriving, wish);
        let leave = meeting.leave - self.tail_from;
        let stretcher = Stretcher::new();
        let (alone, at) = stretcher.glide(&samples, channels, first.rate, leave, meeting.speed);
        let together = stretcher.steady(&samples, channels, at, meeting.speed);
        let leave_ms = first.start_ms + (at * 1000.0 / rate) as u64;
        let tail = Tail {
            epoch: tail.epoch,
            chunks: split_sound(&together, first, leave_ms).collect(),
            meeting: Some(Appointment {
                lasts: meeting.lasts,
                locked: meeting.locked,
                revision,
            }),
        };
        (split_sound(&alone, first, first.start_ms).collect(), tail)
    }
}

fn least_length(fade: u64, dj: bool) -> u64 {
    if dj { 2 * fade } else { 3 * fade }
}

struct Blend {
    samples: Vec<f32>,
    channels: usize,
    rate: u32,
    gain: f32,
    frame: f64,
    into_epoch: u64,
    frames: usize,
    desk: Option<Desk>,
}

impl Blend {
    fn new(tail: Tail, even: bool, into_epoch: u64, revision: u64) -> Option<Self> {
        let first = tail.chunks.front()?;
        let (channels, rate) = (first.channels.max(1) as usize, first.rate);
        let gain = if even { first.gain } else { 1.0 };
        let alike = tail
            .chunks
            .iter()
            .filter(|chunk| (chunk.channels as usize, chunk.rate) == (channels, rate));
        let samples: Vec<f32> = alike.flat_map(|chunk| chunk.samples.iter().copied()).collect();
        let kept = tail.meeting.map(|meeting| meeting.revision + 1 == revision);
        let longest = match (tail.meeting, kept) {
            (Some(meeting), Some(true)) => meeting.lasts,
            (Some(_), _) => MISSED_MEETING_SECONDS,
            _ => f64::INFINITY,
        };
        Some(Self {
            frames: (samples.len() / channels).min((longest * f64::from(rate)) as usize),
            desk: tail
                .meeting
                .map(|meeting| Desk::new(channels, rate, meeting.locked && kept == Some(true))),
            samples,
            channels,
            rate,
            gain,
            frame: 0.0,
            into_epoch,
        })
    }

    fn mix(&mut self, incoming: f32, channel: usize, channels: usize, rate: u32) -> Option<f32> {
        let frames = self.frames;
        let at = self.frame as usize;
        if at + 1 >= frames {
            return None;
        }
        let side = channel.min(self.channels - 1);
        let between = self.frame.fract() as f32;
        let (here, next) = (
            self.samples[at * self.channels + side],
            self.samples[(at + 1) * self.channels + side],
        );
        let leaving = (here + (next - here) * between) * self.gain;
        let progress = at as f32 / frames as f32;
        if channel + 1 >= channels {
            self.frame += self.rate as f64 / rate.max(1) as f64;
        }
        if let Some(desk) = &mut self.desk {
            return Some(soften(desk.mix(side, incoming, leaving, progress)));
        }
        let (rising, falling) = blend_levels(progress);
        Some(incoming * rising + leaving * falling)
    }
}

struct Carry {
    samples: Vec<f32>,
    rate: u32,
    channels: u16,
    gain: f32,
    epoch: u64,
    ahead: VecDeque<Chunk>,
    ms: f64,
}

struct Plan {
    video_id: String,
    index: usize,
}

#[derive(Clone, Copy, PartialEq)]
struct Token {
    generation: u64,
    epoch: u64,
    revision: u64,
    index: usize,
}

#[derive(Default)]
struct Ticket {
    cancelled: AtomicBool,
    adopted_generation: AtomicU64,
}

impl Ticket {
    fn gate(self: &Arc<Self>, shared: &Arc<Shared>) -> Gate {
        let (ticket, shared) = (self.clone(), shared.clone());
        Arc::new(move || {
            let adopted = ticket.adopted_generation.load(Relaxed);
            !ticket.cancelled.load(Relaxed) && (adopted == 0 || adopted == shared.generation.load(Relaxed))
        })
    }
}

struct Job {
    token: Token,
    ticket: Arc<Ticket>,
    video_id: String,
}

struct Prepared {
    opening: Option<Arc<Opening>>,
    track: Track,
    prefix: VecDeque<Chunk>,
    drained: bool,
}

impl Prepared {
    fn decode(mut track: Track, gate: &Gate, dj_ms: u64) -> Option<Self> {
        let wanted_ms = if dj_ms > 0 { mix::opening_ms(dj_ms) } else { PREFIX_MS };
        let mut prefix = VecDeque::new();
        let mut buffered_us = 0;
        let mut drained = false;
        while buffered_us < wanted_ms * 1000 {
            if !gate() {
                return None;
            }
            match track.next_chunk(0) {
                Ok(Some(chunk)) if chunk.samples.is_empty() => {}
                Ok(Some(chunk)) => {
                    buffered_us += (chunk.samples.len() / chunk.channels.max(1) as usize) as u64 * 1_000_000 / chunk.rate.max(1) as u64;
                    prefix.push_back(chunk);
                }
                Ok(None) => {
                    drained = true;
                    break;
                }
                Err(_) => return None,
            }
        }
        let opening = prefix.front().filter(|_| dj_ms > 0).and_then(|first| {
            let mut ear = Ear::new(first.rate);
            for chunk in prefix.iter().filter(|chunk| chunk.rate == first.rate) {
                ear.hear(&chunk.samples, chunk.channels as usize);
            }
            ear.opening().map(Arc::new)
        });
        (!prefix.is_empty()).then_some(Self {
            opening,
            track,
            prefix,
            drained,
        })
    }
}

struct Candidate {
    token: Token,
    ticket: Arc<Ticket>,
    ready: Option<Box<Prepared>>,
}

struct Handoff {
    track: Track,
    drained: bool,
    epoch: u64,
}

#[derive(Default)]
struct Transition {
    handoff: Option<Handoff>,
    plan: Option<Plan>,
    candidate: Option<Candidate>,
    committed: Option<usize>,
}

impl Transition {
    fn discard(&mut self) -> Option<Candidate> {
        self.candidate
            .take()
            .inspect(|candidate| candidate.ticket.cancelled.store(true, Relaxed))
    }

    fn replace_plan(&mut self, shared: &Shared, plan: Option<Plan>) -> Option<Candidate> {
        self.plan = plan;
        shared.revision.fetch_add(1, Relaxed);
        self.discard()
    }

    fn token(&self, shared: &Shared, generation: u64, epoch: u64) -> Option<Token> {
        let index = self.plan.as_ref()?.index;
        let current = shared.generation.load(Relaxed) == generation && shared.epoch.load(Relaxed) == epoch;
        current.then(|| Token {
            generation,
            epoch,
            revision: shared.revision.load(Relaxed),
            index,
        })
    }

    fn request(&mut self, shared: &Shared, generation: u64, epoch: u64) -> Option<(Job, Option<Candidate>)> {
        let token = self.token(shared, generation, epoch)?;
        if self.candidate.as_ref().is_some_and(|candidate| candidate.token == token) {
            return None;
        }
        let video_id = self.plan.as_ref()?.video_id.clone();
        let stale = self.discard();
        let ticket = Arc::new(Ticket::default());
        self.candidate = Some(Candidate {
            token,
            ticket: ticket.clone(),
            ready: None,
        });
        Some((Job { token, ticket, video_id }, stale))
    }

    fn publish(&mut self, token: Token, ready: Option<Prepared>) -> Option<Prepared> {
        match self.candidate.as_mut().filter(|candidate| candidate.token == token) {
            Some(candidate) => {
                candidate.ready = ready.map(Box::new);
                None
            }
            None => ready,
        }
    }

    fn arriving(&self, token: Token) -> Option<Arc<Opening>> {
        let candidate = self.candidate.as_ref().filter(|candidate| candidate.token == token)?;
        candidate.ready.as_ref()?.opening.clone()
    }

    fn opening_loaded(&self) -> bool {
        let prepared = self.candidate.as_ref().and_then(|candidate| candidate.ready.as_ref());
        prepared.is_some_and(|prepared| prepared.track.state.opening_loaded())
    }

    fn commit(&mut self, shared: &Shared) -> Option<VecDeque<Chunk>> {
        if self.handoff.is_some() {
            return None;
        }
        let token = self.token(shared, shared.generation.load(Relaxed), shared.epoch.load(Relaxed))?;
        let candidate = self
            .candidate
            .take_if(|candidate| candidate.token == token && candidate.ready.is_some())?;
        let Prepared {
            mut track,
            mut prefix,
            drained,
            ..
        } = *candidate.ready?;
        let generation = shared.generation.fetch_add(1, Relaxed) + 1;
        shared.position_ms.store(prefix.front().map_or(0, |chunk| chunk.start_ms), Relaxed);
        let epoch = shared.epoch.fetch_add(1, Release) + 1;
        candidate.ticket.adopted_generation.store(generation, Relaxed);
        track.state.opening.store(false, Relaxed);
        track.generation = generation;
        for chunk in &mut prefix {
            chunk.epoch = epoch;
        }
        shared.duration_ms.store(track.state.duration_ms.load(Relaxed), Relaxed);
        shared.buffered.store(track.state.buffered.load(Relaxed), Relaxed);
        for flag in [&shared.loading, &shared.buffering, &shared.failed] {
            flag.store(false, Relaxed);
        }
        self.plan = None;
        shared.revision.fetch_add(1, Relaxed);
        self.committed = Some(token.index);
        self.handoff = Some(Handoff { track, drained, epoch });
        shared.handed_off.store(true, Release);
        Some(prefix)
    }
}

fn ahead_seconds(opening: bool, frugal: bool) -> u64 {
    match (opening, frugal) {
        (true, _) => OPENING_SECONDS,
        (false, true) => FRUGAL_AHEAD_SECONDS,
        (false, false) => AHEAD_SECONDS,
    }
}

struct StreamState {
    cancelled: AtomicBool,
    playable: AtomicBool,
    opening: AtomicBool,
    filling: AtomicBool,
    buffered: AtomicU32,
    duration_ms: AtomicU64,
    renewed: AtomicU32,
    current: Gate,
}

impl StreamState {
    fn new(current: Gate) -> Arc<Self> {
        Arc::new(Self {
            cancelled: AtomicBool::new(false),
            playable: AtomicBool::new(false),
            opening: AtomicBool::new(false),
            filling: AtomicBool::new(true),
            buffered: AtomicU32::new(0),
            duration_ms: AtomicU64::new(0),
            renewed: AtomicU32::new(0),
            current,
        })
    }

    fn of_opening(current: Gate) -> Arc<Self> {
        let state = Self::new(current);
        state.opening.store(true, Relaxed);
        state
    }

    fn opening_loaded(&self) -> bool {
        let buffered = self.buffered.load(Relaxed);
        buffered >= FULLY_BUFFERED || u64::from(buffered) * self.duration_ms.load(Relaxed) / 1000 >= OPENING_NEEDED_MS
    }

    fn ahead_bytes(&self, len: u64) -> u64 {
        let seconds = ahead_seconds(self.opening.load(Relaxed), plugins::frugal());
        match self.duration_ms.load(Relaxed) {
            0 => seconds * USUAL_BYTES_PER_SECOND,
            duration_ms => len.saturating_mul(seconds * 1000) / duration_ms,
        }
    }

    fn live(&self) -> bool {
        !self.cancelled.load(Relaxed) && (self.current)()
    }
}

struct Recovery {
    attempts: u32,
    from_ms: Option<u64>,
}

impl Recovery {
    fn new() -> Self {
        Self {
            attempts: 0,
            from_ms: None,
        }
    }

    fn begin(&mut self, from_ms: u64) -> bool {
        if self.attempts >= LOAD_RETRIES {
            return false;
        }
        self.attempts += 1;
        self.from_ms = Some(from_ms);
        true
    }

    fn played(&mut self, start_ms: u64) {
        if self.from_ms.is_some_and(|from| start_ms >= from + RECOVERED_AFTER_MS) {
            self.reset();
        }
    }

    fn reset(&mut self) {
        (self.attempts, self.from_ms) = (0, None);
    }
}

fn bump_epoch(epoch: &AtomicU64, known: u64) -> u64 {
    match epoch.compare_exchange(known, known + 1, Relaxed, Relaxed) {
        Ok(_) => known + 1,
        Err(actual) => actual,
    }
}

struct Chunk {
    samples: Vec<f32>,
    start_ms: u64,
    epoch: u64,
    rate: u32,
    channels: u16,
    gain: f32,
    end: bool,
}

impl Chunk {
    fn end_of_track(epoch: u64) -> Self {
        Self {
            samples: Vec::new(),
            start_ms: 0,
            epoch,
            rate: 0,
            channels: 0,
            gain: 1.0,
            end: true,
        }
    }
}

struct FirstLoad {
    video_id: String,
    generation: u64,
    deadline: Instant,
    ready: AtomicBool,
}

impl FirstLoad {
    fn expired(&self) -> bool {
        !self.ready.load(Relaxed) && Instant::now() >= self.deadline
    }
}

enum Cmd {
    Load { load: Arc<FirstLoad>, epoch: u64 },
    Reopen { video_id: String, generation: u64, retry: u32 },
    Opened(Track),
    Failed { generation: u64, message: ytm::StreamError },
    Seek { ms: u64, epoch: u64 },
    Plan,
}

#[derive(Default)]
struct Window {
    pieces: BTreeMap<u64, Vec<u8>>,
    reader: u64,
}

impl Window {
    fn piece_at(&self, at: u64) -> Option<&[u8]> {
        let (start, bytes) = self.pieces.range(..=at).next_back()?;
        bytes.get((at - start) as usize..).filter(|rest| !rest.is_empty())
    }

    fn loaded_until(&self, from: u64) -> u64 {
        let mut at = from;
        while let Some(rest) = self.piece_at(at) {
            at += rest.len() as u64;
        }
        at
    }

    fn next_loaded(&self, after: u64) -> Option<u64> {
        self.pieces.range(after + 1..).next().map(|(start, _)| *start)
    }

    fn held(&self) -> u64 {
        self.pieces.values().map(|bytes| bytes.len() as u64).sum()
    }

    fn add(&mut self, at: u64, bytes: &[u8]) {
        if let Some((start, piece)) = self.pieces.range_mut(..=at).next_back()
            && start + piece.len() as u64 == at
            && piece.len() as u64 + bytes.len() as u64 <= RANGE_BYTES
        {
            piece.extend_from_slice(bytes);
        } else {
            let mut piece = Vec::with_capacity(RANGE_BYTES as usize);
            piece.extend_from_slice(bytes);
            self.pieces.insert(at, piece);
        }
    }

    fn make_room(&mut self, ahead: u64, most: u64) {
        let behind_kept = if most < WINDOW_BYTES { 0 } else { KEPT_BEHIND };
        while self.held() + RANGE_BYTES > most {
            let behind = self.pieces.iter().next().map(|(start, bytes)| (*start, start + bytes.len() as u64));
            let beyond = self.pieces.keys().next_back().copied();
            match (behind, beyond) {
                (Some((start, end)), _) if end + behind_kept <= self.reader => self.pieces.remove(&start),
                (_, Some(start)) if start > self.reader + ahead => self.pieces.remove(&start),
                _ => return,
            };
        }
    }
}

#[derive(Debug, PartialEq)]
enum Refusal {
    DeadLink,
    Unreachable,
}

fn refusal(error: ureq::Error) -> Refusal {
    match error {
        ureq::Error::Status(code, _) if DEAD_LINK.contains(&code) => Refusal::DeadLink,
        _ => Refusal::Unreachable,
    }
}

struct Renewals {
    backoff: [Duration; 3],
    spent: VecDeque<Instant>,
}

impl Renewals {
    fn new(backoff: [Duration; 3]) -> Self {
        Self {
            backoff,
            spent: VecDeque::new(),
        }
    }

    fn allow(&mut self, now: Instant) -> Option<Duration> {
        self.spent.retain(|at| now.duration_since(*at) < RENEWAL_WINDOW);
        let delay = *self.backoff.get(self.spent.len())?;
        self.spent.push_back(now);
        Some(delay)
    }
}

fn same_audio(stream: &ytm::Stream, itag: u64, len: u64) -> Option<&ytm::Stream> {
    std::iter::once(stream)
        .chain(stream.fallback.as_deref())
        .find(|fresh| fresh.itag == itag && fresh.len == len)
}

fn alternate_audio_url(url: &str) -> Option<(String, String)> {
    let request = ureq::get(url).request_url().ok()?;
    let mut alternate = request.as_url().clone();
    let primary = alternate.host_str()?.to_owned();
    if alternate.scheme() != "https" || !primary.ends_with(".googlevideo.com") {
        return None;
    }
    let query = request.query_pairs();
    let parameter = |name| query.iter().find_map(|&(key, value)| (key == name).then_some(value));
    let fvip = parameter("fvip")?;
    let mut hosts = parameter("mn")?.split(',');
    let (first, second) = (hosts.next()?, hosts.next()?);
    let valid =
        |name: &str| name.starts_with("sn-") && !name.ends_with('-') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !valid(first) || !valid(second) || fvip.is_empty() || !fvip.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let label = format!("rr{fvip}---{second}");
    let host = format!("{label}.googlevideo.com");
    if label.len() > 63 || host == primary {
        return None;
    }
    alternate.set_host(Some(&host)).ok()?;
    Some((primary, alternate.into()))
}

struct AudioRoute {
    primary: String,
    alternate: Option<(String, String)>,
    use_alternate: bool,
}

impl AudioRoute {
    fn new(primary: String, failed_hosts: &FailedHosts) -> Self {
        let alternate = alternate_audio_url(&primary);
        let use_alternate = alternate.as_ref().is_some_and(|(host, _)| {
            let mut failed = failed_hosts.lock().unwrap();
            failed.retain(|_, retry_at| Instant::now() < *retry_at);
            failed.contains_key(host)
        });
        Self {
            primary,
            alternate,
            use_alternate,
        }
    }

    fn url(&self) -> &str {
        match &self.alternate {
            Some((_, url)) if self.use_alternate => url,
            _ => &self.primary,
        }
    }

    fn switch(&mut self, failed_hosts: &FailedHosts) -> bool {
        let Some((host, _)) = &self.alternate else { return false };
        let mut failed = failed_hosts.lock().unwrap();
        if self.use_alternate {
            failed.remove(host);
        } else {
            failed.insert(host.clone(), Instant::now() + HOST_RETRY_AFTER);
        }
        self.use_alternate = !self.use_alternate;
        true
    }
}

#[derive(Default)]
enum Aside {
    #[default]
    Nowhere,
    Growing(Saving),
    Whole(Recording),
}

impl Aside {
    fn through(&self, at: u64, len: u64) -> Option<u64> {
        match self {
            Self::Nowhere => None,
            Self::Growing(saving) => saving.through(at),
            Self::Whole(_) => (at < len).then_some(len),
        }
    }

    fn read(&mut self, at: u64, into: &mut [u8]) -> Option<usize> {
        match self {
            Self::Nowhere => None,
            Self::Growing(saving) => saving.read_back(at, into),
            Self::Whole(recording) => recording.read_quietly(at, into),
        }
    }
}

struct Shelved {
    songs: Arc<Songs>,
    video_id: String,
    quality: u8,
    saving: Saving,
}

struct Fetch {
    shelf: Option<(Arc<Songs>, String, u8)>,
    failed_hosts: FailedHosts,
    window: Mutex<Window>,
    changed: Condvar,
    len: u64,
    usual_len: u64,
    failed: AtomicBool,
    state: Arc<StreamState>,
    aside: Mutex<Aside>,
}

impl Fetch {
    fn audio_agent(idle: Duration) -> ureq::Agent {
        meter::agent().timeout_connect(idle).timeout_read(idle).timeout_write(idle).build()
    }

    fn start(
        yt: &Arc<ytm::Client>,
        url: String,
        failed_hosts: FailedHosts,
        (len, usual_len): (u64, u64),
        state: Arc<StreamState>,
        shelved: Option<Shelved>,
        renew: impl FnMut() -> Option<String> + Send + 'static,
    ) -> Arc<Fetch> {
        let yt = yt.clone();
        let (shelf, aside) = match shelved {
            Some(kept) => (Some((kept.songs, kept.video_id, kept.quality)), Aside::Growing(kept.saving)),
            None => (None, Aside::Nowhere),
        };
        let fetch = Arc::new(Fetch {
            shelf,
            failed_hosts,
            window: Mutex::default(),
            changed: Condvar::new(),
            len,
            usual_len,
            failed: AtomicBool::new(false),
            state,
            aside: Mutex::new(aside),
        });
        let worker = fetch.clone();
        std::thread::spawn(move || {
            meter::this_thread_loads(meter::Kind::Songs);
            let agent = Self::audio_agent(AUDIO_IDLE);
            let get = |url: &str, from: u64, to: u64| {
                let request = agent.get(&format!("{url}&range={from}-{to}"));
                match request.set("User-Agent", &yt.player_agent()).call() {
                    Ok(response) => Ok(response.into_reader()),
                    Err(error) => Err(refusal(error)),
                }
            };
            let complete = worker.download(url, get, renew, Renewals::new(RENEWAL_BACKOFF));
            worker.failed.store(!complete, Relaxed);
            worker.changed.notify_all();
        });
        fetch
    }

    fn current(&self) -> bool {
        self.state.live()
    }

    fn next_range(&self) -> Option<(u64, u64)> {
        let mut window = self.window.lock().unwrap();
        while self.current() {
            let reach = self.reach(&window, window.reader);
            if window.held() >= self.len {
                self.state.filling.store(false, Release);
                return None;
            }
            let ahead = self.state.ahead_bytes(self.len);
            window.make_room(ahead, self.most_held());
            let from = reach;
            self.show_loaded(from);
            if from < self.len && from < window.reader + ahead {
                self.state.filling.store(true, Release);
                let to = (from + RANGE_BYTES).min(self.len).min(window.next_loaded(from).unwrap_or(u64::MAX));
                return Some((from, to - 1));
            }
            self.state.filling.store(false, Release);
            window = self.changed.wait_timeout(window, RESTING_POLL).unwrap().0;
        }
        None
    }

    fn most_held(&self) -> u64 {
        match *self.aside.lock().unwrap() {
            Aside::Nowhere => WINDOW_BYTES,
            _ => SMALL_WINDOW_BYTES,
        }
    }

    fn reach(&self, window: &Window, from: u64) -> u64 {
        let aside = self.aside.lock().unwrap();
        let mut at = from;
        loop {
            at = window.loaded_until(at);
            match aside.through(at, self.len) {
                Some(further) => at = further,
                None => return at,
            }
        }
    }

    fn read_aside(&self, at: u64, into: &mut [u8]) -> Option<usize> {
        let mut aside = self.aside.lock().unwrap();
        aside.through(at, self.len)?;
        let read = aside.read(at, into);
        if read.is_none() {
            *aside = Aside::Nowhere;
        }
        read
    }

    fn set_aside(&self, at: u64, bytes: &[u8]) {
        let mut aside = self.aside.lock().unwrap();
        *aside = match std::mem::take(&mut *aside) {
            Aside::Growing(saving) => match saving.write(at, bytes) {
                Some(saving) => Aside::Growing(saving),
                None => self
                    .shelf
                    .as_ref()
                    .and_then(|(songs, video_id, quality)| songs.find(video_id, *quality))
                    .map_or(Aside::Nowhere, |(_, recording)| Aside::Whole(recording)),
            },
            other => other,
        };
    }

    fn show_loaded(&self, until: u64) {
        self.state.buffered.store((until * 1000 / self.len.max(1)) as u32, Relaxed);
    }

    fn keep(&self, at: u64, to: u64, bytes: &[u8]) -> bool {
        if self.usual_len > self.len {
            meter::shrunk((bytes.len() as f64 * (self.usual_len as f64 / self.len as f64 - 1.0)) as u64);
        }
        self.set_aside(at, bytes);
        let mut window = self.window.lock().unwrap();
        window.add(at, bytes);
        let loaded = self.reach(&window, window.reader);
        self.show_loaded(loaded);
        let reader = window.reader;
        drop(window);
        self.changed.notify_all();
        let next = at + bytes.len() as u64;
        (reader <= next && next <= loaded) || (next..=to).contains(&reader)
    }

    fn starving(&self) -> bool {
        let window = self.window.lock().unwrap();
        window.reader < self.len && self.reach(&window, window.reader) == window.reader
    }

    fn rest(&self, delay: Duration) {
        let window = self.window.lock().unwrap();
        drop(self.changed.wait_timeout_while(window, delay, |_| self.current()).unwrap());
    }

    fn renewed(&self, renewals: &mut Renewals, renew: &mut impl FnMut() -> Option<String>) -> Option<String> {
        let delay = renewals.allow(Instant::now())?;
        let window = self.window.lock().unwrap();
        drop(self.changed.wait_timeout_while(window, delay, |_| self.current()).unwrap());
        if !self.current() {
            return None;
        }
        let fresh = renew()?;
        self.state.renewed.fetch_add(1, Relaxed);
        Some(fresh)
    }

    fn download<Body: Read>(
        &self,
        url: String,
        mut get: impl FnMut(&str, u64, u64) -> Result<Body, Refusal>,
        mut renew: impl FnMut() -> Option<String>,
        mut renewals: Renewals,
    ) -> bool {
        let mut route = AudioRoute::new(url, &self.failed_hosts);
        let mut switched = false;
        let mut stalls = 0;
        let mut retries = 0;
        let mut block = [0u8; 16 * 1024];
        while let Some((from, to)) = self.next_range() {
            let mut at = from;
            let failure = match get(route.url(), from, to) {
                Ok(mut body) => loop {
                    let read = match body.read(&mut block) {
                        Ok(0) => break (at == from).then_some(Refusal::Unreachable),
                        Ok(read) => read,
                        Err(_) => break (at <= to).then_some(Refusal::Unreachable),
                    };
                    if !self.current() {
                        return true;
                    }
                    let useful = self.keep(at, to, &block[..read]);
                    at += read as u64;
                    if !useful {
                        break None;
                    }
                },
                Err(error) => Some(error),
            };
            if at > from {
                (stalls, retries) = (0, 0);
                switched = false;
            }
            if failure == Some(Refusal::Unreachable) && !switched && route.switch(&self.failed_hosts) {
                switched = true;
                continue;
            }
            switched = false;
            if failure == Some(Refusal::DeadLink) || (failure.is_some() && !self.state.playable.load(Relaxed)) {
                if let Some(fresh) = self.renewed(&mut renewals, &mut renew) {
                    route = AudioRoute::new(fresh, &self.failed_hosts);
                    continue;
                }
                if !self.current() {
                    return true;
                }
                if self.starving() || !self.state.playable.load(Relaxed) {
                    return false;
                }
            }
            if at > from {
                continue;
            }
            if self.starving() {
                stalls += 1;
                if stalls >= MAX_STALLS {
                    return false;
                }
            }
            retries += 1;
            self.rest((RETRY_STEP * retries).min(RETRY_LONGEST));
        }
        true
    }
}

struct Reader {
    fetch: Arc<Fetch>,
    at: u64,
    seekable: Arc<AtomicBool>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.fetch.state.cancelled.store(true, Relaxed);
        self.fetch.changed.notify_all();
    }
}

impl Read for Reader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut window = self.fetch.window.lock().unwrap();
        loop {
            window.reader = self.at;
            if let Some(loaded) = window.piece_at(self.at) {
                let count = loaded.len().min(out.len());
                out[..count].copy_from_slice(&loaded[..count]);
                self.at += count as u64;
                window.reader = self.at;
                drop(window);
                self.fetch.changed.notify_all();
                return Ok(count);
            }
            if let Some(count) = self.fetch.read_aside(self.at, out) {
                self.at += count as u64;
                window.reader = self.at;
                drop(window);
                self.fetch.changed.notify_all();
                return Ok(count);
            }
            if !self.fetch.current() {
                return Err(io::Error::other("cancelled"));
            }
            if self.at >= self.fetch.len {
                return Ok(0);
            }
            if self.fetch.failed.load(Relaxed) {
                return Err(io::Error::other("The connection was lost while streaming"));
            }
            self.fetch.changed.notify_all();
            window = self.fetch.changed.wait_timeout(window, WINDOW_POLL).unwrap().0;
        }
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(offset) => offset as i64,
            SeekFrom::Current(delta) => self.at as i64 + delta,
            SeekFrom::End(delta) => self.fetch.len as i64 + delta,
        };
        self.at = target.clamp(0, self.fetch.len as i64) as u64;
        Ok(self.at)
    }
}

impl MediaSource for Reader {
    fn is_seekable(&self) -> bool {
        self.seekable.load(Relaxed)
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.fetch.len)
    }
}

struct Track {
    video_id: String,
    generation: u64,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    id: u32,
    time_base: Option<TimeBase>,
    buffer: Option<SampleBuffer<f32>>,
    trim_ms: Option<u64>,
    finished: bool,
    gain: f32,
    saved: bool,
    damage: u32,
    heard_ms: u64,
    state: Arc<StreamState>,
}

impl Track {
    fn open(yt: &Arc<ytm::Client>, urls: &Urls, video_id: &str, generation: u64) -> Result<Track, String> {
        Self::open_if(yt, urls, video_id, generation, &(Arc::new(|| true) as Gate))
            .map_err(|error| error.message)?
            .ok_or_else(|| "Stream resolution was cancelled".to_owned())
    }

    fn open_if(
        yt: &Arc<ytm::Client>,
        urls: &Urls,
        video_id: &str,
        generation: u64,
        gate: &Gate,
    ) -> Result<Option<Track>, ytm::StreamError> {
        let current = || gate();
        let state = || match generation {
            0 => StreamState::of_opening(gate.clone()),
            _ => StreamState::new(gate.clone()),
        };
        let wanted = ytm::least_quality(plugins::saving());
        if let Some(track) = Self::replay(urls, video_id, wanted, generation, &state) {
            return Ok(Some(track));
        }
        let Some(mut stream) = resolve_if(yt, urls, video_id, &current)? else {
            return Ok(None);
        };
        if !current() {
            return Ok(None);
        }
        let fallback = stream.fallback.take();
        match Self::open_stream(yt, urls, stream, video_id, generation, state()) {
            Ok(track) if current() => Ok(Some(track)),
            Ok(_) => Ok(None),
            Err(_) if !current() => Ok(None),
            Err(message) => match fallback {
                Some(aac) if current() => Self::open_stream(yt, urls, *aac, video_id, generation, state())
                    .map(Some)
                    .map_err(Into::into),
                Some(_) => Ok(None),
                None => Err(message.into()),
            },
        }
    }

    fn replay(urls: &Urls, video_id: &str, quality: u8, generation: u64, state: &impl Fn() -> Arc<StreamState>) -> Option<Track> {
        let songs = urls.songs.as_ref()?;
        let (label, recording) = songs.find(video_id, quality)?;
        let track = Self::of_recording(label, recording, generation, state());
        if track.is_err() {
            songs.remove(video_id);
        }
        track.ok()
    }

    fn of_recording(label: Label, recording: Recording, generation: u64, state: Arc<StreamState>) -> Result<Track, String> {
        state.duration_ms.store(label.duration_ms, Relaxed);
        state.buffered.store(FULLY_BUFFERED, Relaxed);
        state.filling.store(false, Relaxed);
        let source = MediaSourceStream::new(Box::new(recording), Default::default());
        let format = Self::probe(source, label.opus).map_err(|error| error.to_string())?;
        let track = Self::of_format(format, label.opus, &label.video_id, generation, label.gain, state)?;
        Ok(Track { saved: true, ..track })
    }

    fn probe(source: MediaSourceStream, opus: bool) -> Result<Box<dyn FormatReader>, DecodeError> {
        let mut hint = Hint::new();
        hint.with_extension(if opus { "webm" } else { "m4a" });
        let found = symphonia::default::get_probe().format(&hint, source, &FormatOptions::default(), &MetadataOptions::default());
        found.map(|probed| probed.format)
    }

    fn open_stream(
        yt: &Arc<ytm::Client>,
        urls: &Urls,
        stream: ytm::Stream,
        video_id: &str,
        generation: u64,
        state: Arc<StreamState>,
    ) -> Result<Track, String> {
        let ytm::Stream {
            url,
            itag,
            len,
            usual_len,
            duration_ms,
            opus,
            gain,
            mut visitor,
            ..
        } = stream;
        state.duration_ms.store(duration_ms, Relaxed);
        let seekable = Arc::new(AtomicBool::new(false));
        let renew = {
            let (yt, urls, video_id, state) = (yt.clone(), urls.clone(), video_id.to_owned(), state.clone());
            move || {
                yt.retire_visitor(&visitor);
                urls.streams.lock().unwrap().remove(&video_id);
                let fresh = resolve_if(&yt, &urls, &video_id, &|| state.live()).ok()??;
                visitor.clone_from(&fresh.visitor);
                same_audio(&fresh, itag, len).map(|fresh| fresh.url.clone())
            }
        };
        let label = Label {
            video_id: video_id.to_owned(),
            quality: ytm::quality_of(itag),
            opus,
            len,
            duration_ms,
            gain,
        };
        let quality = label.quality;
        let shelved = urls.songs.as_ref().and_then(|songs| {
            Some(Shelved {
                saving: songs.save(label)?,
                songs: songs.clone(),
                video_id: video_id.to_owned(),
                quality,
            })
        });
        let fetch = Fetch::start(yt, url, urls.failed_hosts.clone(), (len, usual_len), state.clone(), shelved, renew);
        let reader = Reader {
            fetch: fetch.clone(),
            at: 0,
            seekable: seekable.clone(),
        };
        let source = MediaSourceStream::new(Box::new(reader), Default::default());
        let format = Self::probe(source, opus).map_err(|error| {
            if fetch.failed.load(Relaxed) && fetch.window.lock().unwrap().held() == 0 {
                "Could not load audio from YouTube".to_owned()
            } else {
                error.to_string()
            }
        })?;
        seekable.store(true, Relaxed);
        Self::of_format(format, opus, video_id, generation, gain, state)
    }

    fn of_format(
        format: Box<dyn FormatReader>,
        opus: bool,
        video_id: &str,
        generation: u64,
        gain: f32,
        state: Arc<StreamState>,
    ) -> Result<Track, String> {
        let track = format.default_track().ok_or("This stream has no audio track")?;
        let (id, time_base) = (track.id, track.codec_params.time_base);
        let options = DecoderOptions::default();
        let decoder: Box<dyn Decoder> = if opus {
            Box::new(OpusStream::try_new(&track.codec_params, &options).map_err(|e| e.to_string())?)
        } else {
            symphonia::default::get_codecs()
                .make(&track.codec_params, &options)
                .map_err(|e| e.to_string())?
        };
        Ok(Track {
            video_id: video_id.to_owned(),
            generation,
            format,
            decoder,
            id,
            time_base,
            buffer: None,
            trim_ms: None,
            finished: false,
            gain,
            saved: false,
            damage: 0,
            heard_ms: 0,
            state,
        })
    }

    fn next_chunk(&mut self, epoch: u64) -> Result<Option<Chunk>, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                Err(DecodeError::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return if self.cut_short() { Err(DAMAGED.to_owned()) } else { Ok(None) };
                }
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id() != self.id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(decoded) => decoded,
                Err(DecodeError::DecodeError(_)) => {
                    self.damage += 1;
                    if self.saved && self.damage >= MOST_DAMAGE {
                        return Err(DAMAGED.to_owned());
                    }
                    continue;
                }
                Err(e) => return Err(e.to_string()),
            };
            let spec = *decoded.spec();
            let channels = spec.channels.count();
            let buffer = match &mut self.buffer {
                Some(buffer) if buffer.capacity() >= decoded.frames() * channels => buffer,
                slot => slot.insert(SampleBuffer::new(decoded.frames() as u64, spec)),
            };
            buffer.copy_interleaved_ref(decoded);
            let time = self.time_base.map(|base| base.calc_time(packet.ts()));
            let mut start_ms = time.map_or(0, |t| t.seconds * 1000 + (t.frac * 1000.0) as u64);
            let samples = buffer.samples();
            let kept_end = samples.len().saturating_sub(packet.trim_end() as usize * channels);
            let samples = &samples[(packet.trim_start() as usize * channels).min(kept_end)..kept_end];
            let mut from = 0;
            if let Some(target) = self.trim_ms {
                let end_ms = start_ms + (samples.len() / channels) as u64 * 1000 / spec.rate as u64;
                if end_ms <= target {
                    continue;
                }
                self.trim_ms = None;
                if start_ms < target {
                    from = ((target - start_ms) * spec.rate as u64 / 1000) as usize * channels;
                    start_ms = target;
                }
            }
            if from >= samples.len() {
                continue;
            }
            self.state.playable.store(true, Relaxed);
            self.heard_ms = start_ms + ((samples.len() - from) / channels) as u64 * 1000 / spec.rate as u64;
            return Ok(Some(Chunk {
                samples: samples[from..].to_vec(),
                start_ms,
                epoch,
                rate: spec.rate,
                channels: spec.channels.count() as u16,
                gain: self.gain,
                end: false,
            }));
        }
    }

    fn cut_short(&self) -> bool {
        self.saved && self.heard_ms + MOST_MISSING_MS < self.state.duration_ms.load(Relaxed)
    }

    fn seek(&mut self, ms: u64) -> Result<(), String> {
        self.heard_ms = ms;
        let from = ms.saturating_sub(PRE_ROLL_MS);
        let time = Time::new(from / 1000, (from % 1000) as f64 / 1000.0);
        self.format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.id),
                },
            )
            .map_err(|error| error.to_string())?;
        self.decoder.reset();
        self.trim_ms = self.time_base.map(|_| ms);
        self.finished = false;
        Ok(())
    }
}

fn cached(urls: &Urls, video_id: &str) -> bool {
    urls.streams
        .lock()
        .unwrap()
        .get(video_id)
        .is_some_and(|(at, _)| at.elapsed() < URL_LIFETIME)
}

fn resolve_if(yt: &ytm::Client, urls: &Urls, video_id: &str, current: &impl Fn() -> bool) -> Result<Option<ytm::Stream>, ytm::StreamError> {
    if !current() {
        return Ok(None);
    }
    if let Some((at, stream)) = urls.streams.lock().unwrap().get(video_id)
        && at.elapsed() < URL_LIFETIME
    {
        return Ok(Some(stream.clone()));
    }
    let Some(stream) = yt.stream_if_current(video_id, current)? else {
        return Ok(None);
    };
    if !current() {
        return Ok(None);
    }
    let mut urls = urls.streams.lock().unwrap();
    if !current() {
        return Ok(None);
    }
    if urls.len() >= URL_CACHE_ENTRIES {
        urls.clear();
    }
    urls.insert(video_id.to_owned(), (Instant::now(), stream.clone()));
    Ok(Some(stream))
}

trait Streams: Send + Sync {
    fn open(&self, video_id: &str, generation: u64, gate: &Gate) -> Result<Option<Track>, ytm::StreamError>;
    fn cached(&self, video_id: &str) -> bool;
    fn warm(&self, video_id: &str, current: &dyn Fn() -> bool);
    fn forget(&self, video_id: &str);
    fn forget_all(&self) {}
    fn discard_saved(&self, _: &str) {}
}

struct YouTube {
    yt: Arc<ytm::Client>,
    urls: Urls,
}

impl Streams for YouTube {
    fn open(&self, video_id: &str, generation: u64, gate: &Gate) -> Result<Option<Track>, ytm::StreamError> {
        Track::open_if(&self.yt, &self.urls, video_id, generation, gate)
            .or_else(|message| {
                if message.unavailable {
                    return Err(message);
                }
                self.forget(video_id);
                if gate() && self.yt.refresh_clients() {
                    Track::open_if(&self.yt, &self.urls, video_id, generation, gate)
                } else {
                    Err(message)
                }
            })
            .or_else(|error| {
                let smaller = Track::replay(&self.urls, video_id, 0, generation, &|| StreamState::new(gate.clone()));
                smaller.map(Some).ok_or(error)
            })
    }

    fn cached(&self, video_id: &str) -> bool {
        let wanted = ytm::least_quality(plugins::saving());
        let saved = self.urls.songs.as_ref().is_some_and(|songs| songs.has(video_id, wanted));
        saved || cached(&self.urls, video_id)
    }

    fn warm(&self, video_id: &str, current: &dyn Fn() -> bool) {
        let _ = resolve_if(&self.yt, &self.urls, video_id, &|| current());
    }

    fn forget(&self, video_id: &str) {
        self.urls.streams.lock().unwrap().remove(video_id);
    }

    fn discard_saved(&self, video_id: &str) {
        if let Some(songs) = &self.urls.songs {
            songs.remove(video_id);
        }
    }

    fn forget_all(&self) {
        self.urls.streams.lock().unwrap().clear();
    }
}

fn prepare_loop(jobs: Receiver<Job>, shared: Arc<Shared>, streams: Arc<dyn Streams>) {
    while let Ok(mut job) = jobs.recv() {
        while let Ok(newer) = jobs.try_recv() {
            job = newer;
        }
        let gate = job.ticket.gate(&shared);
        if !gate() {
            continue;
        }
        let ready = streams
            .open(&job.video_id, 0, &gate)
            .ok()
            .flatten()
            .and_then(|track| Prepared::decode(track, &gate, u64::from(shared.dj_ms.load(Relaxed))));
        let unwanted = shared.transition.lock().unwrap().publish(job.token, ready);
        drop(unwanted);
    }
}

#[cfg(feature = "capture")]
#[derive(Default)]
struct Meter {
    generation: u64,
    silence: u64,
    quiet_end: u64,
    quiet_start: Option<u64>,
    promoted: bool,
}

#[cfg(feature = "capture")]
impl Meter {
    const QUIET: f32 = 1.0 / 10_000.0;

    fn heard(&mut self, generation: u64, chunk: &Chunk) {
        let quiet = |sample: &&f32| sample.abs() < Self::QUIET;
        let ms = |samples: u64| samples as f64 * 1000.0 / (chunk.rate.max(1) as u64 * chunk.channels.max(1) as u64) as f64;
        if self.generation != 0 && self.generation != generation {
            eprintln!(
                "handoff: inserted_silent_samples={} ({:.1} ms) prepared={} quiet_end_of_first={:.1} ms rate={}",
                self.silence,
                ms(self.silence),
                if self.promoted { "yes" } else { "no" },
                ms(self.quiet_end),
                chunk.rate,
            );
            (self.quiet_start, self.quiet_end) = (Some(0), 0);
        }
        if let Some(before) = self.quiet_start {
            let leading = chunk.samples.iter().take_while(quiet).count();
            let total = before + leading as u64;
            self.quiet_start = Some(total);
            if leading < chunk.samples.len() {
                eprintln!("handoff: quiet_start_of_second={:.1} ms", ms(total));
                self.quiet_start = None;
            }
        }
        let trailing = chunk.samples.iter().rev().take_while(quiet).count();
        self.quiet_end = trailing as u64 + if trailing == chunk.samples.len() { self.quiet_end } else { 0 };
        (self.generation, self.silence, self.promoted) = (generation, 0, false);
    }
}

#[derive(Default)]
struct Seam {
    last: Vec<f32>,
    gap: Vec<f32>,
    fresh: usize,
    side: usize,
    calm: f32,
}

impl Seam {
    fn open(&mut self, channels: u16, rate: u32) {
        let channels = channels.max(1) as usize;
        self.last.resize(channels, 0.0);
        self.gap.resize(channels, 0.0);
        self.gap.fill(0.0);
        (self.fresh, self.side) = (channels, 0);
        self.calm = (-1000.0 / (SEAM_MS * rate.max(1) as f32)).exp();
    }

    fn close(&mut self, sound: f32) -> f32 {
        if self.last.is_empty() {
            self.last.push(0.0);
        }
        let side = self.side % self.last.len();
        self.side = side + 1;
        if self.fresh > 0 {
            self.fresh -= 1;
            let gap = self.last[side] - sound;
            self.gap[side] = if gap.abs() <= WIDEST_SEAM { gap } else { 0.0 };
        }
        let Some(gap) = self.gap.get_mut(side).filter(|gap| **gap != 0.0) else {
            self.last[side] = sound;
            return sound;
        };
        let smooth = sound + *gap;
        *gap *= self.calm;
        if gap.abs() < SEAM_CLOSED {
            *gap = 0.0;
        }
        self.last[side] = smooth;
        smooth
    }
}

struct PcmSource {
    chunks: Chunks,
    ahead: VecDeque<Chunk>,
    #[cfg(feature = "capture")]
    meter: Meter,
    samples: Vec<f32>,
    at: usize,
    rate: u32,
    channels: u16,
    starved: Option<Instant>,
    track_gain: f32,
    epoch: u64,
    silent: bool,
    level: f32,
    target: f32,
    step: f32,
    blend: Option<Blend>,
    shared: Arc<Shared>,
    wake: Wake,
    #[cfg(test)]
    before_end: Option<Hook>,
    turn: u32,
    chunk_ms: f64,
    seam: Seam,
    joined: bool,
}

impl PcmSource {
    fn new(chunks: Chunks, shared: Arc<Shared>, wake: Wake) -> Self {
        let carried = shared.carry.lock().unwrap().take();
        let mut source = Self {
            chunks,
            ahead: VecDeque::new(),
            #[cfg(feature = "capture")]
            meter: Meter::default(),
            samples: vec![0.0; SILENCE_SAMPLES],
            at: 0,
            rate: 44_100,
            channels: 2,
            starved: None,
            track_gain: 1.0,
            epoch: 0,
            silent: true,
            level: 1.0,
            target: 1.0,
            step: 0.0,
            blend: None,
            turn: 0,
            chunk_ms: 0.0,
            seam: Seam::default(),
            joined: false,
            shared,
            wake,
            #[cfg(test)]
            before_end: None,
        };
        if let Some(carry) = carried {
            let epoch = source.shared.epoch.load(Relaxed);
            source.ahead = carry.ahead;
            source.ahead.retain(|chunk| chunk.epoch == epoch);
            if carry.epoch == epoch && !carry.samples.is_empty() {
                source.samples = carry.samples;
                source.rate = carry.rate;
                source.channels = carry.channels;
                source.track_gain = carry.gain;
                source.epoch = carry.epoch;
                source.chunk_ms = carry.ms;
                source.silent = false;
                source.level = 0.0;
                source.aim();
            }
        }
        source
    }

    fn pull(&mut self) -> Option<Chunk> {
        let chunks = self.chunks.try_lock().ok()?;
        while let Ok(chunk) = chunks.try_recv() {
            self.shared.chunk_taken();
            if chunk.epoch == self.shared.epoch.load(Relaxed) && (chunk.end || !chunk.samples.is_empty()) {
                return Some(chunk);
            }
        }
        None
    }

    fn promote(&mut self) -> bool {
        if self.shared.fading_out.load(Relaxed) {
            return false;
        }
        let Ok(mut transition) = self.shared.transition.try_lock() else {
            return false;
        };
        if self.tail_waiting() && !transition.opening_loaded() {
            return false;
        }
        let Some(prefix) = transition.commit(&self.shared) else {
            return false;
        };
        drop(transition);
        self.shared.ring_decoder();
        self.joined = true;
        self.ahead = prefix;
        self.blend = self.take_tail(self.epoch).and_then(|tail| {
            let even = self.shared.even_volume.load(Relaxed);
            let (epoch, revision) = (self.shared.epoch.load(Relaxed), self.shared.revision.load(Relaxed));
            Blend::new(tail, even, epoch, revision)
        });
        #[cfg(feature = "capture")]
        {
            self.meter.promoted = true;
        }
        self.shared.ring_waiting();
        (self.wake)();
        true
    }

    fn tail_waiting(&self) -> bool {
        let tail = self.shared.tail.lock().unwrap();
        tail.as_ref().is_some_and(|tail| tail.epoch == self.epoch)
    }

    fn take_tail(&self, epoch: u64) -> Option<Tail> {
        self.shared.tail.lock().unwrap().take().filter(|tail| tail.epoch == epoch)
    }

    fn look_ahead(&mut self) {
        if self.ahead.is_empty()
            && let Some(chunk) = self.pull()
            && !(chunk.end && self.promote())
        {
            self.ahead.push_back(chunk);
        }
    }

    fn upcoming_format(&self) -> Option<&Chunk> {
        let epoch = self.shared.epoch.load(Relaxed);
        self.ahead
            .front()
            .filter(|chunk| self.at >= self.samples.len() && !chunk.end && chunk.epoch == epoch)
    }

    fn aim(&mut self) {
        let fading = self.shared.fading_out.load(Relaxed);
        let gain = if self.shared.even_volume.load(Relaxed) {
            self.track_gain
        } else {
            1.0
        };
        self.target = if fading { 0.0 } else { gain };
        let ramp_ms = if fading {
            self.shared.fade_ms.load(Relaxed).max(RAMP_MS)
        } else {
            RAMP_MS
        };
        let ramp_samples = (self.rate as u64 * self.channels as u64 * ramp_ms as u64 / 1000).max(1);
        self.step = 1.0 / ramp_samples as f32;
    }

    fn mark(&self) {
        if self.silent {
            self.shared.beat.mark(self.epoch, self.chunk_ms, false);
        } else {
            let into = (self.at / self.channels.max(1) as usize) as f64 * 1000.0 / f64::from(self.rate.max(1));
            self.shared.beat.mark(self.epoch, self.chunk_ms + into, true);
        }
    }

    fn refill(&mut self) {
        let (was_silent, was_in) = (self.silent, self.epoch);
        self.refill_samples();
        self.silent = self.starved.is_some();
        let joined = std::mem::take(&mut self.joined) && !self.silent;
        let cut_off = !was_silent && self.shared.epoch.load(Relaxed) != was_in;
        let lands_inside = !self.silent && self.chunk_ms > 0.0 && (was_silent || was_in != self.epoch);
        if !joined && (cut_off || lands_inside) {
            self.seam.open(self.channels, self.rate);
        }
        self.aim();
        if was_silent && !self.silent && !self.shared.fading_out.load(Relaxed) {
            self.level = self.target;
        }
    }

    fn refill_samples(&mut self) {
        self.at = 0;
        let epoch = self.shared.epoch.load(Relaxed);
        self.blend.take_if(|blend| blend.into_epoch != epoch);
        while let Some(chunk) = self.ahead.pop_front().or_else(|| self.pull()) {
            if chunk.epoch != self.shared.epoch.load(Relaxed) {
                continue;
            }
            if chunk.end {
                if self.promote() {
                    continue;
                }
                if let Some(tail) = self.take_tail(chunk.epoch) {
                    self.ahead.extend(tail.chunks);
                    self.ahead.push_back(chunk);
                    continue;
                }
                self.starved = None;
                self.shared.buffering.store(false, Relaxed);
                #[cfg(test)]
                if let Some(hook) = self.before_end.take() {
                    hook();
                }
                self.shared.publish_end(chunk.epoch);
                (self.wake)();
                break;
            }
            self.starved = None;
            self.shared.buffering.store(false, Relaxed);
            self.shared.position_ms.store(chunk.start_ms, Relaxed);
            self.chunk_ms = chunk.start_ms as f64;
            self.shared.beat.mark(chunk.epoch, self.chunk_ms, true);
            #[cfg(feature = "capture")]
            if let Some(pressed) = self.shared.play_pressed.lock().unwrap().take() {
                crate::phase(&format!(
                    "play to first sample took {:.0} ms",
                    pressed.elapsed().as_secs_f32() * 1000.0
                ));
            }
            #[cfg(feature = "capture")]
            self.meter.heard(self.shared.generation.load(Relaxed), &chunk);
            self.epoch = chunk.epoch;
            self.rate = chunk.rate;
            self.channels = chunk.channels;
            self.track_gain = chunk.gain;
            self.samples = chunk.samples;
            return;
        }
        if self.starved.is_none() {
            self.chunk_ms += self.samples.len() as f64 * 1000.0 / f64::from(self.rate.max(1) * u32::from(self.channels.max(1)));
        }
        self.shared.beat.mark(self.epoch, self.chunk_ms, false);
        self.samples.clear();
        self.samples.resize(SILENCE_SAMPLES, 0.0);
        #[cfg(feature = "capture")]
        {
            self.meter.silence += SILENCE_SAMPLES as u64;
        }
        let since = *self.starved.get_or_insert_with(Instant::now);
        if since.elapsed() >= STALL_AFTER && !self.shared.paused.load(Relaxed) && !self.shared.buffering.swap(true, Relaxed) {
            (self.wake)();
        }
    }
}

impl Drop for PcmSource {
    fn drop(&mut self) {
        let samples = if !self.silent && self.at < self.samples.len() {
            self.samples.split_off(self.at)
        } else {
            Vec::new()
        };
        if !samples.is_empty() || !self.ahead.is_empty() {
            let played = (self.at / self.channels.max(1) as usize) as f64 * 1000.0 / f64::from(self.rate.max(1));
            *self.shared.carry.lock().unwrap() = Some(Carry {
                ms: self.chunk_ms + played,
                samples,
                rate: self.rate,
                channels: self.channels,
                gain: self.track_gain,
                epoch: self.epoch,
                ahead: std::mem::take(&mut self.ahead),
            });
        }
    }
}

impl Iterator for PcmSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.samples.len() {
            self.refill();
            self.turn = beat::turn();
        }
        if self.turn != beat::turn() {
            self.turn = beat::turn();
            self.mark();
        }
        let sample = self.samples[self.at];
        self.at += 1;
        if self.level != self.target {
            self.level = if self.level < self.target {
                (self.level + self.step).min(self.target)
            } else {
                (self.level - self.step).max(self.target)
            };
        }
        let mut heard = sample * self.level;
        if let Some(blend) = &mut self.blend {
            let channels = self.channels.max(1) as usize;
            let fading = if self.target == 0.0 { self.level.min(1.0) } else { 1.0 };
            match blend.mix(heard / fading.max(1e-3), (self.at - 1) % channels, channels, self.rate) {
                Some(mixed) => heard = mixed * fading,
                None => self.blend = None,
            }
        }
        heard = self.seam.close(heard);
        if self.at >= self.samples.len() {
            self.look_ahead();
        }
        Some(heard)
    }
}

impl rodio::Source for PcmSource {
    fn current_span_len(&self) -> Option<usize> {
        Some(match self.samples.len().saturating_sub(self.at) {
            0 => self.upcoming_format().map_or(self.samples.len(), |chunk| chunk.samples.len()),
            left => left,
        })
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.upcoming_format().map_or(self.channels, |chunk| chunk.channels)
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.upcoming_format().map_or(self.rate, |chunk| chunk.rate)
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

fn spawn_open(
    video_id: String,
    generation: u64,
    retry: u32,
    load: Option<Arc<FirstLoad>>,
    shared: &Arc<Shared>,
    replies: &Sender<Cmd>,
    streams: &Arc<dyn Streams>,
) {
    let (replies, shared, streams) = (replies.clone(), shared.clone(), streams.clone());
    std::thread::spawn(move || {
        let gate: Gate = {
            let shared = shared.clone();
            Arc::new(move || shared.generation.load(Relaxed) == generation && !load.as_ref().is_some_and(|load| load.expired()))
        };
        let mut attempt = retry;
        let opened = loop {
            if !gate() {
                return;
            }
            if let Some(delay) = retry_delay(attempt) {
                std::thread::sleep(delay);
                if !gate() {
                    return;
                }
            }
            let opened = streams.open(&video_id, generation, &gate);
            attempt += 1;
            if opened.is_ok() || opened.as_ref().is_err_and(|error| error.unavailable) || retry_delay(attempt).is_none() {
                break opened;
            }
        };
        if !gate() {
            return;
        }
        let reply = match opened {
            Ok(Some(track)) => Cmd::Opened(track),
            Ok(None) => return,
            Err(message) => {
                streams.forget(&video_id);
                Cmd::Failed { generation, message }
            }
        };
        let _ = replies.send(reply);
        shared.ring_decoder();
    });
}

fn next_command(commands: &Receiver<Cmd>, refill: Option<&Shared>, longest: Option<Duration>) -> Result<Option<Cmd>, ()> {
    let waiting = || match commands.try_recv() {
        Ok(command) => Ok(Some(command)),
        Err(TryRecvError::Empty) => Ok(None),
        Err(TryRecvError::Disconnected) => Err(()),
    };
    if let Some(command) = waiting()? {
        return Ok(Some(command));
    }
    if let Some(shared) = refill {
        shared.decoder_resting.store(true, SeqCst);
        if shared.wants_more() {
            shared.decoder_resting.store(false, SeqCst);
            return Ok(None);
        }
    }
    #[cfg(test)]
    if let Some(shared) = refill {
        shared.rests.fetch_add(1, SeqCst);
    }
    match longest {
        Some(longest) => std::thread::park_timeout(longest),
        None => std::thread::park(),
    }
    if let Some(shared) = refill {
        shared.decoder_resting.store(false, SeqCst);
    }
    waiting()
}

struct FailedSeek {
    video_id: String,
    generation: u64,
    ms: u64,
    message: String,
}

fn decode_loop(
    commands: Receiver<Cmd>,
    replies: Sender<Cmd>,
    pcm: SyncSender<Chunk>,
    jobs: Sender<Job>,
    shared: Arc<Shared>,
    streams: Arc<dyn Streams>,
    wake: Wake,
) {
    let _ = shared.decoder.set(std::thread::current());
    let mut paused_wait = PAUSED_POLL;
    let mut track: Option<Track> = None;
    let mut pending: Option<Chunk> = None;
    let mut resume: Option<u64> = None;
    let mut epoch = 0;
    let mut recovery = Recovery::new();
    let mut near_end = false;
    let mut asked = None;
    let mut awaiting_handoff = false;
    let mut loading: Option<Arc<FirstLoad>> = None;
    let mut tail = Tail::default();
    let mut listening: Option<Listening> = None;
    let mut outbox: VecDeque<Chunk> = VecDeque::new();
    loop {
        if near_end && let Some(playing) = &track {
            let now = (epoch, shared.revision.load(Relaxed));
            if asked != Some(now) {
                asked = Some(now);
                let requested = shared.transition.lock().unwrap().request(&shared, playing.generation, epoch);
                if let Some((job, stale)) = requested {
                    awaiting_handoff = true;
                    drop(stale);
                    let _ = jobs.send(job);
                }
            }
        }
        if pending.is_none() && !outbox.is_empty() {
            outbox.retain(|chunk| chunk.epoch == epoch);
            pending = outbox.pop_front();
        }
        if let Some(chunk) = pending.take() {
            #[cfg(test)]
            let ending = chunk.end.then_some(chunk.epoch);
            shared.queued.fetch_add(1, SeqCst);
            match pcm.try_send(chunk) {
                Ok(()) =>
                {
                    #[cfg(test)]
                    if let Some(epoch) = ending {
                        shared.queued_end.store(epoch, Relaxed);
                    }
                }
                Err(TrySendError::Full(chunk)) => {
                    shared.queued.fetch_sub(1, SeqCst);
                    pending = Some(chunk);
                }
                Err(TrySendError::Disconnected(_)) => return,
            }
        }
        if pending.is_none() && !outbox.is_empty() {
            continue;
        }
        let mut filling = false;
        if let Some(playing) = &track {
            filling = playing.state.filling.load(Acquire);
            let buffered = playing.state.buffered.load(Relaxed);
            if shared.buffered.swap(buffered, Relaxed) != buffered || !shared.paused.load(Relaxed) {
                paused_wait = PAUSED_POLL;
            }
        }
        let decoding = track.as_ref().is_some_and(|t| !t.finished);
        let may_be_promoted = awaiting_handoff && track.as_ref().is_some_and(|t| t.finished);
        let command = if let Some(load) = &loading
            && load.expired()
        {
            if shared.generation.load(Relaxed) == load.generation {
                streams.forget(&load.video_id);
            }
            let generation = load.generation;
            (track, resume, loading) = (None, None, None);
            Some(Cmd::Failed {
                generation,
                message: "Loading this song timed out".to_owned().into(),
            })
        } else if pending.is_some() || may_be_promoted {
            let longest = match (shared.paused.load(Relaxed), filling) {
                (true, true) => Some(paused_wait),
                (true, false) => None,
                (false, _) => Some(MISSED_BELL),
            };
            if longest == Some(paused_wait) {
                paused_wait = (paused_wait * 2).min(PAUSED_POLL_LONGEST);
            }
            let refill = pending.is_some().then_some(&*shared);
            match next_command(&commands, refill, longest) {
                Ok(command) => command,
                Err(()) => return,
            }
        } else if decoding {
            match commands.try_recv() {
                Ok(command) => Some(command),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        } else if let Some(load) = &loading {
            match commands.recv_timeout(load.deadline.saturating_duration_since(Instant::now())) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        };
        let current = |generation: u64| shared.generation.load(Relaxed) == generation && !shared.failed.load(Relaxed);
        if shared.handed_off.swap(false, Acquire) {
            let handoff = shared.transition.lock().unwrap().handoff.take();
            if let Some(Handoff {
                track: mut promoted,
                drained,
                epoch: started,
            }) = handoff.filter(|handoff| current(handoff.track.generation))
            {
                recovery.reset();
                promoted.finished = drained;
                pending = drained.then(|| Chunk::end_of_track(started));
                (track, resume, epoch, near_end, awaiting_handoff) = (Some(promoted), None, started, drained, false);
            }
        }
        let mut failed_seek = None;
        match command {
            Some(Cmd::Load { load, epoch: started }) if current(load.generation) => {
                recovery.reset();
                (track, pending, resume, epoch, near_end, awaiting_handoff) = (None, None, None, started, false, false);
                spawn_open(
                    load.video_id.clone(),
                    load.generation,
                    0,
                    Some(load.clone()),
                    &shared,
                    &replies,
                    &streams,
                );
                loading = Some(load);
            }
            Some(Cmd::Reopen {
                video_id,
                generation,
                retry,
            }) if current(generation) => {
                (track, pending, near_end, awaiting_handoff) = (None, None, false, false);
                spawn_open(video_id, generation, retry, loading.clone(), &shared, &replies, &streams);
            }
            Some(Cmd::Opened(mut opened)) if current(opened.generation) => {
                if let Some(ms) = resume.take()
                    && let Err(message) = opened.seek(ms)
                {
                    failed_seek = Some(FailedSeek {
                        video_id: opened.video_id.clone(),
                        generation: opened.generation,
                        ms,
                        message,
                    });
                } else {
                    let published = shared.if_current(opened.generation, |_| {
                        shared.duration_ms.store(opened.state.duration_ms.load(Relaxed), Relaxed);
                        if loading.is_none() {
                            shared.loading.store(false, Relaxed);
                        }
                    });
                    track = Some(opened);
                    if published.is_some() {
                        wake();
                    }
                }
            }
            Some(Cmd::Failed { generation, message }) if current(generation) => {
                loading = None;
                let published = shared.if_current(generation, |_| {
                    shared.failed.store(true, Relaxed);
                    *shared.error.lock().unwrap() = Some(message);
                    shared.loading.store(false, Relaxed);
                });
                if published.is_some() {
                    wake();
                }
            }
            Some(Cmd::Seek { ms, epoch: flushed }) => {
                (pending, epoch, near_end) = (None, flushed, false);
                match &mut track {
                    Some(track) => {
                        if let Err(message) = track.seek(ms) {
                            failed_seek = Some(FailedSeek {
                                video_id: track.video_id.clone(),
                                generation: track.generation,
                                ms,
                                message,
                            });
                        }
                    }
                    None => resume = Some(ms),
                }
            }
            _ => {}
        }
        if loading.as_ref().is_some_and(|load| load.expired()) {
            continue;
        }
        if let Some(failure) = failed_seek {
            (track, pending, near_end, awaiting_handoff) = (None, None, false, false);
            let published = shared.if_current(failure.generation, |transition| {
                let stale = transition.discard();
                if recovery.begin(failure.ms) {
                    resume = Some(failure.ms);
                    shared.loading.store(true, Relaxed);
                    let _ = replies.send(Cmd::Reopen {
                        video_id: failure.video_id,
                        generation: failure.generation,
                        retry: 0,
                    });
                } else {
                    loading = None;
                    shared.failed.store(true, Relaxed);
                    *shared.error.lock().unwrap() = Some(format!("Could not jump to that position: {}", failure.message).into());
                    shared.loading.store(false, Relaxed);
                }
                stale
            });
            if published.is_some() {
                wake();
            }
            continue;
        }
        if pending.is_some() {
            continue;
        }
        let Some(playing) = track.as_mut().filter(|t| !t.finished) else {
            continue;
        };
        let decoded = playing.next_chunk(epoch);
        if loading.as_ref().is_some_and(|load| load.expired()) {
            continue;
        }
        match decoded {
            Ok(Some(chunk)) => {
                if let Some(load) = loading.take() {
                    load.ready.store(true, Relaxed);
                    if shared
                        .if_current(load.generation, |_| shared.loading.store(false, Relaxed))
                        .is_some()
                    {
                        wake();
                    }
                }
                recovery.played(chunk.start_ms);
                let dj_ms = u64::from(shared.dj_ms.load(Relaxed));
                let dj = dj_ms > 0;
                let duration = playing.state.duration_ms.load(Relaxed);
                let fade = if dj {
                    mix::tail_ms(dj_ms)
                } else {
                    shared.crossfade_ms.load(Relaxed) as u64
                };
                let left = duration.saturating_sub(chunk.start_ms);
                near_end = left <= PREPARE_AHEAD_MS + fade;
                if tail.epoch != epoch {
                    tail.chunks.clear();
                    tail.epoch = epoch;
                }
                let blending = fade > 0
                    && left <= fade
                    && duration >= least_length(fade, dj)
                    && playing.state.buffered.load(Relaxed) >= FULLY_BUFFERED
                    && shared.transition.lock().unwrap().plan.is_some();
                if !dj || left > mix::LISTEN_MS || listening.as_ref().is_some_and(|heard| heard.epoch != epoch) {
                    listening = None;
                }
                if dj && left <= mix::LISTEN_MS && duration >= least_length(fade, dj) {
                    let heard = listening.get_or_insert_with(|| Listening {
                        epoch,
                        ear: Ear::new(chunk.rate),
                        tail_from: 0.0,
                    });
                    if tail.chunks.is_empty() {
                        heard.tail_from = heard.ear.seconds();
                    }
                    if chunk.rate == heard.ear.rate() {
                        heard.ear.hear(&chunk.samples, chunk.channels as usize);
                    }
                }
                if blending || !tail.chunks.is_empty() {
                    tail.chunks.push_back(chunk);
                } else {
                    pending = Some(chunk);
                }
            }
            Ok(None) => {
                if let Some(load) = loading.take() {
                    let _ = replies.send(Cmd::Failed {
                        generation: load.generation,
                        message: "Could not load this song".to_owned().into(),
                    });
                    track = None;
                    continue;
                }
                playing.finished = true;
                near_end = true;
                if tail.epoch == epoch && !tail.chunks.is_empty() {
                    let mut ending = Tail {
                        epoch,
                        chunks: std::mem::take(&mut tail.chunks),
                        meeting: None,
                    };
                    if let Some(heard) = listening.take().filter(|heard| heard.epoch == epoch) {
                        let wish = f64::from(shared.dj_ms.load(Relaxed).max(1000)) / 1000.0;
                        let transition = shared.transition.lock().unwrap();
                        let token = transition.token(&shared, playing.generation, epoch);
                        let arriving = token.and_then(|token| transition.arriving(token));
                        let revision = shared.revision.load(Relaxed);
                        drop(transition);
                        (outbox, ending) = heard.arrange(ending, arriving.as_deref(), revision, wish);
                    }
                    *shared.tail.lock().unwrap() = Some(ending);
                }
                outbox.push_back(Chunk::end_of_track(epoch));
            }
            Err(message) => {
                (near_end, awaiting_handoff) = (false, false);
                let published = shared.if_current(playing.generation, |transition| {
                    let stale = transition.discard();
                    if playing.saved {
                        streams.discard_saved(&playing.video_id);
                    } else {
                        streams.forget(&playing.video_id);
                    }
                    let resume_ms = shared.position_ms.load(Relaxed);
                    if recovery.begin(resume_ms) {
                        epoch = bump_epoch(&shared.epoch, epoch);
                        resume = Some(resume_ms);
                        shared.loading.store(true, Relaxed);
                        let _ = replies.send(Cmd::Reopen {
                            video_id: playing.video_id.clone(),
                            generation: playing.generation,
                            retry: 1,
                        });
                    } else {
                        loading = None;
                        shared.loading.store(false, Relaxed);
                        shared.failed.store(true, Relaxed);
                        *shared.error.lock().unwrap() = Some(message.into());
                    }
                    stale
                });
                if published.is_some() {
                    wake();
                }
                track = None;
            }
        }
    }
}

fn default_device() -> Option<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    rodio::cpal::default_host().default_output_device()?.name().ok()
}

enum Order {
    Play,
    Pause,
    Lost(u64),
    Quit,
}

enum Event {
    Opened(rodio::mixer::Mixer),
    Closed,
    Failed,
}

type Guard = Box<dyn std::any::Any>;

trait Backend: Send + 'static {
    fn open(&mut self, lost: Arc<dyn Fn() + Send + Sync>) -> Option<(rodio::mixer::Mixer, Guard)>;
    fn default_device(&mut self) -> Option<String>;
}

struct SystemOutput;

static DEVICE: Mutex<Option<String>> = Mutex::new(None);

pub fn device_name() -> Option<String> {
    DEVICE.lock().unwrap().clone()
}

fn note_device() {
    let name = default_device();
    *DEVICE.lock().unwrap() = name;
}

fn timed_output(notice_loss: impl FnMut(rodio::cpal::StreamError) + Send + 'static) -> Option<(rodio::mixer::Mixer, Guard)> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let device = rodio::cpal::default_host().default_output_device()?;
    let usual = device.default_output_config().ok()?;
    if usual.sample_format() != rodio::cpal::SampleFormat::F32 {
        return None;
    }
    let (channels, rate) = (usual.channels(), usual.sample_rate().0);
    let (mixer, mut sound) = rodio::mixer::mixer(channels, rate);
    let play = move |data: &mut [f32], about: &rodio::cpal::OutputCallbackInfo| {
        let times = about.timestamp();
        let wait = times.playback.duration_since(&times.callback);
        beat::fill(data, usize::from(channels), rate, wait, || sound.next().unwrap_or(0.0));
    };
    let stream = device.build_output_stream(&usual.config(), play, notice_loss, None).ok()?;
    stream.play().ok()?;
    Some((mixer, Box::new(stream)))
}

impl Backend for SystemOutput {
    fn open(&mut self, lost: Arc<dyn Fn() + Send + Sync>) -> Option<(rodio::mixer::Mixer, Guard)> {
        let notice_loss = move |error| {
            if matches!(error, rodio::cpal::StreamError::DeviceNotAvailable) {
                lost();
            }
        };
        note_device();
        if let Some(timed) = timed_output(notice_loss.clone()) {
            return Some(timed);
        }
        let stream = rodio::OutputStreamBuilder::from_default_device()
            .and_then(|device| device.with_error_callback(notice_loss).open_stream_or_fallback())
            .or_else(|_| rodio::OutputStreamBuilder::open_default_stream());
        stream.ok().map(|mut stream| {
            stream.log_on_drop(false);
            (stream.mixer().clone(), Box::new(stream) as Guard)
        })
    }

    fn default_device(&mut self) -> Option<String> {
        default_device()
    }
}

#[derive(Clone, Copy)]
struct Timing {
    release_after: Duration,
    poll: Duration,
}

const SYSTEM_TIMING: Timing = Timing {
    release_after: RELEASE_AFTER,
    poll: DEVICE_POLL,
};

struct Output {
    orders: Sender<Order>,
    events: Receiver<Event>,
}

impl Output {
    fn start(backend: impl Backend, timing: Timing, wake: Wake) -> Self {
        let (orders, inbox) = mpsc::channel();
        let (outbox, events) = mpsc::channel();
        let loop_back = orders.clone();
        std::thread::spawn(move || host_output(backend, timing, inbox, loop_back, outbox, wake));
        Self { orders, events }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Quit);
    }
}

fn host_output(
    mut backend: impl Backend,
    timing: Timing,
    inbox: Receiver<Order>,
    loop_back: Sender<Order>,
    outbox: Sender<Event>,
    wake: Wake,
) {
    let mut held: Option<Guard> = None;
    let mut generation = 0u64;
    let mut active = false;
    let mut idle_since: Option<Instant> = None;
    let mut device: Option<String> = None;
    let mut probe_at = Instant::now();
    let tell = |event: Event| {
        let _ = outbox.send(event);
        wake();
    };
    loop {
        let received = if held.is_some() {
            let next = idle_since.map_or(probe_at, |since| (since + timing.release_after).min(probe_at));
            inbox.recv_timeout(next.saturating_duration_since(Instant::now()))
        } else {
            inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let mut open_now = false;
        match received {
            Ok(Order::Play) => {
                active = true;
                idle_since = None;
                open_now = held.is_none();
            }
            Ok(Order::Pause) => {
                active = false;
                if held.is_some() && idle_since.is_none() {
                    idle_since = Some(Instant::now());
                }
            }
            Ok(Order::Lost(seen)) if seen == generation && held.is_some() => {
                held = None;
                tell(Event::Closed);
                open_now = active;
            }
            Ok(Order::Lost(_)) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Order::Quit) | Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = Instant::now();
        if held.is_some() {
            if idle_since.is_some_and(|since| now >= since + timing.release_after) {
                held = None;
                idle_since = None;
                tell(Event::Closed);
            } else if now >= probe_at {
                probe_at = now + timing.poll;
                if backend.default_device() != device {
                    held = None;
                    tell(Event::Closed);
                    open_now = active;
                }
            }
        }
        if open_now {
            generation += 1;
            let (seen, sender) = (generation, Mutex::new(loop_back.clone()));
            let lost = Arc::new(move || {
                let _ = sender.lock().unwrap().send(Order::Lost(seen));
            });
            match backend.open(lost) {
                Some((mixer, guard)) => {
                    held = Some(guard);
                    device = backend.default_device();
                    probe_at = Instant::now() + timing.poll;
                    idle_since = (!active).then(Instant::now);
                    tell(Event::Opened(mixer));
                }
                None => tell(Event::Failed),
            }
        }
    }
}

#[derive(Clone)]
pub struct Status(Arc<Shared>);

impl Status {
    pub fn paused(&self) -> bool {
        self.0.paused.load(Relaxed)
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn wait_for_music(&self, longest: Duration) {
        let (rung, bell) = &self.0.music;
        let rung = rung.lock().unwrap();
        let before = *rung;
        drop(bell.wait_timeout_while(rung, longest, |rung| self.paused() && *rung == before));
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn rings(&self) -> u64 {
        *self.0.music.0.lock().unwrap()
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn wait_after(&self, ring: u64, longest: Duration) {
        let (rung, bell) = &self.0.music;
        drop(bell.wait_timeout_while(rung.lock().unwrap(), longest, |rung| *rung == ring));
    }

    #[cfg(test)]
    pub fn of_nothing() -> Self {
        Self(Arc::default())
    }

    #[cfg(all(test, windows))]
    pub fn pause_for_test(&self, paused: bool) {
        self.0.set_paused(paused);
    }

    pub fn stop_waiting(&self) {
        self.0.ring_waiting();
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn heard(&self) -> (u64, f64) {
        let song = self.0.generation.load(Relaxed);
        let ms = self.0.heard_ms();
        match self.0.generation.load(Relaxed) {
            now if now == song => (song, ms),
            now => (now, self.0.heard_ms()),
        }
    }

    pub fn position_ms(&self) -> u64 {
        self.0.position_ms.load(Relaxed)
    }

    pub fn heard_ms(&self) -> u64 {
        self.0.heard_ms().max(0.0) as u64
    }

    pub fn song_number(&self) -> u64 {
        self.0.generation.load(Relaxed)
    }

    pub fn duration_ms(&self) -> u64 {
        self.0.duration_ms.load(Relaxed)
    }

    pub fn buffered(&self) -> f32 {
        self.0.buffered.load(Relaxed) as f32 / 1000.0
    }

    pub fn loading(&self) -> bool {
        self.0.loading.load(Relaxed) || (self.0.buffering.load(Relaxed) && !self.0.paused.load(Relaxed))
    }

    pub fn failed(&self) -> bool {
        self.0.failed.load(Relaxed)
    }
}

pub struct Player {
    commands: Sender<Cmd>,
    shared: Arc<Shared>,
    sink: Option<rodio::Sink>,
    chunks: Chunks,
    wake: Wake,
    volume: f32,
    wanted_paused: AtomicBool,
    output: Option<Output>,
    no_output: bool,
    streams: Arc<dyn Streams>,
    pub effects: Arc<Controls>,
}

impl Player {
    #[cfg(test)]
    pub fn new(yt: Arc<ytm::Client>, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self::saving_into(None, yt, wake)
    }

    pub fn saving_into(songs: Option<Arc<Songs>>, yt: Arc<ytm::Client>, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let urls = Urls { songs, ..Urls::default() };
        let streams = Arc::new(YouTube { yt, urls });
        Self::with_streams(streams, Arc::new(wake))
    }

    fn with_streams(streams: Arc<dyn Streams>, wake: Wake) -> Self {
        let shared = Arc::new(Shared::default());
        shared.paused.store(true, Relaxed);
        shared.even_volume.store(true, Relaxed);
        let (commands, inbox) = mpsc::channel();
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let (jobs, requested) = mpsc::channel();
        let preparer = (shared.clone(), streams.clone());
        std::thread::spawn(move || prepare_loop(requested, preparer.0, preparer.1));
        let worker = (commands.clone(), shared.clone(), streams.clone(), wake.clone());
        std::thread::spawn(move || decode_loop(inbox, worker.0, pcm, jobs, worker.1, worker.2, worker.3));
        let effects: Arc<Controls> = Arc::default();
        let _ = shared.controls.set(effects.clone());
        Self {
            commands,
            shared,
            sink: None,
            chunks: Arc::new(Mutex::new(chunks)),
            wake,
            volume: if cfg!(feature = "capture") { 0.0 } else { 1.0 },
            wanted_paused: AtomicBool::new(true),
            output: None,
            no_output: true,
            streams,
            effects,
        }
    }

    fn order(&self, command: Cmd) {
        let _ = self.commands.send(command);
        self.shared.ring_decoder();
    }

    pub fn status(&self) -> Status {
        Status(self.shared.clone())
    }

    pub fn use_system_output(&mut self) {
        std::thread::spawn(note_device);
        self.attach_output(SystemOutput, SYSTEM_TIMING);
    }

    fn attach_output(&mut self, backend: impl Backend, timing: Timing) {
        self.output = Some(Output::start(backend, timing, self.wake.clone()));
        self.no_output = false;
    }

    pub fn service(&mut self) {
        while let Some(event) = self.output.as_ref().and_then(|output| output.events.try_recv().ok()) {
            match event {
                Event::Opened(mixer) => {
                    self.no_output = false;
                    self.connect(&mixer);
                }
                Event::Closed => self.sink = None,
                Event::Failed => {
                    self.no_output = true;
                    self.sink = None;
                    self.shared.set_paused(true);
                    self.fail(NO_OUTPUT);
                }
            }
        }
    }

    fn connect(&mut self, mixer: &rodio::mixer::Mixer) {
        self.sink = None;
        let sink = rodio::Sink::connect_new(mixer);
        sink.pause();
        sink.set_volume(self.volume * self.volume);
        let source = PcmSource::new(self.chunks.clone(), self.shared.clone(), self.wake.clone());
        sink.append(Effects::new(source, self.effects.clone()));
        let paused = self.wanted_paused.load(Relaxed);
        self.shared.set_paused(paused);
        if !paused {
            sink.play();
        }
        self.sink = Some(sink);
    }

    fn fail(&self, message: &str) {
        *self.shared.error.lock().unwrap() = Some(message.to_owned().into());
        (self.wake)();
    }

    pub fn plan_next(&self, next: Option<(&str, usize)>) {
        let plan = next.map(|(video_id, index)| Plan {
            video_id: video_id.to_owned(),
            index,
        });
        let stale = self.shared.transition.lock().unwrap().replace_plan(&self.shared, plan);
        drop(stale);
        self.order(Cmd::Plan);
    }

    pub fn withdraw_next(&self) -> Option<usize> {
        let mut transition = self.shared.transition.lock().unwrap();
        let stale = transition.replace_plan(&self.shared, None);
        let committed = transition.committed.take();
        drop(transition);
        drop(stale);
        self.shared.ring_decoder();
        committed
    }

    pub fn take_committed(&self) -> Option<usize> {
        self.shared.transition.lock().unwrap().committed.take()
    }

    pub fn load(&self, video_id: &str) {
        self.load_until(video_id, Instant::now() + LOAD_TIMEOUT);
    }

    fn load_until(&self, video_id: &str, deadline: Instant) {
        let mut transition = self.shared.transition.lock().unwrap();
        let stale = transition.replace_plan(&self.shared, None);
        transition.committed = None;
        let generation = self.shared.generation.fetch_add(1, Relaxed) + 1;
        self.shared.position_ms.store(0, Relaxed);
        let epoch = self.shared.epoch.fetch_add(1, Release) + 1;
        self.shared.duration_ms.store(0, Relaxed);
        self.shared.buffered.store(0, Relaxed);
        self.shared.loading.store(true, Relaxed);
        self.shared.failed.store(false, Relaxed);
        self.shared.buffering.store(false, Relaxed);
        self.shared.error.lock().unwrap().take();
        drop(transition);
        drop(stale);
        self.order(Cmd::Load {
            load: Arc::new(FirstLoad {
                video_id: video_id.to_owned(),
                generation,
                deadline,
                ready: AtomicBool::new(false),
            }),
            epoch,
        });
        self.set_paused(false);
        self.shared.ring_waiting();
    }

    pub fn preload(&self, video_id: &str) {
        if self.streams.cached(video_id) {
            return;
        }
        let (streams, video_id, shared) = (self.streams.clone(), video_id.to_owned(), self.shared.clone());
        let generation = shared.generation.load(Relaxed);
        std::thread::spawn(move || streams.warm(&video_id, &|| shared.generation.load(Relaxed) == generation));
    }

    pub fn seek(&self, ms: u64) {
        let mut transition = self.shared.transition.lock().unwrap();
        let stale = transition.discard();
        self.shared.position_ms.store(ms, Relaxed);
        let epoch = self.shared.epoch.fetch_add(1, Release) + 1;
        drop(transition);
        drop(stale);
        self.order(Cmd::Seek { ms, epoch });
        self.shared.ring_waiting();
    }

    pub fn set_paused(&self, paused: bool) {
        self.wanted_paused.store(paused, Relaxed);
        #[cfg(feature = "capture")]
        if !paused && self.shared.paused.load(Relaxed) {
            self.shared.play_pressed.lock().unwrap().get_or_insert_with(Instant::now);
        }
        self.shared.set_paused(paused || self.no_output);
        if let Some(output) = &self.output {
            let _ = output.orders.send(if paused { Order::Pause } else { Order::Play });
        }
        if let Some(sink) = &self.sink {
            if paused { sink.pause() } else { sink.play() }
        }
    }

    pub fn paused(&self) -> bool {
        self.shared.paused.load(Relaxed)
    }

    pub fn wants_pause(&self) -> bool {
        self.wanted_paused.load(Relaxed)
    }

    pub fn set_volume(&mut self, volume: f32) {
        #[cfg(feature = "capture")]
        let volume = {
            let _ = volume;
            0.0
        };
        self.volume = volume;
        if let Some(sink) = &self.sink {
            sink.set_volume(volume * volume);
        }
    }

    pub fn set_even_volume(&self, even: bool) {
        self.shared.even_volume.store(even, Relaxed);
    }

    pub fn set_crossfade(&self, over: Duration) {
        self.shared.crossfade_ms.store(over.as_millis() as u32, Relaxed);
    }

    pub fn set_dj(&self, over: Duration) {
        self.shared.dj_ms.store(over.as_millis() as u32, Relaxed);
    }

    pub fn forget_streams(&self) {
        self.streams.forget_all();
    }

    pub fn fade_out(&self, over: Duration) {
        self.effects.fade_weather(Some(over));
        self.shared.fade_ms.store(over.as_millis() as u32, Relaxed);
        self.shared.fading_out.store(true, Relaxed);
    }

    pub fn restore_level(&self) {
        self.effects.fade_weather(None);
        self.shared.fading_out.store(false, Relaxed);
    }

    pub fn failed(&self) -> bool {
        self.shared.failed.load(Relaxed)
    }

    pub fn loading(&self) -> bool {
        self.shared.loading.load(Relaxed)
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn position_ms(&self) -> u64 {
        self.shared.position_ms.load(Relaxed)
    }

    #[cfg(test)]
    pub fn pretend_to_play(&self) {
        self.shared.set_paused(false);
    }

    #[cfg(test)]
    pub fn fading(&self) -> bool {
        self.shared.fading_out.load(Relaxed)
    }

    #[cfg(test)]
    pub fn end_at(&self, position_ms: u64) {
        self.shared.position_ms.store(position_ms, Relaxed);
        self.shared.publish_end(self.shared.epoch.load(Relaxed));
        (self.wake)();
    }

    #[cfg(test)]
    pub fn fail_unavailable(&self, message: &str) {
        *self.shared.error.lock().unwrap() = Some(ytm::StreamError {
            message: message.to_owned(),
            unavailable: true,
        });
        (self.wake)();
    }

    pub fn take_ended(&self) -> bool {
        self.shared.take_end()
    }

    pub fn take_error(&self) -> Option<ytm::StreamError> {
        self.shared.error.lock().unwrap().take()
    }
}

pub fn selftest(query: &str) -> Result<String, String> {
    let started = Instant::now();
    let yt = Arc::new(ytm::Client::new(String::new()));
    let song = yt.search(query)?.songs().into_iter().next().ok_or("search returned no songs")?;
    let searched = started.elapsed();
    let radio = yt.radio(&song.video_id)?;
    let opening = Instant::now();
    let mut track = Track::open(&yt, &Urls::default(), &song.video_id, 0)?;
    let opened = opening.elapsed();
    let mut peak = 0f32;
    let mut rate = 0;
    let mut played_ms = 0;
    let playing = Instant::now();
    while played_ms < SELFTEST_PLAY_MS {
        let Some(chunk) = track.next_chunk(0)? else { break };
        played_ms = chunk.start_ms;
        peak = chunk.samples.iter().fold(peak, |peak, sample| peak.max(sample.abs()));
        rate = chunk.rate;
    }
    let played = playing.elapsed();
    if peak <= 0.001 {
        return Err("decoded audio is silent".to_owned());
    }
    let duration = track.state.duration_ms.load(Relaxed);
    if played_ms + 2000 < SELFTEST_PLAY_MS.min(duration) {
        return Err(format!("stream ended early at {played_ms} ms"));
    }
    let far = if duration > SELFTEST_FAR_SEEK_MS + 60_000 {
        SELFTEST_FAR_SEEK_MS
    } else {
        60_000
    };
    let seeking = Instant::now();
    for target in [60_000, 5_000, far, 5_000] {
        track.seek(target)?;
        let landed = track.next_chunk(0)?.ok_or("seek ran past the end")?.start_ms;
        if landed.abs_diff(target) > 1000 {
            return Err(format!("seek to {target} ms landed at {landed} ms"));
        }
    }
    Ok(format!(
        "ok: \"{}\" by {} | search {searched:.0?} | open {opened:.0?} | {rate} Hz, peak {peak:.2} | played {}s in {played:.0?} | seeks to 60s, 5s, {}s, 5s in {:.0?} | fresh links {} | radio {} tracks | duration {duration} ms",
        song.title,
        song.subtitle,
        played_ms / 1000,
        far / 1000,
        seeking.elapsed(),
        track.state.renewed.load(Relaxed),
        radio.len(),
    ))
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::collections::HashSet;
    use std::sync::atomic::AtomicUsize;
    use symphonia::core::audio::{AsAudioBufferRef, AudioBuffer, AudioBufferRef, Channels, Signal, SignalSpec};
    use symphonia::core::codecs::{CodecDescriptor, CodecParameters, FinalizeResult};
    use symphonia::core::formats::{Cue, Packet, SeekedTo, Track as FormatTrack};
    use symphonia::core::meta::{Metadata, MetadataLog};

    pub const LEAD: usize = SILENCE_SAMPLES;

    pub fn until(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting until {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[derive(Clone, Copy)]
    pub struct Song {
        pub rate: u32,
        pub frames: usize,
        pub first: f32,
        pub step: f32,
        pub gain: f32,
        pub priming: u32,
        pub padding: u32,
        pub drums: Option<(f64, f64)>,
    }

    impl Song {
        pub fn drums(bpm: f64, first: f64, tone: f32, seconds: usize) -> Self {
            Self {
                drums: Some((60.0 / bpm, first)),
                ..Self::level(tone, 48_000, 48_000 * seconds)
            }
        }

        pub fn ramp(number: u32, frames: usize) -> Self {
            Self {
                rate: 1000,
                frames,
                first: (number * 100_000 + 1) as f32,
                step: 1.0,
                gain: 1.0,
                priming: 0,
                padding: 0,
                drums: None,
            }
        }

        pub fn level(value: f32, rate: u32, frames: usize) -> Self {
            Self {
                rate,
                first: value,
                step: 0.0,
                ..Self::ramp(0, frames)
            }
        }

        pub fn samples(&self) -> Vec<f32> {
            if let Some((period, first)) = self.drums {
                let rate = f64::from(self.rate);
                let hit: Vec<f32> = (0..self.rate / 10)
                    .map(|frame| f64::from(frame) / rate)
                    .map(|since| 0.35 * ((-since * 40.0).exp() * (since * 2_000.0 * std::f64::consts::TAU).sin()) as f32)
                    .collect();
                let sound = |frame: usize| {
                    let since = (frame as f64 / rate - first).rem_euclid(period);
                    self.first + hit.get((since * rate) as usize).copied().unwrap_or(0.0)
                };
                return (0..self.frames).flat_map(|frame| [sound(frame); 2]).collect();
            }
            (0..self.frames * 2).map(|at| self.first + self.step * at as f32).collect()
        }

        fn duration_ms(&self) -> u64 {
            self.frames as u64 * 1000 / self.rate as u64
        }

        pub(super) fn track(&self, video_id: &str, generation: u64, state: Arc<StreamState>, live: &Arc<AtomicUsize>) -> Track {
            state.duration_ms.store(self.duration_ms(), Relaxed);
            state.buffered.store(FULLY_BUFFERED, Relaxed);
            state.filling.store(false, Relaxed);
            let packet = self.rate as usize / 20;
            let samples = self.samples();
            let count = self.frames.div_ceil(packet);
            let packets = samples
                .chunks(packet * 2)
                .enumerate()
                .map(|(at, frames)| {
                    let bytes: Vec<u8> = frames.iter().flat_map(|sample| sample.to_le_bytes()).collect();
                    let trim_start = if at == 0 { self.priming } else { 0 };
                    let trim_end = if at + 1 == count { self.padding } else { 0 };
                    Packet::new_trimmed_from_slice(0, (at * packet) as u64, (frames.len() / 2) as u64, trim_start, trim_end, &bytes)
                })
                .collect();
            live.fetch_add(1, Relaxed);
            Track {
                video_id: video_id.to_owned(),
                generation,
                format: Box::new(Packets {
                    packets,
                    at: 0,
                    tracks: vec![FormatTrack::new(0, CodecParameters::new())],
                    metadata: MetadataLog::default(),
                    live: live.clone(),
                }),
                decoder: Box::new(Plain {
                    params: CodecParameters::new(),
                    out: AudioBuffer::new(
                        packet as u64,
                        SignalSpec::new(self.rate, Channels::FRONT_LEFT | Channels::FRONT_RIGHT),
                    ),
                }),
                id: 0,
                time_base: Some(TimeBase::new(1, self.rate)),
                buffer: None,
                trim_ms: None,
                finished: false,
                gain: self.gain,
                saved: false,
                damage: 0,
                heard_ms: 0,
                state,
            }
        }
    }

    struct Packets {
        packets: Vec<Packet>,
        at: usize,
        tracks: Vec<FormatTrack>,
        metadata: MetadataLog,
        live: Arc<AtomicUsize>,
    }

    impl Drop for Packets {
        fn drop(&mut self) {
            self.live.fetch_sub(1, Relaxed);
        }
    }

    impl FormatReader for Packets {
        fn try_new(_: MediaSourceStream, _: &FormatOptions) -> symphonia::core::errors::Result<Self> {
            Err(DecodeError::Unsupported("fake"))
        }

        fn cues(&self) -> &[Cue] {
            &[]
        }

        fn metadata(&mut self) -> Metadata<'_> {
            self.metadata.metadata()
        }

        fn seek(&mut self, _: SeekMode, to: SeekTo) -> symphonia::core::errors::Result<SeekedTo> {
            let SeekTo::Time { time, .. } = to else {
                return Err(DecodeError::Unsupported("fake"));
            };
            let rate = self.packets.first().map_or(1, |packet| packet.dur() * 20);
            let target = time.seconds * rate + (time.frac * rate as f64) as u64;
            self.at = self.packets.iter().rposition(|packet| packet.ts() <= target).unwrap_or(0);
            let actual_ts = self.packets.get(self.at).map_or(0, Packet::ts);
            Ok(SeekedTo {
                track_id: 0,
                required_ts: target,
                actual_ts,
            })
        }

        fn tracks(&self) -> &[FormatTrack] {
            &self.tracks
        }

        fn next_packet(&mut self) -> symphonia::core::errors::Result<Packet> {
            let packet = self.packets.get(self.at).cloned();
            self.at += 1;
            packet.ok_or_else(|| DecodeError::IoError(io::ErrorKind::UnexpectedEof.into()))
        }

        fn into_inner(self: Box<Self>) -> MediaSourceStream {
            MediaSourceStream::new(Box::new(io::Cursor::new(Vec::new())), Default::default())
        }
    }

    struct Plain {
        params: CodecParameters,
        out: AudioBuffer<f32>,
    }

    impl Decoder for Plain {
        fn try_new(_: &CodecParameters, _: &DecoderOptions) -> symphonia::core::errors::Result<Self> {
            Err(DecodeError::Unsupported("fake"))
        }

        fn supported_codecs() -> &'static [CodecDescriptor] {
            &[]
        }

        fn reset(&mut self) {}

        fn codec_params(&self) -> &CodecParameters {
            &self.params
        }

        fn decode(&mut self, packet: &Packet) -> symphonia::core::errors::Result<AudioBufferRef<'_>> {
            let samples: Vec<f32> = packet
                .buf()
                .chunks_exact(4)
                .map(|bytes| f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                .collect();
            self.out.clear();
            self.out.render_reserved(Some(samples.len() / 2));
            for (channel, plane) in self.out.planes_mut().planes().iter_mut().enumerate() {
                for (frame, sample) in plane.iter_mut().enumerate() {
                    *sample = samples[frame * 2 + channel];
                }
            }
            Ok(self.out.as_audio_buffer_ref())
        }

        fn finalize(&mut self) -> FinalizeResult {
            FinalizeResult::default()
        }

        fn last_decoded(&self) -> AudioBufferRef<'_> {
            self.out.as_audio_buffer_ref()
        }
    }

    #[derive(Default)]
    pub struct Shelf {
        songs: Mutex<HashMap<String, Song>>,
        opened: Mutex<Vec<String>>,
        failing: Mutex<HashSet<String>>,
        held: Mutex<HashSet<String>>,
        partly_loaded: Mutex<HashMap<String, u32>>,
        pub live: Arc<AtomicUsize>,
    }

    impl Shelf {
        pub fn with(songs: &[(&str, Song)]) -> Arc<Self> {
            let shelf = Self::default();
            shelf
                .songs
                .lock()
                .unwrap()
                .extend(songs.iter().map(|(id, song)| ((*id).to_owned(), *song)));
            Arc::new(shelf)
        }

        pub fn opens(&self, id: &str) -> usize {
            self.opened.lock().unwrap().iter().filter(|opened| *opened == id).count()
        }

        pub fn fail_once(&self, id: &str) {
            self.failing.lock().unwrap().insert(id.to_owned());
        }

        pub fn failure_pending(&self, id: &str) -> bool {
            self.failing.lock().unwrap().contains(id)
        }

        pub fn load_only(&self, id: &str, thousandths: u32) {
            self.partly_loaded.lock().unwrap().insert(id.to_owned(), thousandths);
        }

        pub fn hold(&self, id: &str) {
            self.held.lock().unwrap().insert(id.to_owned());
        }

        pub fn release(&self, id: &str) {
            self.held.lock().unwrap().remove(id);
        }
    }

    impl Streams for Shelf {
        fn open(&self, video_id: &str, generation: u64, gate: &Gate) -> Result<Option<Track>, ytm::StreamError> {
            self.opened.lock().unwrap().push(video_id.to_owned());
            while self.held.lock().unwrap().contains(video_id) && gate() {
                std::thread::sleep(Duration::from_millis(1));
            }
            if !gate() {
                return Ok(None);
            }
            if self.failing.lock().unwrap().remove(video_id) {
                return Err(ytm::StreamError {
                    message: "broken".to_owned(),
                    unavailable: true,
                });
            }
            let song = self.songs.lock().unwrap().get(video_id).copied();
            let song = song.ok_or_else(|| ytm::StreamError::from("no such song".to_owned()))?;
            let track = song.track(video_id, generation, StreamState::new(gate.clone()), &self.live);
            if let Some(loaded) = self.partly_loaded.lock().unwrap().get(video_id) {
                track.state.buffered.store(*loaded, Relaxed);
            }
            Ok(Some(track))
        }

        fn cached(&self, _: &str) -> bool {
            true
        }

        fn warm(&self, _: &str, _: &dyn Fn() -> bool) {}

        fn forget(&self, _: &str) {}
    }

    pub fn player(shelf: &Arc<Shelf>, wake: impl Fn() + Send + Sync + 'static) -> Player {
        Player::with_streams(shelf.clone(), Arc::new(wake))
    }

    pub struct Listener {
        source: Option<PcmSource>,
        chunks: Chunks,
        shared: Arc<Shared>,
        wake: Wake,
    }

    impl Listener {
        pub fn of(player: &Player) -> Self {
            let mut listener = Self {
                source: None,
                chunks: player.chunks.clone(),
                shared: player.shared.clone(),
                wake: player.wake.clone(),
            };
            listener.reconnect();
            listener
        }

        pub fn reconnect(&mut self) {
            self.source = None;
            self.source = Some(PcmSource::new(self.chunks.clone(), self.shared.clone(), self.wake.clone()));
        }

        pub(super) fn source(&mut self) -> &mut PcmSource {
            self.source.as_mut().unwrap()
        }

        pub(super) fn take_source(&mut self) -> PcmSource {
            self.source.take().unwrap()
        }

        pub fn hear(&mut self, samples: usize) -> Vec<f32> {
            self.source().by_ref().take(samples).collect()
        }

        pub fn decoded(&mut self) {
            until("the decoder has queued the end of the song", || {
                if let Some(source) = &mut self.source {
                    source.look_ahead();
                }
                self.shared.queued_end.load(Relaxed) == self.shared.epoch.load(Relaxed)
            });
        }

        pub fn shared_end(&mut self) -> bool {
            if let Some(source) = &mut self.source {
                source.look_ahead();
            }
            self.shared.queued_end.load(Relaxed) == self.shared.epoch.load(Relaxed)
        }

        pub fn prefix_ms(&self) -> Option<u64> {
            let transition = self.shared.transition.lock().unwrap();
            let candidate = transition.candidate.as_ref()?;
            let current = transition.token(&self.shared, self.shared.generation.load(Relaxed), self.shared.epoch.load(Relaxed))?;
            let ready = candidate.ready.as_ref().filter(|_| candidate.token == current)?;
            let frames: usize = ready.prefix.iter().map(|chunk| chunk.samples.len() / 2).sum();
            Some(frames as u64 * 1000 / ready.prefix.front()?.rate as u64)
        }

        pub fn prepared(&mut self) {
            self.decoded();
            until("the next song is prepared", || self.prefix_ms().is_some());
        }

        pub fn discard_candidate(&self) {
            let stale = self.shared.transition.lock().unwrap().discard();
            drop(stale);
        }

        pub fn has_candidate(&self) -> bool {
            self.shared.transition.lock().unwrap().candidate.is_some()
        }

        pub fn planned(&self) -> Option<usize> {
            self.shared.transition.lock().unwrap().plan.as_ref().map(|plan| plan.index)
        }

        pub fn committed(&self) -> Option<usize> {
            self.shared.transition.lock().unwrap().committed
        }

        pub fn hear_while_contended(&mut self, samples: usize) -> Vec<f32> {
            let shared = self.shared.clone();
            let _held = shared.transition.lock().unwrap();
            self.hear(samples)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::fake::{LEAD, Listener, Shelf, Song, player, until};

    fn playing_first_of(songs: &[(&str, Song)]) -> (Player, Listener, Arc<Shelf>) {
        let shelf = Shelf::with(songs);
        let player = player(&shelf, || {});
        let mut listener = Listener::of(&player);
        player.load(songs[0].0);
        player.pretend_to_play();
        player.plan_next(Some((songs[1].0, 1)));
        listener.prepared();
        (player, listener, shelf)
    }

    fn play_buffers(listener: &mut Listener, count: usize, wait: Duration) {
        let mut buffer = vec![0.0; 960];
        for _ in 0..count {
            let source = listener.source();
            beat::fill(&mut buffer, 2, 48_000, Some(wait), || source.next().unwrap());
        }
    }

    #[test]
    fn the_heard_position_is_exact_through_playing_seeking_and_pausing() {
        let (player, mut listener) = playing_a_long_song();
        let status = player.status();
        let wait = Duration::from_millis(60);
        for _ in 0..150 {
            until("enough is decoded", || player.shared.queued.load(SeqCst) > 4);
            play_buffers(&mut listener, 1, wait);
        }
        let (song, ms) = status.heard();
        let played = 150.0 * 10.0;
        assert!((played - 100.0..played - 40.0).contains(&ms), "{ms}");
        let before = status.rings();
        player.set_paused(true);
        assert!(status.rings() > before);
        let held = status.heard().1;
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(status.heard(), (song, held));
        player.seek(30_000);
        assert_eq!(status.heard(), (song, 30_000.0));
        player.set_paused(false);
        assert_eq!(status.heard().1, 30_000.0);
        until("the new place is heard", || {
            play_buffers(&mut listener, 1, wait);
            status.heard().1 > 30_050.0
        });
        assert!(status.heard().1 < 31_500.0);
        player.effects.set_nightcore(Some(1.25));
        play_buffers(&mut listener, 1, Duration::ZERO);
        let (from, since) = (status.heard().1, Instant::now());
        std::thread::sleep(Duration::from_millis(120));
        let (moved, passed) = (status.heard().1 - from, since.elapsed().as_secs_f64() * 1000.0);
        assert!((moved - passed * 1.25).abs() < 15.0, "{moved} {passed}");
    }

    #[test]
    fn the_next_song_starts_from_its_own_beginning_with_its_own_number() {
        let (player, mut listener, _) =
            playing_first_of(&[("a", Song::level(0.5, 48_000, 9_600)), ("b", Song::level(0.25, 48_000, 48_000 * 4))]);
        let status = player.status();
        let first = status.song_number();
        until("the second song plays", || {
            play_buffers(&mut listener, 1, Duration::ZERO);
            let (number, ms) = status.heard();
            assert!(number != first || ms <= 260.0, "{number} {ms}");
            number != first && ms > 0.0
        });
        assert!(status.heard().1 < 500.0, "{:?}", status.heard());
        for skip in 0..30 {
            player.load(if skip % 2 == 0 { "a" } else { "b" });
            assert_eq!(status.heard(), (status.song_number(), 0.0));
        }
    }

    fn playing_a_long_song() -> (Player, Listener) {
        let shelf = Shelf::with(&[("a", Song::level(0.5, 48_000, 48_000 * 60))]);
        let player = player(&shelf, || {});
        let mut listener = Listener::of(&player);
        player.load("a");
        player.pretend_to_play();
        until("the song is heard", || listener.hear(64)[63] != 0.0);
        until("the queue is full", || player.shared.queued.load(SeqCst) == QUEUED_CHUNKS);
        (player, listener)
    }

    fn crossfading(songs: &[(&str, Song)], over: u64) -> (Player, Listener) {
        let shelf = Shelf::with(songs);
        let player = player(&shelf, || {});
        player.set_crossfade(Duration::from_millis(over));
        let mut listener = Listener::of(&player);
        player.plan_next(None);
        player.load(songs[0].0);
        player.pretend_to_play();
        if let Some((next, _)) = songs.get(1) {
            player.plan_next(Some((next, 1)));
            listener.prepared();
        } else {
            listener.decoded();
        }
        (player, listener)
    }

    #[test]
    fn a_crossfade_overlaps_the_songs_and_leaves_no_gap() {
        let songs = [("a", Song::level(0.5, 1000, 700)), ("b", Song::level(0.25, 1000, 1500))];
        let (player, mut listener) = crossfading(&songs, 200);
        let heard = listener.hear(LEAD + 2 * 500);
        assert!(heard[LEAD..].iter().all(|sample| *sample == 0.5));
        let blended = listener.hear(2 * 198);
        assert_eq!(player.take_committed(), Some(1));
        assert!((blended[0] - 0.5).abs() < 0.02 && (blended[395] - 0.25).abs() < 0.02);
        assert!(blended.iter().all(|sample| (0.24..0.57).contains(sample)));
        until("the rest of the second song is decoded", || listener.shared_end());
        let rest = listener.hear(2 * 1000);
        assert!(rest[4..].iter().all(|sample| *sample == 0.25));
    }

    fn mixing(songs: &[(&str, Song)]) -> (Player, Listener) {
        let shelf = Shelf::with(songs);
        let player = player(&shelf, || {});
        player.set_dj(Duration::from_secs(10));
        let mut listener = Listener::of(&player);
        player.load(songs[0].0);
        player.pretend_to_play();
        player.plan_next(Some((songs[1].0, 1)));
        until("the first song is heard", || listener.hear(64)[63] != 0.0);
        (player, listener)
    }

    fn hear_steadily(listener: &mut Listener, frames: usize) -> Vec<f32> {
        let mut heard = Vec::with_capacity(frames);
        while heard.len() < frames {
            until("sound is waiting", || {
                listener.source().look_ahead();
                listener.source().ahead.front().is_some()
            });
            let source = listener.source();
            let left = (source.samples.len() - source.at + source.ahead[0].samples.len()).max(2);
            heard.extend(listener.hear(left).chunks_exact(2).map(|frame| frame[0]));
        }
        heard
    }

    fn hits(heard: &[f32]) -> Vec<f64> {
        let mut found: Vec<f64> = Vec::new();
        let mut slow = heard[0];
        for (at, sample) in heard.iter().enumerate() {
            slow += (sample - slow) * 0.002;
            let at = at as f64 / 48_000.0;
            if (sample - slow).abs() > 0.1 && found.last().is_none_or(|last| at - last > 0.2) {
                found.push(at);
            }
        }
        found
    }

    #[test]
    fn dj_mode_brings_the_next_song_in_on_the_beat_at_its_own_speed() {
        for (old, new) in [(120.0, 126.0), (124.0, 118.0), (174.0, 88.0)] {
            let songs = [("a", Song::drums(old, 0.31, 0.0, 44)), ("b", Song::drums(new, 0.12, 0.0, 44))];
            let (player, mut listener) = mixing(&songs);
            let mut heard = hear_steadily(&mut listener, 48_000 * 15);
            until("the next song is ready", || listener.prefix_ms().is_some());
            heard.extend(hear_steadily(&mut listener, 48_000 * 42));
            assert_eq!(player.take_committed(), Some(1));
            let gaps: Vec<f64> = hits(&heard)[1..].windows(2).map(|pair| pair[1] - pair[0]).collect();
            let (before, after) = (60.0 / old, 60.0 / new);
            assert!(gaps[..40].iter().all(|gap| (gap - before).abs() < 0.004), "{gaps:?}");
            assert!(gaps[gaps.len() - 20..].iter().all(|gap| (gap - after).abs() < 0.004), "{gaps:?}");
            let slowest = before.max(after) + 0.012;
            assert!(gaps.iter().all(|gap| *gap < slowest), "{gaps:?}");
            let quickest = before.min(after).min(before.max(after) / 2.0 * 1.02) - 0.012;
            assert!(gaps.iter().all(|gap| *gap > quickest), "{:?}", &gaps[40..]);
        }
    }

    #[test]
    fn dj_mode_blends_smoothly_when_a_song_has_no_beat() {
        let songs = [
            ("a", Song::level(0.5, 48_000, 48_000 * 44)),
            ("b", Song::level(0.25, 48_000, 48_000 * 44)),
        ];
        let (player, mut listener) = mixing(&songs);
        let heard = hear_steadily(&mut listener, 48_000 * 54);
        assert_eq!(player.take_committed(), Some(1));
        assert!(heard[4800..].iter().all(|sample| (0.2..0.75).contains(sample)));
        let done = heard.iter().rposition(|sample| (sample - 0.25).abs() > 1e-3).unwrap();
        assert!((38 * 48_000..45 * 48_000).contains(&done), "{done}");
    }

    #[test]
    fn dj_mode_plays_a_song_to_its_end_when_nothing_follows() {
        let songs = [("a", Song::drums(120.0, 0.2, 0.0, 44)), ("b", Song::drums(120.0, 0.2, 0.0, 44))];
        let (player, mut listener) = mixing(&songs);
        let mut heard = hear_steadily(&mut listener, 48_000 * 27);
        player.withdraw_next();
        until("the song ends", || {
            heard.extend(listener.hear(9_600).chunks_exact(2).map(|frame| frame[0]));
            player.take_ended()
        });
        assert!(heard.len() > 48_000 * 42);
        assert_eq!(player.take_committed(), None);
    }

    #[test]
    fn a_crossfade_with_nothing_next_plays_the_song_to_its_end() {
        for songs in [
            vec![("a", Song::ramp(1, 700))],
            vec![("a", Song::ramp(1, 700)), ("b", Song::ramp(2, 900))],
        ] {
            let (player, mut listener) = crossfading(&songs, 200);
            if songs.len() > 1 {
                listener.discard_candidate();
                player.withdraw_next();
            }
            let heard = listener.hear(LEAD + 1400);
            assert_eq!(heard[LEAD..], songs[0].1.samples());
            listener.hear(2);
            assert!(player.take_ended());
        }
    }

    #[test]
    fn a_seek_during_a_crossfade_silences_the_old_song() {
        let songs = [("a", Song::level(0.5, 1000, 700)), ("b", Song::level(0.25, 1000, 1500))];
        let (player, mut listener) = crossfading(&songs, 200);
        listener.hear(LEAD + 2 * 550);
        player.seek(1000);
        listener.hear(2 * 60);
        until("the second song plays on from there", || listener.hear(2) == [0.25, 0.25]);
        assert!(listener.hear(200).iter().all(|sample| *sample == 0.25 || *sample == 0.0));
    }

    #[test]
    fn gapless_neighbouring_songs_join_without_a_silent_lost_or_doubled_sample() {
        let (first, second) = (Song::ramp(1, 400), Song::ramp(2, 1200));
        let (player, mut listener, shelf) = playing_first_of(&[("a", first), ("b", second)]);
        let mut heard = listener.hear(LEAD + 800 + 600);
        assert_eq!(listener.committed(), Some(1));
        listener.decoded();
        heard.extend(listener.hear(1800));
        assert_eq!(heard[LEAD..], [first.samples(), second.samples()].concat());
        assert!(!player.take_ended());
        assert_eq!(listener.hear(1), [0.0]);
        assert!(player.take_ended());
        assert_eq!(player.take_committed(), Some(1));
        assert_eq!((shelf.opens("a"), shelf.opens("b")), (1, 1));
    }

    #[test]
    fn gapless_a_gain_change_at_the_boundary_ramps_without_a_click_or_dip() {
        for (from, to) in [(0.5, 1.0), (1.0, 0.5)] {
            let quiet = |gain| Song {
                gain,
                ..Song::level(1.0, 1000, 600)
            };
            let (_player, mut listener, _shelf) = playing_first_of(&[("a", quiet(from)), ("b", quiet(to))]);
            let heard = listener.hear(LEAD + 1200 + 100);
            let song = &heard[LEAD..];
            assert!(song[..1200].iter().all(|sample| *sample == from));
            assert!(song[1200..].iter().all(|sample| (from.min(to)..=from.max(to)).contains(sample)));
            assert!(song.windows(2).all(|pair| (pair[1] - pair[0]).abs() <= 1.0 / 40.0 + 1e-6));
            assert!(song[1200..].windows(2).all(|pair| (pair[1] - pair[0]) * (to - from) >= 0.0));
            assert!(song[1200] != from && song[1299] == to);
        }
    }

    fn opus_packets() -> (OpusStream, Vec<symphonia::core::formats::Packet>) {
        let mut head = b"OpusHead".to_vec();
        head.extend([1, 2]);
        head.extend(312u16.to_le_bytes());
        head.extend(48_000u32.to_le_bytes());
        head.extend([0, 0, 0]);
        let mut params = symphonia::core::codecs::CodecParameters::new();
        params.with_extra_data(head.into_boxed_slice());
        let silence = [0xfc, 0xff, 0xfe];
        let packets = (0..3)
            .map(|at| symphonia::core::formats::Packet::new_from_slice(0, at * 20, 20, &silence))
            .collect();
        (OpusStream::try_new(&params, &DecoderOptions::default()).unwrap(), packets)
    }

    #[test]
    fn gapless_opus_pre_skip_is_trimmed_from_the_first_packet_only() {
        let (mut decoder, packets) = opus_packets();
        let frames: Vec<usize> = packets.iter().map(|packet| decoder.decode(packet).unwrap().frames()).collect();
        assert_eq!(frames, [960 - 312, 960, 960]);
        decoder.reset();
        assert_eq!(decoder.decode(&packets[0]).unwrap().frames(), 960 - 312);
    }

    #[test]
    fn gapless_priming_and_padding_are_trimmed_only_when_the_container_reports_them() {
        let decode = |song: Song| {
            let live = Arc::default();
            let mut track = song.track("a", 0, StreamState::new(Arc::new(|| true)), &live);
            let mut samples = Vec::new();
            while let Some(chunk) = track.next_chunk(0).unwrap() {
                samples.extend(chunk.samples);
            }
            samples
        };
        let plain = Song::ramp(1, 200);
        let trimmed = Song {
            priming: 21,
            padding: 13,
            ..plain
        };
        assert_eq!(decode(plain), plain.samples());
        assert_eq!(decode(trimmed), plain.samples()[42..400 - 26]);
    }

    #[test]
    fn gapless_songs_at_48000_and_44100_hz_both_keep_their_exact_length_through_the_mixer() {
        for (first_rate, second_rate) in [(48_000, 44_100), (44_100, 48_000)] {
            let first = Song::level(0.25, first_rate, first_rate as usize / 5);
            let second = Song::level(0.5, second_rate, second_rate as usize * 3 / 5);
            let (player, mut listener, _shelf) = playing_first_of(&[("a", first), ("b", second)]);
            let (mixer, mut output) = rodio::mixer::mixer(2, 48_000);
            let sink = rodio::Sink::connect_new(&mixer);
            sink.append(listener.take_source());
            let mut heard: Vec<f32> = output.by_ref().take(30_000).collect();
            listener.decoded();
            assert_eq!(player.take_committed(), Some(1));
            heard.extend(output.by_ref().take(60_000));
            let start = heard.iter().position(|sample| *sample != 0.0).unwrap();
            let end = heard.iter().rposition(|sample| *sample != 0.0).unwrap();
            let song = &heard[start..=end];
            let count = |level: f32| song.iter().filter(|sample| (**sample - level).abs() < 1e-4).count();
            assert!(count(0.25).abs_diff(19_200) <= 8, "first song: {}", count(0.25));
            assert!(count(0.5).abs_diff(57_600) <= 48, "second song: {}", count(0.5));
            assert!(song.iter().all(|sample| *sample != 0.0));
            assert!(song.len().abs_diff(76_800) <= 48, "length: {}", song.len());
        }
    }

    #[test]
    fn gapless_a_released_output_keeps_the_candidate_and_the_promoted_prefix() {
        let (first, second) = (Song::ramp(1, 400), Song::ramp(2, 1200));
        let both = [first.samples(), second.samples()].concat();
        for released_after in [350, 800, 1050] {
            let (player, mut listener, shelf) = playing_first_of(&[("a", first), ("b", second)]);
            listener.hear(LEAD + released_after);
            listener.reconnect();
            let resumed = listener.hear(if released_after == 800 { LEAD + 200 } else { 200 });
            let resumed = &resumed[resumed.len() - 200..];
            assert_eq!(resumed[40..], both[released_after + 40..released_after + 200]);
            let rest = released_after + 200;
            if rest < 800 {
                assert_eq!(listener.hear(800 - rest + 600), both[rest..1400]);
                listener.decoded();
                assert_eq!(listener.hear(1800), both[1400..]);
            } else {
                listener.decoded();
                assert_eq!(listener.hear(both.len() - rest), both[rest..]);
            }
            assert_eq!(player.take_committed(), Some(1));
            assert_eq!(shelf.opens("b"), 1);
        }
    }

    #[test]
    fn gapless_repeated_cancel_pause_and_reconnect_keep_one_bounded_candidate_and_stay_idle() {
        let song = Song::ramp(1, 600);
        let (player, mut listener, shelf) = playing_first_of(&[("a", song), ("b", Song::ramp(2, 5000))]);
        for round in 0..30 {
            player.set_paused(round % 2 == 0);
            listener.hear(LEAD + 100);
            listener.reconnect();
            player.seek(0);
            if round % 3 == 0 {
                player.plan_next(Some(("b", 1)));
            }
            assert!(shelf.live.load(Relaxed) <= 3, "live tracks: {}", shelf.live.load(Relaxed));
        }
        listener.prepared();
        until("cancelled songs are gone", || shelf.live.load(Relaxed) == 2);
        assert!(listener.prefix_ms().unwrap() <= PREFIX_MS + 50);
        assert_eq!(listener.committed(), None);
        let opened = shelf.opens("b");
        player.set_paused(true);
        listener.reconnect();
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!((shelf.opens("b"), shelf.live.load(Relaxed)), (opened, 2));
        player.load("a");
        until("the candidate is dropped with the song", || shelf.live.load(Relaxed) == 1);
        assert!(!listener.has_candidate() && listener.planned().is_none());
    }

    mod allocations {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static COUNT: Cell<usize> = const { Cell::new(0) };
        }

        struct Counting;

        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                let _ = COUNT.try_with(|count| count.set(count.get() + 1));
                unsafe { System.alloc(layout) }
            }

            unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
                unsafe { System.dealloc(pointer, layout) }
            }
        }

        #[global_allocator]
        static ALLOCATOR: Counting = Counting;

        pub fn on_this_thread() -> usize {
            COUNT.get()
        }
    }

    fn meeting_point() -> (Hook, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (arrived, arrival) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        let hook = Box::new(move || {
            arrived.send(()).unwrap();
            released.recv().unwrap();
        });
        (hook, arrival, release)
    }

    #[test]
    fn an_end_heard_just_as_another_song_is_loaded_does_not_skip_it() {
        let shelf = Shelf::with(&[("a", Song::ramp(1, 400)), ("b", Song::ramp(2, 400))]);
        let player = player(&shelf, || {});
        let mut listener = Listener::of(&player);
        player.load("a");
        listener.decoded();
        let (hook, arrival, release) = meeting_point();
        listener.source().before_end = Some(hook);
        std::thread::scope(|scope| {
            scope.spawn(|| listener.hear(LEAD + 800 + 1));
            arrival.recv_timeout(Duration::from_secs(5)).unwrap();
            player.load("b");
            release.send(()).unwrap();
        });
        assert!(!player.take_ended());
    }

    #[test]
    fn a_blocked_open_times_out_without_skipping_and_play_can_retry() {
        let shelf = Shelf::with(&[("a", Song::ramp(1, 400))]);
        shelf.hold("a");
        let player = player(&shelf, || {});
        player.load_until("a", Instant::now() + Duration::from_millis(100));
        until("the first load expires", || player.failed() && !player.loading());
        let error = player.take_error().unwrap();
        assert!(!error.unavailable && error.message.contains("timed out"));
        shelf.release("a");
        player.load("a");
        Listener::of(&player).decoded();
        assert!(!player.failed() && !player.loading());
    }

    #[test]
    fn a_failure_of_the_song_before_never_marks_the_new_one_failed() {
        let shelf = Shelf::with(&[("a", Song::ramp(1, 400)), ("b", Song::ramp(2, 400))]);
        shelf.fail_once("a");
        let player = player(&shelf, || {});
        let mut listener = Listener::of(&player);
        let (hook, arrival, release) = meeting_point();
        *player.shared.before_publish.lock().unwrap() = Some(hook);
        player.load("a");
        arrival.recv_timeout(Duration::from_secs(5)).unwrap();
        player.load("b");
        release.send(()).unwrap();
        listener.decoded();
        assert!(!player.failed() && player.take_error().is_none());
    }

    #[test]
    fn the_audio_callback_never_waits_for_the_chunk_queue() {
        let shelf = Shelf::with(&[("a", Song::ramp(1, 400))]);
        let player = player(&shelf, || {});
        let mut listener = Listener::of(&player);
        player.load("a");
        listener.decoded();
        let chunks = player.chunks.clone();
        let held = chunks.lock().unwrap();
        let (heard, hearing) = mpsc::channel();
        let callback = std::thread::spawn(move || {
            listener.hear(LEAD + 800 + LEAD);
            let _ = heard.send(());
        });
        let answered = hearing.recv_timeout(Duration::from_millis(500));
        drop(held);
        callback.join().unwrap();
        assert!(answered.is_ok(), "the callback waited for the queue");
    }

    #[test]
    fn a_song_plays_without_a_gap_while_the_decoder_rests_between_refills() {
        let (player, mut listener) = playing_a_long_song();
        let before = player.shared.rests.load(SeqCst);
        for _ in 0..500 {
            assert!(listener.hear(4_800).iter().all(|sample| *sample != 0.0));
            std::thread::sleep(Duration::from_millis(2));
        }
        let rests = player.shared.rests.load(SeqCst) - before;
        assert!((5..=100).contains(&rests), "{rests} rests for 25 seconds of music");
    }

    #[test]
    fn a_seek_refills_at_once_even_when_the_old_audio_is_drained_in_one_go() {
        let (player, mut listener) = playing_a_long_song();
        for turn in 0..40 {
            until("the queue is full", || player.shared.queued.load(SeqCst) == QUEUED_CHUNKS);
            let asked = Instant::now();
            player.seek(1_000 + turn * 500);
            until("the new place is heard", || {
                listener.hear(64).iter().any(|sample| *sample != 0.0) && player.position_ms() >= 1_000 + turn * 500
            });
            assert!(
                asked.elapsed() < Duration::from_millis(400),
                "seek {turn} took {:?}",
                asked.elapsed()
            );
        }
    }

    #[test]
    fn a_paused_song_leaves_the_decoder_asleep_and_continues_without_a_gap() {
        let (player, mut listener) = playing_a_long_song();
        until("the queue is full", || player.shared.queued.load(SeqCst) == QUEUED_CHUNKS);
        player.shared.paused.store(true, Relaxed);
        std::thread::sleep(Duration::from_millis(1_100));
        let before = player.shared.rests.load(SeqCst);
        std::thread::sleep(Duration::from_millis(1_500));
        assert_eq!(player.shared.rests.load(SeqCst), before);
        player.pretend_to_play();
        for _ in 0..200 {
            assert!(listener.hear(4_800).iter().all(|sample| *sample != 0.0));
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn gapless_promoting_the_next_song_allocates_nothing_in_the_audio_callback() {
        let (_player, mut listener, _shelf) = playing_first_of(&[("a", Song::ramp(1, 400)), ("b", Song::ramp(2, 1200))]);
        let mut allocated = 0;
        for _ in 0..LEAD + 800 {
            if !listener.has_candidate() {
                break;
            }
            let before = allocations::on_this_thread();
            listener.source().next();
            allocated = allocations::on_this_thread() - before;
        }
        assert_eq!(listener.committed(), Some(1));
        assert_eq!(allocated, 0);
    }

    #[test]
    fn helpers_sleep_through_a_pause_and_wake_the_moment_music_plays() {
        let status = Status::of_nothing();
        status.0.set_paused(true);
        let helper = status.clone();
        let (done, woke) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            for _ in 0..2 {
                helper.wait_for_music(Duration::from_secs(20));
                done.send(helper.paused()).unwrap();
            }
        });
        assert!(woke.recv_timeout(Duration::from_millis(300)).is_err());
        status.stop_waiting();
        assert_eq!(woke.recv_timeout(Duration::from_secs(2)), Ok(true));
        std::thread::sleep(Duration::from_millis(50));
        status.0.set_paused(false);
        assert_eq!(woke.recv_timeout(Duration::from_secs(2)), Ok(false));
        worker.join().unwrap();
    }

    #[test]
    fn stale_preload_does_not_resolve_or_cache_a_stream() {
        let yt = ytm::Client::new(String::new());
        let urls = Urls::default();
        assert!(resolve_if(&yt, &urls, "stale", &|| false).unwrap().is_none());
        assert!(urls.streams.lock().unwrap().is_empty());
    }

    #[test]
    fn retries_back_off_and_stop() {
        assert_eq!(retry_delay(0), None);
        assert_eq!(retry_delay(1), Some(Duration::from_secs(1)));
        assert_eq!(retry_delay(LOAD_RETRIES), Some(Duration::from_secs(4)));
        assert_eq!(retry_delay(LOAD_RETRIES + 1), None);
    }

    #[test]
    fn a_reopened_output_keeps_playing_the_queued_audio() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let chunks: Chunks = Arc::new(Mutex::new(chunks));
        let open = || PcmSource::new(chunks.clone(), shared.clone(), Arc::new(|| {}));
        let queue = |start_ms| {
            let chunk = Chunk {
                samples: vec![0.5; 4],
                start_ms,
                epoch: 0,
                rate: 48_000,
                channels: 2,
                gain: 1.0,
                end: false,
            };
            pcm.try_send(chunk).is_ok()
        };
        assert!(queue(1000) && queue(2000));
        let mut first = open();
        assert_eq!(first.by_ref().take(SILENCE_SAMPLES + 4).filter(|sample| *sample > 0.0).count(), 2);
        drop(first);
        let mut second = open();
        assert_eq!(second.by_ref().take(SILENCE_SAMPLES + 4).filter(|sample| *sample > 0.0).count(), 2);
        assert_eq!(shared.position_ms.load(Relaxed), 2000);
        assert!(queue(3000));
    }

    fn lone_chunk(epoch: u64, start_ms: u64) -> Chunk {
        Chunk {
            samples: vec![0.5; 4],
            start_ms,
            epoch,
            rate: 48_000,
            channels: 2,
            gain: 1.0,
            end: false,
        }
    }

    #[test]
    fn each_track_keeps_its_own_gain_and_the_switch_works_while_playing() {
        let shared = Arc::new(Shared::default());
        shared.even_volume.store(true, Relaxed);
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let mut source = PcmSource::new(Arc::new(Mutex::new(chunks)), shared.clone(), Arc::new(|| {}));
        let quiet = |gain: f32, start_ms| Chunk {
            samples: vec![1.0; 4_000],
            gain,
            ..lone_chunk(0, start_ms)
        };
        pcm.try_send(quiet(0.5, 0)).unwrap();
        pcm.try_send(quiet(0.25, 100)).unwrap();
        let heard: Vec<f32> = source.by_ref().skip(SILENCE_SAMPLES).take(8_000).collect();
        assert_eq!(heard[0], 0.5);
        assert_eq!(heard[3_999], 0.5);
        assert!(heard[4_000] < 0.5 && heard[4_000] > 0.25);
        assert_eq!(heard[7_999], 0.25);
        shared.even_volume.store(false, Relaxed);
        pcm.try_send(quiet(0.25, 200)).unwrap();
        let after: Vec<f32> = source.by_ref().take(4_000).collect();
        assert_eq!(after[3_999], 1.0);
    }

    #[test]
    fn the_sleep_fade_reaches_silence_and_comes_back_after_restoring() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let mut source = PcmSource::new(Arc::new(Mutex::new(chunks)), shared.clone(), Arc::new(|| {}));
        let loud = |start_ms| Chunk {
            samples: vec![1.0; 9_600],
            ..lone_chunk(0, start_ms)
        };
        pcm.try_send(loud(0)).unwrap();
        pcm.try_send(loud(100)).unwrap();
        pcm.try_send(loud(200)).unwrap();
        assert_eq!(source.by_ref().skip(SILENCE_SAMPLES).take(1).next(), Some(1.0));
        shared.fade_ms.store(50, Relaxed);
        shared.fading_out.store(true, Relaxed);
        let faded: Vec<f32> = source.by_ref().take(9_599 + 9_600).collect();
        assert!(faded[9_599 + 2_000] < 1.0 && faded[9_599 + 2_000] > 0.0);
        assert_eq!(*faded.last().unwrap(), 0.0);
        shared.fading_out.store(false, Relaxed);
        pcm.try_send(loud(300)).unwrap();
        let back: Vec<f32> = source.by_ref().take(9_600 + 500).collect();
        assert_eq!(*back.last().unwrap(), 1.0);
    }

    #[test]
    fn a_seek_never_ticks_and_a_songs_first_sample_is_untouched() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let mut source = PcmSource::new(Arc::new(Mutex::new(chunks)), shared.clone(), Arc::new(|| {}));
        let tone = |epoch, start_ms, turned: f32| Chunk {
            samples: (0..9_600).map(|at| ((at / 2) as f32 * 0.02 + turned).sin() * 0.8).collect(),
            ..lone_chunk(epoch, start_ms)
        };
        pcm.try_send(tone(0, 0, 1.5)).unwrap();
        let first = source.by_ref().nth(SILENCE_SAMPLES).unwrap();
        assert_eq!(first, 1.5_f32.sin() * 0.8);
        let epoch = bump_epoch(&shared.epoch, 0);
        let mut heard: Vec<f32> = source.by_ref().take(9_600 + SILENCE_SAMPLES * 8).collect();
        pcm.try_send(tone(epoch, 60_000, 1.5)).unwrap();
        heard.extend(source.by_ref().take(9_600));
        let left: Vec<f32> = heard.iter().skip(1).step_by(2).copied().collect();
        let steepest = left.windows(2).map(|near| (near[1] - near[0]).abs()).fold(0.0, f32::max);
        assert!(steepest < 0.03, "{steepest}");
        assert!(left.iter().any(|sample| sample.abs() > 0.75));
    }

    #[test]
    fn recovery_drops_the_audio_already_queued() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let mut source = PcmSource::new(Arc::new(Mutex::new(chunks)), shared.clone(), Arc::new(|| {}));
        for start in [1000, 1020, 1040] {
            pcm.try_send(lone_chunk(0, start)).unwrap();
        }
        let epoch = bump_epoch(&shared.epoch, 0);
        assert_eq!(epoch, 1);
        pcm.try_send(lone_chunk(epoch, 900)).unwrap();
        assert_eq!(source.by_ref().take(SILENCE_SAMPLES * 2).filter(|sample| *sample > 0.0).count(), 2);
        assert_eq!(shared.position_ms.load(Relaxed), 900);
    }

    #[test]
    fn a_recovery_never_overrides_a_newer_seek_or_load() {
        let epoch = AtomicU64::new(7);
        assert_eq!(bump_epoch(&epoch, 6), 7);
        assert_eq!(epoch.load(Relaxed), 7);
        assert_eq!(bump_epoch(&epoch, 7), 8);
        assert_eq!(epoch.load(Relaxed), 8);
    }

    #[test]
    fn recovery_attempts_are_bounded_and_reset_after_playing_on() {
        let mut recovery = Recovery::new();
        assert!((0..LOAD_RETRIES).all(|_| recovery.begin(10_000)));
        assert!(!recovery.begin(10_000));
        recovery.played(10_000 + RECOVERED_AFTER_MS - 1);
        assert!(!recovery.begin(10_000));
        recovery.played(10_000 + RECOVERED_AFTER_MS);
        assert!(recovery.begin(20_000));
    }

    #[test]
    fn a_stream_is_cancelled_by_its_own_flag_or_its_owner_not_by_other_tracks() {
        let generation = Arc::new(AtomicU64::new(1));
        let gate: Gate = {
            let generation = generation.clone();
            Arc::new(move || generation.load(Relaxed) == 1)
        };
        let (first, second) = (StreamState::new(gate.clone()), StreamState::new(gate));
        assert!(first.live() && second.live());
        first.cancelled.store(true, Relaxed);
        assert!(!first.live() && second.live());
        generation.store(2, Relaxed);
        assert!(!second.live());
    }

    fn idle_fetch(bytes: &[u8], len: u64, state: Arc<StreamState>) -> Arc<Fetch> {
        Arc::new(Fetch {
            failed_hosts: FailedHosts::default(),
            window: Mutex::new(Window {
                pieces: (!bytes.is_empty()).then(|| (0, bytes.to_vec())).into_iter().collect(),
                reader: 0,
            }),
            changed: Condvar::new(),
            len,
            usual_len: len,
            failed: AtomicBool::new(false),
            state,
            shelf: None,
            aside: Mutex::default(),
        })
    }

    fn loaded(fetch: &Fetch) -> Vec<u8> {
        fetch.window.lock().unwrap().pieces.values().flatten().copied().collect()
    }

    fn reader_of(fetch: &Arc<Fetch>) -> Reader {
        Reader {
            fetch: fetch.clone(),
            at: 0,
            seekable: Arc::default(),
        }
    }

    fn shelved_fetch(songs: &Arc<Songs>, label: Label, len: u64, state: Arc<StreamState>) -> Arc<Fetch> {
        let mut fetch = Arc::into_inner(idle_fetch(b"", len, state)).unwrap();
        fetch.shelf = Some((songs.clone(), label.video_id.clone(), label.quality));
        fetch.aside = Mutex::new(songs.save(label).map_or(Aside::Nowhere, Aside::Growing));
        Arc::new(fetch)
    }

    #[test]
    fn a_song_being_kept_needs_little_memory_and_going_back_asks_for_nothing() {
        let (bytes, state) = four_minutes();
        let songs = Arc::new(Songs::in_folder(crate::songs::folder_for_tests("aside"), 100_000_000));
        let label = Label {
            video_id: "a".to_owned(),
            quality: ytm::FULL_QUALITY,
            opus: true,
            len: bytes.len() as u64,
            duration_ms: 240_000,
            gain: 1.0,
        };
        let fetch = shelved_fetch(&songs, label, bytes.len() as u64, state);
        let asked = Asked::default();
        let (worker, source, log) = (fetch.clone(), bytes.clone(), asked.clone());
        let download = std::thread::spawn(move || {
            let get = |_: &str, from, to| {
                log.lock().unwrap().push((from, to));
                served(&source, from, to)
            };
            worker.download("song".to_owned(), get, || None, Renewals::new(NO_BACKOFF))
        });
        let mut reader = reader_of(&fetch);
        let mut read = |from: usize, len: usize| {
            reader.seek(SeekFrom::Start(from as u64)).unwrap();
            let mut heard = vec![0; len];
            reader.read_exact(&mut heard).unwrap();
            assert!(heard == bytes[from..from + len]);
            assert!(fetch.window.lock().unwrap().held() <= SMALL_WINDOW_BYTES + 2 * RANGE_BYTES);
        };
        let mega = 1024 * 1024;
        read(0, 2 * mega);
        full(&fetch);
        let before = asked.lock().unwrap().len();
        read(1000, mega);
        full(&fetch);
        assert_eq!(asked.lock().unwrap().len(), before);
        read(2 * mega - 77, bytes.len() - 2 * mega + 77);
        read(5, 3 * mega);
        assert_eq!(every_byte_once(&asked), bytes.len() as u64);
        assert!(songs.has("a", ytm::FULL_QUALITY));
        drop(reader);
        assert!(download.join().unwrap());
        assert_eq!(fetch.state.buffered.load(Relaxed), FULLY_BUFFERED);
    }

    const NO_BACKOFF: [Duration; 3] = [Duration::ZERO; 3];

    fn song_bytes(len: u64) -> Arc<Vec<u8>> {
        Arc::new((0..len).map(|at| (at % 251) as u8).collect())
    }

    fn served(bytes: &[u8], from: u64, to: u64) -> Result<io::Cursor<Vec<u8>>, Refusal> {
        Ok(io::Cursor::new(bytes[from as usize..=to as usize].to_vec()))
    }

    const PRIMARY: &str = "https://rr1---sn-local.googlevideo.com/videoplayback?mn=sn-local%2Csn-remote&fvip=5&sig=a%2Bb";
    const ALTERNATE: &str = "https://rr5---sn-remote.googlevideo.com/videoplayback?mn=sn-local%2Csn-remote&fvip=5&sig=a%2Bb";

    #[test]
    fn switching_audio_hosts_only_changes_the_googlevideo_hostname() {
        assert_eq!(alternate_audio_url(PRIMARY).unwrap().1, ALTERNATE);
        for (part, invalid) in [
            ("googlevideo.com", "googlevideo.com.example"),
            ("%2Csn-remote", ""),
            ("sn-remote", "sn-bad.example"),
            ("sn-remote", "sn-bad%2Fpath"),
            ("sn-local%2C", "%2C"),
            ("fvip=5", "fvip=5@evil"),
            ("fvip=5", "fvip="),
            ("fvip=5", ""),
        ] {
            assert!(alternate_audio_url(&PRIMARY.replace(part, invalid)).is_none());
        }
    }

    #[test]
    fn a_dead_host_is_skipped_on_renewal_and_following_songs_until_it_recovers() {
        let fetch = idle_fetch(b"", 4, StreamState::new(Arc::new(|| true)));
        let fresh = format!("{PRIMARY}&fresh=1");
        let mut asked = Vec::new();
        let get = |url: &str, from, to| {
            asked.push((url.to_owned(), from));
            match asked.len() {
                1 => Err(Refusal::Unreachable),
                2 => served(b"song", from, 1),
                3 => Err(Refusal::DeadLink),
                _ => served(b"song", from, to),
            }
        };
        assert!(fetch.download(PRIMARY.to_owned(), get, || Some(fresh.clone()), Renewals::new(NO_BACKOFF)));
        assert_eq!(
            asked,
            [
                (PRIMARY.to_owned(), 0),
                (ALTERNATE.to_owned(), 0),
                (ALTERNATE.to_owned(), 2),
                (format!("{ALTERNATE}&fresh=1"), 2),
            ]
        );
        let hosts = &fetch.failed_hosts;
        assert_eq!(AudioRoute::new(PRIMARY.to_owned(), hosts).url(), ALTERNATE);
        *hosts.lock().unwrap().values_mut().next().unwrap() = Instant::now();
        assert_eq!(AudioRoute::new(PRIMARY.to_owned(), hosts).url(), PRIMARY);
    }

    #[test]
    fn a_silent_alternate_falls_back_to_the_primary_during_playback() {
        let fetch = idle_fetch(b"so", 4, StreamState::new(Arc::new(|| true)));
        fetch.state.playable.store(true, Relaxed);
        fetch
            .failed_hosts
            .lock()
            .unwrap()
            .insert("rr1---sn-local.googlevideo.com".to_owned(), Instant::now() + HOST_RETRY_AFTER);
        let mut asked = Vec::new();
        let get = |url: &str, from, to| {
            asked.push((url.to_owned(), from));
            if url == ALTERNATE {
                Ok(io::Cursor::new(Vec::new()))
            } else {
                served(b"song", from, to)
            }
        };
        assert!(fetch.download(PRIMARY.to_owned(), get, || panic!(), Renewals::new(NO_BACKOFF)));
        assert_eq!(asked, [(ALTERNATE.to_owned(), 2), (PRIMARY.to_owned(), 2)]);
        assert!(fetch.failed_hosts.lock().unwrap().is_empty());
    }

    #[test]
    fn two_unreachable_hosts_cannot_retry_forever() {
        let fetch = idle_fetch(b"", 4, StreamState::new(Arc::new(|| true)));
        let mut requests = 0;
        let get = |_: &str, _, _| {
            requests += 1;
            assert!(requests <= 8);
            Err::<io::Empty, _>(Refusal::Unreachable)
        };
        assert!(!fetch.download(PRIMARY.to_owned(), get, || Some(PRIMARY.to_owned()), Renewals::new(NO_BACKOFF)));
        assert_eq!((requests, fetch.state.renewed.load(Relaxed)), (8, 3));
    }

    #[test]
    fn a_silent_audio_server_is_replaced_and_a_slow_response_can_keep_progressing() {
        use std::io::{BufRead, BufReader, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let respond = |path: &str| {
                let (mut socket, _) = server.accept().unwrap();
                let mut lines = BufReader::new(&socket).lines().map(Result::unwrap);
                assert_eq!(lines.next().unwrap(), format!("GET /{path} HTTP/1.1"));
                assert!(lines.any(|line| line.is_empty()));
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\n").unwrap();
                socket
            };
            let _silent = respond("old");
            let mut slow = respond("fresh");
            for byte in b"abcdefgh" {
                slow.write_all(&[*byte]).unwrap();
                std::thread::sleep(Duration::from_millis(25));
            }
        });
        let fetch = idle_fetch(b"", 8, StreamState::new(Arc::new(|| true)));
        let get = |path: &str, _, _| {
            Fetch::audio_agent(Duration::from_millis(125))
                .get(&format!("{url}/{path}"))
                .call()
                .map(|response| response.into_reader())
                .map_err(refusal)
        };
        assert!(fetch.download("old".to_owned(), get, || Some("fresh".to_owned()), Renewals::new(NO_BACKOFF)));
        worker.join().unwrap();
        assert_eq!(fetch.state.renewed.load(Relaxed), 1);
        assert_eq!(loaded(&fetch), b"abcdefgh");
    }

    #[test]
    fn empty_or_unreachable_first_ranges_need_a_new_link() {
        for unreachable in [false, true] {
            let fetch = idle_fetch(b"", 4, StreamState::new(Arc::new(|| true)));
            let get = |url: &str, from, to| match url {
                "old" if unreachable => Err(Refusal::Unreachable),
                "old" => Ok(io::Cursor::new(Vec::new())),
                "fresh" => served(b"song", from, to),
                _ => unreachable!(),
            };
            assert!(fetch.download("old".to_owned(), get, || Some("fresh".to_owned()), Renewals::new(NO_BACKOFF)));
            assert_eq!(fetch.state.renewed.load(Relaxed), 1);
        }
    }

    #[test]
    fn a_link_that_dies_after_the_first_megabyte_is_replaced_without_losing_a_byte() {
        let bytes = song_bytes(3 * RANGE_BYTES + 5);
        let fetch = idle_fetch(b"", bytes.len() as u64, StreamState::new(Arc::new(|| true)));
        let mut asked = Vec::new();
        let get = |url: &str, from, to| {
            asked.push((url.to_owned(), from));
            if url == "old" && from >= RANGE_BYTES {
                Err(Refusal::DeadLink)
            } else {
                served(&bytes, from, to)
            }
        };
        assert!(fetch.download("old".to_owned(), get, || Some("new".to_owned()), Renewals::new(NO_BACKOFF)));
        assert!(loaded(&fetch) == *bytes);
        assert_eq!(fetch.state.renewed.load(Relaxed), 1);
        assert_eq!(asked[1..3], [("old".to_owned(), RANGE_BYTES), ("new".to_owned(), RANGE_BYTES)]);
    }

    #[test]
    fn a_long_song_keeps_its_bytes_exact_across_new_links_and_a_far_seek() {
        let bytes = song_bytes(WINDOW_BYTES + 2 * RANGE_BYTES);
        let fetch = idle_fetch(b"", bytes.len() as u64, StreamState::new(Arc::new(|| true)));
        let (worker, served_bytes) = (fetch.clone(), bytes.clone());
        let download = std::thread::spawn(move || {
            let get = |url: &str, from, to| {
                let alive_until = match url {
                    "first" => RANGE_BYTES,
                    "second" => WINDOW_BYTES,
                    _ => u64::MAX,
                };
                if from >= alive_until {
                    Err(Refusal::DeadLink)
                } else {
                    served(&served_bytes, from, to)
                }
            };
            let mut links = ["second", "third"].into_iter().map(str::to_owned);
            worker.download("first".to_owned(), get, move || links.next(), Renewals::new(NO_BACKOFF))
        });
        let mut reader = Reader {
            fetch: fetch.clone(),
            at: 0,
            seekable: Arc::default(),
        };
        let mut head = vec![0; 2 * RANGE_BYTES as usize];
        reader.read_exact(&mut head).unwrap();
        assert!(head == bytes[..head.len()]);
        let far = WINDOW_BYTES + RANGE_BYTES;
        reader.seek(SeekFrom::Start(far)).unwrap();
        let mut tail = Vec::new();
        reader.read_to_end(&mut tail).unwrap();
        assert!(tail == bytes[far as usize..]);
        assert_eq!(fetch.state.renewed.load(Relaxed), 2);
        drop(reader);
        assert!(download.join().unwrap());
    }

    type Asked = Arc<Mutex<Vec<(u64, u64)>>>;

    fn four_minutes() -> (Arc<Vec<u8>>, Arc<StreamState>) {
        let state = StreamState::new(Arc::new(|| true));
        state.duration_ms.store(240_000, Relaxed);
        state.playable.store(true, Relaxed);
        (song_bytes(240 * USUAL_BYTES_PER_SECOND), state)
    }

    fn streaming(bytes: &Arc<Vec<u8>>, state: Arc<StreamState>, online: Arc<AtomicBool>) -> (Arc<Fetch>, Asked) {
        let fetch = idle_fetch(b"", bytes.len() as u64, state);
        let asked = Asked::default();
        let (worker, bytes, log) = (fetch.clone(), bytes.clone(), asked.clone());
        std::thread::spawn(move || {
            let get = |_: &str, from, to| {
                if online.load(Relaxed) {
                    log.lock().unwrap().push((from, to));
                    served(&bytes, from, to)
                } else {
                    Err(Refusal::Unreachable)
                }
            };
            let complete = worker.download("song".to_owned(), get, || None, Renewals::new(NO_BACKOFF));
            worker.failed.store(!complete, Relaxed);
            worker.changed.notify_all();
        });
        (fetch, asked)
    }

    fn full(fetch: &Fetch) {
        until("the read-ahead is full", || !fetch.state.filling.load(Acquire));
    }

    fn every_byte_once(asked: &Asked) -> u64 {
        let mut ranges = asked.lock().unwrap().clone();
        ranges.sort_unstable();
        assert!(ranges.windows(2).all(|pair| pair[0].1 < pair[1].0), "{ranges:?}");
        assert!(ranges.iter().all(|(from, to)| to - from < RANGE_BYTES));
        ranges.iter().map(|(from, to)| to - from + 1).sum()
    }

    #[test]
    fn read_ahead_is_ninety_seconds_or_thirty_with_the_saver_and_twenty_for_an_opening() {
        assert_eq!((ahead_seconds(false, false), ahead_seconds(false, true)), (90, 30));
        assert_eq!((ahead_seconds(true, false), ahead_seconds(true, true)), (20, 20));
        let opening = StreamState::of_opening(Arc::new(|| true));
        assert_eq!(opening.ahead_bytes(1), 20 * USUAL_BYTES_PER_SECOND);
        opening.duration_ms.store(200_000, Relaxed);
        assert_eq!(opening.ahead_bytes(1_000_000), 100_000);
    }

    #[test]
    fn a_skipped_song_only_cost_its_read_ahead_and_a_pause_costs_nothing_more() {
        let (bytes, state) = four_minutes();
        let (fetch, asked) = streaming(&bytes, state, Arc::new(AtomicBool::new(true)));
        full(&fetch);
        let ahead = 90 * USUAL_BYTES_PER_SECOND;
        let before = every_byte_once(&asked);
        assert!((ahead..ahead + RANGE_BYTES).contains(&before), "{before}");
        std::thread::sleep(Duration::from_millis(1_500));
        assert_eq!(every_byte_once(&asked), before);
        assert!(fetch.state.buffered.load(Relaxed) < FULLY_BUFFERED);

        let mut reader = reader_of(&fetch);
        let mut resumed = vec![0; before as usize];
        let pressed = Instant::now();
        reader.read_exact(&mut resumed[..64 * 1024]).unwrap();
        assert!(pressed.elapsed() < Duration::from_millis(100));
        reader.read_exact(&mut resumed[64 * 1024..]).unwrap();
        assert!(resumed == bytes[..before as usize]);
        reader.read_to_end(&mut resumed).unwrap();
        assert!(resumed == *bytes);
        assert_eq!(every_byte_once(&asked), bytes.len() as u64);
        assert_eq!(fetch.state.buffered.load(Relaxed), FULLY_BUFFERED);
    }

    #[test]
    fn a_jump_ahead_skips_the_middle_and_jumping_back_loads_nothing_twice() {
        let (bytes, state) = four_minutes();
        let (fetch, asked) = streaming(&bytes, state, Arc::new(AtomicBool::new(true)));
        full(&fetch);
        let mut reader = reader_of(&fetch);
        let mut heard = vec![0; 1000];
        let far = 200 * USUAL_BYTES_PER_SECOND + 77;
        reader.seek(SeekFrom::Start(far)).unwrap();
        reader.read_exact(&mut heard).unwrap();
        assert!(heard == bytes[far as usize..far as usize + 1000]);
        until("the end is loaded", || fetch.state.buffered.load(Relaxed) == FULLY_BUFFERED);
        full(&fetch);
        let used = every_byte_once(&asked);
        assert!(used < 135 * USUAL_BYTES_PER_SECOND + RANGE_BYTES, "{used}");
        reader.seek(SeekFrom::Start(500)).unwrap();
        reader.read_exact(&mut heard).unwrap();
        assert!(heard == bytes[500..1500]);
        full(&fetch);
        assert_eq!(every_byte_once(&asked), used);
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).unwrap();
        assert!(rest == bytes[1500..]);
        assert_eq!(every_byte_once(&asked), bytes.len() as u64);
    }

    #[test]
    fn a_ten_second_signal_drop_is_never_heard() {
        let (bytes, state) = four_minutes();
        state.opening.store(true, Relaxed);
        let online = Arc::new(AtomicBool::new(true));
        let (fetch, asked) = streaming(&bytes, state, online.clone());
        full(&fetch);
        online.store(false, Relaxed);
        let mut reader = reader_of(&fetch);
        let mut heard = vec![0; USUAL_BYTES_PER_SECOND as usize];
        let mut played = Vec::new();
        for second in 0..40 {
            if second == 10 {
                online.store(true, Relaxed);
            }
            let asked_at = Instant::now();
            reader.read_exact(&mut heard).unwrap();
            assert!(asked_at.elapsed() < Duration::from_millis(100), "waited at {second} s");
            played.extend_from_slice(&heard);
            std::thread::sleep(Duration::from_millis(if second < 13 { 1000 } else { 20 }));
        }
        assert!(played == bytes[..played.len()]);
        every_byte_once(&asked);
        assert!(!fetch.failed.load(Relaxed));
    }

    #[test]
    fn a_connection_that_never_returns_still_ends_in_an_error() {
        let (bytes, state) = four_minutes();
        let (fetch, _) = streaming(&bytes, state, Arc::new(AtomicBool::new(false)));
        let failed = reader_of(&fetch).read(&mut [0; 10]);
        assert!(failed.is_err() && fetch.failed.load(Relaxed));
    }

    #[test]
    fn a_very_long_mix_never_holds_more_than_its_window() {
        let mut window = Window::default();
        let ahead = 90 * USUAL_BYTES_PER_SECOND;
        for piece in 0..200 {
            window.reader = (piece * RANGE_BYTES).saturating_sub(ahead);
            window.make_room(ahead, WINDOW_BYTES);
            window.add(piece * RANGE_BYTES, &vec![1; RANGE_BYTES as usize]);
            assert!(window.held() <= WINDOW_BYTES);
            assert!(window.piece_at(window.reader).is_some());
            assert_eq!(window.loaded_until(window.reader), (piece + 1) * RANGE_BYTES);
        }
        assert!(window.piece_at(window.reader - KEPT_BEHIND).is_some());
    }

    #[test]
    fn a_crossfade_waits_for_the_opening_of_the_next_song_and_never_leaves_a_gap() {
        for opening_loaded in [false, true] {
            let songs = [("a", Song::level(0.5, 1000, 700)), ("b", Song::level(0.25, 1000, 40_000))];
            let shelf = Shelf::with(&songs);
            shelf.load_only("b", if opening_loaded { 400 } else { 300 });
            let player = player(&shelf, || {});
            player.set_crossfade(Duration::from_millis(200));
            let mut listener = Listener::of(&player);
            player.load("a");
            player.pretend_to_play();
            player.plan_next(Some(("b", 1)));
            listener.prepared();
            let alone = listener.hear(LEAD + 2 * 500);
            assert!(alone[LEAD..].iter().all(|sample| *sample == 0.5));
            let joined = listener.hear(2 * 260);
            assert_eq!(player.take_committed(), Some(1));
            assert!(joined.iter().all(|sample| (0.24..0.57).contains(sample)));
            let plain_end = joined[..2 * 200].iter().all(|sample| *sample == 0.5);
            assert_eq!(plain_end, !opening_loaded);
        }
    }

    #[test]
    fn a_crossfade_waits_for_the_end_of_the_song_that_is_playing() {
        let shelf = Shelf::with(&[("a", Song::level(0.5, 1000, 700)), ("b", Song::level(0.25, 1000, 1500))]);
        shelf.load_only("a", 900);
        let player = player(&shelf, || {});
        player.set_crossfade(Duration::from_millis(200));
        let mut listener = Listener::of(&player);
        player.load("a");
        player.pretend_to_play();
        player.plan_next(Some(("b", 1)));
        listener.prepared();
        let heard = listener.hear(LEAD + 2 * 700);
        assert!(heard[LEAD..].iter().all(|sample| *sample == 0.5));
        assert!(listener.hear(100).iter().all(|sample| *sample == 0.25));
    }

    const TONE: &[u8] = include_bytes!("../assets/tests/tone.webm");

    fn keeping(name: &str) -> (YouTube, Arc<Songs>) {
        let songs = Arc::new(Songs::in_folder(crate::songs::folder_for_tests(name), 1_000_000));
        let urls = Urls {
            songs: Some(songs.clone()),
            ..Urls::default()
        };
        let yt = Arc::new(ytm::Client::new("nobody is asked".to_owned()));
        (YouTube { yt, urls }, songs)
    }

    fn keep_tone(songs: &Arc<Songs>, id: &str, quality: u8, bytes: &[u8]) {
        let label = Label {
            video_id: id.to_owned(),
            quality,
            opus: true,
            len: bytes.len() as u64,
            duration_ms: 2000,
            gain: 0.5,
        };
        assert!(songs.save(label).unwrap().write(0, bytes).is_none());
    }

    fn state_of_anything() -> Arc<StreamState> {
        StreamState::new(Arc::new(|| true))
    }

    #[test]
    fn a_saved_song_plays_and_seeks_from_disk_without_a_link_or_a_download() {
        let (streams, songs) = keeping("replay");
        keep_tone(&songs, "a", ytm::quality_of(251), TONE);
        assert!(streams.cached("a") && !streams.cached("b"));
        let mut track = streams.open("a", 5, &(Arc::new(|| true) as Gate)).ok().flatten().unwrap();
        assert!(track.saved && track.state.opening_loaded() && !track.state.filling.load(Relaxed));
        assert_eq!((track.gain, track.state.duration_ms.load(Relaxed)), (0.5, 2000));
        let (mut frames, mut peak) = (0, 0f32);
        while let Some(chunk) = track.next_chunk(0).unwrap() {
            frames += chunk.samples.len() / chunk.channels as usize;
            peak = chunk.samples.iter().fold(peak, |peak, sample| peak.max(sample.abs()));
        }
        assert!((95_000..98_000).contains(&frames) && peak > 0.05, "{frames} {peak}");
        track.seek(1500).unwrap();
        assert_eq!(track.next_chunk(0).unwrap().unwrap().start_ms, 1500);
    }

    #[test]
    fn a_small_saved_song_is_not_used_at_full_quality_unless_nothing_else_works() {
        let (streams, songs) = keeping("small");
        keep_tone(&songs, "a", ytm::quality_of(250), TONE);
        assert!(Track::replay(&streams.urls, "a", ytm::FULL_QUALITY, 5, &state_of_anything).is_none());
        assert!(Track::replay(&streams.urls, "a", 0, 5, &state_of_anything).is_some());
        assert!(songs.has("a", 1));
        assert!(
            [251, 140, 250, 249]
                .map(ytm::quality_of)
                .is_sorted_by(|better, worse| better > worse)
        );
    }

    #[test]
    fn a_saved_song_that_does_not_open_is_thrown_away() {
        let (streams, songs) = keeping("unreadable");
        keep_tone(&songs, "a", ytm::quality_of(251), &[9; 3000]);
        assert!(Track::replay(&streams.urls, "a", 0, 5, &state_of_anything).is_none());
        assert!(songs.nothing_to_clear() && !streams.cached("a"));
    }

    #[test]
    fn a_saved_song_that_is_damaged_inside_is_noticed_while_playing() {
        let (streams, songs) = keeping("damaged-inside");
        let play = |bytes: &[u8], duration_ms: u64| {
            let label = Label {
                video_id: "a".to_owned(),
                quality: ytm::quality_of(251),
                opus: true,
                len: bytes.len() as u64,
                duration_ms,
                gain: 1.0,
            };
            songs.remove("a");
            assert!(songs.save(label).unwrap().write(0, bytes).is_none());
            let mut track = Track::replay(&streams.urls, "a", 0, 5, &state_of_anything).unwrap();
            loop {
                match track.next_chunk(0) {
                    Ok(Some(_)) => {}
                    Ok(None) => return true,
                    Err(_) => return false,
                }
            }
        };
        assert!(play(TONE, 2_000));
        assert!(!play(&TONE[..TONE.len() / 2], 60_000));
        let mut scrambled = TONE.to_vec();
        let from = scrambled.len() / 3;
        for (at, byte) in scrambled[from..].iter_mut().enumerate() {
            *byte = (at as u32).wrapping_mul(2_654_435_761).to_be_bytes()[0];
        }
        assert!(!play(&scrambled, 20_000));
    }

    struct SomeSaved(YouTube, Arc<Shelf>);

    impl Streams for SomeSaved {
        fn open(&self, video_id: &str, generation: u64, gate: &Gate) -> Result<Option<Track>, ytm::StreamError> {
            let state = || StreamState::new(gate.clone());
            match Track::replay(&self.0.urls, video_id, 0, generation, &state) {
                Some(track) => Ok(Some(track)),
                None => self.1.open(video_id, generation, gate),
            }
        }

        fn cached(&self, _: &str) -> bool {
            true
        }

        fn warm(&self, _: &str, _: &dyn Fn() -> bool) {}

        fn forget(&self, _: &str) {}

        fn discard_saved(&self, video_id: &str) {
            self.0.discard_saved(video_id);
        }
    }

    fn with_a_saved_song(name: &str, bytes: &[u8], duration_ms: u64) -> (Player, Listener, Arc<Songs>) {
        let (streams, songs) = keeping(name);
        let label = Label {
            video_id: "saved".to_owned(),
            quality: ytm::quality_of(251),
            opus: true,
            len: bytes.len() as u64,
            duration_ms,
            gain: 1.0,
        };
        assert!(songs.save(label).unwrap().write(0, bytes).is_none());
        let shelf = Shelf::with(&[
            ("streamed", Song::level(0.3, 48_000, 96_000)),
            ("saved", Song::level(0.3, 48_000, 48_000 * 60)),
        ]);
        let player = Player::with_streams(Arc::new(SomeSaved(streams, shelf)), Arc::new(|| {}));
        let listener = Listener::of(&player);
        (player, listener, songs)
    }

    #[test]
    fn saved_and_streamed_songs_follow_each_other_without_a_gap() {
        for (order, crossfade_ms) in [
            ("saved streamed", 0),
            ("streamed saved", 0),
            ("saved streamed", 400),
            ("streamed saved", 400),
        ] {
            let (player, mut listener, _) = with_a_saved_song("follow", TONE, 2_000);
            let (first, second) = order.split_once(' ').unwrap();
            player.set_crossfade(Duration::from_millis(crossfade_ms));
            player.load(first);
            player.pretend_to_play();
            player.plan_next(Some((second, 1)));
            let mut heard = hear_steadily(&mut listener, 19_200);
            until("the next song is ready", || listener.prefix_ms().is_some());
            heard.extend(hear_steadily(&mut listener, 96_000));
            assert_eq!(player.take_committed(), Some(1), "{order} {crossfade_ms}");
            let from = heard.iter().position(|sample| sample.abs() > 0.01).unwrap() + 4_800;
            let mut quiet = 0;
            for (at, sample) in heard.iter().enumerate().skip(from) {
                quiet = if sample.abs() < 0.002 { quiet + 1 } else { 0 };
                assert!(quiet < 480, "{order} {crossfade_ms}: silent at {at}");
            }
        }
    }

    #[test]
    fn random_presses_never_leave_the_player_stuck() {
        for (seed, crossfade_ms, dj) in [(11_u32, 0, false), (23, 600, false), (47, 0, true)] {
            let (player, mut listener, _) = with_a_saved_song("presses", TONE, 2_000);
            player.set_crossfade(Duration::from_millis(crossfade_ms));
            player.set_dj(if dj { Duration::from_secs(10) } else { Duration::ZERO });
            player.load("streamed");
            player.pretend_to_play();
            let mut state = seed;
            let mut roll = |sides: u32| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 16) % sides
            };
            for _ in 0..400 {
                let song = if roll(2) == 0 { "streamed" } else { "saved" };
                match roll(8) {
                    0 => player.load(song),
                    1 => player.seek(u64::from(roll(2_400))),
                    2 => player.plan_next(Some((song, 1))),
                    3 => drop(player.withdraw_next()),
                    4 => player.shared.set_paused(roll(2) == 0),
                    5 => listener.reconnect(),
                    _ => {
                        let heard = listener.hear(roll(9_000) as usize * 2);
                        assert!(heard.iter().all(|sample| sample.is_finite() && sample.abs() <= 1.5));
                    }
                }
                let _ = (player.take_committed(), player.take_ended());
            }
            player.withdraw_next();
            player.shared.set_paused(false);
            player.load("streamed");
            until("music plays again", || listener.hear(960).contains(&0.3));
            assert!(!player.failed() && player.take_error().is_none());
        }
    }

    #[test]
    fn a_damaged_saved_song_is_thrown_away_and_carries_on_from_the_stream() {
        let (player, mut listener, songs) = with_a_saved_song("carry-on", &TONE[..TONE.len() / 2], 60_000);
        player.load("saved");
        player.pretend_to_play();
        until("the stream takes over", || {
            let heard = listener.hear(1_920);
            heard.iter().all(|sample| *sample == 0.3)
        });
        assert!(songs.nothing_to_clear() && !player.failed());
        assert!((200..2_000).contains(&player.position_ms()), "{}", player.position_ms());
    }

    #[test]
    fn a_song_is_saved_after_playing_through_and_not_after_a_skip() {
        for played_through in [false, true] {
            let (bytes, state) = four_minutes();
            let songs = Arc::new(Songs::in_folder(
                crate::songs::folder_for_tests(if played_through { "through" } else { "skip" }),
                40_000_000,
            ));
            let label = Label {
                video_id: "a".to_owned(),
                quality: ytm::quality_of(251),
                opus: true,
                len: bytes.len() as u64,
                duration_ms: 240_000,
                gain: 1.0,
            };
            let fetch = shelved_fetch(&songs, label, bytes.len() as u64, state);
            let (worker, source) = (fetch.clone(), bytes.clone());
            let download = std::thread::spawn(move || {
                let get = |_: &str, from, to| served(&source, from, to);
                worker.download("song".to_owned(), get, || None, Renewals::new(NO_BACKOFF))
            });
            let mut reader = reader_of(&fetch);
            let mut heard = vec![0; if played_through { bytes.len() } else { 90_000 }];
            reader.read_exact(&mut heard).unwrap();
            full(&fetch);
            drop(reader);
            assert!(download.join().unwrap());
            drop(fetch);
            assert_eq!(songs.has("a", ytm::FULL_QUALITY), played_through);
            if let Some((_, mut recording)) = songs.find("a", 0) {
                let mut saved = Vec::new();
                recording.read_to_end(&mut saved).unwrap();
                assert!(saved == *bytes);
            }
            assert_eq!(songs.nothing_to_clear(), !played_through);
        }
    }

    #[test]
    fn only_the_same_format_with_the_same_length_continues_a_song() {
        let stream = |itag, len, fallback| ytm::Stream {
            url: format!("{itag}-{len}"),
            itag,
            len,
            usual_len: len,
            duration_ms: 0,
            opus: itag == 251,
            gain: 1.0,
            visitor: String::new(),
            fallback,
        };
        let fresh = stream(251, 100, Some(Box::new(stream(140, 90, None))));
        let url = |itag, len| same_audio(&fresh, itag, len).map(|fresh| fresh.url.as_str());
        assert_eq!(url(251, 100), Some("251-100"));
        assert_eq!(url(140, 90), Some("140-90"));
        assert_eq!((url(251, 101), url(251, 90), url(250, 100)), (None, None, None));
    }

    #[test]
    fn a_different_new_stream_gives_up_at_once_so_the_song_is_reopened() {
        let fetch = idle_fetch(b"", 8, StreamState::new(Arc::new(|| true)));
        let mut requests = 0;
        let get = |_: &str, _, _| {
            requests += 1;
            Err::<io::Empty, _>(Refusal::DeadLink)
        };
        let slow = [Duration::ZERO, Duration::from_secs(60), Duration::from_secs(60)];
        assert!(!fetch.download("old".to_owned(), get, || None, Renewals::new(slow)));
        assert_eq!((requests, fetch.state.renewed.load(Relaxed)), (1, 0));
    }

    #[test]
    fn new_links_are_limited_to_three_a_minute() {
        let fetch = idle_fetch(b"", 8, StreamState::new(Arc::new(|| true)));
        let (mut requests, mut renewals) = (0, 0);
        let get = |_: &str, _, _| {
            requests += 1;
            Err::<io::Empty, _>(Refusal::DeadLink)
        };
        let renew = || {
            renewals += 1;
            Some("new".to_owned())
        };
        assert!(!fetch.download("old".to_owned(), get, renew, Renewals::new(NO_BACKOFF)));
        assert_eq!((requests, renewals), (4, 3));
        let mut limit = Renewals::new(RENEWAL_BACKOFF);
        let start = Instant::now();
        let allowed = [0, 1, 2, 3].map(|second| limit.allow(start + Duration::from_secs(second)));
        assert_eq!(
            allowed,
            [Some(RENEWAL_BACKOFF[0]), Some(RENEWAL_BACKOFF[1]), Some(RENEWAL_BACKOFF[2]), None]
        );
        assert_eq!(limit.allow(start + RENEWAL_WINDOW), Some(RENEWAL_BACKOFF[2]));
    }

    #[test]
    fn a_song_dropped_while_getting_a_new_link_asks_for_nothing_more() {
        for cancel_while_waiting in [false, true] {
            let state = StreamState::new(Arc::new(|| true));
            let fetch = idle_fetch(b"", 8, state.clone());
            let (mut requests, mut renewals) = (0, 0);
            let get = |_: &str, _, _| {
                requests += 1;
                if cancel_while_waiting {
                    state.cancelled.store(true, Relaxed);
                }
                Err::<io::Empty, _>(Refusal::DeadLink)
            };
            let renew = || {
                renewals += 1;
                state.cancelled.store(true, Relaxed);
                Some("new".to_owned())
            };
            let slow = [Duration::from_secs(60); 3];
            let backoff = if cancel_while_waiting { slow } else { NO_BACKOFF };
            assert!(fetch.download("old".to_owned(), get, renew, Renewals::new(backoff)));
            assert_eq!((requests, renewals), (1, usize::from(!cancel_while_waiting)));
        }
    }

    #[test]
    fn only_forbidden_and_gone_mean_a_link_is_dead() {
        let answer = |code| refusal(ureq::Error::Status(code, ureq::Response::new(code, "Refused", "").unwrap()));
        assert_eq!([403, 410].map(answer), [Refusal::DeadLink, Refusal::DeadLink]);
        assert_eq!(
            [404, 429, 500, 503]
                .map(answer)
                .iter()
                .filter(|refused| **refused == Refusal::Unreachable)
                .count(),
            4
        );
    }

    #[test]
    fn reading_stops_with_an_error_once_the_stream_is_cancelled() {
        let state = StreamState::new(Arc::new(|| true));
        let mut reader = Reader {
            fetch: idle_fetch(b"abcd", 8, state.clone()),
            at: 0,
            seekable: Arc::default(),
        };
        let mut out = [0u8; 4];
        assert_eq!(reader.read(&mut out).unwrap(), 4);
        state.cancelled.store(true, Relaxed);
        assert!(reader.read(&mut out).is_err());
        assert_eq!(state.buffered.load(Relaxed), 0);
    }

    #[test]
    fn a_dropped_reader_cancels_only_its_own_stream() {
        let (first, second) = (StreamState::new(Arc::new(|| true)), StreamState::new(Arc::new(|| true)));
        let reader = Reader {
            fetch: idle_fetch(b"", 8, first.clone()),
            at: 0,
            seekable: Arc::default(),
        };
        drop(reader);
        assert!(!first.live() && second.live());
    }

    use std::sync::atomic::AtomicUsize;

    type LostNotice = Arc<dyn Fn() + Send + Sync>;

    #[derive(Clone, Default)]
    struct Fake {
        opens: Arc<AtomicUsize>,
        closes: Arc<AtomicUsize>,
        device: Arc<Mutex<Option<String>>>,
        lost: Arc<Mutex<Option<LostNotice>>>,
    }

    struct Held(Arc<AtomicUsize>);

    impl Drop for Held {
        fn drop(&mut self) {
            self.0.fetch_add(1, Relaxed);
        }
    }

    impl Backend for Fake {
        fn open(&mut self, lost: Arc<dyn Fn() + Send + Sync>) -> Option<(rodio::mixer::Mixer, Guard)> {
            self.opens.fetch_add(1, Relaxed);
            *self.lost.lock().unwrap() = Some(lost);
            Some((rodio::mixer::mixer(2, 44_100).0, Box::new(Held(self.closes.clone()))))
        }

        fn default_device(&mut self) -> Option<String> {
            self.device.lock().unwrap().clone()
        }
    }

    const QUICK: Timing = Timing {
        release_after: Duration::from_millis(80),
        poll: Duration::from_millis(20),
    };

    fn fake_output() -> (Output, Fake) {
        fake_output_with(QUICK)
    }

    fn fake_output_with(timing: Timing) -> (Output, Fake) {
        let fake = Fake::default();
        (Output::start(fake.clone(), timing, Arc::new(|| {})), fake)
    }

    fn next_event(output: &Output) -> Event {
        output.events.recv_timeout(Duration::from_secs(3)).expect("an output event")
    }

    fn opened(fake: &Fake) -> usize {
        fake.opens.load(Relaxed)
    }

    fn closed(fake: &Fake) -> usize {
        fake.closes.load(Relaxed)
    }

    #[test]
    fn the_output_is_released_after_the_pause_delay_and_not_before() {
        let (output, fake) = fake_output();
        assert_eq!(opened(&fake), 0);
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        let paused = Instant::now();
        output.orders.send(Order::Pause).unwrap();
        assert!(matches!(next_event(&output), Event::Closed));
        assert!(paused.elapsed() >= QUICK.release_after);
        assert_eq!((opened(&fake), closed(&fake)), (1, 1));
    }

    #[test]
    fn playing_again_before_the_delay_keeps_the_output() {
        let release_after = Duration::from_secs(1);
        let (output, fake) = fake_output_with(Timing { release_after, ..QUICK });
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        output.orders.send(Order::Pause).unwrap();
        std::thread::sleep(Duration::from_millis(40));
        output.orders.send(Order::Play).unwrap();
        std::thread::sleep(release_after + Duration::from_millis(250));
        assert_eq!((opened(&fake), closed(&fake)), (1, 0));
        assert!(output.events.try_recv().is_err());
    }

    #[test]
    fn a_device_change_while_released_waits_for_the_next_play() {
        let (output, fake) = fake_output();
        *fake.device.lock().unwrap() = Some("Speakers".to_owned());
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        output.orders.send(Order::Pause).unwrap();
        assert!(matches!(next_event(&output), Event::Closed));
        *fake.device.lock().unwrap() = Some("Headphones".to_owned());
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(opened(&fake), 1);
        assert!(output.events.try_recv().is_err());
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        assert_eq!(opened(&fake), 2);
    }

    #[test]
    fn a_device_change_while_playing_reopens_without_a_new_play() {
        let (output, fake) = fake_output();
        *fake.device.lock().unwrap() = Some("Speakers".to_owned());
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        *fake.device.lock().unwrap() = Some("Headphones".to_owned());
        assert!(matches!(next_event(&output), Event::Closed));
        assert!(matches!(next_event(&output), Event::Opened(_)));
        assert_eq!((opened(&fake), closed(&fake)), (2, 1));
    }

    #[test]
    fn a_lost_device_reopens_only_while_playing() {
        let (output, fake) = fake_output();
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        let lost = fake.lost.lock().unwrap().clone().unwrap();
        lost();
        assert!(matches!(next_event(&output), Event::Closed));
        assert!(matches!(next_event(&output), Event::Opened(_)));
        let lost = fake.lost.lock().unwrap().clone().unwrap();
        output.orders.send(Order::Pause).unwrap();
        lost();
        assert!(matches!(next_event(&output), Event::Closed));
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(opened(&fake), 2);
    }

    #[test]
    fn rapid_play_and_pause_open_the_output_once() {
        let (output, fake) = fake_output();
        for _ in 0..40 {
            output.orders.send(Order::Play).unwrap();
            output.orders.send(Order::Pause).unwrap();
        }
        output.orders.send(Order::Play).unwrap();
        assert!(matches!(next_event(&output), Event::Opened(_)));
        output.orders.send(Order::Pause).unwrap();
        assert!(matches!(next_event(&output), Event::Closed));
        assert_eq!((opened(&fake), closed(&fake)), (1, 1));
    }

    #[test]
    fn the_player_shows_playing_at_once_and_connects_when_the_output_opens() {
        let yt = Arc::new(ytm::Client::new(String::new()));
        let mut player = Player::new(yt, || {});
        let fake = Fake::default();
        player.attach_output(fake.clone(), QUICK);
        assert!(player.paused());
        player.set_paused(false);
        assert!(!player.paused());
        let mut waited = 0;
        while player.sink.is_none() && waited < 300 {
            player.service();
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(player.sink.is_some() && !player.paused());
        player.set_paused(true);
        while player.sink.is_some() && waited < 600 {
            player.service();
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(player.sink.is_none() && player.paused());
        player.set_paused(false);
        assert!(!player.paused());
        while player.sink.is_none() && waited < 900 {
            player.service();
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(player.sink.is_some());
        assert_eq!(opened(&fake), 2);
    }

    #[test]
    fn a_released_output_resumes_at_the_exact_sample_with_a_soft_start() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let chunks: Chunks = Arc::new(Mutex::new(chunks));
        let ramp: Vec<f32> = (0..4_000).map(|n| n as f32 / 4_000.0).collect();
        pcm.try_send(Chunk {
            samples: ramp.clone(),
            ..lone_chunk(0, 500)
        })
        .unwrap();
        let mut first = PcmSource::new(chunks.clone(), shared.clone(), Arc::new(|| {}));
        let heard: Vec<f32> = first.by_ref().skip(SILENCE_SAMPLES).take(1_000).collect();
        assert_eq!(heard.len(), 1_000);
        drop(first);
        let mut second = PcmSource::new(chunks, shared, Arc::new(|| {}));
        let resumed: Vec<f32> = second.by_ref().take(3_000).collect();
        assert!(resumed[0] < 0.001);
        assert!(resumed[1] > resumed[0] && resumed[1] < ramp[1_001]);
        assert_eq!(resumed[2_999], ramp[3_999]);
    }

    #[test]
    fn audio_left_over_from_before_a_seek_is_not_resumed() {
        let shared = Arc::new(Shared::default());
        let (pcm, chunks) = mpsc::sync_channel(QUEUED_CHUNKS);
        let chunks: Chunks = Arc::new(Mutex::new(chunks));
        pcm.try_send(Chunk {
            samples: vec![0.5; 4_000],
            ..lone_chunk(0, 0)
        })
        .unwrap();
        let mut first = PcmSource::new(chunks.clone(), shared.clone(), Arc::new(|| {}));
        let _ = first.by_ref().take(SILENCE_SAMPLES + 10).count();
        drop(first);
        shared.epoch.fetch_add(1, Relaxed);
        let second = PcmSource::new(chunks, shared, Arc::new(|| {}));
        assert!(second.samples.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn a_cached_stream_is_not_preloaded_again() {
        let urls = Urls::default();
        assert!(!cached(&urls, "a"));
        let stream = ytm::Stream {
            url: String::new(),
            itag: 251,
            len: 1,
            usual_len: 0,
            duration_ms: 1,
            opus: true,
            gain: 1.0,
            visitor: String::new(),
            fallback: None,
        };
        urls.streams.lock().unwrap().insert("a".to_owned(), (Instant::now(), stream));
        assert!(cached(&urls, "a"));
    }
}
