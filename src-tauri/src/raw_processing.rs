use crate::capture_sharpening::Capture;
use crate::demosaic::Mosaic;
use crate::image_processing::apply_orientation;
use crate::white_balance::CameraWhite;
use anyhow::{Result, anyhow};
use image::{DynamicImage, ImageBuffer, Rgba};
use rawler::{
    decoders::{Orientation, RawDecodeParams},
    imgop::{
        develop::{DemosaicAlgorithm, Intermediate, ProcessingStep, RawDevelop},
        matrix::{multiply, normalize, pseudo_inverse},
        xyz::{Illuminant, SRGB_TO_XYZ_D65},
    },
    pixarray::RgbF32,
    rawimage::{RawImage, RawPhotometricInterpretation},
    rawsource::RawSource,
};
use rayon::prelude::*;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

thread_local! {
    static READING_PREFIX: Cell<bool> = const { Cell::new(false) };
    static PREFIX_WARNED: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread is trying a file prefix in `read_from_prefix`; the
/// panic hook stays silent then, since the whole file is tried next.
pub fn is_reading_prefix() -> bool {
    READING_PREFIX.with(Cell::get)
}

/// Log filter: drops rawler records while a prefix is tried, and remembers a
/// warning so that prefix is rejected (rawler warns about tags a prefix cuts off).
pub fn swallow_prefix_log(metadata: &log::Metadata) -> bool {
    if !metadata.target().starts_with("rawler") || !is_reading_prefix() {
        return false;
    }
    if metadata.level() <= log::Level::Warn {
        PREFIX_WARNED.with(|warned| warned.set(true));
    }
    true
}

/// rawler copies the whole buffer it gets, so `read` gets growing prefixes
/// (256 KiB, x4, up to 16 MiB) first: RAW metadata and previews are usually
/// near the start. A prefix counts only if `read` returns a value without
/// panicking or rawler warning; otherwise the whole file is read, where a
/// panic gives `None` too, so a broken file cannot stop the listing or the
/// thumbnails (upstream `454b6e59`). The bool tells `read` whether it got
/// the whole file.
pub fn read_from_prefix<T>(
    file_bytes: &[u8],
    read: impl Fn(&[u8], bool) -> Option<T>,
) -> Option<T> {
    let mut len = 256 * 1024;
    while len < file_bytes.len() && len <= 16 * 1024 * 1024 {
        if let Some(found) = try_prefix(&file_bytes[..len], |prefix| read(prefix, false)) {
            return Some(found);
        }
        len *= 4;
    }
    catch_unwind(AssertUnwindSafe(|| read(file_bytes, true)))
        .inspect_err(|_| log::warn!("The RAW decoder failed reading a whole file"))
        .ok()
        .flatten()
}

/// `read` on a prefix of a file, quietly: `None` if it panics or rawler
/// warns (a prefix that cuts off what `read` needs). Not nested.
pub fn try_prefix<T>(prefix: &[u8], read: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
    READING_PREFIX.with(|reading| reading.set(true));
    PREFIX_WARNED.with(|warned| warned.set(false));
    let found = catch_unwind(AssertUnwindSafe(|| read(prefix)));
    READING_PREFIX.with(|reading| reading.set(false));
    found
        .ok()
        .flatten()
        .filter(|_| !PREFIX_WARNED.with(Cell::get))
}

/// A developed RAW and what its decode tells the later steps.
pub struct DevelopedRaw {
    pub image: DynamicImage,
    pub capture: Capture,
    /// How the camera sees whites, for white balance in Kelvin (`None`: not a three-colour
    /// sensor with a colour matrix, or the matrix was skipped).
    pub white: Option<CameraWhite>,
}

/// The developed RAW, oriented.
pub fn develop_raw_image(
    file_bytes: &[u8],
    fast_demosaic: bool,
    highlight_compression: f32,
    linear_mode: String,
    remove_hot_pixels: bool,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DevelopedRaw> {
    let (developed, orientation) = develop_internal(
        file_bytes,
        fast_demosaic,
        highlight_compression,
        linear_mode,
        remove_hot_pixels,
        cancel_token,
    )?;
    Ok(DevelopedRaw {
        image: apply_orientation(developed.image, orientation),
        ..developed
    })
}

fn is_linear_raw_format(raw_image: &RawImage) -> bool {
    matches!(
        raw_image.photometric,
        RawPhotometricInterpretation::LinearRaw
    )
}

#[inline]
fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(3.0)
    }
}

