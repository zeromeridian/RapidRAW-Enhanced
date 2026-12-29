mod exposure_fusion;
#[cfg(test)]
mod fork_tests;
mod radiance;

use crate::exif_processing::{read_exposure_time_secs, read_iso};
use crate::formats::is_raw_file;
use crate::image_processing::GpuContext;
use crate::merge::align::{AlignmentFeatures, estimate_transform, max_displacement, scaled, warp};
use crate::merge::flow::{FlowEstimator, FlowField, align, warp_along};
use crate::merge::fork_compat::luminance;
use crate::merge::fork_preview::{CommonArea, MEASURE_MAX_DIMENSION};
use crate::merge::output::{MergeOutput, MergePreview, Rendition, encode_jpeg_base64};
use crate::merge::raster::{
    Interpolation, Raster, Rect, crop, fit_size, map_pixels, median, percentile, resize_area,
    tone_gray,
};
use crate::merge::source::{SourceLoader, ensure_same_size, file_name};
use crate::merge::{MergeContext, MergeSession, parse_settings};
use exposure_fusion::ExposureFusion;
use image::RgbImage;
use nalgebra::Matrix3;
use radiance::{
    Accumulator, FrameRole, GhostSensitivity, Ghosts, PreviewFrame, exposure_ratio, find_ghosts,
    mix_selected,
};
use rayon::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::sync::Mutex;

const DETECTION_MAX_DIMENSION: usize = 2000;
const IDENTITY_DISPLACEMENT: f64 = 0.3;
const CLIP_PERCENTILE: f64 = 0.999;
const MAX_RATIO_CORRECTION: f64 = 2.0;
const MIDTONE: f32 = 0.36;
const FLOW_HEADROOM: f32 = 0.9;

/// The overlay's red covers the picture this much where deghosting acts fully.
const OVERLAY_OPACITY: f32 = 0.6;

/// Lightroom's Deghost Amount (fork, owner 2026-12-29): how much movement between the frames is
/// removed. Upstream always works at Medium's values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Deghost {
    #[default]
    None,
    Low,
    Medium,
    High,
}

