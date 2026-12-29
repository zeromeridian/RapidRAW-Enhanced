pub mod align;
#[cfg(test)]
mod fork_tests;
mod fusion;

use crate::formats::is_raw_file;
use crate::memory_budget::installed_memory;
use crate::merge::align::warp_with;
use crate::merge::fork_compat::luminance;
use crate::merge::fork_preview::{CommonArea, MEASURE_MAX_DIMENSION, affordable_preview};
use crate::merge::output::{MergeOutput, MergePreview, Rendition, encode_jpeg_base64};
use crate::merge::raster::{
    Interpolation, Raster, Rect, crop, encoded_luminance, fit_size, map_pixels, resize_area,
    srgb_decoded, srgb_encoded,
};
use crate::merge::source::{ensure_same_size, file_name, natural_key};
use crate::merge::{MergeContext, MergeSession, parse_settings};
use align::{FramePose, LensWarp, MIN_QUALITY, align_stack, fill_failed};
use fusion::{Depth, Fusion, Method, noise_floor, prepare};
use image::RgbImage;
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const ALIGN_MAX_DIMENSION: usize = 2000;
const IDENTITY_DISPLACEMENT: f64 = 0.25;
/// How far off an estimated frame may lie, of the image's long side: what aligning a frame
/// directly reaches in a hard case (2 px of 1400).
const ESTIMATE_TOLERANCE: f64 = 2.0 / 1400.0;
const DEPTH_BACKGROUND: f32 = 0.08;
/// What one frame holds per pixel while it is prepared for the full-size fusion: its image and
/// the image, band, weight, measure and validity pyramids of `fusion::prepare` (measured 77 at
/// 24 MP).
const RENDER_BYTES_PER_PIXEL: u64 = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FocusSettings {
    pub method: Method,
    pub auto_crop: bool,
}

impl Default for FocusSettings {
    fn default() -> Self {
        FocusSettings {
            method: Method::Detail,
            auto_crop: true,
        }
    }
}

struct Frame {
    path: String,
    warp: Option<LensWarp>,
    gain: f32,
    preview: Raster,
    valid: Vec<f32>,
}

pub struct FocusSession {
    frames: Vec<Frame>,
    reference: usize,
    width: usize,
    height: usize,
    common_area: CommonArea,
    rendition: Rendition,
    name_source: String,
    /// Frames in the stack at an estimated position, and frames left out of it.
    unaligned: usize,
    excluded: usize,
    preview_cache: Option<(FocusSettings, MergePreview)>,
}

struct Loaded {
    path: String,
    preview: Raster,
    measure: Raster,
    luma: Raster,
    width: usize,
    height: usize,
}

/// The gain that brings `frame` to the `reference`'s brightness (luminance rasters).
fn median_gain(reference: &Raster, frame: &Raster, valid: &[f32]) -> f32 {
    let mut ratios: Vec<f32> = (0..valid.len())
        .into_par_iter()
        .filter_map(|i| {
            if valid[i] < 1.0 {
                return None;
            }
            let r = reference.data[i];
            let f = frame.data[i];
            (r > 0.02 && f > 0.02 && r < 0.9 && f < 0.9).then(|| (r / f).ln())
        })
        .collect();
    if ratios.len() < 1000 {
        return 1.0;
    }
    let middle = ratios.len() / 2;
    let median = *ratios
        .select_nth_unstable_by(middle, |a, b| a.total_cmp(b))
        .1;
    median.exp().clamp(0.5, 2.0)
}

fn warp_frame(
    image: &Raster,
    warp: Option<&LensWarp>,
    gain: f32,
    width: usize,
    height: usize,
    interpolation: Interpolation,
) -> (Raster, Vec<f32>) {
    let (mut warped, valid) = match warp {
        Some(warp) => warp_with(image, width, height, interpolation, |x, y| {
            Some(warp.apply(x, y))
        }),
        None => (image.clone(), vec![1.0; width * height]),
    };
    if gain != 1.0 {
        warped.data.par_iter_mut().for_each(|v| *v *= gain);
    }
    (warped, valid)
}

fn is_aligned(pose: &FramePose) -> bool {
    pose.quality >= MIN_QUALITY && pose.warp.is_plausible()
}

