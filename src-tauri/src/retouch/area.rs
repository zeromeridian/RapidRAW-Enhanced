use image::GrayImage;
use rayon::prelude::*;

use crate::mask_generation::box_blur_mask;

/// Painted values from here on count as part of the object; fainter ones are the brush's fade.
const FILL_THRESHOLD: u8 = 16;

/// The painted part of a mask as `(min_x, max_x, min_y, max_y)`, all inclusive.
pub fn calculate_mask_bounds(mask: &GrayImage) -> Result<(usize, usize, usize, usize), String> {
    let width = mask.width() as usize;
    let rows = || mask.as_raw().chunks_exact(width.max(1));
    let is_painted = |row: &[u8]| row.iter().any(|&value| value > 0);

    let min_y = rows()
        .position(is_painted)
        .ok_or_else(|| "Mask is empty.".to_string())?;
    let max_y = rows().rposition(is_painted).unwrap_or(min_y);
    let (min_x, max_x) = rows()
        .take(max_y + 1)
        .skip(min_y)
        .filter_map(|row| {
            let first = row.iter().position(|&value| value > 0)?;
            let last = row.iter().rposition(|&value| value > 0)?;
            Some((first, last))
        })
        .fold((width, 0), |(min, max), (first, last)| {
            (min.min(first), max.max(last))
        });
    Ok((min_x, max_x, min_y, max_y))
}

/// The start and size of a window around `min..=max`: twice its length, at least `min_size`,
/// within `limit`.
pub fn context_window(min: usize, max: usize, min_size: u32, limit: u32) -> (u32, u32) {
    let size = (((max - min + 1) * 2) as u32).max(min_size).min(limit);
    let center = (min + max).div_ceil(2) as u32;
    (center.saturating_sub(size / 2).min(limit - size), size)
}

/// Whether any value within `r` pixels (a square) of each position is set.
pub fn dilate_mask(mask: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    let mut horiz = vec![false; w * h];
    horiz.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let src = &mask[y * w..(y + 1) * w];
        let mut prefix = vec![0u32; w + 1];
        for x in 0..w {
            prefix[x + 1] = prefix[x] + src[x] as u32;
        }
        for (x, out) in row.iter_mut().enumerate() {
            *out = prefix[(x + r + 1).min(w)] > prefix[x.saturating_sub(r)];
        }
    });
    let mut dilated = vec![false; w * h];
    dilated.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let y0 = y.saturating_sub(r);
        let y1 = (y + r).min(h - 1);
        for (x, out) in row.iter_mut().enumerate() {
            *out = (y0..=y1).any(|yy| horiz[yy * w + x]);
        }
    });
    dilated
}

/// How far a painted area of this diagonal grows, so the object's rim is replaced too.
fn fill_radius(diagonal: f64) -> usize {
    (diagonal * 0.012).round().clamp(4.0, 24.0) as usize
}

/// The area to fill (the painted one, grown) and the softer mask that blends the result in.
pub fn generation_masks(mask: &GrayImage) -> Result<(GrayImage, GrayImage), String> {
    let (min_x, max_x, min_y, max_y) = calculate_mask_bounds(mask)?;
    let radius = fill_radius(((max_x - min_x + 1) as f64).hypot((max_y - min_y + 1) as f64));

    let (w, h) = mask.dimensions();
    let margin = (radius * 2 + 2) as u32;
    let x0 = (min_x as u32).saturating_sub(margin);
    let y0 = (min_y as u32).saturating_sub(margin);
    let crop_w = (max_x as u32 + margin + 1).min(w) - x0;
    let crop_h = (max_y as u32 + margin + 1).min(h) - y0;

    let painted = image::imageops::crop_imm(mask, x0, y0, crop_w, crop_h).to_image();
    let strongest = painted.iter().copied().max().unwrap_or(0);
    let threshold = FILL_THRESHOLD.min(strongest).max(1);
    let core: Vec<bool> = painted.iter().map(|value| *value >= threshold).collect();
    let grown = |radius: usize| {
        let grown = dilate_mask(&core, crop_w as usize, crop_h as usize, radius);
        let values = grown.iter().map(|set| *set as u8 * 255).collect();
        GrayImage::from_raw(crop_w, crop_h, values).expect("mask buffer size")
    };

    let fill = grown(radius * 2);
    let mut blend = box_blur_mask(&grown(radius), radius as f32 / 2.0);
    blend
        .iter_mut()
        .zip(&core)
        .filter(|(_, inside)| **inside)
        .for_each(|(value, _)| *value = 255);

    let placed = |part: &GrayImage| {
        let mut whole = GrayImage::new(w, h);
        image::imageops::replace(&mut whole, part, x0 as i64, y0 as i64);
        whole
    };
    Ok((placed(&fill), placed(&blend)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    fn painted(size: (u32, u32), area: (u32, u32, u32, u32), value: u8) -> GrayImage {
        GrayImage::from_fn(size.0, size.1, |x, y| {
            let inside = x >= area.0 && x <= area.1 && y >= area.2 && y <= area.3;
            Luma([if inside { value } else { 0 }])
        })
    }

    #[test]
    fn bounds_are_the_painted_part_and_an_empty_mask_fails() {
        let mut mask = painted((40, 30), (5, 9, 12, 20), 255);
        mask.put_pixel(33, 14, Luma([1]));
        assert_eq!(calculate_mask_bounds(&mask), Ok((5, 33, 12, 20)));
        assert!(calculate_mask_bounds(&GrayImage::new(40, 30)).is_err());
    }

    #[test]
    fn a_context_window_stays_inside_the_photo() {
        assert_eq!(context_window(100, 199, 50, 1000), (50, 200));
        assert_eq!(context_window(0, 9, 300, 1000), (0, 300));
        assert_eq!(context_window(990, 999, 300, 1000), (700, 300));
        assert_eq!(context_window(10, 20, 300, 200), (0, 200));
    }

    #[test]
    fn the_fill_covers_the_blend_and_the_blend_covers_the_painted_area() {
        for value in [255, 9] {
            let mask = painted((400, 300), (0, 120, 90, 160), value);
            let (fill, blend) = generation_masks(&mask).unwrap();
            for ((fill, blend), painted) in fill.iter().zip(blend.iter()).zip(mask.iter()) {
                assert!(*blend == 0 || *fill == 255);
                assert!(*painted == 0 || *blend == 255);
            }
            assert_eq!(fill.get_pixel(399, 299)[0], 0);
        }
    }

    #[test]
    fn a_brush_s_faint_fade_does_not_widen_the_fill() {
        let mut mask = painted((300, 300), (100, 160, 100, 160), 255);
        let (sharp, _) = generation_masks(&mask).unwrap();
        for y in 100..=160 {
            mask.put_pixel(161, y, Luma([FILL_THRESHOLD - 1]));
        }
        let (faded, _) = generation_masks(&mask).unwrap();
        assert_eq!(calculate_mask_bounds(&sharp), calculate_mask_bounds(&faded));
    }
}