fn develop_internal(
    file_bytes: &[u8],
    fast_demosaic: bool,
    highlight_compression: f32,
    linear_mode: String,
    remove_hot_pixels: bool,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<(DevelopedRaw, Orientation)> {
    let check_cancel = || -> Result<()> {
        if let Some((tracker, generation)) = &cancel_token
            && tracker.load(Ordering::SeqCst) != *generation
        {
            return Err(anyhow!("Load cancelled"));
        }
        Ok(())
    };

    check_cancel()?;

    let source = RawSource::new_from_slice(file_bytes);
    let decoder = rawler::get_decoder(&source)?;

    check_cancel()?;
    let mut raw_image: RawImage =
        match crate::dng_float_jxl::raw_image(decoder.as_ref(), &source, file_bytes)? {
            Some(raw_image) => raw_image,
            None => decoder.raw_image(&source, &RawDecodeParams::default(), false)?,
        };
    // Fast decodes (thumbnails, culling) skip it, unlike upstream: a stuck pixel vanishes when
    // the photo shrinks, and the pass would add about 30 ms to each (owner, 2026-12-11).
    if remove_hot_pixels && !fast_demosaic {
        check_cancel()?;
        crate::hot_pixels::repair_hot_pixels(&mut raw_image);
    }

    let metadata = decoder.raw_metadata(&source, &RawDecodeParams::default())?;
    let orientation = metadata
        .exif
        .orientation
        .map(Orientation::from_u16)
        .unwrap_or(Orientation::Normal);

    let is_linear_format = is_linear_raw_format(&raw_image);
    if is_linear_format {
        check_cancel()?;
        crate::dng_opcodes::apply_map_polynomials(&mut raw_image, decoder.as_ref())?;
    }

    let (apply_ungamma, apply_calibration) = match linear_mode.as_str() {
        "gamma" => (true, true),
        "skip_calib" => (false, false),
        "gamma_skip_calib" => (true, false),
        _ => (false, true),
    };

    raw_image.wb_coeffs =
        crate::multi_exposure::neutralize_wb_if_multiexposure(raw_image.wb_coeffs, file_bytes);
    let white = (apply_calibration || !is_linear_format)
        .then(|| camera_white(&raw_image))
        .flatten();

    check_cancel()?;
    let demosaiced = if is_linear_format || fast_demosaic {
        None
    } else {
        demosaic_calibrated(&raw_image)
    };
    let (mut developed_intermediate, rescale_factor, capture) = match demosaiced {
        Some((rgb, capture)) => (Intermediate::ThreeColor(rgb), 1.0, capture),
        None => {
            let (intermediate, rescale_factor) = develop_with_rawler(
                &mut raw_image,
                is_linear_format,
                fast_demosaic,
                apply_calibration,
            )?;
            (intermediate, rescale_factor, Capture::default())
        }
    };

    drop(raw_image);

    let safe_highlight_compression = highlight_compression.max(1.01);

    // Fast (thumbnail) decodes keep the same highlight headroom as full
    // decodes, so thumbnails match the editor in bright highlights.
    let clamp_limit = safe_highlight_compression;

    check_cancel()?;

    match &mut developed_intermediate {
        Intermediate::Monochrome(pixels) => {
            pixels.data.iter_mut().for_each(|p| {
                let mut linear_val = *p * rescale_factor;
                if is_linear_format && apply_ungamma {
                    linear_val = srgb_to_linear(linear_val.clamp(0.0, 1.0));
                }
                *p = linear_val.clamp(0.0, clamp_limit);
            });
        }
        Intermediate::ThreeColor(pixels) => {
            // Values below black stay (upstream `798e846a`): the read noise around black
            // averages out to black only with its negative half, which noise reduction, the
            // preview's downscale and the photo's averages need; clipping it lifts and tints
            // the shadows.
            pixels.data.iter_mut().for_each(|p| {
                let mut r = p[0] * rescale_factor;
                let mut g = p[1] * rescale_factor;
                let mut b = p[2] * rescale_factor;

                if is_linear_format && apply_ungamma {
                    r = srgb_to_linear(r.clamp(0.0, 1.0));
                    g = srgb_to_linear(g.clamp(0.0, 1.0));
                    b = srgb_to_linear(b.clamp(0.0, 1.0));
                }

                let max_c = r.max(g).max(b);

                let (final_r, final_g, final_b) = if max_c > 1.0 {
                    let min_c = r.min(g).min(b);
                    let compression_factor =
                        (1.0 - (max_c - 1.0) / (safe_highlight_compression - 1.0)).clamp(0.0, 1.0);
                    let compressed_r = min_c + (r - min_c) * compression_factor;
                    let compressed_g = min_c + (g - min_c) * compression_factor;
                    let compressed_b = min_c + (b - min_c) * compression_factor;
                    let compressed_max = compressed_r.max(compressed_g).max(compressed_b);

                    if compressed_max > 1e-6 {
                        let rescale = max_c / compressed_max;
                        (
                            compressed_r * rescale,
                            compressed_g * rescale,
                            compressed_b * rescale,
                        )
                    } else {
                        (max_c, max_c, max_c)
                    }
                } else {
                    (r, g, b)
                };

                p[0] = final_r.min(clamp_limit);
                p[1] = final_g.min(clamp_limit);
                p[2] = final_b.min(clamp_limit);
            });
        }
        Intermediate::FourColor(pixels) => {
            pixels.data.iter_mut().for_each(|p| {
                p.iter_mut().for_each(|c| {
                    let mut linear_val = *c * rescale_factor;
                    if is_linear_format && apply_ungamma {
                        linear_val = srgb_to_linear(linear_val.clamp(0.0, 1.0));
                    }
                    *c = linear_val.clamp(0.0, clamp_limit);
                });
            });
        }
    }

    let (width, height) = {
        let dim = developed_intermediate.dim();
        (dim.w as u32, dim.h as u32)
    };

    check_cancel()?;

    let dynamic_image = match developed_intermediate {
        Intermediate::ThreeColor(pixels) => {
            let buffer = ImageBuffer::<Rgba<f32>, _>::from_fn(width, height, |x, y| {
                let p = pixels.data[(y * width + x) as usize];
                Rgba([p[0], p[1], p[2], 1.0])
            });
            DynamicImage::ImageRgba32F(buffer)
        }
        Intermediate::Monochrome(pixels) => {
            let buffer = ImageBuffer::<Rgba<f32>, _>::from_fn(width, height, |x, y| {
                let p = pixels.data[(y * width + x) as usize];
                Rgba([p, p, p, 1.0])
            });
            DynamicImage::ImageRgba32F(buffer)
        }
        _ => {
            return Err(anyhow!("Unsupported intermediate format for conversion"));
        }
    };

    Ok((
        DevelopedRaw {
            image: dynamic_image,
            capture,
            white,
        },
        orientation,
    ))
}

/// rawler's development without its sRGB gamma, and the factor that scales its result to 0–1
/// of the white level: the white level is lifted first, so highlights are not clipped.
fn develop_with_rawler(
    raw_image: &mut RawImage,
    is_linear_format: bool,
    fast_demosaic: bool,
    apply_calibration: bool,
) -> Result<(Intermediate, f32)> {
    let original_white_level = raw_image
        .whitelevel
        .0
        .first()
        .cloned()
        .unwrap_or(u16::MAX as u32) as f32;
    let original_black_level = raw_image
        .blacklevel
        .levels
        .first()
        .map(|r| r.as_f32())
        .unwrap_or(0.0);

    for level in raw_image.whitelevel.0.iter_mut() {
        *level = u32::MAX;
    }

    let mut developer = RawDevelop::default();

    if is_linear_format {
        developer.steps.retain(|&step| {
            step != ProcessingStep::SRgb
                && step != ProcessingStep::Demosaic
                && (apply_calibration || step != ProcessingStep::Calibrate)
        });
    } else if fast_demosaic {
        developer.demosaic_algorithm = DemosaicAlgorithm::Speed;
        developer.steps.retain(|&step| step != ProcessingStep::SRgb);
    } else {
        developer.steps.retain(|&step| step != ProcessingStep::SRgb);
    }

    let intermediate = developer.develop_intermediate(raw_image)?;

    let denominator = (original_white_level - original_black_level).max(1.0);
    let rescale_factor = (u32::MAX as f32 - original_black_level) / denominator;
    Ok((intermediate, rescale_factor))
}

/// What `develop_with_rawler` gives for a full decode, already scaled to 0–1, with upstream's
/// demosaicing (`crate::demosaic`) in place of rawler's PPG and X-Trans demosaicing: white
/// balance, demosaic, rawler's camera matrix and rawler's default crop. `None` for a sensor
/// it does not handle (four colours, unusual black levels, Fuji's rotated sensors), which
/// rawler then develops. Also gives the blur radius the mosaic shows and the matrix, for
/// capture sharpening.
fn demosaic_calibrated(raw_image: &RawImage) -> Option<(RgbF32, Capture)> {
    if raw_image.fuji_rotation_width.is_some() {
        return None;
    }
    let mosaic = Mosaic::new(raw_image, wb_multipliers(raw_image))?;
    let domain = mosaic.domain();
    let crop = raw_image
        .crop_area
        .map(|crop| crop.intersection(&domain))
        .filter(|crop| !crop.is_empty())
        .unwrap_or(domain);

    // The blur radius is a CPU scan of the mosaic; it runs while the GPU demosaics.
    let (mut rgb, radius) = rayon::join(|| mosaic.demosaic_crop(crop), || mosaic.blur_radius());
    let cam2rgb = camera_to_srgb(raw_image);
    if let Some(cam2rgb) = cam2rgb {
        rgb.par_iter_mut().for_each(|p| {
            let [r, g, b] = *p;
            *p = cam2rgb.map(|row| row[0] * r + row[1] * g + row[2] * b);
        });
    } else {
        log::warn!("No colour matrix for this camera, keeping camera RGB.");
    }
    let capture = Capture {
        radius,
        camera: cam2rgb.map(|matrix| matrix.map(|row| [row[0], row[1], row[2]])),
    };
    Some((RgbF32::new_with(rgb, crop.d.w, crop.d.h), capture))
}

/// The white balance multipliers the decode applies: the as-shot ones, or none when the file
/// has no white balance.
fn wb_multipliers(raw_image: &RawImage) -> [f32; 3] {
    if raw_image.wb_coeffs[0].is_nan() {
        [1.0; 3]
    } else {
        [
            raw_image.wb_coeffs[0],
            raw_image.wb_coeffs[1],
            raw_image.wb_coeffs[2],
        ]
    }
}

/// The XYZ to camera matrix the decode uses (flat rows): the D65 colour matrix, or the first.
fn colour_matrix(raw_image: &RawImage) -> Option<&[f32]> {
    raw_image
        .color_matrix
        .iter()
        .find(|(illuminant, _)| **illuminant == Illuminant::D65)
        .or_else(|| raw_image.color_matrix.iter().next())
        .map(|(_, matrix)| matrix.as_slice())
}

/// How the camera sees whites, from the matrices and multipliers the decode applies; `None`
/// for a sensor that is not three-colour.
fn camera_white(raw_image: &RawImage) -> Option<CameraWhite> {
    let xyz_to_camera: [[f32; 3]; 3] = colour_matrix(raw_image)?
        .as_chunks::<3>()
        .0
        .try_into()
        .ok()?;
    let camera_to_srgb = camera_to_srgb(raw_image)?.map(|row| [row[0], row[1], row[2]]);
    CameraWhite::new(xyz_to_camera, camera_to_srgb, wb_multipliers(raw_image))
}

/// rawler's camera RGB to linear sRGB matrix (its `Calibrate` step), from `colour_matrix`.
fn camera_to_srgb(raw_image: &RawImage) -> Option<[[f32; 4]; 3]> {
    let matrix = colour_matrix(raw_image)?;
    if matrix.len() % 3 != 0 {
        return None;
    }
    let mut xyz2cam = [[0.0f32; 3]; 4];
    for (row, values) in xyz2cam.iter_mut().zip(matrix.chunks_exact(3)) {
        row.copy_from_slice(values);
    }
    Some(pseudo_inverse(normalize(multiply(
        &xyz2cam,
        &SRGB_TO_XYZ_D65,
    ))))
}

pub fn get_fast_demosaic_scale_factor(
    file_bytes: &[u8],
    decoded_width: u32,
    decoded_height: u32,
) -> f32 {
    let source = RawSource::new_from_slice(file_bytes);
    if let Ok(decoder) = rawler::get_decoder(&source)
        && let Ok(raw_img) = decoder.raw_image(&source, &RawDecodeParams::default(), true)
    {
        let max_orig = (raw_img.width as f32).max(raw_img.height as f32);
        let max_comp = (decoded_width as f32).max(decoded_height as f32);
        if max_orig > 0.0 {
            let ratio = max_comp / max_orig;
            if ratio > 0.1 && ratio < 0.35 {
                return 0.25;
            } else if (0.35..0.75).contains(&ratio) {
                return 0.5;
            }
        }
    }
    1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIB: usize = 1024;

    #[test]
    fn prefixes_grow_until_read_succeeds_then_the_whole_file_is_read() {
        let bytes = vec![0u8; 20 * KIB * KIB];
        let seen = std::cell::RefCell::new(Vec::new());
        let read = |prefix: &[u8], whole_file: bool| {
            seen.borrow_mut().push((prefix.len(), whole_file));
            (prefix.len() >= KIB * KIB).then_some(prefix.len())
        };
        assert_eq!(read_from_prefix(&bytes, read), Some(KIB * KIB));
        assert_eq!(*seen.borrow(), [(256 * KIB, false), (KIB * KIB, false)]);

        seen.borrow_mut().clear();
        let never = |prefix: &[u8], whole_file: bool| {
            seen.borrow_mut().push((prefix.len(), whole_file));
            whole_file.then_some(prefix.len())
        };
        assert_eq!(read_from_prefix(&bytes, never), Some(bytes.len()));
        assert_eq!(
            *seen.borrow(),
            [
                (256 * KIB, false),
                (KIB * KIB, false),
                (4 * KIB * KIB, false),
                (16 * KIB * KIB, false),
                (bytes.len(), true)
            ]
        );
    }

    #[test]
    fn a_prefix_that_panics_or_makes_rawler_warn_is_rejected() {
        let bytes = vec![0u8; 2 * KIB * KIB];
        let panics_first = |prefix: &[u8], _| {
            assert!(is_reading_prefix() || prefix.len() == bytes.len());
            if prefix.len() == 256 * KIB {
                panic!("cut-off prefix");
            }
            Some(prefix.len())
        };
        assert_eq!(read_from_prefix(&bytes, panics_first), Some(KIB * KIB));
        assert!(!is_reading_prefix());

        let rawler_warning = log::Metadata::builder()
            .target("rawler::decoders")
            .level(log::Level::Warn)
            .build();
        let warns_on_prefixes = |prefix: &[u8], whole_file: bool| {
            if !whole_file {
                assert!(swallow_prefix_log(&rawler_warning));
            }
            Some(prefix.len())
        };
        assert_eq!(
            read_from_prefix(&bytes, warns_on_prefixes),
            Some(bytes.len())
        );
        assert!(!swallow_prefix_log(&rawler_warning));

        let always_panics = |_: &[u8], _| -> Option<usize> { panic!("broken file") };
        assert_eq!(read_from_prefix(&bytes, always_panics), None);
        assert!(!is_reading_prefix());
    }

    /// The as-shot white of each RAW in the owner's reference photos (`HANDOFF.md`), printed to
    /// compare with Lightroom Classic's As Shot (`cargo test as_shot -- --ignored --nocapture`).
    #[test]
    #[ignore = "needs the owner's photos in images/ (HANDOFF.md)"]
    fn reference_photos_read_plausible_as_shot_whites() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../images");
        let mut read = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if !crate::formats::is_raw_file(&path) {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let source = RawSource::new_from_slice(&bytes);
            let decoder = rawler::get_decoder(&source).unwrap();
            let mut raw_image = decoder
                .raw_image(&source, &RawDecodeParams::default(), true)
                .unwrap();
            raw_image.wb_coeffs =
                crate::multi_exposure::neutralize_wb_if_multiexposure(raw_image.wb_coeffs, &bytes);
            let white = camera_white(&raw_image).and_then(|white| white.as_shot());
            println!("{}: {white:?}", path.display());
            let white = white.unwrap();
            assert!((2000.0..12000.0).contains(&white.temperature), "{white:?}");
            assert!(white.tint.abs() < 60.0, "{white:?}");
            read += 1;
        }
        assert!(read > 0, "no RAWs in images/");
    }

    /// The owner's Lightroom Classic panorama and HDR merges (`images/`, HANDOFF.md) develop
    /// to plausible colour: the panorama rendered pink and the HDR did not decode (Plan
    /// item 52). Prints each one's mean linear RGB.
    #[test]
    #[ignore = "needs the owner's merged DNGs in images/ (HANDOFF.md)"]
    fn lightroom_merges_develop_without_a_colour_cast() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../images");
        for name in ["250823-0176-R7-RAW-Pano.dng", "261010-8443-XM5-RAW-HDR.dng"] {
            let bytes = std::fs::read(dir.join(name)).unwrap();
            let developed =
                develop_raw_image(&bytes, false, 2.5, "auto".to_string(), false, None).unwrap();
            let pixels = developed.image.to_rgb32f();
            let count = f64::from(pixels.width() * pixels.height());
            let mean: [f64; 3] = std::array::from_fn(|c| {
                pixels.pixels().map(|p| f64::from(p[c])).sum::<f64>() / count
            });
            println!("{name}: mean linear RGB {mean:?}");
            let (red, blue) = (mean[0] / mean[1], mean[2] / mean[1]);
            assert!(
                (0.6..1.6).contains(&red) && (0.6..1.6).contains(&blue),
                "{mean:?}"
            );
        }
    }
}
