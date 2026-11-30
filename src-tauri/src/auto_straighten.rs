//! Auto Straighten: levels a photo by its fine crop angle (`rotation`), as the
//! Crop panel's angle slider does, from the straight lines it finds.
//!
//! The detector is upstream's (`auto_straighten.rs`, RapidRAW PR #1845):
//! line segments from `lsdetect` (LSD), the near-horizontal and near-vertical
//! ones that agree on a vanishing point far outside the frame (darktable's
//! consensus), and one rotation fitted to them. Fork addition: a lone long
//! line, such as a sea horizon, levels the photo when no family of lines is
//! found (upstream needs three lines).
//!
//! It looks at the photo as the crop sees it: lens-corrected, through the
//! Transform warp, turned and flipped; the fine angle comes after those
//! (`render_source.rs`). The result replaces the angle, so running it again
//! gives the same angle. Auto Geometry (`geometry_analysis.rs`) is separate.

use image::{DynamicImage, GrayImage};
use nalgebra::Vector3;
use serde_json::{Value, json};

use crate::AppState;
use crate::image_processing::{
    Crop, apply_coarse_rotation, apply_flip, apply_geometry_warp, build_full_source_image,
    downscale_f32_image,
};

/// Longest side of the image the lines are found on.
const ANALYSIS_MAX_DIM: u32 = 1024;
const LSD_SCALE: f64 = 0.8;
const MAX_AXIS_DEVIATION_DEGREES: f64 = 30.0;
const MIN_SEGMENT_LENGTH_FRACTION: f64 = 0.02;
const MIN_VANISHING_DISTANCE: f64 = 5.0;
const MIN_CLASS_LINES: usize = 3;
const MIN_CLASS_LENGTH_FRACTION: f64 = 0.25;
/// Upstream's limit: a larger angle is more likely a misreading than a tilt.
const MAX_ROTATION_DEGREES: f64 = 10.0;
const MAX_CANDIDATE_LINES: usize = 60;
const TUNING_ROUNDS: usize = 5;
const ELIMINATION_RATIO: f64 = 0.6;
const NEAR_ZERO: f64 = 1e-12;
/// A lone line must span this much of the width (fork addition).
const LONE_LINE_MIN_FRACTION: f64 = 0.5;
/// Pieces of one line, split where something crosses it, lie this close to
/// it, in analysis pixels.
const LONE_LINE_TOLERANCE: f64 = 2.0;

struct LineSegment {
    /// The line through the segment, scaled so its dot product with a point
    /// `(x, y, 1)` is the point's distance from it in pixels.
    line: Vector3<f64>,
    start: Vector3<f64>,
    end: Vector3<f64>,
    /// Angle from its axis in degrees.
    deviation: f64,
    length: f64,
    vertical: bool,
}

fn detect_segments(gray: &GrayImage) -> Vec<LineSegment> {
    let (width, height) = gray.dimensions();
    let min_length = width.max(height) as f64 * MIN_SEGMENT_LENGTH_FRACTION;
    lsdetect::detect(gray.as_raw(), width as usize, height as usize, LSD_SCALE)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|segment| {
            let length = segment.length();
            if length < min_length {
                return None;
            }
            let angle = segment.angle();
            let (vertical, deviation) = if angle.abs() <= MAX_AXIS_DEVIATION_DEGREES {
                (false, angle)
            } else if angle.abs() >= 90.0 - MAX_AXIS_DEVIATION_DEGREES {
                (true, angle - 90.0 * angle.signum())
            } else {
                return None;
            };
            let start = Vector3::new(segment.x1, segment.y1, 1.0);
            let end = Vector3::new(segment.x2, segment.y2, 1.0);
            let line = start.cross(&end);
            let norm = line.x.hypot(line.y);
            (norm > f64::EPSILON).then(|| LineSegment {
                line: line / norm,
                start,
                end,
                deviation,
                length,
                vertical,
            })
        })
        .collect()
}

