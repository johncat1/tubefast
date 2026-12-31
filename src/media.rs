use crate::app::Action;
use crate::ytm::Item;

#[cfg(windows)]
const COVER_PX: u32 = 256;
#[cfg(windows)]
const POSITION_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(windows)]
pub struct Media {
    controls: windows::Media::SystemMediaTransportControls,
    track: std::sync::Arc<std::sync::Mutex<String>>,
    playing: bool,
    duration_ms: u64,
    at: (std::time::Instant, u64),
    pictures: Option<(ureq::Agent, Option<std::sync::Arc<crate::cache::Store>>)>,
}

#[cfg(windows)]
impl Media {
    pub fn new(cc: &eframe::CreationContext<'_>, press: impl Fn(Action) + Send + 'static) -> Option<Self> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Foundation::TypedEventHandler;
        use windows::Media::{
            PlaybackPositionChangeRequestedEventArgs as Moved, SystemMediaTransportControls, SystemMediaTransportControlsButton as Button,
            SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
        };
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop as Interop;
        use windows::core::{Ref, factory};

        let RawWindowHandle::Win32(window) = cc.window_handle().ok()?.as_raw() else {
            return None;
        };
        let interop = factory::<SystemMediaTransportControls, Interop>().ok()?;
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(window.hwnd.get() as *mut _)) }.ok()?;
        controls.SetIsEnabled(true).ok()?;
        controls.SetIsPlayEnabled(true).ok()?;
        controls.SetIsPauseEnabled(true).ok()?;
        controls.SetIsNextEnabled(true).ok()?;
        controls.SetIsPreviousEnabled(true).ok()?;
        let press = std::sync::Arc::new(std::sync::Mutex::new(press));
        let buttons = press.clone();
        let pressed = TypedEventHandler::new(move |_, pressed: Ref<Pressed>| {
            let button = pressed.ok()?.Button()?;
            if button == Button::Play {
                tell(&buttons, Action::Pause(false));
            } else if button == Button::Pause || button == Button::Stop {
                tell(&buttons, Action::Pause(true));
            } else if button == Button::Next {
                tell(&buttons, Action::Next);
            } else if button == Button::Previous {
                tell(&buttons, Action::Previous);
            }
            Ok(())
        });
        controls.ButtonPressed(&pressed).ok()?;
        let moved = TypedEventHandler::new(move |_, moved: Ref<Moved>| {
            let ticks = moved.ok()?.RequestedPlaybackPosition()?.Duration;
            tell(&press, Action::Seek(ticks.max(0) as u64 / TICKS_IN_A_MS));
            Ok(())
        });
        let _ = controls.PlaybackPositionChangeRequested(&moved);
        Some(Self {
            controls,
            track: std::sync::Arc::default(),
            playing: false,
            duration_ms: 0,
            at: (std::time::Instant::now(), 0),
            pictures: None,
        })
    }

    pub fn with_covers(self, agent: ureq::Agent, disk: Option<std::sync::Arc<crate::cache::Store>>) -> Self {
        Self {
            pictures: Some((agent, disk)),
            ..self
        }
    }

    pub fn show(&mut self, item: Option<&Item>, playing: bool, position_ms: u64, duration_ms: u64) {
        let track = item.map_or("", |item| item.video_id.as_str());
        let other = *self.track.lock().unwrap() != track;
        if other || self.playing != playing {
            track.clone_into(&mut self.track.lock().unwrap());
            let _ = self.publish(item, playing, other);
        }
        let elapsed = self.at.0.elapsed();
        let expected = self.at.1 + if self.playing { elapsed.as_millis() as u64 } else { 0 };
        let jumped = expected.abs_diff(position_ms) >= SEEK_SLACK_MS;
        if other || self.playing != playing || self.duration_ms != duration_ms || jumped || playing && elapsed >= POSITION_EVERY {
            (self.playing, self.duration_ms, self.at) = (playing, duration_ms, (std::time::Instant::now(), position_ms));
            let _ = self.publish_position(position_ms, duration_ms);
        }
    }

    fn publish(&self, item: Option<&Item>, playing: bool, other: bool) -> windows::core::Result<()> {
        use windows::Media::{MediaPlaybackStatus as Status, MediaPlaybackType};
        use windows::Storage::Streams::RandomAccessStreamReference;
        use windows::core::HSTRING;

        let Some(item) = item else {
            return self.controls.SetPlaybackStatus(Status::Closed);
        };
        self.controls
            .SetPlaybackStatus(if playing { Status::Playing } else { Status::Paused })?;
        if !other {
            return Ok(());
        }
        let display = self.controls.DisplayUpdater()?;
        display.SetType(MediaPlaybackType::Music)?;
        let music = display.MusicProperties()?;
        music.SetTitle(&HSTRING::from(item.title.as_str()))?;
        music.SetArtist(&HSTRING::from(item.credit()))?;
        display.SetThumbnail(None::<&RandomAccessStreamReference>)?;
        display.Update()?;
        if let Some((agent, disk)) = self.pictures.clone().filter(|_| !item.thumb.is_empty()) {
            let (shown, track, url) = (self.track.clone(), item.video_id.clone(), item.thumb.clone());
            std::thread::spawn(move || {
                crate::meter::this_thread_loads(crate::meter::Kind::Covers);
                let Some(cover) = crate::art::fetch(&agent, disk.as_ref(), &url, COVER_PX) else {
                    return;
                };
                let Ok(cover) = stream_of(&bitmap(&cover)) else { return };
                let shown = shown.lock().unwrap();
                if *shown == track && display.SetThumbnail(&cover).is_ok() {
                    let _ = display.Update();
                }
            });
        }
        Ok(())
    }

    fn publish_position(&self, position_ms: u64, duration_ms: u64) -> windows::core::Result<()> {
        use windows::Foundation::TimeSpan;
        use windows::Media::SystemMediaTransportControlsTimelineProperties as Timeline;

        let span = |ms: u64| TimeSpan {
            Duration: (ms * TICKS_IN_A_MS) as i64,
        };
        let timeline = Timeline::new()?;
        timeline.SetStartTime(span(0))?;
        timeline.SetMinSeekTime(span(0))?;
        timeline.SetEndTime(span(duration_ms))?;
        timeline.SetMaxSeekTime(span(duration_ms))?;
        timeline.SetPosition(span(position_ms.min(duration_ms)))?;
        self.controls.UpdateTimelineProperties(&timeline)
    }
}

