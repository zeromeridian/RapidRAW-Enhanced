//! The fast fill: LaMa at a reduced size, then real detail copied from the photo around the area
//! (PatchMatch), so a large fill is not blurry.

use std::sync::Mutex;

use anyhow::{Result, ensure};
use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, RgbaImage};
use ndarray::Array;
use ort::session::Session;
use ort::value::TensorRef;
use rayon::prelude::*;

use crate::ai_processing::{INVALID_AI_OUTPUT, box_mean};
use crate::ai_upscale::luma;
use crate::retouch::area::{calculate_mask_bounds, dilate_mask};
use crate::retouch::noise::mix64;

/// The most pixels LaMa works on; a larger surrounding is shrunk to it.
const PIXEL_BUDGET: f32 = 768.0 * 768.0;
/// LaMa's sides must be a multiple of this.
const ALIGNMENT: u32 = 32;
const PATCH_RADIUS: i32 = 3;
const PATCH_MATCH_ITERATIONS: u32 = 6;

/// Box radius of the chroma smoothing in LaMa's output, in inference pixels.
const CHROMA_RADIUS: usize = 4;
/// Regularisation of the chroma smoothing: how much luma variance a box needs before its
/// colour follows the luma detail instead of being averaged.
const CHROMA_EPSILON: f32 = 3e-4;

fn catmull_rom_sample(img: &[[f32; 3]], w: usize, h: usize, x: f32, y: f32) -> [f32; 3] {
    let weights = |t: f32| {
        let t2 = t * t;
        let t3 = t2 * t;
        [
            -0.5 * t3 + t2 - 0.5 * t,
            1.5 * t3 - 2.5 * t2 + 1.0,
            -1.5 * t3 + 2.0 * t2 + 0.5 * t,
            0.5 * t3 - 0.5 * t2,
        ]
    };
    let (fx, fy) = (x.floor(), y.floor());
    let wx = weights(x - fx);
    let wy = weights(y - fy);
    let mut acc = [0.0f32; 3];
    for (j, wyj) in wy.iter().enumerate() {
        let sy = (fy as i32 + j as i32 - 1).clamp(0, h as i32 - 1) as usize;
        for (i, wxi) in wx.iter().enumerate() {
            let sx = (fx as i32 + i as i32 - 1).clamp(0, w as i32 - 1) as usize;
            let p = img[sy * w + sx];
            for c in 0..3 {
                acc[c] += p[c] * wyj * wxi;
            }
        }
    }
    acc
}

