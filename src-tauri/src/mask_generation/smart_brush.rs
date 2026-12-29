//! Smart strokes of a mask's Brush (Plan item 176, from upstream's match brush `d33b3e7d`): a
//! stroke paints only what looks like the photo under the middle of the brush, by colour, tone and
//! texture. The likeness is measured on a reduced photo and then fitted to the full photo's edges
//! by a guided filter, so a preview and an export select the same areas.
//!
//! Upstream makes it a kind of mask. Here it belongs to the stroke, like Flow and Density, so one
//! Brush mixes smart and plain strokes; Tolerance is the component's (owner, 2026-12-29).

use super::brush_strokes::Tile;
use super::{BrushLine, MaskPhoto, TransformParams, hash_placement, output_to_source, smoothstep};
use crate::ai_processing::{box_mean, color_guided_coefficients};
use crate::zone_tint::{linear_srgb_to_oklab, srgb_to_linear};
use image::{DynamicImage, GenericImageView, GrayImage, RgbImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// The long side of the reduced photo the likeness is measured on, at most.
const ANALYSIS_SIZE: f32 = 2048.0;
/// Radii of the boxes a pixel's colour and texture are averaged over.
const SMOOTH_RADIUS: usize = 1;
const TEXTURE_RADIUS: usize = 2;
/// The guided filter that fits a stroke to the photo's edges.
const REFINE_RADIUS: usize = 2;
const REFINE_EPS: f32 = 1e-3;
/// How much colour and texture count against tone.
const CHROMA_WEIGHT: f32 = 1.5;
const TEXTURE_WEIGHT: f32 = 2.0;
/// The middle of the brush that is sampled: this part of its radius, up to a limit in pixels, and
/// of it what is about this close to the very centre. Colours are averaged by the same closeness.
const CORE_FRACTION: f32 = 0.1;
const CORE_MAX: f32 = 12.0;
const CORE_SIMILARITY: f32 = 0.04;
/// A varied sample widens the tolerance by this much of its variance, up to a limit.
const SPREAD_WEIGHT: f32 = 2.0;
const SPREAD_LIMIT: f32 = 3.0;
/// The squared distance, in tolerances, at which nothing is selected any more.
const KERNEL_EXTENT: f32 = 6.25;
/// Dabs along a stroke, as a part of the radius.
const DAB_SPACING: f32 = 0.25;
/// At most this many photo pixels per side are averaged for one mask pixel.
const MAX_TAPS: u32 = 6;
/// Photos whose analysis is kept (about 55 MB each): the open one, and one rendered beside it.
const MAX_ANALYSES: usize = 2;

/// A Brush component's settings for its smart strokes: Tolerance, and the turns the photo had when
/// the last one was painted (`TransformParams`), as Color and Luminance components record them.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase", default)]
struct SmartBrushParameters {
    tolerance: f32,
    rotation: f32,
    flip_horizontal: bool,
    flip_vertical: bool,
    orientation_steps: u8,
}

impl Default for SmartBrushParameters {
    fn default() -> Self {
        Self {
            tolerance: 30.0,
            rotation: 0.0,
            flip_horizontal: false,
            flip_vertical: false,
            orientation_steps: 0,
        }
    }
}

/// The reduced photo and what each of its pixels looks like.
struct PhotoAnalysis {
    /// Photo pixels per side of one pixel here.
    factor: f32,
    width: usize,
    height: usize,
    guide: RgbImage,
    /// OKLab and local texture, weighted.
    features: Vec<[f32; 4]>,
    /// Tells analyses apart in cache keys; never used twice.
    id: u64,
}

static NEXT_ANALYSIS_ID: AtomicU64 = AtomicU64::new(0);

static ANALYSES: Mutex<Vec<(Weak<DynamicImage>, Arc<PhotoAnalysis>)>> = Mutex::new(Vec::new());

impl PhotoAnalysis {
    /// `photo`'s analysis, kept while the photo is in use.
    fn of(photo: &Arc<DynamicImage>) -> Arc<Self> {
        let lock = || ANALYSES.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut kept = lock();
            kept.retain(|(image, _)| image.strong_count() > 0);
            if let Some(index) = kept
                .iter()
                .position(|(image, _)| std::ptr::eq(image.as_ptr(), Arc::as_ptr(photo)))
            {
                kept[index..].rotate_left(1);
                return Arc::clone(&kept[kept.len() - 1].1);
            }
        }
        let analysis = Arc::new(Self::build(photo));
        let mut kept = lock();
        if kept.len() >= MAX_ANALYSES {
            kept.remove(0);
        }
        kept.push((Arc::downgrade(photo), Arc::clone(&analysis)));
        analysis
    }

    fn build(photo: &DynamicImage) -> Self {
        let (full_w, full_h) = photo.dimensions();
        let factor = (full_w.max(full_h) as f32 / ANALYSIS_SIZE).ceil().max(1.0) as u32;
        let width = full_w.div_ceil(factor) as usize;
        let height = full_h.div_ceil(factor) as usize;

        let to_linear: [f32; 256] = std::array::from_fn(|i| srgb_to_linear(i as f32 / 255.0));
        let mut guide = RgbImage::new(width as u32, height as u32);
        let mut lab = vec![[0.0_f32; 3]; width * height];
        guide
            .par_chunks_mut(width * 3)
            .zip(lab.par_chunks_mut(width))
            .enumerate()
            .for_each(|(j, (guide_row, lab_row))| {
                let top = j as u32 * factor;
                let rows = top..(top + factor).min(full_h);
                for (i, (guide_pixel, lab_pixel)) in
                    guide_row.chunks_exact_mut(3).zip(lab_row).enumerate()
                {
                    let left = i as u32 * factor;
                    let columns = left..(left + factor).min(full_w);
                    let count = (rows.len() * columns.len()) as u32;
                    let mut sum = [0_u32; 3];
                    let mut linear_sum = [0.0_f32; 3];
                    for y in rows.clone() {
                        for x in columns.clone() {
                            let pixel = photo.get_pixel(x, y);
                            for c in 0..3 {
                                sum[c] += u32::from(pixel[c]);
                                linear_sum[c] += to_linear[pixel[c] as usize];
                            }
                        }
                    }
                    for (out, total) in guide_pixel.iter_mut().zip(sum) {
                        *out = ((total + count / 2) / count) as u8;
                    }
                    *lab_pixel = linear_srgb_to_oklab(linear_sum.map(|v| v / count as f32));
                }
            });

        let lightness: Vec<f32> = lab.iter().map(|pixel| pixel[0]).collect();
        let squares: Vec<f32> = lightness.iter().map(|v| v * v).collect();
        let local_mean = box_mean(&lightness, width, height, TEXTURE_RADIUS);
        let local_square = box_mean(&squares, width, height, TEXTURE_RADIUS);
        let around = |k: usize, radius: usize| {
            let (x, y) = (k % width, k / width);
            let columns = x.saturating_sub(radius)..(x + radius + 1).min(width);
            (y.saturating_sub(radius)..(y + radius + 1).min(height))
                .flat_map(move |j| columns.clone().map(move |i| j * width + i))
        };
        // Unlike upstream, neither measure reaches across an edge, or a stroke would stop short of
        // it: colour is averaged over the neighbours that look alike, and texture is that of the
        // calmest box around the pixel.
        let features = (0..width * height)
            .into_par_iter()
            .map(|k| {
                let mut total = 0.0;
                let mut color = [0.0_f32; 3];
                for n in around(k, SMOOTH_RADIUS) {
                    let difference_sq = (0..3).map(|c| (lab[n][c] - lab[k][c]).powi(2)).sum();
                    let weight = core_likeness(difference_sq);
                    total += weight;
                    for (sum, value) in color.iter_mut().zip(lab[n]) {
                        *sum += weight * value;
                    }
                }
                let variance = around(k, TEXTURE_RADIUS)
                    .map(|n| local_square[n] - local_mean[n] * local_mean[n])
                    .fold(f32::MAX, f32::min)
                    .max(0.0);
                let [l, a, b] = color.map(|sum| sum / total);
                [
                    l,
                    a * CHROMA_WEIGHT,
                    b * CHROMA_WEIGHT,
                    variance.sqrt() * TEXTURE_WEIGHT,
                ]
            })
            .collect();

        Self {
            factor: factor as f32,
            width,
            height,
            guide,
            features,
            id: NEXT_ANALYSIS_ID.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// A point of the photo (continuous pixels) as a pixel index here.
    fn index_of(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (x / self.factor - 0.5, y / self.factor - 0.5)
    }

    /// What the middle of a brush of `radius` at `x`, `y` looks like, and per feature the inverse
    /// of the squared tolerance around it: `sigma_sq`, wider where the sample itself varies.
    fn sample(&self, (x, y): (f32, f32), radius: f32, sigma_sq: f32) -> ([f32; 4], [f32; 4]) {
        let core = (radius * CORE_FRACTION).clamp(1.0, CORE_MAX);
        let reach = core.ceil() as usize;
        let center_x = (x.round().max(0.0) as usize).min(self.width - 1);
        let center_y = (y.round().max(0.0) as usize).min(self.height - 1);
        let center = self.features[center_y * self.width + center_x];

        let mut total = 0.0;
        let mut sum = [0.0_f32; 4];
        let mut square_sum = [0.0_f32; 4];
        for j in center_y.saturating_sub(reach)..=(center_y + reach).min(self.height - 1) {
            for i in center_x.saturating_sub(reach)..=(center_x + reach).min(self.width - 1) {
                let (dx, dy) = (i as f32 - x, j as f32 - y);
                let nearness = 1.0 - (dx * dx + dy * dy) / (core * core);
                if nearness <= 0.0 {
                    continue;
                }
                let feature = self.features[j * self.width + i];
                let difference_sq: f32 = (0..4).map(|c| (feature[c] - center[c]).powi(2)).sum();
                let weight = nearness * core_likeness(difference_sq);
                total += weight;
                for c in 0..4 {
                    sum[c] += weight * feature[c];
                    square_sum[c] += weight * feature[c] * feature[c];
                }
            }
        }
        if total <= 0.0 {
            return (center, [1.0 / sigma_sq; 4]);
        }
        let mean = sum.map(|v| v / total);
        let inverse_spread = std::array::from_fn(|c| {
            let variance = (square_sum[c] / total - mean[c] * mean[c]).max(0.0);
            1.0 / (sigma_sq + (SPREAD_WEIGHT * variance).min(SPREAD_LIMIT * sigma_sq))
        });
        (mean, inverse_spread)
    }
}

/// How much a pixel this far (squared) from the one it is averaged with counts.
fn core_likeness(difference_sq: f32) -> f32 {
    (-difference_sq / (2.0 * CORE_SIMILARITY * CORE_SIMILARITY)).exp()
}

/// One stamp of the brush, in pixels of a tile's `SmartArea`.
struct Dab {
    x: f32,
    y: f32,
    reference: [f32; 4],
    inverse_spread: [f32; 4],
}

/// The pixel indices from `center - radius` to `center + radius`, within `0..len`.
fn span(center: f32, radius: f32, len: usize) -> std::ops::Range<usize> {
    let start = (center - radius).floor().max(0.0) as usize;
    let end = ((center + radius).ceil() + 1.0).max(0.0) as usize;
    start..end.min(len)
}

/// Points `spacing` apart along the line through `points` (at least one).
fn dab_centers(points: &[(f32, f32)], spacing: f32) -> Vec<(f32, f32)> {
    let mut centers = vec![points[0]];
    let mut travelled = 0.0;
    for pair in points.windows(2) {
        let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
        let length = dx.hypot(dy);
        let mut along = spacing - travelled;
        while along <= length {
            centers.push((
                pair[0].0 + dx * along / length,
                pair[0].1 + dy * along / length,
            ));
            along += spacing;
        }
        travelled = length - (along - spacing);
    }
    centers
}

/// Draws a Brush component's smart strokes for one render.
pub(super) struct SmartBrush<'a> {
    photo: &'a MaskPhoto,
    params: SmartBrushParameters,
    size: (u32, u32),
    scale: f32,
    crop_offset: (f32, f32),
    analysis: Arc<PhotoAnalysis>,
}

impl<'a> SmartBrush<'a> {
    /// `size`, `scale` and `crop_offset` place the render as in `generate_brush_bitmap`.
    pub(super) fn new(
        params: &Value,
        photo: &'a MaskPhoto,
        size: (u32, u32),
        scale: f32,
        crop_offset: (f32, f32),
    ) -> Self {
        Self {
            photo,
            params: SmartBrushParameters::deserialize(params).unwrap_or_default(),
            size,
            scale,
            crop_offset,
            analysis: PhotoAnalysis::of(&photo.image),
        }
    }

    /// Names the photo and the settings the smart strokes are drawn with, for cache keys.
    pub(super) fn identity(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.analysis.id.hash(&mut hasher);
        crate::cache_utils::hash_json(&self.params, &mut hasher);
        hasher.finish()
    }

    /// `line` on the reduced photo.
    pub(super) fn stroke(&self, line: &BrushLine) -> SmartStroke<'_> {
        let analysis = self.analysis.as_ref();
        let (full_w, full_h) = self.photo.image.dimensions();
        let units = self.photo.scale;
        // A brush finer than the reduced photo's pixels still covers one; the plain stroke keeps
        // the size right.
        let radius = (line.brush_size * units / 2.0 / analysis.factor).max(1.0);
        let photo_to_source = output_to_source(&self.placement(1.0, (0.0, 0.0)), full_w, full_h);
        let points: Vec<(f32, f32)> = line
            .points
            .iter()
            .map(|p| analysis.index_of(photo_to_source(p.x as f32 * units, p.y as f32 * units)))
            .collect();
        let on_photo = |v: f32, len: usize| v >= -0.5 && v < len as f32 - 0.5;
        let mut centers = dab_centers(&points, (radius * DAB_SPACING).max(0.5));
        centers.retain(|&(x, y)| on_photo(x, analysis.width) && on_photo(y, analysis.height));
        SmartStroke {
            brush: self,
            radius,
            feather: line.feather.clamp(0.0, 1.0),
            build_up: line.build_up,
            centers,
        }
    }

    /// The photo's turns, for a frame at `scale` of the photo's pixels.
    fn placement(&self, scale: f32, crop_offset: (f32, f32)) -> TransformParams {
        TransformParams {
            rotation: self.params.rotation,
            flip_horizontal: self.params.flip_horizontal,
            flip_vertical: self.params.flip_vertical,
            orientation_steps: self.params.orientation_steps,
            width: self.size.0,
            height: self.size.1,
            scale,
            crop_offset,
        }
    }

    /// Render pixels (continuous) as pixel indices of the reduced photo.
    fn to_analysis(&self) -> impl Fn(f32, f32) -> (f32, f32) + '_ {
        let to_source = self.to_source();
        move |x, y| self.analysis.index_of(to_source(x, y))
    }

    /// Render pixels (continuous) as pixels of the photo.
    fn to_source(&self) -> impl Fn(f32, f32) -> (f32, f32) + use<> {
        let (width, height) = self.photo.image.dimensions();
        let placement = self.placement(self.scale / self.photo.scale, self.crop_offset);
        output_to_source(&placement, width, height)
    }
}