#[cfg(windows)]
fn tell(press: &std::sync::Mutex<impl Fn(Action)>, action: Action) {
    (press.lock().unwrap_or_else(std::sync::PoisonError::into_inner))(action);
}

#[cfg(windows)]
fn stream_of(bytes: &[u8]) -> windows::core::Result<windows::Storage::Streams::RandomAccessStreamReference> {
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.get()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    RandomAccessStreamReference::CreateFromStream(&stream)
}

#[cfg(windows)]
const TICKS_IN_A_MS: u64 = 10_000;

#[cfg(any(windows, test))]
fn bitmap(picture: &eframe::egui::ColorImage) -> Vec<u8> {
    const HEAD: usize = 54;
    let [width, height] = picture.size;
    let row = (width * 3).next_multiple_of(4);
    let whole = HEAD + row * height;
    let mut bytes = Vec::with_capacity(whole);
    bytes.extend(b"BM");
    for field in [whole as u32, 0, HEAD as u32, 40, width as u32, height as u32, 1 | 24 << 16] {
        bytes.extend(field.to_le_bytes());
    }
    bytes.resize(HEAD, 0);
    for (line, pixels) in picture.pixels.chunks_exact(width.max(1)).rev().enumerate() {
        bytes.extend(pixels.iter().flat_map(|ink| [ink.b(), ink.g(), ink.r()]));
        bytes.resize(HEAD + row * (line + 1), 0);
    }
    bytes
}

const SEEK_SLACK_MS: u64 = 1500;
#[cfg(not(windows))]
const COVER_PX: u32 = 600;

#[cfg(target_os = "macos")]
type Cover = std::sync::Arc<std::sync::Mutex<(String, Option<Vec<u8>>)>>;

#[cfg(target_os = "macos")]
pub struct Media {
    ctx: eframe::egui::Context,
    cover: Cover,
    shown: (String, bool, u64, bool),
    at: (std::time::Instant, u64),
}

