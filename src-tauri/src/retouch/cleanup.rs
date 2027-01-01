//! Live Clone and Heal: the edit keeps its painted area and where it copies from, and the
//! pixels are made from the photo as it is rendered (`RETOUCH_PLAN.md`, phase 3).

use super::membrane::harmonic_fill;
use crate::merge::fork_compat::{srgb_decode, srgb_encode};
use image::GrayImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How far around a pixel Heal averages the difference between the area's surroundings and
/// the source's, so noise at the edge does not run into the area as streaks.
const EDGE_RADIUS: i64 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepairKind {
    /// Copies the source.
    Clone,
    /// Copies the source's detail and takes colour and brightness from around the area.
    Heal,
}

/// What a live edit's `patchData` holds besides its mask and the mask's place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRepair {
    #[serde(rename = "live")]
    pub kind: RepairKind,
    /// From a painted pixel to the one it copies, in the decoded photo's pixels.
    pub source_dx: i32,
    pub source_dy: i32,
    /// Whether the photo decodes to linear light (RAW).
    pub is_linear: bool,
}

/// A repair with its painted area, which lies at `offset` in the photo.
pub struct PlacedRepair {
    pub repair: LiveRepair,
    pub mask: GrayImage,
    pub offset: (u32, u32),
}

/// The photo an edit draws on, as rendered up to that edit.
#[derive(Clone, Copy)]
pub struct Canvas<'a> {
    pub pixels: &'a [f32],
    pub channels: usize,
    pub size: (u32, u32),
}

impl Canvas<'_> {
    /// The colour at `x`, `y`, or at the nearest pixel of the photo.
    pub fn rgb(&self, x: i64, y: i64) -> [f32; 3] {
        let (width, height) = (self.size.0 as i64, self.size.1 as i64);
        let (x, y) = (x.clamp(0, width - 1), y.clamp(0, height - 1));
        let start = (y * width + x) as usize * self.channels;
        [
            self.pixels[start],
            self.pixels[start + 1],
            self.pixels[start + 2],
        ]
    }

    fn contains(&self, x: i64, y: i64) -> bool {
        (0..self.size.0 as i64).contains(&x) && (0..self.size.1 as i64).contains(&y)
    }
}

impl LiveRepair {
    /// `None` for an edit that stores its pixels.
    pub fn from_patch_data(patch_data: &Value) -> Option<Self> {
        patch_data.get("live")?;
        Self::deserialize(patch_data).ok()
    }

    /// The same repair on a photo `scale` times the decoded size.
    pub fn scaled(self, scale: f32) -> Self {
        let scaled = |offset: i32| (offset as f32 * scale).round() as i32;
        Self {
            source_dx: scaled(self.source_dx),
            source_dy: scaled(self.source_dy),
            ..self
        }
    }

    /// The RGB pixels for the area under `mask`, which lies at `offset` in the photo; outside
    /// the painted area they mean nothing.
    pub fn render(&self, canvas: Canvas, mask: &GrayImage, offset: (u32, u32)) -> Vec<[f32; 3]> {
        match self.kind {
            RepairKind::Clone => self.copied(canvas, mask, offset),
            RepairKind::Heal => self.healed(canvas, mask, offset),
        }
    }

    fn source(&self, canvas: Canvas, x: i64, y: i64) -> [f32; 3] {
        canvas.rgb(x + self.source_dx as i64, y + self.source_dy as i64)
    }

    fn copied(&self, canvas: Canvas, mask: &GrayImage, offset: (u32, u32)) -> Vec<[f32; 3]> {
        per_pixel(mask.dimensions(), |x, y| {
            self.source(canvas, x + offset.0 as i64, y + offset.1 as i64)
        })
    }

