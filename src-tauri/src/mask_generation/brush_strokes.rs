//! Draws a Brush's strokes in tiles that are kept, so painting stays fast however long a stroke
//! gets and however many there are: an update redraws only the tiles its new points reach, and the
//! finished strokes are kept as one bitmap (`generate_brush_bitmap`).

use super::loop_fill::{Enclosed, ends_meet};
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

/// Distance between a building stroke's samples, as a part of the radius, and at least in pixels.
const SAMPLE_SPACING: f32 = 0.125;
const MIN_SAMPLE_SPACING: f32 = 0.5;
/// Entries of `BuildUp::strength`.
const STRENGTH_STEPS: usize = 2048;
/// The most one place of the brush covers, so that its logarithm stays finite; full in 8 bits.
const MAX_COVER: f32 = 1.0 - 1.0 / 512.0;

/// A short piece of a stroke's path, as its middle and its length in radii.
struct Sample {
    at: Segment,
    length: f32,
}

/// How a stroke builds up where its path comes back (`BrushLine::build_up`), as an airbrush does:
/// every piece of the path leaves a part of what it finds uncovered, more the longer the piece and
/// the nearer it is. One straight pass covers `flow` under its middle, a second one as much of
/// the rest. It depends on the path alone, not on the points it was recorded with or the render's
/// size.
struct BuildUp {
    flow: f32,
    samples: Vec<Sample>,
    /// The cover per radius of path, as `-ln(uncovered)`, by the squared distance in radii.
    strength: Vec<f32>,
}

impl BuildUp {
    fn new(points: &[(f32, f32)], radius: f32, feather: f32, flow: f32) -> Self {
        let absorbed = |distance: f32| {
            let fade = ((distance - (1.0 - feather)) / feather.max(1e-4)).clamp(0.0, 1.0);
            -(1.0 - (flow * (1.0 - smoothstep(fade))).min(MAX_COVER)).ln()
        };
        // What a straight pass through the middle gathers, to be `flow`.
        let steps = STRENGTH_STEPS as f32;
        let gathered = (0..STRENGTH_STEPS)
            .map(|i| absorbed((i as f32 + 0.5) / steps))
            .sum::<f32>()
            * 2.0
            / steps;
        let to_flow = absorbed(0.0) / gathered;
        Self {
            flow,
            samples: path_samples(points, radius),
            strength: (0..STRENGTH_STEPS)
                .map(|i| absorbed(((i as f32 + 0.5) / steps).sqrt()) * to_flow)
                .collect(),
        }
    }

    /// Raises `drawn`, the stroke in `tile` without Flow, to what it builds up to with it.
    fn build(
        &self,
        tile: Tile,
        samples: &[(&Sample, [std::ops::Range<u32>; 2])],
        radius: f32,
        drawn: &mut GrayImage,
    ) {
        let width = tile.width as usize;
        let to_steps = STRENGTH_STEPS as f32 / (radius * radius);
        let mut absorbed = vec![0.0_f32; width * tile.height as usize];
        for (sample, [columns, rows]) in samples {
            let x = sample.at.start.0 - tile.x as f32;
            let y = sample.at.start.1 - tile.y as f32;
            for j in rows.clone() {
                let off_y = j as f32 - y;
                let row = &mut absorbed[j as usize * width..][..width];
                for i in columns.clone() {
                    let off_x = i as f32 - x;
                    let step = ((off_x * off_x + off_y * off_y) * to_steps) as usize;
                    if let Some(strength) = self.strength.get(step) {
                        row[i as usize] += strength * sample.length;
                    }
                }
            }
        }
        for (value, absorbed) in drawn.iter_mut().zip(absorbed) {
            let once = f32::from(*value) / 255.0 * self.flow;
            *value = (once.max(1.0 - (-absorbed).exp()) * 255.0).round() as u8;
        }
    }
}

