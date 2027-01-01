use crate::cache::Store;
use crate::ytm;
use egui::{Color32, ColorImage};
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

const WORKERS: usize = 4;
const MAX_QUEUED_JOBS: usize = 32;
const MAX_FAILED: usize = 128;
const TINTS_KEPT: usize = 128;
const LARGEST: u32 = 1024;
const WORKER_STACK: usize = 512 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 6 * 1024 * 1024;
const RETRY_AFTER: Duration = Duration::from_secs(20);
const LARGER_WAIT: Duration = Duration::from_secs(3);
pub const FRUGAL_SIZE: u32 = 256;
const SIZES: [u32; 5] = [64, 128, 256, 512, 720];

type Sized = (String, u32);
type Job = (Sized, u64);
type Jobs = Arc<(Mutex<VecDeque<Job>>, Condvar)>;
type Decoded = Option<(image::RgbaImage, Color32)>;
type Pixels = SharedPixelBuffer<Rgb8Pixel>;
type Loaded = (Sized, Option<Option<(Pixels, Color32)>>);

enum Slot {
    Loading,
    Failed(Instant),
    Ready { pixels: Pixels, round: u64 },
}

#[derive(Default)]
struct Cache {
    slots: HashMap<Sized, Slot>,
    tints: VecDeque<(String, Color32)>,
    round: u64,
    frugal: bool,
    resting: bool,
}

fn bytes_of(pixels: &Pixels) -> usize {
    pixels.width() as usize * pixels.height() as usize * size_of::<Rgb8Pixel>()
}

impl Cache {
    fn bytes(&self) -> usize {
        let held = |slot: &Slot| match slot {
            Slot::Ready { pixels, .. } => bytes_of(pixels),
            _ => 0,
        };
        self.slots.values().map(held).sum()
    }

    fn another_size(&mut self, url: &str, px: u32) -> Option<slint::Image> {
        let round = self.round;
        let others = self.slots.iter_mut().filter(|((other, size), _)| other == url && *size != px);
        let ready = others.filter_map(|((_, size), slot)| match slot {
            Slot::Ready { pixels, round: seen } => Some((*size, pixels, seen)),
            _ => None,
        });
        ready.max_by_key(|(size, ..)| *size).map(|(_, pixels, seen)| {
            *seen = round;
            slint::Image::from_rgb8(pixels.clone())
        })
    }

    fn remember_tint(&mut self, url: &str, tint: Color32) {
        self.tints.retain(|(known, _)| known != url);
        self.tints.push_front((url.to_owned(), tint));
        self.tints.truncate(TINTS_KEPT);
    }

    fn follow_saver(&mut self, frugal: bool) {
        if std::mem::replace(&mut self.frugal, frugal) && !frugal {
            self.slots
                .retain(|(_, px), slot| !matches!(slot, Slot::Ready { .. } if *px > FRUGAL_SIZE));
        }
    }
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Art {
    cache: RefCell<Cache>,
    jobs: Jobs,
    closed: Arc<AtomicBool>,
    loaded: Receiver<Loaded>,
    disk: Option<Arc<Store>>,
}

impl Art {
    pub fn new(wake: impl Fn() + Send + Sync + 'static, agent: ureq::Agent, disk: Option<Arc<Store>>) -> Self {
        Self::start(Some((Arc::new(wake), agent, disk)))
    }

    #[cfg(test)]
    pub fn idle() -> Self {
        Self::start(None)
    }