#[cfg(target_os = "macos")]
impl Media {
    pub fn new(cc: &eframe::CreationContext<'_>, press: impl Fn(Action) + Send + 'static) -> Option<Self> {
        use block2::RcBlock;
        use objc2_media_player::{
            MPChangePlaybackPositionCommandEvent as Scrubbed, MPRemoteCommand, MPRemoteCommandCenter, MPRemoteCommandEvent,
            MPRemoteCommandHandlerStatus,
        };

        let press = std::rc::Rc::new(press);
        let on = |command: &MPRemoteCommand, action: fn(&MPRemoteCommandEvent) -> Action| {
            let press = press.clone();
            let handler = RcBlock::new(move |event: std::ptr::NonNull<MPRemoteCommandEvent>| {
                press(action(unsafe { event.as_ref() }));
                MPRemoteCommandHandlerStatus::Success
            });
            unsafe { command.addTargetWithHandler(&handler) };
        };
        unsafe {
            let center = MPRemoteCommandCenter::sharedCommandCenter();
            on(&center.playCommand(), |_| Action::Pause(false));
            on(&center.pauseCommand(), |_| Action::Pause(true));
            on(&center.togglePlayPauseCommand(), |_| Action::Toggle);
            on(&center.nextTrackCommand(), |_| Action::Next);
            on(&center.previousTrackCommand(), |_| Action::Previous);
            on(&center.changePlaybackPositionCommand(), |event| {
                let seconds = event.downcast_ref::<Scrubbed>().map_or(0.0, |event| event.positionTime());
                Action::Seek((seconds * 1000.0) as u64)
            });
        }
        Some(Self {
            ctx: cc.egui_ctx.clone(),
            cover: Cover::default(),
            shown: Default::default(),
            at: (std::time::Instant::now(), 0),
        })
    }

    pub fn show(&mut self, item: Option<&Item>, playing: bool, position_ms: u64, duration_ms: u64) {
        let track = item.map_or("", |item| item.video_id.as_str());
        if self.shown.0 != track {
            self.fetch_cover(item.map_or("", |item| item.thumb.as_str()));
        }
        let cover = self.cover.lock().unwrap().1.clone();
        let expected = self.at.1 + if self.shown.1 { self.at.0.elapsed().as_millis() as u64 } else { 0 };
        let shown = (track.to_owned(), playing, duration_ms, cover.is_some());
        if self.shown == shown && expected.abs_diff(position_ms) < SEEK_SLACK_MS {
            return;
        }
        (self.shown, self.at) = (shown, (std::time::Instant::now(), position_ms));
        publish(item, playing, position_ms, duration_ms, cover);
    }

    fn fetch_cover(&self, thumb: &str) {
        let url = crate::ytm::sized(thumb, COVER_PX);
        *self.cover.lock().unwrap() = (url.clone(), None);
        if url.is_empty() {
            return;
        }
        let (cover, ctx) = (self.cover.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let Ok(response) = crate::meter::agent().build().get(&url).call() else {
                return;
            };
            if std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).is_err() {
                return;
            }
            let mut cover = cover.lock().unwrap();
            if cover.0 == url {
                cover.1 = Some(bytes);
                ctx.request_repaint();
            }
        });
    }
}