/// Where two lines meet, unless it is inside the frame (receding lines, not
/// tilt) or they are the same line.
fn vanishing_point(
    a: &LineSegment,
    b: &LineSegment,
    width: f64,
    height: f64,
) -> Option<Vector3<f64>> {
    let point = a.line.cross(&b.line);
    if point.iter().all(|component| component.abs() < NEAR_ZERO) {
        return None;
    }
    if point.z.abs() > NEAR_ZERO {
        let (x, y) = (point.x / point.z, point.y / point.z);
        if (0.0..=width).contains(&x) && (0.0..=height).contains(&y) {
            return None;
        }
    }
    Some(point.normalize())
}

fn candidate_points(
    lines: &[&LineSegment],
    width: f64,
    height: f64,
) -> Vec<(usize, usize, Vector3<f64>)> {
    let mut longest: Vec<usize> = (0..lines.len()).collect();
    longest.sort_by(|&a, &b| lines[b].length.total_cmp(&lines[a].length));
    longest.truncate(MAX_CANDIDATE_LINES);
    longest
        .iter()
        .enumerate()
        .flat_map(|(n, &i)| longest[n + 1..].iter().map(move |&j| (i, j)))
        .filter_map(|(i, j)| {
            vanishing_point(lines[i], lines[j], width, height).map(|point| (i, j, point))
        })
        .collect()
}

/// The lines that share the best-supported vanishing point, and that point.
fn vanishing_consensus(
    lines: &[&LineSegment],
    width: f64,
    height: f64,
) -> (Vec<bool>, Option<Vector3<f64>>) {
    let count = lines.len();
    let candidates = candidate_points(lines, width, height);
    if count < MIN_CLASS_LINES || candidates.is_empty() {
        return (vec![false; count], None);
    }
    let total_length: f64 = lines.iter().map(|line| line.length).sum();
    let mut epsilon = 1e-2f64;
    let mut step = 1.0f64;

    for _ in 0..TUNING_ROUNDS {
        let eliminated: usize = candidates
            .iter()
            .map(|(i, j, point)| {
                (0..count)
                    .filter(|&k| k != *i && k != *j && point.dot(&lines[k].line).abs() >= epsilon)
                    .count()
            })
            .sum();
        let ratio = eliminated as f64 / (count * candidates.len()) as f64;
        if ratio < ELIMINATION_RATIO {
            epsilon = 10f64.powf(epsilon.log10() - step);
        } else if ratio > ELIMINATION_RATIO {
            epsilon = 10f64.powf(epsilon.log10() + step);
        }
        step /= 2.0;
    }

    let mut best_quality = 0.0;
    let mut best_inliers = vec![false; count];
    let mut best_point = None;
    for (i, j, point) in &candidates {
        let mut quality = 0.0;
        let inliers: Vec<bool> = (0..count)
            .map(|k| {
                if k == *i || k == *j {
                    return true;
                }
                let distance = point.dot(&lines[k].line).abs();
                if distance >= epsilon {
                    return false;
                }
                let share = lines[k].length / total_length;
                quality += 0.33 / count as f64
                    + 0.33 * share
                    + 0.33 * (1.0 - distance / epsilon) * count as f64 * share;
                true
            })
            .collect();
        if quality > best_quality {
            best_quality = quality;
            best_inliers = inliers;
            best_point = Some(*point);
        }
    }
    (best_inliers, best_point)
}

