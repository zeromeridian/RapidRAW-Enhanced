use crate::capture_sharpening::Capture;
use crate::demosaic::{MIN_DOMAIN, Mosaic, active_domain, black_levels};
use crate::image_processing::apply_orientation;
use crate::white_balance::CameraWhite;
use anyhow::{Result, anyhow};
use image::{DynamicImage, ImageBuffer, Rgba};
use rawler::{
    RawImageData,
    decoders::{Decoder, Orientation, RawDecodeParams},
    dng::opcodes::{Opcode, OpcodeStage},
    imgop::{
        Dim2, Point, Rect,
        matrix::{multiply, normalize, pseudo_inverse},
        raw::apply_linearization_table,
        xyz::SRGB_TO_XYZ_D65,
    },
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

/// The brightest value float RAW data (a merged HDR DNG) keeps: scene light many stops above
/// white, as upstream's `HIGHLIGHT_HEADROOM`.
const FLOAT_HEADROOM: f32 = 1000.0;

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
    remove_hot_pixels: bool,
    cancel_token: Option<(Arc<AtomicUsize>, usize)>,
) -> Result<DevelopedRaw> {
    let (developed, orientation) = develop_internal(
        file_bytes,
        fast_demosaic,
        highlight_compression,
        remove_hot_pixels,
        cancel_token,
    )?;
    Ok(DevelopedRaw {
        image: apply_orientation(developed.image, orientation),
        ..developed
    })
}

