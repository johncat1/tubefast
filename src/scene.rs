use eframe::egui::{self, Color32, ColorImage, Mesh, Pos2, Rect, Shape, TextureHandle, TextureOptions, Vec2, pos2, vec2};
use std::cell::RefCell;
use std::f32::consts::TAU;
use std::sync::mpsc::{Receiver, channel};

#[cfg(test)]
pub const COUNT: usize = 3;
const PICTURE: Vec2 = vec2(1920.0, 1200.0);
const DROPS: usize = 11;
const DROP_SIZE: Vec2 = vec2(44.0, 68.0);
const BOAT_AT: Pos2 = pos2(930.0, 470.0);
const BOAT_SIZE: Vec2 = vec2(336.0, 264.0);
const BOAT_KEEL: Vec2 = vec2(0.5, 0.82);
const SUN_AT: Pos2 = pos2(1180.0, 800.0);
const FADE: f32 = 0.35;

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

    pub fn thumbnail(self) -> &'static [u8] {
        match self {
            Self::Rain => include_bytes!("../assets/scenes/rain-small.jpg"),
            Self::Harbour => include_bytes!("../assets/scenes/harbour-small.jpg"),
            Self::Afterglow => include_bytes!("../assets/scenes/afterglow-small.jpg"),
        }
    }

    fn sprite(self) -> Option<&'static [u8]> {
        match self {
            Self::Rain => Some(include_bytes!("../assets/scenes/drop.png")),
            Self::Harbour => Some(include_bytes!("../assets/scenes/boat.png")),
            Self::Afterglow => None,
        }
    }
}

pub fn decoded(bytes: &[u8]) -> Option<ColorImage> {
    let picture = image::load_from_memory(bytes).ok()?;
    let size = [picture.width() as usize, picture.height() as usize];
    Some(match picture {
        image::DynamicImage::ImageRgb8(solid) => ColorImage::from_rgb(size, solid.as_raw()),
        other => ColorImage::from_rgba_unmultiplied(size, other.to_rgba8().as_raw()),
    })
}

type Pictures = (ColorImage, Option<ColorImage>);

enum Stage {
    Resting,
    Painting(Scene, Receiver<Pictures>),
    Ready(Scene, TextureHandle, Option<TextureHandle>),
}

pub struct Scenery(RefCell<Stage>);

impl Default for Scenery {
    fn default() -> Self {
        Self(RefCell::new(Stage::Resting))
    }
}

impl Scenery {
    pub fn rest(&self) {
        *self.0.borrow_mut() = Stage::Resting;
    }

    fn textures(&self, ctx: &egui::Context, scene: Scene) -> Option<(TextureHandle, Option<TextureHandle>)> {
        let mut stage = self.0.borrow_mut();
        let arrived = match &*stage {
            Stage::Ready(shown, picture, sprite) if *shown == scene => return Some((picture.clone(), sprite.clone())),
            Stage::Painting(wanted, inbox) if *wanted == scene => inbox.try_recv().ok(),
            _ => {
                let (sender, inbox) = channel();
                let ctx = ctx.clone();
                crate::guard::run_apart(crate::guard::Part::Background, move || {
                    if let Some(picture) = decoded(scene.picture()) {
                        let _ = sender.send((picture, scene.sprite().and_then(decoded)));
                        ctx.request_repaint();
                    }
                });
                *stage = Stage::Painting(scene, inbox);
                None
            }
        };
        let (picture, sprite) = arrived?;
        let picture = ctx.load_texture("scene", picture, TextureOptions::LINEAR);
        let sprite = sprite.map(|sprite| ctx.load_texture("scene-sprite", sprite, TextureOptions::LINEAR));
        *stage = Stage::Ready(scene, picture.clone(), sprite.clone());
        Some((picture, sprite))
    }

    pub fn paint(&self, painter: &egui::Painter, scene: Scene, window: Rect, time: f32) {
        let ctx = painter.ctx();
        let textures = self.textures(ctx, scene);
        let shown = ctx.animate_bool_with_time(egui::Id::new(("scene", scene as u8)), textures.is_some(), FADE);
        let Some((picture, sprite)) = textures else { return };
        let ink = Color32::WHITE.gamma_multiply(shown);
        let whole = covering(window);
        painter.image(picture.id(), window, seen_part(window, whole), ink);
        let scale = whole.width() / PICTURE.x;
        match (scene, sprite) {
            (Scene::Rain, Some(drop)) => {
                for index in 0..DROPS {
                    let (at, size) = drop_at(index, time);
                    let place = Rect::from_min_size(window.min + window.size() * at.to_vec2(), DROP_SIZE * size * scale);
                    painter.image(drop.id(), place, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), ink);
                }
            }
            (Scene::Harbour, Some(boat)) => {
                let place = Rect::from_min_size(whole.min + BOAT_AT.to_vec2() * scale, BOAT_SIZE * scale);
                let lift = vec2(0.0, (time * TAU / 7.0).sin() * 2.6 * scale);
                let lean = (time * TAU / 9.0).sin() * 0.011;
                turned(painter, boat.id(), place.translate(lift), BOAT_KEEL, lean, ink);
            }
            (Scene::Afterglow, _) => {
                let shimmer = 0.07 + 0.05 * (time * TAU / 9.0).sin();
                let center = whole.min + SUN_AT.to_vec2() * scale;
                glow(
                    painter,
                    center,
                    vec2(520.0, 210.0) * scale,
                    Color32::from_rgb(255, 205, 135).gamma_multiply(shimmer * shown),
                );
            }
            _ => {}
        }
    }
}