/// The largest distance between where `a` and `b` put a point of a `width` × `height` image.
fn warp_distance(a: &LensWarp, b: &LensWarp, width: usize, height: usize) -> f64 {
    (0..25)
        .map(|i| {
            let x = (i % 5) as f64 * width as f64 / 4.0;
            let y = (i / 5) as f64 * height as f64 / 4.0;
            let ((ax, ay), (bx, by)) = (a.apply(x, y), b.apply(x, y));
            (ax - bx).hypot(ay - by)
        })
        .fold(0.0, f64::max)
}

/// Whether the position `align_stack` estimates for a frame it cannot align is worth using: the
/// aligned frames' own positions, each estimated the same way from the others, come out right.
/// They do when the camera stood on a tripod or rail, and not when it was held by hand.
fn estimates_are_reliable(poses: &[FramePose], (width, height): (usize, usize)) -> bool {
    let aligned: Vec<usize> = (0..poses.len())
        .filter(|&i| is_aligned(&poses[i]))
        .collect();
    // `fill_failed` needs four aligned frames besides the one it estimates.
    if aligned.len() < 5 {
        return false;
    }
    let mut errors: Vec<f64> = aligned
        .iter()
        .map(|&i| {
            let mut without = poses.to_vec();
            without[i] = FramePose {
                warp: LensWarp::identity(width, height),
                quality: 0.0,
            };
            fill_failed(&mut without);
            warp_distance(&without[i].warp, &poses[i].warp, width, height)
        })
        .collect();
    errors.sort_by(f64::total_cmp);
    errors[errors.len() / 2] <= ESTIMATE_TOLERANCE * width.max(height) as f64
}

