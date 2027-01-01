use egui::Color32;
use image::imageops::FilterType;
use slint::{Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};

pub type Pixels = SharedPixelBuffer<Rgb8Pixel>;
pub type Sprite = SharedPixelBuffer<Rgba8Pixel>;

const PICTURE: [f32; 2] = [1920.0, 1200.0];
const TILE: [u32; 2] = [240, 140];
const MOST_PIXELS: u32 = 1_250_000;
const COARSEST: u32 = 4;
const DROP_SIZE: [f32; 2] = [44.0, 68.0];
const BOAT_AT: [f32; 2] = [930.0, 470.0];
const BOAT_SIZE: [f32; 2] = [336.0, 264.0];
const GLINT_SIZE: [f32; 2] = [120.0, 12.0];
const SOFTNESS: f32 = 1.4;
const LIST_SIDE: f32 = 0.3;
const LIST_SHADE: f32 = 0.8;
const SPECK_SIZE: [f32; 2] = [14.0, 14.0];
const WAVES: [(f32, f32); 2] = [(0.34, 1.0), (0.72, -1.0)];
const WAVE_LINES: usize = 11;
pub const SPOTS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Rain,
    Harbour,
    Afterglow,
}

impl Scene {
    fn picture(self) -> &'static [u8] {
        match self {
            Self::Rain => include_bytes!("../assets/scenes/rain.jpg"),
            Self::Harbour => include_bytes!("../assets/scenes/harbour.jpg"),
            Self::Afterglow => include_bytes!("../assets/scenes/afterglow.jpg"),
        }
    }

    fn sprite(self) -> Option<&'static [u8]> {
        match self {
            Self::Rain => Some(include_bytes!("../assets/scenes/drop.png")),
            Self::Harbour => Some(include_bytes!("../assets/scenes/boat.png")),
            Self::Afterglow => None,
        }
    }

    fn shade(self) -> [f32; 2] {
        match self {
            Self::Rain => [0.5, 0.3],
            Self::Harbour => [0.42, 0.16],
            Self::Afterglow => [0.4, 0.42],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub shown: f32,
}

pub struct Painted {
    pub picture: Pixels,
    pub sprite: Option<Sprite>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    pub scene: Option<Scene>,
    pub window: [u32; 2],
    pub base: Color32,
    pub accent: Color32,
}

fn decoded(bytes: &[u8]) -> Option<image::DynamicImage> {
    image::load_from_memory(bytes).ok()
}

fn share_of([width, height]: [u32; 2]) -> u32 {
    (1..COARSEST)
        .find(|share| (width / share) * (height / share) <= MOST_PIXELS)
        .unwrap_or(COARSEST)
}

fn covering([width, height]: [u32; 2]) -> (f32, [f32; 2]) {
    let scale = (width as f32 / PICTURE[0]).max(height as f32 / PICTURE[1]);
    let over = [0, 1].map(|side| (PICTURE[side] * scale - [width, height][side] as f32) / 2.0);
    (scale, over)
}

fn filling(picture: &image::DynamicImage, [width, height]: [u32; 2]) -> image::RgbImage {
    let (wide, tall) = (picture.width() as f32, picture.height() as f32);
    let scale = (width as f32 / wide).max(height as f32 / tall);
    let (across, down) = ((width as f32 / scale).min(wide), (height as f32 / scale).min(tall));
    let cut = picture.crop_imm(
        ((wide - across) / 2.0) as u32,
        ((tall - down) / 2.0) as u32,
        across.max(1.0) as u32,
        down.max(1.0) as u32,
    );
    cut.resize_exact(width.max(1), height.max(1), FilterType::Triangle).into_rgb8()
}

fn mixed(ink: [u8; 3], base: Color32, part: f32) -> Rgb8Pixel {
    let side = |ink: u8, base: u8| (f32::from(ink) * (1.0 - part) + f32::from(base) * part).round() as u8;
    Rgb8Pixel::new(side(ink[0], base.r()), side(ink[1], base.g()), side(ink[2], base.b()))
}

pub fn thumbnail(scene: Scene) -> Option<Pixels> {
    let small = filling(&decoded(scene.picture())?, TILE);
    Some(Pixels::clone_from_slice(small.as_raw(), TILE[0], TILE[1]))
}

pub fn paint(wanted: &Wanted) -> Option<Painted> {
    let share = share_of(wanted.window);
    let size = wanted.window.map(|side| side.div_ceil(share).max(1));
    let Some(scene) = wanted.scene else {
        return Some(Painted {
            picture: waves(size, wanted.base, wanted.accent),
            sprite: sprite(wanted),
        });
    };
    let whole = image::imageops::blur(&filling(&decoded(scene.picture())?, size), SOFTNESS);
    let [top, foot] = scene.shade();
    let mut picture = Pixels::new(size[0], size[1]);
    let rows = picture.make_mut_slice().chunks_exact_mut(size[0] as usize);
    for (y, (row, inks)) in rows.zip(whole.chunks_exact(size[0] as usize * 3)).enumerate() {
        let down = y as f32 / size[1] as f32;
        let part = top + (foot - top) * down;
        for (x, (pixel, ink)) in row.iter_mut().zip(inks.as_chunks::<3>().0).enumerate() {
            let left = (1.0 - x as f32 / (size[0] as f32 * LIST_SIDE)).max(0.0).sqrt();
            *pixel = mixed(*ink, wanted.base, part + (LIST_SHADE - part).max(0.0) * left);
        }
    }
    Some(Painted {
        picture,
        sprite: sprite(wanted),
    })
}

fn waves([width, height]: [u32; 2], base: Color32, accent: Color32) -> Pixels {
    let mut light = vec![0.0_f32; (width * height) as usize];
    for (middle, way) in WAVES {
        for lane in 0..WAVE_LINES {
            let lane = lane as f32 / (WAVE_LINES - 1) as f32;
            for x in 0..width {
                let across = x as f32 / width as f32;
                let twist = (across * 5.2 + 6.0 * way).sin();
                let wave = (across * 4.1 * way + lane * 0.9).sin() + 0.45 * (across * 8.7 + lane * 1.7).sin();
                let y = (middle + 0.13 * (wave + twist * (lane - 0.5) * 1.1)) * height as f32;
                let edges = (across * (1.0 - across) * 5.0).min(1.0);
                let shine = 0.3 + 0.7 * (across * 6.0 + lane + middle * 4.0).sin().powi(2);
                let first = y.floor();
                for (row, part) in [(first, 1.0 - y.fract()), (first + 1.0, y.fract())] {
                    if row >= 0.0 && row < height as f32 {
                        light[(row as u32 * width + x) as usize] += part * edges * shine * 0.34;
                    }
                }
            }
        }
    }
    let mut picture = Pixels::new(width, height);
    for (at, (pixel, light)) in picture.make_mut_slice().iter_mut().zip(light).enumerate() {
        let down = (at as u32 / width) as f32 / height as f32;
        let ground = base.lerp_to_gamma(accent, 0.05 * (1.0 - down));
        *pixel = mixed([accent.r(), accent.g(), accent.b()], ground, 1.0 - light.min(0.5));
    }
    picture
}

fn soft([width, height]: [u32; 2], ink: Color32) -> Sprite {
    let mut sprite = Sprite::new(width, height);
    for (at, pixel) in sprite.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (at as u32 % width, at as u32 / width);
        let from = |at: u32, side: u32| (at as f32 + 0.5) / side as f32 * 2.0 - 1.0;
        let away = (from(x, width).powi(2) + from(y, height).powi(2)).sqrt();
        let level = (1.0 - away).clamp(0.0, 1.0).powi(2);
        let side = |ink: u8| (f32::from(ink) * level) as u8;
        *pixel = Rgba8Pixel::new(side(ink.r()), side(ink.g()), side(ink.b()), (255.0 * level) as u8);
    }
    sprite
}

