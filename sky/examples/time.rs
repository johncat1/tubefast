use sky::*;
use std::time::Instant;
fn main() {
    let window = [2304u32, 1536];
    for (name, motion, pic) in [
        ("rain", Motion::Rain, Some(&include_bytes!("../../assets/scenes/rain.jpg")[..])),
        ("midnight", Motion::Ribbons, None),
        (
            "harbour",
            Motion::Water { line: 0.46, boat: true },
            Some(&include_bytes!("../../assets/scenes/harbour.jpg")[..]),
        ),
        (
            "afterglow",
            Motion::Water { line: 0.66, boat: false },
            Some(&include_bytes!("../../assets/scenes/afterglow.jpg")[..]),
        ),
    ] {
        let t = Instant::now();
        let mut sky = Sky::new(Scene {
            motion,
            window,
            base: [15, 12, 31],
            shade: 0.3,
            picture: pic,
            sprite: matches!(motion, Motion::Water { boat: true, .. }).then(|| Sprite {
                size: [214, 168],
                ink: vec![[90.0, 80.0, 70.0, 250.0]; 214 * 168],
            }),
        })
        .unwrap();
        let born = t.elapsed();
        sky.lit(Light {
            accent: [255, 190, 170],
            tide: [200, 150, 140],
            glow: [60, 80, 120],
        });
        let mut out = vec![0u32; 2304 * 70];
        let (mut a, mut p, mut area, mut n) = (0.0, 0.0, 0u64, 0);
        for frame in 0..100 {
            let t = Instant::now();
            sky.dance(
                if std::env::args().count() > 1 { &[][..] } else { &[0.5; 200][..] },
                0.4,
                Dock {
                    left: 20.0,
                    right: 1130.0,
                    top: 700.0,
                    bottom: 760.0,
                },
            );
            sky.advance(20.0 + frame as f32 * 0.05);
            a += t.elapsed().as_secs_f64();
            let t = Instant::now();
            let parts = sky.changes().unwrap_or(vec![[0, 0, 2304, 1536]]);
            n += parts.len();
            for [l, top, r, foot] in parts {
                let wide = (r - l) as usize;
                area += wide as u64 * (foot - top) as u64;
                out.resize(wide * 70, 0);
                for y in (top..foot).step_by(70) {
                    let e = (y + 70).min(foot);
                    sky.paint(y..e, l..r, &mut out[..wide * (e - y) as usize]);
                }
            }
            p += t.elapsed().as_secs_f64();
        }
        println!(
            "{name}: born {born:?}, advance {:.2} ms, paint {:.2} ms, {:.0}% of the window in {:.1} parts",
            a * 10.0,
            p * 10.0,
            area as f64 / 2304.0 / 1536.0,
            n as f64 / 100.0
        );
    }
}
