//! Draws a Brush's strokes in tiles that are kept, so painting stays fast however long a stroke
//! gets and however many there are: an update redraws only the tiles its new points reach, and the
//! finished strokes are kept as one bitmap (`generate_brush_bitmap`).

use super::smart_brush::SmartStroke;
use super::{BitmapCache, BrushLine, smoothstep};
use image::GrayImage;
use rayon::prelude::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

/// Side of a tile in render pixels.
const TILE_SIZE: u32 = 128;
/// About 15 full 2560 × 1707 previews.
const STROKE_CACHE_BUDGET: usize = 64 << 20;

static STROKE_CACHE: LazyLock<Mutex<BitmapCache>> =
    LazyLock::new(|| Mutex::new(BitmapCache::new(STROKE_CACHE_BUDGET)));

/// Tiles of strokes, and finished strokes drawn together.
pub(super) fn stroke_cache() -> MutexGuard<'static, BitmapCache> {
    STROKE_CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A rectangle of the render, in its pixels.
#[derive(Clone, Copy, Hash)]
pub(super) struct Tile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The line between two of a stroke's points, in render pixels; a lone point has no length.
struct Segment {
    start: (f32, f32),
    delta: (f32, f32),
}

impl Segment {
    fn hash(&self, hasher: &mut DefaultHasher) {
        for value in [self.start.0, self.start.1, self.delta.0, self.delta.1] {
            value.to_bits().hash(hasher);
        }
    }

    /// The pixels of `tile` (its own columns and rows) that may be within `radius`, if any.
    fn reach(&self, tile: Tile, radius: f32) -> Option<[std::ops::Range<u32>; 2]> {
        let along = |start: f32, delta: f32, origin: u32, len: u32| {
            let low = start.min(start + delta) - radius - origin as f32;
            let high = start.max(start + delta) + radius - origin as f32;
            low.floor().max(0.0) as u32..((high.ceil() + 1.0).max(0.0) as u32).min(len)
        };
        let columns = along(self.start.0, self.delta.0, tile.x, tile.width);
        let rows = along(self.start.1, self.delta.1, tile.y, tile.height);
        (!columns.is_empty() && !rows.is_empty()).then_some([columns, rows])
    }
}

/// What `line` covers in a render of `size`, as its tiles that are not empty. `radius` is the
/// brush's in the render, which `scale` and `crop_offset` place on the photo. `smart` limits a
/// smart stroke to what looks like the photo under it.
pub(super) fn stroke_tiles(
    line: &BrushLine,
    size: (u32, u32),
    radius: f32,
    scale: f32,
    crop_offset: (f32, f32),
    smart: Option<&SmartStroke>,
) -> Vec<(Tile, Arc<GrayImage>)> {
    if line.points.is_empty() || radius <= 0.0 {
        return Vec::new();
    }
    let points: Vec<(f32, f32)> = line
        .points
        .iter()
        .map(|p| {
            (
                p.x as f32 * scale - crop_offset.0,
                p.y as f32 * scale - crop_offset.1,
            )
        })
        .collect();
    let segments: Vec<Segment> = if let [start] = points[..] {
        vec![Segment {
            start,
            delta: (0.0, 0.0),
        }]
    } else {
        points
            .windows(2)
            .map(|pair| Segment {
                start: pair[0],
                delta: (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1),
            })
            .collect()
    };

    let origins: Vec<(u32, u32)> = (0..size.1)
        .step_by(TILE_SIZE as usize)
        .flat_map(|y| (0..size.0).step_by(TILE_SIZE as usize).map(move |x| (x, y)))
        .collect();
    let feather = line.feather.clamp(0.0, 1.0);
    origins
        .into_par_iter()
        .filter_map(|(x, y)| {
            let tile = Tile {
                x,
                y,
                width: TILE_SIZE.min(size.0 - x),
                height: TILE_SIZE.min(size.1 - y),
            };
            let mut hasher = DefaultHasher::new();
            tile.hash(&mut hasher);
            radius.to_bits().hash(&mut hasher);
            feather.to_bits().hash(&mut hasher);
            let mut near = Vec::new();
            for segment in &segments {
                if let Some(reach) = segment.reach(tile, radius) {
                    segment.hash(&mut hasher);
                    near.push((segment, reach));
                }
            }
            if near.is_empty() {
                return None;
            }
            let area = match smart {
                Some(stroke) => {
                    let area = stroke.area(tile)?;
                    stroke.hash_area(&area, &mut hasher);
                    Some((stroke, area))
                }
                None => None,
            };

            let key = hasher.finish();
            if let Some(drawn) = stroke_cache().get(key) {
                return Some((tile, drawn));
            }
            let mut drawn = draw_tile(tile, &near, radius, feather);
            if let Some((stroke, area)) = area {
                stroke.keep_similar(&area, tile, &mut drawn);
            }
            let drawn = Arc::new(drawn);
            stroke_cache().insert(key, Arc::clone(&drawn));
            Some((tile, drawn))
        })
        .collect()
}