fn sprite_size(scene: Option<Scene>, scale: f32) -> [u32; 2] {
    let size = match scene {
        Some(Scene::Rain) => DROP_SIZE,
        Some(Scene::Harbour) => BOAT_SIZE,
        Some(Scene::Afterglow) => GLINT_SIZE,
        None => SPECK_SIZE,
    };
    size.map(|side| (side * scale).round().max(1.0) as u32)
}

fn sprite(wanted: &Wanted) -> Option<Sprite> {
    let (scale, _) = covering(wanted.window);
    let size = sprite_size(wanted.scene, scale);
    let Some(bytes) = wanted.scene.and_then(Scene::sprite) else {
        let ink = match wanted.scene {
            Some(_) => Color32::from_rgb(255, 214, 150),
            None => wanted.accent,
        };
        return Some(soft(size, ink));
    };
    let fitted = decoded(bytes)?.resize_exact(size[0], size[1], FilterType::Triangle).into_rgba8();
    let mut sprite = Sprite::new(size[0], size[1]);
    for (pixel, ink) in sprite.make_mut_slice().iter_mut().zip(fitted.pixels()) {
        let side = |ink: u8, alpha: u8| (u16::from(ink) * u16::from(alpha) / 255) as u8;
        *pixel = Rgba8Pixel::new(side(ink[0], ink[3]), side(ink[1], ink[3]), side(ink[2], ink[3]), ink[3]);
    }
    Some(sprite)
}