/// The squared difference of the patches around `t` in `target` and `s` in `source`, given up
/// once it reaches `limit`.
fn patch_distance(
    target: &[[f32; 3]],
    source: &[[f32; 3]],
    (w, h): (usize, usize),
    t: (i32, i32),
    s: (i32, i32),
    limit: f32,
) -> f32 {
    let mut distance = 0.0f32;
    for dy in -PATCH_RADIUS..=PATCH_RADIUS {
        let ty = (t.1 + dy).clamp(0, h as i32 - 1) as usize;
        let source_row = (s.1 + dy) as usize * w;
        for dx in -PATCH_RADIUS..=PATCH_RADIUS {
            let tx = (t.0 + dx).clamp(0, w as i32 - 1) as usize;
            let a = target[ty * w + tx];
            let b = source[source_row + (s.0 + dx) as usize];
            distance += (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f32>();
        }
        if distance >= limit {
            return distance;
        }
    }
    distance
}

/// For every target pixel the source pixel whose surroundings look most like it (PatchMatch), or
/// `None` without targets or sources. A source must lie `PATCH_RADIUS` away from the border.
fn patch_match(
    target: &[[f32; 3]],
    source: &[[f32; 3]],
    (w, h): (usize, usize),
    is_target: &[bool],
    is_source: &[bool],
) -> Option<Vec<Option<(i32, i32)>>> {
    let position = |i: usize| ((i % w) as i32, (i / w) as i32);
    let sources: Vec<(i32, i32)> = (0..w * h).filter(|&i| is_source[i]).map(position).collect();
    let targets: Vec<usize> = (0..w * h).filter(|&i| is_target[i]).collect();
    if sources.is_empty() || targets.is_empty() {
        return None;
    }

    let inside = |p: (i32, i32)| {
        (p.0 >= 0 && p.1 >= 0 && (p.0 as usize) < w && (p.1 as usize) < h)
            .then(|| p.1 as usize * w + p.0 as usize)
    };
    let random_source = |seed: u64| sources[(seed % sources.len() as u64) as usize];

    let mut matches = vec![((0i32, 0i32), f32::INFINITY); w * h];
    let start: Vec<_> = targets
        .par_iter()
        .map(|&i| {
            let s = random_source(mix64(i as u64));
            let cost = patch_distance(target, source, (w, h), position(i), s, f32::INFINITY);
            (s, cost)
        })
        .collect();
    for (&i, found) in targets.iter().zip(start) {
        matches[i] = found;
    }

    for iteration in 0..PATCH_MATCH_ITERATIONS {
        let jump = 1i32 << (PATCH_MATCH_ITERATIONS - 1 - iteration).min(3);
        let updates: Vec<_> = targets
            .par_iter()
            .map(|&i| {
                let t = position(i);
                let mut best = matches[i];
                let consider = |candidate: (i32, i32), best: &mut ((i32, i32), f32)| {
                    if candidate == best.0 || !inside(candidate).is_some_and(|i| is_source[i]) {
                        return;
                    }
                    let distance = patch_distance(target, source, (w, h), t, candidate, best.1);
                    if distance < best.1 {
                        *best = (candidate, distance);
                    }
                };

                for (dx, dy) in [(-jump, 0), (jump, 0), (0, -jump), (0, jump)] {
                    if let Some(n) = inside((t.0 + dx, t.1 + dy)).filter(|&n| is_target[n]) {
                        let (x, y) = matches[n].0;
                        consider((x - dx, y - dy), &mut best);
                    }
                }

                let mut seed = mix64(i as u64 ^ ((iteration as u64 + 1) << 40));
                let mut radius = w.max(h) as i32;
                while radius >= 1 {
                    seed = mix64(seed);
                    let span = (2 * radius + 1) as u64;
                    let candidate = (
                        best.0.0 + (seed % span) as i32 - radius,
                        best.0.1 + ((seed >> 32) % span) as i32 - radius,
                    );
                    consider(candidate, &mut best);
                    radius /= 2;
                }
                consider(random_source(mix64(seed)), &mut best);
                best
            })
            .collect();
        for (&i, found) in targets.iter().zip(updates) {
            matches[i] = found;
        }
    }

    Some(
        matches
            .iter()
            .zip(is_target)
            .map(|(found, is_target)| is_target.then_some(found.0))
            .collect(),
    )
}

/// Removes the colour noise LaMa leaves in erased areas: each channel's chroma (channel minus
/// luma) is guided-filtered with the luma as guide, so colour follows real edges and tone
/// while the speckle averages out; the luma itself is kept (upstream `4a02628a`).
fn smooth_chroma(image: &mut [[f32; 3]], w: usize, h: usize) {
    let mean = |value: &dyn Fn(usize) -> f32| {
        let plane: Vec<f32> = (0..w * h).map(value).collect();
        box_mean(&plane, w, h, CHROMA_RADIUS)
    };
    let luma: Vec<f32> = image.iter().map(|p| luma(p)).collect();
    let mean_luma = mean(&|i| luma[i]);
    let mean_square = mean(&|i| luma[i] * luma[i]);
    for c in 0..3 {
        let mean_chroma = mean(&|i| image[i][c] - luma[i]);
        let mean_product = mean(&|i| (image[i][c] - luma[i]) * luma[i]);
        let slope: Vec<f32> = (0..w * h)
            .map(|i| {
                let covariance = mean_product[i] - mean_chroma[i] * mean_luma[i];
                let variance = mean_square[i] - mean_luma[i] * mean_luma[i];
                covariance / (variance + CHROMA_EPSILON)
            })
            .collect();
        let offset = mean(&|i| mean_chroma[i] - slope[i] * mean_luma[i]);
        let slope = mean(&|i| slope[i]);
        for (i, p) in image.iter_mut().enumerate() {
            p[c] = luma[i] + slope[i] * luma[i] + offset[i];
        }
    }
}

/// The photo around the area to fill, at full size and at the size LaMa sees.
struct Surroundings {
    crop: RgbaImage,
    mask: GrayImage,
    small: Vec<[f32; 3]>,
    small_mask: Vec<bool>,
    /// The size of `small`.
    size: (usize, usize),
    /// `size` relative to the crop's.
    scale: (f32, f32),
}

impl Surroundings {
    fn new(crop: RgbaImage, mask: GrayImage) -> Self {
        let (crop_w, crop_h) = crop.dimensions();
        let shrink = (PIXEL_BUDGET / (crop_w as f32 * crop_h as f32))
            .sqrt()
            .min(1.0);
        let width = ((crop_w as f32 * shrink).round() as u32).max(1);
        let height = ((crop_h as f32 * shrink).round() as u32).max(1);
        // `resize` copies an image that already has the size.
        let small = imageops::resize(&crop, width, height, FilterType::Lanczos3);
        let small_mask = imageops::resize(&mask, width, height, FilterType::Triangle);
        Self {
            small: small
                .pixels()
                .map(|p| [0, 1, 2].map(|c| p[c] as f32 / 255.0))
                .collect(),
            small_mask: small_mask.iter().map(|value| *value > 0).collect(),
            size: (width as usize, height as usize),
            scale: (width as f32 / crop_w as f32, height as f32 / crop_h as f32),
            crop,
            mask,
        }
    }

    /// LaMa's fill at the reduced size.
    fn generate(&self, session: &Mutex<Session>) -> Result<Vec<[f32; 3]>> {
        let (w, h) = self.size;
        let aligned = |length: usize| length.next_multiple_of(ALIGNMENT as usize);
        let nearest = |x: usize, y: usize| y.min(h - 1) * w + x.min(w - 1);
        let shape = (aligned(h), aligned(w));
        let image = Array::from_shape_fn((1, 3, shape.0, shape.1), |(_, c, y, x)| {
            self.small[nearest(x, y)][c]
        });
        let mask = Array::from_shape_fn((1, 1, shape.0, shape.1), |(_, _, y, x)| {
            self.small_mask[nearest(x, y)] as u8 as f32
        });

        let mut session = session.lock().unwrap();
        let outputs = session.run(ort::inputs![
            "image" => TensorRef::from_array_view(&image)?,
            "mask" => TensorRef::from_array_view(&mask)?,
        ])?;
        let output = outputs[0].try_extract_array::<f32>()?;
        ensure!(output.iter().all(|v| v.is_finite()), INVALID_AI_OUTPUT);
        Ok((0..w * h)
            .map(|i| [0, 1, 2].map(|c| (output[[0, c, i / w, i % w]] / 255.0).clamp(0.0, 1.0)))
            .collect())
    }

    /// Where in the photo each filled pixel finds its detail; `None` when nothing was shrunk, so
    /// LaMa's own detail is complete.
    fn detail_sources(&self, generated: &[[f32; 3]]) -> Option<Vec<Option<(i32, i32)>>> {
        if self.scale == (1.0, 1.0) {
            return None;
        }
        let (w, h) = self.size;
        let is_target = dilate_mask(&self.small_mask, w, h, 1);
        let blocked = dilate_mask(&self.small_mask, w, h, PATCH_RADIUS as usize + 2);
        let border = PATCH_RADIUS as usize;
        let is_source: Vec<bool> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                !blocked[i] && x >= border && y >= border && x + border < w && y + border < h
            })
            .collect();
        patch_match(generated, &self.small, self.size, &is_target, &is_source)
    }

    /// The fine detail the photo loses in the reduced size, at `(x, y)` of the crop.
    fn detail_at(&self, x: u32, y: u32) -> [f32; 3] {
        let (w, h) = self.size;
        let u = (x as f32 + 0.5) * self.scale.0 - 0.5;
        let v = (y as f32 + 0.5) * self.scale.1 - 0.5;
        let low = catmull_rom_sample(&self.small, w, h, u, v);
        let pixel = self.crop.get_pixel(x, y);
        [0, 1, 2].map(|c| pixel[c] as f32 / 255.0 - low[c])
    }

    /// The detail for the filled pixel `(x, y)`, which lies at `(u, v)` of the reduced size: what
    /// its four neighbours there copy, blended so its strength stays that of the photo.
    fn copied_detail(
        &self,
        sources: &[Option<(i32, i32)>],
        (x, y): (u32, u32),
        (u, v): (f32, f32),
    ) -> [f32; 3] {
        let (w, h) = self.size;
        let (u0, v0) = (u.floor(), v.floor());
        let (fu, fv) = (u - u0, v - v0);
        // Up to four different shifts, each with its weight and detail.
        let mut shifts = [((0u32, 0u32), 0.0f32, [0.0f32; 3]); 4];
        let mut count = 0;
        for (nu, nv, weight) in [
            (u0, v0, (1.0 - fu) * (1.0 - fv)),
            (u0 + 1.0, v0, fu * (1.0 - fv)),
            (u0, v0 + 1.0, (1.0 - fu) * fv),
            (u0 + 1.0, v0 + 1.0, fu * fv),
        ] {
            let nu = (nu as i32).clamp(0, w as i32 - 1);
            let nv = (nv as i32).clamp(0, h as i32 - 1);
            let Some((su, sv)) = sources[nv as usize * w + nu as usize] else {
                continue;
            };
            let from_x = x as i32 + ((su - nu) as f32 / self.scale.0).round() as i32;
            let from_y = y as i32 + ((sv - nv) as f32 / self.scale.1).round() as i32;
            let (Ok(from_x), Ok(from_y)) = (u32::try_from(from_x), u32::try_from(from_y)) else {
                continue;
            };
            let is_photo = |mask: &image::Luma<u8>| mask[0] == 0;
            if !self
                .mask
                .get_pixel_checked(from_x, from_y)
                .is_some_and(is_photo)
            {
                continue;
            }
            let from = (from_x, from_y);
            match shifts[..count].iter_mut().find(|shift| shift.0 == from) {
                Some(shift) => shift.1 += weight,
                None => {
                    shifts[count] = (from, weight, self.detail_at(from_x, from_y));
                    count += 1;
                }
            }
        }
        let shifts = &shifts[..count];
        let norm = shifts.iter().map(|s| s.1 * s.1).sum::<f32>().sqrt();
        if norm == 0.0 {
            return [0.0; 3];
        }
        [0, 1, 2].map(|c| shifts.iter().map(|s| s.1 * s.2[c]).sum::<f32>() / norm)
    }

    /// The crop with `generated` in the masked area.
    fn filled(&self, generated: &[[f32; 3]], sources: Option<&[Option<(i32, i32)>]>) -> RgbaImage {
        let (w, h) = self.size;
        let mut filled = self.crop.clone();
        filled
            .par_chunks_mut(self.crop.width() as usize * 4)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let (x, y) = (x as u32, y as u32);
                    let alpha = self.mask.get_pixel(x, y)[0] as f32 / 255.0;
                    if alpha == 0.0 {
                        continue;
                    }
                    let u = (x as f32 + 0.5) * self.scale.0 - 0.5;
                    let v = (y as f32 + 0.5) * self.scale.1 - 0.5;
                    let base = catmull_rom_sample(generated, w, h, u, v);
                    let detail = sources.map_or([0.0; 3], |sources| {
                        self.copied_detail(sources, (x, y), (u, v))
                    });
                    for c in 0..3 {
                        let value = (base[c] + detail[c]).clamp(0.0, 1.0) * 255.0;
                        pixel[c] = (value * alpha + pixel[c] as f32 * (1.0 - alpha)).round() as u8;
                    }
                }
            });
        filled
    }
}