/// The near-vertical (or near-horizontal) lines to level by: a family that
/// meets far outside the frame, with enough lines and length to trust.
fn trusted_lines(
    segments: &[LineSegment],
    vertical: bool,
    width: f64,
    height: f64,
) -> Vec<&LineSegment> {
    let class: Vec<&LineSegment> = segments
        .iter()
        .filter(|segment| segment.vertical == vertical)
        .collect();
    let (inliers, point) = vanishing_consensus(&class, width, height);
    let kept: Vec<&LineSegment> = class
        .into_iter()
        .zip(inliers)
        .filter_map(|(segment, keep)| keep.then_some(segment))
        .collect();
    let far = point.is_some_and(|p| {
        p.z.abs() < NEAR_ZERO
            || (p.x / p.z - width / 2.0).hypot(p.y / p.z - height / 2.0)
                >= MIN_VANISHING_DISTANCE * width.hypot(height)
    });
    let length: f64 = kept.iter().map(|segment| segment.length).sum();
    if far
        && kept.len() >= MIN_CLASS_LINES
        && length >= width.max(height) * MIN_CLASS_LENGTH_FRACTION
    {
        kept
    } else {
        Vec::new()
    }
}

/// Fork addition: the pieces of the longest near-horizontal line, such as a
/// sea horizon broken by a boat, when together they span at least half the
/// width.
fn lone_horizontal_line(segments: &[LineSegment], width: f64) -> Vec<&LineSegment> {
    let Some(longest) = segments
        .iter()
        .filter(|segment| !segment.vertical)
        .max_by(|a, b| a.length.total_cmp(&b.length))
    else {
        return Vec::new();
    };
    let on_line = |point: &Vector3<f64>| longest.line.dot(point).abs() <= LONE_LINE_TOLERANCE;
    let pieces: Vec<&LineSegment> = segments
        .iter()
        .filter(|segment| !segment.vertical && on_line(&segment.start) && on_line(&segment.end))
        .collect();
    let length: f64 = pieces.iter().map(|segment| segment.length).sum();
    if length >= width * LONE_LINE_MIN_FRACTION {
        pieces
    } else {
        Vec::new()
    }
}

/// One rotation for all lines: the length-weighted mean of their doubled
/// angles, each family weighted by its number of lines.
fn fit_rotation(lines: &[&LineSegment]) -> f64 {
    let total = lines.len() as f64;
    let class_totals = |vertical: bool| -> (f64, f64) {
        lines
            .iter()
            .filter(|line| line.vertical == vertical)
            .fold((0.0, 0.0), |(length, count), line| {
                (length + line.length, count + 1.0)
            })
    };
    let vertical_totals = class_totals(true);
    let horizontal_totals = class_totals(false);
    let (sin_sum, cos_sum) = lines.iter().fold((0.0, 0.0), |(sin_sum, cos_sum), line| {
        let (class_length, class_count) = if line.vertical {
            vertical_totals
        } else {
            horizontal_totals
        };
        let weight = line.length / class_length * class_count / total;
        let doubled = (2.0 * line.deviation).to_radians();
        (
            sin_sum + weight * doubled.sin(),
            cos_sum + weight * doubled.cos(),
        )
    });
    -0.5 * sin_sum.atan2(cos_sum).to_degrees()
}

/// The fine angle that levels `gray`, in tenths of a degree; `None` without
/// lines to trust.
fn detect_rotation(gray: &GrayImage) -> Option<f64> {
    let (width, height) = (gray.width() as f64, gray.height() as f64);
    let segments = detect_segments(gray);
    let mut selected = trusted_lines(&segments, true, width, height);
    selected.extend(trusted_lines(&segments, false, width, height));
    if selected.is_empty() {
        selected = lone_horizontal_line(&segments, width);
    }
    if selected.is_empty() {
        return None;
    }
    let rotation = fit_rotation(&selected);
    (rotation.abs() <= MAX_ROTATION_DEGREES).then(|| (rotation * 10.0).round() / 10.0)
}

/// The fine angle that levels `image` (a decoded source) under `adjustments`,
/// which must carry the photo's lens profile (`with_lens_profile`).
pub fn straighten_angle(image: &DynamicImage, is_raw: bool, adjustments: &Value) -> Option<f64> {
    let proxy = downscale_f32_image(image, ANALYSIS_MAX_DIM, ANALYSIS_MAX_DIM);
    let source = build_full_source_image(&proxy, is_raw);
    let warped = apply_geometry_warp(source, adjustments);
    let turned = apply_coarse_rotation(warped, orientation_steps(adjustments));
    let flipped = apply_flip(
        turned,
        adjustments["flipHorizontal"].as_bool().unwrap_or(false),
        adjustments["flipVertical"].as_bool().unwrap_or(false),
    );
    detect_rotation(&flipped.to_luma8())
}