impl Deghost {
    fn sensitivity(self) -> Option<GhostSensitivity> {
        let (threshold, spread, feather) = match self {
            Deghost::None => return None,
            Deghost::Low => (0.4, 2, 2.0),
            Deghost::Medium => (0.25, 4, 4.0),
            Deghost::High => (0.15, 8, 4.0),
        };
        Some(GhostSensitivity {
            threshold,
            spread,
            feather,
        })
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HdrSettings {
    pub auto_crop: bool,
    pub deghost: Deghost,
}

impl Default for HdrSettings {
    fn default() -> Self {
        HdrSettings {
            auto_crop: true,
            deghost: Deghost::default(),
        }
    }
}

struct Frame {
    path: String,
    exposure: f64,
    transform: Matrix3<f64>,
    /// Aligned to the reference, at `MEASURE_MAX_DIMENSION`: what the saved file depends on is
    /// measured here, and which of its pixels the frame covers.
    measured: Raster,
    valid: Vec<f32>,
    /// As shot, at the preview's size.
    preview: Raster,
}

enum Merge {
    Radiance(Box<Radiance>),
    Fusion,
}

/// A frame as shot, for lining up moved parts.
struct Source {
    measured: Raster,
    detection: Raster,
}

/// How RAW frames merge: into scene light, without what moved when deghosting is on.
struct Radiance {
    clip: f32,
    sources: Vec<Source>,
    estimator: Option<FlowEstimator>,
    /// The local movement of each frame once a Deghost Amount needed it; the inner `None` when it
    /// could not be measured.
    flows: Vec<Option<Option<FlowField>>>,
    deghost: Deghost,
    ghosts: Ghosts,
}

pub struct HdrSession {
    frames: Vec<Frame>,
    reference: usize,
    merge: Merge,
    rendition: Rendition,
    width: usize,
    height: usize,
    common_area: CommonArea,
    unaligned: usize,
    name_source: String,
    /// The preview merged with the current Deghost Amount, once shown.
    merged_preview: Option<Raster>,
}

struct Loaded {
    path: String,
    exif_exposure: Option<f64>,
    preview: Raster,
    measured: Raster,
    detection: Raster,
    width: usize,
    height: usize,
}

fn exif_exposure(path: &str, bytes: &[u8]) -> Option<f64> {
    let time = read_exposure_time_secs(path, bytes)? as f64;
    let iso = read_iso(path, bytes).unwrap_or(100) as f64;
    (time > 0.0 && iso > 0.0).then_some(time * iso)
}

fn frame_role(frames: &[Frame], reference: usize, index: usize) -> FrameRole {
    FrameRole {
        exposure: frames[index].exposure as f32,
        darkest: index == 0,
        reference: index == reference,
    }
}

/// `preview_dimension`: the preview's longest side (fork: the dialog's preview area, where
/// upstream fixes 1600 px).
fn load_frames(
    loader: &SourceLoader,
    paths: &[String],
    context: &MergeContext,
    preview_dimension: usize,
) -> Result<Vec<Loaded>, String> {
    let loaded = loader.load_all(paths, |_, path| {
        context.report(format!("Processing '{}'", file_name(path)));
        let decoded = loader.decode(path)?;
        let exif_exposure = exif_exposure(path, &decoded.file_bytes);
        let image = decoded.image;
        let (width, height) = (image.width, image.height);
        let (dw, dh) = fit_size(width, height, DETECTION_MAX_DIMENSION);
        let detection = map_pixels(&resize_area(&image, dw, dh), 1, |p, o| o[0] = luminance(p));
        let (mw, mh) = fit_size(width, height, MEASURE_MAX_DIMENSION);
        let measured = resize_area(&image, mw, mh);
        let (pw, ph) = fit_size(width, height, preview_dimension);
        let preview = resize_area(&image, pw, ph);
        Ok(Loaded {
            path: path.to_string(),
            exif_exposure,
            preview,
            measured,
            detection,
            width,
            height,
        })
    })?;
    ensure_same_size(loaded.iter().map(|l| (l.path.as_str(), l.width, l.height)))?;
    Ok(loaded)
}

fn local_flow(
    estimator: &FlowEstimator,
    frames: &[Frame],
    sources: &[Source],
    reference: usize,
    index: usize,
    width: usize,
) -> Option<FlowField> {
    let target = &sources[reference].detection;
    let detection = &sources[index].detection;
    let (dw, dh) = (target.width, target.height);
    let factor = width as f64 / dw as f64;
    let transform = &frames[index].transform;
    let warped = if *transform == Matrix3::identity() {
        detection.clone()
    } else {
        warp(
            detection,
            &scaled(transform, factor),
            dw,
            dh,
            Interpolation::Bilinear,
        )
        .0
    };
    let clip = |image: &Raster| percentile(image.data.clone(), CLIP_PERCENTILE);
    let scale = (frames[reference].exposure / frames[index].exposure) as f32;
    let cap = FLOW_HEADROOM * (clip(detection) * scale).min(clip(target));
    let radiance =
        |image: &Raster, gain: f32| map_pixels(image, 1, |p, o| o[0] = (p[0] * gain).min(cap));
    let anchor = radiance(target, 1.0);
    let gain = MIDTONE / median(anchor.data.clone()).max(1e-6);
    estimator.estimate(
        &tone_gray(&anchor, gain),
        &tone_gray(&radiance(&warped, scale), gain),
    )
}

fn align_frames(
    loaded: Vec<Loaded>,
    mut exposures: Vec<f64>,
) -> (Vec<Frame>, Vec<Source>, usize, usize) {
    let medians: Vec<f32> = loaded
        .iter()
        .map(|l| median(l.detection.data.clone()))
        .collect();
    let mut order: Vec<usize> = (0..loaded.len()).collect();
    order.sort_by(|&a, &b| {
        exposures[a]
            .total_cmp(&exposures[b])
            .then(medians[a].total_cmp(&medians[b]))
    });
    let mut slots: Vec<Option<Loaded>> = loaded.into_iter().map(Some).collect();
    let loaded: Vec<Loaded> = order.iter().map(|&i| slots[i].take().unwrap()).collect();
    exposures = order.iter().map(|&i| exposures[i]).collect();
    let reference = (loaded.len() - 1) / 2;
    let reference_exposure = exposures[reference];
    exposures.iter_mut().for_each(|e| *e /= reference_exposure);

    let (width, height) = (loaded[0].width, loaded[0].height);
    let detection_scale = 0.36 / medians[order[reference]].max(1e-6);
    let features: Vec<AlignmentFeatures> = loaded
        .par_iter()
        .zip(&exposures)
        .map(|(l, &e)| {
            AlignmentFeatures::detect(
                &tone_gray(&l.detection, detection_scale / e as f32),
                width,
                height,
            )
        })
        .collect();
    let mut transforms = vec![Matrix3::identity(); loaded.len()];
    let mut unaligned = 0;
    let neighbours = (0..reference)
        .rev()
        .map(|k| (k, k + 1))
        .chain((reference + 1..loaded.len()).map(|k| (k, k - 1)));
    for (k, toward) in neighbours {
        let step = estimate_transform(&features[toward], &features[k]);
        if step.is_none() {
            unaligned += 1;
        }
        transforms[k] = step.unwrap_or_else(Matrix3::identity) * transforms[toward];
    }
    drop(features);
    for t in transforms.iter_mut() {
        if max_displacement(t, width as f64, height as f64) < IDENTITY_DISPLACEMENT {
            *t = Matrix3::identity();
        }
    }

    let measured_scale = width as f64 / loaded[0].measured.width as f64;
    let (frames, sources) = loaded
        .into_par_iter()
        .zip(transforms.into_par_iter())
        .zip(exposures.into_par_iter())
        .map(|((l, transform), exposure)| {
            let local = scaled(&transform, measured_scale);
            let (measured, valid) =
                align(l.measured.clone(), &local, None, Interpolation::Bilinear);
            let frame = Frame {
                path: l.path,
                exposure,
                transform,
                measured,
                valid,
                preview: l.preview,
            };
            let source = Source {
                measured: l.measured,
                detection: l.detection,
            };
            (frame, source)
        })
        .unzip();
    (frames, sources, reference, unaligned)
}

fn refine_exposures(clip: f32, frames: &mut [Frame], reference: usize) {
    let n = frames.len();
    let steps: Vec<f64> = (0..n - 1)
        .map(|k| {
            let nominal = frames[k + 1].exposure / frames[k].exposure;
            match exposure_ratio(
                clip,
                (&frames[k].measured, &frames[k].valid),
                (&frames[k + 1].measured, &frames[k + 1].valid),
            ) {
                Some(r) if (r / nominal).ln().abs() < MAX_RATIO_CORRECTION.ln() => r,
                _ => nominal,
            }
        })
        .collect();
    let mut refined = vec![1.0f64; n];
    for k in (0..reference).rev() {
        refined[k] = refined[k + 1] / steps[k];
    }
    for k in reference + 1..n {
        refined[k] = refined[k - 1] * steps[k - 1];
    }
    for (frame, exposure) in frames.iter_mut().zip(refined) {
        frame.exposure = exposure;
    }
}

impl Radiance {
    /// Measures the bracket's clipping point and, into `frames`, its exposures; nothing is
    /// deghosted yet.
    fn measure(
        frames: &mut [Frame],
        sources: Vec<Source>,
        reference: usize,
        gpu: Option<&GpuContext>,
    ) -> Self {
        let clip = frames
            .iter()
            .map(|f| {
                let green: Vec<f32> = f
                    .measured
                    .data
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|p| p[1])
                    .collect();
                percentile(green, CLIP_PERCENTILE)
            })
            .fold(0.0f32, f32::max)
            .max(1e-3);
        refine_exposures(clip, frames, reference);
        Radiance {
            clip,
            sources,
            estimator: FlowEstimator::new(gpu),
            flows: frames.iter().map(|_| None).collect(),
            deghost: Deghost::None,
            ghosts: Ghosts::none(frames.len()),
        }
    }

    /// Finds what `deghost` removes from `frames` of full-size `width`.
    fn set_deghost(&mut self, deghost: Deghost, frames: &[Frame], reference: usize, width: usize) {
        self.deghost = deghost;
        let Some(sensitivity) = deghost.sensitivity() else {
            self.ghosts = Ghosts::none(frames.len());
            return;
        };
        let compared: Vec<PreviewFrame> = (0..frames.len())
            .map(|i| PreviewFrame {
                image: &frames[i].measured,
                valid: &frames[i].valid,
                role: frame_role(frames, reference, i),
            })
            .collect();
        let (sources, estimator, flows) = (&self.sources, &self.estimator, &mut self.flows);
        let mut refine = |index: usize| {
            let flow = flows[index]
                .get_or_insert_with(|| {
                    let estimator = estimator.as_ref()?;
                    local_flow(estimator, frames, sources, reference, index, width)
                })
                .as_ref()?;
            let measured = &sources[index].measured;
            let factor = width as f64 / measured.width as f64;
            let local = scaled(&frames[index].transform, factor);
            Some(warp_along(measured, &local, flow, Interpolation::Bilinear))
        };
        self.ghosts = find_ghosts(self.clip, sensitivity, &compared, reference, &mut refine);
    }

    /// Where frame `index` takes its locally lined-up version, and the movement it follows.
    fn local_alignment(&self, index: usize) -> Option<(&FlowField, &Raster)> {
        let flow = self.flows[index].as_ref()?.as_ref()?;
        Some((flow, self.ghosts.selections[index].as_ref()?))
    }

    /// `picture` (the part `rect` of a `width` × `height` preview) with red where a frame was left
    /// out or lined up locally.
    fn overlay(
        &self,
        picture: &RgbImage,
        rect: &Rect,
        (width, height): (usize, usize),
    ) -> RgbImage {
        let maps: Vec<&Raster> = (self.ghosts.masks.iter())
            .chain(&self.ghosts.selections)
            .flatten()
            .collect();
        let mut overlay = picture.clone();
        overlay
            .par_enumerate_pixels_mut()
            .for_each(|(x, y, pixel)| {
                let mut sample = [0.0f32; 1];
                let strongest = maps.iter().fold(0.0f32, |strongest, map| {
                    map.bilinear(
                        (rect.x as f32 + x as f32 + 0.5) * map.width as f32 / width as f32 - 0.5,
                        (rect.y as f32 + y as f32 + 0.5) * map.height as f32 / height as f32 - 0.5,
                        &mut sample,
                    );
                    strongest.max(sample[0])
                });
                let opacity = OVERLAY_OPACITY * strongest.clamp(0.0, 1.0);
                for (channel, red) in pixel.0.iter_mut().zip([255.0f32, 0.0, 0.0]) {
                    let value = f32::from(*channel);
                    *channel = (value + opacity * (red - value)).round() as u8;
                }
            });
        overlay
    }
}

fn fuse(frames: &[(Raster, Vec<f32>)]) -> Raster {
    let (width, height) = (frames[0].0.width, frames[0].0.height);
    let weights: Vec<Vec<f32>> = frames
        .iter()
        .map(|(image, valid)| exposure_fusion::weights(image, valid))
        .collect();
    let total = sum_maps(&weights, width * height);
    let mut fusion = ExposureFusion::new(width, height);
    for ((image, _), w) in frames.iter().zip(&weights) {
        fusion.add(image, w, &total);
    }
    fusion.finish()
}

fn sum_maps(maps: &[Vec<f32>], len: usize) -> Vec<f32> {
    let mut total = vec![0.0f32; len];
    for map in maps {
        add_into(&mut total, map);
    }
    total
}

fn add_into(total: &mut [f32], map: &[f32]) {
    total
        .par_iter_mut()
        .zip(map.par_iter())
        .for_each(|(t, &v)| *t += v);
}

pub fn build_session(
    paths: &[String],
    context: &MergeContext,
    preview_dimension: usize,
) -> Result<HdrSession, String> {
    let scene = paths.iter().all(is_raw_file);
    let loader = context.loader(scene);
    context.report("Loading images...");
    let loaded = load_frames(&loader, paths, context, preview_dimension)?;
    let exposures: Vec<f64> = if loaded.iter().all(|l| l.exif_exposure.is_some()) {
        loaded.iter().filter_map(|l| l.exif_exposure).collect()
    } else {
        loaded
            .iter()
            .map(|l| median(l.detection.data.clone()).max(1e-6) as f64)
            .collect()
    };
    let (width, height) = (loaded[0].width, loaded[0].height);

    context.report("Aligning images...");
    let (mut frames, sources, reference, unaligned) = align_frames(loaded, exposures);

    context.report("Merging exposures...");
    let coverage: Vec<&[f32]> = frames.iter().map(|f| f.valid.as_slice()).collect();
    let measured_size = (frames[0].measured.width, frames[0].measured.height);
    let common_area = CommonArea::new(&coverage, measured_size, (width, height));
    let merge = if scene {
        let radiance = Radiance::measure(&mut frames, sources, reference, context.gpu);
        Merge::Radiance(Box::new(radiance))
    } else {
        Merge::Fusion
    };
    // Fork: previewed with the look the DNG opens with (decision 6); upstream switches to AgX.
    let rendition = Rendition::for_sources(scene, &frames[reference].path, context.settings);

    Ok(HdrSession {
        frames,
        reference,
        merge,
        rendition,
        width,
        height,
        common_area,
        unaligned,
        name_source: paths[0].clone(),
        merged_preview: None,
    })
}

impl HdrSession {
    /// Deghosts by `deghost`, unless the session already does.
    fn set_deghost(&mut self, deghost: Deghost) {
        if let Merge::Radiance(radiance) = &mut self.merge
            && radiance.deghost != deghost
        {
            radiance.set_deghost(deghost, &self.frames, self.reference, self.width);
            self.merged_preview = None;
        }
    }

