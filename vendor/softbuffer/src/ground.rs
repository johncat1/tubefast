//! A moving picture behind everything a window draws.
//!
//! The window is drawn with see-through pixels (premultiplied). What is laid behind it is painted in strips,
//! mixed with the drawing and sent on, so neither ever needs to be drawn again because the other changed.

use crate::Rect;
use std::cell::{Cell, RefCell};
use std::ops::Range;

/// Paints the rows and columns asked for, row after row, without see-through pixels.
pub type Ground = Box<dyn FnMut([u32; 2], Range<u32>, Range<u32>, &mut [u32])>;

const STRIP: usize = 160 * 1024;
const RUN: usize = 16;

thread_local! {
    static GROUND: RefCell<Option<Ground>> = const { RefCell::new(None) };
    static MIXED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static WHOLE_WANTED: Cell<bool> = const { Cell::new(false) };
}

/// Lays a picture behind the window, or takes it away.
pub fn lay(ground: Option<Ground>) {
    if ground.is_none() {
        MIXED.with_borrow_mut(|mixed| *mixed = Vec::new());
    }
    GROUND.with_borrow_mut(|laid| *laid = ground);
}

/// Shows the picture behind the window again, as it is now. False when the window has to be drawn first.
pub fn stir() -> bool {
    #[cfg(target_os = "windows")]
    return crate::backends::win32::stir();
    #[cfg(all(feature = "x11", not(any(target_os = "android", target_vendor = "apple", target_os = "redox", target_family = "wasm", target_os = "windows"))))]
    return crate::backends::x11::stir();
    #[cfg(not(any(target_os = "windows", all(feature = "x11", not(any(target_os = "android", target_vendor = "apple", target_os = "redox", target_family = "wasm", target_os = "windows"))))))]
    true
}

/// Has the next drawing start from nothing.
pub fn want_whole() {
    WHOLE_WANTED.set(true);
}

pub(crate) fn whole_wanted() -> bool {
    WHOLE_WANTED.get()
}

pub(crate) fn whole_drawn() {
    WHOLE_WANTED.set(false);
}

pub(crate) fn covers(damage: &[Rect], [width, height]: [u32; 2]) -> bool {
    damage
        .iter()
        .any(|rect| rect.x == 0 && rect.y == 0 && rect.width.get() == width && rect.height.get() == height)
}

/// Mixes a part of the window and hands it over strip by strip. False when nothing is laid behind it.
pub(crate) fn mix(drawn: &[u32], size: [u32; 2], rect: Rect, mut send: impl FnMut(Rect, &[u32])) -> bool {
    GROUND.with_borrow_mut(|ground| {
        let Some(ground) = ground else {
            return false;
        };
        MIXED.with_borrow_mut(|mixed| {
            let wide = rect.width.get() as usize;
            let rows = (STRIP / wide).clamp(1, rect.height.get() as usize) as u32;
            mixed.resize((wide * rows as usize).max(mixed.len()), 0);
            let foot = rect.y + rect.height.get();
            let mut top = rect.y;
            while top < foot {
                let next = (top + rows).min(foot);
                let strip = &mut mixed[..wide * (next - top) as usize];
                ground(size, top..next, rect.x..rect.x + rect.width.get(), strip);
                for (row, line) in (top as usize..).zip(strip.chunks_exact_mut(wide)) {
                    let from = row * size[0] as usize + rect.x as usize;
                    over(&drawn[from..from + wide], line);
                }
                let part = Rect {
                    y: top,
                    height: (next - top).try_into().unwrap(),
                    ..rect
                };
                send(part, strip);
                top = next;
            }
        });
        true
    })
}

fn over(drawn: &[u32], line: &mut [u32]) {
    for (drawn, line) in drawn.chunks(RUN).zip(line.chunks_mut(RUN)) {
        let (any, all) = drawn.iter().fold((0, u32::MAX), |(any, all), pixel| (any | pixel, all & pixel));
        if any == 0 {
            continue;
        }
        if all >> 24 == 255 {
            line.copy_from_slice(drawn);
            continue;
        }
        for (pixel, drawn) in line.iter_mut().zip(drawn) {
            let through = 256 - ((drawn >> 24) + (drawn >> 31));
            let pair = ((*pixel & 0x00FF_00FF) * through) >> 8 & 0x00FF_00FF;
            let middle = ((*pixel >> 8 & 0xFF) * through) & 0xFF00;
            *pixel = 0xFF00_0000 | ((drawn & 0x00FF_FFFF) + (pair | middle));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_mixed_with_what_lies_behind_it() {
        let drawn = [0, 0xFF12_3456, 0x8040_4040, 0x80FF_FFFF & 0x8080_8080];
        let mut line = [0xFFFF_FFFF, 0xFF00_0000, 0xFF80_8080, 0xFFFF_FFFF];
        over(&drawn, &mut line);
        assert_eq!(line[0], 0xFFFF_FFFF);
        assert_eq!(line[1], 0xFF12_3456);
        assert_eq!(line[2], 0xFF7F_7F7F);
        assert!(line[3] >= 0xFFFE_FEFE);
    }

    #[test]
    fn strips_cover_the_part_asked_for() {
        lay(Some(Box::new(|_, rows, columns, out| {
            let wide = columns.len();
            for (row, line) in rows.zip(out.chunks_mut(wide)) {
                for (column, pixel) in columns.clone().zip(line) {
                    *pixel = 0xFF00_0000 | row << 8 | column;
                }
            }
        })));
        let drawn = vec![0; 64 * 48];
        let rect = Rect { x: 3, y: 5, width: 20.try_into().unwrap(), height: 40.try_into().unwrap() };
        let mut rows = 0;
        assert!(mix(&drawn, [64, 48], rect, |part, pixels| {
            assert_eq!(pixels[0], 0xFF00_0000 | part.y << 8 | 3);
            rows += part.height.get();
        }));
        assert_eq!(rows, 40);
        lay(None);
        assert!(!mix(&drawn, [64, 48], rect, |_, _| unreachable!()));
    }
}