/// The part of the reduced photo that decides a tile of a smart stroke, and the dabs that reach it.
pub(super) struct SmartArea {
    columns: Range<usize>,
    rows: Range<usize>,
    centers: Vec<(f32, f32)>,
}

/// A smart stroke on the reduced photo.
pub(super) struct SmartStroke<'a> {
    brush: &'a SmartBrush<'a>,
    radius: f32,
    feather: f32,
    /// `BrushLine::build_up`.
    build_up: bool,
    centers: Vec<(f32, f32)>,
}

impl SmartStroke<'_> {
    /// What decides `tile`, or `None` where the stroke selects nothing.
    pub(super) fn area(&self, tile: Tile) -> Option<SmartArea> {
        let analysis = &self.brush.analysis;
        let to_analysis = self.brush.to_analysis();
        let (left, top) = (tile.x as f32, tile.y as f32);
        let (right, bottom) = (left + tile.width as f32, top + tile.height as f32);
        let corners = [(left, top), (right, top), (left, bottom), (right, bottom)]
            .map(|(x, y)| to_analysis(x, y));
        // With room for the guided filter and for reading between its pixels.
        let margin = (2 * REFINE_RADIUS + 1) as f32;
        let reach = |values: [f32; 4], len: usize| {
            let min = values.into_iter().fold(f32::MAX, f32::min);
            let max = values.into_iter().fold(f32::MIN, f32::max);
            span(min, margin, len).start..span(max, margin, len).end
        };
        let columns = reach(corners.map(|c| c.0), analysis.width);
        let rows = reach(corners.map(|c| c.1), analysis.height);
        if columns.is_empty() || rows.is_empty() {
            return None;
        }
        let outside =
            |v: f32, range: &Range<usize>| v - v.clamp(range.start as f32, (range.end - 1) as f32);
        let centers: Vec<(f32, f32)> = self
            .centers
            .iter()
            .copied()
            .filter(|&(x, y)| outside(x, &columns).hypot(outside(y, &rows)) <= self.radius)
            .collect();
        (!centers.is_empty()).then_some(SmartArea {
            columns,
            rows,
            centers,
        })
    }

    /// Adds what `keep_similar` reads for `area` to a tile's cache key, besides the tile.
    pub(super) fn hash_area(&self, area: &SmartArea, hasher: &mut DefaultHasher) {
        let brush = self.brush;
        brush.identity().hash(hasher);
        let (width, height) = brush.size;
        hash_placement(hasher, width, height, brush.scale, brush.crop_offset);
        self.radius.to_bits().hash(hasher);
        self.build_up.hash(hasher);
        for (x, y) in &area.centers {
            x.to_bits().hash(hasher);
            y.to_bits().hash(hasher);
        }
    }

    /// Lowers `layer`, the plain stroke in `tile`, to what looks like the photo under the brush. A
    /// stroke that builds up has more in `layer` than the brush covers at once, so there the
    /// selection says which part of the brush's cover looks alike, and that part of `layer` stays.
    pub(super) fn keep_similar(&self, area: &SmartArea, tile: Tile, layer: &mut GrayImage) {
        let brush = self.brush;
        let analysis = brush.analysis.as_ref();
        let radius = self.radius;
        let (left, top) = (area.columns.start, area.rows.start);
        let (region_w, region_h) = (area.columns.len(), area.rows.len());

        let tolerance = brush.params.tolerance.clamp(1.0, 100.0) / 100.0;
        let sigma = 0.015 + tolerance * tolerance * 0.35;
        let dabs: Vec<Dab> = area
            .centers
            .iter()
            .map(|&(x, y)| {
                let (reference, inverse_spread) = analysis.sample((x, y), radius, sigma * sigma);
                Dab {
                    x: x - left as f32,
                    y: y - top as f32,
                    reference,
                    inverse_spread,
                }
            })
            .collect();

        let inner_radius = radius * (1.0 - self.feather);
        let feather_range = (radius - inner_radius).max(0.01);
        let mut selection = GrayImage::new(region_w as u32, region_h as u32);
        selection
            .chunks_exact_mut(region_w)
            .enumerate()
            .for_each(|(j, row)| {
                let start = (top + j) * analysis.width + left;
                let features = &analysis.features[start..start + region_w];
                let mut covered = vec![0.0_f32; region_w];
                let mut brushed = vec![0.0_f32; region_w];
                for dab in &dabs {
                    let dy = j as f32 - dab.y;
                    if dy.abs() > radius {
                        continue;
                    }
                    for i in span(dab.x, radius, region_w) {
                        let distance = (i as f32 - dab.x).hypot(dy);
                        if distance > radius {
                            continue;
                        }
                        let falloff = 1.0
                            - smoothstep(
                                ((distance - inner_radius) / feather_range).clamp(0.0, 1.0),
                            );
                        brushed[i] = brushed[i].max(falloff);
                        if falloff <= covered[i] {
                            continue;
                        }
                        let difference_sq: f32 = (0..4)
                            .map(|c| {
                                (features[i][c] - dab.reference[c]).powi(2) * dab.inverse_spread[c]
                            })
                            .sum();
                        let likeness = (1.0 - difference_sq / KERNEL_EXTENT).max(0.0).powi(3);
                        covered[i] = covered[i].max(falloff * likeness);
                    }
                }
                for ((value, covered), brushed) in row.iter_mut().zip(covered).zip(brushed) {
                    let selected = if self.build_up && brushed > 0.0 {
                        covered / brushed
                    } else {
                        covered
                    };
                    *value = (selected * 255.0).round() as u8;
                }
            });

        let guide = image::imageops::crop_imm(
            &analysis.guide,
            left as u32,
            top as u32,
            region_w as u32,
            region_h as u32,
        )
        .to_image();
        let coefficients = color_guided_coefficients(&guide, &selection, REFINE_RADIUS, REFINE_EPS);
        // Bilinear between the region's pixels; outside it nothing is selected.
        let coefficients_at = |x: f32, y: f32| -> [f32; 4] {
            let (x0, y0) = (x.floor(), y.floor());
            let (tx, ty) = (x - x0, y - y0);
            let mut out = [0.0_f32; 4];
            for (dx, dy, weight) in [
                (0, 0, (1.0 - tx) * (1.0 - ty)),
                (1, 0, tx * (1.0 - ty)),
                (0, 1, (1.0 - tx) * ty),
                (1, 1, tx * ty),
            ] {
                let (i, j) = (x0 as i64 + dx, y0 as i64 + dy);
                if (0..region_w as i64).contains(&i) && (0..region_h as i64).contains(&j) {
                    let k = j as usize * region_w + i as usize;
                    for (value, plane) in out.iter_mut().zip(&coefficients) {
                        *value += weight * plane[k];
                    }
                }
            }
            out
        };

        let to_source = brush.to_source();
        let to_analysis = brush.to_analysis();
        let step = brush.photo.scale / brush.scale;
        let taps = ((step - 1e-3).ceil().max(1.0) as u32).min(MAX_TAPS);
        for (i, j, value) in layer.enumerate_pixels_mut() {
            if value[0] == 0 {
                continue;
            }
            let (x, y) = ((tile.x + i) as f32, (tile.y + j) as f32);
            let (ax, ay) = to_analysis(x + 0.5, y + 0.5);
            let [r, g, b, offset] = coefficients_at(ax - left as f32, ay - top as f32);
            let color = brush.mean_color(&to_source, (x, y), taps);
            let refined = r * color[0] + g * color[1] + b * color[2] + offset;
            let refined = refined.clamp(0.0, 1.0);
            value[0] = if self.build_up {
                (f32::from(value[0]) * refined).round() as u8
            } else {
                value[0].min((refined * 255.0).round() as u8)
            };
        }
    }
}