fn orientation_steps(adjustments: &Value) -> u8 {
    adjustments["orientationSteps"].as_u64().unwrap_or(0) as u8
}

// The crop that follows a new angle. Mirrors the Crop panel's refit in
// `Editor.tsx` (the rotation branch of its crop effect) and
// `calculateCenteredCrop` in `cropUtils.ts`, so the batch and the open
// photo agree; change them together.

/// `checkCropValid` in `Editor.tsx`: every corner inside the turned image.
fn crop_within_bounds(crop: &Crop, width: f64, height: f64, rotation: f64) -> bool {
    let (sin, cos) = (-rotation).to_radians().sin_cos();
    let (cx, cy) = (width / 2.0, height / 2.0);
    [
        (crop.x, crop.y),
        (crop.x + crop.width, crop.y),
        (crop.x, crop.y + crop.height),
        (crop.x + crop.width, crop.y + crop.height),
    ]
    .iter()
    .all(|&(x, y)| {
        let rx = cos * (x - cx) - sin * (y - cy) + cx;
        let ry = sin * (x - cx) + cos * (y - cy) + cy;
        (-1.0..=width + 1.0).contains(&rx) && (-1.0..=height + 1.0).contains(&ry)
    })
}

/// `calculateCenteredCrop`: the largest centred crop of `aspect_ratio`.
fn centered_crop(width: f64, height: f64, aspect_ratio: f64, rotation: f64) -> Crop {
    let (sin, cos) = (rotation.abs() % 180.0).to_radians().sin_cos();
    let crop_height = (height / (aspect_ratio * sin + cos)).min(width / (aspect_ratio * cos + sin));
    let crop_width = aspect_ratio * crop_height;
    Crop {
        x: ((width - crop_width) / 2.0).round(),
        y: ((height - crop_height) / 2.0).round(),
        width: crop_width.round(),
        height: crop_height.round(),
    }
}

/// The crop after the angle changes from `previous_rotation` to `rotation`,
/// in the oriented image of `width` × `height`: a crop filling the frame
/// stays full; another turns with the image and shrinks about its centre
/// until it fits.
fn crop_for_rotation(
    width: f64,
    height: f64,
    aspect_ratio: Option<f64>,
    current: Option<&Crop>,
    previous_rotation: f64,
    rotation: f64,
) -> Crop {
    let aspect_ratio = aspect_ratio
        .filter(|ratio| *ratio > 0.0)
        .unwrap_or(width / height);
    let Some(current) = current else {
        return centered_crop(width, height, aspect_ratio, rotation);
    };

    let full = centered_crop(width, height, aspect_ratio, previous_rotation);
    let is_maximized = (current.x - full.x).abs() <= 2.0
        && (current.y - full.y).abs() <= 2.0
        && (current.width - full.width).abs() <= 2.0
        && (current.height - full.height).abs() <= 2.0;
    if is_maximized {
        return centered_crop(width, height, aspect_ratio, rotation);
    }

    // `rotateCropCenter`: the crop's centre turns with the image.
    let delta = rotation - previous_rotation;
    let followed = if delta == 0.0 {
        *current
    } else {
        let (sin, cos) = delta.to_radians().sin_cos();
        let (px, py) = (
            current.x + current.width / 2.0 - width / 2.0,
            current.y + current.height / 2.0 - height / 2.0,
        );
        Crop {
            x: (width / 2.0 + px * cos - py * sin - current.width / 2.0).round(),
            y: (height / 2.0 + px * sin + py * cos - current.height / 2.0).round(),
            ..*current
        }
    };
    if crop_within_bounds(&followed, width, height, rotation) {
        return followed;
    }

    let (center_x, center_y) = (
        followed.x + followed.width / 2.0,
        followed.y + followed.height / 2.0,
    );
    let scaled = |scale: f64| Crop {
        x: center_x - followed.width * scale / 2.0,
        y: center_y - followed.height * scale / 2.0,
        width: followed.width * scale,
        height: followed.height * scale,
    };
    let (mut low, mut high) = (0.1, 1.0);
    let mut best = followed;
    for _ in 0..10 {
        let mid = (low + high) / 2.0;
        let candidate = scaled(mid);
        if crop_within_bounds(&candidate, width, height, rotation) {
            best = candidate;
            low = mid;
        } else {
            high = mid;
        }
    }
    if low < 0.15 {
        return centered_crop(width, height, aspect_ratio, rotation);
    }
    Crop {
        x: best.x.ceil(),
        y: best.y.ceil(),
        width: best.width.floor(),
        height: best.height.floor(),
    }
}