/// `requested_preview`: the dialog's preview size (fork: upstream fixes 1600 px).
pub fn build_session(
    paths: &[String],
    context: &MergeContext,
    requested_preview: usize,
) -> Result<FocusSession, String> {
    let mut paths = paths.to_vec();
    paths.sort_by_cached_key(|p| natural_key(p));
    let scene = paths.iter().all(is_raw_file);
    let loader = context.loader(scene);
    let installed = installed_memory();

    context.report("Loading images...");
    let mut loaded = loader.load_all(&paths, |_, path| {
        context.report(format!("Processing '{}'", file_name(path)));
        let decoded = loader.decode(path)?;
        let image = decoded.image;
        let (width, height) = (image.width, image.height);
        let (aw, ah) = fit_size(width, height, ALIGN_MAX_DIMENSION);
        let luma = encoded_luminance(&resize_area(&image, aw, ah));
        let (mw, mh) = fit_size(width, height, MEASURE_MAX_DIMENSION);
        let measure = map_pixels(&resize_area(&image, mw, mh), 1, |p, o| o[0] = luminance(p));
        let dimension =
            affordable_preview(requested_preview, (width, height), paths.len(), installed);
        let (pw, ph) = fit_size(width, height, dimension);
        let preview = resize_area(&image, pw, ph);
        Ok(Loaded {
            path: path.to_string(),
            preview,
            measure,
            luma,
            width,
            height,
        })
    })?;
    ensure_same_size(loaded.iter().map(|l| (l.path.as_str(), l.width, l.height)))?;
    let (width, height) = (loaded[0].width, loaded[0].height);

    let count = loaded.len();
    let reference = count / 2;
    let align_scale = width as f64 / loaded[0].luma.width as f64;
    let lumas: Vec<Raster> = loaded
        .iter_mut()
        .map(|l| std::mem::replace(&mut l.luma, Raster::new(0, 0, 1)))
        .collect();
    let done = AtomicUsize::new(0);
    let poses: Vec<FramePose> = align_stack(&lumas, reference, &|_| {
        let finished = done.fetch_add(1, Ordering::SeqCst) + 1;
        context.report(format!("Aligning image {} of {}...", finished, count - 1));
    });
    let align_size = (lumas[0].width, lumas[0].height);
    drop(lumas);
    // Fork (owner 2026-12-29): a frame that cannot be aligned stays only at a reliable estimate.
    let failed = poses.iter().filter(|pose| !is_aligned(pose)).count();
    let keep_estimated = failed > 0 && estimates_are_reliable(&poses, align_size);
    let (unaligned, excluded) = if keep_estimated {
        (failed, 0)
    } else {
        (0, failed)
    };
    let kept = |pose: &FramePose| keep_estimated || is_aligned(pose);
    let reference = poses[..reference].iter().filter(|pose| kept(pose)).count();
    let (loaded, poses): (Vec<Loaded>, Vec<FramePose>) = loaded
        .into_iter()
        .zip(poses)
        .filter(|(l, pose)| {
            let keep = kept(pose);
            if !keep {
                log::warn!("merge: '{}' left out, not aligned", file_name(&l.path));
            }
            keep
        })
        .unzip();
    if loaded.len() < 2 {
        return Err("The images could not be aligned with each other.".to_string());
    }

    let reference_measure = loaded[reference].measure.clone();
    let measure_size = (reference_measure.width, reference_measure.height);
    let measure_scale = width as f64 / measure_size.0 as f64;
    let (pw, ph) = (loaded[0].preview.width, loaded[0].preview.height);
    let preview_scale = width as f64 / pw as f64;
    let (frames, coverage): (Vec<Frame>, Vec<Vec<f32>>) = loaded
        .into_par_iter()
        .zip(poses.into_par_iter())
        .enumerate()
        .map(|(i, (l, pose))| {
            let full = pose.warp.rescaled(align_scale);
            let warp = (i != reference
                && !pose.warp.is_identity()
                && full.max_displacement(width, height) >= IDENTITY_DISPLACEMENT)
                .then_some(full);
            let (measure, covered) = warp_frame(
                &l.measure,
                warp.map(|w| w.rescaled(1.0 / measure_scale)).as_ref(),
                1.0,
                measure_size.0,
                measure_size.1,
                Interpolation::Bilinear,
            );
            let gain = if i == reference {
                1.0
            } else {
                median_gain(&reference_measure, &measure, &covered)
            };
            let (preview, valid) = warp_frame(
                &l.preview,
                warp.map(|w| w.rescaled(1.0 / preview_scale)).as_ref(),
                gain,
                pw,
                ph,
                Interpolation::Bilinear,
            );
            let frame = Frame {
                path: l.path,
                warp,
                gain,
                preview,
                valid,
            };
            (frame, covered)
        })
        .unzip();
    let coverage: Vec<&[f32]> = coverage.iter().map(Vec::as_slice).collect();
    let common_area = CommonArea::new(&coverage, measure_size, (width, height));

    let rendition = Rendition::for_sources(scene, &frames[reference].path, context.settings);
    Ok(FocusSession {
        frames,
        reference,
        width,
        height,
        common_area,
        rendition,
        name_source: paths[0].clone(),
        unaligned,
        excluded,
        preview_cache: None,
    })
}

fn depth_image(
    depth: &Depth,
    noise: f32,
    preview: (usize, usize),
    count: usize,
    rect: &Rect,
) -> RgbImage {
    let denominator = (count.max(2) - 1) as f32;
    let sx = depth.width as f32 / preview.0 as f32;
    let sy = depth.height as f32 / preview.1 as f32;
    RgbImage::from_fn(rect.width as u32, rect.height as u32, |x, y| {
        let dx = (((rect.x + x as usize) as f32 + 0.5) * sx) as usize;
        let dy = (((rect.y + y as usize) as f32 + 0.5) * sy) as usize;
        let index = dy.min(depth.height - 1) * depth.width + dx.min(depth.width - 1);
        let t = depth.labels[index] as f32 / denominator;
        let confidence = ((depth.best[index] / noise - 1.0) / 3.0).clamp(0.0, 1.0);
        let ramp = |a: f32, b: f32, c: f32| {
            let v = if t < 0.5 {
                a + (b - a) * t * 2.0
            } else {
                b + (c - b) * (t - 0.5) * 2.0
            };
            let v = DEPTH_BACKGROUND + (v - DEPTH_BACKGROUND) * confidence;
            (v * 255.0).round().clamp(0.0, 255.0) as u8
        };
        image::Rgb([
            ramp(0.10, 0.20, 0.98),
            ramp(0.12, 0.72, 0.85),
            ramp(0.45, 0.62, 0.25),
        ])
    })
}