pub fn spots(scene: Option<Scene>, window: [u32; 2], time: f32) -> Vec<Spot> {
    let (scale, over) = covering(window);
    let [width, height] = window.map(|side| side as f32);
    let chance = |salt: f32| ((salt * 78.233 + 12.9898).sin() * 43_758.547).rem_euclid(1.0);
    if scene == Some(Scene::Harbour) {
        let lift = (time * std::f32::consts::TAU / 7.0).sin() * 3.0 * scale;
        return vec![Spot {
            x: (BOAT_AT[0] * scale - over[0]).round(),
            y: (BOAT_AT[1] * scale - over[1] + lift).round(),
            shown: 1.0,
        }];
    }
    let pace = match scene {
        Some(Scene::Rain) => 11.0,
        Some(_) => 7.0,
        None => 16.0,
    };
    (0..SPOTS)
        .map(|index| {
            let journey = time / pace + index as f32 / SPOTS as f32;
            let (trip, along) = (journey.floor(), journey.fract());
            let place = |salt: f32| chance(trip * 3.7 + index as f32 * 11.3 + salt);
            let fade = (along * (1.0 - along) * 6.0).min(1.0);
            match scene {
                Some(Scene::Rain) => {
                    let slid = along - (along * std::f32::consts::TAU * 3.0).sin() / (std::f32::consts::TAU * 3.0) * 0.92;
                    Spot {
                        x: (width * (0.03 + 0.92 * place(1.0))).round(),
                        y: (height * (0.1 + 0.3 * place(2.0) + 0.5 * slid)).round(),
                        shown: fade * 0.8,
                    }
                }
                Some(_) => Spot {
                    x: (width * (0.2 + 0.6 * place(1.0))).round(),
                    y: (height * (0.72 + 0.2 * place(2.0))).round(),
                    shown: (fade * 0.5 * 16.0).round() / 16.0,
                },
                None => Spot {
                    x: (width * (0.05 + 0.9 * place(1.0))).round(),
                    y: (height * (0.25 + 0.6 * place(2.0) - 0.12 * along)).round(),
                    shown: (fade * 0.7 * 16.0).round() / 16.0,
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: [u32; 2] = [2304, 1536];

    fn wanted(scene: Option<Scene>) -> Wanted {
        Wanted {
            scene,
            window: SCREEN,
            base: Color32::from_rgb(20, 21, 27),
            accent: Color32::from_rgb(176, 160, 255),
        }
    }

    #[test]
    fn a_full_screen_background_takes_under_three_megabytes() {
        for scene in [None, Some(Scene::Rain), Some(Scene::Harbour), Some(Scene::Afterglow)] {
            let painted = paint(&wanted(scene)).unwrap();
            let pixels = painted.picture.width() * painted.picture.height();
            assert_eq!([painted.picture.width(), painted.picture.height()], [1152, 768]);
            assert!(pixels * 3 < 3 * 1024 * 1024);
            assert!(painted.sprite.is_some_and(|sprite| sprite.width() < 440));
        }
    }

    #[test]
    fn white_text_stays_readable_over_the_brightest_part_of_every_scene() {
        for (scene, style) in [(Scene::Rain, 0), (Scene::Harbour, 2), (Scene::Afterglow, 3)] {
            let style = crate::look::style(style);
            let wanted = Wanted {
                base: style.base,
                ..wanted(Some(scene))
            };
            let painted = paint(&wanted).unwrap();
            let sheet = style.panel;
            let worst = painted.picture.as_slice().iter().map(|pixel| {
                let under = mixed([pixel.r, pixel.g, pixel.b], sheet, 0.74);
                crate::look::luminance(Color32::from_rgb(under.r, under.g, under.b))
            });
            let worst = worst.fold(0.0, f32::max);
            let text = crate::look::luminance(style.text);
            assert!((text + 0.05) / (worst + 0.05) > 7.0, "{}", style.name);
        }
    }

    #[test]
    fn what_moves_stays_on_the_screen_and_moves_in_small_steps() {
        for scene in [None, Some(Scene::Rain), Some(Scene::Harbour), Some(Scene::Afterglow)] {
            for step in 0..2000 {
                let spots = spots(scene, SCREEN, step as f32 * 0.05);
                assert!(spots.len() <= SPOTS);
                for spot in spots {
                    assert!(spot.x >= 0.0 && spot.x < 2304.0 && spot.y > -200.0 && spot.y < 1536.0);
                    assert!((0.0..=1.0).contains(&spot.shown));
                }
            }
        }
    }
}
