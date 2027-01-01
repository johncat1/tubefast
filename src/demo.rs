use crate::app::{Action, App, Route};
use crate::ytm::{Item, Layout, Lyrics, Page, Section};
use std::time::Duration;

const SONGS: [(&str, &str, &str, &str); 22] = [
    ("Harbour Lights", "Mira Vale", "Small Hours", "3:34"),
    ("Slow Tide", "Paper Lanterns", "Undertow", "4:02"),
    ("Moth Season", "Oren Falk", "Porch Light", "2:58"),
    ("Glass Weather", "Junebug Theory", "Glass Weather", "3:21"),
    ("Night Ferry", "The Low Rooms", "Last Crossing", "5:10"),
    ("Copper Rain", "Ada Quill", "Kettle", "3:47"),
    ("Every Quiet Mile", "North Of Here", "Long Way Round", "4:26"),
    ("Salt & Static", "Kestrel", "Coastal Radio", "3:05"),
    ("Window Seat", "Mira Vale", "Small Hours", "3:39"),
    ("Half a Moon", "Hollow Pines", "Timberline", "4:11"),
    ("Undertow", "Paper Lanterns", "Undertow", "3:52"),
    ("Soft Machines", "Vantage Point", "Soft Machines", "2:44"),
    ("Lamplighter", "Ada Quill", "Kettle", "3:18"),
    ("Blue Hour", "Junebug Theory", "Glass Weather", "4:33"),
    ("Kitchen Radio", "The Low Rooms", "Last Crossing", "2:51"),
    ("Paper Boats", "Hollow Pines", "Timberline", "3:29"),
    ("Cedar Street", "North Of Here", "Long Way Round", "4:07"),
    ("Warm Static", "Kestrel", "Coastal Radio", "3:56"),
    ("夜の港 - 灯りの歌", "波音リサ", "夜の港", "3:12"),
    ("𝓛𝓸𝓿𝓮 𝓶𝓮 𝓼𝓵𝓸𝔀𝓵𝔂 ♡ (slowed)", "ℌ𝔬𝔩𝔩𝔬𝔴", "Ｌｏｗ　Ｔｉｄｅ", "2:39"),
    ("밤의 창문", "하늘 정원", "비 오는 날", "3:44"),
    ("ليل هادئ | Тихая ночь", "Утка", "Тихая ночь", "4:20"),
];

const WORDS: [&str; 14] = [
    "The harbour lights are low tonight",
    "And every window keeps its own small fire",
    "You said you'd call from the other side",
    "I kept the kettle on the wire",
    "Oh, the boats come in, the boats go out",
    "And none of them are ours",
    "I learned your name from the radio",
    "And lost it in the hours",
    "So leave the porch light burning",
    "Leave it burning till the morning comes around",
    "The harbour lights are low tonight",
    "But low enough to find you",
    "Low enough to find you",
    "The tide will do the rest",
];

const COVER: u32 = 544;
const PHOTOS: [&[u8]; 3] = [
    include_bytes!("../assets/scenes/afterglow.jpg"),
    include_bytes!("../assets/scenes/harbour.jpg"),
    include_bytes!("../assets/scenes/rain.jpg"),
];
const INKS: [[[f32; 3]; 3]; 8] = [
    [[24.0, 30.0, 54.0], [176.0, 84.0, 78.0], [255.0, 214.0, 160.0]],
    [[10.0, 32.0, 44.0], [48.0, 124.0, 132.0], [226.0, 236.0, 214.0]],
    [[38.0, 20.0, 46.0], [150.0, 70.0, 118.0], [255.0, 196.0, 188.0]],
    [[16.0, 22.0, 30.0], [92.0, 104.0, 122.0], [238.0, 234.0, 226.0]],
    [[44.0, 24.0, 18.0], [198.0, 112.0, 52.0], [255.0, 226.0, 170.0]],
    [[14.0, 20.0, 60.0], [74.0, 92.0, 186.0], [214.0, 222.0, 255.0]],
    [[20.0, 34.0, 26.0], [98.0, 130.0, 84.0], [240.0, 236.0, 196.0]],
    [[52.0, 14.0, 24.0], [190.0, 54.0, 56.0], [255.0, 206.0, 178.0]],
];

