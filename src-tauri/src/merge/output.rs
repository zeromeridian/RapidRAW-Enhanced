use crate::app_settings::AppSettings;
use crate::exif_processing::{save_converted_image, source_exif, write_exif_map_sidecar};
use crate::file_management::{parse_virtual_path, record_merge_sources, xmp_sync_for_path};
use crate::formats::is_raw_file;
use crate::merge::dng::{DngDescription, encode_linear_dng};
use crate::merge::fork_compat::{srgb_transfer, write_unique_output};
use crate::merge::panorama::projection::Projection;
use crate::merge::raster::Raster;
use base64::{Engine as _, engine::general_purpose};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageBuffer, Rgb, RgbImage};
use rayon::prelude::*;
use serde::Serialize;
use std::io::Cursor;
use std::path::{Path, PathBuf};

const PREVIEW_JPEG_QUALITY: u8 = 90;
const LENS_KEYS: [&str; 6] = [
    "LensModel",
    "LensMake",
    "LensSpecification",
    "LensSerialNumber",
    "FocalLength",
    "FocalLengthIn35mmFilm",
];

/// How a merge's linear result is shown and saved: display-referred sources (JPEG, TIFF) as
/// an sRGB TIFF; RAW sources as scene light in a linear DNG, previewed with the look the DNG
/// opens with (fork: the default tone mapper of an unedited RAW, `tone_mapper`, and the
/// reference frame's compensation `exposure`, which the DNG stores as BaselineExposure).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rendition {
    Display,
    Scene { exposure: f32, tone_mapper: u32 },
}

impl Rendition {
    pub fn for_sources(scene_referred: bool, reference: &str, settings: &AppSettings) -> Self {
        if !scene_referred {
            return Rendition::Display;
        }
        let exposure = if is_raw_file(reference) {
            crate::baseline_exposure::natural_exposure_ev(reference)
        } else {
            0.0
        };
        Rendition::Scene {
            exposure,
            tone_mapper: crate::tone_mapping::default_tone_mapper_mode(true, settings),
        }
    }

    pub fn to_srgb8(self, image: &Raster) -> RgbImage {
        let (width, height) = (image.width as u32, image.height as u32);
        match self {
            Rendition::Display => {
                let transfer = srgb_transfer();
                let encoded = image
                    .data
                    .par_iter()
                    .map(|v| (transfer.encode(v.max(0.0)).min(1.0) * 255.0).round() as u8)
                    .collect();
                RgbImage::from_raw(width, height, encoded)
            }
            Rendition::Scene {
                exposure,
                tone_mapper,
            } => {
                let linear = image::Rgb32FImage::from_raw(width, height, image.data.clone())
                    .expect("preview buffer matches its dimensions");
                let mut preview = DynamicImage::ImageRgb32F(linear);
                crate::tone_mapping::apply_cpu_default_look(
                    &mut preview,
                    true,
                    tone_mapper,
                    || exposure,
                );
                Some(preview.to_rgb8())
            }
        }
        .expect("preview buffer matches its dimensions")
    }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct MergePreview {
    pub base64: String,
    /// A second picture of the merge: a focus stack's depth map, an HDR merge's deghosted areas.
    pub overlay_base64: Option<String>,
    /// Whether this merge offers Deghost Amount (fork): HDR merges of RAW photos do.
    pub can_deghost: bool,
    pub width: usize,
    pub height: usize,
    pub image_count: usize,
    pub excluded_count: usize,
    pub unaligned_count: usize,
    pub projection: Option<Projection>,
}

pub fn encode_jpeg_base64(image: &RgbImage) -> Result<String, String> {
    let mut buf = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut buf, PREVIEW_JPEG_QUALITY)
        .encode_image(image)
        .map_err(|e| format!("Failed to encode the preview: {}", e))?;
    Ok(format!(
        "data:image/jpeg;base64,{}",
        general_purpose::STANDARD.encode(buf.get_ref())
    ))
}