    fn start(workers: Option<(Wake, ureq::Agent, Option<Arc<Store>>)>) -> Self {
        let jobs = Jobs::default();
        let closed = Arc::new(AtomicBool::new(false));
        let (sender, loaded) = mpsc::channel();
        let store = workers.as_ref().and_then(|(_, _, disk)| disk.clone());
        if let Some((wake, agent, disk)) = workers {
            if let Some(disk) = &disk {
                disk.prune_later();
            }
            for _ in 0..WORKERS {
                let (wake, agent, jobs, sender, closed) = (wake.clone(), agent.clone(), jobs.clone(), sender.clone(), closed.clone());
                let disk = disk.clone();
                let _ = std::thread::Builder::new()
                    .name("covers".into())
                    .stack_size(WORKER_STACK)
                    .spawn(move || work(wake, agent, disk, jobs, sender, closed));
            }
        }
        Self {
            cache: RefCell::default(),
            jobs,
            closed,
            loaded,
            disk: store,
        }
    }

    pub fn collect(&self) -> bool {
        let mut cache = self.cache.borrow_mut();
        cache.follow_saver(crate::plugins::frugal());
        let round = cache.round;
        let (mut arrived, mut failed) = (false, false);
        while let Ok((key, result)) = self.loaded.try_recv() {
            let asked = matches!(cache.slots.get(&key), Some(Slot::Loading));
            match result {
                None if asked => drop(cache.slots.remove(&key)),
                None => {}
                Some(None) => {
                    failed = true;
                    cache.slots.insert(key, Slot::Failed(Instant::now()));
                }
                Some(Some((pixels, tint))) => {
                    arrived = true;
                    cache.remember_tint(&key.0, tint);
                    if cache.resting {
                        cache.slots.remove(&key);
                    } else {
                        cache.slots.insert(key, Slot::Ready { pixels, round });
                    }
                }
            }
        }
        if failed {
            prune_failed(&mut cache);
        }
        arrived
    }

    pub fn waiting(&self) -> bool {
        self.cache.borrow().slots.values().any(|slot| matches!(slot, Slot::Loading))
    }

    pub fn next_round(&self) -> i32 {
        let mut cache = self.cache.borrow_mut();
        cache.round += 1;
        cache.round as i32
    }

    pub fn drop_unseen(&self) {
        let mut cache = self.cache.borrow_mut();
        let now = cache.round;
        cache
            .slots
            .retain(|_, slot| !matches!(slot, Slot::Ready { round, .. } if *round != now));
    }

    pub fn rest(&self, resting: bool) {
        let mut cache = self.cache.borrow_mut();
        cache.resting = resting;
        if resting {
            cache.slots.retain(|_, slot| !matches!(slot, Slot::Ready { .. }));
        }
    }

    pub fn held(&self) -> (usize, usize) {
        let cache = self.cache.borrow();
        let ready = cache.slots.values().filter(|slot| matches!(slot, Slot::Ready { .. })).count();
        (ready, cache.bytes())
    }

    pub fn tint(&self, url: &str) -> Option<Color32> {
        let base = ytm::sized(url, 0);
        let cache = self.cache.borrow();
        cache.tints.iter().find(|(known, _)| *known == base).map(|(_, tint)| *tint)
    }