    /// `image`, frame `index` at any size, lined up with the reference.
    fn align_frame(
        &self,
        index: usize,
        image: Raster,
        interpolation: Interpolation,
    ) -> (Raster, Vec<f32>) {
        let factor = self.width as f64 / image.width as f64;
        let transform = scaled(&self.frames[index].transform, factor);
        let local_alignment = match &self.merge {
            Merge::Radiance(radiance) => radiance.local_alignment(index),
            Merge::Fusion => None,
        };
        let Some((flow, selection)) = local_alignment else {
            return align(image, &transform, None, interpolation);
        };
        let (local, local_valid) = warp_along(&image, &transform, flow, interpolation);
        let (mut aligned, mut valid) = align(image, &transform, None, interpolation);
        mix_selected(&mut aligned, &mut valid, &local, &local_valid, selection);
        (aligned, valid)
    }

    fn merge_preview(&self) -> Raster {
        let aligned = |index: usize| {
            let preview = self.frames[index].preview.clone();
            self.align_frame(index, preview, Interpolation::Bilinear)
        };
        match &self.merge {
            Merge::Radiance(radiance) => {
                let size = &self.frames[0].preview;
                let mut accumulator = Accumulator::new(size.width, size.height);
                for (index, mask) in radiance.ghosts.masks.iter().enumerate() {
                    let role = frame_role(&self.frames, self.reference, index);
                    let (image, valid) = aligned(index);
                    accumulator.add(radiance.clip, role, &image, &valid, mask.as_ref());
                }
                accumulator.finish()
            }
            Merge::Fusion => {
                let frames: Vec<_> = (0..self.frames.len()).map(aligned).collect();
                fuse(&frames)
            }
        }
    }