/// The part of a plain stroke in `tile`: full up to the feather, then fading out to `radius` from
/// the nearest segment.
fn draw_tile(
    tile: Tile,
    segments: &[(&Segment, [std::ops::Range<u32>; 2])],
    radius: f32,
    feather: f32,
) -> GrayImage {
    let width = tile.width as usize;
    let mut nearest_sq = vec![f32::INFINITY; width * tile.height as usize];
    for (segment, [columns, rows]) in segments {
        let (dx, dy) = segment.delta;
        let length_sq = dx * dx + dy * dy;
        let inverse_length_sq = if length_sq < 0.0001 {
            0.0
        } else {
            1.0 / length_sq
        };
        let start_x = segment.start.0 - tile.x as f32;
        let start_y = segment.start.1 - tile.y as f32;
        for y in rows.clone() {
            let from_y = y as f32 - start_y;
            let row = &mut nearest_sq[y as usize * width..][..width];
            for x in columns.clone() {
                let from_x = x as f32 - start_x;
                let t = ((from_x * dx + from_y * dy) * inverse_length_sq).clamp(0.0, 1.0);
                let (off_x, off_y) = (from_x - t * dx, from_y - t * dy);
                let nearest = &mut row[x as usize];
                *nearest = nearest.min(off_x * off_x + off_y * off_y);
            }
        }
    }

    let inner_radius = radius * (1.0 - feather);
    let feather_range = (radius - inner_radius).max(0.01);
    let mut drawn = GrayImage::new(tile.width, tile.height);
    for (value, distance_sq) in drawn.iter_mut().zip(nearest_sq) {
        if distance_sq <= inner_radius * inner_radius {
            *value = 255;
        } else if distance_sq <= radius * radius {
            let t = ((distance_sq.sqrt() - inner_radius) / feather_range).clamp(0.0, 1.0);
            *value = ((1.0 - smoothstep(t)) * 255.0).round() as u8;
        }
    }
    drawn
}

