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

/// Parts of a window of the given size, each as left, top, right and foot.
pub type Parts<'a> = ([u32; 2], &'a [[u32; 4]]);

/// Shows the picture behind the window again, as it is now, or only the given parts of it when the window still
/// has the size they were meant for. False when the window has to be drawn first.
pub fn stir(parts: Option<Parts<'_>>) -> bool {
    #[cfg(target_os = "windows")]
    return crate::backends::win32::stir(parts);
    #[cfg(all(feature = "x11", not(any(target_os = "android", target_vendor = "apple", target_os = "redox", target_family = "wasm", target_os = "windows"))))]
    return crate::backends::x11::stir(parts);
    #[cfg(not(any(target_os = "windows", all(feature = "x11", not(any(target_os = "android", target_vendor = "apple", target_os = "redox", target_family = "wasm", target_os = "windows"))))))]
    {
        let _ = parts;
        true
    }
}

pub(crate) fn rects(parts: Option<Parts<'_>>, [width, height]: [u32; 2]) -> Vec<Rect> {
    let whole = [[0, 0, width, height]];
    let parts = match parts {
        Some((size, parts)) if size == [width, height] => parts,
        _ => &whole,
    };
    parts
        .iter()
        .filter_map(|[left, top, right, foot]| {
            Some(Rect {
                x: *left,
                y: *top,
                width: (*right).min(width).checked_sub(*left)?.try_into().ok()?,
                height: (*foot).min(height).checked_sub(*top)?.try_into().ok()?,
            })
        })
        .collect()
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
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        return unsafe { over_in_wide_steps(drawn, line) };
    }
    over_each(drawn, line);
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn over_in_wide_steps(drawn: &[u32], line: &mut [u32]) {
    over_each(drawn, line);
}

#[inline(always)]
fn over_each(drawn: &[u32], line: &mut [u32]) {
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
    fn parts_stay_inside_the_window_and_only_count_for_its_size() {
        let parts = [[10, 20, 30, 90], [70, 0, 80, 9], [5, 5, 5, 9]];
        let found = rects(Some(([64, 48], &parts)), [64, 48]);
        let [part] = found.as_slice() else { panic!("{found:?}") };
        assert_eq!((part.x, part.y, part.width.get(), part.height.get()), (10, 20, 20, 28));
        for found in [rects(Some(([60, 48], &parts)), [64, 48]), rects(None, [64, 48])] {
            assert_eq!((found.len(), found[0].width.get(), found[0].height.get()), (1, 64, 48));
        }
    }

    #[test]
    fn newer_processors_mix_the_very_same_picture() {
        let many = |salt: u32| (0..997u32).map(move |at| (at ^ salt).wrapping_mul(2_654_435_761));
        let drawn: Vec<u32> = many(7)
            .enumerate()
            .map(|(at, pixel)| match at / 40 % 3 {
                0 => 0,
                1 => pixel | 0xFF00_0000,
                _ => 0x8000_0000 | pixel & 0x007F_7F7F,
            })
            .collect();
        let mut lines = [many(3).collect::<Vec<u32>>(), many(3).collect()];
        over(&drawn, &mut lines[0]);
        over_each(&drawn, &mut lines[1]);
        assert!(lines[0] == lines[1]);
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