    /// The source plus a smooth correction that makes it meet the area's surroundings, in
    /// display brightness, so a correction counts the same in shadows and highlights.
    fn healed(&self, canvas: Canvas, mask: &GrayImage, offset: (u32, u32)) -> Vec<[f32; 3]> {
        let encode = |rgb: [f32; 3]| match self.is_linear {
            true => rgb.map(srgb_encode),
            false => rgb,
        };
        let is_painted = |x: i64, y: i64| {
            (0..mask.width() as i64).contains(&x)
                && (0..mask.height() as i64).contains(&y)
                && mask.get_pixel(x as u32, y as u32)[0] > 0
        };
        let in_photo = |x: i64, y: i64| (x + offset.0 as i64, y + offset.1 as i64);
        let is_outside = |x: i64, y: i64| {
            let (photo_x, photo_y) = in_photo(x, y);
            !is_painted(x, y) && canvas.contains(photo_x, photo_y)
        };
        let difference = |x: i64, y: i64| {
            let (x, y) = in_photo(x, y);
            let (target, source) = (encode(canvas.rgb(x, y)), encode(self.source(canvas, x, y)));
            std::array::from_fn::<f32, 3, _>(|c| target[c] - source[c])
        };

        // One pixel more on each side than the mask, for the pixels around the area.
        let size = (mask.width() + 2, mask.height() + 2);
        let edge = per_pixel(size, |x, y| {
            let (x, y) = (x - 1, y - 1);
            let is_edge = is_outside(x, y)
                && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|(dx, dy)| is_painted(x + dx, y + dy));
            is_edge.then(|| {
                let mut sum = [0.0; 3];
                let mut count = 0.0;
                for near_y in y - EDGE_RADIUS..=y + EDGE_RADIUS {
                    for near_x in x - EDGE_RADIUS..=x + EDGE_RADIUS {
                        if is_outside(near_x, near_y) {
                            let value = difference(near_x, near_y);
                            sum = std::array::from_fn(|c| sum[c] + value[c]);
                            count += 1.0;
                        }
                    }
                }
                sum.map(|value| value / count)
            })
        });
        let known: Vec<bool> = edge.iter().map(Option::is_some).collect();
        let mut correction: Vec<f32> = edge
            .iter()
            .flat_map(|value| value.unwrap_or_default())
            .collect();
        harmonic_fill(
            &mut correction,
            3,
            &known,
            (size.0 as usize, size.1 as usize),
        );

        per_pixel(mask.dimensions(), |x, y| {
            if !is_painted(x, y) {
                return [0.0; 3];
            }
            let (photo_x, photo_y) = in_photo(x, y);
            let source = encode(self.source(canvas, photo_x, photo_y));
            let start = ((y + 1) * size.0 as i64 + x + 1) as usize * 3;
            std::array::from_fn(|c| {
                let value = (source[c] + correction[start + c]).max(0.0);
                match self.is_linear {
                    true => srgb_decode(value),
                    false => value,
                }
            })
        })
    }
}