fn develop_internal(
    file_bytes: &[u8],
    fast_demosaic: bool,
    highlight_compression: f32,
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
    let mut raw_image: RawImage = decoder.raw_image(&source, &RawDecodeParams::default(), false)?;
    let is_floating_point = matches!(raw_image.data, RawImageData::Float(_));
    // A DNG's OpcodeList1 and LinearizationTable work on the stored samples (upstream
    // `7ab6241f`); OpcodeList2 follows once they are scaled to 0–1.
    apply_opcodes(&mut raw_image, OpcodeStage::List1);
    linearize_samples(&mut raw_image);
    // Fast decodes (thumbnails, culling) skip it, unlike upstream: a stuck pixel vanishes when
    // the photo shrinks, and the pass would add about 30 ms to each (owner, 2026-12-11).
    if remove_hot_pixels && !fast_demosaic {
        check_cancel()?;
        crate::hot_pixels::repair_hot_pixels(&mut raw_image);
    }

    let orientation = metadata_orientation(decoder.as_ref(), &source)?;

    raw_image.wb_coeffs =
        crate::multi_exposure::neutralize_wb_if_multiexposure(raw_image.wb_coeffs, file_bytes);
    let white = camera_white(&raw_image);

    check_cancel()?;
    let (pixels, size, capture, opacity) = match develop_mosaic(&mut raw_image, fast_demosaic)? {
        Some((pixels, size, capture)) => (pixels, size, capture, None),
        None => {
            check_cancel()?;
            let (pixels, size, opacity) = develop_linear(raw_image)?;
            (pixels, size, Capture::default(), opacity)
        }
    };

    let safe_highlight_compression = highlight_compression.max(1.01);

    // Fast (thumbnail) decodes keep the same highlight headroom as full
    // decodes, so thumbnails match the editor in bright highlights. Float data (merged HDR
    // DNGs) is scene light, not clipped sensor values: it keeps its headroom and skips the
    // compression (upstream `3bb44170`).
    let clamp_limit = if is_floating_point {
        FLOAT_HEADROOM
    } else {
        safe_highlight_compression
    };

    check_cancel()?;

    // Values below black stay (upstream `798e846a`): the read noise around black averages out
    // to black only with its negative half, which noise reduction, the preview's downscale and
    // the photo's averages need; clipping it lifts and tints the shadows.
    let (width, height) = (size.w as u32, size.h as u32);
    let buffer = ImageBuffer::<Rgba<f32>, _>::from_fn(width, height, |x, y| {
        let [r, g, b] = pixels[(y * width + x) as usize];
        let max_c = r.max(g).max(b);

        let (final_r, final_g, final_b) = if max_c > 1.0 && !is_floating_point {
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

        // Lightroom shows what a DNG's transparency mask leaves out (a panorama's empty
        // corners) white: here the Highlight Compression limit (also for float data, whose
        // own limit is far brighter), blended by the opacity.
        let alpha = opacity
            .as_ref()
            .map_or(1.0, |o| o[(y * width + x) as usize]);
        let show = |c: f32| c.min(clamp_limit) * alpha + safe_highlight_compression * (1.0 - alpha);
        Rgba([show(final_r), show(final_g), show(final_b), 1.0])
    });

    Ok((
        DevelopedRaw {
            image: DynamicImage::ImageRgba32F(buffer),
            capture,
            white,
        },
        orientation,
    ))
}

/// The stored RAW's width and height from its headers, for memory estimates (upstream
/// `raw_dimensions`).
pub fn raw_dimensions(file_bytes: &[u8]) -> Option<(usize, usize)> {
    let source = RawSource::new_from_slice(file_bytes);
    let decoder = rawler::get_decoder(&source).ok()?;
    let raw_img = decoder
        .raw_image(&source, &RawDecodeParams::default(), true)
        .ok()?;
    Some((raw_img.width, raw_img.height))
}

/// Applies a DNG opcode list; one that fails is logged and skipped.
fn apply_opcodes(raw_image: &mut RawImage, stage: OpcodeStage) {
    if let Err(e) = raw_image.apply_opcode_list(stage) {
        log::warn!("DNG {} was not applied: {}", stage, e);
    }
}

/// Maps the stored samples through the DNG LinearizationTable, if there is one.
fn linearize_samples(raw_image: &mut RawImage) {
    let row = raw_image.width * raw_image.cpp;
    if let Some(table) = raw_image.linearization_table.take()
        && let RawImageData::Integer(samples) = &mut raw_image.data
    {
        apply_linearization_table(samples, row, &table);
    }
}

/// Scales the samples to 0–1 by the black and white levels (below black clipped, no upper
/// limit), then applies the DNG OpcodeList2.
fn scale_linear(raw_image: &mut RawImage) -> Result<()> {
    raw_image.apply_scaling()?;
    apply_opcodes(raw_image, OpcodeStage::List2);
    Ok(())
}

/// `scale_linear` for a mosaic that `Mosaic` cannot read as stored: floating-point samples,
/// black levels that vary beyond the 2×2 pattern, or an OpcodeList2 to apply first. Ordinary
/// camera RAWs stay as stored.
fn scale_mosaic(raw_image: &mut RawImage) -> Result<()> {
    let stored = matches!(raw_image.data, RawImageData::Integer(_))
        && black_levels(raw_image).is_some()
        && raw_image.dng_opcodes_2.is_none();
    if stored {
        return Ok(());
    }
    scale_linear(raw_image)
}

/// Linear RGB pixels row by row, their size, and what capture sharpening needs.
type DevelopedPixels = (Vec<[f32; 3]>, Dim2, Capture);

/// Linear RGB pixels row by row, their size, and their opacity (`crop_opacity`).
type LinearPixels = (Vec<[f32; 3]>, Dim2, Option<Vec<f32>>);

/// A Bayer or X-Trans RAW with upstream's demosaicing (`crate::demosaic`), or for a fast
/// decode binned (`Mosaic::bin`): white balance, demosaic, the camera matrix to linear sRGB and
/// the default crop, as linear RGB with its size. `None` for a sensor it does not handle (four
/// colours, Fuji's rotated sensors), which `develop_linear` then develops. A full decode also
/// gives the blur radius the mosaic shows and the matrix, for capture sharpening.
fn develop_mosaic(
    raw_image: &mut RawImage,
    fast_demosaic: bool,
) -> Result<Option<DevelopedPixels>> {
    if !matches!(raw_image.photometric, RawPhotometricInterpretation::Cfa(_)) {
        return Ok(None);
    }
    scale_mosaic(raw_image)?;
    let raw_image = &*raw_image;
    let Some(mosaic) = Mosaic::new(raw_image, wb_multipliers(raw_image)) else {
        return Ok(None);
    };
    let crop = mosaic_crop(raw_image, mosaic.domain());

    let cam2rgb = camera_to_srgb(raw_image);
    let (mut rgb, size, radius) = if fast_demosaic {
        let (rgb, size) = mosaic.bin(crop);
        (rgb, size, None)
    } else {
        // The blur radius is a CPU scan of the mosaic; it runs while the GPU demosaics.
        let (rgb, radius) = rayon::join(|| mosaic.demosaic_crop(crop), || mosaic.blur_radius());
        (rgb, crop.d, radius)
    };
    if let Some(cam2rgb) = cam2rgb {
        rgb.par_iter_mut().for_each(|p| {
            let [r, g, b] = *p;
            *p = cam2rgb.map(|row| row[0] * r + row[1] * g + row[2] * b);
        });
    } else {
        log::warn!("No colour matrix for this camera, keeping camera RGB.");
    }
    let capture = if fast_demosaic {
        Capture::default()
    } else {
        Capture {
            radius,
            camera: cam2rgb.map(|matrix| matrix.map(|row| [row[0], row[1], row[2]])),
        }
    };
    Ok(Some((rgb, size, capture)))
}

/// Any other RAW, through rawler: a mosaic demosaiced by rawler (`RawImage::linearize`), or a
/// LinearRaw DNG scaled to 0–1; then white balance, the camera matrix to linear sRGB (below 0
/// clipped, as rawler's calibration did) and the default crop. A monochrome RAW gives grey.
fn develop_linear(mut raw_image: RawImage) -> Result<LinearPixels> {
    if matches!(raw_image.photometric, RawPhotometricInterpretation::Cfa(_)) {
        raw_image = raw_image.linearize()?;
    } else {
        scale_linear(&mut raw_image)?;
    }
    let RawImageData::Float(data) = &raw_image.data else {
        return Err(anyhow!("Raw image data was not scaled"));
    };
    let (width, channels) = (raw_image.width, raw_image.cpp);
    let crop = linear_crop(&raw_image);

    let wb = raw_image
        .wb_coeffs
        .map(|c| if c.is_nan() { 1.0 } else { c });
    let calibrate = |cam2rgb: [[f32; 4]; 3], n: usize| {
        move |p: &[f32]| {
            cam2rgb.map(|row| (0..n).map(|c| row[c] * p[c] * wb[c]).sum::<f32>().max(0.0))
        }
    };
    let cam2rgb = camera_to_srgb(&raw_image);
    let pixels = match (channels, cam2rgb) {
        (1, _) => map_crop(data, width, channels, crop, |p| [p[0].max(0.0); 3]),
        (3, Some(cam2rgb)) => map_crop(data, width, channels, crop, calibrate(cam2rgb, 3)),
        (4, Some(cam2rgb)) => map_crop(data, width, channels, crop, calibrate(cam2rgb, 4)),
        (3, None) => {
            log::warn!("No colour matrix for this camera, keeping camera RGB.");
            map_crop(data, width, channels, crop, |p| {
                std::array::from_fn(|c| p[c].max(0.0))
            })
        }
        _ => return Err(anyhow!("Unsupported raw image with {} channels", channels)),
    };
    let opacity = crop_opacity(&mut raw_image, crop);
    Ok((pixels, crop.d, opacity))
}

/// The opacity (0 to 1) of each pixel of `crop` from the DNG's transparency mask, which marks
/// pixels that are no part of the photo, such as the padded corners of a Lightroom panorama.
/// `None` without a mask, when it doesn't fit the image data, or when all of `crop` is opaque.
fn crop_opacity(raw_image: &mut RawImage, crop: Rect) -> Option<Vec<f32>> {
    let mut mask = raw_image.transparency_mask.take()?;
    if mask.dim() != raw_image.dim() {
        log::warn!(
            "Transparency mask of {:?} doesn't match the image of {:?}, it is ignored",
            mask.dim(),
            raw_image.dim()
        );
        return None;
    }
    mask.crop(crop).ok()?;
    let alpha = mask.alpha();
    alpha.iter().any(|&a| a < 1.0).then_some(alpha)
}

/// The crop a demosaiced mosaic is developed to: the DefaultCrop within the sensor area
/// demosaicing reads (`domain`), else all of it.
fn mosaic_crop(raw_image: &RawImage, domain: Rect) -> Rect {
    raw_image
        .crop_area
        .and_then(|crop| crop.intersect(&domain))
        .filter(|crop| !crop.is_empty())
        .unwrap_or(domain)
}

/// The crop `develop_linear` develops to: the DefaultCrop, else the active area, else the
/// whole image.
fn linear_crop(raw_image: &RawImage) -> Rect {
    let full = Rect::new(Point::zero(), raw_image.dim());
    raw_image
        .crop_area
        .or(raw_image.active_area)
        .filter(|crop| !crop.is_empty())
        .and_then(|crop| crop.intersect(&full))
        .unwrap_or(full)
}

/// The photo's EXIF orientation, `Normal` when it has none.
fn metadata_orientation(decoder: &dyn Decoder, source: &RawSource) -> Result<Orientation> {
    let metadata = decoder.raw_metadata(source, &RawDecodeParams::default())?;
    Ok(metadata
        .exif
        .orientation
        .and_then(Orientation::from_u16)
        .unwrap_or(Orientation::Normal))
}

/// A DNG's own lens corrections (its OpcodeList3: distortion, colour fringing, gain maps and
/// radial vignetting, as DJI drones and phones write them) with what placing them on the
/// developed photo needs (upstream `17ad87f8`).
pub struct EmbeddedLens {
    pub opcodes: Vec<Opcode>,
    /// The image the opcodes work on: the active area.
    pub stage: Dim2,
    /// The developed photo within `stage`.
    pub crop: Rect,
    pub orientation: Orientation,
    /// Camera RGB to the decode's linear sRGB, rows.
    pub camera: [[f32; 3]; 3],
}

/// The DNG's own lens corrections, read from its tags only (no pixels are decoded); `None`
/// for a file without an OpcodeList3 or a colour matrix.
pub fn embedded_lens(file_bytes: &[u8]) -> Option<EmbeddedLens> {
    let source = RawSource::new_from_slice(file_bytes);
    let decoder = rawler::get_decoder(&source).ok()?;
    let mut raw_image = decoder
        .raw_image(&source, &RawDecodeParams::default(), true)
        .ok()?;
    let opcodes = raw_image
        .take_opcode_list(OpcodeStage::List3)?
        .opcodes()
        .to_vec();
    let stage = raw_image
        .active_area
        .unwrap_or(Rect::new(Point::zero(), raw_image.dim()));
    // As the decode crops: a mosaic it can demosaic itself to `mosaic_crop`, anything else to
    // `linear_crop` (a mosaic `Mosaic::new` turns down for another reason is the rare case
    // this places differently).
    let crop = match raw_image.photometric {
        RawPhotometricInterpretation::Cfa(_) => {
            mosaic_crop(&raw_image, active_domain(&raw_image, MIN_DOMAIN)?)
        }
        _ => linear_crop(&raw_image),
    };
    Some(EmbeddedLens {
        opcodes,
        stage: stage.d,
        crop: Rect::new(
            Point::new(
                crop.p.x.saturating_sub(stage.p.x),
                crop.p.y.saturating_sub(stage.p.y),
            ),
            crop.d,
        ),
        orientation: metadata_orientation(decoder.as_ref(), &source).ok()?,
        camera: camera_to_srgb(&raw_image)?.map(|row| [row[0], row[1], row[2]]),
    })
}

/// `map` of every pixel of `crop` in interleaved samples `width` pixels wide, row by row.
fn map_crop(
    data: &[f32],
    width: usize,
    channels: usize,
    crop: Rect,
    map: impl Fn(&[f32]) -> [f32; 3] + Sync,
) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0; 3]; crop.d.w * crop.d.h];
    out.par_chunks_exact_mut(crop.d.w.max(1))
        .enumerate()
        .for_each(|(y, row)| {
            let start = ((crop.p.y + y) * width + crop.p.x) * channels;
            for (pixel, samples) in row.iter_mut().zip(data[start..].chunks_exact(channels)) {
                *pixel = map(samples);
            }
        });
    out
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

