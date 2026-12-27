//! Converts decoded non-RAW images from the colours their file declares into the working space
//! of non-RAW images (sRGB-encoded values in 0–1), the same way on every platform. JPEG, PNG,
//! TIFF, WebP and JPEG XL pass their embedded ICC profile (Plan item 58); HEIF passes its ICC
//! profile or code points (Plan item 48). A RAW's embedded camera preview shot in Adobe RGB is
//! converted to sRGB for showing (Plan item 173, upstream `59278099`).

use exif::{Exif, In, Tag};
use image::{DynamicImage, Rgb32FImage, RgbImage};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformF32Executor, TransformOptions};
use rayon::prelude::*;
use std::sync::Arc;

/// EXIF `ColorSpace` "Uncalibrated": DCF's mark for a photo in Adobe RGB.
const EXIF_COLOR_SPACE_UNCALIBRATED: u32 = 0xffff;
const DNG_VERSION: Tag = Tag(exif::Context::Tiff, 50706);

/// How far a profile may stay from sRGB and still count as sRGB: half an 8-bit step. Files
/// tagged with one of the many sRGB profiles then keep their values exactly; the compact
/// `SRGB_ICC_PROFILE` of the app's own exports is about 0.0012 off.
const SRGB_MATCH_TOLERANCE: f32 = 1.0 / 512.0;

/// Values per channel of the colour grid that tells an sRGB profile apart.
const PROBE_LEVELS: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// The RGB profile an embedded ICC profile describes, or `None` when the values are to be
/// taken as sRGB: a grey or CMYK profile, or an unreadable one.
pub fn icc_profile(icc: &[u8]) -> Option<ColorProfile> {
    match ColorProfile::new_from_slice(icc) {
        Ok(profile) if profile.color_space == DataColorSpace::Rgb => Some(profile),
        Ok(_) => None,
        Err(e) => {
            log::warn!("Ignoring an unreadable embedded ICC profile: {e}");
            None
        }
    }
}

fn transform_to_srgb(source: &ColorProfile) -> Option<Arc<TransformF32Executor>> {
    let options = TransformOptions {
        prefer_fixed_point: false,
        ..TransformOptions::default()
    };
    source
        .create_transform_f32(Layout::Rgb, &ColorProfile::new_srgb(), Layout::Rgb, options)
        .inspect_err(|e| log::warn!("Ignoring a colour profile that cannot be converted: {e}"))
        .ok()
}

/// Whether `transform` gives every value back as it was, within `SRGB_MATCH_TOLERANCE`.
fn keeps_srgb_values(transform: &TransformF32Executor) -> bool {
    let probe: Vec<f32> = PROBE_LEVELS
        .iter()
        .flat_map(|&r| {
            PROBE_LEVELS
                .iter()
                .flat_map(move |&g| PROBE_LEVELS.iter().flat_map(move |&b| [r, g, b]))
        })
        .collect();
    let mut converted = vec![0.0; probe.len()];
    transform.transform(&probe, &mut converted).is_ok()
        && probe
            .iter()
            .zip(&converted)
            .all(|(before, after)| (before - after).abs() <= SRGB_MATCH_TOLERANCE)
}

/// Converts `image` from `source` into the working space. Colours outside sRGB are clipped to
/// it, as for every other non-RAW image. Without a profile, with one that matches sRGB, or
/// when the conversion fails, the image is returned unchanged.
pub fn to_working_space(image: Rgb32FImage, source: Option<&ColorProfile>) -> Rgb32FImage {
    let Some(transform) = source.and_then(transform_to_srgb) else {
        return image;
    };
    let (width, height) = image.dimensions();
    let row = width as usize * 3;
    if row == 0 || keeps_srgb_values(transform.as_ref()) {
        return image;
    }

    let mut converted = vec![0.0f32; image.as_raw().len()];
    let result = converted
        .par_chunks_mut(row)
        .zip(image.as_raw().par_chunks(row))
        .try_for_each(|(out, input)| {
            transform.transform(input, out)?;
            out.iter_mut().for_each(|v| *v = v.clamp(0.0, 1.0));
            Ok::<_, moxcms::CmsError>(())
        });
    match result {
        Ok(()) => Rgb32FImage::from_raw(width, height, converted).unwrap_or(image),
        Err(e) => {
            log::warn!("Ignoring a colour profile that failed to convert: {e}");
            image
        }
    }
}