/// `value` of every pixel of an area of `size`, row by row.
fn per_pixel<T: Send>((width, height): (u32, u32), value: impl Fn(i64, i64) -> T + Sync) -> Vec<T> {
    (0..width as usize * height as usize)
        .into_par_iter()
        .with_min_len(width.max(1) as usize)
        .map(|i| value((i % width as usize) as i64, (i / width as usize) as i64))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    const SIZE: (u32, u32) = (160, 120);
    const AREA: (u32, u32) = (40, 30);

    fn canvas(pixels: &[f32]) -> Canvas<'_> {
        Canvas {
            pixels,
            channels: 3,
            size: SIZE,
        }
    }

    fn photo(value: impl Fn(u32, u32) -> f32) -> Vec<f32> {
        (0..SIZE.0 * SIZE.1)
            .flat_map(|i| [value(i % SIZE.0, i / SIZE.0); 3])
            .collect()
    }

    fn repair(kind: RepairKind, source_dx: i32, is_linear: bool) -> LiveRepair {
        LiveRepair {
            kind,
            source_dx,
            source_dy: 0,
            is_linear,
        }
    }

    fn painted() -> GrayImage {
        GrayImage::from_pixel(AREA.0, AREA.1, Luma([255]))
    }

    #[test]
    fn a_clone_copies_the_source_exactly_also_above_white() {
        let pixels = photo(|x, y| (x * 7 + y * 3) as f32 / 100.0 - 0.5);
        let cloned =
            repair(RepairKind::Clone, 60, true).render(canvas(&pixels), &painted(), (10, 20));
        assert_eq!(cloned[0], canvas(&pixels).rgb(70, 20));
        assert_eq!(
            cloned[(5 * AREA.0 + 9) as usize],
            canvas(&pixels).rgb(79, 25)
        );
        assert!(cloned.iter().any(|rgb| rgb[0] > 1.0));
    }

    #[test]
    fn a_source_outside_the_photo_takes_the_nearest_pixel() {
        let pixels = photo(|x, _| x as f32);
        let cloned =
            repair(RepairKind::Clone, 500, false).render(canvas(&pixels), &painted(), (10, 20));
        assert!(cloned.iter().all(|rgb| rgb[0] == (SIZE.0 - 1) as f32));
    }

    /// The source is darker than the target's ramp; healed, its detail lies on that ramp.
    #[test]
    fn a_heal_takes_brightness_from_around_the_area() {
        for is_linear in [false, true] {
            let store = |value: f32| if is_linear { srgb_decode(value) } else { value };
            let detail = |x: u32| if x.is_multiple_of(2) { 0.02 } else { -0.02 };
            let ramp = |y: u32| 0.5 + y as f32 * 0.003;
            let pixels = photo(|x, y| {
                store(if x < 80 {
                    let in_area = (10..50).contains(&x) && (40..70).contains(&y);
                    if in_area { 0.0 } else { ramp(y) + detail(x) }
                } else {
                    0.2 + detail(x)
                })
            });
            let healed = repair(RepairKind::Heal, 90, is_linear).render(
                canvas(&pixels),
                &painted(),
                (10, 40),
            );
            for (i, rgb) in healed.iter().enumerate() {
                let (x, y) = (i as u32 % AREA.0 + 10, i as u32 / AREA.0 + 40);
                let expected = ramp(y) + detail(x);
                let value = if is_linear {
                    srgb_encode(rgb[0])
                } else {
                    rgb[0]
                };
                assert!(
                    (value - expected).abs() < 0.012,
                    "{x},{y}: {value} instead of {expected}"
                );
            }
        }
    }

    #[test]
    fn a_heal_over_the_whole_photo_is_the_source() {
        let pixels = photo(|x, y| (x + y) as f32 / 300.0);
        let mask = GrayImage::from_pixel(SIZE.0, SIZE.1, Luma([255]));
        let healed = repair(RepairKind::Heal, 20, false).render(canvas(&pixels), &mask, (0, 0));
        assert_eq!(healed[0], canvas(&pixels).rgb(20, 0));
    }

    #[test]
    fn stored_data_is_read_back_and_stored_pixels_are_not_live() {
        let live = repair(RepairKind::Heal, -12, true);
        let stored = serde_json::to_value(live).unwrap();
        assert_eq!(stored["live"], "heal");
        assert_eq!(LiveRepair::from_patch_data(&stored), Some(live));
        let pixels = serde_json::json!({ "color": "abc", "mask": "def" });
        assert_eq!(LiveRepair::from_patch_data(&pixels), None);
        assert_eq!(live.scaled(0.5).source_dx, -6);
    }

    /// `cargo test --release heal_timing -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn heal_timing() {
        let size = (6000u32, 4000u32);
        let pixels: Vec<f32> = (0..size.0 as usize * size.1 as usize * 3)
            .map(|i| (i % 977) as f32 / 977.0)
            .collect();
        let canvas = Canvas {
            pixels: &pixels,
            channels: 3,
            size,
        };
        for side in [100, 400, 1000, 2000] {
            let mask = GrayImage::from_pixel(side, side, Luma([255]));
            for kind in [RepairKind::Clone, RepairKind::Heal] {
                let started = std::time::Instant::now();
                let pixels = repair(kind, 2500, true).render(canvas, &mask, (500, 500));
                println!("{side} px {kind:?}: {:?}", started.elapsed());
                assert_eq!(pixels.len(), side as usize * side as usize);
            }
        }
    }
}
