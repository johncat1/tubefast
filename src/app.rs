use crate::art::Art;
use crate::auth;
use crate::cache::{self, OWN_LYRICS, OwnHome, Store};
use crate::captions::{self, Captions};
use crate::diary::{Diary, Hearing};
use crate::discord::{Discord, Headline};
use crate::effects::Controls;
use crate::eq::{Equalizer, Tune};
use crate::finder;
use crate::game::{Watch, Wishes};
use crate::guard::{self, Part};
use crate::hotkeys::{self, Combo, Command, Hotkeys};
use crate::library::{
    self, Catalog, DropTarget, ItemKind, LibrarySort, LibraryTab, LibraryView, SidebarLayout, SidebarMode, SidebarSlot,
    usable_sidebar_width,
};
use crate::links::{self, Link};
use crate::media::Media;
use crate::meter::Kind;
use crate::mini::{Listening, Mini, Pictures, Press};
use crate::moment::{self, Moment};
use crate::network::{self, Network};
use crate::pins::{self, Pins};
use crate::playback::{self, Playback, Replaced, Signal, Sleep, SleepChoice};
use crate::player::{Player, Status};
use crate::plugins::{DISLIKES_KEPT, DataUsed, Plugins};
use crate::popup;
use crate::remote::Remote;
use crate::requests::{self, Ledger, SearchGate, Ticket, Typing};
use crate::scene::Scenery;
use crate::songs::Songs;
use crate::tapping::Tapping;
use crate::translate::{self, Failure};
use crate::tray::{self, Closing, Tray};
use crate::ui;
use crate::update::{self, Found, LATEST_RELEASE, Plan};
use crate::wake;
use crate::ytm::{
    Account, Client, FIRST_PUBLIC_ORDER, Item, Layout, LibraryParts, LibrarySource, Likes, Lyrics, Page, QUICK_PICKS, Section, Target,
    VIDEO_FRAME_HOST,
};
use crate::{APP_NAME, VERSION};
use eframe::egui::{self, Key, Modifiers, PointerButton};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NUDGE_MS: i32 = 500;
const FARTHEST_NUDGE_MS: i32 = 15_000;
const LYRICS_AHEAD_MS: u64 = 45_000;
const RECENT_LIMIT: usize = 100;
const CACHED_PAGES: usize = 24;
const PAGES_KEPT_ON_TRIM: usize = 8;
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(200);
const FRUGAL_SEARCH_DEBOUNCE: Duration = Duration::from_millis(700);
const TRANSLATIONS_KEPT: usize = 30;
const NOTICE_TIME: Duration = Duration::from_secs(6);
const FRESH: Duration = Duration::from_secs(30 * 60);
const FRUGAL_FRESH: Duration = Duration::from_secs(6 * 3600);
const LIKED_WHOLE: Duration = Duration::from_secs(24 * 3600);
const FRUGAL_LIKED_WHOLE: Duration = Duration::from_secs(7 * 24 * 3600);
const LIKE_SETTLES: Duration = Duration::from_secs(5 * 60);
const CHECK_ON_RETURN: Duration = Duration::from_secs(3 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(45 * 60);
const UPDATE_NOTICE_TIME: Duration = Duration::from_secs(20);
const RELEASE_NOTES: &str = include_str!("../RELEASE_NOTES.md");
const PROGRESS_TICK: Duration = Duration::from_millis(250);
const LONGEST_PASTE: usize = 30_000;
const UNSEEN_TICK: Duration = Duration::from_secs(5);
const COVERED_TICK: Duration = Duration::from_secs(30);
const REST_AFTER: Duration = Duration::from_secs(5);
const GAMING_TICK: Duration = Duration::from_secs(1);
const HOME_SEEDS: usize = 5;
const FRUGAL_HOME_SEEDS: usize = 2;
const LISTEN_AGAIN: usize = 13;
const LISTEN_AGAIN_FEWEST: usize = 3;
const COVER_LOOKUPS: usize = 2;
const QUEUED_COVERS: usize = 30;
const REMEMBERED_COVERS: usize = 1500;
pub const OVERLAY_OPACITY_MIN: f32 = 0.3;
const OVERLAY_OPACITY_DEFAULT: f32 = 0.9;
const WINDOW_KEY: &str = "window";
pub const WINDOW_SIZE: [f32; 2] = [1360.0, 860.0];
pub const QUEUE_WIDTH_DEFAULT: f32 = 336.0;
pub const QUEUE_WIDTH_MIN: f32 = 280.0;
pub const QUEUE_WIDTH_MAX: f32 = 480.0;
pub const WINDOW_MIN: [f32; 2] = [940.0, 600.0];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Home,
    Library,
    Search(String),
    Browse(String),
    Liked,
    Recent,
    Settings,
    Plugins,
    Stats,
}