/// The XYZ to camera matrix the decode uses (flat rows): the as-shot camera profile's matrix
/// nearest D65 (rawler's `best_color_matrix`).
fn colour_matrix(raw_image: &RawImage) -> Option<&[f32]> {
    raw_image
        .best_color_matrix()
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
            // `Mosaic::bin` averages 3×3 blocks of X-Trans and 2×2 of Bayer.
            if (0.1..0.4).contains(&ratio) {
                return 1.0 / 3.0;
            } else if (0.4..0.75).contains(&ratio) {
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
    /// to plausible colour: the panorama (a JPEG XL linear DNG with MapPolynomial curves in its
    /// OpcodeList2) rendered pink and the HDR (floating-point JPEG XL tiles) did not decode
    /// (Plan item 52). Prints each one's mean linear RGB.
    #[test]
    #[ignore = "needs the owner's merged DNGs in images/ (HANDOFF.md)"]
    fn lightroom_merges_develop_without_a_colour_cast() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../images");
        for name in ["250823-0176-R7-RAW-Pano.dng", "261010-8443-XM5-RAW-HDR.dng"] {
            let bytes = std::fs::read(dir.join(name)).unwrap();
            let developed = develop_raw_image(&bytes, false, 2.5, false, None).unwrap();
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

    /// The owner's Lightroom Classic panorama: its OpcodeList2 curves bring full scale down to
    /// 0.228 (red), 0.432 (green) and 0.302 (blue), the sums of their coefficients, which its
    /// clipped highlights reach once `scale_linear` has applied them.
    #[test]
    #[ignore = "needs the owner's panorama DNG in images/"]
    fn lightroom_panorama_is_mapped_to_linear_light() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../images/250823-0176-R7-RAW-Pano.dng");
        let bytes = std::fs::read(path).unwrap();
        let source = RawSource::new_from_slice(&bytes);
        let decoder = rawler::get_decoder(&source).unwrap();
        let mut raw_image = decoder
            .raw_image(&source, &RawDecodeParams::default(), false)
            .unwrap();
        scale_linear(&mut raw_image).unwrap();
        let RawImageData::Float(samples) = &raw_image.data else {
            panic!("not scaled");
        };
        let highest: Vec<f32> = (0..3)
            .map(|c| {
                samples
                    .iter()
                    .skip(c)
                    .step_by(3)
                    .fold(0.0f32, |a, &b| a.max(b))
            })
            .collect();
        let full_scale = [0.2276, 0.4316, 0.3025];
        assert!(
            highest
                .iter()
                .zip(full_scale)
                .all(|(h, f)| (h - f).abs() < 1e-3),
            "{highest:?}"
        );
    }

    /// The owner's Lightroom Classic panorama with uncropped corners: its transparency mask
    /// leaves the corners out, which Lightroom pads with smeared edge pixels and shows white.
    /// They develop white (the brightest value kept), not as the smeared padding.
    #[test]
    #[ignore = "needs the owner's panorama DNG with a transparency mask in images/"]
    fn lightroom_panorama_corners_develop_white() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../images/260503-2718-XM5-RAW-Pano.dng");
        let bytes = std::fs::read(path).unwrap();
        let clamp_limit = 2.5;
        let image = develop_raw_image(&bytes, false, clamp_limit, false, None)
            .unwrap()
            .image
            .to_rgb32f();
        let white = |p: &image::Rgb<f32>| p.0.iter().all(|&c| c == clamp_limit);
        let share = image.pixels().filter(|p| white(p)).count() as f64
            / f64::from(image.width() * image.height());
        println!("white share {:.2} %", 100.0 * share);
        assert!((0.005..0.3).contains(&share), "{share}");
        assert!(white(image.get_pixel(0, image.height() - 1)));
    }
}
