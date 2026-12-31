use crate::cache::Store;
use crate::ytm;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureId, TextureOptions};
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
const BUDGET_BYTES: usize = 16 * 1024 * 1024;
const ALWAYS_KEPT_BYTES: usize = 5 * 1024 * 1024;
const UNSEEN_FOR: Duration = Duration::from_secs(8);
const SWEEP_EVERY: Duration = Duration::from_secs(2);
const MAX_DOWNLOAD_BYTES: u64 = 6 * 1024 * 1024;
const FADE: f32 = 0.16;
const RETRY_AFTER: Duration = Duration::from_secs(20);
const LARGER_WAIT: Duration = Duration::from_secs(3);
// ponytail: the 8 px size is the blur, stretched with linear filtering
pub const FRUGAL_SIZE: u32 = 256;
const BLUR_SIZE: u32 = 8;
const SIZES: [u32; 5] = [BLUR_SIZE, 64, 128, 256, 512];

type Sized = (String, u32);
type Job = (Sized, u64);
type Jobs = Arc<(Mutex<VecDeque<Job>>, Condvar)>;
type Decoded = Option<(ColorImage, Color32)>;
type Loaded = (Sized, Option<Decoded>);

#[derive(Clone, Copy)]
pub struct Picture {
    pub id: TextureId,
    pub tint: Color32,
    pub shown: f32,
    pub under: Option<TextureId>,
}

enum Slot {
    Loading,
    Failed(Instant),
    Ready {
        texture: TextureHandle,
        tint: Color32,
        used: u64,
        seen: Instant,
        bytes: usize,
        since: Instant,
    },
}

#[derive(Default)]
struct Cache {
    swept: Option<Instant>,
    slots: HashMap<Sized, Slot>,
    frame: u64,
    bytes: usize,
    frugal: bool,
}

impl Cache {
    fn another_size(&mut self, url: &str, px: u32) -> Option<Picture> {
        let frame = self.frame;
        let others = SIZES.into_iter().rev().filter(|size| *size != px && *size > BLUR_SIZE);
        others
            .into_iter()
            .find_map(|size| match self.slots.get_mut(&(ytm::sized(url, size), size)) {
                Some(Slot::Ready {
                    texture, tint, used, seen, ..
                }) => {
                    *used = frame;
                    *seen = Instant::now();
                    Some(Picture {
                        id: texture.id(),
                        tint: *tint,
                        shown: 1.0,
                        under: None,
                    })
                }
                _ => None,
            })
    }

    fn sweep(&mut self, now: Instant) -> Option<Duration> {
        let since_last = self.swept.map_or(SWEEP_EVERY, |at| now.saturating_duration_since(at));
        if since_last < SWEEP_EVERY {
            return None;
        }
        self.swept = Some(now);
        let mut unseen: Vec<(Instant, usize, Sized)> = Vec::new();
        for (key, slot) in &self.slots {
            if let Slot::Ready { used, seen, bytes, .. } = slot
                && used + 1 < self.frame
            {
                unseen.push((*seen, *bytes, key.clone()));
            }
        }
        unseen.sort_unstable();
        for (seen, bytes, key) in unseen {
            if self.bytes <= ALWAYS_KEPT_BYTES {
                return None;
            }
            let away = now.saturating_duration_since(seen);
            if away < UNSEEN_FOR {
                return Some(UNSEEN_FOR - away + SWEEP_EVERY);
            }
            self.slots.remove(&key);
            self.bytes -= bytes;
        }
        None
    }