    pub fn get(&self, url: &str, px: u32) -> Option<slint::Image> {
        let mut cache = self.cache.borrow_mut();
        if url.is_empty() || px == 0 || cache.resting {
            return None;
        }
        let px = px.min(LARGEST);
        let key = (ytm::sized(url, 0), px);
        let round = cache.round;
        match cache.slots.get_mut(&key) {
            Some(Slot::Ready { pixels, round: seen }) => {
                *seen = round;
                return Some(slint::Image::from_rgb8(pixels.clone()));
            }
            Some(Slot::Loading) => return cache.another_size(&key.0, px),
            Some(Slot::Failed(at)) if at.elapsed() < RETRY_AFTER => return None,
            _ => {}
        }
        cache.slots.insert(key.clone(), Slot::Loading);
        let epoch = self.disk.as_ref().map_or(0, |disk| disk.epoch());
        let dropped = {
            let mut queue = self.jobs.0.lock().unwrap();
            let dropped = enqueue(&mut queue, (key.clone(), epoch));
            self.jobs.1.notify_one();
            dropped
        };
        if let Some((dropped, _)) = dropped
            && matches!(cache.slots.get(&dropped), Some(Slot::Loading))
        {
            cache.slots.remove(&dropped);
        }
        cache.another_size(&key.0, px)
    }
}

fn enqueue(queue: &mut VecDeque<Job>, job: Job) -> Option<Job> {
    let dropped = (queue.len() >= MAX_QUEUED_JOBS).then(|| queue.pop_front()).flatten();
    queue.push_back(job);
    dropped
}

fn prune_failed(cache: &mut Cache) {
    let now = Instant::now();
    cache
        .slots
        .retain(|_, slot| !matches!(slot, Slot::Failed(at) if now.duration_since(*at) >= RETRY_AFTER));
    let mut failed: Vec<(Instant, Sized)> = cache
        .slots
        .iter()
        .filter_map(|(key, slot)| match slot {
            Slot::Failed(at) => Some((*at, key.clone())),
            _ => None,
        })
        .collect();
    if failed.len() > MAX_FAILED {
        failed.sort_unstable_by_key(|(at, _)| *at);
        let excess = failed.len() - MAX_FAILED;
        for (_, key) in failed.into_iter().take(excess) {
            cache.slots.remove(&key);
        }
    }
}

impl Drop for Art {
    fn drop(&mut self) {
        {
            let _queue = self.jobs.0.lock().unwrap();
            self.closed.store(true, Ordering::SeqCst);
        }
        self.jobs.1.notify_all();
    }
}

fn work(wake: Wake, agent: ureq::Agent, disk: Option<Arc<Store>>, jobs: Jobs, sender: Sender<Loaded>, closed: Arc<AtomicBool>) {
    crate::meter::this_thread_loads(crate::meter::Kind::Covers);
    loop {
        let (key, epoch) = {
            let mut queue = jobs.0.lock().unwrap();
            loop {
                if closed.load(Ordering::SeqCst) {
                    return;
                }
                match queue.pop_back() {
                    Some(job) => break job,
                    None => queue = jobs.1.wait(queue).unwrap(),
                }
            }
        };
        let result = serve(disk.as_ref(), &|url| download(&agent, url), &key, epoch);
        if sender.send((key, result)).is_err() {
            return;
        }
        wake();
    }
}

fn download(agent: &ureq::Agent, url: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    agent
        .get(url)
        .call()
        .ok()?
        .into_reader()
        .take(MAX_DOWNLOAD_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

fn from_disk(disk: &Store, url: &str) -> Option<image::DynamicImage> {
    let bytes = disk.read_art(url)?;
    crate::meter::replayed(bytes.len());
    let decoded = image::load_from_memory(&bytes).ok();
    if decoded.is_none() {
        disk.forget_art(url);
    }
    decoded
}

fn from_network(
    disk: Option<&Arc<Store>>,
    epoch: u64,
    download: &dyn Fn(&str) -> Option<Vec<u8>>,
    url: &str,
) -> Option<image::DynamicImage> {
    let bytes = download(url)?;
    let decoded = image::load_from_memory(&bytes).ok()?;
    if let Some(disk) = disk {
        disk.write_art(epoch, url, &bytes);
    }
    Some(decoded)
}

fn size_class(px: u32) -> u32 {
    SIZES.into_iter().find(|size| *size >= px).unwrap_or(SIZES[SIZES.len() - 1])
}

fn exactly(picture: image::RgbaImage, px: u32) -> Pixels {
    let fitted = if picture.width() == px {
        picture
    } else {
        image::imageops::resize(&picture, px, px, image::imageops::FilterType::Triangle)
    };
    let mut pixels = Pixels::new(px, px);
    for (out, ink) in pixels.make_mut_slice().iter_mut().zip(fitted.pixels()) {
        let over = |side: u8| (u16::from(side) * u16::from(ink[3]) / 255) as u8;
        *out = Rgb8Pixel::new(over(ink[0]), over(ink[1]), over(ink[2]));
    }
    pixels
}

fn serve(
    disk: Option<&Arc<Store>>,
    download: &dyn Fn(&str) -> Option<Vec<u8>>,
    (url, px): &Sized,
    epoch: u64,
) -> Option<Option<(Pixels, Color32)>> {
    if disk.is_some_and(|disk| disk.epoch() != epoch) {
        return None;
    }
    let class = size_class(*px);
    let found = load(disk, epoch, download, &ytm::sized(url, class), class, crate::plugins::frugal());
    Some(found.map(|(picture, tint)| (exactly(picture, *px), tint)))
}

static DOWNLOADING: LazyLock<(Mutex<Vec<Sized>>, Condvar)> = LazyLock::new(Default::default);

struct Turn(Sized);

impl Turn {
    fn take(cover: String, px: u32) -> (Self, bool) {
        let (busy, changed) = &*DOWNLOADING;
        let covered = |busy: &mut Vec<Sized>| busy.iter().any(|(other, size)| *other == cover && *size >= px);
        let mut busy = busy.lock().unwrap();
        let waited = covered(&mut busy);
        if waited {
            busy = changed.wait_timeout_while(busy, LARGER_WAIT, covered).unwrap().0;
        }
        busy.push((cover.clone(), px));
        (Self((cover, px)), waited)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let (busy, changed) = &*DOWNLOADING;
        let mut busy = busy.lock().unwrap();
        if let Some(at) = busy.iter().position(|taken| *taken == self.0) {
            busy.swap_remove(at);
        }
        changed.notify_all();
    }
}

fn versions(url: &str, px: u32) -> Vec<String> {
    ytm::sharper(url, px).into_iter().chain([ytm::sized(url, px)]).collect()
}

fn saved(disk: &Store, url: &str, px: u32) -> Option<image::DynamicImage> {
    find_saved(disk, url, SIZES.into_iter().filter(|size| *size >= px))
}

fn saved_smaller(disk: &Store, url: &str, px: u32) -> Option<image::DynamicImage> {
    find_saved(disk, url, SIZES.into_iter().rev().filter(|size| *size < px))
}

fn find_saved(disk: &Store, url: &str, sizes: impl Iterator<Item = u32>) -> Option<image::DynamicImage> {
    let mut tried = Vec::new();
    for version in sizes.flat_map(|size| versions(url, size)) {
        if tried.contains(&version) {
            continue;
        }
        if let Some(found) = from_disk(disk, &version) {
            return Some(found);
        }
        tried.push(version);
    }
    None
}

fn load(disk: Option<&Arc<Store>>, epoch: u64, download: &dyn Fn(&str) -> Option<Vec<u8>>, url: &str, px: u32, frugal: bool) -> Decoded {
    let stored = disk.and_then(|disk| saved(disk, url, px));
    let decoded = stored.or_else(|| {
        let asked = if frugal { px.min(FRUGAL_SIZE) } else { px };
        let (_turn, waited) = Turn::take(ytm::sized(url, 0), asked);
        let arrived = disk.filter(|_| waited || asked < px).and_then(|disk| saved(disk, url, asked));
        arrived.or_else(|| {
            let versions = versions(url, asked);
            versions.iter().find_map(|version| from_network(disk, epoch, download, version))
        })
    });
    let decoded = decoded.or_else(|| disk.and_then(|disk| saved_smaller(disk, url, px)))?;
    let side = decoded.width().min(decoded.height());
    let square = decoded.crop_imm((decoded.width() - side) / 2, (decoded.height() - side) / 2, side, side);
    let fitted = if side > px { square.thumbnail_exact(px, px) } else { square };
    let rgba = fitted.to_rgba8();
    let tint = dominant_vivid(&rgba);
    Some((rgba, tint))
}

pub fn fetch(agent: &ureq::Agent, disk: Option<&Arc<Store>>, url: &str, px: u32) -> Option<ColorImage> {
    let epoch = disk.map_or(0, |disk| disk.epoch());
    let url = Some(url).filter(|url| !url.is_empty())?;
    let frugal = crate::plugins::frugal();
    load(disk, epoch, &|url| download(agent, url), &ytm::sized(url, px), px, frugal).map(|(picture, _)| {
        let size = [picture.width() as usize, picture.height() as usize];
        ColorImage::from_rgba_unmultiplied(size, &picture)
    })
}

const HUE_BINS: usize = 24;
pub const NEUTRAL_TINT: Color32 = Color32::from_rgb(20, 21, 24);
const MIN_VIVID_SHARE: f32 = 0.004;

fn dominant_vivid(image: &image::RgbaImage) -> Color32 {
    let mut weight = [0f32; HUE_BINS];
    let mut sum = [[0f32; 3]; HUE_BINS];
    let step = (image.width() * image.height() / 4096).max(1) as usize;
    let mut count = 0f32;
    for pixel in image.pixels().step_by(step) {
        count += 1.0;
        if pixel[3] < 128 {
            continue;
        }
        let rgb = [pixel[0] as f32 / 255.0, pixel[1] as f32 / 255.0, pixel[2] as f32 / 255.0];
        let high = rgb[0].max(rgb[1]).max(rgb[2]);
        let low = rgb[0].min(rgb[1]).min(rgb[2]);
        let spread = high - low;
        let saturation = if high > 0.0 { spread / high } else { 0.0 };
        if high < 0.2 || saturation < 0.25 || (high > 0.9 && saturation < 0.35) {
            continue;
        }
        let hue = if high == rgb[0] {
            ((rgb[1] - rgb[2]) / spread).rem_euclid(6.0)
        } else if high == rgb[1] {
            (rgb[2] - rgb[0]) / spread + 2.0
        } else {
            (rgb[0] - rgb[1]) / spread + 4.0
        };
        let bin = ((hue / 6.0 * HUE_BINS as f32) as usize).min(HUE_BINS - 1);
        let strength = saturation * saturation * high;
        weight[bin] += strength;
        for (total, value) in sum[bin].iter_mut().zip(rgb) {
            *total += value * strength;
        }
    }
    let score = |bin: usize| weight[bin] + 0.5 * (weight[(bin + 1) % HUE_BINS] + weight[(bin + HUE_BINS - 1) % HUE_BINS]);
    let best = (0..HUE_BINS).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(0);
    if weight[best] / count.max(1.0) < MIN_VIVID_SHARE {
        return NEUTRAL_TINT;
    }
    let channel = |index: usize| (sum[best][index] / weight[best] * 255.0).round() as u8;
    Color32::from_rgb(channel(0), channel(1), channel(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artwork_queue_drops_oldest_when_full() {
        let job = |name: &str| ((name.to_owned(), 64), 0);
        let mut queue: VecDeque<Job> = (0..MAX_QUEUED_JOBS).map(|index| job(&index.to_string())).collect();

        let dropped = enqueue(&mut queue, job("new"));

        assert_eq!(dropped, Some(job("0")));
        assert_eq!(queue.len(), MAX_QUEUED_JOBS);
        assert_eq!(queue.pop_back(), Some(job("new")));
    }

    #[test]
    fn failed_art_entries_are_expired_and_capped() {
        let mut cache = Cache::default();
        for index in 0..=MAX_FAILED {
            cache.slots.insert((index.to_string(), 64), Slot::Failed(Instant::now()));
        }

        prune_failed(&mut cache);

        assert_eq!(cache.slots.len(), MAX_FAILED);

        let expired = Instant::now() - RETRY_AFTER - Duration::from_secs(1);
        cache.slots.insert(("expired".to_owned(), 64), Slot::Failed(expired));
        prune_failed(&mut cache);

        assert_eq!(cache.slots.len(), MAX_FAILED);
        assert!(!cache.slots.contains_key(&("expired".to_owned(), 64)));
    }

    fn place(art: &Art, url: &str, px: u32) {
        let mut cache = art.cache.borrow_mut();
        let slot = Slot::Ready {
            pixels: Pixels::new(px, px),
            round: cache.round,
        };
        cache.slots.insert((ytm::sized(url, 0), px), slot);
    }

    #[test]
    fn turning_the_saver_off_loads_the_large_covers_again() {
        let art = Art::idle();
        for px in [64, 256, 512] {
            place(&art, SONG, px);
        }
        for (frugal, left) in [(false, 3), (true, 3), (true, 3), (false, 2)] {
            art.cache.borrow_mut().follow_saver(frugal);
            assert_eq!(art.held().0, left);
        }
        assert!(art.cache.borrow().slots.keys().all(|(_, px)| *px != 512));
    }

    #[test]
    fn a_cover_already_shown_at_another_size_stands_in_until_the_new_one_arrives() {
        let art = Art::idle();
        assert!(art.get(SONG, 96).is_none());
        place(&art, SONG, 64);
        assert_eq!(art.get(SONG, 270).unwrap().size().width, 64);
        place(&art, SONG, 270);
        assert_eq!(art.get(SONG, 270).unwrap().size().width, 270);
    }

    #[test]
    fn a_cover_is_held_at_exactly_the_size_it_is_drawn() {
        let disk = disk("exact");
        for (wanted, side) in [(270, 512), (64, 64), (84, 64), (630, 512)] {
            let served = serve(Some(&disk), &|_| Some(picture(side)), &(ytm::sized(SONG, 0), wanted), disk.epoch());
            let (pixels, _) = served.unwrap().unwrap();
            assert_eq!((pixels.width(), bytes_of(&pixels)), (wanted, (wanted * wanted * 3) as usize));
            assert!(pixels.as_slice()[0].r > 200 && pixels.as_slice()[wanted as usize - 1].r < 40);
        }
    }

    #[test]
    fn a_small_saved_cover_stands_in_when_the_large_one_cannot_be_reached() {
        let disk = disk("offline");
        disk.write_art(disk.epoch(), &ytm::sized(SONG, 256), &picture(256));
        let served = serve(Some(&disk), &|_| None, &(ytm::sized(SONG, 0), 630), disk.epoch());
        assert_eq!(served.unwrap().unwrap().0.width(), 630);
    }

    #[test]
    fn covers_out_of_view_are_let_go_and_resting_lets_go_of_all() {
        let art = Art::idle();
        let urls: Vec<String> = (0..12)
            .map(|at| format!("https://lh3.googleusercontent.com/{at}=w64-h64"))
            .collect();
        for url in &urls {
            place(&art, url, 270);
        }
        assert_eq!(art.held(), (12, 12 * 270 * 270 * 3));
        art.next_round();
        for url in &urls[..3] {
            assert!(art.get(url, 270).is_some());
        }
        art.drop_unseen();
        assert_eq!(art.held().0, 3);
        art.rest(true);
        assert_eq!(art.held(), (0, 0));
        assert!(art.get(&urls[0], 270).is_none());
        art.rest(false);
        assert!(!art.waiting() && art.get(&urls[0], 270).is_none() && art.waiting());
    }

    fn image_of(pixels: &[([u8; 3], usize)]) -> image::RgbaImage {
        let all: Vec<[u8; 3]> = pixels
            .iter()
            .flat_map(|(color, count)| std::iter::repeat_n(*color, *count))
            .collect();
        image::RgbaImage::from_fn(all.len() as u32, 1, |x, _| {
            let color = all[x as usize];
            image::Rgba([color[0], color[1], color[2], 255])
        })
    }

    #[test]
    fn black_cover_with_gold_accent_gives_gold() {
        let tint = dominant_vivid(&image_of(&[([5, 5, 6], 800), ([230, 170, 40], 120), ([180, 190, 200], 80)]));

        assert!(tint.r() > 200 && tint.g() > 140 && tint.b() < 80);
    }

    #[test]
    fn covers_without_vivid_colour_give_a_dark_neutral() {
        for pixels in [[([4, 4, 4], 900)], [([245, 245, 245], 900)], [([128, 128, 128], 900)]] {
            assert_eq!(dominant_vivid(&image_of(&pixels)), NEUTRAL_TINT);
        }
    }

    #[test]
    fn saturated_cover_keeps_its_hue() {
        let tint = dominant_vivid(&image_of(&[([20, 60, 230], 500), ([250, 250, 250], 400)]));

        assert!(tint.b() > 200 && tint.r() < 60);
    }

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 40, 40, 255]))
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    fn disk(name: &str) -> Arc<Store> {
        let folder = std::env::temp_dir().join(format!("tubefast-art-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Store::in_folder_for_tests(&folder)
    }

    #[test]
    fn second_start_makes_no_requests_for_cached_art() {
        let disk = disk("warm");
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let download = |_: &str| {
            calls.fetch_add(1, Ordering::SeqCst);
            Some(png())
        };

        assert!(load(Some(&disk), disk.epoch(), &download, "https://example.com/a.png", 64, false).is_some());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(load(Some(&disk), disk.epoch(), &download, "https://example.com/a.png", 64, false).is_some());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn corrupt_disk_entry_is_deleted_and_fetched_once() {
        let disk = disk("corrupt");
        disk.write_art(disk.epoch(), "https://example.com/b.png", b"not an image");
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let download = |_: &str| {
            calls.fetch_add(1, Ordering::SeqCst);
            Some(png())
        };

        assert!(load(Some(&disk), disk.epoch(), &download, "https://example.com/b.png", 64, false).is_some());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let healed = disk.read_art("https://example.com/b.png").unwrap();
        assert!(image::load_from_memory(&healed).is_ok());
    }

    #[test]
    fn a_cover_asked_for_before_sign_out_is_neither_fetched_nor_stored_after_it() {
        let disk = disk("signed-out");
        let asked = disk.epoch();
        let key = ("https://example.com/d.png".to_owned(), 64);
        disk.invalidate();
        disk.wipe();

        let served = serve(Some(&disk), &|_| panic!("an obsolete job reached the network"), &key, asked);

        assert!(served.is_none());
        assert_eq!(disk.art_bytes(), 0);
        assert!(serve(Some(&disk), &|_| Some(png()), &key, disk.epoch()).is_some_and(|art| art.is_some()));
    }

    #[test]
    fn undecodable_download_is_not_stored() {
        let disk = disk("junk");

        assert!(
            load(
                Some(&disk),
                disk.epoch(),
                &|_| Some(b"junk".to_vec()),
                "https://example.com/c.png",
                64,
                false
            )
            .is_none()
        );
        assert!(disk.read_art("https://example.com/c.png").is_none());
    }

    const SONG: &str = "https://lh3.googleusercontent.com/cover=w64-h64-l90-rj";

    fn picture(side: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbaImage::from_fn(side, side, |x, _| image::Rgba([if x < side / 2 { 220 } else { 20 }, 60, 40, 255]))
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    fn cover_from(disk: &Arc<Store>, url: &str, px: u32, frugal: bool, asked: &Mutex<Vec<String>>) -> usize {
        let download = |url: &str| {
            asked.lock().unwrap().push(url.to_owned());
            let size = url.split("=w").nth(1).and_then(|rest| rest.split('-').next()?.parse().ok());
            Some(picture(size.unwrap_or(480)))
        };
        let (image, _) = load(Some(disk), disk.epoch(), &download, &ytm::sized(url, px), px, frugal).unwrap();
        assert_eq!(image.width(), image.height());
        assert!(image[(0, 0)][0] > 200 && image[(image.width() - 1, 0)][0] < 40);
        image.width() as usize
    }

    #[test]
    fn a_saved_large_cover_gives_every_smaller_size_and_a_small_one_never_stands_in_for_a_large_one() {
        let disk = disk("larger");
        let asked = Mutex::default();
        assert_eq!(cover_from(&disk, SONG, 128, false, &asked), 128);
        assert_eq!(cover_from(&disk, SONG, 512, false, &asked), 512);
        assert_eq!(asked.lock().unwrap().len(), 2);
        for px in [8, 64, 128, 256, 512] {
            assert_eq!(cover_from(&disk, SONG, px, false, &asked), px as usize);
        }
        assert_eq!(asked.lock().unwrap().len(), 2);
        assert_eq!(
            cover_from(&disk, "https://lh3.googleusercontent.com/other=w64-h64-l90-rj", 64, false, &asked),
            64
        );
        assert_eq!(asked.lock().unwrap().len(), 3);
    }

    #[test]
    fn a_saved_sharp_video_frame_is_used_for_small_sizes() {
        let disk = disk("frame");
        let asked = Mutex::default();
        let frame = "https://i.ytimg.com/vi/abc/hqdefault.jpg";
        assert_eq!(cover_from(&disk, frame, 512, false, &asked), 480);
        assert!(asked.lock().unwrap()[0].ends_with("maxresdefault.jpg"));
        assert_eq!(cover_from(&disk, frame, 64, false, &asked), 64);
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_saver_downloads_at_most_the_middle_size_but_shows_a_large_cover_it_already_has() {
        let disk = disk("saver");
        let asked = Mutex::default();
        assert_eq!(cover_from(&disk, SONG, 512, true, &asked), 256);
        assert_eq!(cover_from(&disk, SONG, 512, true, &asked), 256);
        assert_eq!(*asked.lock().unwrap(), [ytm::sized(SONG, 256)]);
        assert_eq!(cover_from(&disk, SONG, 512, false, &asked), 512);
        assert_eq!(cover_from(&disk, SONG, 512, true, &asked), 512);
        assert_eq!(asked.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_small_cover_waits_for_the_large_one_already_on_its_way() {
        let disk = disk("together");
        let asked = Mutex::new(Vec::new());
        let url = "https://lh3.googleusercontent.com/together=w64-h64-l90-rj";
        std::thread::scope(|scope| {
            let (disk, asked) = (&disk, &asked);
            let large = scope.spawn(move || {
                let slow = |url: &str| {
                    asked.lock().unwrap().push(url.to_owned());
                    std::thread::sleep(Duration::from_millis(150));
                    Some(picture(512))
                };
                load(Some(disk), disk.epoch(), &slow, &ytm::sized(url, 512), 512, false).is_some()
            });
            while asked.lock().unwrap().is_empty() {
                std::thread::sleep(Duration::from_millis(1));
            }
            let small: Vec<_> = [64, 128, 512]
                .map(|px| scope.spawn(move || cover_from(disk, url, px, false, asked)))
                .into_iter()
                .collect();
            let sizes: Vec<usize> = small.into_iter().map(|task| task.join().unwrap()).collect();
            assert_eq!(sizes, [64, 128, 512]);
            assert!(large.join().unwrap());
        });
        assert_eq!(*asked.lock().unwrap(), [ytm::sized(url, 512)]);
    }

    #[test]
    fn a_damaged_large_cover_is_dropped_and_the_small_one_downloaded() {
        let disk = disk("damaged");
        let asked = Mutex::default();
        disk.write_art(disk.epoch(), &ytm::sized(SONG, 512), b"broken");
        assert_eq!(cover_from(&disk, SONG, 64, false, &asked), 64);
        assert_eq!(*asked.lock().unwrap(), [SONG]);
        assert!(disk.read_art(&ytm::sized(SONG, 512)).is_none());
    }
}