/// A RAW's embedded camera preview in sRGB. A camera set to Adobe RGB writes its previews in
/// Adobe RGB, which look washed out when shown as sRGB. The file says so by the EXIF
/// `ColorSpace` "Uncalibrated", or for Nikon, which keeps that at sRGB, by its maker notes.
/// A DNG's preview is left as it is: converters write it in sRGB. Colours outside sRGB are
/// clipped to it.
pub fn embedded_preview_to_srgb(
    preview: DynamicImage,
    exif: &Exif,
    file_bytes: &[u8],
) -> DynamicImage {
    if is_adobe_rgb_raw(exif, file_bytes) {
        adobe_rgb_to_srgb(preview)
    } else {
        preview
    }
}

fn is_adobe_rgb_raw(exif: &Exif, file_bytes: &[u8]) -> bool {
    if exif.get_field(DNG_VERSION, In::PRIMARY).is_some() {
        return false;
    }
    let uncalibrated = exif
        .get_field(Tag::ColorSpace, In::PRIMARY)
        .and_then(|field| field.value.get_uint(0))
        == Some(EXIF_COLOR_SPACE_UNCALIBRATED);
    let nikon = exif
        .get_field(Tag::Make, In::PRIMARY)
        .is_some_and(|make| make.display_value().to_string().contains("NIKON"));
    uncalibrated || nikon && crate::baseline_exposure::is_nikon_adobe_rgb(file_bytes)
}