/// Levels a photo that is not open (Productivity → Auto Straighten): sets the
/// angle and refits the crop as the Crop panel would. `adjustments` are the
/// saved ones, `analysis_adjustments` the same with the lens profile;
/// `full_size` is the decoded size Develop works in. `false` when no lines
/// were found (nothing changed).
pub fn straighten_adjustments(
    image: &DynamicImage,
    is_raw: bool,
    full_size: (u32, u32),
    analysis_adjustments: &Value,
    adjustments: &mut Value,
) -> bool {
    let Some(rotation) = straighten_angle(image, is_raw, analysis_adjustments) else {
        return false;
    };
    if !adjustments.is_object() {
        *adjustments = json!({});
    }
    let (full_width, full_height) = (full_size.0 as f64, full_size.1 as f64);
    let (width, height) = match orientation_steps(adjustments) {
        1 | 3 => (full_height, full_width),
        _ => (full_width, full_height),
    };
    let current: Option<Crop> = serde_json::from_value(adjustments["crop"].clone()).ok();
    let crop = crop_for_rotation(
        width,
        height,
        adjustments["aspectRatio"].as_f64(),
        current.as_ref(),
        adjustments["rotation"].as_f64().unwrap_or(0.0),
        rotation,
    );
    adjustments["rotation"] = json!(rotation);
    adjustments["crop"] = json!({
        "unit": "px",
        "x": crop.x,
        "y": crop.y,
        "width": crop.width,
        "height": crop.height,
    });
    true
}