pub enum Load {
    Loading,
    Ready(Box<Page>),
    Failed(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum AccentFrom {
    #[default]
    Cover,
    Style,
    Own,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Accent {
    pub from: AccentFrom,
    pub hue: f32,
    pub strength: f32,
}

impl Default for Accent {
    fn default() -> Self {
        Self {
            from: AccentFrom::Cover,
            hue: 0.09,
            strength: 0.45,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub volume: f32,
    pub liked: Vec<Item>,
    pub signed_out_liked: Option<Vec<Item>>,
    pub recent: Vec<Item>,
    pub pinned: Vec<Item>,
    pub sidebar: SidebarLayout,
    pub visitor: String,
    pub queue_open: bool,
    pub queue_width: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub account: Option<Account>,
    pub covers: Covers,
    pub queue: Vec<Item>,
    pub unshuffled: Vec<Item>,
    pub current: Option<usize>,
    pub position_ms: u64,
    pub lyrics_open: bool,
    pub lyrics_romanized: bool,
    pub lyrics_translated: bool,
    pub translation_language: String,
    pub discord: bool,
    pub discord_headline: Headline,
    pub discord_name: String,
    pub hotkeys: bool,
    pub hide_on_close: bool,
    #[serde(deserialize_with = "hotkeys::padded_combos")]
    pub hotkey_combos: [Option<Combo>; hotkeys::COUNT],
    pub overlay: bool,
    pub overlay_opacity: f32,
    pub overlay_position: Option<[f32; 2]>,
    pub equalizer: Equalizer,
    pub mini_spot: Option<[i32; 2]>,
    pub mini_bars: bool,
    pub overlay_controls: bool,
    pub overlay_next_up: bool,
    pub normalize_volume: bool,
    pub notes_seen: String,
    pub browser: String,
    pub beta_updates: bool,
    pub beta_stay: bool,
    pub moonlight: bool,
    pub auto_update: bool,
    pub ui_scale: Option<f32>,
    pub song_cache_mb: u32,
    pub keep_replays: bool,
    pub style: u8,
    pub accent: Accent,
    pub plugins: Plugins,
    pub disliked: Vec<String>,
    pub data_used: DataUsed,
}

pub enum Words {
    Loading,
    Ready(Lyrics),
    Missing,
    Failed,
}

pub enum Translation {
    Loading,
    Ready(Vec<Option<String>>),
    Failed(Failure),
}

pub struct Notice {
    pub text: String,
    pub action: Option<(&'static str, Action)>,
    until: Instant,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Covers {
    known: HashMap<String, String>,
    #[serde(skip)]
    wanted: RefCell<Vec<String>>,
}

impl Covers {
    pub fn of<'a>(&'a self, item: &'a Item) -> &'a str {
        if item.video_id.is_empty() || !item.thumb.contains(VIDEO_FRAME_HOST) {
            return &item.thumb;
        }
        match self.known.get(&item.video_id) {
            Some(cover) if !cover.is_empty() => cover,
            Some(_) => &item.thumb,
            None => {
                self.wanted.borrow_mut().push(item.video_id.clone());
                &item.thumb
            }
        }
    }
}

#[derive(Default)]
pub struct SignIn {
    pub cookie: String,
    pub busy: bool,
    pub status: String,
    pub browsers: Vec<auth::Installed>,
    pub chosen: usize,
    pub picking: bool,
}

pub struct FolderEditor {
    pub id: Option<String>,
    pub name: String,
    pub color: u8,
    pub focus: bool,
}

pub struct TagEditor {
    pub item: Item,
    pub draft: String,
    pub focus: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            volume: 0.8,
            liked: Vec::new(),
            signed_out_liked: None,
            recent: Vec::new(),
            pinned: Vec::new(),
            sidebar: SidebarLayout::default(),
            visitor: String::new(),
            queue_open: true,
            queue_width: QUEUE_WIDTH_DEFAULT,
            shuffle: false,
            repeat: Repeat::Off,
            account: None,
            covers: Covers::default(),
            queue: Vec::new(),
            unshuffled: Vec::new(),
            current: None,
            position_ms: 0,
            lyrics_open: false,
            lyrics_romanized: false,
            lyrics_translated: false,
            translation_language: translate::system_language(),
            discord: false,
            discord_headline: Headline::App,
            discord_name: String::new(),
            hotkeys: false,
            hide_on_close: false,
            hotkey_combos: hotkeys::standard_combos(),
            overlay: false,
            overlay_opacity: OVERLAY_OPACITY_DEFAULT,
            overlay_position: None,
            equalizer: Equalizer::default(),
            mini_spot: None,
            mini_bars: true,
            overlay_controls: true,
            overlay_next_up: true,
            normalize_volume: true,
            notes_seen: String::new(),
            browser: String::new(),
            beta_updates: false,
            beta_stay: false,
            moonlight: false,
            auto_update: true,
            ui_scale: None,
            song_cache_mb: crate::songs::USUAL_LIMIT,
            keep_replays: true,
            style: 0,
            accent: Accent::default(),
            plugins: Plugins::default(),
            disliked: Vec::new(),
            data_used: DataUsed::default(),
        }
    }
}

impl Saved {
    fn leave_account(&mut self) {
        self.account = None;
        if let Some(liked) = self.signed_out_liked.take() {
            self.liked = liked;
        }
    }
}

fn submitted(route: Route) -> Route {
    let Route::Search(text) = &route else { return route };
    match links::parse(text) {
        Some(Link::Song(id)) => Route::Search(links::song_url(&id)),
        Some(Link::Page(id)) => Route::Browse(id),
        None => route,
    }
}

fn find(yt: &Client, query: &str) -> Result<Page, String> {
    match links::parse(query) {
        Some(Link::Song(id)) => yt.song(&id),
        _ => yt.search(query),
    }
}

fn share_link(item: &Item) -> String {
    if item.is_song() {
        return links::song_url(&item.video_id);
    }
    if !item.browse_id.is_empty() {
        return format!("https://music.youtube.com/browse/{}", item.browse_id);
    }
    if !item.artist_id.is_empty() {
        return format!("https://music.youtube.com/channel/{}", item.artist_id);
    }
    if !item.album_id.is_empty() {
        return format!("https://music.youtube.com/browse/{}", item.album_id);
    }
    String::new()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Question {
    SignOut,
    ResetStats,
}

#[derive(Clone)]
pub enum Action {
    Go(Route),
    Back,
    Forward,
    Reload,
    ShowAll(usize),
    Play(Vec<Item>, usize),
    Jump(usize),
    PlayNext(Item),
    Enqueue(Item),
    Remove(usize),
    Toggle,
    Next,
    Previous,
    Seek(u64),
    Volume(f32),
    Like(Item),
    Share(Item),
    Pin(Item),
    ToggleSidebarPin(Item),
    SidebarMode(SidebarMode),
    SidebarCompact(bool),
    SidebarCollapsed(bool),
    SidebarWidth(f32),
    SidebarShowLiked(bool),
    SidebarShowRecent(bool),
    SidebarShowFilters(bool),
    SidebarKindFilter(Option<ItemKind>),
    SidebarToggleSearch,
    SidebarReorder(SidebarSlot, DropTarget),
    SidebarMoveStep(SidebarSlot, isize),
    SidebarReset,
    RestoreSidebar(Box<SidebarLayout>),
    ToggleFolder(String),
    OpenFolderEditor(Option<String>),
    CloseFolderEditor,
    SaveFolder {
        id: Option<String>,
        name: String,
        color: u8,
    },
    SetFolderColor(String, u8),
    DeleteFolder(String),
    AddToFolder(String, Item),
    RemoveFromFolder(String, String),
    OpenTagEditor(Item),
    CloseTagEditor,
    AddTag(String, String),
    RemoveTag(String, String),
    LibraryTab(LibraryTab),
    LibraryView(LibraryView),
    LibrarySort(LibrarySort),
    LibraryTag(Option<String>),
    LibraryFolder(Option<String>),
    ToggleQueue,
    QueueWidth(f32),
    ToggleShuffle,
    CycleRepeat,
    OpenSignIn,
    CloseSignIn,
    BrowserSignIn,
    CookieSignIn,
    PickBrowser(usize),
    ClosePicker,
    Ask(Option<Question>),
    SignOut,
    KeepOffline(Item),
    SwitchAccount(Account),
    Undo,
    GetUpdate,
    CheckForUpdate,
    AutoUpdate(bool),
    BetaUpdates(bool),
    StayOnBeta,
    Moonlight(bool),
    Style(u8),
    Accent(Accent),
    Plugins(Plugins),
    Dislike(Item),
    ResetData,
    ResetPlugins,
    TryPopup,
    TryLyrics,
    PasteLyrics(String),
    NudgeLyrics(i32),
    LyricsQuery(String),
    FindLyrics,
    MoveLyrics(bool),
    StartTapping,
    TapLine,
    UntapLine,
    StopTapping,
    LeaveBeta,
    OpenRelease,
    CloseNotes,
    #[cfg_attr(not(any(windows, unix)), allow(dead_code))]
    Pause(bool),
    Move(usize, usize),
    Expand(bool),
    ShowLyrics(bool),
    RomanizeLyrics(bool),
    TranslateLyrics(bool),
    TranslationLanguage(String),
    TranslationKeyTyped(String),
    TranslationKeyKept,
    ClearHistory,
    RestoreHistory(Vec<Item>),
    ShowOnDiscord(bool),
    DiscordHeadline(Headline),
    DiscordName(String),
    VolumeBy(f32),
    VolumePercent(i32),
    Mute,
    GlobalHotkeys(bool),
    HideOnClose(bool),
    UiScale(f32),
    SongCache(u32),
    ClearSongs,
    KeepReplays(bool),
    ResetStats,
    Equalize(bool),
    Tune(Tune),
    ScaleStep(i8),
    Record(Option<Command>),
    ResetHotkeys,
    ToggleOverlay,
    OverlayEnabled(bool),
    MiniBars(bool),
    OverlayOpacity(f32),
    OverlayMoved([f32; 2]),
    OverlayResetPosition,
    OverlaySnapped,
    OverlayControls(bool),
    OverlayNextUp(bool),
    EvenVolume(bool),
    Sleep(SleepChoice),
}

enum Event {
    MiniClosed,
    Network(Option<Network>),
    Page(Route, Ticket, Result<Box<Page>, String>),
    Part(Ticket, usize, Vec<Section>),
    CachedHome(Ticket, OwnHome),
    FullSection(Route, Ticket, usize, Target, Vec<Item>),
    KeptFailed(String),
    SignedIn(Result<(Account, String), String>),
    AccountRestored(String, Result<Account, String>),
    Library(Ticket, LibraryParts),
    Accounts(Ticket, Vec<Account>),
    Liked(Ticket, Likes),
    CachedLibrary(Ticket, cache::Library),
    LikeRejected(u64, Item, String),
    Cover(String, Option<String>),
    Release(Found, bool),
    Updated(Result<PathBuf, String>),
    Staged(String, Result<PathBuf, String>),
    Lyrics(u64, String, Result<Option<Lyrics>, String>, i32),
    FoundLyrics(u64, String, Option<Lyrics>),
    Translation(String, String, Result<Vec<Option<String>>, Failure>),
    Discord(bool),
    Pressed(Action),
}

#[cfg(feature = "capture")]
#[path = "capture.rs"]
mod capture;

pub struct App {
    #[cfg(feature = "capture")]
    capture: Option<capture::Capture>,
    #[cfg(feature = "capture")]
    first_update_seen: bool,
    #[cfg(feature = "capture")]
    first_update_ended: bool,
    #[cfg(feature = "capture")]
    home_phase_seen: bool,
    ctx: egui::Context,
    yt: Arc<Client>,
    events: Receiver<Event>,
    sender: Sender<Event>,
    autoplay: Option<String>,
    home_parts: Vec<(usize, Vec<Section>)>,
    home_cached: Option<OwnHome>,
    home_wants: HomeWants,
    own_home: Option<(u64, String)>,
    kept_library: cache::Library,
    library_asked: Option<Instant>,
    recent_likes: Vec<(Item, bool, Instant)>,
    pub volume_nudged: Option<Instant>,
    volume_before_mute: f32,
    home_is_own: bool,
    library_mark: Option<u64>,
    saved_position_ms: u64,
    moment: Moment,
    unseen_since: Option<Instant>,
    resting: bool,
    trimmed: bool,
    public_home_epoch: Option<u64>,
    disk: Option<Arc<Store>>,
    pub songs: Option<Arc<Songs>>,
    ledger: Ledger<Route>,
    searches: SearchGate<Route>,
    pub stale_results: Option<Route>,
    saver: auth::Saver,
    geometry: Option<String>,
    cancel_sign_in: Arc<AtomicBool>,
    restoring_account: bool,
    cover_queue: Vec<String>,
    cover_tried: HashSet<String>,
    pub fetching_all: HashSet<(Route, usize)>,
    cover_lookups: usize,
    media: Option<Media>,
    discord: Option<Discord>,
    hotkeys: Option<Hotkeys>,
    tray: Option<Tray>,
    game: Option<Watch>,
    remote: Option<Remote>,
    captions: Option<Captions>,
    pub tapping: Option<Tapping>,
    pub effects: Arc<Controls>,
    pub network: Option<Network>,
    window: isize,
    fitted: Option<egui::Vec2>,
    native_pixels: Option<f32>,
    zoom_pending: Option<(f32, Instant)>,
    zoom_immediate: bool,
    sized_for_zoom: f32,
    monitor_fit: Option<f32>,
    replaced: Option<Replaced>,
    growing: Option<(Route, usize, usize)>,
    playback: Arc<Mutex<Playback>>,
    synced: u64,
    pub sleep: Sleep,
    pub sign_in: Option<SignIn>,
    pub folder_editor: Option<FolderEditor>,
    pub asking: Option<Question>,
    pub pins: Arc<Pins>,
    pub pin_total: (usize, usize),
    pub diary: Diary,
    diary_seen: (u64, bool, usize),
    pub pin_progress: HashMap<String, (usize, usize)>,
    pins_seen: (u64, u64),
    pub tag_editor: Option<TagEditor>,
    pub sidebar_filter: String,
    pub sidebar_search_open: bool,
    pub sidebar_search_focus: bool,
    pub sidebar_kind: Option<ItemKind>,
    pub library_tab: LibraryTab,
    pub library_filter: String,
    pub library_tag: Option<String>,
    pub library_folder: Option<String>,
    catalog: Arc<Catalog>,
    library_loaded: Vec<LibrarySource>,
    pub library: Vec<Item>,
    pub accounts: Vec<Account>,
    pub player: Status,
    pub art: Art,
    pub scenery: Scenery,
    pub history: Vec<Route>,
    pub at: usize,
    pub pages: HashMap<Route, Load>,
    pub query: String,
    pub typed: Option<Instant>,
    pub focus_search: bool,
    pub expanded: bool,
    pub lyrics: Option<(String, Words)>,
    pub lyrics_nudge_ms: i32,
    pub lyrics_query: String,
    pub lyrics_searching: bool,
    pub moving_lyrics: bool,
    lyrics_turn: Arc<AtomicU64>,
    lyrics_ahead: String,
    song_number: u64,
    pub translation: Option<(String, String, Translation)>,
    pub translation_key: String,
    pub translation_draft: String,
    translations: HashMap<(String, String), Vec<Option<String>>>,
    pub title_bar: ui::TitleBar,
    pub saved: Saved,
    pub notice: Option<Notice>,
    pub update: Option<String>,
    pub updating: bool,
    pub staged: Option<(String, PathBuf)>,
    pub checking: bool,
    pub checked: Option<Instant>,
    pub check_failed: bool,
    in_use: bool,
    pub restart_when_staged: bool,
    moonlight_asked: bool,
    resume_after_restart: bool,
    pub beta_supported: bool,
    pub discord_linked: Option<bool>,
    pub hotkey_taken: Vec<Command>,
    pub recording: Option<Command>,
    mini: Option<Mini>,
    pub overlay_open: bool,
    pub overlay_origin: Option<[f32; 2]>,
    pub overlay_snapping: bool,
    pub queue_forced: bool,
    #[cfg(all(unix, not(target_os = "macos")))]
    pub layer_overlay: std::cell::OnceCell<Option<crate::overlay_wayland::Handle>>,
    pub notes: Vec<String>,
    restart: Option<PathBuf>,
    #[cfg(all(unix, not(target_os = "macos")))]
    parking: bool,
    #[cfg(all(unix, not(target_os = "macos")))]
    fresh_window: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, query: Option<String>, autoplay: bool, updated: bool) -> Self {
        #[cfg(feature = "capture")]
        crate::phase("creation callback");
        ui::install(&cc.egui_ctx);
        #[cfg(target_os = "macos")]
        cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Transparent(false));
        #[cfg(feature = "capture")]
        crate::phase("ui::install done");
        cc.egui_ctx.options_mut(|options| options.zoom_with_keyboard = false);
        wake::point_at_window(cc.egui_ctx.clone());
        let mut saved = starting_state(cc);
        if let Some(moment) = moment::file().and_then(|file| Moment::read(&file)) {
            moment.restore(&mut saved);
        }
        #[cfg(feature = "capture")]
        crate::phase("starting_state done");
        let translation_key = auth::load_translation_key().unwrap_or_default();
        let returning_user = saved.account.is_some() || !saved.pinned.is_empty() || !saved.recent.is_empty() || !saved.liked.is_empty();
        saved.sidebar.migrate(&saved.pinned, returning_user);
        saved.sidebar.width = usable_sidebar_width(saved.sidebar.width);
        saved.queue_width = usable_queue_width(saved.queue_width);
        saved.ui_scale = saved.ui_scale.and_then(crate::scale::sanitized);
        saved.song_cache_mb = crate::songs::sanitized(saved.song_cache_mb);
        saved.plugins = std::mem::take(&mut saved.plugins).sanitized();
        saved.equalizer = std::mem::take(&mut saved.equalizer).sanitized();
        if saved.data_used.since == 0 {
            saved.data_used = DataUsed::fresh();
        }
        let yt = Arc::new(Client::new(saved.visitor.clone()));
        yt.set_session(auth::load());
        #[cfg(feature = "capture")]
        crate::phase("auth::load done");
        let signed_in = yt.signed_in();
        if !signed_in {
            saved.leave_account();
        }
        let cached = if signed_in { saved.sidebar.cached_items(&[]) } else { Vec::new() };
        let catalog = Arc::new(Catalog::with_cache(&saved.pinned, &[], &cached));
        yt.act_as(saved.account.as_ref().map_or("", |account| &account.page));
        saved.current = saved.current.filter(|current| *current < saved.queue.len());
        let fresh_version = saved.notes_seen != VERSION && (updated || !saved.notes_seen.is_empty());
        saved.notes_seen = VERSION.to_owned();
        let ctx = cc.egui_ctx.clone();
        let (signals, signaled) = mpsc::channel();
        crate::plugins::save_data(saved.plugins.saving());
        let pins = Pins::open();
        let diary = Diary::open();
        if saved.keep_replays {
            pins.keep_replays(diary.replays(&saved.disliked));
        }
        let songs = Songs::open(saved.song_cache_mb, pins.wanted().iter().map(String::as_str));
        let mut player = Player::saving_into(songs.clone(), yt.clone(), {
            let signals = signals.clone();
            move || {
                let _ = signals.send(Signal::Changed);
            }
        });
        player.set_volume(saved.volume);
        player.use_system_output();
        let status = player.status();
        let effects = player.effects.clone();
        let playback = Playback::new(player, yt.clone(), signals.clone(), &saved);
        let playback = playback::run(playback, signaled);
        #[cfg(all(unix, not(target_os = "macos")))]
        tray::save_before_forced_exit({
            let playback = playback.clone();
            move || crate::parked::write_playback_of(&playback)
        });
        let (sender, events) = mpsc::channel();
        let media = Media::new(cc, move |action| {
            let _ = signals.send(Signal::Pressed(Box::new(action)));
        });
        #[cfg(feature = "capture")]
        crate::phase("media done");
        let discord = saved.discord.then(|| link_discord(&sender));
        let disk = Store::open();
        #[cfg(windows)]
        let media = media.map(|media| media.with_covers(yt.agent.clone(), disk.clone()));
        let mut app = Self {
            #[cfg(feature = "capture")]
            capture: capture::Capture::from_environment(),
            #[cfg(feature = "capture")]
            first_update_seen: false,
            #[cfg(feature = "capture")]
            first_update_ended: false,
            #[cfg(feature = "capture")]
            home_phase_seen: false,
            art: Art::new(wake::wake, yt.agent.clone(), disk.clone()),
            scenery: Scenery::default(),
            ctx,
            yt,
            events,
            sender,
            autoplay: query.clone().filter(|_| autoplay),
            home_parts: Vec::new(),
            home_cached: None,
            home_wants: HomeWants::default(),
            own_home: None,
            kept_library: cache::Library::default(),
            library_asked: None,
            recent_likes: Vec::new(),
            volume_nudged: None,
            volume_before_mute: 0.8,
            home_is_own: false,
            library_mark: None,
            saved_position_ms: 0,
            moment: Moment::default(),
            unseen_since: None,
            resting: false,
            trimmed: false,
            public_home_epoch: None,
            disk,
            songs,
            ledger: Ledger::new(),
            searches: SearchGate::new(),
            stale_results: None,
            saver: auth::Saver::new(),
            geometry: cc.storage.and_then(|storage| storage.get_string(WINDOW_KEY)),
            cancel_sign_in: Arc::default(),
            restoring_account: false,
            cover_queue: Vec::new(),
            cover_tried: HashSet::new(),
            fetching_all: HashSet::new(),
            cover_lookups: 0,
            media,
            discord,
            network: None,
            hotkeys: None,
            tray: None,
            game: None,
            remote: None,
            captions: None,
            tapping: None,
            effects,
            window: watched_window(cc),
            fitted: None,
            native_pixels: None,
            zoom_pending: None,
            zoom_immediate: true,
            sized_for_zoom: 1.0,
            monitor_fit: None,
            replaced: None,
            growing: None,
            playback,
            synced: 0,
            sleep: Sleep::Off,
            sign_in: None,
            folder_editor: None,
            asking: None,
            pins,
            pin_total: (0, 0),
            diary,
            diary_seen: (0, false, 0),
            pin_progress: HashMap::new(),
            pins_seen: (0, 0),
            tag_editor: None,
            sidebar_filter: String::new(),
            sidebar_search_open: false,
            sidebar_search_focus: false,
            sidebar_kind: None,
            library_tab: LibraryTab::All,
            library_filter: String::new(),
            library_tag: None,
            library_folder: None,
            catalog,
            library_loaded: Vec::new(),
            library: Vec::new(),
            accounts: Vec::new(),
            player: status,
            history: vec![Route::Home],
            at: 0,
            pages: HashMap::new(),
            query: String::new(),
            typed: None,
            focus_search: false,
            expanded: false,
            lyrics: None,
            lyrics_nudge_ms: 0,
            lyrics_query: String::new(),
            lyrics_searching: false,
            moving_lyrics: false,
            lyrics_turn: Arc::default(),
            lyrics_ahead: String::new(),
            song_number: 0,
            translation: None,
            translation_draft: translation_key.clone(),
            translation_key,
            translations: HashMap::new(),
            title_bar: ui::TitleBar::new(cc),
            saved,
            notice: None,
            update: None,
            updating: false,
            staged: None,
            checking: false,
            checked: None,
            check_failed: false,
            in_use: false,
            restart_when_staged: false,
            moonlight_asked: false,
            resume_after_restart: false,
            beta_supported: matches!(update::plan(), Plan::InPlace),
            discord_linked: None,
            hotkey_taken: Vec::new(),
            recording: None,
            mini: None,
            overlay_open: false,
            overlay_origin: None,
            overlay_snapping: false,
            queue_forced: false,
            #[cfg(all(unix, not(target_os = "macos")))]
            layer_overlay: std::cell::OnceCell::new(),
            notes: if fresh_version { release_notes(RELEASE_NOTES) } else { Vec::new() },
            restart: None,
            #[cfg(all(unix, not(target_os = "macos")))]
            parking: false,
            #[cfg(all(unix, not(target_os = "macos")))]
            fresh_window: false,
        };
        match query {
            Some(query) => {
                app.query = query.clone();
                app.go(Route::Search(query));
            }
            None => app.ensure(&Route::Home),
        }
        #[cfg(feature = "capture")]
        crate::phase("app built");
        app.restart_hotkeys();
        #[cfg(feature = "capture")]
        crate::phase("hotkeys done");
        app.restart_tray();
        app.tune();
        let sender = app.sender.clone();
        network::watch(move |found| {
            let _ = sender.send(Event::Network(found));
            wake::wake();
        });
        #[cfg(feature = "capture")]
        crate::phase("tray done");
        app.load_library(false);
        auth::secure_session_storage();
        auth::remove_leftover_sign_in_profiles();
        app.restore_account();
        app.check_for_update(true);
        let status = app.playback.lock().unwrap().player.status();
        app.pins.start(&app.songs, &app.yt, &app.disk, status);
        if crate::resuming() {
            app.playback.clone().lock().unwrap().press(Action::Toggle);
        }
        #[cfg(feature = "capture")]
        crate::phase("App::new end");
        app
    }

    pub fn beta_choice(&self) -> bool {
        self.beta_supported && update::is_beta(VERSION) && !self.follows_betas() && !self.saved.beta_stay
    }

    pub fn follows_betas(&self) -> bool {
        let early = update::is_beta(VERSION) || update::is_moonlight(VERSION);
        self.saved.beta_updates || self.saved.moonlight || self.saved.auto_update && early
    }

    fn restart_arguments(&self) -> Vec<String> {
        let resume = self.resume_after_restart.then(|| update::RESUME_FLAG.to_owned());
        crate::profile_arguments().into_iter().chain(resume).collect()
    }

    fn check_when_due(&mut self, in_use: bool) {
        let just_opened = in_use && !std::mem::replace(&mut self.in_use, in_use);
        let since = self.checked.map_or(Duration::ZERO, |checked| checked.elapsed());
        if self.saved.auto_update && !self.checking && !self.updating && check_due(since, just_opened, self.saved.plugins.hotspot_saver) {
            self.check_for_update(false);
        }
    }

    fn stage(&mut self, version: String) {
        self.updating = true;
        self.background(move |yt| {
            crate::meter::this_thread_loads(Kind::Updates);
            Some(Event::Staged(version.clone(), update::install(&yt.agent, &version)))
        });
    }

    fn on_moonlight(&self) -> bool {
        let staged = self.staged.as_ref().map(|(version, _)| version.as_str());
        update::is_moonlight(staged.unwrap_or(VERSION))
    }

    fn go_back(&mut self, words: &str, install: fn(&ureq::Agent, &[u8], &str) -> Result<PathBuf, String>) {
        let Ok(live_state) = serde_json::to_vec(&self.saved) else {
            self.saved.moonlight |= self.on_moonlight();
            self.notify("Your data could not be prepared for a backup, so nothing was changed.");
            return;
        };
        self.updating = true;
        self.resume_after_restart = self.playing();
        self.offer(
            format!("{words}. Your data is backed up first. {APP_NAME} restarts by itself."),
            None,
            UPDATE_NOTICE_TIME,
        );
        self.background(move |yt| {
            crate::meter::this_thread_loads(Kind::Updates);
            Some(Event::Updated(install(&yt.agent, &live_state, VERSION)))
        });
    }

    fn restart_into(&mut self, program: PathBuf) {
        self.restart = Some(program);
        tray::begin_quit();
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn check_for_update(&mut self, refresh_clients: bool) {
        if self.staged.is_some() && !cfg!(windows) {
            return;
        }
        self.checking = true;
        self.checked = Some(Instant::now());
        let asked = std::mem::take(&mut self.moonlight_asked);
        let lanes = update::Lanes {
            beta: self.follows_betas() && self.beta_supported,
            moonlight: self.saved.moonlight && self.beta_supported,
        };
        let current = self.staged.as_ref().map_or(VERSION, |(version, _)| version).to_owned();
        self.background(move |yt| {
            if refresh_clients {
                yt.refresh_clients();
            }
            Some(Event::Release(update::latest(&yt.agent, lanes, &current), asked))
        });
    }

    fn collect_saved(&mut self) {
        self.saved.visitor = self.yt.visitor();
        let playback = self.playback.clone();
        let mut playback = playback.lock().unwrap();
        self.sync(&mut playback);
        self.saved.position_ms = playback.position_ms();
        self.saved.data_used = self.saved.data_used.with(&crate::meter::collect());
    }

    fn save_library(&mut self, storage: &mut dyn eframe::Storage, closing: bool) {
        let mark = moment::library_mark(&mut self.saved);
        if closing || mark.is_none() || mark != self.library_mark {
            eframe::set_value(storage, eframe::APP_KEY, &self.saved);
            (self.library_mark, self.saved_position_ms) = (mark, self.saved.position_ms);
        }
    }

    fn save_moment(&mut self) {
        let moment = Moment::of(&self.saved, self.saved_position_ms);
        if moment != self.moment
            && let Some(file) = moment::file().filter(|_| !cfg!(test))
        {
            self.moment = moment.clone();
            self.saver.submit(move || moment.write(&file));
        }
    }

    fn publish_presence(&mut self) {
        let item = self.saved.current.and_then(|current| self.saved.queue.get(current));
        let playing = item.is_some() && !self.player.paused();
        let (position_ms, duration_ms) = (self.player.position_ms(), self.player.duration_ms());
        if let Some(media) = &mut self.media {
            #[cfg(all(unix, not(target_os = "macos")))]
            media.set_volume(self.saved.volume);
            media.show(item, playing, position_ms, duration_ms);
        }
        if let Some(remote) = &mut self.remote {
            remote.show(item, playing);
        }
        if let Some(discord) = self.discord.as_mut().filter(|_| !self.player.loading()) {
            let track = item.filter(|_| playing).map(|item| (item, self.saved.covers.of(item)));
            let (headline, name) = (self.saved.discord_headline, &self.saved.discord_name);
            let speed = f64::from(self.effects.speed().max(0.1));
            let real = |ms: u64| (ms as f64 / speed) as u64;
            discord.show(track, headline, name, real(position_ms), real(duration_ms));
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.offer(text, None, NOTICE_TIME);
    }

    fn offer(&mut self, text: impl Into<String>, action: Option<(&'static str, Action)>, lasts: Duration) {
        self.replaced = None;
        self.notice = Some(Notice {
            text: text.into(),
            action,
            until: Instant::now() + lasts,
        });
    }

    fn background(&self, work: impl FnOnce(&Client) -> Option<Event> + Send + 'static) {
        let (yt, sender) = (self.yt.clone(), self.sender.clone());
        std::thread::spawn(move || {
            if let Some(event) = work(&yt) {
                let _ = sender.send(event);
                wake::wake();
            }
        });
    }

    fn look_up_lyrics(&mut self) {
        let floating = self.captions.as_ref().is_some_and(Captions::wanted);
        if floating {
            self.fetch_next_lyrics();
        }
        let open = self.expanded && self.saved.lyrics_open;
        if !floating && !open {
            return;
        }
        let Some(song) = self.now_playing().cloned() else {
            return;
        };
        if self.lyrics.as_ref().is_some_and(|(known, _)| *known == song.video_id) {
            return;
        }
        self.lyrics_nudge_ms = 0;
        self.lyrics_searching = false;
        let turn = self.lyrics_turn.fetch_add(1, Relaxed) + 1;
        if self.player.loading() {
            self.lyrics = None;
            return;
        }
        let (song, seconds) = (song.clone(), self.player.duration_ms() / 1000);
        self.lyrics = Some((song.video_id.clone(), Words::Loading));
        let (yt, sender, disk) = (self.yt.clone(), self.sender.clone(), self.disk.clone());
        let turns = self.lyrics_turn.clone();
        std::thread::spawn(move || {
            crate::meter::this_thread_loads(Kind::Lyrics);
            let current = || turns.load(Relaxed) == turn;
            let send = |found, nudge_ms| {
                let _ = sender.send(Event::Lyrics(turn, song.video_id.clone(), found, nudge_ms));
                wake::wake();
            };
            let kept = disk.as_ref().and_then(|disk| disk.read_lyrics(&song.video_id));
            let settled = kept.as_ref().is_some_and(|kept| kept.settled());
            let nudge_ms = kept.as_ref().map_or(0, |kept| kept.nudge_ms);
            let kept = kept.map(|kept| kept.lyrics());
            if let Some(lyrics) = &kept {
                send(Ok(lyrics.clone()), nudge_ms);
            }
            if settled {
                return;
            }
            let found = yt.lyrics(&song, seconds, &current);
            if !current() {
                return;
            }
            if let (Ok(lyrics), Some(disk)) = (&found, &disk) {
                disk.write_lyrics(&song.video_id, lyrics.as_ref().or(kept.as_ref().and_then(|kept| kept.as_ref())));
            }
            match (&kept, &found) {
                (Some(Some(_)), Ok(None) | Err(_)) | (Some(None), Err(_)) => {}
                (Some(shown), Ok(lyrics)) if shown == lyrics => {}
                _ => send(found, nudge_ms),
            }
        });
    }

    fn fetch_next_lyrics(&mut self) {
        let (at, length) = (self.player.heard_ms(), self.player.duration_ms());
        if length == 0 || at + LYRICS_AHEAD_MS < length {
            return;
        }
        let next = self.saved.current.and_then(|current| self.saved.queue.get(current + 1));
        let (Some(song), Some(disk)) = (next.filter(|song| song.video_id != self.lyrics_ahead).cloned(), self.disk.clone()) else {
            return;
        };
        let Some(seconds) = crate::ytm::seconds_of(&song.duration) else {
            return;
        };
        self.lyrics_ahead.clone_from(&song.video_id);
        let yt = self.yt.clone();
        std::thread::spawn(move || {
            crate::meter::this_thread_loads(Kind::Lyrics);
            if disk.read_lyrics(&song.video_id).is_some_and(|kept| kept.settled()) {
                return;
            }
            if let Ok(found) = yt.lyrics(&song, seconds, &|| true)
                && disk.read_lyrics(&song.video_id).is_none_or(|kept| !kept.settled())
            {
                disk.write_lyrics(&song.video_id, found.as_ref());
            }
        });
    }

    fn keep_own_lyrics(&mut self, video_id: String, lyrics: Lyrics) {
        self.lyrics_turn.fetch_add(1, Relaxed);
        self.lyrics_searching = false;
        if let Some(disk) = self.disk.clone() {
            let (video_id, lyrics) = (video_id.clone(), lyrics.clone());
            std::thread::spawn(move || disk.write_lyrics(&video_id, Some(&lyrics)));
        }
        self.translation = None;
        self.lyrics = Some((video_id, Words::Ready(lyrics)));
    }

    fn show_mini(&mut self, shown: bool) {
        guard::forgive(Part::Mini);
        self.mini = None;
        self.saved.overlay = shown;
    }

    fn mind_mini(&mut self) {
        if !cfg!(windows) || !self.saved.overlay {
            if self.mini.take().is_some() || guard::stopped(Part::Mini) {
                self.effects.watch_mini(false);
            }
            return;
        }
        if let Some(spot) = self.mini.as_ref().and_then(Mini::take_landed) {
            self.saved.mini_spot = Some(spot);
        }
        let view = ui::mini_view(self);
        if let Some(mini) = self.mini.as_ref().filter(|mini| !mini.ended()) {
            mini.feed(view);
            return;
        }
        let pictures = Pictures {
            agent: self.yt.agent.clone(),
            disk: self.disk.clone(),
        };
        let listening = Listening {
            status: self.player.clone(),
            effects: self.effects.clone(),
        };
        let (playback, sender, window) = (Arc::downgrade(&self.playback), self.sender.clone(), self.window);
        let press = move |press: Press| {
            let action = match press {
                Press::Previous => Action::Previous,
                Press::Toggle => Action::Toggle,
                Press::Next => Action::Next,
                Press::Open => return tray::come_forward(window),
                Press::Close => {
                    let _ = sender.send(Event::MiniClosed);
                    return wake::wake();
                }
            };
            if let Some(playback) = playback.upgrade() {
                playback.lock().unwrap().press(action);
                wake::wake();
            }
        };
        self.mini = Some(Mini::start(self.ctx.clone(), listening, view, pictures, press));
    }

    fn feed_captions(&mut self) {
        let playing_now = self.now_playing().map(|song| song.video_id.as_str());
        if self
            .tapping
            .as_ref()
            .is_some_and(|tapping| Some(tapping.video_id.as_str()) != playing_now)
        {
            self.tapping = None;
        }
        let tint = self
            .now_playing()
            .and_then(|song| self.art.get(&self.ctx, &song.thumb, 64.0))
            .map_or(egui::Color32::from_gray(120), |cover| cover.tint);
        let playing = self
            .saved
            .current
            .and_then(|at| self.saved.queue.get(at))
            .map(|item| item.video_id.as_str());
        let Some(captions) = &mut self.captions else { return };
        let words = self
            .lyrics
            .as_ref()
            .filter(|(video_id, _)| playing == Some(video_id))
            .map(|(_, words)| words);
        let song = playing.map(|video_id| captions::Song {
            video_id,
            number: self.song_number,
            length_ms: self.player.duration_ms(),
            lyrics: match words {
                Some(Words::Ready(lyrics)) => Some(lyrics),
                _ => None,
            },
            nudge_ms: self.lyrics_nudge_ms,
            missing: matches!(words, Some(Words::Missing)),
            tint,
        });
        captions.feed(song);
        if let Some(moved) = captions.take_moved() {
            let plugins = &mut self.saved.plugins;
            plugins.lyrics_spot = moved.spot;
            plugins.lyrics_size = moved.size.unwrap_or(plugins.lyrics_size);
        }
    }

    fn look_up_translation(&mut self) {
        let wanted = self.saved.lyrics_translated && self.saved.lyrics_open && self.expanded && !self.translation_key.is_empty();
        if !wanted {
            return;
        }
        let (video_id, lines) = match &self.lyrics {
            Some((video_id, Words::Ready(lyrics))) => (
                video_id.clone(),
                lyrics.lines.iter().map(|(_, line)| line.clone()).collect::<Vec<_>>(),
            ),
            _ => return,
        };
        let target = self.saved.translation_language.clone();
        if self
            .translation
            .as_ref()
            .is_some_and(|(known, language, _)| *known == video_id && *language == target)
        {
            return;
        }
        if let Some(done) = self.translations.get(&(video_id.clone(), target.clone())) {
            self.translation = Some((video_id, target, Translation::Ready(done.clone())));
            return;
        }
        let key = self.translation_key.clone();
        self.translation = Some((video_id.clone(), target.clone(), Translation::Loading));
        self.background(move |yt| {
            crate::meter::this_thread_loads(Kind::Lyrics);
            let found = match translate::read_cache(&video_id, &target, lines.len()) {
                Some(stored) => Ok(stored),
                None => {
                    let texts: Vec<&str> = lines.iter().map(String::as_str).collect();
                    let fresh = translate::translate(&yt.agent, &key, &texts, &target);
                    if let Ok(done) = &fresh {
                        translate::write_cache(&video_id, &target, done);
                    }
                    fresh
                }
            };
            Some(Event::Translation(video_id, target, found))
        });
    }

    fn look_up_covers(&mut self) {
        let wanted = self.saved.covers.wanted.take();
        let only = crate::plugins::frugal().then(|| self.now_playing().map_or("", |song| &song.video_id).to_owned());
        self.queue_covers(wanted, only.as_deref());
        while self.cover_lookups < COVER_LOOKUPS {
            let Some(video_id) = self.cover_queue.pop() else { break };
            self.cover_lookups += 1;
            self.background(move |yt| {
                let cover = yt.cover(&video_id).ok();
                Some(Event::Cover(video_id, cover))
            });
        }
    }

    fn queue_covers(&mut self, wanted: Vec<String>, only: Option<&str>) {
        let allowed = |video_id: &String| only.is_none_or(|only| only == video_id);
        for postponed in self.cover_queue.extract_if(.., |video_id| !allowed(video_id)) {
            self.cover_tried.remove(&postponed);
        }
        for video_id in wanted.into_iter().filter(allowed) {
            if self.cover_tried.insert(video_id.clone()) {
                self.cover_queue.push(video_id);
            }
        }
        let extra = self.cover_queue.len().saturating_sub(QUEUED_COVERS);
        for skipped in self.cover_queue.drain(..extra) {
            self.cover_tried.remove(&skipped);
        }
    }

    fn who(&self) -> Option<String> {
        if !self.yt.signed_in() {
            return Some(String::new());
        }
        let account = self.saved.account.as_ref()?;
        Some(format!("{}\n{}", account.page, account.name))
    }

    fn load_library(&mut self, everything: bool) {
        if !self.yt.signed_in() {
            return;
        }
        let batch = self.ledger.begin(Route::Library);
        self.library_asked = Some(Instant::now());
        let kept = self.disk.clone().zip(self.who()).filter(|_| self.kept_library.liked_at == 0);
        let known: Vec<String> = match self.saved.signed_out_liked {
            Some(_) => self.saved.liked.iter().map(|song| song.video_id.clone()).collect(),
            None => Vec::new(),
        };
        let (yt, sender, mut library) = (self.yt.clone(), self.sender.clone(), self.kept_library.clone());
        let frugal = crate::plugins::frugal();
        std::thread::spawn(move || {
            let send = |event| {
                let _ = sender.send(event);
                wake::wake();
            };
            if let Some(found) = kept.and_then(|(disk, who)| disk.read_library(&who)) {
                library = found.clone();
                send(Event::CachedLibrary(batch, found));
            }
            let (items, likes, every_like) = library_needs(&library, everything, frugal);
            let (yt, send) = (&yt, &send);
            std::thread::scope(|scope| {
                if items {
                    scope.spawn(move || yt.library().map(|parts| send(Event::Library(batch, parts))));
                    scope.spawn(move || yt.accounts().map(|accounts| send(Event::Accounts(batch, accounts))));
                }
                if likes {
                    let known = if every_like { &[][..] } else { &known[..] };
                    scope.spawn(move || yt.liked(known).map(|likes| send(Event::Liked(batch, likes))));
                }
            });
        });
    }

    fn keep_library(&mut self) {
        if let (Some(disk), Some(who), true) = (self.disk.clone(), self.who(), self.yt.signed_in()) {
            self.kept_library.items.clone_from(&self.library);
            self.kept_library.accounts.clone_from(&self.accounts);
            let (epoch, library) = (disk.epoch(), self.kept_library.clone());
            self.saver.submit(move || disk.write_library(epoch, &who, &library));
        }
    }

    fn with_recent_likes(&mut self, mut songs: Vec<Item>) -> Vec<Item> {
        self.recent_likes.retain(|(_, _, at)| at.elapsed() < LIKE_SETTLES);
        for (item, liked, _) in &self.recent_likes {
            let at = songs.iter().position(|song| song.key() == item.key());
            match (at, liked) {
                (None, true) => songs.insert(0, item.clone()),
                (Some(at), false) => drop(songs.remove(at)),
                _ => {}
            }
        }
        songs
    }

    fn restore_account(&mut self) {
        let Some(session) = self
            .yt
            .session()
            .filter(|_| self.saved.account.is_none() && !self.restoring_account)
        else {
            return;
        };
        self.restoring_account = true;
        self.background(move |yt| Some(Event::AccountRestored(session, yt.current_account())));
    }

    fn refresh(&mut self) {
        self.ledger.start_over();
        self.searches.drop_waiting();
        self.fetching_all.clear();
        self.stale_results = None;
        self.pages.clear();
        self.library.clear();
        self.library_loaded.clear();
        self.kept_library = cache::Library::default();
        self.library_asked = None;
        self.recent_likes.clear();
        self.rebuild_catalog();
        self.ensure(&self.route().clone());
        self.load_library(false);
        self.restore_account();
    }

    fn start_sign_in(&mut self, status: &str, cookie: impl FnOnce() -> Result<String, String> + Send + 'static) {
        if let Some(sign_in) = &mut self.sign_in {
            sign_in.busy = true;
            sign_in.status = status.to_owned();
        }
        self.background(move |yt| {
            let signed = cookie().and_then(|cookie| Ok((yt.sign_in(cookie.clone())?, yt.session().unwrap_or(cookie))));
            Some(Event::SignedIn(signed))
        });
    }

    fn launch_browser_sign_in(&mut self) {
        self.cancel_sign_in.store(true, Relaxed);
        self.cancel_sign_in = Arc::default();
        let cancel = self.cancel_sign_in.clone();
        let browser = self
            .sign_in
            .as_ref()
            .and_then(|sign_in| sign_in.browsers.get(sign_in.chosen).cloned());
        self.start_sign_in("Finish signing in in the browser window. It closes by itself.", move || {
            auth::browser_sign_in(&cancel, &browser.ok_or(auth::NO_BROWSER)?)
        });
    }

    fn sign_out(&mut self) {
        self.asking = None;
        self.saver.submit(auth::forget);
        self.pins.leave_account();
        self.pins_changed();
        self.leave_session();
    }

    fn leave_session(&mut self) {
        if let Some(disk) = self.disk.clone() {
            disk.invalidate();
            self.saver.submit(move || disk.wipe());
        }
        self.yt.set_session(None);
        self.yt.act_as("");
        self.accounts.clear();
        self.saved.leave_account();
        self.refresh();
    }

    fn rebuild_home(&mut self) {
        if self.yt.signed_in() {
            return;
        }
        self.home_wants = HomeWants::OnlyFresh;
        if let Some(disk) = self.disk.clone() {
            self.saver.submit(move || disk.forget_own_home());
        }
        self.pages.remove(&Route::Home);
        self.ledger.forget(&Route::Home);
        if *self.route() == Route::Home {
            self.ensure(&Route::Home);
        }
    }

    fn home_arrived(&self) -> bool {
        self.home_parts.iter().any(|(order, _)| *order > 0)
    }

    fn cached_home_page(&self, cached: &OwnHome, partial: bool) -> Page {
        let own = self.home_parts.iter().filter(|(order, _)| *order == 0);
        let mut sections: Vec<Section> = own.chain(cached).flat_map(|(_, sections)| sections.iter().cloned()).collect();
        for section in &mut sections {
            section.items.retain(|item| !self.saved.disliked.contains(&item.video_id));
        }
        self.home_page_from(sections, partial)
    }

    fn home_page(&self, partial: bool) -> Page {
        let sections = self.home_parts.iter().flat_map(|(_, sections)| sections.iter().cloned()).collect();
        self.home_page_from(sections, partial)
    }

    fn home_page_from(&self, sections: Vec<Section>, partial: bool) -> Page {
        if self.home_is_own {
            return Page {
                cut_short: false,
                header: None,
                sections,
                partial,
            };
        }
        Self::home_page_of(sections, partial)
    }

    fn home_page_of(mut sections: Vec<Section>, partial: bool) -> Page {
        if let Some(at) = sections.iter().position(|section| section.title == QUICK_PICKS) {
            sections[..=at].rotate_right(1);
        }
        Page {
            cut_short: false,
            header: None,
            sections,
            partial,
        }
    }

    pub fn route(&self) -> &Route {
        &self.history[self.at]
    }

    pub fn ui_scale(&self) -> Option<f32> {
        let native = self.native_pixels?;
        Some(crate::scale::compose(
            self.desktop_scale(native),
            self.saved.ui_scale,
            self.monitor_fit_or_unknown(),
        ))
    }

    pub fn relative_fit(&self) -> f32 {
        let absolute = crate::scale::largest_option_up_to(self.monitor_fit_or_unknown());
        (absolute / self.desktop_scale(self.native_pixels.unwrap_or(1.0))).clamp(crate::scale::RELATIVE_MIN, crate::scale::RELATIVE_MAX)
    }

    fn desktop_scale(&self, native: f32) -> f32 {
        if native > 1.0 { native } else { crate::scale::detected() }
    }

    fn monitor_fit_or_unknown(&self) -> f32 {
        self.monitor_fit.unwrap_or(crate::scale::UNKNOWN_FIT)
    }

    fn step_scale(&mut self, direction: i8) {
        let fit = self.relative_fit();
        let options: Vec<f32> = crate::scale::RELATIVE.into_iter().filter(|scale| *scale <= fit + 0.01).collect();
        let current = self.saved.ui_scale.unwrap_or(1.0);
        let next = if direction > 0 {
            options.into_iter().find(|scale| *scale > current + 0.01)
        } else {
            options.into_iter().rev().find(|scale| *scale < current - 0.01)
        };
        if let Some(scale) = next {
            self.saved.ui_scale = Some(scale);
            self.zoom_immediate = true;
            self.notify(format!("Interface scale {}", crate::scale::label(scale)));
        }
    }

    fn keep_window_on_screen(
        &mut self,
        ctx: &egui::Context,
        size: egui::Vec2,
        monitor: Option<egui::Vec2>,
        minimized: bool,
        resizable: bool,
    ) {
        let fit = |target: [f32; 2]| match monitor {
            Some(monitor) => egui::vec2(target[0].min(monitor.x * 0.95), target[1].min(monitor.y * 0.9)),
            None => egui::vec2(target[0], target[1]),
        };
        let (wanted, floor) = (fit(WINDOW_SIZE), fit(WINDOW_MIN));
        let overflows = monitor.is_some_and(|monitor| size.x > monitor.x + 1.0 || size.y > monitor.y + 1.0);
        if !overflows {
            self.fitted = None;
        }
        if !minimized && resizable && overflows {
            if self.fitted != Some(wanted) {
                self.fitted = Some(wanted);
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(floor));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(wanted));
            }
        } else if !minimized && (size.x < floor.x - 1.0 || size.y < floor.y - 1.0) {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(wanted));
        }
    }

    pub fn queue_shown(&self) -> bool {
        self.saved.queue_open && (self.queue_forced || self.now_playing().is_some())
    }

    pub fn now_playing(&self) -> Option<&Item> {
        self.saved.queue.get(self.saved.current?)
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    pub fn http_agent(&self) -> ureq::Agent {
        self.yt.agent.clone()
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    pub fn art_store(&self) -> Option<Arc<Store>> {
        self.disk.clone()
    }

    pub fn playing(&self) -> bool {
        self.saved.current.is_some() && !self.player.paused()
    }

    pub fn catalog(&self) -> Arc<Catalog> {
        Arc::clone(&self.catalog)
    }

    fn rebuild_catalog(&mut self) {
        let cached = if self.yt.signed_in() {
            self.saved.sidebar.cached_items(&self.library_loaded)
        } else {
            Vec::new()
        };
        self.catalog = Arc::new(Catalog::with_cache(&self.saved.pinned, &self.library, &cached));
    }

    fn ensure(&mut self, route: &Route) {
        if self.pages.contains_key(route)
            || matches!(
                route,
                Route::Library | Route::Liked | Route::Recent | Route::Settings | Route::Plugins | Route::Stats
            )
        {
            return;
        }
        if self.pages.len() >= CACHED_PAGES {
            let kept = &self.history[self.history.len().saturating_sub(PAGES_KEPT_ON_TRIM)..];
            let evicted: Vec<Route> = self.pages.keys().filter(|cached| !kept.contains(cached)).cloned().collect();
            for gone in &evicted {
                self.pages.remove(gone);
                self.ledger.forget(gone);
                self.searches.withdraw(gone);
            }
        }
        self.pages.insert(route.clone(), Load::Loading);
        if *route == Route::Home {
            self.home_parts.clear();
            self.home_cached = None;
        }
        self.ledger.begin(route.clone());
        if matches!(route, Route::Search(_)) {
            let (start, displaced) = self.searches.admit(route.clone());
            if let Some(displaced) = displaced {
                self.pages.remove(&displaced);
                self.ledger.forget(&displaced);
            }
            if !start {
                return;
            }
        }
        self.start_load(route);
    }

    fn write_public_home(&mut self) {
        let (Some(disk), Some(epoch)) = (self.disk.clone(), self.public_home_epoch.take()) else {
            return;
        };
        if self.yt.signed_in() {
            return;
        }
        let sections = public_sections(&self.home_parts);
        self.saver.submit(move || disk.write_home(epoch, sections));
    }

    fn write_own_home(&mut self) {
        let (Some(disk), Some((epoch, who))) = (self.disk.clone(), self.own_home.take()) else {
            return;
        };
        if self.who().as_ref() == Some(&who) {
            let home: OwnHome = self.home_parts.iter().filter(|(order, _)| *order > 0).cloned().collect();
            self.saver.submit(move || disk.write_own_home(epoch, &who, &home));
        }
    }

    fn start_load(&mut self, route: &Route) {
        let Some(ticket) = self.ledger.current(route) else { return };
        let seeds = if *route == Route::Home { self.home_seeds() } else { Vec::new() };
        if *route == Route::Home {
            self.home_is_own = !seeds.is_empty();
            let popular = !self.yt.signed_in() && seeds.is_empty();
            self.public_home_epoch = self.disk.as_ref().filter(|_| popular).map(|disk| disk.epoch());
            let own = self.disk.as_ref().filter(|_| !popular).map(|disk| disk.epoch());
            self.own_home = own.zip(self.who());
            if let Some(again) = listen_again(&self.saved.recent, &self.saved.disliked) {
                let _ = self.sender.send(Event::Part(ticket, 0, vec![again]));
            }
        }
        if let Route::Browse(id) = route
            && let Some(pin) = self.pins.get(id).filter(|_| !self.pins.allowed())
        {
            let _ = self.sender.send(Event::Page(route.clone(), ticket, Ok(Box::new(pin.page()))));
            wake::wake();
            return;
        }
        let (yt, sender, route) = (self.yt.clone(), self.sender.clone(), route.clone());
        let wants = if route == Route::Home {
            std::mem::take(&mut self.home_wants)
        } else {
            HomeWants::OnlyFresh
        };
        let kept = self.disk.clone().filter(|_| wants != HomeWants::OnlyFresh);
        let who = self.own_home.as_ref().map(|(_, who)| who.clone());
        let public = self.public_home_epoch.is_some();
        let patience = if crate::plugins::frugal() { FRUGAL_FRESH } else { FRESH };
        std::thread::spawn(move || {
            let found = kept.and_then(|disk| match who {
                Some(who) => disk.read_own_home(&who),
                None if public => disk
                    .read_public_home()
                    .map(|(sections, age)| (vec![(FIRST_PUBLIC_ORDER, sections)], age)),
                None => None,
            });
            if let Some((home, age)) = found {
                let _ = sender.send(Event::CachedHome(ticket, home));
                wake::wake();
                if wants == HomeWants::Anything && age < patience {
                    let _ = sender.send(Event::Page(route, ticket, Ok(Box::default())));
                    wake::wake();
                    return;
                }
            }
            let emit = |order: usize, sections: Vec<Section>| {
                let _ = sender.send(Event::Part(ticket, order, sections));
                wake::wake();
            };
            if matches!(
                route,
                Route::Library | Route::Liked | Route::Recent | Route::Settings | Route::Plugins | Route::Stats
            ) {
                return;
            }
            let result = guard::attempt(|| match &route {
                Route::Home => yt.home(&seeds, &emit).map(|()| Page::default()),
                Route::Search(query) => find(&yt, query),
                Route::Browse(id) => yt.browse(id, &|page| {
                    let _ = sender.send(Event::Page(route.clone(), ticket, Ok(Box::new(page.clone()))));
                    wake::wake();
                }),
                _ => Ok(Page::default()),
            });
            let result = result.unwrap_or_else(|| Err("Something on this page couldn't be read.".to_owned()));
            let _ = sender.send(Event::Page(route, ticket, result.map(Box::new)));
            wake::wake();
        });
    }

    fn note_unseen(&mut self, ctx: &egui::Context, unseen: bool) {
        let watched = !unseen && !self.gaming() && (self.saved.plugins.visualizer || self.saved.plugins.motion) && ui::watched(ctx);
        self.effects.watch(watched);
        crate::sight::moving(!unseen && self.playing());
        if !unseen {
            self.unseen_since = None;
            self.resting = false;
            self.trimmed = false;
            return;
        }
        let since = *self.unseen_since.get_or_insert_with(Instant::now);
        let left = REST_AFTER.saturating_sub(since.elapsed());
        if !left.is_zero() {
            ctx.request_repaint_after(left);
        } else if !self.resting {
            self.resting = true;
            self.scenery.rest();
            ctx.request_repaint();
        } else if !std::mem::replace(&mut self.trimmed, true) {
            tray::give_back_memory();
        }
    }

    fn progress_tick(&self, unseen: bool, watched: bool) -> Duration {
        let overlay = !cfg!(windows) && self.saved.overlay && self.overlay_open;
        if self.gaming() && (overlay || !unseen && watched) {
            GAMING_TICK
        } else if overlay || !unseen && watched {
            PROGRESS_TICK
        } else if unseen {
            UNSEEN_TICK
        } else {
            COVERED_TICK
        }
    }

    fn home_seeds(&self) -> Vec<Item> {
        let wanted = if crate::plugins::frugal() { FRUGAL_HOME_SEEDS } else { HOME_SEEDS };
        own_taste(&self.saved.recent, &self.saved.liked, &self.saved.disliked, wanted)
    }

    fn go(&mut self, route: Route) {
        if *self.route() == route {
            return;
        }
        if route == Route::Home && !self.home_is_own && !self.home_seeds().is_empty() {
            self.pages.remove(&Route::Home);
            self.ledger.forget(&Route::Home);
        }
        let patience = if crate::plugins::frugal() { FRUGAL_FRESH } else { FRESH };
        if matches!(route, Route::Library | Route::Liked) && self.library_asked.is_some_and(|asked| asked.elapsed() >= patience) {
            self.load_library(false);
        }
        if matches!((self.route(), &route), (Route::Search(_), Route::Search(_))) {
            let leaving = self.route().clone();
            let has_results = matches!(self.pages.get(&leaving), Some(Load::Ready(_)));
            self.stale_results = requests::dimmed_results(&leaving, has_results, self.stale_results.take());
            self.history[self.at] = route;
        } else {
            self.stale_results = None;
            self.history.truncate(self.at + 1);
            self.history.push(route);
            self.at += 1;
        }
        self.ensure(&self.route().clone());
    }

    fn step(&mut self, at: usize) {
        self.at = at;
        self.stale_results = None;
        let route = self.route().clone();
        if let Route::Search(query) = &route {
            self.query = query.clone();
        }
        self.ensure(&route);
    }

    fn growing_list(&self, items: &[Item]) -> Option<(Route, usize, usize)> {
        let Some(Load::Ready(page)) = self.pages.get(self.route()) else {
            return None;
        };
        let first = items.first().map(|item| &item.video_id);
        let at = page
            .sections
            .iter()
            .position(|section| section.items.first().map(|item| &item.video_id) == first)?;
        page.partial.then(|| (self.route().clone(), at, page.sections[at].items.len()))
    }

    fn grow_queue(&mut self, route: &Route, page: &Page, playback: &mut Playback) {
        let Some((from, at, offered)) = &mut self.growing else { return };
        if from != route {
            return;
        }
        let Some(section) = page.sections.get(*at) else { return };
        let fresh = section.items.iter().skip(*offered).filter(|item| item.is_song()).cloned();
        *offered = section.items.len();
        playback.extend(fresh);
        if !page.partial {
            self.growing = None;
        }
    }

    fn play(&mut self, playback: &mut Playback, items: Vec<Item>, index: usize) {
        self.growing = None;
        if let Some(replaced) = playback.play(items, index) {
            self.offer("Queue replaced", Some(("Undo", Action::Undo)), NOTICE_TIME);
            self.replaced = Some(replaced);
        }
    }

    fn pop_up(&self, item: &Item, window: isize) {
        let scale = popup::scale_over(window);
        let (paper, words) = ui::popup_words(&self.ctx, item, scale);
        let songs = popup::Songs {
            agent: self.yt.agent.clone(),
            disk: self.disk.clone(),
        };
        popup::announce(window, self.saved.plugins.popup_corner, item, paper, words, scale, songs);
    }

    fn sync(&mut self, playback: &mut Playback) {
        self.saved.volume = playback.player.volume();
        self.sleep = playback.sleep();
        let started = playback.take_started();
        if let Some(item) = started.last()
            && self.saved.plugins.song_popup
            && !guard::stopped(Part::Popup)
            && let Some(window) = popup::in_front(self.window)
        {
            self.pop_up(item, window);
        }
        for item in started {
            self.saved.recent.retain(|recent| recent.video_id != item.video_id);
            self.saved.recent.insert(0, item);
        }
        self.saved.recent.truncate(RECENT_LIMIT);
        if let Some(message) = playback.take_problem() {
            self.notify(message);
        }
        if playback.version() != self.synced {
            self.synced = playback.version();
            self.saved.queue = playback.queue().to_vec();
            self.saved.unshuffled = playback.unshuffled().to_vec();
            self.saved.current = playback.current();
            self.saved.repeat = playback.repeat();
            self.saved.shuffle = playback.shuffle();
        }
    }

    fn drain(&mut self, playback: &mut Playback) -> Option<Duration> {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Part(ticket, order, mut sections) if self.ledger.is_current(&Route::Home, ticket) => {
                    for section in &mut sections {
                        section.items.retain(|item| !self.saved.disliked.contains(&item.video_id));
                    }
                    self.home_parts.push((order, sections));
                    self.home_parts.sort_by_key(|(order, _)| *order);
                    if self.home_cached.is_none() {
                        self.pages.insert(Route::Home, Load::Ready(Box::new(self.home_page(true))));
                    }
                }
                Event::Part(..) => {}
                Event::CachedHome(ticket, home) if self.ledger.is_current(&Route::Home, ticket) && !self.home_arrived() => {
                    let page = self.cached_home_page(&home, true);
                    self.pages.insert(Route::Home, Load::Ready(Box::new(page)));
                    self.home_cached = Some(home);
                }
                Event::CachedHome(..) => {}
                Event::FullSection(route, ticket, at, target, items) => {
                    if self.ledger.is_current(&route, ticket)
                        && let Some(Load::Ready(page)) = self.pages.get_mut(&route)
                    {
                        settle_section(page, at, &target, items);
                    }
                    self.fetching_all.remove(&(route, at));
                }
                Event::Page(route, ticket, result) => {
                    if matches!(route, Route::Search(_))
                        && let Some(next) = self.searches.finished()
                    {
                        self.start_load(&next);
                    }
                    if self.ledger.is_current(&route, ticket) {
                        self.settle_page(route, result, playback);
                    }
                }
                Event::KeptFailed(message) => self.notify(message),
                Event::Library(batch, _) if !self.ledger.is_current(&Route::Library, batch) => {}
                Event::CachedLibrary(batch, kept) if self.ledger.is_current(&Route::Library, batch) => {
                    if self.library_loaded.is_empty() {
                        self.library.clone_from(&kept.items);
                        self.rebuild_catalog();
                    }
                    if self.accounts.is_empty() {
                        self.accounts.clone_from(&kept.accounts);
                    }
                    self.kept_library = kept;
                }
                Event::CachedLibrary(..) => {}
                Event::Library(_, parts) => {
                    if parts.iter().all(|(_, items)| items.is_some()) {
                        self.kept_library.items_at = cache::stamp();
                    }
                    for (source, items) in &parts {
                        if items.is_some() && !self.library_loaded.contains(source) {
                            self.library_loaded.push(*source);
                        }
                    }
                    self.library = library::merge_library(&self.library, parts);
                    self.saved
                        .sidebar
                        .reconcile(&self.saved.pinned, &self.library, &self.library_loaded);
                    self.rebuild_catalog();
                    self.keep_library();
                }
                Event::Accounts(batch, accounts) if self.yt.signed_in() && self.ledger.is_current(&Route::Library, batch) => {
                    self.accounts = accounts;
                    self.keep_library();
                }
                Event::Accounts(..) => {}
                Event::Liked(batch, likes) if self.yt.signed_in() && self.ledger.is_current(&Route::Library, batch) => {
                    self.kept_library.liked_at = cache::stamp();
                    if likes.whole {
                        self.kept_library.liked_whole_at = cache::stamp();
                    }
                    let songs = likes.onto(&self.saved.liked);
                    let songs = self.with_recent_likes(songs);
                    let shown = std::mem::replace(&mut self.saved.liked, songs);
                    self.saved.signed_out_liked.get_or_insert(shown);
                    self.keep_library();
                }
                Event::Liked(..) => {}
                Event::LikeRejected(session, item, message) => {
                    if self.yt.signed_in() && self.ledger.in_session(session) {
                        self.recent_likes.retain(|(known, ..)| known.key() != item.key());
                        toggle(&mut self.saved.liked, item);
                    }
                    self.notify(message);
                }
                Event::Cover(video_id, cover) => {
                    self.cover_lookups -= 1;
                    if self.saved.covers.known.len() >= REMEMBERED_COVERS {
                        self.saved.covers.known.clear();
                    }
                    if let Some(cover) = cover {
                        self.saved.covers.known.insert(video_id, cover);
                    }
                }
                Event::SignedIn(Ok((account, cookie))) if self.sign_in.is_some() => {
                    let sender = self.sender.clone();
                    self.saver.submit(move || {
                        if let Err(message) = auth::store(&cookie) {
                            let _ = sender.send(Event::KeptFailed(message));
                            wake::wake();
                        }
                    });
                    self.saved.account = Some(account);
                    self.sign_in = None;
                    self.refresh();
                }
                Event::AccountRestored(asked_with, restored) => {
                    self.restoring_account = false;
                    let same_session = self.yt.session().is_some_and(|now| auth::same_login(&now, &asked_with));
                    match restored {
                        Ok(account) if same_session && self.saved.account.is_none() => self.saved.account = Some(account),
                        Err(message) if same_session => eprintln!("Could not confirm the saved YouTube sign-in: {message}"),
                        _ => {}
                    }
                }
                Event::SignedIn(Ok(_)) => self.yt.set_session(None),
                Event::SignedIn(Err(message)) => {
                    if let Some(sign_in) = &mut self.sign_in {
                        sign_in.busy = false;
                        sign_in.status = message;
                    }
                }
                Event::MiniClosed => self.show_mini(false),
                Event::Network(network) => {
                    self.network = network;
                    if self.follow_network() {
                        self.tune();
                        self.notify(if self.saved.plugins.hotspot_saver {
                            "You're on a hotspot, so Data Saver is on"
                        } else {
                            "You're off the hotspot, so Data Saver is off"
                        });
                    }
                }
                Event::Discord(linked) => self.discord_linked = Some(linked),
                Event::Pressed(action) => self.apply(action, playback),
                Event::Lyrics(turn, video_id, found, nudge_ms) => {
                    let current = self.lyrics_turn.load(Relaxed) == turn;
                    if let Some((_, words)) = self.lyrics.as_mut().filter(|(wanted, _)| current && *wanted == video_id) {
                        self.lyrics_nudge_ms = nudge_ms;
                        *words = match found {
                            Ok(Some(lyrics)) => Words::Ready(lyrics),
                            Ok(None) => Words::Missing,
                            Err(_) => Words::Failed,
                        };
                    }
                }
                Event::FoundLyrics(turn, video_id, found) => {
                    if self.lyrics_turn.load(Relaxed) != turn {
                        continue;
                    }
                    self.lyrics_searching = false;
                    match found {
                        Some(lyrics) => {
                            self.lyrics_query.clear();
                            self.keep_own_lyrics(video_id, lyrics);
                        }
                        None => self.notify("No lyrics found for that. Try the artist and the song name"),
                    }
                }
                Event::Translation(video_id, target, found) => {
                    let current = self
                        .translation
                        .as_ref()
                        .is_some_and(|(known, language, _)| *known == video_id && *language == target);
                    if current {
                        let state = match found {
                            Ok(lines) => {
                                if self.translations.len() > TRANSLATIONS_KEPT {
                                    self.translations.clear();
                                }
                                self.translations.insert((video_id.clone(), target.clone()), lines.clone());
                                Translation::Ready(lines)
                            }
                            Err(failure) => Translation::Failed(failure),
                        };
                        self.translation = Some((video_id, target, state));
                    }
                }
                Event::Release(found, asked) => {
                    self.checking = false;
                    self.check_failed = found == Found::Unreachable;
                    let Found::Newer(version) = found else {
                        if asked {
                            self.notify(if self.check_failed {
                                "GitHub could not be reached. The Moonlight build comes as soon as it can be."
                            } else {
                                "You already have the newest build. The next Moonlight build comes by itself."
                            });
                        }
                        continue;
                    };
                    if update::is_beta(&version) && !self.follows_betas() || update::is_moonlight(&version) && !self.saved.moonlight {
                        continue;
                    }
                    if asked && !self.updating {
                        self.offer(
                            format!("Downloading {}. Drift restarts by itself.", update::title(&version)),
                            None,
                            UPDATE_NOTICE_TIME,
                        );
                        self.update = Some(version.clone());
                        self.restart_when_staged = true;
                        self.stage(version);
                        continue;
                    }
                    let by_itself = self.saved.auto_update && !self.saved.plugins.hotspot_saver && matches!(update::plan(), Plan::InPlace);
                    if by_itself && !self.updating {
                        self.update = Some(version.clone());
                        self.stage(version);
                        continue;
                    }
                    self.offer(
                        format!("{} is out", update::title(&version)),
                        Some(("Update", Action::GetUpdate)),
                        UPDATE_NOTICE_TIME,
                    );
                    self.update = Some(version);
                }
                Event::Staged(version, Ok(program)) => {
                    self.updating = false;
                    let wanted = std::mem::take(&mut self.restart_when_staged);
                    if wanted {
                        self.resume_after_restart = self.playing();
                        self.restart_into(program);
                        continue;
                    }
                    self.offer(
                        format!("{} is ready. It opens next time, or restart now.", update::title(&version)),
                        Some(("Restart", Action::GetUpdate)),
                        UPDATE_NOTICE_TIME,
                    );
                    self.update = Some(version.clone());
                    self.staged = Some((version, program));
                }
                Event::Staged(_, Err(reason)) => {
                    self.updating = false;
                    if std::mem::take(&mut self.restart_when_staged) {
                        let page = Some(("Download page", Action::OpenRelease));
                        self.offer(format!("The update did not install: {reason}"), page, UPDATE_NOTICE_TIME);
                    }
                }
                Event::Updated(Ok(program)) => self.restart_into(program),
                Event::Updated(Err(reason)) => {
                    self.updating = false;
                    self.saved.moonlight |= self.on_moonlight();
                    let page = Some(("Download page", Action::OpenRelease));
                    self.offer(format!("The update did not install: {reason}"), page, UPDATE_NOTICE_TIME);
                }
            }
        }
        if let Some(rejected) = self.yt.take_expired() {
            self.saver.submit(move || auth::forget_if_stored(&rejected));
            self.leave_session();
            self.notify("Your YouTube session ended. Sign in again.");
        }
        let mut repaint_after = None;
        if let Some(typed) = self.typed {
            match requests::typing_state(Some(typed), Instant::now(), search_debounce(crate::plugins::frugal())) {
                Typing::Search => {
                    self.typed = None;
                    let query = self.query.trim().to_owned();
                    if !query.is_empty() && links::parse(&query).is_none() {
                        self.go(Route::Search(query));
                    }
                }
                Typing::Wait(left) => repaint_after = Some(left),
                Typing::Idle => {}
            }
        }
        if let Some(notice) = &self.notice {
            let left = notice.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.notice = None;
                self.replaced = None;
            } else {
                repaint_after = Some(repaint_after.map_or(left, |sooner| sooner.min(left)));
            }
        }
        repaint_after
    }

    fn settle_page(&mut self, route: Route, result: Result<Box<Page>, String>, playback: &mut Playback) {
        let current = route == *self.route();
        match (&route, result) {
            (Route::Home, result) => {
                let arrived = self.home_arrived();
                let cached = self.home_cached.take().filter(|_| result.is_err() || !arrived);
                let page = match &cached {
                    Some(home) => self.cached_home_page(home, false),
                    None => self.home_page(false),
                };
                if result.is_ok() && arrived {
                    self.write_public_home();
                    self.write_own_home();
                }
                let load = match result {
                    Err(message) if page.sections.is_empty() => Load::Failed(message),
                    _ => Load::Ready(Box::new(page)),
                };
                self.pages.insert(Route::Home, load);
            }
            (_, Ok(page)) => {
                let wanted = matches!(&route, Route::Search(query) if self.autoplay.as_ref() == Some(query));
                let first = page.songs().into_iter().next().filter(|_| wanted);
                self.grow_queue(&route, &page, playback);
                if let Route::Browse(id) = &route
                    && !page.partial
                    && !page.cut_short
                    && self.pins.allowed()
                    && self.pins.renew(id, &page.songs())
                {
                    self.pins_changed();
                }
                self.pages.insert(route, Load::Ready(page));
                if let Some(song) = first {
                    self.autoplay = None;
                    self.play(playback, vec![song], 0);
                }
            }
            (_, Err(message)) => match self.pages.get_mut(&route) {
                Some(Load::Ready(page)) => page.partial = false,
                _ => {
                    let load = self.pinned_page(&route).unwrap_or(Load::Failed(message));
                    self.pages.insert(route, load);
                }
            },
        }
        if current {
            self.stale_results = None;
        }
    }

    fn restart_hotkeys(&mut self) {
        self.hotkeys = None;
        self.hotkey_taken.clear();
        if !self.saved.hotkeys || self.recording.is_some() {
            return;
        }
        let floating = self.saved.plugins.game_lyrics;
        let bindings = Command::ALL
            .into_iter()
            .filter_map(|command| Some((command, self.saved.hotkey_combos[command as usize]?)))
            .chain(
                floating
                    .then(|| Command::LYRICS.map(|command| (command, command.standard())))
                    .into_iter()
                    .flatten(),
            )
            .collect();
        let sender = self.sender.clone();
        let press = move |command: Command| {
            let _ = sender.send(Event::Pressed(command.action()));
            wake::wake();
        };
        if let Some((hotkeys, taken)) = Hotkeys::start(bindings, press) {
            self.hotkeys = Some(hotkeys);
            self.hotkey_taken = taken;
        }
    }

    fn restart_tray(&mut self) {
        self.tray = None;
        if !self.saved.hide_on_close {
            return;
        }
        self.tray = Tray::start(self.window, self.ctx.clone());
    }

    fn pinned_page(&self, route: &Route) -> Option<Load> {
        let Route::Browse(id) = route else { return None };
        self.pins.get(id).map(|pin| Load::Ready(Box::new(pin.page())))
    }

    fn pins_changed(&self) {
        if let Some(songs) = &self.songs {
            songs.pin(self.pins.wanted().iter().map(String::as_str));
        }
        let pins = self.pins.clone();
        self.saver.submit(move || pins.save());
    }

    fn keep_offline(&mut self, list: Item, playback: &Playback) {
        if !self.pins.has(&list.browse_id) && self.saved.song_cache_mb == 0 {
            self.notify("Saved songs are off. Pick a size under Settings first");
            return;
        }
        let songs = match self.pages.get(&Route::Browse(list.browse_id.clone())) {
            _ if list.browse_id == pins::LIKED => self.saved.liked.clone(),
            Some(Load::Ready(page)) => page.songs(),
            _ => Vec::new(),
        };
        if self.pins.toggle(list, songs) {
            self.notify(format!("Pinned. Songs save slowly on Wi-Fi, up to {} a day", pins::SONGS_A_DAY));
        } else {
            self.notify("Unpinned. Its saved songs go when space is needed");
        }
        self.pins_changed();
        self.pins.start(&self.songs, &self.yt, &self.disk, playback.player.status());
    }

    pub fn device(&self) -> String {
        crate::player::device_name().unwrap_or_default()
    }

    fn mind_equalizer(&self) {
        self.effects.eq.set(self.saved.equalizer.wanted(&self.device()));
    }

    fn write_diary(&mut self) {
        let position_ms = self.player.position_ms();
        let hearing = Hearing {
            song: self.saved.current.and_then(|current| self.saved.queue.get(current)),
            number: self.song_number,
            playing: self.playing() && !self.player.loading(),
            position_ms,
            duration_ms: self.player.duration_ms(),
        };
        self.diary.hear(hearing, Instant::now());
        let seen = (self.diary.counts(), self.saved.keep_replays, self.saved.disliked.len());
        if self.diary_seen == seen {
            return;
        }
        self.diary_seen = seen;
        let replays = if self.saved.keep_replays {
            self.diary.replays(&self.saved.disliked)
        } else {
            Vec::new()
        };
        if self.pins.keep_replays(replays) {
            if let Some(songs) = &self.songs {
                songs.pin(self.pins.wanted().iter().map(String::as_str));
            }
            self.pins.start(&self.songs, &self.yt, &self.disk, self.player.clone());
        }
    }

    fn mind_pins(&mut self) {
        let hotspot = self
            .network
            .as_ref()
            .and_then(|network| network.hotspot(&self.saved.plugins.hotspots));
        let good_network = if cfg!(windows) {
            hotspot == Some(false)
        } else {
            hotspot != Some(true)
        };
        crate::meter::on_hotspot(hotspot == Some(true));
        self.pins.allow(good_network && !crate::plugins::frugal(), self.who());
        if self.pins.is_stale(pins::LIKED, &self.saved.liked) && self.pins.renew(pins::LIKED, &self.saved.liked) {
            self.pins_changed();
        }
        let Some(songs) = &self.songs else { return };
        let seen = (self.pins.changes(), songs.changes());
        if self.pins_seen != seen {
            self.pins_seen = seen;
            self.pin_progress = self.pins.progress(songs);
            self.pin_total = self.pins.total(songs);
        }
    }

    fn follow_network(&mut self) -> bool {
        let hotspot = self
            .network
            .as_ref()
            .and_then(|network| network.hotspot(&self.saved.plugins.hotspots));
        self.saved.plugins.follow(hotspot)
    }

    fn tune(&mut self) {
        let playback = self.playback.clone();
        self.tune_with(&mut playback.lock().unwrap());
    }

    fn tune_with(&mut self, playback: &mut Playback) {
        let plugins = &self.saved.plugins;
        let off = [
            (Part::Popup, !plugins.song_popup),
            (Part::Lyrics, !plugins.game_lyrics),
            (Part::Volume, !plugins.smart_volume && !plugins.game_mode),
            (Part::Abyss, !plugins.abyss),
            (Part::Background, !plugins.motion),
        ];
        for (part, _) in off.into_iter().filter(|(_, off)| *off) {
            guard::forgive(part);
        }
        self.effects.set_slowed(plugins.slowed);
        self.effects.set_nightcore(plugins.nightcore.then(|| plugins.nightcore_speed()));
        self.effects.set_reverb(if plugins.reverb { plugins.reverb_amount } else { 0.0 });
        self.effects
            .set_polish(if plugins.auto_sound { plugins.auto_strength } else { 0.0 });
        let (rain, waves) = if plugins.weather {
            (plugins.rain, plugins.waves)
        } else {
            (0.0, 0.0)
        };
        self.effects.set_weather(rain, waves);
        playback.set_smart_shuffle(plugins.smart_shuffle);
        playback.player.set_crossfade(plugins.crossfade_length());
        playback.player.set_dj(plugins.dj_length());
        let wear = captions::Wear {
            look: plugins.lyrics_look,
            size: plugins.lyrics_size,
            low: plugins.lyrics_low,
            spot: plugins.lyrics_spot,
            everywhere: plugins.lyrics_everywhere,
            moving: self.moving_lyrics,
        };
        if plugins.game_lyrics {
            let captions = self
                .captions
                .get_or_insert_with(|| Captions::start(self.ctx.clone(), playback.player.status(), wear));
            captions.wear(wear, self.window);
        } else {
            self.captions = None;
            self.moving_lyrics = false;
        }
        if crate::plugins::save_data(plugins.saving()) {
            playback.player.forget_streams();
        }
        let disliked = if plugins.skip_disliked { &self.saved.disliked[..] } else { &[] };
        playback.avoid(disliked.iter().cloned().collect());
        let wishes = Wishes {
            calm_in_games: plugins.game_mode,
            quiet_for_others: plugins.smart_volume,
            level: plugins.game_level,
        };
        match &self.game {
            _ if !wishes.any() => self.game = None,
            Some(game) => game.wish(wishes),
            None => self.game = Some(Watch::start(self.effects.clone(), playback.player.status(), wishes)),
        }
        match (&self.remote, plugins.abyss) {
            (None, true) => {
                let playback = Arc::downgrade(&self.playback);
                self.remote = Some(Remote::start(move |action| {
                    if let Some(playback) = playback.upgrade() {
                        playback.lock().unwrap().press(action);
                        wake::wake();
                    }
                }));
            }
            (_, false) => self.remote = None,
            _ => {}
        }
    }

    pub fn gaming(&self) -> bool {
        self.game.as_ref().is_some_and(Watch::in_front)
    }

    pub fn is_disliked(&self, item: &Item) -> bool {
        item.is_song() && self.saved.disliked.contains(&item.video_id)
    }

    fn set_recording(&mut self, command: Option<Command>) {
        if self.recording != command {
            self.recording = command;
            self.restart_hotkeys();
        }
    }

    fn bind(&mut self, command: Command, combo: Option<Combo>) {
        for other in &mut self.saved.hotkey_combos {
            if combo.is_some() && *other == combo {
                *other = None;
            }
        }
        self.saved.hotkey_combos[command as usize] = combo;
        self.restart_hotkeys();
    }

    fn record(&mut self, ctx: &egui::Context) -> bool {
        if *self.route() != Route::Settings {
            self.set_recording(None);
        }
        let Some(command) = self.recording else {
            return false;
        };
        let pressed = ctx.input_mut(|input| {
            let pressed = input.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            });
            input
                .events
                .retain(|event| !matches!(event, egui::Event::Key { .. } | egui::Event::Text(_)));
            pressed
        });
        match pressed {
            Some((Key::Escape, _)) => self.set_recording(None),
            Some((Key::Backspace | Key::Delete, _)) => {
                self.set_recording(None);
                self.bind(command, None);
            }
            Some((key, modifiers)) => {
                if let Some(combo) = Combo::from_input(key, modifiers) {
                    self.set_recording(None);
                    self.bind(command, Some(combo));
                }
            }
            None => {}
        }
        true
    }

    fn shortcuts(&mut self, ctx: &egui::Context) -> Vec<Action> {
        let mut out = Vec::new();
        let ctx_wants_keyboard = ctx.wants_keyboard_input();
        let free = !ctx_wants_keyboard && ctx.memory(|memory| memory.focused().is_none());
        ctx.input_mut(|input| {
            if self.tapping.is_some() && !ctx_wants_keyboard {
                let taps = input.count_and_consume_key(Modifiers::NONE, Key::Space);
                out.extend((0..taps).map(|_| Action::TapLine));
                if input.consume_key(Modifiers::NONE, Key::Backspace) {
                    out.push(Action::UntapLine);
                }
                if input.consume_key(Modifiers::NONE, Key::Escape) {
                    out.push(Action::StopTapping);
                }
            }
            if input.consume_key(Modifiers::COMMAND, Key::K)
                || input.consume_key(Modifiers::COMMAND, Key::F)
                || (free && input.consume_key(Modifiers::NONE, Key::Slash))
            {
                self.focus_search = true;
            }
            if !ctx_wants_keyboard && input.consume_key(Modifiers::COMMAND, Key::B) {
                out.push(Action::SidebarCollapsed(!self.saved.sidebar.collapsed));
            }
            if input.consume_key(Modifiers::ALT, Key::ArrowLeft) || input.pointer.button_pressed(PointerButton::Extra1) {
                out.push(Action::Back);
            }
            if input.consume_key(Modifiers::ALT, Key::ArrowRight) || input.pointer.button_pressed(PointerButton::Extra2) {
                out.push(Action::Forward);
            }
            if input.consume_key(Modifiers::COMMAND, Key::R) || input.consume_key(Modifiers::NONE, Key::F5) {
                out.push(Action::Reload);
            }
            if input.consume_key(Modifiers::COMMAND, Key::ArrowRight) {
                out.push(Action::Next);
            }
            if input.consume_key(Modifiers::COMMAND, Key::ArrowLeft) {
                out.push(Action::Previous);
            }
            if free && input.consume_key(Modifiers::NONE, Key::Space) {
                out.push(Action::Toggle);
            }
            if free {
                let mut pressed = |key| input.count_and_consume_key(Modifiers::NONE, key) as i32;
                let steps = pressed(Key::ArrowUp) - pressed(Key::ArrowDown);
                if steps != 0 {
                    out.push(Action::VolumePercent(steps));
                }
            }
            if free && input.consume_key(Modifiers::NONE, Key::M) {
                self.volume_nudged = Some(Instant::now());
                out.push(Action::Mute);
            }
            if free && input.consume_key(Modifiers::COMMAND, Key::Z) {
                out.push(Action::Undo);
            }
            if self.expanded && self.saved.lyrics_open && free {
                let mut pressed = |key| input.count_and_consume_key(Modifiers::NONE, key) as i32;
                let steps = pressed(Key::CloseBracket) - pressed(Key::OpenBracket);
                if steps != 0 {
                    out.push(Action::NudgeLyrics(steps));
                }
            }
            if self.expanded && free && input.consume_key(Modifiers::NONE, Key::Escape) {
                out.push(Action::Expand(false));
            }
            if input.consume_key(Modifiers::COMMAND, Key::Equals) || input.consume_key(Modifiers::COMMAND, Key::Plus) {
                out.push(Action::ScaleStep(1));
            }
            if input.consume_key(Modifiers::COMMAND, Key::Minus) {
                out.push(Action::ScaleStep(-1));
            }
            if input.consume_key(Modifiers::COMMAND, Key::Num0) {
                out.push(Action::UiScale(1.0));
            }
        });
        out
    }

    fn apply(&mut self, action: Action, playback: &mut Playback) {
        match action {
            Action::Go(route) => {
                self.expanded = false;
                self.go(submitted(route));
            }
            Action::Back if self.expanded => self.expanded = false,
            Action::Back if self.at > 0 => self.step(self.at - 1),
            Action::Forward if self.at + 1 < self.history.len() => self.step(self.at + 1),
            Action::Back | Action::Forward => {}
            Action::ShowAll(at) => {
                let route = self.route().clone();
                let target = match self.pages.get(&route) {
                    Some(Load::Ready(page)) => page.sections.get(at).and_then(|section| section.all.clone()),
                    _ => None,
                };
                if let Some(target) = target
                    && let Some(ticket) = self.ledger.current(&route)
                    && self.fetching_all.insert((route.clone(), at))
                {
                    self.background(move |yt| {
                        let items = yt.full_section(&target).unwrap_or_default();
                        Some(Event::FullSection(route, ticket, at, target, items))
                    });
                }
            }
            Action::Reload => {
                let route = self.route().clone();
                if matches!(route, Route::Library | Route::Liked) {
                    self.load_library(true);
                } else {
                    if route == Route::Home {
                        self.home_wants = HomeWants::Refresh;
                    }
                    self.pages.remove(&route);
                    self.ensure(&route);
                }
            }
            Action::Play(items, index) => {
                let growing = self.growing_list(&items);
                self.play(playback, items, index);
                self.growing = growing;
            }
            Action::Jump(index) => playback.jump(index),
            Action::PlayNext(item) => playback.play_next(item),
            Action::Enqueue(item) => playback.enqueue(item),
            Action::Remove(index) => playback.remove(index),
            Action::Toggle | Action::Next | Action::Previous | Action::Seek(_) | Action::Pause(_) => playback.press(action),
            Action::Volume(volume) => {
                self.saved.volume = volume.clamp(0.0, 1.0);
                playback.player.set_volume(self.saved.volume);
            }
            Action::VolumeBy(step) => self.apply(Action::Volume(self.saved.volume + step), playback),
            Action::Mute => {
                let volume = self.saved.volume;
                if volume > 0.0 {
                    self.volume_before_mute = volume;
                }
                let wanted = if volume > 0.0 { 0.0 } else { self.volume_before_mute };
                self.apply(Action::Volume(wanted), playback);
            }
            Action::VolumePercent(steps) => {
                self.volume_nudged = Some(Instant::now());
                let percent = (self.saved.volume * 100.0).round() + steps as f32;
                self.apply(Action::Volume(percent / 100.0), playback);
            }
            Action::GlobalHotkeys(enabled) => {
                self.saved.hotkeys = enabled;
                self.recording = None;
                self.restart_hotkeys();
            }
            Action::HideOnClose(enabled) => {
                self.saved.hide_on_close = enabled;
                self.restart_tray();
            }
            Action::SongCache(megabytes) => {
                self.saved.song_cache_mb = megabytes;
                if let Some(songs) = &self.songs {
                    songs.set_limit(megabytes);
                    self.pins.look_again();
                }
            }
            Action::Equalize(on) => {
                self.saved.equalizer.on = on;
                self.mind_equalizer();
            }
            Action::Tune(tune) => {
                let device = self.device();
                self.saved.equalizer.keep(&device, tune);
                self.saved.equalizer.on = true;
                self.mind_equalizer();
            }
            Action::ResetStats => {
                self.diary.clear();
                crate::meter::collect();
                self.saved.data_used = DataUsed::fresh();
                self.notify("Your stats start again from now");
            }
            Action::KeepReplays(keep) => self.saved.keep_replays = keep,
            Action::ClearSongs => {
                if let Some(songs) = &self.songs {
                    let pins = self.pins.clone();
                    songs.clear_later(move || pins.look_again());
                }
            }
            Action::UiScale(scale) => {
                self.saved.ui_scale = crate::scale::sanitized(scale);
                self.zoom_immediate = true;
                let label = crate::scale::label(self.saved.ui_scale.unwrap_or(1.0));
                self.notify(format!("Interface scale {label}"));
            }
            Action::ScaleStep(direction) => self.step_scale(direction),
            Action::Record(command) => self.set_recording(command),
            Action::ResetHotkeys => {
                self.saved.hotkey_combos = hotkeys::standard_combos();
                self.recording = None;
                self.restart_hotkeys();
            }
            Action::ToggleOverlay if cfg!(windows) => self.show_mini(!self.saved.overlay),
            Action::ToggleOverlay => {
                self.overlay_open = overlay_after_toggle(self.saved.overlay, self.overlay_open);
                self.overlay_origin = self.saved.overlay_position;
            }
            Action::OverlayEnabled(enabled) if cfg!(windows) => self.show_mini(enabled),
            Action::OverlayEnabled(enabled) => {
                self.saved.overlay = enabled;
                self.overlay_open = false;
            }
            Action::OverlayOpacity(opacity) => self.saved.overlay_opacity = usable_opacity(opacity),
            Action::MiniBars(shown) => self.saved.mini_bars = shown,
            Action::OverlayMoved(position) => self.saved.overlay_position = Some(position),
            Action::OverlayResetPosition => {
                self.saved.overlay_position = None;
                self.saved.mini_spot = None;
                if let Some(mini) = &self.mini {
                    mini.go_home();
                }
                self.overlay_origin = None;
                self.overlay_snapping = self.overlay_open;
            }
            Action::OverlaySnapped => self.overlay_snapping = false,
            Action::OverlayControls(shown) => self.saved.overlay_controls = shown,
            Action::OverlayNextUp(shown) => self.saved.overlay_next_up = shown,
            Action::EvenVolume(even) => {
                self.saved.normalize_volume = even;
                playback.player.set_even_volume(even);
            }
            Action::Sleep(choice) => playback.set_sleep(choice),
            Action::Plugins(plugins) => {
                let floated = self.saved.plugins.game_lyrics;
                self.saved.plugins = plugins.sanitized();
                self.follow_network();
                self.tune_with(playback);
                if floated != self.saved.plugins.game_lyrics {
                    self.restart_hotkeys();
                }
            }
            Action::TryPopup => {
                let sample = Item {
                    title: "Your next song".to_owned(),
                    subtitle: "This is how it looks".to_owned(),
                    ..Item::default()
                };
                self.pop_up(self.now_playing().unwrap_or(&sample), self.window);
            }
            Action::TryLyrics => {
                if let Some(captions) = &self.captions {
                    captions.try_over(self.window);
                }
            }
            Action::PasteLyrics(text) => {
                let text: String = text.chars().take(LONGEST_PASTE).collect();
                match (finder::from_text(&text, OWN_LYRICS), self.now_playing()) {
                    (Some(lyrics), Some(song)) => self.keep_own_lyrics(song.video_id.clone(), lyrics),
                    _ => self.offer("There are no lyrics to paste. Copy them first", None, NOTICE_TIME),
                }
            }
            Action::NudgeLyrics(steps) => {
                let Some((video_id, Words::Ready(lyrics))) = &self.lyrics else {
                    return;
                };
                if !lyrics.synced {
                    self.notify("These lyrics have no timing to move");
                    return;
                }
                let nudge_ms = (self.lyrics_nudge_ms + steps * NUDGE_MS).clamp(-FARTHEST_NUDGE_MS, FARTHEST_NUDGE_MS);
                self.lyrics_nudge_ms = nudge_ms;
                if let Some(disk) = self.disk.clone() {
                    let video_id = video_id.clone();
                    self.saver.submit(move || disk.nudge_lyrics(&video_id, nudge_ms));
                }
                self.notify(match nudge_ms {
                    0 => "Lyrics back to their own timing".to_owned(),
                    ..0 => format!("Lyrics {:.1} s earlier for this song", -nudge_ms as f32 / 1000.0),
                    _ => format!("Lyrics {:.1} s later for this song", nudge_ms as f32 / 1000.0),
                });
            }
            Action::LyricsQuery(words) => self.lyrics_query = words,
            Action::FindLyrics => {
                let words = self.lyrics_query.trim().to_owned();
                let Some(song) = self.now_playing().filter(|_| !words.is_empty()) else {
                    return;
                };
                let (video_id, seconds) = (song.video_id.clone(), self.player.duration_ms() / 1000);
                let turn = self.lyrics_turn.fetch_add(1, Relaxed) + 1;
                self.lyrics_searching = true;
                self.background(move |yt| {
                    crate::meter::this_thread_loads(Kind::Lyrics);
                    Some(Event::FoundLyrics(turn, video_id, yt.lyrics_named(&words, seconds)))
                });
            }
            Action::MoveLyrics(moving) => {
                self.moving_lyrics = moving;
                self.tune_with(playback);
            }
            Action::StartTapping => {
                let Some((video_id, Words::Ready(lyrics))) = &self.lyrics else {
                    return;
                };
                self.tapping = Tapping::of(video_id, lyrics);
                if self.tapping.is_some() {
                    playback.press(Action::Seek(0));
                    playback.press(Action::Pause(false));
                }
            }
            Action::TapLine => {
                let position = self.player.heard_ms();
                let Some(tapping) = &mut self.tapping else { return };
                if let Some(lyrics) = tapping.mark(position) {
                    let video_id = tapping.video_id.clone();
                    self.tapping = None;
                    self.keep_own_lyrics(video_id, lyrics);
                    self.offer("Lyrics timed and saved", None, NOTICE_TIME);
                }
            }
            Action::UntapLine => {
                if let Some(tapping) = &mut self.tapping {
                    playback.press(Action::Seek(tapping.step_back()));
                }
            }
            Action::StopTapping => self.tapping = None,
            Action::ResetPlugins => {
                let before = self.saved.plugins.clone();
                self.apply(Action::Plugins(before.reset()), playback);
                self.offer("Plugin settings reset", Some(("Undo", Action::Plugins(before))), NOTICE_TIME);
            }
            Action::ResetData => {
                crate::meter::collect();
                self.saved.data_used = DataUsed::fresh();
            }
            Action::Dislike(item) => {
                let disliked = !self.is_disliked(&item);
                let was_liked = self.saved.liked.iter().any(|liked| liked.video_id == item.video_id);
                self.saved.disliked.retain(|known| *known != item.video_id);
                if disliked {
                    self.saved.disliked.push(item.video_id.clone());
                    let extra = self.saved.disliked.len().saturating_sub(DISLIKES_KEPT);
                    self.saved.disliked.drain(..extra);
                    self.saved.liked.retain(|liked| liked.video_id != item.video_id);
                }
                self.tune_with(playback);
                let playing = self.now_playing().is_some_and(|playing| playing.video_id == item.video_id);
                if disliked && playing && self.saved.plugins.skip_disliked {
                    playback.press(Action::Next);
                }
                if self.yt.signed_in() {
                    let id = item.video_id.clone();
                    self.background(move |yt| {
                        let _ = yt.dislike(&id, disliked);
                        None
                    });
                }
                if disliked {
                    let text = if self.saved.plugins.skip_disliked {
                        "Disliked. Drift will skip this song"
                    } else {
                        "Disliked"
                    };
                    self.offer(
                        text,
                        Some(("Undo", if was_liked { Action::Like(item) } else { Action::Dislike(item) })),
                        NOTICE_TIME,
                    );
                }
            }
            Action::Like(item) => {
                let liked = !self.saved.liked.iter().any(|known| known.key() == item.key());
                toggle(&mut self.saved.liked, item.clone());
                if liked && self.is_disliked(&item) {
                    self.saved.disliked.retain(|known| *known != item.video_id);
                    self.tune_with(playback);
                }
                if self.yt.signed_in() && item.is_song() {
                    self.recent_likes.retain(|(known, ..)| known.key() != item.key());
                    self.recent_likes.push((item.clone(), liked, Instant::now()));
                    let session = self.ledger.session();
                    self.background(move |yt| {
                        let problem = yt.rate(&item.video_id, liked).err()?;
                        Some(Event::LikeRejected(session, item, format!("Like not saved. {problem}")))
                    });
                }
            }
            Action::Share(item) => {
                let link = share_link(&item);
                if link.is_empty() {
                    return;
                }
                self.ctx.copy_text(link);
                self.notify("Copied share link");
            }
            Action::Pin(item) => {
                let was_saved = self.saved.pinned.iter().any(|known| known.key() == item.key());
                toggle(&mut self.saved.pinned, item.clone());
                self.rebuild_catalog();
                if was_saved {
                    if !self.library.iter().any(|remote| remote.browse_id == item.browse_id) {
                        self.saved.sidebar.unpin_item(&item.browse_id);
                    }
                    self.notify("Removed from library");
                } else {
                    let action = (!self.saved.sidebar.shows_in_sidebar(&item.browse_id))
                        .then_some(("Add to sidebar", Action::ToggleSidebarPin(item)));
                    self.notice = Some(Notice {
                        text: "Saved to library".to_owned(),
                        action,
                        until: Instant::now() + NOTICE_TIME,
                    });
                }
            }
            Action::ToggleSidebarPin(item) => {
                if self.catalog.get(&item.browse_id).is_none() && !item.is_song() && !item.browse_id.is_empty() {
                    self.saved.pinned.push(item.clone());
                    self.rebuild_catalog();
                }
                let pinned = self.saved.sidebar.toggle_sidebar_item(&item);
                self.notify(if pinned { "Added to sidebar" } else { "Removed from sidebar" });
            }
            Action::SidebarMode(mode) => self.saved.sidebar.mode = mode,
            Action::SidebarCompact(compact) => self.saved.sidebar.compact = compact,
            Action::SidebarCollapsed(collapsed) => {
                self.saved.sidebar.collapsed = collapsed;
                if collapsed {
                    self.sidebar_search_open = false;
                    self.sidebar_filter.clear();
                }
            }
            Action::SidebarWidth(width) => self.saved.sidebar.width = usable_sidebar_width(width),
            Action::SidebarShowLiked(show) => self.saved.sidebar.show_liked = show,
            Action::SidebarShowRecent(show) => self.saved.sidebar.show_recent = show,
            Action::SidebarShowFilters(show) => {
                self.saved.sidebar.show_filters = show;
                if !show {
                    self.sidebar_kind = None;
                }
            }
            Action::SidebarKindFilter(kind) => self.sidebar_kind = kind,
            Action::SidebarToggleSearch => {
                self.sidebar_search_open ^= true;
                if self.sidebar_search_open {
                    self.sidebar_search_focus = true;
                } else {
                    self.sidebar_filter.clear();
                }
            }
            Action::SidebarReorder(slot, target) => {
                let all = self.catalog();
                self.saved.sidebar.reorder(&slot, target, &all);
            }
            Action::SidebarMoveStep(slot, delta) => {
                let all = self.catalog();
                self.saved.sidebar.move_step(&slot, delta, &all);
            }
            Action::RestoreSidebar(before) => {
                self.saved.sidebar = *before;
                self.notice = None;
            }
            Action::SidebarReset => {
                let undo = Action::RestoreSidebar(Box::new(self.saved.sidebar.clone()));
                self.saved.sidebar.reset_sidebar();
                self.sidebar_filter.clear();
                self.sidebar_search_open = false;
                self.sidebar_kind = None;
                self.library_folder = None;
                self.offer("Sidebar reset to defaults", Some(("Undo", undo)), NOTICE_TIME);
            }
            Action::ToggleFolder(folder_id) => self.saved.sidebar.toggle_folder_open(&folder_id),
            Action::OpenFolderEditor(id) => {
                let (name, color) = id
                    .as_deref()
                    .and_then(|folder_id| self.saved.sidebar.folder(folder_id))
                    .map_or((String::new(), 0), |folder| (folder.name.clone(), folder.color));
                self.folder_editor = Some(FolderEditor {
                    id,
                    name,
                    color,
                    focus: true,
                });
            }
            Action::CloseFolderEditor => self.folder_editor = None,
            Action::SaveFolder { id, name, color } => {
                match id {
                    Some(folder_id) => {
                        self.saved.sidebar.rename_folder(&folder_id, &name);
                        self.saved.sidebar.set_folder_color(&folder_id, color);
                    }
                    None => {
                        let created = self.saved.sidebar.create_folder(&name);
                        self.saved.sidebar.set_folder_color(&created, color);
                    }
                }
                self.folder_editor = None;
            }
            Action::SetFolderColor(folder_id, color) => self.saved.sidebar.set_folder_color(&folder_id, color),
            Action::DeleteFolder(folder_id) => {
                if self.library_folder.as_deref() == Some(folder_id.as_str()) {
                    self.library_folder = None;
                }
                let undo = Action::RestoreSidebar(Box::new(self.saved.sidebar.clone()));
                self.saved.sidebar.delete_folder(&folder_id);
                self.offer("Deleted folder", Some(("Undo", undo)), NOTICE_TIME);
            }
            Action::AddToFolder(folder_id, item) => {
                self.saved.sidebar.add_to_folder(&folder_id, &item);
                if let Some(folder) = self.saved.sidebar.folder(&folder_id) {
                    let name = folder.name.clone();
                    self.notify(format!("Added to {name}"));
                }
            }
            Action::RemoveFromFolder(folder_id, browse_id) => {
                self.saved.sidebar.remove_from_folder(&folder_id, &browse_id);
            }
            Action::OpenTagEditor(item) => {
                self.tag_editor = Some(TagEditor {
                    item,
                    draft: String::new(),
                    focus: true,
                });
            }
            Action::CloseTagEditor => self.tag_editor = None,
            Action::AddTag(browse_id, tag) => {
                self.saved.sidebar.add_tag(&browse_id, &tag);
                if let Some(editor) = &mut self.tag_editor {
                    editor.draft.clear();
                    editor.focus = true;
                }
            }
            Action::RemoveTag(browse_id, tag) => {
                self.saved.sidebar.remove_tag(&browse_id, &tag);
                if self.library_tag.as_deref().is_some_and(|active| {
                    active.eq_ignore_ascii_case(&tag)
                        && !self
                            .saved
                            .sidebar
                            .all_tags()
                            .iter()
                            .any(|existing| existing.eq_ignore_ascii_case(active))
                }) {
                    self.library_tag = None;
                }
            }
            Action::LibraryTab(tab) => {
                self.library_tab = tab;
                if tab != LibraryTab::Folders {
                    self.library_folder = None;
                }
            }
            Action::LibraryView(view) => self.saved.sidebar.library_view = view,
            Action::LibrarySort(sort) => self.saved.sidebar.library_sort = sort,
            Action::LibraryTag(tag) => self.library_tag = tag,
            Action::LibraryFolder(folder_id) => {
                self.library_folder = folder_id;
                if self.library_folder.is_some() {
                    self.library_tab = LibraryTab::Folders;
                }
            }
            Action::ToggleQueue => {
                let opening = !self.queue_shown();
                self.saved.queue_open = opening;
                self.queue_forced = opening;
            }
            Action::QueueWidth(width) => self.saved.queue_width = usable_queue_width(width),
            Action::ToggleShuffle => playback.toggle_shuffle(),
            Action::CycleRepeat => playback.cycle_repeat(),
            Action::OpenSignIn => {
                let browsers = auth::installed_browsers();
                let chosen = auth::chosen_index(&browsers, &self.saved.browser);
                self.sign_in = Some(SignIn {
                    browsers,
                    chosen,
                    ..SignIn::default()
                });
            }
            Action::PickBrowser(at) => {
                if let Some(sign_in) = &mut self.sign_in
                    && let Some(browser) = sign_in.browsers.get(at)
                {
                    sign_in.chosen = at;
                    sign_in.picking = false;
                    self.saved.browser = browser.name.to_owned();
                    self.launch_browser_sign_in();
                }
            }
            Action::ClosePicker => {
                if let Some(sign_in) = &mut self.sign_in {
                    sign_in.picking = false;
                }
            }
            Action::CloseSignIn => {
                self.cancel_sign_in.store(true, Relaxed);
                self.sign_in = None;
            }
            Action::BrowserSignIn => match &mut self.sign_in {
                Some(sign_in) if sign_in.browsers.len() > 1 => sign_in.picking = true,
                _ => self.launch_browser_sign_in(),
            },
            Action::CookieSignIn => {
                let pasted = self.sign_in.as_ref().map(|sign_in| sign_in.cookie.clone()).unwrap_or_default();
                self.start_sign_in("Checking with YouTube.", move || auth::clean_cookie(&pasted));
            }
            Action::Ask(question) => self.asking = question,
            Action::SignOut => self.sign_out(),
            Action::KeepOffline(list) => self.keep_offline(list, playback),
            Action::SwitchAccount(account) => {
                self.yt.act_as(&account.page);
                self.saved.account = Some(account);
                self.refresh();
            }
            Action::Undo => {
                if let Some(replaced) = self.replaced.take() {
                    self.notice = None;
                    playback.restore(replaced);
                }
            }
            Action::GetUpdate => {
                let Some(version) = self.update.clone() else { return };
                if self.updating {
                    self.restart_when_staged = true;
                    return;
                }
                if let Some((_, program)) = self.staged.clone().filter(|(staged, _)| *staged == version) {
                    self.resume_after_restart = !playback.player.paused() && playback.current().is_some();
                    self.restart_into(program);
                    return;
                }
                match update::plan() {
                    Plan::InPlace => {
                        self.offer(
                            format!("Downloading {}. Drift restarts by itself.", update::title(&version)),
                            None,
                            UPDATE_NOTICE_TIME,
                        );
                        self.restart_when_staged = true;
                        self.stage(version);
                    }
                    Plan::PackageManager(command) => {
                        self.offer(
                            format!("{APP_NAME} {version} is out. Update it with: {command}"),
                            None,
                            UPDATE_NOTICE_TIME,
                        );
                    }
                    Plan::DownloadPage => self.apply(Action::OpenRelease, playback),
                }
            }
            Action::CheckForUpdate => {
                if !self.checking && !self.updating {
                    self.check_for_update(false);
                }
            }
            Action::AutoUpdate(enabled) => {
                self.saved.auto_update = enabled;
                self.saved.beta_stay = false;
                if enabled {
                    self.check_for_update(false);
                }
            }
            Action::BetaUpdates(enabled) => {
                self.saved.beta_updates = enabled;
                self.saved.beta_stay = false;
                if self.update.as_deref().is_some_and(update::is_beta) {
                    self.update = None;
                }
                self.check_for_update(false);
            }
            Action::Accent(accent) => self.saved.accent = accent,
            Action::Style(style) => self.saved.style = style,
            Action::Moonlight(wanted) => {
                if self.updating {
                    self.notify("An update is downloading. Try again when it is done.");
                    return;
                }
                self.moonlight_asked = wanted;
                if wanted {
                    self.saved.moonlight = true;
                    self.notify("Looking for the newest Moonlight build");
                    self.check_for_update(false);
                    return;
                }
                let leaving = self.on_moonlight();
                self.saved.moonlight = false;
                if self.update.as_deref().is_some_and(update::is_moonlight) {
                    self.update = None;
                }
                if leaving {
                    self.go_back("Going back to normal Drift", update::leave_moonlight);
                }
            }
            Action::StayOnBeta => self.saved.beta_stay = true,
            Action::LeaveBeta => {
                if !self.updating {
                    self.go_back("Going back to the latest stable release", update::downgrade_to_stable);
                }
            }
            Action::OpenRelease => {
                self.notice = None;
                self.ctx.open_url(egui::OpenUrl::new_tab(LATEST_RELEASE));
            }
            Action::CloseNotes => self.notes.clear(),
            Action::Move(from, gap) => playback.reorder(from, gap),
            Action::Expand(open) => self.expanded = open && self.saved.current.is_some(),
            Action::RomanizeLyrics(romanized) => self.saved.lyrics_romanized = romanized,
            Action::TranslateLyrics(on) => {
                self.saved.lyrics_translated = on;
                if matches!(self.translation, Some((_, _, Translation::Failed(_)))) {
                    self.translation = None;
                }
            }
            Action::TranslationLanguage(code) => self.saved.translation_language = code,
            Action::TranslationKeyTyped(text) => self.translation_draft = text,
            Action::TranslationKeyKept => {
                let key = self.translation_draft.trim().to_owned();
                if key != self.translation_key {
                    let (kept, sender) = (key.clone(), self.sender.clone());
                    self.saver.submit(move || {
                        if let Err(message) = auth::store_translation_key(&kept) {
                            let _ = sender.send(Event::KeptFailed(message));
                            wake::wake();
                        }
                    });
                    self.translation_key = key;
                    self.translation = None;
                }
            }
            Action::ShowLyrics(open) => {
                self.saved.lyrics_open = open;
                if matches!(self.lyrics, Some((_, Words::Failed))) {
                    self.lyrics = None;
                }
            }
            Action::ClearHistory => {
                let undo = Action::RestoreHistory(std::mem::take(&mut self.saved.recent));
                self.offer("History cleared", Some(("Undo", undo)), NOTICE_TIME);
                self.rebuild_home();
            }
            Action::RestoreHistory(recent) => {
                self.saved.recent = recent;
                self.notice = None;
                self.rebuild_home();
            }
            Action::ShowOnDiscord(shown) => {
                self.saved.discord = shown;
                self.discord_linked = None;
                self.discord = shown.then(|| link_discord(&self.sender));
            }
            Action::DiscordHeadline(headline) => self.saved.discord_headline = headline,
            Action::DiscordName(name) => {
                self.saved.discord_name = name;
                self.saved.discord_headline = Headline::Custom;
            }
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
impl App {
    pub fn parking(&self) -> bool {
        self.parking
    }

    fn start_parking(&mut self) {
        self.parking = true;
        wake::point_at_parked();
    }

    fn let_go_of_the_window(&mut self) {
        self.art = Art::idle();
        self.ctx = egui::Context::default();
        self.set_recording(None);
        self.overlay_open &= hotkeys::layer_overlay();
        self.fitted = None;
    }

    pub fn attach(&mut self, cc: &eframe::CreationContext<'_>) {
        ui::install(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|options| options.zoom_with_keyboard = false);
        self.ctx = cc.egui_ctx.clone();
        self.zoom_immediate = true;
        wake::point_at_window(self.ctx.clone());
        self.art = Art::new(wake::wake, self.yt.agent.clone(), self.disk.clone());
        self.title_bar = ui::TitleBar::new(cc);
        self.window = tray::window_of(cc);
        self.geometry = cc.storage.and_then(|storage| storage.get_string(WINDOW_KEY));
        self.parking = false;
        self.fresh_window = true;
    }

    pub fn step_unseen(&mut self) -> (bool, bool) {
        let playback = self.playback.clone();
        let mut playback = playback.lock().unwrap();
        self.sync(&mut playback);
        self.drain(&mut playback);
        let layered = hotkeys::layer_overlay();
        let shown = layered && self.saved.overlay && self.overlay_open;
        let actions = if layered { ui::layer_overlay(self, shown) } else { Vec::new() };
        for action in actions {
            self.apply(action, &mut playback);
        }
        self.sync(&mut playback);
        drop(playback);
        self.look_up_covers();
        self.publish_presence();
        (self.playing() || self.player.loading(), shown)
    }

    pub fn keep_state(&mut self) {
        self.collect_saved();
        if let Some(files) = crate::parked::Files::of_profile() {
            files.write_state(&self.saved);
        }
    }

    pub fn finish_unseen(&mut self) {
        self.keep_state();
        self.saver.finish();
        if let Some(program) = &self.restart {
            update::restart(program, &self.restart_arguments());
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if cfg!(windows) {
            egui::Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
        } else {
            egui::Color32::TRANSPARENT.to_normalized_gamma_f32()
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(feature = "capture")]
        if let Some(capture) = &mut self.capture {
            capture.begin_update();
            if !self.first_update_seen {
                self.first_update_seen = true;
                crate::phase("first update begins");
            }
        }
        wake::frame_drawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        if std::mem::take(&mut self.fresh_window) {
            tray::present_new_window(ctx);
        }
        if ctx.input(|input| input.viewport().close_requested()) {
            match tray::on_close_request(self.tray.is_some()) {
                Closing::Quit => {}
                Closing::Hide => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    if let Some(tray) = &self.tray {
                        tray.hide();
                    }
                }
                Closing::Park => {
                    #[cfg(all(unix, not(target_os = "macos")))]
                    self.start_parking();
                }
            }
        } else if cfg!(all(unix, not(target_os = "macos"))) && tray::quitting() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let (size, minimized, monitor, resizable, native) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                input.content_rect().size(),
                viewport.minimized == Some(true),
                viewport.monitor_size,
                viewport.maximized != Some(true) && viewport.fullscreen != Some(true),
                viewport.native_pixels_per_point,
            )
        });
        self.native_pixels = native;
        let zoom_settled = ctx.zoom_factor() == self.sized_for_zoom;
        if !zoom_settled {
            self.sized_for_zoom = ctx.zoom_factor();
            self.fitted = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(WINDOW_MIN.into()));
        }
        if zoom_settled
            && let Some(monitor) = monitor
            && native.is_some()
        {
            let pixels = ctx.pixels_per_point();
            self.monitor_fit = Some(crate::scale::largest_fit((monitor.x * pixels, monitor.y * pixels)));
        }
        let wanted_zoom = self.ui_scale().zip(native).map(|(absolute, native)| absolute / native);
        if let Some(scale) = wanted_zoom
            && ctx.zoom_factor() != scale
        {
            let since = self
                .zoom_pending
                .filter(|(held, _)| *held == scale)
                .map_or(Instant::now(), |(_, since)| since);
            if self.zoom_immediate || since.elapsed() > Duration::from_millis(300) {
                self.zoom_immediate = false;
                ctx.set_zoom_factor(scale);
                self.zoom_pending = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
                self.zoom_pending = Some((scale, since));
            }
        } else {
            self.zoom_pending = None;
        }
        if zoom_settled {
            self.keep_window_on_screen(ctx, size, monitor, minimized, resizable);
        }
        let unseen = minimized || tray::hidden();
        self.check_when_due(!unseen && ctx.input(|input| input.focused));
        self.note_unseen(ctx, unseen);
        self.art.begin_frame(ctx, self.resting);
        self.song_number = self.player.song_number();
        let playback = self.playback.clone();
        let mut playback = playback.lock().unwrap();
        self.sync(&mut playback);
        if let Some(after) = self.drain(&mut playback) {
            ctx.request_repaint_after(after);
        }
        let mut actions = Vec::new();
        if unseen {
            ui::blank(self, ctx);
        } else {
            if !self.record(ctx) {
                actions = self.shortcuts(ctx);
            }
            actions.extend(ui::draw(self, ctx));
        }
        if !cfg!(windows) {
            actions.extend(ui::overlay(self, ctx));
        }
        for action in actions {
            self.apply(action, &mut playback);
        }
        self.sync(&mut playback);
        #[cfg(feature = "capture")]
        if let Some(mut capture) = self.capture.take() {
            capture.end_update(self, ctx, &mut playback);
            self.capture = Some(capture);
            if !self.first_update_ended {
                self.first_update_ended = true;
                crate::phase("first update ends");
            }
            if !self.home_phase_seen && !self.home_parts.is_empty() {
                self.home_phase_seen = true;
                crate::phase("first frame with home content");
            }
        }
        drop(playback);
        self.look_up_covers();
        self.look_up_lyrics();
        self.feed_captions();
        self.mind_mini();
        self.mind_equalizer();
        self.write_diary();
        self.mind_pins();
        self.look_up_translation();
        if self.playing() || self.player.loading() {
            ctx.request_repaint_after(self.progress_tick(unseen, ui::watched(ctx)));
        }
        if !unseen {
            tray::picture_drawn();
        }
        if !unseen && let Some(after) = self.sleep.next_label_change(Instant::now()) {
            ctx.request_repaint_after(after);
        }
        self.publish_presence();
    }

