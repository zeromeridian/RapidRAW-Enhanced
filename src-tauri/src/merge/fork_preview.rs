//! The preview's size and the auto crop of merges that prepare every frame's preview while they
//! build (HDR, focus stack, burst; fork). The preview follows the dialog and the computer's memory, so
//! whatever ends up in the saved file is measured at a fixed size instead (owner 2026-12-29);
//! upstream fixes both at 1600 px.

use crate::merge::raster::{Rect, crop_rects};

/// The long side at which what the saved file depends on is measured.
pub const MEASURE_MAX_DIMENSION: usize = 1600;
/// The preview frames of a session together take at most this part of the installed memory...
const PREVIEW_MEMORY_DIVISOR: u64 = 4;
/// ...at this size each (float RGB and its validity), but are never reduced below
/// `MIN_REDUCED_PREVIEW` for it.
const PREVIEW_BYTES_PER_PIXEL: u64 = 16;
const MIN_REDUCED_PREVIEW: usize = 1600;

/// The preview's long side: `requested` by the dialog, reduced when `count` frames of
/// `size` would take more than their share of `installed` memory.
pub fn affordable_preview(
    requested: usize,
    size: (usize, usize),
    count: usize,
    installed: u64,
) -> usize {
    let frame_bytes = installed / PREVIEW_MEMORY_DIVISOR / count.max(1) as u64;
    let pixels = (frame_bytes / PREVIEW_BYTES_PER_PIXEL) as f64;
    let aspect = size.0.max(size.1) as f64 / size.0.min(size.1).max(1) as f64;
    let affordable = (pixels * aspect).sqrt() as usize;
    requested.min(affordable.max(MIN_REDUCED_PREVIEW))
}

/// The part of a merge every frame covers, measured at `measured` for an image of `full` size.
pub struct CommonArea {
    measured: (usize, usize),
    full: (usize, usize),
    rect: Rect,
}

impl CommonArea {
    /// `coverage`: which pixels each frame covers, at `measured` size.
    pub fn new(coverage: &[&[f32]], measured: (usize, usize), full: (usize, usize)) -> Self {
        CommonArea {
            measured,
            full,
            rect: crop_rects(coverage, measured, full, true).0,
        }
    }

    /// The part to keep, in a preview of `preview` size and in the full-size image.
    pub fn crop_rects(&self, auto_crop: bool, preview: (usize, usize)) -> (Rect, Rect) {
        let of = |size: (usize, usize)| {
            if auto_crop {
                self.rect.scaled_inward(self.measured, size)
            } else {
                Rect::full(size.0, size.1)
            }
        };
        (of(preview), of(self.full))
    }
}

#[cfg(test)]
mod tests {
    use super::affordable_preview;

    const GIB: u64 = 1024 * 1024 * 1024;

    /// Small stacks get the dialog's full preview; large ones shrink with the installed memory,
    /// but not below 1600 px, and never above what the dialog asked for.
    #[test]
    fn preview_shrinks_with_the_stack_and_the_memory() {
        let size = (6000, 4000);
        assert_eq!(affordable_preview(4096, size, 20, 16 * GIB), 4096);
        let reduced = affordable_preview(4096, size, 40, 16 * GIB);
        assert!((1601..4096).contains(&reduced), "{reduced}");
        assert!(affordable_preview(4096, size, 40, 32 * GIB) > reduced);
        assert_eq!(affordable_preview(4096, size, 100, 8 * GIB), 1600);
        assert_eq!(affordable_preview(1200, size, 100, 8 * GIB), 1200);
    }
}