/// The angle that levels the photo open in Develop, `None` without lines to
/// trust. The Crop panel sets it, and its own refit fits the crop.
#[tauri::command]
pub async fn calculate_auto_straighten(
    mut js_adjustments: Value,
    state: tauri::State<'_, AppState>,
) -> Result<Option<f64>, String> {
    let (image, path, is_raw) = {
        let guard = state.original_image.lock().unwrap();
        let loaded = guard.as_ref().ok_or("No image loaded")?;
        (loaded.image.clone(), loaded.path.clone(), loaded.is_raw)
    };
    crate::lens_correction::insert_lens_profile(&path, &mut js_adjustments);
    tokio::task::spawn_blocking(move || straighten_angle(&image, is_raw, &js_adjustments))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_processing::apply_rotation;
    use image::{GrayImage, Luma};
    use imageproc::drawing::draw_line_segment_mut;

    const WIDTH: u32 = 1024;
    const HEIGHT: u32 = 683;
    const SUPERSAMPLE: u32 = 4;

    /// A scene drawn at 4× with lines 4 px wide and box-downsampled, so its
    /// edges are smooth like a photo's (LSD reads aliased 1 px staircases
    /// low).
    fn smooth_scene(draw: impl FnOnce(&mut GrayImage, &dyn Fn(f32) -> f32)) -> GrayImage {
        let mut big = GrayImage::from_pixel(WIDTH * SUPERSAMPLE, HEIGHT * SUPERSAMPLE, Luma([30]));
        draw(&mut big, &|value| value * SUPERSAMPLE as f32);
        GrayImage::from_fn(WIDTH, HEIGHT, |x, y| {
            let mut sum = 0u32;
            for j in 0..SUPERSAMPLE {
                for i in 0..SUPERSAMPLE {
                    sum += big.get_pixel(x * SUPERSAMPLE + i, y * SUPERSAMPLE + j).0[0] as u32;
                }
            }
            Luma([(sum / (SUPERSAMPLE * SUPERSAMPLE)) as u8])
        })
    }

    fn thick_line(gray: &mut GrayImage, start: (f32, f32), end: (f32, f32), value: u8) {
        let (dx, dy) = (end.0 - start.0, end.1 - start.1);
        let length = dx.hypot(dy);
        let (nx, ny) = (-dy / length, dx / length);
        for offset in 0..SUPERSAMPLE {
            let o = offset as f32 - (SUPERSAMPLE as f32 - 1.0) / 2.0;
            draw_line_segment_mut(
                gray,
                (start.0 + nx * o, start.1 + ny * o),
                (end.0 + nx * o, end.1 + ny * o),
                Luma([value]),
            );
        }
    }

    /// Turns a normalised point by `degrees` about the centre, in pixels of
    /// the 4× canvas.
    fn tilted(degrees: f32, s: &dyn Fn(f32) -> f32) -> impl Fn(f32, f32) -> (f32, f32) {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (cx, cy) = (s(WIDTH as f32 / 2.0), s(HEIGHT as f32 / 2.0));
        let (w, h) = (s(WIDTH as f32), s(HEIGHT as f32));
        move |x, y| {
            let (px, py) = (x * w - cx, y * h - cy);
            (cx + px * cos - py * sin, cy + px * sin + py * cos)
        }
    }

    fn facade(degrees: f32, horizontals: bool) -> GrayImage {
        smooth_scene(|gray, s| {
            let at = tilted(degrees, s);
            for x in [0.18, 0.34, 0.5, 0.66, 0.82] {
                thick_line(gray, at(x, 0.12), at(x, 0.88), 225);
            }
            if horizontals {
                for y in [0.2, 0.4, 0.6, 0.8] {
                    thick_line(gray, at(0.12, y), at(0.88, y), 225);
                }
            }
        })
    }

    /// Bright sky over a darker sea, split by one horizon.
    fn seascape(degrees: f32) -> GrayImage {
        smooth_scene(|gray, s| {
            let at = tilted(degrees, s);
            let (a, b) = (at(-0.2, 0.45), at(1.2, 0.45));
            let slope = (b.1 - a.1) / (b.0 - a.0);
            for (x, y, pixel) in gray.enumerate_pixels_mut() {
                let horizon = a.1 + slope * (x as f32 - a.0);
                *pixel = Luma([if (y as f32) < horizon { 190 } else { 70 }]);
            }
        })
    }

    #[test]
    fn levels_a_tilted_facade_both_ways() {
        for degrees in [2.0f32, -3.5, 7.0] {
            let angle = detect_rotation(&facade(degrees, true)).unwrap();
            assert!((angle + degrees as f64).abs() <= 0.15, "{degrees}: {angle}");
        }
    }

    #[test]
    fn levels_by_verticals_alone() {
        let angle = detect_rotation(&facade(-2.0, false)).unwrap();
        assert!((angle - 2.0).abs() <= 0.15, "{angle}");
    }

    #[test]
    fn levels_a_lone_horizon() {
        for degrees in [1.0f32, -2.5, 6.0] {
            let angle = detect_rotation(&seascape(degrees)).unwrap();
            assert!((angle + degrees as f64).abs() <= 0.15, "{degrees}: {angle}");
        }
    }

    #[test]
    fn leaves_a_photo_without_lines_alone() {
        let mut state = 13u64;
        let mut noise = GrayImage::new(WIDTH, HEIGHT);
        for pixel in noise.pixels_mut() {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            *pixel = Luma([60 + (state >> 57) as u8]);
        }
        assert_eq!(detect_rotation(&noise), None);
    }

    #[test]
    fn a_short_line_is_not_a_horizon() {
        let gray = smooth_scene(|gray, s| {
            let at = tilted(4.0, s);
            thick_line(gray, at(0.3, 0.5), at(0.6, 0.5), 225);
        });
        assert_eq!(detect_rotation(&gray), None);
    }

    #[test]
    fn rendering_with_the_angle_levels_the_photo() {
        // The renderer's own fine rotation (`render_source.rs`) undoes the
        // tilt, so the sign matches the Crop panel's angle.
        let tilted_photo = facade(3.0, true);
        let angle = detect_rotation(&tilted_photo).unwrap();
        let levelled = apply_rotation(DynamicImage::ImageLuma8(tilted_photo), angle as f32);
        let residual = detect_rotation(&levelled.to_luma8()).unwrap();
        assert!(residual.abs() <= 0.15, "{angle} left {residual}");
    }

    fn crop(x: f64, y: f64, width: f64, height: f64) -> Crop {
        Crop {
            x,
            y,
            width,
            height,
        }
    }

    fn rect(crop: Crop) -> (f64, f64, f64, f64) {
        (crop.x, crop.y, crop.width, crop.height)
    }

    #[test]
    fn a_full_frame_crop_stays_full_at_the_new_angle() {
        let full = centered_crop(6000.0, 4000.0, 1.5, 0.0);
        let refit = crop_for_rotation(6000.0, 4000.0, None, Some(&full), 0.0, 3.0);
        assert_eq!(rect(refit), rect(centered_crop(6000.0, 4000.0, 1.5, 3.0)));
        assert!(crop_within_bounds(&refit, 6000.0, 4000.0, 3.0));
        assert!(refit.width < full.width);
    }

    #[test]
    fn a_small_crop_that_still_fits_only_turns_with_the_image() {
        let small = crop(1000.0, 1000.0, 1200.0, 800.0);
        let refit = crop_for_rotation(6000.0, 4000.0, Some(1.5), Some(&small), 0.0, 2.0);
        assert_eq!((refit.width, refit.height), (1200.0, 800.0));
        assert!(crop_within_bounds(&refit, 6000.0, 4000.0, 2.0));
    }

    #[test]
    fn a_crop_near_the_edge_shrinks_to_fit() {
        let edge = crop(0.0, 0.0, 3000.0, 2000.0);
        let refit = crop_for_rotation(6000.0, 4000.0, Some(1.5), Some(&edge), 0.0, 5.0);
        assert!(refit.width < 3000.0, "{refit:?}");
        assert!(crop_within_bounds(&refit, 6000.0, 4000.0, 5.0), "{refit:?}");
    }

    #[test]
    fn straightening_a_photo_sets_the_angle_and_a_fitting_crop() {
        let photo = DynamicImage::ImageLuma8(facade(2.0, true)).to_rgb32f();
        let photo = DynamicImage::ImageRgb32F(photo);
        let mut adjustments = json!({ "orientationSteps": 1, "exposure": 0.5 });
        let analysis = adjustments.clone();
        assert!(straighten_adjustments(
            &photo,
            false,
            (6000, 4000),
            &analysis,
            &mut adjustments
        ));
        let rotation = adjustments["rotation"].as_f64().unwrap();
        // Turned a quarter, the lines' tilt is the same, so is the angle.
        assert!((rotation + 2.0).abs() <= 0.15, "{rotation}");
        let saved: Crop = serde_json::from_value(adjustments["crop"].clone()).unwrap();
        // The crop is in the turned photo: 4000 wide, 6000 high.
        assert!(crop_within_bounds(&saved, 4000.0, 6000.0, rotation));
        assert!(saved.height > saved.width);
        assert_eq!(adjustments["exposure"], 0.5);
    }
}