/// Changes every value of `mask` that `tiles` cover, as `value(current, coverage)` says.
pub(super) fn paint_tiles(
    mask: &mut GrayImage,
    tiles: &[(Tile, Arc<GrayImage>)],
    value: impl Fn(u8, u8) -> u8 + Sync,
) {
    let width = mask.width().max(1) as usize;
    mask.par_chunks_mut(width * TILE_SIZE as usize)
        .enumerate()
        .for_each(|(band, rows)| {
            for (tile, drawn) in tiles {
                if (tile.y / TILE_SIZE) as usize != band {
                    continue;
                }
                let covered = drawn.chunks_exact(tile.width as usize);
                for (row, covered) in rows.chunks_exact_mut(width).zip(covered) {
                    let row = &mut row[tile.x as usize..][..tile.width as usize];
                    for (current, &coverage) in row.iter_mut().zip(covered) {
                        if coverage > 0 {
                            *current = value(*current, coverage);
                        }
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::super::{BRUSH_DEFAULT_FLOW, generate_brush_bitmap, smoothstep};
    use image::GrayImage;
    use serde_json::{Value, json};

    const WIDTH: u32 = 420;
    const HEIGHT: u32 = 300;
    const SCALE: f32 = 0.7;
    const CROP: (f32, f32) = (13.5, 7.25);

    fn curve(count: usize) -> Vec<(f64, f64)> {
        (0..count)
            .map(|i| {
                let t = i as f64 / 40.0;
                (60.0 + 500.0 * t, 220.0 + 160.0 * (t * 9.0).sin())
            })
            .collect()
    }

    fn line(points: &[(f64, f64)], tool: &str) -> Value {
        let points: Vec<Value> = points
            .iter()
            .map(|(x, y)| json!({ "x": x, "y": y }))
            .collect();
        json!({ "tool": tool, "brushSize": 90.0, "feather": 0.6, "points": points })
    }

    fn draw(lines: &[Value]) -> GrayImage {
        let params = json!({ "lines": lines });
        generate_brush_bitmap(
            &params,
            WIDTH,
            HEIGHT,
            SCALE,
            CROP,
            BRUSH_DEFAULT_FLOW,
            None,
        )
    }

    /// The stroke by its definition: per pixel, the distance to the nearest part of the line.
    fn by_definition(points: &[(f64, f64)]) -> GrayImage {
        let place = |(x, y): (f64, f64)| {
            (
                x * f64::from(SCALE) - f64::from(CROP.0),
                y * f64::from(SCALE) - f64::from(CROP.1),
            )
        };
        let radius = 45.0 * f64::from(SCALE);
        let inner = radius * 0.4;
        GrayImage::from_fn(WIDTH, HEIGHT, |x, y| {
            let (x, y) = (f64::from(x), f64::from(y));
            let nearest = (0..points.len())
                .map(|i| {
                    let (ax, ay) = place(points[i]);
                    let (bx, by) = place(points[(i + 1).min(points.len() - 1)]);
                    let (dx, dy) = (bx - ax, by - ay);
                    let length_sq = dx * dx + dy * dy;
                    let t = if length_sq > 0.0 {
                        (((x - ax) * dx + (y - ay) * dy) / length_sq).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    (x - ax - t * dx).hypot(y - ay - t * dy)
                })
                .fold(f64::MAX, f64::min);
            let t = ((nearest - inner) / (radius - inner)).clamp(0.0, 1.0);
            image::Luma([((1.0 - smoothstep(t as f32)) * 255.0).round() as u8])
        })
    }

    fn largest_difference(a: &GrayImage, b: &GrayImage) -> u8 {
        a.iter()
            .zip(b.iter())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap()
    }

    #[test]
    fn a_growing_stroke_matches_its_definition_at_every_length() {
        for count in [1, 2, 5, 20, 41] {
            let points = curve(count);
            let drawn = draw(&[line(&points, "brush")]);
            assert!(
                largest_difference(&drawn, &by_definition(&points)) <= 1,
                "{count} points"
            );
        }
    }

    #[test]
    fn finished_strokes_kept_together_draw_as_stroke_by_stroke() {
        let strokes = [
            line(&curve(41), "brush"),
            line(&curve(12), "eraser"),
            line(&[(300.0, 200.0)], "brush"),
        ];
        // Painted one after another, as in the editor, against the definition of each stroke.
        let mut expected = GrayImage::new(WIDTH, HEIGHT);
        let covered = [curve(41), curve(12), vec![(300.0, 200.0)]];
        for (count, points) in covered.iter().enumerate() {
            let drawn = draw(&strokes[..=count]);
            for (value, cover) in expected.iter_mut().zip(by_definition(points).iter()) {
                let (current, cover) = (f32::from(*value) / 255.0, f32::from(*cover) / 255.0);
                let next = if count == 1 {
                    current * (1.0 - cover)
                } else {
                    current + cover * (1.0 - current)
                };
                *value = (next * 255.0).round() as u8;
            }
            assert!(largest_difference(&drawn, &expected) <= 2, "stroke {count}");
            // Undo and redo find the kept strokes again.
            assert_eq!(draw(&strokes[..=count]), drawn);
        }
    }
}
