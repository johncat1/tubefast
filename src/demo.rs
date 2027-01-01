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

fn cover(index: usize) -> Vec<u8> {
    let chance = |salt: usize| ((((index + 1) * 7919 + salt * 104_729) % 1009) as f32) / 1009.0;
    let hue = |turn: f32| {
        let wave = |offset: f32| 0.5 + 0.5 * ((turn + offset) * std::f32::consts::TAU).cos();
        [wave(0.0), wave(0.33), wave(0.67)]
    };
    let (sky, sea, sun) = (hue(chance(1)), hue(chance(1) + 0.12 + 0.2 * chance(2)), hue(chance(1) + 0.45));
    let (across, up, size) = (0.25 + 0.5 * chance(3), 0.25 + 0.35 * chance(4), 0.1 + 0.16 * chance(5));
    let level = 0.5 + 0.25 * chance(6);
    let picture = image::RgbImage::from_fn(544, 544, |x, y| {
        let (x, y) = (x as f32 / 544.0, y as f32 / 544.0);
        let ridge = level + 0.05 * ((x * (4.0 + 5.0 * chance(7)) + index as f32).sin() + 0.5 * (x * 17.0).sin());
        let away = ((x - across).powi(2) + (y - up).powi(2)).sqrt();
        let (ink, light) = if y > ridge {
            (sea, 0.24 + 0.3 * (1.0 - y))
        } else if away < size {
            (sun, 0.95)
        } else {
            (sky, 0.38 + 0.4 * y + 0.2 * (1.0 - away).max(0.0))
        };
        image::Rgb(ink.map(|side| ((0.25 + 0.75 * side) * light * 255.0).clamp(0.0, 255.0) as u8))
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