#[cfg(target_os = "macos")]
fn publish(item: Option<&Item>, playing: bool, position_ms: u64, duration_ms: u64, cover: Option<Vec<u8>>) {
    use block2::RcBlock;
    use objc2::AnyThread;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::NSImage;
    use objc2_foundation::{NSData, NSDictionary, NSNumber, NSSize, NSString};
    use objc2_media_player::{
        MPMediaItemArtwork, MPMediaItemPropertyArtist, MPMediaItemPropertyArtwork, MPMediaItemPropertyPlaybackDuration,
        MPMediaItemPropertyTitle, MPNowPlayingInfoCenter, MPNowPlayingInfoPropertyElapsedPlaybackTime,
        MPNowPlayingInfoPropertyPlaybackRate, MPNowPlayingPlaybackState as State,
    };

    unsafe {
        let center = MPNowPlayingInfoCenter::defaultCenter();
        let Some(item) = item else {
            center.setNowPlayingInfo(None);
            return center.setPlaybackState(State::Stopped);
        };
        let (title, artist) = (NSString::from_str(&item.title), NSString::from_str(item.credit()));
        let elapsed = NSNumber::new_f64(position_ms as f64 / 1000.0);
        let duration = NSNumber::new_f64(duration_ms as f64 / 1000.0);
        let rate = NSNumber::new_f64(if playing { 1.0 } else { 0.0 });
        let artwork = cover.and_then(|bytes| {
            let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes))?;
            let size = image.size();
            let handler = RcBlock::new(move |_: NSSize| std::ptr::NonNull::from(&*image));
            Some(MPMediaItemArtwork::initWithBoundsSize_requestHandler(
                MPMediaItemArtwork::alloc(),
                size,
                &handler,
            ))
        });
        let mut keys = vec![
            MPMediaItemPropertyTitle,
            MPMediaItemPropertyArtist,
            MPNowPlayingInfoPropertyElapsedPlaybackTime,
            MPNowPlayingInfoPropertyPlaybackRate,
        ];
        let mut values: Vec<&AnyObject> = vec![title.as_ref(), artist.as_ref(), elapsed.as_ref(), rate.as_ref()];
        if duration_ms > 0 {
            keys.push(MPMediaItemPropertyPlaybackDuration);
            values.push(duration.as_ref());
        }
        if let Some(artwork) = &artwork {
            keys.push(MPMediaItemPropertyArtwork);
            values.push(artwork.as_ref());
        }
        center.setNowPlayingInfo(Some(&NSDictionary::from_slices(&keys, &values)));
        center.setPlaybackState(if playing { State::Playing } else { State::Paused });
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
const POSITION_EVERY_MS: u64 = 1000;

#[cfg(all(unix, not(target_os = "macos")))]
struct Update {
    item: Option<Item>,
    playing: bool,
    position_ms: u64,
    duration_ms: u64,
    seeked: bool,
    volume: f32,
}

#[cfg(all(unix, not(target_os = "macos")))]
pub struct Media {
    updates: async_channel::Sender<Update>,
    shown: (String, bool, u64),
    at: (std::time::Instant, u64),
    volume: (f32, f32),
}

#[cfg(all(unix, not(target_os = "macos")))]
impl Media {
    pub fn new(_cc: &eframe::CreationContext<'_>, press: impl Fn(Action) + Send + 'static) -> Option<Self> {
        let (updates, received) = async_channel::unbounded();
        std::thread::Builder::new()
            .name("mpris".to_owned())
            .spawn(move || {
                if let Err(error) = futures_lite::future::block_on(serve(press, received)) {
                    eprintln!("Media keys are off, MPRIS is not available: {error}");
                }
            })
            .ok()?;
        Some(Self {
            updates,
            shown: Default::default(),
            at: (std::time::Instant::now(), 0),
            volume: (1.0, -1.0),
        })
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume.0 = volume;
    }