fn marked(mark: usize, x: f32, y: f32) -> f32 {
    let away = ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt();
    let edge = |inside: f32| (inside * COVER as f32).clamp(0.0, 1.0);
    match mark {
        0 => edge(0.27 - away),
        1 => edge(0.006 - (away - 0.3).abs()),
        2 => edge(0.3 - away) * edge(0.012 - ((y * 18.0).fract() - 0.5).abs() / 18.0),
        3 => edge(0.2 - (x - 0.5).abs()) * edge(0.31 - (y - 0.5).abs()),
        _ => 0.0,
    }
}

fn cover(index: usize) -> Vec<u8> {
    let chance = |salt: usize| ((((index + 1) * 7919 + salt * 104_729) % 1009) as f32) / 1009.0;
    let photo = image::load_from_memory(PHOTOS[index % PHOTOS.len()]).unwrap_or_default();
    let side = 360 + (560.0 * chance(2)) as u32;
    let (across, down) = (
        photo.width().saturating_sub(side) as f32,
        photo.height().saturating_sub(side) as f32,
    );
    let photo = photo
        .crop_imm((across * chance(3)) as u32, (down * (0.1 + 0.8 * chance(4))) as u32, side, side)
        .resize_exact(COVER, COVER, image::imageops::FilterType::Triangle)
        .into_luma8();
    let (darkest, lightest) = photo
        .iter()
        .fold((255, 0), |(low, high), shade| (low.min(*shade), high.max(*shade)));
    let (low, reach) = (f32::from(darkest), f32::from(lightest.saturating_sub(darkest)).max(1.0));
    let inks = INKS[(index * 5 + index / 8) % INKS.len()];
    let mark = index * 3 % 7;
    let picture = image::RgbImage::from_fn(COVER, COVER, |x, y| {
        let shade = ((f32::from(photo.get_pixel(x, y).0[0]) - low) / reach).powf(0.7);
        let lifted = marked(mark, x as f32 / COVER as f32, y as f32 / COVER as f32);
        let shade = shade + (0.86 - 0.4 * shade - shade) * lifted;
        let (from, to, along) = if shade < 0.5 {
            (inks[0], inks[1], shade * 2.0)
        } else {
            (inks[1], inks[2], shade * 2.0 - 1.0)
        };
        image::Rgb([0, 1, 2].map(|part| (from[part] + (to[part] - from[part]) * along) as u8))
    });
    let mut bytes = Vec::new();
    let _ = image::DynamicImage::ImageRgb8(picture).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png);
    bytes
}

fn song(index: usize) -> Item {
    let (title, artist, album, duration) = SONGS[index % SONGS.len()];
    Item {
        title: title.to_owned(),
        subtitle: artist.to_owned(),
        extra: album.to_owned(),
        duration: duration.to_owned(),
        thumb: format!("https://demo.invalid/cover{}=w120-h120", index % SONGS.len()),
        video_id: format!("demo{index:07}"),
        artist_id: format!("UC{artist}"),
        album_id: format!("MPREb_{album}"),
        ..Item::default()
    }
}

fn album(index: usize) -> Item {
    let (_, artist, album, _) = SONGS[index % SONGS.len()];
    Item {
        title: album.to_owned(),
        subtitle: format!("Album • {artist}"),
        thumb: song(index).thumb,
        browse_id: format!("MPREb_demo{index}"),
        ..Item::default()
    }
}

fn part(title: &str, layout: Layout, items: Vec<Item>) -> Section {
    Section {
        title: title.to_owned(),
        layout,
        items,
        all: None,
        brief: None,
    }
}

pub fn window() -> Option<[u32; 2]> {
    let size = std::env::var("NIGHTBOAT_SIZE").ok()?;
    let (width, height) = size.split_once('x')?;
    Some([width.parse().ok()?, height.parse().ok()?])
}

pub fn scale() -> Option<f32> {
    std::env::var("NIGHTBOAT_SCALE").ok()?.parse().ok()
}