    fn follow_saver(&mut self, frugal: bool) {
        if std::mem::replace(&mut self.frugal, frugal) && !frugal {
            let bytes = &mut self.bytes;
            self.slots.retain(|(_, px), slot| match slot {
                Slot::Ready { bytes: held, .. } if *px > FRUGAL_SIZE => {
                    *bytes -= *held;
                    false
                }
                _ => true,
            });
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

    #[cfg(any(test, all(unix, not(target_os = "macos"))))]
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
                std::thread::spawn(move || work(wake, agent, disk, jobs, sender, closed));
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

    #[cfg(feature = "capture")]
    pub fn loading(&self) -> bool {
        self.cache.borrow().slots.values().any(|slot| matches!(slot, Slot::Loading))
    }

    pub fn begin_frame(&self, ctx: &egui::Context, resting: bool) {
        let budget = if resting { 0 } else { BUDGET_BYTES };
        let mut cache = self.cache.borrow_mut();
        cache.follow_saver(crate::plugins::frugal());
        cache.frame += 1;
        let frame = cache.frame;
        let mut failed_loaded = false;
        while let Ok((key, result)) = self.loaded.try_recv() {
            let Some(result) = result else {
                if matches!(cache.slots.get(&key), Some(Slot::Loading)) {
                    cache.slots.remove(&key);
                }
                continue;
            };
            let slot = match result {
                Some((image, tint)) => {
                    let bytes = image.width() * image.height() * 4;
                    cache.bytes += bytes;
                    Slot::Ready {
                        texture: ctx.load_texture(&key.0, image, TextureOptions::LINEAR),
                        tint,
                        used: frame,
                        seen: Instant::now(),
                        bytes,
                        since: Instant::now(),
                    }
                }
                None => {
                    failed_loaded = true;
                    Slot::Failed(Instant::now())
                }
            };
            if let Some(Slot::Ready { bytes: replaced, .. }) = cache.slots.insert(key, slot) {
                cache.bytes -= replaced;
            }
        }
        if failed_loaded {
            prune_failed(&mut cache);
        }
        if cache.bytes > ALWAYS_KEPT_BYTES
            && let Some(wait) = cache.sweep(Instant::now())
        {
            ctx.request_repaint_after(wait);
        }
        if cache.bytes > budget {
            let mut idle: Vec<(u64, usize, Sized)> = cache
                .slots
                .iter()
                .filter_map(|(key, slot)| match slot {
                    Slot::Ready { used, bytes, .. } if used + 1 < frame => Some((*used, *bytes, key.clone())),
                    _ => None,
                })
                .collect();
            idle.sort_unstable();
            for (_, bytes, key) in idle {
                if cache.bytes <= budget * 3 / 4 {
                    break;
                }
                cache.slots.remove(&key);
                cache.bytes -= bytes;
            }
        }
    }

    pub fn get(&self, ctx: &egui::Context, url: &str, points: f32) -> Option<Picture> {
        if url.is_empty() {
            return None;
        }
        let wanted = (points * ctx.pixels_per_point()).ceil() as u32;
        let px = SIZES.into_iter().find(|size| *size >= wanted).unwrap_or(SIZES[SIZES.len() - 1]);
        let key = (ytm::sized(url, px), px);
        let mut cache = self.cache.borrow_mut();
        let frame = cache.frame;
        match cache.slots.get_mut(&key) {
            Some(Slot::Ready {
                texture,
                tint,
                used,
                seen,
                since,
                ..
            }) => {
                *used = frame;
                *seen = Instant::now();
                let picture = Picture {
                    id: texture.id(),
                    tint: *tint,
                    shown: (since.elapsed().as_secs_f32() / FADE).min(1.0),
                    under: None,
                };
                if picture.shown == 1.0 {
                    return Some(picture);
                }
                let under = cache.another_size(url, px).map(|other| other.id);
                return Some(Picture { under, ..picture });
            }
            Some(Slot::Loading) => return cache.another_size(url, px),
            Some(Slot::Failed(at)) if at.elapsed() < RETRY_AFTER => return None,
            _ => {}
        }
        cache.slots.insert(key.clone(), Slot::Loading);
        let epoch = self.disk.as_ref().map_or(0, |disk| disk.epoch());
        let dropped = {
            let mut queue = self.jobs.0.lock().unwrap();
            let dropped = enqueue(&mut queue, (key, epoch));
            self.jobs.1.notify_one();
            dropped
        };
        if let Some((dropped, _)) = dropped
            && matches!(cache.slots.get(&dropped), Some(Slot::Loading))
        {
            cache.slots.remove(&dropped);
        }
        if px == BLUR_SIZE { None } else { cache.another_size(url, px) }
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

fn serve(disk: Option<&Arc<Store>>, download: &dyn Fn(&str) -> Option<Vec<u8>>, key: &Sized, epoch: u64) -> Option<Decoded> {
    if disk.is_some_and(|disk| disk.epoch() != epoch) {
        return None;
    }
    Some(load(disk, epoch, download, &key.0, key.1, crate::plugins::frugal()))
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
    let mut tried = Vec::new();
    let larger = SIZES.into_iter().filter(|size| *size >= px);
    larger.flat_map(|size| versions(url, size)).find_map(|version| {
        if tried.contains(&version) {
            return None;
        }
        let found = from_disk(disk, &version);
        tried.push(version);
        found
    })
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
    })?;
    let side = decoded.width().min(decoded.height());
    let square = decoded.crop_imm((decoded.width() - side) / 2, (decoded.height() - side) / 2, side, side);
    let fitted = if side > px { square.thumbnail_exact(px, px) } else { square };
    let rgba = fitted.to_rgba8();
    let tint = dominant_vivid(&rgba);
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some((ColorImage::from_rgba_unmultiplied(size, &rgba), tint))
}

pub fn fetch(agent: &ureq::Agent, disk: Option<&Arc<Store>>, url: &str, px: u32) -> Option<ColorImage> {
    let epoch = disk.map_or(0, |disk| disk.epoch());
    let url = Some(url).filter(|url| !url.is_empty())?;
    let frugal = crate::plugins::frugal();
    load(disk, epoch, &|url| download(agent, url), &ytm::sized(url, px), px, frugal).map(|(image, _)| image)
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

    #[test]
    fn turning_the_saver_off_loads_the_large_covers_again() {
        let ctx = egui::Context::default();
        let mut cache = Cache::default();
        for px in [64, 256, 512] {
            let slot = Slot::Ready {
                seen: Instant::now(),
                texture: ctx.load_texture("cover", ColorImage::filled([1, 1], NEUTRAL_TINT), TextureOptions::LINEAR),
                tint: NEUTRAL_TINT,
                used: 0,
                bytes: 100,
                since: Instant::now(),
            };
            cache.slots.insert(("cover".to_owned(), px), slot);
            cache.bytes += 100;
        }
        for (frugal, left) in [(false, 3), (true, 3), (true, 3), (false, 2)] {
            cache.follow_saver(frugal);
            assert_eq!((cache.slots.len(), cache.bytes), (left, left * 100));
        }
        assert!(!cache.slots.contains_key(&("cover".to_owned(), 512)));
    }

    #[test]
    fn a_cover_already_shown_at_another_size_stands_in_until_the_new_one_arrives() {
        let ctx = egui::Context::default();
        let art = Art::idle();
        let url = "https://lh3.googleusercontent.com/cover=w120-h120";
        let place = |px: u32, since: Instant| {
            let texture = ctx.load_texture("cover", ColorImage::filled([1, 1], NEUTRAL_TINT), TextureOptions::LINEAR);
            let id = texture.id();
            let slot = Slot::Ready {
                seen: Instant::now(),
                texture,
                tint: NEUTRAL_TINT,
                used: 0,
                bytes: 4,
                since,
            };
            art.cache.borrow_mut().slots.insert((ytm::sized(url, px), px), slot);
            id
        };
        let long_ago = Instant::now().checked_sub(Duration::from_secs(2)).unwrap();
        assert!(art.get(&ctx, url, 64.0).is_none());
        place(BLUR_SIZE, long_ago);
        assert!(art.get(&ctx, url, 64.0).is_none());
        let small = place(64, long_ago);
        let standing_in = art.get(&ctx, url, 256.0).unwrap();
        assert_eq!((standing_in.id, standing_in.shown), (small, 1.0));
        let large = place(256, Instant::now());
        let arriving = art.get(&ctx, url, 256.0).unwrap();
        assert!(arriving.id == large && arriving.under == Some(small) && arriving.shown < 1.0);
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
        assert!(image[(0, 0)].r() > 200 && image[(image.width() - 1, 0)].r() < 40);
        image.width()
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

    #[test]
    fn covers_scrolled_away_are_let_go_after_a_few_seconds_and_a_few_always_stay() {
        let ctx = egui::Context::default();
        let now = Instant::now();
        let mut cache = Cache {
            frame: 100,
            ..Cache::default()
        };
        let bytes = 1024 * 1024;
        for at in 0..12_u32 {
            let slot = Slot::Ready {
                seen: now,
                texture: ctx.load_texture("cover", ColorImage::filled([1, 1], Color32::RED), TextureOptions::LINEAR),
                tint: Color32::RED,
                used: if at < 2 { 100 } else { 50 },
                bytes,
                since: now,
            };
            cache.slots.insert((format!("{at}"), at), slot);
            cache.bytes += bytes;
        }
        assert!(cache.sweep(now + Duration::from_secs(3)).is_some());
        assert_eq!((cache.slots.len(), cache.sweep(now + Duration::from_secs(4))), (12, None));
        assert_eq!(cache.sweep(now + Duration::from_secs(20)), None);
        assert_eq!((cache.slots.len(), cache.bytes), (5, ALWAYS_KEPT_BYTES));
        assert!((0..2_u32).all(|at| cache.slots.contains_key(&(format!("{at}"), at))));
    }
}