/// The line through `points` (render pixels) in pieces of about `SAMPLE_SPACING` radii. A stroke
/// that grows keeps all but its last piece.
fn path_samples(points: &[(f32, f32)], radius: f32) -> Vec<Sample> {
    let spacing = f64::from((radius * SAMPLE_SPACING).max(MIN_SAMPLE_SPACING));
    let sample = |start: (f32, f32), length: f64| Sample {
        at: Segment {
            start,
            delta: (0.0, 0.0),
        },
        length: (length / f64::from(radius)) as f32,
    };
    let mut samples = Vec::new();
    let mut travelled = 0.0_f64;
    let mut middle = spacing / 2.0;
    for pair in points.windows(2) {
        let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
        let length = f64::from(dx).hypot(f64::from(dy));
        while middle < travelled + length {
            let along = ((middle - travelled) / length) as f32;
            samples.push(sample(
                (pair[0].0 + dx * along, pair[0].1 + dy * along),
                spacing,
            ));
            middle += spacing;
        }
        travelled += length;
    }
    // The last piece ends where the path does.
    let rest = travelled - (middle - spacing / 2.0);
    match samples.last_mut() {
        Some(last) => last.length += (rest / f64::from(radius)) as f32,
        None => samples.extend(points.last().map(|&end| sample(end, travelled))),
    }
    samples
}