/// Adobe RGB to sRGB in 8 bits, so a full-size preview needs no float copy.
fn adobe_rgb_to_srgb(preview: DynamicImage) -> DynamicImage {
    let Some(transform) = ColorProfile::new_adobe_rgb()
        .create_transform_8bit(
            Layout::Rgb,
            &ColorProfile::new_srgb(),
            Layout::Rgb,
            TransformOptions::default(),
        )
        .inspect_err(|e| log::warn!("Showing an Adobe RGB preview unconverted: {e}"))
        .ok()
    else {
        return preview;
    };
    let rgb = preview.into_rgb8();
    let (width, height) = rgb.dimensions();
    let row = width as usize * 3;
    if row == 0 {
        return DynamicImage::ImageRgb8(rgb);
    }
    let mut converted = vec![0u8; rgb.as_raw().len()];
    let result = converted
        .par_chunks_mut(row)
        .zip(rgb.as_raw().par_chunks(row))
        .try_for_each(|(out, input)| transform.transform(input, out));
    match result
        .ok()
        .and(RgbImage::from_raw(width, height, converted))
    {
        Some(converted) => DynamicImage::ImageRgb8(converted),
        None => {
            log::warn!("Showing an Adobe RGB preview unconverted: the conversion failed");
            DynamicImage::ImageRgb8(rgb)
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::export_processing::SRGB_ICC_PROFILE;
    use image::Rgb;

    fn srgb_decode(v: f32) -> f32 {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }

    fn srgb_encode(v: f32) -> f32 {
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    }

    /// Display P3 to sRGB by the published linear matrix (both D65).
    pub(crate) fn p3_to_srgb(rgb: [f32; 3]) -> [f32; 3] {
        let m = [
            [1.224_940_2, -0.224_940_4, 0.0],
            [-0.042_056_955, 1.042_057, 0.0],
            [-0.019_637_555, -0.078_636_05, 1.098_273_6],
        ];
        let lin = rgb.map(srgb_decode);
        let mut out = [0.0; 3];
        for (i, row) in m.iter().enumerate() {
            let v = row[0] * lin[0] + row[1] * lin[1] + row[2] * lin[2];
            out[i] = srgb_encode(v.clamp(0.0, 1.0));
        }
        out
    }

    pub(crate) fn assert_close(actual: [f32; 3], expected: [f32; 3], tolerance: f32) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < tolerance, "{actual:?} vs {expected:?}");
        }
    }

    fn single(rgb: [f32; 3]) -> Rgb32FImage {
        Rgb32FImage::from_pixel(2, 2, Rgb(rgb))
    }

    fn convert(rgb: [f32; 3], icc: &[u8]) -> [f32; 3] {
        to_working_space(single(rgb), icc_profile(icc).as_ref())
            .get_pixel(1, 1)
            .0
    }

    #[test]
    fn display_p3_converts_by_its_matrix() {
        let colour = [0.6, 0.4, 0.3];
        let icc = ColorProfile::new_display_p3().encode().unwrap();
        assert_close(convert(colour, &icc), p3_to_srgb(colour), 3e-3);
    }

    #[test]
    fn adobe_rgb_converts() {
        let colour = [0.2, 0.7, 0.4];
        let icc = ColorProfile::new_adobe_rgb().encode().unwrap();
        let out = convert(colour, &icc);
        assert!(
            out.iter()
                .zip(colour)
                .any(|(a, b)| (a - b).abs() > SRGB_MATCH_TOLERANCE * 10.0),
            "{out:?}"
        );
    }

    #[test]
    fn srgb_profiles_keep_values_exactly() {
        let colour = [0.6, 0.4, 0.3];
        let moxcms_srgb = ColorProfile::new_srgb().encode().unwrap();
        for icc in [SRGB_ICC_PROFILE, moxcms_srgb.as_slice()] {
            assert!(icc_profile(icc).is_some());
            assert_eq!(convert(colour, icc), colour);
        }
    }

    #[test]
    fn grey_and_unreadable_profiles_are_ignored() {
        let grey = ColorProfile::new_gray_with_gamma(2.2).encode().unwrap();
        assert!(icc_profile(&grey).is_none());
        assert!(icc_profile(b"not a profile").is_none());
        assert_eq!(
            to_working_space(single([0.6, 0.4, 0.3]), None)
                .get_pixel(0, 0)
                .0,
            [0.6, 0.4, 0.3]
        );
    }

    #[test]
    fn out_of_gamut_colours_clip_to_srgb() {
        let icc = ColorProfile::new_pro_photo_rgb().encode().unwrap();
        let out = to_working_space(single([0.0, 1.0, 0.0]), icc_profile(&icc).as_ref());
        assert!(
            out.pixels()
                .flat_map(|p| p.0)
                .all(|v| (0.0..=1.0).contains(&v))
        );
    }

    /// A RAW-like TIFF whose EXIF `ColorSpace` is `colour_space`, a DNG when `dng`.
    fn raw_with_colour_space(colour_space: u16, dng: bool) -> Vec<u8> {
        const EXIF_IFD: usize = 64;
        let mut entries = vec![(0x8769, 4, 1, EXIF_IFD as u32)];
        if dng {
            entries.push((0xc612, 1, 4, u32::from_le_bytes([1, 4, 0, 0])));
        }
        let mut bytes = crate::exif_processing::test_tiff::little_endian(256, 8, &entries);
        bytes[EXIF_IFD..EXIF_IFD + 2].copy_from_slice(&1u16.to_le_bytes());
        let entry = EXIF_IFD + 2;
        bytes[entry..entry + 2].copy_from_slice(&0xa001u16.to_le_bytes());
        bytes[entry + 2..entry + 4].copy_from_slice(&3u16.to_le_bytes());
        bytes[entry + 4..entry + 8].copy_from_slice(&1u32.to_le_bytes());
        bytes[entry + 8..entry + 10].copy_from_slice(&colour_space.to_le_bytes());
        bytes
    }

    fn preview_of(bytes: &[u8], rgb: [u8; 3]) -> [u8; 3] {
        let exif = crate::exif_processing::read_exif(bytes).unwrap();
        let preview = DynamicImage::ImageRgb8(RgbImage::from_pixel(3, 2, Rgb(rgb)));
        embedded_preview_to_srgb(preview, &exif, bytes)
            .to_rgb8()
            .get_pixel(2, 1)
            .0
    }

    #[test]
    fn adobe_rgb_previews_convert_like_their_profile() {
        let colour = [51, 178, 102];
        let expected = convert(
            colour.map(|v| v as f32 / 255.0),
            &ColorProfile::new_adobe_rgb().encode().unwrap(),
        );
        let actual = preview_of(&raw_with_colour_space(0xffff, false), colour);
        assert_close(actual.map(|v| v as f32 / 255.0), expected, 2.5 / 255.0);
        assert_ne!(actual, colour);
    }

    #[test]
    fn srgb_and_dng_previews_are_kept() {
        let colour = [51, 178, 102];
        assert_eq!(preview_of(&raw_with_colour_space(1, false), colour), colour);
        assert_eq!(
            preview_of(&raw_with_colour_space(0xffff, true), colour),
            colour
        );
    }

    #[test]
    fn empty_image_is_returned() {
        let icc = ColorProfile::new_display_p3().encode().unwrap();
        let out = to_working_space(Rgb32FImage::new(0, 0), icc_profile(&icc).as_ref());
        assert_eq!(out.dimensions(), (0, 0));
    }
}