    pub fn show(&mut self, item: Option<&Item>, playing: bool, position_ms: u64, duration_ms: u64) {
        let track = item.map_or("", |item| item.video_id.as_str());
        let elapsed = self.at.0.elapsed().as_millis() as u64;
        let expected = self.at.1 + if self.shown.1 { elapsed } else { 0 };
        let jumped = expected.abs_diff(position_ms) >= SEEK_SLACK_MS;
        let shown = (track.to_owned(), playing, duration_ms);
        if self.shown == shown && self.volume.0 == self.volume.1 && !jumped && (!playing || elapsed < POSITION_EVERY_MS) {
            return;
        }
        let seeked = self.shown.0 == shown.0 && jumped;
        (self.shown, self.at) = (shown, (std::time::Instant::now(), position_ms));
        self.volume.1 = self.volume.0;
        let _ = self.updates.try_send(Update {
            item: item.cloned(),
            playing,
            position_ms,
            duration_ms,
            seeked,
            volume: self.volume.0,
        });
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
async fn serve(press: impl Fn(Action) + 'static, updates: async_channel::Receiver<Update>) -> mpris_server::zbus::Result<()> {
    use mpris_server::{Player, Time};

    let player = Player::builder(&format!("tubefast.instance{}", std::process::id()))
        .identity(crate::APP_NAME)
        .desktop_entry("tubefast")
        .can_play(true)
        .can_pause(true)
        .can_go_next(true)
        .can_go_previous(true)
        .can_seek(true)
        .build()
        .await?;
    let press = std::rc::Rc::new(press);
    let on = |action: fn() -> Action| {
        let press = press.clone();
        move |_: &Player| press(action())
    };
    player.connect_play(on(|| Action::Pause(false)));
    player.connect_pause(on(|| Action::Pause(true)));
    player.connect_stop(on(|| Action::Pause(true)));
    player.connect_play_pause(on(|| Action::Toggle));
    player.connect_next(on(|| Action::Next));
    player.connect_previous(on(|| Action::Previous));
    let seek_to = |to: Time| Action::Seek(to.as_millis().max(0) as u64);
    player.connect_set_position({
        let press = press.clone();
        move |_, _, to| press(seek_to(to))
    });
    player.connect_set_volume({
        let press = press.clone();
        move |_, volume| press(Action::Volume(volume as f32))
    });
    player.connect_seek({
        let press = press.clone();
        move |player, by| press(seek_to(player.position() + by))
    });

    let follow = async {
        let mut track = (String::new(), 0);
        while let Ok(update) = updates.recv().await {
            follow(&player, &mut track, update).await;
        }
    };
    futures_lite::future::or(player.run(), follow).await;
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
async fn follow(player: &mpris_server::Player, track: &mut (String, u64), update: Update) {
    use mpris_server::{Metadata, PlaybackStatus as Status, Time, TrackId};

    let id = update.item.as_ref().map_or("", |item| item.video_id.as_str());
    if (id, update.duration_ms) != (track.0.as_str(), track.1) {
        *track = (id.to_owned(), update.duration_ms);
        let mut metadata = Metadata::new();
        if let Some(item) = &update.item {
            let path = format!("/dev/tubefast/track/{}", item.video_id.replace('-', "_"));
            metadata.set_trackid(TrackId::try_from(path).ok());
            metadata.set_title(Some(&item.title));
            metadata.set_artist(Some([item.credit()]));
            let cover = crate::ytm::sized(&item.thumb, COVER_PX);
            metadata.set_art_url(Some(cover).filter(|cover| !cover.is_empty()));
            metadata.set_length(Some(Time::from_millis(update.duration_ms as i64)).filter(|_| update.duration_ms > 0));
        }
        let _ = player.set_metadata(metadata).await;
    }
    let status = match (&update.item, update.playing) {
        (None, _) => Status::Stopped,
        (Some(_), true) => Status::Playing,
        (Some(_), false) => Status::Paused,
    };
    if player.playback_status() != status {
        let _ = player.set_playback_status(status).await;
    }
    if (player.volume() - update.volume as f64).abs() > 0.001 {
        let _ = player.set_volume(update.volume as f64).await;
    }
    let at = Time::from_millis(update.position_ms as i64);
    player.set_position(at);
    if update.seeked {
        let _ = player.seeked(at).await;
    }
}

#[cfg(not(any(windows, unix)))]
pub struct Media;

#[cfg(not(any(windows, unix)))]
impl Media {
    pub fn new(_cc: &eframe::CreationContext<'_>, _press: impl Fn(Action) + Send + 'static) -> Option<Self> {
        None
    }

    pub fn show(&mut self, _item: Option<&Item>, _playing: bool, _position_ms: u64, _duration_ms: u64) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Color32, ColorImage};

    #[test]
    fn the_cover_handed_to_windows_opens_as_the_same_picture() {
        for width in 1..=5 {
            let pixels: Vec<Color32> = (0..width * 3).map(|at| Color32::from_rgb(at as u8 * 9, 200, at as u8)).collect();
            let bytes = bitmap(&ColorImage::new([width, 3], pixels.clone()));
            assert_eq!(bytes.len(), 54 + (width * 3).next_multiple_of(4) * 3);
            assert_eq!(bytes[2..6], (bytes.len() as u32).to_le_bytes());
            let start = 54 + (width * 3).next_multiple_of(4) * 2;
            assert_eq!(bytes[start..start + 3], [pixels[0].b(), pixels[0].g(), pixels[0].r()]);
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_reads_the_cover_back() {
        let picture = ColorImage::filled([40, 40], Color32::from_rgb(10, 20, 30));
        let bytes = bitmap(&picture);
        let stream = stream_of(&bytes).unwrap().OpenReadAsync().unwrap().get().unwrap();
        assert_eq!(stream.Size().unwrap(), bytes.len() as u64);
    }
}