/// What `line` covers in a render of `size`, as its tiles that are not empty. `radius` is the
/// brush's in the render, which `scale` and `crop_offset` place on the photo. `build_up` is the
/// Flow of a stroke that builds up, which its tiles then contain. `smart` limits a smart stroke to
/// what looks like the photo under it.
pub(super) fn stroke_tiles(
    line: &BrushLine,
    size: (u32, u32),
    radius: f32,
    scale: f32,
    crop_offset: (f32, f32),
    build_up: Option<f32>,
    smart: Option<&SmartStroke>,
) -> Vec<(Tile, Arc<GrayImage>)> {
    if line.points.is_empty() || radius <= 0.0 {
        return Vec::new();
    }
    let mut points: Vec<(f32, f32)> = line
        .points
        .iter()
        .map(|p| {
            (
                p.x as f32 * scale - crop_offset.0,
                p.y as f32 * scale - crop_offset.1,
            )
        })
        .collect();
    let enclosed = line
        .fill_loops
        .then(|| Enclosed::new(&points, radius))
        .flatten();
    // The brush also covers the rest of the way to the start.
    if enclosed.is_some() && ends_meet(&points, radius) {
        points.push(points[0]);
    }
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
    let build_up = build_up
        .filter(|flow| *flow > 0.0)
        .map(|flow| BuildUp::new(&points, radius, feather, flow));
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
            let enclosed = enclosed.as_ref().and_then(|area| area.in_tile(tile));
            if near.is_empty() && enclosed.is_none() {
                return None;
            }
            enclosed.hash(&mut hasher);
            let build_up = build_up.as_ref().map(|build_up| {
                build_up.flow.to_bits().hash(&mut hasher);
                let mut near = Vec::new();
                for sample in &build_up.samples {
                    if let Some(reach) = sample.at.reach(tile, radius) {
                        sample.at.hash(&mut hasher);
                        sample.length.to_bits().hash(&mut hasher);
                        near.push((sample, reach));
                    }
                }
                (build_up, near)
            });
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
            if let Some((build_up, samples)) = &build_up {
                build_up.build(tile, samples, radius, &mut drawn);
            }
            if let Some(enclosed) = &enclosed {
                let flow = build_up.as_ref().map_or(1.0, |(build_up, _)| build_up.flow);
                let full = (flow * 255.0).round() as u8;
                for (value, _) in drawn
                    .iter_mut()
                    .zip(enclosed)
                    .filter(|(_, inside)| **inside)
                {
                    *value = (*value).max(full);
                }
            }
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

    /// A stroke of `points` with a brush of 100 that builds up or not, in a render at `scale`.
    fn soft(
        points: &[(f64, f64)],
        (feather, flow): (f32, f32),
        build_up: bool,
        scale: f32,
    ) -> GrayImage {
        let mut line = line(points, "brush");
        line["brushSize"] = json!(100.0);
        line["feather"] = json!(feather);
        line["flow"] = json!(flow);
        line["buildUp"] = json!(build_up);
        generate_brush_bitmap(
            &json!({ "lines": [line] }),
            (600.0 * scale) as u32,
            (400.0 * scale) as u32,
            scale,
            (0.0, 0.0),
            BRUSH_DEFAULT_FLOW,
            None,
        )
    }

    /// Left and right in one stroke, each pass `gap` below the last.
    fn sweep(passes: usize, gap: f64) -> Vec<(f64, f64)> {
        (0..passes)
            .flat_map(|pass| {
                let y = 120.0 + pass as f64 * gap;
                let ends = if pass % 2 == 0 {
                    [80.0, 520.0]
                } else {
                    [520.0, 80.0]
                };
                ends.map(|x| (x, y))
            })
            .collect()
    }

    #[test]
    fn one_pass_covers_flow_under_its_middle_and_each_further_pass_as_much_of_the_rest() {
        for feather in [0.0, 0.5, 1.0] {
            for flow in [10.0, 40.0, 90.0, 100.0] {
                for passes in [1, 2, 3] {
                    let drawn = soft(&sweep(passes, 0.0), (feather, flow), true, 1.0);
                    let expected =
                        255.0 * (1.0 - (1.0 - f64::from(flow) / 100.0).powi(passes as i32));
                    let value = f64::from(drawn.get_pixel(300, 120)[0]);
                    assert!(
                        (value - expected).abs() <= 3.0,
                        "feather {feather}, flow {flow}, {passes} passes: {value} for {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_soft_sweep_leaves_no_pale_bands() {
        // Passes one radius apart; between them the brush covers half.
        let points = sweep(4, 50.0);
        let before = soft(&points, (1.0, 100.0), false, 1.0);
        let now = soft(&points, (1.0, 100.0), true, 1.0);
        for y in [145, 195, 245] {
            assert!((120..=135).contains(&before.get_pixel(300, y)[0]));
            let value = now.get_pixel(300, y)[0];
            assert!(value > 230, "{value} at {y}");
        }
        assert!(now.iter().zip(before.iter()).all(|(now, old)| now >= old));
        // The brush's outline stays where it was.
        assert!(
            now.iter()
                .zip(before.iter())
                .all(|(now, old)| *now == 0 || *old > 0 || *now < 8)
        );
    }

    #[test]
    fn building_up_depends_on_the_path_alone() {
        let coarse = sweep(3, 30.0);
        let fine: Vec<(f64, f64)> = coarse
            .windows(2)
            .flat_map(|pair| {
                (0..90).map(|i| {
                    let t = f64::from(i) / 90.0;
                    (
                        pair[0].0 + (pair[1].0 - pair[0].0) * t,
                        pair[0].1 + (pair[1].1 - pair[0].1) * t,
                    )
                })
            })
            .chain(coarse.last().copied())
            .collect();
        for settings in [(1.0, 100.0), (0.5, 30.0)] {
            let drawn = soft(&coarse, settings, true, 1.0);
            assert!(largest_difference(&drawn, &soft(&fine, settings, true, 1.0)) <= 3);
            // An export at twice the preview's size covers the same.
            let double = soft(&coarse, settings, true, 2.0);
            let largest = drawn
                .enumerate_pixels()
                .map(|(x, y, value)| value[0].abs_diff(double.get_pixel(x * 2, y * 2)[0]))
                .max();
            assert!(largest <= Some(3), "{largest:?}");
        }
        // A click covers what it did.
        let click = [(300.0, 200.0)];
        assert!(
            largest_difference(
                &soft(&click, (0.5, 30.0), true, 1.0),
                &soft(&click, (0.5, 30.0), false, 1.0)
            ) <= 1
        );
    }

    /// Part of a circle of radius 140 around (300, 200), from the right, as a stroke of a brush of
    /// 40 that fills its loops or not.
    fn ring(turns: f64, feather: f32, flow: f32, fill_loops: bool) -> Value {
        let points: Vec<(f64, f64)> = (0..=100)
            .map(|i| {
                let angle = turns * std::f64::consts::TAU * f64::from(i) / 100.0;
                (300.0 + 140.0 * angle.cos(), 200.0 + 140.0 * angle.sin())
            })
            .collect();
        let mut line = line(&points, "brush");
        line["brushSize"] = json!(40.0);
        line["feather"] = json!(feather);
        line["flow"] = json!(flow);
        line["buildUp"] = json!(true);
        line["fillLoops"] = json!(fill_loops);
        line
    }

    fn draw_at(lines: &[Value], scale: f32) -> GrayImage {
        generate_brush_bitmap(
            &json!({ "lines": lines }),
            (600.0 * scale) as u32,
            (400.0 * scale) as u32,
            scale,
            (0.0, 0.0),
            BRUSH_DEFAULT_FLOW,
            None,
        )
    }

    #[test]
    fn a_closed_loop_covers_its_inside_and_an_open_one_does_not() {
        for feather in [0.0, 1.0] {
            for scale in [0.5, 1.0, 2.0] {
                // A full circle, one that stops a little short, and one that overshoots.
                for turns in [1.0, 0.97, 1.1] {
                    let plain = draw_at(&[ring(turns, feather, 100.0, false)], scale);
                    let filled = draw_at(&[ring(turns, feather, 100.0, true)], scale);
                    for (x, y, value) in filled.enumerate_pixels() {
                        let (px, py) = (f64::from(x), f64::from(y));
                        let scale = f64::from(scale);
                        let from_middle = (px / scale - 300.0).hypot(py / scale - 200.0);
                        let old = plain.get_pixel(x, y)[0];
                        if from_middle < 137.0 {
                            assert!(
                                value[0] >= 240,
                                "{turns} {feather} {scale}: {value:?} at {x}, {y}"
                            );
                        }
                        // Nothing is added outside the ring, but where the join is painted.
                        let at_join =
                            (px / scale - 440.0).abs() < 40.0 && (py / scale - 200.0).abs() < 60.0;
                        if from_middle > 143.0 && !at_join {
                            assert!(value[0].abs_diff(old) <= 2, "{turns}: {x}, {y}");
                        }
                    }
                }
                let open = [0.8, 0.9].map(|turns| {
                    let filled = draw_at(&[ring(turns, feather, 100.0, true)], scale);
                    (
                        filled,
                        draw_at(&[ring(turns, feather, 100.0, false)], scale),
                    )
                });
                assert!(open.iter().all(|(filled, plain)| filled == plain));
            }
        }
    }

    /// What filling loops adds to one update while a stroke is painted on a 2560 × 1707 preview.
    /// Run with `cargo test --lib -- --ignored --nocapture loop_fill_timing`.
    #[test]
    #[ignore = "measures time"]
    fn loop_fill_timing() {
        for radius in [5.0_f32, 20.0, 80.0] {
            let sweeps: Vec<(f32, f32)> = (0..40)
                .flat_map(|pass| {
                    let y = 100.0 + pass as f32 * 1.5 * radius.min(25.0);
                    (0..=100).map(move |i| {
                        let along = if pass % 2 == 0 { i } else { 100 - i };
                        (100.0 + along as f32 * 23.0, y)
                    })
                })
                .collect();
            let circle: Vec<(f32, f32)> = (0..=300)
                .map(|i| {
                    let angle = i as f32 / 300.0 * std::f32::consts::TAU;
                    (1280.0 + 800.0 * angle.cos(), 850.0 + 800.0 * angle.sin())
                })
                .collect();
            for (name, points) in [("sweeps", sweeps), ("circle", circle)] {
                let start = std::time::Instant::now();
                let found = super::Enclosed::new(&points, radius).is_some();
                println!("radius {radius}, {name}: {:?}, {found}", start.elapsed());
            }
        }
    }

    #[test]
    fn a_filled_loop_has_the_strokes_flow_and_the_eraser_clears_it() {
        let half = draw_at(&[ring(1.0, 0.5, 50.0, true)], 1.0);
        assert!(half.get_pixel(300, 200)[0].abs_diff(128) <= 1);

        let cover = json!({ "tool": "brush", "brushSize": 900.0, "feather": 0.0,
            "points": [{ "x": 300.0, "y": 200.0 }] });
        let mut eraser = ring(1.0, 0.5, 100.0, true);
        eraser["tool"] = json!("eraser");
        let erased = draw_at(&[cover, eraser], 1.0);
        assert_eq!(erased.get_pixel(300, 200)[0], 0);
        assert_eq!(erased.get_pixel(300, 20)[0], 255);
    }

    #[test]
    fn close_soft_passes_fill_evenly() {
        // Passes 1.6 radii apart: the paint touches, so what lies between is enclosed.
        let mut line = line(&sweep(4, 32.0), "brush");
        line["brushSize"] = json!(40.0);
        line["feather"] = json!(1.0);
        line["fillLoops"] = json!(true);
        let drawn = draw_at(&[line], 1.0);
        for x in 120..480 {
            for y in 122..214 {
                assert!(drawn.get_pixel(x, y)[0] >= 240, "{x}, {y}");
            }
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