pub fn furnish(app: &mut App) {
    for index in 0..SONGS.len() {
        let bytes = cover(index);
        for side in [64, 128, 256, 512, 720] {
            app.store_demo_cover(&crate::ytm::sized(&song(index).thumb, side), &bytes);
        }
    }
    let songs = |from: usize, count: usize| (from..from + count).map(song).collect::<Vec<_>>();
    let home = Page {
        sections: vec![
            part("Listen again", Layout::Compact, songs(0, 9)),
            part("More like Night Ferry", Layout::Compact, songs(14, 15)),
            part("Made for tonight", Layout::Cards, (3..15).map(album).collect()),
            part("More like 夜の港 - 灯りの歌", Layout::Compact, songs(4, 15)),
            part("New this week", Layout::Cards, songs(6, 12)),
        ],
        ..Page::default()
    };
    let list = Page {
        header: Some(Item {
            title: "Rainy window, warm lamp".to_owned(),
            subtitle: "Playlist • 210 songs".to_owned(),
            extra: "Mira Vale".to_owned(),
            thumb: song(4).thumb,
            browse_id: "VLdemo".to_owned(),
            ..Item::default()
        }),
        sections: vec![part("", Layout::Tracks, songs(0, 210))],
        ..Page::default()
    };
    let mut found = songs(3, 14);
    found[0].subtitle = "Song • Junebug Theory • 3:21".to_owned();
    let results = Page {
        sections: vec![
            part("Top result", Layout::Top, found),
            part("Albums", Layout::Cards, (2..10).map(album).collect()),
        ],
        ..Page::default()
    };
    app.saved.liked = songs(5, 42);
    app.saved.recent = songs(1, 30);
    app.saved.pinned = (0..9).map(album).collect();
    app.saved.queue_open = true;
    app.saved.plugins.visualizer = true;
    let lines = WORDS
        .iter()
        .enumerate()
        .map(|(at, line)| (8_000 + at as u64 * 9_000, (*line).to_owned()))
        .collect();
    app.act_now(Action::Play(songs(0, 40), 3));
    app.act_now(Action::Style(
        std::env::var("NIGHTBOAT_STYLE")
            .ok()
            .and_then(|style| style.parse().ok())
            .unwrap_or(0),
    ));
    let pages = vec![
        (Route::Browse("VLdemo".to_owned()), list),
        (Route::Search("glass".to_owned()), results),
    ];
    app.load_demo(home, song(3).video_id, Lyrics::new(lines, true, "Demo".to_owned()), pages);
    let (folder, pinned) = ("Late".to_owned(), app.saved.pinned.clone());
    app.act_now(Action::SaveFolder {
        id: None,
        name: folder,
        color: 4,
    });
    for (at, item) in pinned.into_iter().enumerate() {
        match app.saved.sidebar.folders.first().map(|folder| folder.id.clone()) {
            Some(id) if at < 2 => app.act_now(Action::AddToFolder(id, item)),
            _ => app.act_now(Action::ToggleSidebarPin(item)),
        }
    }
    for (at, times) in [(3, 31), (4, 24), (0, 19), (8, 12), (11, 9), (6, 7), (1, 4)] {
        app.diary.play_for_tests(&song(at), times);
    }
    let (status, effects) = (app.player.clone(), app.effects.clone());
    let _ = std::thread::Builder::new().name("demo".into()).spawn(move || {
        for tenth in 0..u64::MAX {
            status.pretend((61_000 + tenth * 100) % 201_000, 201_000);
            effects.pretend(tenth as f32 / 10.0);
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    match std::env::var("NIGHTBOAT_PAGE").unwrap_or_default().as_str() {
        "list" => app.act_now(Action::Go(Route::Browse("VLdemo".to_owned()))),
        "search" => {
            app.query = "glass".to_owned();
            app.act_now(Action::Go(Route::Search("glass".to_owned())));
        }
        "library" => app.act_now(Action::Go(Route::Library)),
        "liked" => app.act_now(Action::Go(Route::Liked)),
        "settings" => app.act_now(Action::Go(Route::Settings)),
        "plugins" => app.act_now(Action::Go(Route::Plugins)),
        "stats" => app.act_now(Action::Go(Route::Stats)),
        "now" => {
            app.saved.lyrics_open = false;
            app.expanded = true;
        }
        "lyrics" => {
            app.saved.lyrics_open = true;
            app.expanded = true;
        }
        _ => {}
    }
    app.notice = None;
}