fn covering(window: Rect) -> Rect {
    let scale = (window.width() / PICTURE.x).max(window.height() / PICTURE.y);
    let size = PICTURE * scale;
    Rect::from_min_size(
        window.min - vec2((size.x - window.width()) / 2.0, (size.y - window.height()) / 2.0),
        size,
    )
}

fn seen_part(window: Rect, whole: Rect) -> Rect {
    let inside = |at: Pos2| ((at - whole.min) / whole.size()).to_pos2();
    Rect::from_min_max(inside(window.min), inside(window.max))
}

fn drop_at(index: usize, time: f32) -> (Pos2, f32) {
    let chance = |salt: f32| ((index as f32 * 12.9898 + salt * 78.233).sin() * 43_758.547).rem_euclid(1.0);
    let journey = (time / (13.0 + 14.0 * chance(1.0)) + chance(2.0)).rem_euclid(1.0);
    let stops = 3.0;
    let slid = journey - (journey * TAU * stops).sin() / (TAU * stops) * 0.92;
    (pos2(0.02 + 0.95 * chance(3.0), -0.08 + 1.16 * slid), 0.45 + 0.45 * chance(4.0))
}

pub fn turned(painter: &egui::Painter, picture: egui::TextureId, place: Rect, pivot: Vec2, angle: f32, ink: Color32) {
    let around = place.min + place.size() * pivot;
    let turn = egui::emath::Rot2::from_angle(angle);
    let mut mesh = Mesh::with_texture(picture);
    for uv in [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(0.0, 1.0), pos2(1.0, 1.0)] {
        let at = place.min + place.size() * uv.to_vec2();
        mesh.vertices.push(egui::epaint::Vertex {
            pos: around + turn * (at - around),
            uv,
            color: ink,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn glow(painter: &egui::Painter, center: Pos2, reach: Vec2, ink: Color32) {
    const SPOKES: u32 = 40;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, ink);
    for spoke in 0..SPOKES {
        let out = Vec2::angled(spoke as f32 / SPOKES as f32 * TAU) * reach;
        mesh.colored_vertex(center + out * 0.5, ink.gamma_multiply(0.42));
        mesh.colored_vertex(center + out, Color32::TRANSPARENT);
        let (here, next) = (1 + 2 * spoke, 1 + 2 * ((spoke + 1) % SPOKES));
        mesh.add_triangle(0, here, next);
        mesh.add_triangle(here, here + 1, next);
        mesh.add_triangle(here + 1, next, next + 1);
    }
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Scene; COUNT] = [Scene::Rain, Scene::Harbour, Scene::Afterglow];

    #[test]
    fn every_scene_is_a_readable_picture_of_the_expected_size() {
        for scene in ALL {
            assert_eq!(decoded(scene.picture()).unwrap().size, [PICTURE.x as usize, PICTURE.y as usize]);
            assert!(decoded(scene.thumbnail()).is_some());
            assert!(scene.sprite().is_none_or(|sprite| decoded(sprite).is_some()));
        }
    }

    #[test]
    fn a_scene_fills_any_window_without_stretching() {
        for size in [vec2(1180.0, 760.0), vec2(700.0, 900.0), vec2(2300.0, 600.0)] {
            let window = Rect::from_min_size(pos2(5.0, 7.0), size);
            let whole = covering(window);
            assert!(whole.expand(0.01).contains_rect(window));
            assert!((whole.width() / whole.height() - PICTURE.x / PICTURE.y).abs() < 1e-3);
            let part = seen_part(window, whole);
            assert!(Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)).expand(1e-3).contains_rect(part));
        }
    }

    #[test]
    fn drops_only_ever_slide_down_and_leave_the_glass_before_starting_again() {
        for index in 0..DROPS {
            let mut before = drop_at(index, 0.0).0.y;
            for step in 1..2000 {
                let now = drop_at(index, step as f32 * 0.05).0.y;
                assert!(
                    now >= before - 1e-4 || (before > 0.99 && now < 0.0),
                    "{index} went from {before} to {now}"
                );
                before = now;
            }
        }
    }
}