/// Fills the masked area of `image`; returns the photo around it and where that lies.
pub fn run_lama_inpainting(
    image: &DynamicImage,
    mask: &GrayImage,
    session: &Mutex<Session>,
) -> Result<(RgbaImage, (u32, u32))> {
    let (min_x, max_x, min_y, max_y) = calculate_mask_bounds(mask).map_err(anyhow::Error::msg)?;
    let span = |min: usize, max: usize, limit: u32| {
        let padding = (((max - min + 1) as f32 * 1.5) as u32).max(128);
        let start = (min as u32).saturating_sub(padding);
        (start, (max as u32 + padding).min(limit - 1) - start + 1)
    };
    let (x0, width) = span(min_x, max_x, mask.width());
    let (y0, height) = span(min_y, max_y, mask.height());

    let surroundings = Surroundings::new(
        image.crop_imm(x0, y0, width, height).to_rgba8(),
        imageops::crop_imm(mask, x0, y0, width, height).to_image(),
    );
    let mut generated = surroundings.generate(session)?;
    let sources = surroundings.detail_sources(&generated);
    smooth_chroma(&mut generated, surroundings.size.0, surroundings.size.1);
    let filled = surroundings.filled(&generated, sources.as_deref());
    Ok((filled, (x0, y0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Luma, Rgba};

    #[test]
    fn chroma_noise_averages_out_while_luma_stays() {
        // Mid grey with a red/cyan speckle that leaves the luma unchanged, as LaMa's colour
        // noise does in a flat erased area.
        let (w, h) = (32, 32);
        let mut image: Vec<[f32; 3]> = (0..w * h)
            .map(|i| {
                let d = if (i * 7919) % 3 == 0 { 0.08 } else { -0.04 };
                let r = 0.5 + d;
                let gb = 0.5 - d * 0.2126 / (0.7152 + 0.0722);
                [r, gb, gb]
            })
            .collect();
        let luma_before: Vec<f32> = image.iter().map(|p| luma(p)).collect();
        smooth_chroma(&mut image, w, h);
        let centre = image[(h / 2) * w + w / 2];
        let spread = centre.iter().fold(0.0f32, |m, v| m.max((v - 0.5).abs()));
        assert!(spread < 0.01, "colour noise left: {centre:?}");
        for (p, before) in image.iter().zip(&luma_before) {
            assert!((luma(p) - before).abs() < 1e-3);
        }
    }

    /// A grainy photo larger than LaMa's size, its middle filled with flat grey: the grain comes
    /// back in the fill and the rest of the photo stays untouched.
    #[test]
    fn a_shrunk_fill_gets_the_photo_s_grain_back() {
        let (w, h) = (1100u32, 900u32);
        let grain = |x: u32, y: u32| {
            let noise = crate::retouch::noise::gaussian_noise(x, y) * 10.0;
            (128.0 + noise).clamp(0.0, 255.0) as u8
        };
        let crop = RgbaImage::from_fn(w, h, |x, y| {
            let v = grain(x, y);
            Rgba([v, v, v, 255])
        });
        let mask = GrayImage::from_fn(w, h, |x, y| {
            let inside = (450..650).contains(&x) && (350..550).contains(&y);
            Luma([inside as u8 * 255])
        });
        let surroundings = Surroundings::new(crop.clone(), mask.clone());
        let flat = vec![[128.0 / 255.0; 3]; surroundings.small.len()];
        let sources = surroundings.detail_sources(&flat);
        assert!(sources.is_some());

        let spread = |image: &RgbaImage| {
            let values: Vec<f32> = image
                .pixels()
                .zip(mask.iter())
                .filter(|(_, mask)| **mask > 0)
                .map(|(p, _)| p[0] as f32)
                .collect();
            let mean = values.iter().sum::<f32>() / values.len() as f32;
            let square = values.iter().map(|v| (v - mean).powi(2)).sum::<f32>();
            (square / values.len() as f32).sqrt()
        };
        let plain = surroundings.filled(&flat, None);
        let textured = surroundings.filled(&flat, sources.as_deref());
        assert!(spread(&plain) < 0.5, "{}", spread(&plain));
        assert!(
            spread(&textured) > 0.5 * spread(&crop),
            "{}",
            spread(&textured)
        );
        for ((before, after), mask) in crop.pixels().zip(textured.pixels()).zip(mask.iter()) {
            assert!(*mask > 0 || before == after);
        }
    }
}