    #[cfg(feature = "capture")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(capture) = &mut self.capture {
            raw_input.events.extend(capture.take_events());
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(all(unix, not(target_os = "macos")))]
        let used_again = self.parking;
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        let used_again = false;
        self.saver.settle(used_again);
        tray::release_activation();
        #[cfg(all(unix, not(target_os = "macos")))]
        if self.parking {
            self.let_go_of_the_window();
        }
        if let Some(program) = &self.restart {
            update::restart(program, &self.restart_arguments());
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let minimized = self.ctx.input(|input| input.viewport().minimized == Some(true));
        match (&self.geometry, minimized) {
            (Some(geometry), true) => storage.set_string(WINDOW_KEY, geometry.clone()),
            (_, true) => {}
            (_, false) => self.geometry = storage.get_string(WINDOW_KEY),
        }
        self.collect_saved();
        let closing = self.restart.is_some() || self.ctx.input(|input| input.viewport().close_requested());
        self.save_library(storage, closing);
        self.save_moment();
        if let Some(write) = self.diary.page_to_write(closing) {
            self.saver.submit(write);
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        crate::parked::forget_superseded();
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn starting_state(cc: &eframe::CreationContext<'_>) -> Saved {
    crate::parked::recover(stored_state(cc))
}

fn stored_state(cc: &eframe::CreationContext<'_>) -> Option<Saved> {
    let storage = cc.storage?;
    let state = eframe::get_value(storage, eframe::APP_KEY);
    if state.is_none()
        && let Some(raw) = storage.get_string(eframe::APP_KEY)
    {
        update::keep_unreadable_state(&raw);
    }
    state
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn starting_state(cc: &eframe::CreationContext<'_>) -> Saved {
    stored_state(cc).unwrap_or_default()
}

impl Drop for App {
    fn drop(&mut self) {
        tray::release_activation();
    }
}

fn watched_window(cc: &eframe::CreationContext<'_>) -> isize {
    let window = tray::window_of(cc);
    #[cfg(windows)]
    crate::sight::watch(window, cc.egui_ctx.clone());
    window
}

fn link_discord(sender: &Sender<Event>) -> Discord {
    let sender = sender.clone();
    Discord::start(move |linked| {
        let _ = sender.send(Event::Discord(linked));
        wake::wake();
    })
}

fn check_due(since: Duration, just_opened: bool, saving_data: bool) -> bool {
    let patience = if just_opened { CHECK_ON_RETURN } else { CHECK_EVERY };
    since >= if saving_data { patience * 4 } else { patience }
}

fn overlay_after_toggle(enabled: bool, open: bool) -> bool {
    enabled && !open
}

pub fn usable_queue_width(width: f32) -> f32 {
    if width.is_nan() {
        QUEUE_WIDTH_DEFAULT
    } else {
        width.clamp(QUEUE_WIDTH_MIN, QUEUE_WIDTH_MAX)
    }
}

pub fn usable_opacity(opacity: f32) -> f32 {
    if opacity.is_nan() {
        OVERLAY_OPACITY_DEFAULT
    } else {
        opacity.clamp(OVERLAY_OPACITY_MIN, 1.0)
    }
}

fn toggle(list: &mut Vec<Item>, item: Item) {
    match list.iter().position(|existing| existing.key() == item.key()) {
        Some(at) => drop(list.remove(at)),
        None => list.insert(0, item),
    }
}

fn release_notes(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.trim().trim_start_matches(['-', '*']).trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

fn own_taste(recent: &[Item], liked: &[Item], disliked: &[String], wanted: usize) -> Vec<Item> {
    let longest = recent.len().max(liked.len());
    let taken_in_turn = (0..longest).flat_map(|at| recent.get(at).into_iter().chain(liked.get(at)));
    let mut seeds: Vec<Item> = Vec::new();
    for item in taken_in_turn.filter(|item| item.is_song() && !disliked.contains(&item.video_id)) {
        if seeds.len() == wanted {
            break;
        }
        if !seeds.iter().any(|seed| seed.credit() == item.credit()) {
            seeds.push(item.clone());
        }
    }
    seeds
}

fn listen_again(recent: &[Item], disliked: &[String]) -> Option<Section> {
    let items: Vec<Item> = recent
        .iter()
        .filter(|item| !disliked.contains(&item.video_id))
        .take(LISTEN_AGAIN)
        .cloned()
        .collect();
    (items.len() >= LISTEN_AGAIN_FEWEST).then(|| Section {
        title: "Listen again".to_owned(),
        layout: Layout::Compact,
        items,
        all: None,
        brief: None,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum HomeWants {
    #[default]
    Anything,
    Refresh,
    OnlyFresh,
}

fn search_debounce(frugal: bool) -> Duration {
    if frugal { FRUGAL_SEARCH_DEBOUNCE } else { SEARCH_DEBOUNCE }
}

fn library_needs(kept: &cache::Library, everything: bool, frugal: bool) -> (bool, bool, bool) {
    let (patience, whole) = if frugal {
        (FRUGAL_FRESH, FRUGAL_LIKED_WHOLE)
    } else {
        (FRESH, LIKED_WHOLE)
    };
    let old = |at: u64, patience: Duration| everything || cache::age_of(at) >= patience;
    let every_like = old(kept.liked_whole_at, whole);
    (old(kept.items_at, patience), every_like || old(kept.liked_at, patience), every_like)
}

fn public_sections(parts: &[(usize, Vec<Section>)]) -> Vec<Section> {
    parts
        .iter()
        .filter(|(order, _)| *order >= FIRST_PUBLIC_ORDER)
        .flat_map(|(_, sections)| sections.iter().cloned())
        .collect()
}

fn settle_section(page: &mut Page, at: usize, target: &Target, items: Vec<Item>) {
    if let Some(section) = page.sections.get_mut(at).filter(|section| section.all.as_ref() == Some(target)) {
        section.all = None;
        if !items.is_empty() {
            section.brief = Some(section.items.len());
            section.items = items;
        }
    }
}

#[cfg(test)]
impl App {
    fn offline(saved: Saved, disk: Option<Arc<Store>>) -> Self {
        let mut client = Client::new(String::new());
        client.agent = ureq::AgentBuilder::new()
            .resolver(|_: &str| -> std::io::Result<Vec<std::net::SocketAddr>> {
                loop {
                    std::thread::park();
                }
            })
            .build();
        let yt = Arc::new(client);
        let (signals, _) = mpsc::channel();
        let player = Player::new(yt.clone(), || {});
        let status = player.status();
        let effects = player.effects.clone();
        let playback = Arc::new(Mutex::new(Playback::new(player, yt.clone(), signals, &saved)));
        let (sender, events) = mpsc::channel();
        let ctx = egui::Context::default();
        Self {
            #[cfg(feature = "capture")]
            capture: None,
            #[cfg(feature = "capture")]
            first_update_seen: false,
            #[cfg(feature = "capture")]
            first_update_ended: false,
            #[cfg(feature = "capture")]
            home_phase_seen: false,
            title_bar: ui::TitleBar::new(&eframe::CreationContext::_new_kittest(ctx.clone())),
            ctx,
            yt,
            events,
            sender,
            autoplay: None,
            home_parts: Vec::new(),
            home_cached: None,
            home_wants: HomeWants::default(),
            own_home: None,
            kept_library: cache::Library::default(),
            library_asked: None,
            recent_likes: Vec::new(),
            volume_nudged: None,
            volume_before_mute: 0.8,
            home_is_own: false,
            library_mark: None,
            saved_position_ms: 0,
            moment: Moment::default(),
            unseen_since: None,
            resting: false,
            trimmed: false,
            public_home_epoch: None,
            disk,
            songs: None,
            asking: None,
            pins: Pins::in_folder(None),
            pin_total: (0, 0),
            diary: Diary::at(None),
            diary_seen: (0, false, 0),
            pin_progress: HashMap::new(),
            pins_seen: (0, 0),
            ledger: Ledger::new(),
            searches: SearchGate::new(),
            stale_results: None,
            saver: auth::Saver::new(),
            geometry: None,
            cancel_sign_in: Arc::default(),
            restoring_account: false,
            cover_queue: Vec::new(),
            cover_tried: HashSet::new(),
            fetching_all: HashSet::new(),
            cover_lookups: 0,
            media: None,
            discord: None,
            network: None,
            hotkeys: None,
            tray: None,
            game: None,
            remote: None,
            captions: None,
            tapping: None,
            effects,
            window: 0,
            fitted: None,
            native_pixels: None,
            zoom_pending: None,
            zoom_immediate: true,
            sized_for_zoom: 1.0,
            monitor_fit: None,
            replaced: None,
            growing: None,
            playback,
            synced: 0,
            sleep: Sleep::Off,
            sign_in: None,
            folder_editor: None,
            tag_editor: None,
            sidebar_filter: String::new(),
            sidebar_search_open: false,
            sidebar_search_focus: false,
            sidebar_kind: None,
            library_tab: LibraryTab::All,
            library_filter: String::new(),
            library_tag: None,
            library_folder: None,
            catalog: Arc::new(Catalog::with_cache(&[], &[], &[])),
            library_loaded: Vec::new(),
            library: Vec::new(),
            accounts: Vec::new(),
            player: status,
            art: Art::idle(),
            scenery: Scenery::default(),
            history: vec![Route::Home],
            at: 0,
            pages: HashMap::new(),
            query: String::new(),
            typed: None,
            focus_search: false,
            expanded: false,
            lyrics: None,
            lyrics_nudge_ms: 0,
            lyrics_query: String::new(),
            lyrics_searching: false,
            moving_lyrics: false,
            lyrics_turn: Arc::default(),
            lyrics_ahead: String::new(),
            song_number: 0,
            translation: None,
            translation_key: String::new(),
            translation_draft: String::new(),
            translations: HashMap::new(),
            saved,
            notice: None,
            update: None,
            updating: false,
            staged: None,
            checking: false,
            checked: None,
            check_failed: false,
            in_use: false,
            restart_when_staged: false,
            moonlight_asked: false,
            resume_after_restart: false,
            beta_supported: false,
            discord_linked: None,
            hotkey_taken: Vec::new(),
            recording: None,
            mini: None,
            overlay_open: false,
            overlay_origin: None,
            overlay_snapping: false,
            queue_forced: false,
            #[cfg(all(unix, not(target_os = "macos")))]
            layer_overlay: std::cell::OnceCell::new(),
            notes: Vec::new(),
            restart: None,
            #[cfg(all(unix, not(target_os = "macos")))]
            parking: false,
            #[cfg(all(unix, not(target_os = "macos")))]
            fresh_window: false,
        }
    }

    fn deliver(&mut self, event: Event) {
        let _ = self.sender.send(event);
        let playback = self.playback.clone();
        self.drain(&mut playback.lock().unwrap());
    }

    fn act(&mut self, action: Action) {
        let playback = self.playback.clone();
        self.apply(action, &mut playback.lock().unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ytm::Layout;

    const SIGNED_IN_COOKIE: &str = "SAPISID=test";

    fn store(name: &str) -> Arc<Store> {
        let folder = std::env::temp_dir().join(format!("tubefast-app-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Store::in_folder_for_tests(&folder)
    }

    fn named(title: &str) -> Item {
        Item {
            title: title.into(),
            video_id: title.into(),
            subtitle: title.into(),
            ..Item::default()
        }
    }

    fn shelf(title: &str) -> Section {
        Section {
            title: title.into(),
            layout: Layout::Compact,
            items: vec![named("song")],
            all: None,
            brief: None,
        }
    }

    fn home_titles(app: &App) -> Vec<String> {
        match app.pages.get(&Route::Home) {
            Some(Load::Ready(page)) => page.sections.iter().map(|section| section.title.clone()).collect(),
            _ => Vec::new(),
        }
    }

    fn finish_home(app: &mut App, title: &str) {
        let ticket = app.ledger.current(&Route::Home).unwrap();
        app.deliver(Event::Part(ticket, FIRST_PUBLIC_ORDER, vec![shelf(title)]));
        app.deliver(Event::Page(Route::Home, ticket, Ok(Box::default())));
        app.saver.drain();
    }

    fn settle_typing(app: &mut App, text: &str) {
        app.query = text.into();
        app.typed = Instant::now().checked_sub(SEARCH_DEBOUNCE);
        assert!(app.typed.is_some());
        let playback = app.playback.clone();
        app.drain(&mut playback.lock().unwrap());
    }

    #[test]
    fn shared_links_open_what_they_were_copied_from() {
        let song = Item {
            video_id: "dQw4w9WgXcQ".into(),
            ..Item::default()
        };
        let link = share_link(&song);
        assert_eq!(submitted(Route::Search(link.clone())), Route::Search(link));
        assert_eq!(
            submitted(Route::Search("https://youtu.be/dQw4w9WgXcQ?si=x".into())),
            Route::Search(share_link(&song))
        );
        for id in ["VLPLabc", "MPREb_abc123", "UCuAXFkgsw1L7xaCfnd5JJOw"] {
            let page = Item {
                browse_id: id.into(),
                ..Item::default()
            };
            assert_eq!(submitted(Route::Search(share_link(&page))), Route::Browse(id.into()));
        }
        let artist = Item {
            artist_id: "UCuAXFkgsw1L7xaCfnd5JJOw".into(),
            ..Item::default()
        };
        assert_eq!(
            submitted(Route::Search(share_link(&artist))),
            Route::Browse(artist.artist_id.clone())
        );
        assert_eq!(submitted(Route::Search("daft punk".into())), Route::Search("daft punk".into()));
    }

    #[test]
    fn a_pasted_link_waits_for_enter() {
        let mut app = App::offline(Saved::default(), None);
        settle_typing(&mut app, "https://music.youtube.com/playlist?list=PLabc");
        assert!(app.typed.is_none());
        assert!(*app.route() == Route::Home);

        app.act(Action::Go(Route::Search(app.query.clone())));
        assert!(*app.route() == Route::Browse("VLPLabc".into()));

        settle_typing(&mut app, "daft punk");
        assert!(*app.route() == Route::Search("daft punk".into()));
    }

    #[test]
    fn a_linked_song_that_arrives_late_neither_plays_nor_takes_over() {
        let mut app = App::offline(Saved::default(), None);
        app.act(Action::Go(Route::Search("https://youtu.be/dQw4w9WgXcQ".into())));
        let linked = app.route().clone();
        let ticket = app.ledger.current(&linked).unwrap();
        app.act(Action::Go(Route::Liked));

        let page = Page {
            sections: vec![shelf("From your link")],
            ..Page::default()
        };
        app.deliver(Event::Page(linked.clone(), ticket, Ok(Box::new(page))));

        assert!(*app.route() == Route::Liked);
        assert!(app.now_playing().is_none());
        assert!(matches!(app.pages.get(&linked), Some(Load::Ready(_))));
    }

    #[test]
    fn reloading_a_search_that_waits_its_turn_still_loads_it() {
        let mut app = App::offline(Saved::default(), None);
        let [first, second, third] = ["a", "b", "c"].map(|query| Route::Search(query.into()));
        for route in [&first, &second, &third] {
            app.go(route.clone());
        }
        app.act(Action::Reload);

        let ticket = app.ledger.current(&first).unwrap();
        app.deliver(Event::Page(first, ticket, Ok(Box::default())));

        assert!(matches!(app.pages.get(&third), Some(Load::Loading)));
        assert!(app.ledger.current(&third).is_some());
    }

    #[test]
    fn clearing_history_drops_what_was_built_from_it_and_undo_brings_it_back() {
        let saved = Saved {
            recent: vec![named("Seed")],
            ..Saved::default()
        };
        let mut app = App::offline(saved, None);
        app.ensure(&Route::Home);
        let old = app.ledger.current(&Route::Home).unwrap();
        app.deliver(Event::Part(old, 0, vec![shelf("More like Seed")]));
        assert_eq!(home_titles(&app), ["More like Seed"]);

        app.act(Action::ClearHistory);
        app.deliver(Event::Part(old, 0, vec![shelf("More like Seed")]));

        assert!(home_titles(&app).is_empty());
        assert_ne!(app.ledger.current(&Route::Home), Some(old));
        assert!(matches!(app.pages.get(&Route::Home), Some(Load::Loading)));

        let cleared = app.ledger.current(&Route::Home).unwrap();
        app.act(Action::RestoreHistory(vec![named("Seed")]));

        assert_eq!(app.saved.recent.len(), 1);
        assert_ne!(app.ledger.current(&Route::Home), Some(cleared));
    }

    #[test]
    fn a_home_asked_for_while_signed_in_never_reaches_the_disk() {
        let disk = store("expired-home");
        let mut app = App::offline(Saved::default(), Some(disk.clone()));
        app.yt.set_session(Some(SIGNED_IN_COOKIE.into()));
        app.ensure(&Route::Home);
        app.yt.set_session(None);

        finish_home(&mut app, "Your mixes");

        assert!(disk.read_home().is_none());
    }

    #[test]
    fn a_home_asked_for_while_signed_out_is_kept_on_disk() {
        let disk = store("public-home");
        let mut app = App::offline(Saved::default(), Some(disk.clone()));
        app.ensure(&Route::Home);

        finish_home(&mut app, "Quick picks");

        assert_eq!(disk.read_home().unwrap()[0].title, "Quick picks");
    }

    fn signed_in_app(name: &str, disk: &Arc<Store>) -> App {
        let mut app = App::offline(Saved::default(), Some(disk.clone()));
        app.yt.set_session(Some(SIGNED_IN_COOKIE.into()));
        app.saved.account = Some(Account {
            name: name.into(),
            photo: String::new(),
            page: String::new(),
        });
        app
    }

    fn deliver_what_the_disk_has(app: &mut App) {
        let playback = app.playback.clone();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !matches!(app.pages.get(&Route::Home), Some(Load::Ready(_))) {
            assert!(Instant::now() < deadline);
            app.drain(&mut playback.lock().unwrap());
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_personal_home_opens_from_disk_for_the_same_account_only() {
        let disk = store("own-home");
        let mut app = signed_in_app("me", &disk);
        app.ensure(&Route::Home);
        finish_home(&mut app, "Your mixes");
        assert!(disk.read_home().is_none());

        let mut again = signed_in_app("me", &disk);
        again.ensure(&Route::Home);
        deliver_what_the_disk_has(&mut again);
        assert_eq!(home_titles(&again), ["Your mixes"]);

        let mut other = signed_in_app("someone else", &disk);
        other.ensure(&Route::Home);
        std::thread::sleep(Duration::from_millis(100));
        let playback = other.playback.clone();
        other.drain(&mut playback.lock().unwrap());
        assert!(!home_titles(&other).contains(&"Your mixes".to_owned()));
    }

    #[test]
    fn a_saved_home_is_replaced_by_a_newer_one_and_kept_when_the_refresh_fails() {
        for refreshed in [true, false] {
            let mut app = App::offline(Saved::default(), None);
            app.ensure(&Route::Home);
            let ticket = app.ledger.current(&Route::Home).unwrap();
            app.deliver(Event::CachedHome(ticket, vec![(1, vec![shelf("Saved")])]));
            assert_eq!(home_titles(&app), ["Saved"]);
            if refreshed {
                app.deliver(Event::Part(ticket, 1, vec![shelf("New")]));
                assert_eq!(home_titles(&app), ["Saved"]);
            }
            let result = if refreshed { Ok(Box::default()) } else { Err("offline".to_owned()) };
            app.deliver(Event::Page(Route::Home, ticket, result));
            assert_eq!(home_titles(&app), [if refreshed { "New" } else { "Saved" }]);
        }
    }

    #[test]
    fn the_library_opens_from_disk_and_signing_out_clears_it() {
        let disk = store("own-library");
        let mut app = signed_in_app("me", &disk);
        app.load_library(false);
        let batch = app.ledger.current(&Route::Library).unwrap();
        let playlist = Item {
            title: "Road trip".into(),
            browse_id: "VLPL1".into(),
            ..Item::default()
        };
        app.deliver(Event::Library(batch, vec![(LibrarySource::Playlists, Some(vec![playlist]))]));
        app.saver.drain();
        let who = app.who().unwrap();
        assert_eq!(disk.read_library(&who).unwrap().items[0].title, "Road trip");

        let mut again = signed_in_app("me", &disk);
        again.load_library(false);
        let batch = again.ledger.current(&Route::Library).unwrap();
        again.deliver(Event::CachedLibrary(batch, disk.read_library(&who).unwrap()));
        assert!(again.catalog.get("VLPL1").is_some() && again.library_loaded.is_empty());

        again.leave_session();
        again.saver.drain();
        assert!(again.library.is_empty() && again.catalog.get("VLPL1").is_none());
        assert!(disk.read_library(&who).is_none());
        assert_eq!(again.kept_library.items_at, 0);
    }

    #[test]
    fn a_like_made_during_a_refresh_is_not_undone_by_it() {
        let disk = store("likes");
        let mut app = signed_in_app("me", &disk);
        app.saved.signed_out_liked = Some(Vec::new());
        app.saved.liked = vec![song_named("a"), song_named("b"), song_named("c")];
        app.load_library(false);
        let batch = app.ledger.current(&Route::Library).unwrap();
        app.act(Action::Like(song_named("new")));
        app.act(Action::Like(song_named("b")));
        let titles = |app: &App| app.saved.liked.iter().map(|song| song.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&app), ["new", "a", "c"]);
        let before_the_likes = Likes {
            newest: vec![song_named("phone"), song_named("a"), song_named("b"), song_named("c")],
            whole: true,
        };
        app.deliver(Event::Liked(batch, before_the_likes));
        assert_eq!(titles(&app), ["new", "phone", "a", "c"]);
        let session = app.ledger.session();
        app.deliver(Event::LikeRejected(session, song_named("new"), "Like not saved.".into()));
        assert_eq!(titles(&app), ["phone", "a", "c"]);
    }

    fn song_named(title: &str) -> Item {
        Item {
            video_id: title.into(),
            ..named(title)
        }
    }

    #[test]
    fn the_library_is_asked_for_only_when_it_is_old_and_less_often_with_the_saver() {
        let hours_ago = |hours: u64| cache::stamp() - hours * 3600;
        let kept = |items, liked, whole| cache::Library {
            items_at: hours_ago(items),
            liked_at: hours_ago(liked),
            liked_whole_at: hours_ago(whole),
            ..cache::Library::default()
        };
        assert_eq!(library_needs(&cache::Library::default(), false, true), (true, true, true));
        assert_eq!(library_needs(&kept(0, 0, 1), false, false), (false, false, false));
        assert_eq!(library_needs(&kept(1, 1, 2), false, false), (true, true, false));
        assert_eq!(library_needs(&kept(1, 1, 30), false, true), (false, false, false));
        assert_eq!(library_needs(&kept(0, 0, 30), false, false), (false, true, true));
        assert_eq!(library_needs(&kept(0, 0, 0), true, true), (true, true, true));
    }

    #[test]
    fn the_saver_looks_up_only_the_playing_songs_cover_and_the_rest_once_it_is_off() {
        let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        let mut app = App::offline(Saved::default(), None);
        app.queue_covers(ids(&["a", "b"]), None);
        assert_eq!(app.cover_queue, ["a", "b"]);
        app.queue_covers(ids(&["c", "b", "d"]), Some("b"));
        assert_eq!(app.cover_queue, ["b"]);
        app.queue_covers(ids(&["c", "d"]), Some(""));
        assert!(app.cover_queue.is_empty());
        app.queue_covers(ids(&["a", "b", "c", "d"]), None);
        assert_eq!(app.cover_queue, ["a", "b", "c", "d"]);
        app.queue_covers(ids(&["a", "b", "c", "d"]), None);
        assert_eq!(app.cover_queue.len(), 4);
    }

    #[test]
    fn the_saver_waits_longer_before_it_searches_while_typing() {
        let typed = Instant::now();
        let after = |ms, frugal| requests::typing_state(Some(typed), typed + Duration::from_millis(ms), search_debounce(frugal));
        assert!(matches!(after(250, false), Typing::Search));
        assert!(matches!(after(250, true), Typing::Wait(left) if left == Duration::from_millis(450)));
        assert!(matches!(after(700, true), Typing::Search));
    }

    #[test]
    fn the_arrow_keys_move_the_volume_by_whole_percents() {
        let mut app = App::offline(Saved::default(), None);
        let percent = |app: &App| app.saved.volume * 100.0;
        app.act(Action::Volume(0.503));
        app.act(Action::VolumePercent(1));
        assert!((percent(&app) - 51.0).abs() < 1e-3 && app.volume_nudged.is_some());
        app.act(Action::VolumePercent(-3));
        assert!((percent(&app) - 48.0).abs() < 1e-3);
        app.act(Action::VolumePercent(-90));
        assert_eq!(app.saved.volume, 0.0);
        app.act(Action::VolumePercent(1));
        assert!((percent(&app) - 1.0).abs() < 1e-3);
        app.act(Action::VolumePercent(200));
        assert_eq!(app.saved.volume, 1.0);
    }

    #[test]
    fn pasted_lyrics_can_be_timed_by_tapping_and_follow_the_song() {
        let mut app = App::offline(Saved::default(), None);
        app.act(Action::PasteLyrics("one".to_owned()));
        assert!(app.lyrics.is_none() && app.notice.is_some());
        let song = |id: &str| Item {
            video_id: id.to_owned(),
            ..Item::default()
        };
        app.saved.queue = vec![song("a"), song("b")];
        app.saved.current = Some(0);
        app.act(Action::PasteLyrics("one\n\ntwo\n".to_owned()));
        let timed = |app: &App| match &app.lyrics {
            Some((id, Words::Ready(lyrics))) => (id.clone(), lyrics.synced),
            _ => panic!("no lyrics"),
        };
        assert_eq!(timed(&app), ("a".to_owned(), false));
        app.act(Action::StartTapping);
        app.act(Action::TapLine);
        app.act(Action::UntapLine);
        app.act(Action::TapLine);
        assert!(app.tapping.is_some());
        app.act(Action::TapLine);
        assert!(app.tapping.is_none());
        assert_eq!(timed(&app), ("a".to_owned(), true));
        app.act(Action::PasteLyrics("[00:01.00] one".to_owned()));
        assert!(timed(&app).1);
        app.act(Action::PasteLyrics("one".to_owned()));
        app.act(Action::StartTapping);
        app.saved.current = Some(1);
        app.feed_captions();
        assert!(app.tapping.is_none());
    }

    #[test]
    fn late_answers_for_skipped_songs_and_own_lyrics_are_never_replaced() {
        let mut app = App::offline(Saved::default(), None);
        let song = |id: &str| Item {
            video_id: id.to_owned(),
            ..Item::default()
        };
        app.saved.queue = vec![song("a"), song("b")];
        app.saved.current = Some(0);
        let words = |line: &str| Lyrics::new(vec![(1, line.to_owned())], true, String::new());
        app.lyrics = Some(("a".to_owned(), Words::Loading));
        let turn = app.lyrics_turn.load(Relaxed);
        app.act(Action::PasteLyrics("[00:01.00] mine".to_owned()));
        app.sender
            .send(Event::Lyrics(turn, "a".to_owned(), Ok(Some(words("late"))), 0))
            .unwrap();
        app.act(Action::LyricsQuery("x".to_owned()));
        let playback = app.playback.clone();
        app.drain(&mut playback.lock().unwrap());
        let shown = |app: &App| match &app.lyrics {
            Some((_, Words::Ready(lyrics))) => lyrics.lines[0].1.clone(),
            _ => panic!("no lyrics"),
        };
        assert_eq!(shown(&app), "mine");
        let turn = app.lyrics_turn.load(Relaxed);
        app.sender.send(Event::Lyrics(turn, "b".to_owned(), Ok(None), 0)).unwrap();
        app.sender
            .send(Event::Lyrics(turn, "a".to_owned(), Ok(Some(words("fresh"))), -500))
            .unwrap();
        app.drain(&mut playback.lock().unwrap());
        assert_eq!((shown(&app).as_str(), app.lyrics_nudge_ms), ("fresh", -500));
    }

    #[test]
    fn nudging_moves_half_a_second_and_only_works_on_timed_lyrics() {
        let mut app = App::offline(Saved::default(), None);
        app.act(Action::NudgeLyrics(1));
        assert_eq!(app.lyrics_nudge_ms, 0);
        app.lyrics = Some((
            "a".to_owned(),
            Words::Ready(Lyrics::new(vec![(1, "x".to_owned())], true, String::new())),
        ));
        app.act(Action::NudgeLyrics(1));
        app.act(Action::NudgeLyrics(-3));
        assert_eq!(app.lyrics_nudge_ms, -1_000);
        app.act(Action::NudgeLyrics(-900));
        assert_eq!(app.lyrics_nudge_ms, -FARTHEST_NUDGE_MS);
        app.lyrics = Some((
            "a".to_owned(),
            Words::Ready(Lyrics::new(vec![(0, "x".to_owned())], false, String::new())),
        ));
        app.act(Action::NudgeLyrics(1));
        assert_eq!(app.lyrics_nudge_ms, -FARTHEST_NUDGE_MS);
    }

    #[test]
    fn muting_twice_brings_the_same_volume_back() {
        let mut app = App::offline(Saved::default(), None);
        app.act(Action::Volume(0.37));
        app.act(Action::Mute);
        assert_eq!(app.saved.volume, 0.0);
        app.act(Action::Mute);
        assert_eq!(app.saved.volume, 0.37);
    }

    #[test]
    fn arrow_keys_reach_the_volume_only_when_nothing_else_has_the_keyboard() {
        let mut app = App::offline(Saved::default(), None);
        let ctx = egui::Context::default();
        let field = egui::Id::new("field");
        let mut press = |typing: bool, key: egui::Key, modifiers: egui::Modifiers| {
            let event = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            let input = egui::RawInput {
                events: vec![event; 2],
                modifiers,
                ..egui::RawInput::default()
            };
            let mut found = Vec::new();
            let _ = ctx.run(input, |ctx| {
                ctx.memory_mut(|memory| {
                    if typing {
                        memory.request_focus(field)
                    } else {
                        memory.surrender_focus(field)
                    }
                });
                found = app.shortcuts(ctx);
            });
            found.iter().find_map(|action| match action {
                Action::VolumePercent(steps) => Some(*steps),
                _ => None,
            })
        };
        let none = egui::Modifiers::NONE;
        assert_eq!(press(false, egui::Key::ArrowUp, none), Some(2));
        assert_eq!(press(false, egui::Key::ArrowDown, none), Some(-2));
        assert_eq!(press(false, egui::Key::ArrowUp, egui::Modifiers::COMMAND), None);
        assert_eq!(press(true, egui::Key::ArrowUp, none), None);
    }

    #[test]
    fn dj_mode_and_crossfade_are_never_on_together() {
        let mut app = App::offline(Saved::default(), None);
        let both = Plugins {
            dj: true,
            crossfade: true,
            ..Plugins::default()
        };
        app.act(Action::Plugins(both));
        assert!(app.saved.plugins.dj && !app.saved.plugins.crossfade);
    }

    #[test]
    fn a_like_ends_a_dislike_and_undoing_a_dislike_brings_the_like_back() {
        let mut app = App::offline(Saved::default(), None);
        let song = crate::diary::song_for_tests("a", "One");
        app.act(Action::Like(song.clone()));
        app.act(Action::Dislike(song.clone()));
        assert!(app.is_disliked(&song) && app.saved.liked.is_empty());
        let (_, undo) = app.notice.as_ref().unwrap().action.clone().unwrap();
        app.act(undo);
        assert!(!app.is_disliked(&song));
        assert_eq!(app.saved.liked, [song]);
    }

    #[test]
    fn a_deleted_folder_comes_back_with_undo() {
        let mut app = App::offline(Saved::default(), None);
        let folder = app.saved.sidebar.create_folder("Gym");
        app.act(Action::DeleteFolder(folder.clone()));
        assert!(app.saved.sidebar.folder(&folder).is_none());
        let (_, undo) = app.notice.as_ref().unwrap().action.clone().unwrap();
        app.act(undo);
        assert!(app.saved.sidebar.folder(&folder).is_some());
        assert!(app.notice.is_none());
    }

    #[test]
    fn signing_out_asks_first() {
        let mut app = App::offline(Saved::default(), None);
        app.act(Action::Ask(Some(Question::SignOut)));
        assert_eq!(app.asking, Some(Question::SignOut));
        app.act(Action::Ask(None));
        assert_eq!(app.asking, None);
        app.act(Action::Ask(Some(Question::SignOut)));
        app.act(Action::SignOut);
        assert_eq!(app.asking, None);
    }

    #[test]
    fn stats_change_on_the_page_as_soon_as_a_song_counts_and_after_a_reset() {
        let mut app = App::offline(Saved::default(), None);
        assert!(app.diary.best(5, 5).songs.is_empty());
        app.diary.play_for_tests("a", 3);
        assert_eq!(app.diary.best(5, 5).times, [3]);
        app.diary.play_for_tests("a", 1);
        assert_eq!(app.diary.best(5, 5).times, [4]);
        app.act(Action::ResetStats);
        assert!(app.diary.best(5, 5).songs.is_empty());
    }

    #[test]
    fn a_pinned_playlist_opens_from_the_pin_away_from_wifi() {
        let mut app = App::offline(Saved::default(), None);
        let list = Item {
            title: "Mine".to_owned(),
            browse_id: "VLmine".to_owned(),
            ..Item::default()
        };
        let track = |id: &str| Item {
            video_id: id.to_owned(),
            ..Item::default()
        };
        app.pins.toggle(list, ["a", "b"].map(track).to_vec());
        app.pins.allow(false, Some(String::new()));
        let route = Route::Browse("VLmine".to_owned());
        app.act(Action::Go(route.clone()));
        app.deliver(Event::Network(None));
        let Some(Load::Ready(page)) = app.pages.get(&route) else { panic!() };
        assert_eq!((page.songs().len(), page.partial), (2, false));
    }

    #[test]
    fn the_data_saver_goes_with_the_network_and_with_a_marked_one() {
        let mut app = App::offline(Saved::default(), None);
        let on = |app: &App| app.saved.plugins.hotspot_saver;
        let network = |name: &str, metered| {
            Some(Network {
                name: name.to_owned(),
                metered: Some(metered),
            })
        };
        app.network = network("My iPhone", false);
        assert!(!app.follow_network());
        let mut plugins = app.saved.plugins.clone();
        plugins.mark_hotspot("My iPhone");
        app.act(Action::Plugins(plugins));
        assert!(on(&app));
        let by_hand = Plugins {
            hotspot_saver: false,
            ..app.saved.plugins.clone()
        };
        app.act(Action::Plugins(by_hand));
        app.network = None;
        app.follow_network();
        app.network = network("My iPhone", false);
        app.follow_network();
        assert!(!on(&app));
        app.act(Action::ResetPlugins);
        assert_eq!(app.saved.plugins.hotspots, ["My iPhone"]);
        app.network = network("Home", false);
        app.follow_network();
        app.network = network("Cafe", true);
        assert!(app.follow_network() && on(&app));
    }

    #[test]
    fn resetting_the_plugins_can_be_undone() {
        let mut app = App::offline(Saved::default(), None);
        let changed = Plugins {
            nightcore: true,
            crossfade_seconds: 9.0,
            smart_shuffle: false,
            ..Plugins::default()
        };
        app.saved.plugins = changed.clone();
        app.act(Action::ResetPlugins);
        assert_eq!(app.saved.plugins, Plugins::default());
        let (_, undo) = app.notice.take().unwrap().action.unwrap();
        app.act(undo);
        assert_eq!(app.saved.plugins, changed);
    }

    #[test]
    fn an_older_library_reload_never_overwrites_a_newer_one() {
        let mut app = App::offline(Saved::default(), None);
        app.yt.set_session(Some(SIGNED_IN_COOKIE.into()));
        app.load_library(false);
        let older = app.ledger.current(&Route::Library).unwrap();
        app.load_library(false);
        let newer = app.ledger.current(&Route::Library).unwrap();

        app.deliver(Event::Liked(
            newer,
            Likes {
                newest: vec![named("new")],
                whole: true,
            },
        ));
        app.deliver(Event::Liked(
            older,
            Likes {
                newest: vec![named("old")],
                whole: true,
            },
        ));

        assert_eq!(app.saved.liked[0].title, "new");
    }

    #[test]
    fn a_like_rejected_for_the_previous_account_leaves_the_next_one_alone() {
        let mut app = App::offline(Saved::default(), None);
        app.yt.set_session(Some(SIGNED_IN_COOKIE.into()));
        let first_account = app.ledger.session();
        app.act(Action::SwitchAccount(Account {
            name: "second".into(),
            photo: String::new(),
            page: "2".into(),
        }));

        app.deliver(Event::LikeRejected(first_account, named("song"), "Like not saved.".into()));

        assert!(app.saved.liked.is_empty());
        let current = app.ledger.session();
        app.deliver(Event::LikeRejected(current, named("song"), "Like not saved.".into()));
        assert_eq!(app.saved.liked.len(), 1);
    }

    #[test]
    fn home_starts_from_what_was_played_and_liked_and_never_from_a_dislike() {
        let by = |title: &str, artist: &str| Item {
            subtitle: artist.into(),
            ..named(title)
        };
        let recent = [by("a", "One"), by("b", "One"), by("c", "Two"), by("d", "Three")];
        let liked = [by("e", "Four"), by("f", "One")];
        let seeds = own_taste(&recent, &liked, &["c".to_owned()], 3);
        let titles: Vec<&str> = seeds.iter().map(|seed| seed.title.as_str()).collect();
        assert_eq!(titles, ["a", "e", "d"]);
        assert!(own_taste(&[], &[], &[], 3).is_empty());
        assert_eq!(listen_again(&recent, &["c".to_owned()]).unwrap().items.len(), 3);
        assert!(listen_again(&recent[..2], &[]).is_none());
    }

    #[test]
    fn a_home_with_history_shows_own_music_first_and_leaves_quick_picks_where_they_are() {
        let saved = Saved {
            recent: vec![named("a"), named("b"), named("c")],
            ..Saved::default()
        };
        let mut app = App::offline(saved, None);
        app.ensure(&Route::Home);
        finish_home(&mut app, "Quick picks");
        assert_eq!(home_titles(&app), ["Listen again", "Quick picks"]);
    }

    #[test]
    fn a_visible_window_stays_smooth_and_a_hidden_one_rests() {
        let mut app = App::offline(Saved::default(), None);
        assert_eq!(app.progress_tick(false, true), PROGRESS_TICK);
        assert_eq!(app.progress_tick(true, false), UNSEEN_TICK);
        assert_eq!(app.progress_tick(false, false), COVERED_TICK);
        (app.saved.overlay, app.overlay_open) = (true, true);
        let with_overlay = |usual| if cfg!(windows) { usual } else { PROGRESS_TICK };
        assert_eq!(app.progress_tick(false, false), with_overlay(COVERED_TICK));
        assert_eq!(app.progress_tick(true, false), with_overlay(UNSEEN_TICK));
    }

    #[test]
    fn a_popular_home_is_replaced_once_something_was_played() {
        let mut app = App::offline(Saved::default(), None);
        app.ensure(&Route::Home);
        finish_home(&mut app, "Quick picks");
        app.go(Route::Library);
        app.saved.recent = vec![named("a"), named("b"), named("c")];
        app.go(Route::Home);
        assert!(app.home_is_own && home_titles(&app).is_empty());
    }

    #[test]
    fn only_public_home_sections_are_kept_for_the_disk() {
        let section = |title: &str| Section {
            title: title.into(),
            layout: Layout::Compact,
            items: Vec::new(),
            all: None,
            brief: None,
        };
        let parts = vec![
            (0, vec![section("More like Seed")]),
            (2, vec![section("More like Other")]),
            (FIRST_PUBLIC_ORDER, vec![section("Explore")]),
            (FIRST_PUBLIC_ORDER + 100, vec![section("Quick picks")]),
        ];

        let titles: Vec<String> = public_sections(&parts).into_iter().map(|section| section.title).collect();

        assert_eq!(titles, ["Explore", "Quick picks"]);
    }

    #[test]
    fn full_list_replaces_only_its_own_section_and_failure_keeps_items() {
        let song = |title: &str| Item {
            title: title.into(),
            ..Item::default()
        };
        let target = Target {
            browse_id: "VLOLAK".into(),
            params: String::new(),
        };
        let section = |title: &str| Section {
            title: title.into(),
            layout: Layout::Tracks,
            items: vec![song("shown")],
            all: Some(target.clone()),
            brief: None,
        };
        let mut page = Page {
            sections: vec![section("Songs"), section("Albums")],
            ..Page::default()
        };
        let moved = Target {
            browse_id: "MPAD".into(),
            params: "x".into(),
        };
        settle_section(&mut page, 1, &moved, vec![song("a")]);
        assert_eq!(page.sections[1].items.len(), 1);
        assert!(page.sections[1].all.is_some());
        settle_section(&mut page, 1, &target, vec![song("a"), song("b")]);
        assert_eq!(page.sections[1].items.len(), 2);
        assert_eq!(page.sections[1].brief, Some(1));
        assert!(page.sections[1].all.is_none());
        assert_eq!(page.sections[0].items.len(), 1);
        assert!(page.sections[0].all.is_some());
        settle_section(&mut page, 0, &target, Vec::new());
        assert_eq!(page.sections[0].items.len(), 1);
        assert_eq!(page.sections[0].brief, None);
        assert!(page.sections[0].all.is_none());
    }

    #[test]
    fn old_saves_show_every_overlay_part() {
        let saved: Saved = serde_json::from_str(r#"{"volume":0.5,"overlay":true}"#).unwrap();
        assert!(saved.overlay_controls && saved.overlay_next_up);
        let saved: Saved = serde_json::from_str(r#"{"overlay_controls":false}"#).unwrap();
        assert!(!saved.overlay_controls && saved.overlay_next_up);
    }

    #[test]
    fn old_saves_get_default_sidebar_layout() {
        let saved: Saved = serde_json::from_str(r#"{"volume":0.5}"#).unwrap();
        assert_eq!(saved.sidebar.mode, SidebarMode::Pinned);
        assert!(saved.sidebar.show_liked && saved.sidebar.show_recent);
        assert!(!saved.sidebar.collapsed && !saved.sidebar.compact);
    }

    #[test]
    fn a_save_from_before_the_sidebar_work_migrates_to_the_view_the_user_had() {
        let mut saved: Saved = serde_json::from_str(r#"{"volume":0.5,"account":{"name":"A","photo":"","page":""}}"#).unwrap();
        saved.sidebar.migrate(&saved.pinned, true);
        assert_eq!(saved.sidebar.mode, SidebarMode::All);
        assert!(saved.sidebar.migrated);
        let reloaded: Saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(reloaded.sidebar.mode, SidebarMode::All);
        assert!(reloaded.sidebar.migrated);
    }

    #[test]
    fn an_unknown_sidebar_value_does_not_reset_the_rest_of_the_save() {
        let saved: Saved = serde_json::from_str(r#"{"volume":0.5,"overlay":true,"sidebar":{"mode":"Sideways","compact":true}}"#).unwrap();
        assert_eq!(saved.volume, 0.5);
        assert!(saved.overlay);
        assert_eq!(saved.sidebar.mode, SidebarMode::Pinned);
        assert!(saved.sidebar.compact);
    }

    #[test]
    fn an_old_save_opens_the_now_playing_panel_at_its_default_width() {
        let saved: Saved = serde_json::from_str(r#"{"volume":0.5}"#).unwrap();
        assert!(saved.queue_open);
        assert_eq!(saved.queue_width, QUEUE_WIDTH_DEFAULT);
    }

    #[test]
    fn the_now_playing_panel_state_round_trips_and_its_width_stays_in_bounds() {
        let saved = Saved {
            queue_open: false,
            queue_width: 400.0,
            ..Saved::default()
        };
        let back: Saved = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert!(!back.queue_open);
        assert_eq!(back.queue_width, 400.0);
        assert_eq!(usable_queue_width(f32::NAN), QUEUE_WIDTH_DEFAULT);
        assert_eq!(usable_queue_width(10.0), QUEUE_WIDTH_MIN);
        assert_eq!(usable_queue_width(9000.0), QUEUE_WIDTH_MAX);
    }

    #[test]
    fn updates_are_looked_for_on_return_and_now_and_then() {
        let minutes = |count: u64| Duration::from_secs(count * 60);
        assert!(check_due(minutes(3), true, false) && !check_due(minutes(2), true, false));
        assert!(check_due(minutes(45), false, false) && !check_due(minutes(30), false, false));
        assert!(!check_due(minutes(10), true, true) && check_due(minutes(180), false, true));
    }

    #[test]
    fn the_overlay_only_opens_when_enabled() {
        assert!(!overlay_after_toggle(false, false));
        assert!(overlay_after_toggle(true, false));
        assert!(!overlay_after_toggle(true, true));
        assert!(!overlay_after_toggle(false, true));
    }

    #[test]
    fn broken_opacity_falls_back_into_range() {
        assert_eq!(usable_opacity(f32::NAN), OVERLAY_OPACITY_DEFAULT);
        assert_eq!(usable_opacity(-4.0), OVERLAY_OPACITY_MIN);
        assert_eq!(usable_opacity(7.0), 1.0);
        assert_eq!(usable_opacity(f32::INFINITY), 1.0);
        assert_eq!(usable_opacity(0.5), 0.5);
    }

    #[test]
    fn reads_release_notes_as_plain_lines() {
        let notes = release_notes("# 0.7.2\n\n- Faster search\n* Lyrics stay in sync\n   \n");
        assert_eq!(notes, ["Faster search", "Lyrics stay in sync"]);
    }

    #[derive(Default)]
    struct MemoryStorage(HashMap<String, String>);

    impl eframe::Storage for MemoryStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn flush(&mut self) {}
    }

    fn stored(ron: &str) -> MemoryStorage {
        let mut storage = MemoryStorage::default();
        eframe::Storage::set_string(&mut storage, eframe::APP_KEY, ron.to_owned());
        storage
    }

    #[test]
    fn the_equalizer_the_accent_and_the_mini_player_survive_a_restart() {
        let mut saved = Saved::default();
        let mut tune = Tune::default();
        tune.set(3, -4.5);
        saved.equalizer.keep("Headphones (USB)", tune.clone());
        saved.accent = Accent {
            from: AccentFrom::Own,
            hue: 0.6,
            strength: 0.3,
        };
        saved.mini_spot = Some([-1200, 40]);
        let mut storage = MemoryStorage(HashMap::new());
        eframe::set_value(&mut storage, eframe::APP_KEY, &saved);
        let back: Saved = eframe::get_value(&storage, eframe::APP_KEY).unwrap();
        assert_eq!(back.equalizer.tune("Headphones (USB)"), tune);
        assert_eq!((back.accent, back.mini_spot), (saved.accent, saved.mini_spot));
    }

    #[test]
    fn a_save_from_a_newer_build_with_extra_fields_still_loads() {
        let storage = stored("(volume: 0.25, shuffle: true, a_setting_from_the_future: 7, beta_updates: true)");
        let saved: Saved = eframe::get_value(&storage, eframe::APP_KEY).unwrap();
        assert_eq!((saved.volume, saved.shuffle, saved.beta_updates), (0.25, true, true));
    }

    #[test]
    fn a_save_with_the_hotspot_saver_on_opens_with_the_data_saver_on() {
        let storage = stored("(volume: 0.25, plugins: (hotspot_saver: true, crossfade: true, abyss: false))");
        let saved: Saved = eframe::get_value(&storage, eframe::APP_KEY).unwrap();
        assert_eq!(saved.plugins.saving(), crate::plugins::Saving::On);
        assert!(saved.plugins.crossfade && !saved.plugins.extreme_saver);
    }

    fn drain(app: &mut App) {
        let playback = app.playback.clone();
        app.drain(&mut playback.lock().unwrap());
    }

    fn told(app: &App) -> String {
        app.notice.as_ref().map(|notice| notice.text.clone()).unwrap_or_default()
    }

    #[test]
    fn moonlight_builds_come_only_to_those_who_ask_and_turning_them_off_goes_back() {
        let mut app = App::offline(Saved::default(), None);
        let build = || Found::Newer("9.0.0-moonlight.3".to_owned());
        app.sender.send(Event::Release(build(), false)).unwrap();
        drain(&mut app);
        assert!(app.update.is_none() && !app.updating);

        app.saved.moonlight = true;
        app.sender.send(Event::Release(Found::Nothing, true)).unwrap();
        drain(&mut app);
        assert!(told(&app).starts_with("You already have the newest build"));

        app.staged = Some(("9.0.0-moonlight.3".to_owned(), PathBuf::new()));
        assert!(app.on_moonlight());
        app.saved.moonlight = false;
        app.updating = true;
        app.sender.send(Event::Updated(Err("no connection".to_owned()))).unwrap();
        drain(&mut app);
        assert!(app.saved.moonlight && !app.updating);
        assert!(told(&app).contains("no connection"));
    }

    #[test]
    fn a_save_from_before_beta_updates_loads_with_them_off() {
        let storage = stored("(volume: 0.25)");
        let saved: Saved = eframe::get_value(&storage, eframe::APP_KEY).unwrap();
        assert!(!saved.beta_updates && !saved.moonlight);
    }

    #[test]
    fn the_library_is_written_again_only_after_it_changed_or_on_the_way_out() {
        let mut app = App::offline(Saved::default(), None);
        let mut storage = MemoryStorage(HashMap::new());
        let mut writes = |app: &mut App, closing: bool| {
            storage.0.clear();
            app.save_library(&mut storage, closing);
            !storage.0.is_empty()
        };
        assert!(writes(&mut app, false));
        app.saved.position_ms = 30_000;
        assert!(!writes(&mut app, false));
        app.saved.liked.push(named("new"));
        assert!(writes(&mut app, false));
        assert!(!writes(&mut app, false));
        assert!(writes(&mut app, true));
    }

    #[test]
    fn a_long_list_looks_the_same_with_and_without_its_hidden_rows() {
        let pictures = |every_row: bool| {
            ui::EVERY_ROW.set(every_row);
            let song = |at: usize| Item {
                subtitle: format!("Artist {}", at % 7),
                ..named(&format!("Song {at}"))
            };
            let saved = Saved {
                liked: (0..300).map(song).collect(),
                style: 1,
                plugins: Plugins {
                    motion: false,
                    ..Plugins::default()
                },
                ..Saved::default()
            };
            let mut app = App::offline(saved, None);
            app.go(Route::Liked);
            let ctx = egui::Context::default();
            ui::install(&ctx);
            let mut pictures = Vec::new();
            for frame in 0..150 {
                let turned = match frame {
                    10..60 => -97.0,
                    60..90 => -900.0,
                    100..120 => 333.0,
                    _ => 0.0,
                };
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1180.0, 760.0))),
                    time: Some(f64::from(frame) * 0.02),
                    events: vec![
                        egui::Event::PointerMoved(egui::pos2(600.0, 400.0)),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0.0, turned),
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..egui::RawInput::default()
                };
                let drawn = ctx.run(input, |ctx| drop(ui::draw(&mut app, ctx)));
                let mut corners = Vec::new();
                for shape in ctx.tessellate(drawn.shapes, 1.5) {
                    if let egui::epaint::Primitive::Mesh(mesh) = shape.primitive {
                        corners.extend(mesh.indices.iter().map(|index| {
                            let corner = mesh.vertices[*index as usize];
                            (corner.pos.x.to_bits(), corner.pos.y.to_bits(), corner.color)
                        }));
                    }
                }
                pictures.push(corners);
            }
            pictures
        };
        let (whole, trimmed) = (pictures(true), pictures(false));
        let moved = whole.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert!(moved > 60, "the list only moved {moved} times");
        for (frame, (whole, trimmed)) in whole.iter().zip(&trimmed).enumerate() {
            assert!(whole == trimmed, "frame {frame} differs");
        }
    }

    #[test]
    #[ignore = "a speed measurement, run it in release"]
    fn saving_a_large_library_does_not_hold_up_the_window() {
        let song = |at: usize| Item {
            title: format!("A song with a usual title {at}"),
            subtitle: "Some Artist • Some Album".to_owned(),
            thumb: format!("https://lh3.googleusercontent.com/{at}=w120-h120-l90-rj"),
            video_id: format!("video{at}"),
            ..Item::default()
        };
        let saved = Saved {
            liked: (0..3_000).map(song).collect(),
            queue: (0..500).map(song).collect(),
            ..Saved::default()
        };
        let started = Instant::now();
        let mut storage = MemoryStorage(HashMap::new());
        eframe::set_value(&mut storage, eframe::APP_KEY, &saved);
        println!("saving took {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    }

    #[test]
    fn an_unreadable_save_is_reported_as_unreadable_instead_of_empty() {
        let storage = stored("(volume: not_a_number");
        assert!(eframe::get_value::<Saved>(&storage, eframe::APP_KEY).is_none());
        assert!(eframe::Storage::get_string(&storage, eframe::APP_KEY).is_some());
    }
}