pub struct MergeOutput {
    pub image: Raster,
    pub rendition: Rendition,
    pub suffix: &'static str,
    pub name_source: String,
    pub metadata_source: String,
    pub keeps_lens_geometry: bool,
    /// Which pixels the sources cover (one channel, 1 or 0) when some are not: a DNG marks
    /// the rest transparent, which Lightroom and ThisIsRAW show white (fork, owner
    /// 2026-12-28).
    pub coverage: Option<Raster>,
    /// The photos merged, recorded with the output (fork, decision 5).
    pub sources: Vec<String>,
}

/// The folder and file stem of a merge's output: beside `name_source`, named
/// `<stem>-<suffix>` (decision 8, Lightroom's style; upstream `<stem>_<suffix>`).
fn output_location(name_source: &str, suffix: &str) -> Result<(PathBuf, String), String> {
    let (first_path, _) = parse_virtual_path(name_source);
    let parent_dir = first_path
        .parent()
        .ok_or_else(|| "Could not determine the folder of the first image.".to_string())?;
    let stem = first_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| suffix.to_lowercase());
    Ok((parent_dir.to_path_buf(), format!("{}-{}", stem, suffix)))
}

pub fn write_output(
    name_source: &str,
    suffix: &str,
    extension: &str,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    let (dir, stem) = output_location(name_source, suffix)?;
    write_unique_output(&dir, &stem, extension, bytes)
        .map_err(|e| format!("Failed to save the merged image: {}", e))
}

/// Saves a display-referred result as a 16-bit sRGB TIFF with the source's EXIF embedded.
fn save_display_tiff(
    image: &Raster,
    name_source: &str,
    suffix: &str,
    metadata_source: &str,
) -> Result<PathBuf, String> {
    let transfer = srgb_transfer();
    let data: Vec<u16> = image
        .data
        .par_iter()
        .map(|v| (transfer.encode(v.max(0.0)).min(1.0) * 65535.0).round() as u16)
        .collect();
    let rgb =
        ImageBuffer::<Rgb<u16>, Vec<u16>>::from_raw(image.width as u32, image.height as u32, data)
            .ok_or("Failed to create the merged image.")?;
    let (dir, stem) = output_location(name_source, suffix)?;
    let path = crate::file_management::unique_output_path(&dir, &stem, "tiff");
    save_converted_image(&DynamicImage::ImageRgb16(rgb), &path, metadata_source)?;
    Ok(path)
}

pub fn save_output(output: MergeOutput, settings: &AppSettings) -> Result<String, String> {
    let mut exif = source_exif(&output.metadata_source);
    if !output.keeps_lens_geometry {
        for key in LENS_KEYS {
            exif.remove(key);
        }
    }

    let path = match output.rendition {
        Rendition::Scene { exposure, .. } => {
            let text = |key: &str| {
                exif.get(key)
                    .map(|v| v.trim().trim_matches('"').to_string())
            };
            let make = text("Make").unwrap_or_default();
            let model = text("Model").unwrap_or_default();
            let description = DngDescription {
                make: &make,
                model: &model,
                baseline_exposure: exposure,
                coverage: output.coverage.as_ref(),
            };
            let bytes = encode_linear_dng(&output.image, &description)?;
            drop(output.image);
            write_output(&output.name_source, output.suffix, "dng", &bytes)?
        }
        Rendition::Display => save_display_tiff(
            &output.image,
            &output.name_source,
            output.suffix,
            &output.metadata_source,
        )?,
    };
    if let Err(e) = write_exif_map_sidecar(&path, exif) {
        log::warn!("Merged image saved without its EXIF sidecar: {}", e);
    }
    let path = path.to_string_lossy().into_owned();
    let xmp = xmp_sync_for_path(settings, &path);
    if let Err(e) = record_merge_sources(Path::new(&path), &output.sources, xmp) {
        log::warn!("Merged image saved without its source list: {}", e);
    }
    Ok(path)
}