    fn load_aligned(
        &self,
        loader: &SourceLoader,
        index: usize,
    ) -> Result<(Raster, Vec<f32>), String> {
        let image = loader.decode(&self.frames[index].path)?.image;
        Ok(self.align_frame(index, image, Interpolation::Bicubic))
    }

    fn render_radiance(
        &self,
        radiance: &Radiance,
        loader: &SourceLoader,
        context: &MergeContext,
    ) -> Result<Raster, String> {
        let accumulator = Mutex::new(Accumulator::new(self.width, self.height));
        let paths: Vec<String> = self.frames.iter().map(|f| f.path.clone()).collect();
        loader.load_all(&paths, |index, path| {
            context.report(format!("Merging '{}'", file_name(path)));
            let (aligned, valid) = self.load_aligned(loader, index)?;
            accumulator.lock().unwrap().add(
                radiance.clip,
                frame_role(&self.frames, self.reference, index),
                &aligned,
                &valid,
                radiance.ghosts.masks[index].as_ref(),
            );
            Ok(())
        })?;
        Ok(accumulator
            .into_inner()
            .map_err(|_| "Merging the images failed unexpectedly.".to_string())?
            .finish())
    }

    fn render_fusion(
        &self,
        loader: &SourceLoader,
        context: &MergeContext,
    ) -> Result<Raster, String> {
        let paths: Vec<String> = self.frames.iter().map(|f| f.path.clone()).collect();
        let total = Mutex::new(vec![0.0f32; self.width * self.height]);
        loader.load_all(&paths, |index, path| {
            context.report(format!("Weighting '{}'", file_name(path)));
            let (aligned, valid) = self.load_aligned(loader, index)?;
            let weights = exposure_fusion::weights(&aligned, &valid);
            add_into(&mut total.lock().unwrap(), &weights);
            Ok(())
        })?;
        let total = total
            .into_inner()
            .map_err(|_| "Merging the images failed unexpectedly.".to_string())?;
        let fusion = Mutex::new(ExposureFusion::new(self.width, self.height));
        loader.load_all(&paths, |index, path| {
            context.report(format!("Blending '{}'", file_name(path)));
            let (aligned, valid) = self.load_aligned(loader, index)?;
            let weights = exposure_fusion::weights(&aligned, &valid);
            fusion.lock().unwrap().add(&aligned, &weights, &total);
            Ok(())
        })?;
        Ok(fusion
            .into_inner()
            .map_err(|_| "Merging the images failed unexpectedly.".to_string())?
            .finish())
    }
}

impl MergeSession for HdrSession {
    /// The merged preview is made at the session's size (`build_session`).
    fn preview(&mut self, settings: &Value, _max_dimension: usize) -> Result<MergePreview, String> {
        let settings: HdrSettings = parse_settings(settings)?;
        self.set_deghost(settings.deghost);
        let merged = match self.merged_preview.take() {
            Some(merged) => merged,
            None => self.merge_preview(),
        };
        let merged = self.merged_preview.insert(merged);
        let size = (merged.width, merged.height);
        let (rect, full) = self.common_area.crop_rects(settings.auto_crop, size);
        let display = self.rendition.to_srgb8(&crop(&*merged, &rect));
        let overlay = match &self.merge {
            Merge::Radiance(radiance) if radiance.deghost != Deghost::None => {
                Some(radiance.overlay(&display, &rect, size))
            }
            _ => None,
        };
        Ok(MergePreview {
            base64: encode_jpeg_base64(&display)?,
            overlay_base64: overlay.as_ref().map(encode_jpeg_base64).transpose()?,
            can_deghost: matches!(self.merge, Merge::Radiance(_)),
            width: full.width,
            height: full.height,
            image_count: self.frames.len(),
            unaligned_count: self.unaligned,
            ..Default::default()
        })
    }

    fn render(&mut self, settings: &Value, context: &MergeContext) -> Result<MergeOutput, String> {
        let settings: HdrSettings = parse_settings(settings)?;
        self.set_deghost(settings.deghost);
        let merged = match &self.merge {
            Merge::Radiance(radiance) => {
                self.render_radiance(radiance, &context.loader(true), context)?
            }
            Merge::Fusion => self.render_fusion(&context.loader(false), context)?,
        };
        let size = (self.width, self.height);
        let (_, rect) = self.common_area.crop_rects(settings.auto_crop, size);
        Ok(MergeOutput {
            image: crop(merged, &rect).into_owned(),
            rendition: self.rendition,
            suffix: "HDR",
            name_source: self.name_source.clone(),
            metadata_source: self.frames[self.reference].path.clone(),
            keeps_lens_geometry: true,
            // Fork: no `tone_mapper` (upstream sets AgX); the DNG opens with the RAW defaults
            // (decision 6).
            coverage: None,
            sources: self.frames.iter().map(|f| f.path.clone()).collect(),
        })
    }
}
