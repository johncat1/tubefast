use crate::look::Theme;
use egui::Color32;
use image::imageops::FilterType;
use sky::{Light, Motion, Sky, Sprite};
use slint::{Rgb8Pixel, SharedPixelBuffer};

pub type Pixels = SharedPixelBuffer<Rgb8Pixel>;

const TILE: [u32; 2] = [240, 140];
const BOAT_SIZE: [f32; 2] = [336.0, 264.0];
const HARBOUR_WATER: f32 = 0.46;
const AFTERGLOW_WATER: f32 = 0.66;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Rain,
    Midnight,
    Harbour,
    Afterglow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    pub scene: Scene,
    pub window: [u32; 2],
    pub base: Color32,
}

impl Scene {
    fn picture(self) -> Option<&'static [u8]> {
        match self {
            Self::Rain => Some(include_bytes!("../assets/scenes/rain.jpg")),
            Self::Midnight => None,
            Self::Harbour => Some(include_bytes!("../assets/scenes/harbour.jpg")),
            Self::Afterglow => Some(include_bytes!("../assets/scenes/afterglow.jpg")),
        }
    }

    fn motion(self) -> Motion {
        match self {
            Self::Rain => Motion::Rain,
            Self::Midnight => Motion::Ribbons,
            Self::Harbour => Motion::Water {
                line: HARBOUR_WATER,
                boat: true,
            },
            Self::Afterglow => Motion::Water {
                line: AFTERGLOW_WATER,
                boat: false,
            },
        }
    }

    fn shade(self) -> f32 {
        match self {
            Self::Harbour => 0.2,
            _ => 0.3,
        }
    }
}

fn sides(ink: Color32) -> sky::Ink {
    [ink.r(), ink.g(), ink.b()]
}

pub fn light(style: &Theme, [accent, tide]: [Color32; 2]) -> Light {
    Light {
        accent: sides(accent),
        tide: sides(tide),
        glow: sides(style.glow.lerp_to_gamma(tide, 0.12)),
    }
}

fn boat(window: [u32; 2]) -> Option<Sprite> {
    let [width, height] = BOAT_SIZE.map(|side| (side * sky::covering(window)).round().max(1.0) as u32);
    let picture = image::load_from_memory(include_bytes!("../assets/scenes/boat.png")).ok()?;
    let fitted = picture.resize_exact(width, height, FilterType::Triangle).into_rgba8();
    Some(Sprite {
        size: [width as usize, height as usize],
        ink: fitted.pixels().map(|ink| ink.0.map(f32::from)).collect(),
    })
}

pub fn paint(wanted: &Wanted) -> Option<Sky> {
    Sky::new(sky::Scene {
        motion: wanted.scene.motion(),
        window: wanted.window,
        base: sides(wanted.base),
        shade: wanted.scene.shade(),
        picture: wanted.scene.picture(),
        sprite: (wanted.scene == Scene::Harbour).then(|| boat(wanted.window)).flatten(),
    })
}

pub fn thumbnail(style: &Theme) -> Option<Pixels> {
    if let Some(picture) = style.scene.picture() {
        let small = sky::filling(picture, TILE)?;
        return Some(Pixels::clone_from_slice(small.as_raw(), TILE[0], TILE[1]));
    }
    let window = TILE.map(|side| side * 2);
    let mut whole = paint(&Wanted {
        scene: style.scene,
        window,
        base: style.base,
    })?;
    whole.lit(light(style, [style.accent, style.tide]));
    let mut drawn = vec![0; (window[0] * window[1]) as usize];
    whole.paint(0..window[1], 0..window[0], &mut drawn);
    let bytes = drawn
        .iter()
        .flat_map(|pixel| [pixel >> 16, pixel >> 8, *pixel].map(|side| side as u8))
        .collect();
    let small = image::RgbImage::from_raw(window[0], window[1], bytes)?;
    let small = image::imageops::resize(&small, TILE[0], TILE[1], FilterType::Triangle);
    Some(Pixels::clone_from_slice(small.as_raw(), TILE[0], TILE[1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::THEMES;

    #[test]
    fn every_style_has_a_background_and_a_small_picture() {
        for style in &THEMES {
            let wanted = Wanted {
                scene: style.scene,
                window: [640, 400],
                base: style.base,
            };
            let mut whole = paint(&wanted).unwrap();
            let mut row = vec![0; 640];
            whole.paint(200..201, 0..640, &mut row);
            assert!(row.iter().any(|pixel| *pixel != row[0]));
            assert!(thumbnail(style).is_some());
        }
    }
}