impl SmartBrush<'_> {
    /// The photo's mean colour (0–1) under the render pixel `x`, `y`, from `taps` × `taps` points.
    fn mean_color(
        &self,
        to_source: &impl Fn(f32, f32) -> (f32, f32),
        (x, y): (f32, f32),
        taps: u32,
    ) -> [f32; 3] {
        let (width, height) = self.photo.image.dimensions();
        let mut sum = [0.0_f32; 3];
        for v in 0..taps {
            for u in 0..taps {
                let within = |n: u32| (n as f32 + 0.5) / taps as f32;
                let (sx, sy) = to_source(x + within(u), y + within(v));
                let pixel = self.photo.image.get_pixel(
                    (sx.max(0.0) as u32).min(width - 1),
                    (sy.max(0.0) as u32).min(height - 1),
                );
                for (total, value) in sum.iter_mut().zip(pixel.0) {
                    *total += f32::from(value);
                }
            }
        }
        sum.map(|total| total / (255 * taps * taps) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BRUSH_DEFAULT_FLOW, MaskPhoto, generate_brush_bitmap};
    use image::{DynamicImage, GrayImage, Rgb, RgbImage};
    use serde_json::{Value, json};
    use std::sync::Arc;

    const WIDTH: u32 = 240;
    const HEIGHT: u32 = 160;

    /// Blue on the left, orange on the right, meeting at `x` = 120.
    fn two_colours() -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(WIDTH, HEIGHT, |x, _| {
            Rgb(if x < 120 {
                [60, 90, 190]
            } else {
                [220, 140, 50]
            })
        }))
    }

    fn stroke(tool: &str, smart: bool, x: f32) -> Value {
        json!({
            "tool": tool, "brushSize": 80.0, "feather": 0.0, "smart": smart,
            "points": [{ "x": x, "y": 60.0 }, { "x": x, "y": 100.0 }],
        })
    }

    fn draw_at(params: &Value, photo: Option<&MaskPhoto>, scale: f32) -> GrayImage {
        generate_brush_bitmap(
            params,
            (WIDTH as f32 * scale) as u32,
            (HEIGHT as f32 * scale) as u32,
            scale,
            (0.0, 0.0),
            BRUSH_DEFAULT_FLOW,
            photo,
        )
    }

    fn draw(lines: Value) -> GrayImage {
        let photo = MaskPhoto::full(Arc::new(two_colours()));
        draw_at(&json!({ "lines": lines }), Some(&photo), 1.0)
    }

    #[test]
    fn a_smart_stroke_stops_at_the_edge_a_plain_one_crosses() {
        // The brush reaches from x = 60 to 140, over the edge at 120.
        let plain = draw(json!([stroke("brush", false, 100.0)]));
        let smart = draw(json!([stroke("brush", true, 100.0)]));
        assert_eq!(plain.get_pixel(130, 80)[0], 255);
        assert!(smart.get_pixel(100, 80)[0] > 250);
        assert!(smart.get_pixel(117, 80)[0] > 230, "falls short of the edge");
        assert!(smart.get_pixel(123, 80)[0] < 25, "crosses the edge");
        assert_eq!(smart.get_pixel(130, 80)[0], 0);
        assert!(
            smart
                .pixels()
                .zip(plain.pixels())
                .all(|(s, p)| s[0] <= p[0]),
            "never more than the plain stroke"
        );
    }

    #[test]
    fn a_smart_stroke_that_builds_up_still_stops_at_the_edge() {
        // Up and down on the blue side with a soft brush at a low Flow, in one stroke.
        let photo = MaskPhoto::full(Arc::new(two_colours()));
        let draw = |smart: bool, passes: usize| {
            let points: Vec<Value> = (0..=passes)
                .map(|p| json!({ "x": 100.0, "y": if p % 2 == 0 { 20.0 } else { 140.0 } }))
                .collect();
            let params = json!({ "lines": [{ "tool": "brush", "brushSize": 80.0, "feather": 1.0,
                "flow": 40.0, "smart": smart, "buildUp": true, "points": points }] });
            draw_at(&params, Some(&photo), 1.0)
        };
        let (plain, smart, once) = (draw(false, 6), draw(true, 6), draw(true, 1));
        for x in [85, 100, 112] {
            assert!(
                smart.get_pixel(x, 80)[0] > once.get_pixel(x, 80)[0] + 40,
                "{x}"
            );
            assert!(
                smart.get_pixel(x, 80)[0].abs_diff(plain.get_pixel(x, 80)[0]) < 15,
                "{x}"
            );
        }
        assert!(plain.get_pixel(125, 80)[0] > 60);
        assert!(smart.get_pixel(125, 80)[0] < 10, "crosses the edge");
    }

    #[test]
    fn smart_and_plain_strokes_mix_in_one_brush() {
        let mask = draw(json!([
            stroke("brush", false, 120.0),
            stroke("eraser", true, 100.0),
        ]));
        // The smart eraser clears the blue side only.
        assert!(mask.get_pixel(105, 80)[0] < 5);
        assert_eq!(mask.get_pixel(135, 80)[0], 255);
    }

    #[test]
    fn a_higher_tolerance_selects_more() {
        // A grey ramp: the stroke's middle is mid grey.
        let ramp = DynamicImage::ImageRgb8(RgbImage::from_fn(WIDTH, HEIGHT, |x, _| {
            Rgb([(x + 8) as u8; 3])
        }));
        let photo = MaskPhoto::full(Arc::new(ramp));
        let covered = |tolerance: f32| {
            let params = json!({ "tolerance": tolerance, "lines": [{
                "tool": "brush", "brushSize": 150.0, "feather": 0.0, "smart": true,
                "points": [{ "x": 120.0, "y": 80.0 }],
            }] });
            draw_at(&params, Some(&photo), 1.0)
                .pixels()
                .map(|p| u64::from(p[0]))
                .sum::<u64>()
        };
        let (low, middle, high) = (covered(5.0), covered(30.0), covered(80.0));
        assert!(
            low > 0 && low < middle && middle < high,
            "{low} {middle} {high}"
        );
    }

    #[test]
    fn a_smart_stroke_follows_a_turned_and_flipped_photo() {
        // A quarter turn clockwise, then flipped: the photo's left (blue) edge ends up on top,
        // so blue fills the upper half of the 160 × 240 frame.
        let photo = MaskPhoto::full(Arc::new(two_colours()));
        let turned = |orientation_steps: u8, flip_vertical: bool| {
            let params = json!({
                "orientationSteps": orientation_steps, "flipVertical": flip_vertical,
                "lines": [{
                    "tool": "brush", "brushSize": 80.0, "feather": 0.0, "smart": true,
                    "points": [{ "x": 60.0, "y": 100.0 }, { "x": 100.0, "y": 100.0 }],
                }],
            });
            generate_brush_bitmap(
                &params,
                HEIGHT,
                WIDTH,
                1.0,
                (0.0, 0.0),
                BRUSH_DEFAULT_FLOW,
                Some(&photo),
            )
        };
        for mask in [turned(1, false), turned(3, true)] {
            assert!(mask.get_pixel(80, 117)[0] > 230);
            assert!(mask.get_pixel(80, 123)[0] < 25);
        }
    }

    #[test]
    fn previews_and_reduced_photos_select_the_same_area() {
        let params = json!({ "lines": [stroke("brush", true, 100.0)] });
        let full = MaskPhoto::full(Arc::new(two_colours()));
        let half = MaskPhoto {
            image: Arc::new(two_colours().resize_exact(
                WIDTH / 2,
                HEIGHT / 2,
                image::imageops::FilterType::Triangle,
            )),
            scale: 0.5,
        };
        for photo in [&full, &half] {
            let mask = draw_at(&params, Some(photo), 0.5);
            assert!(mask.get_pixel(50, 40)[0] > 250);
            assert!(mask.get_pixel(57, 40)[0] > 200);
            assert!(mask.get_pixel(63, 40)[0] < 40);
        }
    }

    #[test]
    fn without_a_photo_smart_strokes_paint_nothing_and_plain_ones_do() {
        let params = json!({ "lines": [
            stroke("brush", true, 60.0), stroke("brush", false, 180.0),
        ] });
        let mask = draw_at(&params, None, 1.0);
        assert_eq!(mask.get_pixel(60, 80)[0], 0);
        assert_eq!(mask.get_pixel(180, 80)[0], 255);
    }

    #[test]
    fn a_growing_smart_stroke_ends_as_one_drawn_at_once() {
        // Texture, so tiles would show seams; the same photo twice, so nothing kept is shared.
        let photo = || {
            MaskPhoto::full(Arc::new(DynamicImage::ImageRgb8(RgbImage::from_fn(
                600,
                400,
                |x, y| {
                    let v = ((x * 7 + y * 13) % 31 + (x / 40) * 9) as u8;
                    Rgb([90 + v, 120, 160 - v])
                },
            ))))
        };
        let draw = |photo: &MaskPhoto, count: usize| {
            let points: Vec<Value> = (0..count)
                .map(|p| json!({ "x": 60.0 + p as f32 * 12.0, "y": 80.0 + p as f32 * 6.0 }))
                .collect();
            let params = json!({ "rotation": 4.0, "lines": [{ "tool": "brush", "brushSize": 90.0,
                "feather": 0.5, "smart": true, "points": points }] });
            generate_brush_bitmap(
                &params,
                480,
                320,
                0.8,
                (6.0, 3.0),
                BRUSH_DEFAULT_FLOW,
                Some(photo),
            )
        };
        let painted = photo();
        let mut last = GrayImage::new(1, 1);
        for count in 1..=40 {
            last = draw(&painted, count);
        }
        assert!(last.iter().any(|v| *v > 200));
        assert_eq!(last, draw(&photo(), 40));
    }

    /// Not a check: how long strokes take on a 26 MP photo at preview size.
    /// `cargo test --release --lib smart_brush_timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn smart_brush_timing() {
        let photo = MaskPhoto::full(Arc::new(DynamicImage::ImageRgb32F(
            image::ImageBuffer::from_fn(6240, 4160, |x, y| {
                let v = ((x / 97 + y / 61) % 7) as f32 / 7.0;
                Rgb([v, 0.5, 1.0 - v])
            }),
        )));
        let line = |n: usize, smart: bool| {
            let points: Vec<Value> = (0..60)
                .map(|p| json!({ "x": 800.0 + p as f32 * 60.0, "y": 300.0 + n as f32 * 85.0 }))
                .collect();
            json!({ "tool": "brush", "brushSize": 500.0, "feather": 0.5, "smart": smart,
                    "points": points })
        };
        let time = |label: &str, count: usize, smart: bool| {
            let lines: Vec<Value> = (0..count).map(|n| line(n, smart)).collect();
            let params = json!({ "lines": lines });
            let start = std::time::Instant::now();
            generate_brush_bitmap(
                &params,
                2560,
                1707,
                2560.0 / 6240.0,
                (0.0, 0.0),
                BRUSH_DEFAULT_FLOW,
                Some(&photo),
            );
            println!("{label}: {:.1} ms", start.elapsed().as_secs_f64() * 1e3);
        };
        time("first smart stroke, with the photo's analysis", 1, true);
        time("20 smart strokes, 19 new", 20, true);
        time("21 smart strokes, 1 new", 21, true);
        time("21 plain strokes", 21, false);

        // One stroke being painted: every update draws it again, longer than before.
        for (brush_size, smart) in [(120.0, false), (120.0, true), (800.0, false), (800.0, true)] {
            // One point more than the update before, as while painting, except for the first.
            for count in [40, 41, 120, 121, 360, 361] {
                let points: Vec<Value> = (0..count)
                    .map(|p| {
                        let t = p as f32 / 360.0;
                        json!({ "x": 600.0 + 5000.0 * t,
                                "y": 2080.0 + 1500.0 * (t * 25.0).sin() * t })
                    })
                    .collect();
                let params = json!({ "lines": [{ "tool": "brush", "brushSize": brush_size,
                    "feather": 0.5, "smart": smart, "buildUp": true, "points": points }] });
                let start = std::time::Instant::now();
                generate_brush_bitmap(
                    &params,
                    2560,
                    1707,
                    2560.0 / 6240.0,
                    (0.0, 0.0),
                    BRUSH_DEFAULT_FLOW,
                    Some(&photo),
                );
                println!(
                    "growing stroke, size {brush_size}, smart {smart}, {count} points: {:.1} ms",
                    start.elapsed().as_secs_f64() * 1e3
                );
            }
        }
    }
}