impl MergeSession for FocusSession {
    /// The frames' previews are made at the session's size (`build_session`).
    fn preview(&mut self, settings: &Value, _max_dimension: usize) -> Result<MergePreview, String> {
        let settings: FocusSettings = parse_settings(settings)?;
        if let Some((cached, preview)) = &self.preview_cache
            && *cached == settings
        {
            return Ok(preview.clone());
        }
        let (pw, ph) = (self.frames[0].preview.width, self.frames[0].preview.height);
        let noise = noise_floor(&srgb_encoded(&self.frames[self.reference].preview));
        let mut fusion = Fusion::new(pw, ph, true);
        for (i, frame) in self.frames.iter().enumerate() {
            let contribution = prepare(
                &srgb_encoded(&frame.preview),
                &frame.valid,
                settings.method,
                noise,
                true,
            );
            fusion.accumulate(i, contribution);
        }
        let (fused, labels) = fusion.finish();
        let (rect, full) = self.common_area.crop_rects(settings.auto_crop, (pw, ph));
        let image = srgb_decoded(crop(fused, &rect).into_owned());
        let depth = labels.expect("preview fusion tracks depth");
        let preview = MergePreview {
            base64: encode_jpeg_base64(&self.rendition.to_srgb8(&image))?,
            overlay_base64: Some(encode_jpeg_base64(&depth_image(
                &depth,
                noise,
                (pw, ph),
                self.frames.len(),
                &rect,
            ))?),
            width: full.width,
            height: full.height,
            image_count: self.frames.len(),
            unaligned_count: self.unaligned,
            excluded_count: self.excluded,
            ..Default::default()
        };
        self.preview_cache = Some((settings, preview.clone()));
        Ok(preview)
    }

    fn render(&mut self, settings: &Value, context: &MergeContext) -> Result<MergeOutput, String> {
        let settings: FocusSettings = parse_settings(settings)?;
        let scene = matches!(self.rendition, Rendition::Scene { .. });
        let loader = context.loader(scene);
        let (width, height) = (self.width, self.height);
        let load = |index: usize, path: &str| -> Result<(Raster, Vec<f32>), String> {
            context.report(format!("Stacking '{}'", file_name(path)));
            let frame = &self.frames[index];
            let decoded = loader.decode(path)?;
            let (warped, valid) = warp_frame(
                &decoded.image,
                frame.warp.as_ref(),
                frame.gain,
                width,
                height,
                Interpolation::Bicubic,
            );
            Ok((srgb_encoded(&warped), valid))
        };

        let reference_path = self.frames[self.reference].path.clone();
        let (reference_image, reference_valid) = load(self.reference, &reference_path)?;
        let noise = noise_floor(&reference_image);
        let fusion = Mutex::new(Fusion::new(width, height, false));
        fusion.lock().unwrap().accumulate(
            self.reference,
            prepare(
                &reference_image,
                &reference_valid,
                settings.method,
                noise,
                false,
            ),
        );
        drop(reference_image);

        let others: Vec<String> = self
            .frames
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != self.reference)
            .map(|(_, f)| f.path.clone())
            .collect();
        let indices: Vec<usize> = (0..self.frames.len())
            .filter(|&i| i != self.reference)
            .collect();
        let frame_bytes = (width * height) as u64 * RENDER_BYTES_PER_PIXEL;
        loader.load_all_reserving(&others, frame_bytes, |slot, path| {
            let index = indices[slot];
            let (image, valid) = load(index, path)?;
            let contribution = prepare(&image, &valid, settings.method, noise, false);
            drop(image);
            fusion.lock().unwrap().accumulate(index, contribution);
            Ok(())
        })?;

        let (fused, _) = fusion
            .into_inner()
            .map_err(|_| "Stacking the images failed unexpectedly.".to_string())?
            .finish();
        let (_, rect) = self
            .common_area
            .crop_rects(settings.auto_crop, (width, height));
        Ok(MergeOutput {
            image: srgb_decoded(crop(fused, &rect).into_owned()),
            rendition: self.rendition,
            suffix: "FocusStack",
            name_source: self.name_source.clone(),
            metadata_source: self.frames[self.reference].path.clone(),
            keeps_lens_geometry: true,
            // The reference frame, never warped, covers the whole image.
            coverage: None,
            sources: self.frames.iter().map(|f| f.path.clone()).collect(),
        })
    }
}
