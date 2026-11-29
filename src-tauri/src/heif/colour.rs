//! Converts a decoded HEIF image from its own colour space into the working space of non-RAW
//! images (sRGB-encoded values in 0–1), the same way on every platform (owner decision
//! 2026-11-18, Plan item 48), through the shared `colour_profile` conversion.

use super::container::ColourInfo;
use crate::colour_profile;
use image::Rgb32FImage;
use moxcms::{
    CicpColorPrimaries, CicpProfile, ColorProfile, MatrixCoefficients, TransferCharacteristics,
};

/// ITU-T H.273 transfer characteristics of HDR curves: PQ (SMPTE ST 2084) and HLG.
const HDR_TRANSFERS: [u8; 2] = [16, 18];

/// Whether the colour information describes an HDR (PQ or HLG) image.
pub fn is_hdr(colour: Option<&ColourInfo>) -> bool {
    match colour {
        Some(ColourInfo::Nclx { transfer, .. }) => HDR_TRANSFERS.contains(transfer),
        Some(ColourInfo::Icc(icc)) => ColorProfile::new_from_slice(icc)
            .ok()
            .and_then(|profile| profile.cicp)
            .is_some_and(|cicp| HDR_TRANSFERS.contains(&(cicp.transfer_characteristics as u8))),
        None => false,
    }
}

/// The profile the stored values are in, or `None` when they already are sRGB.
///
/// Code points convert only their primaries: the stored values keep the sRGB curve, so an
/// SDR file looks as viewers show it and an HDR curve is left as it is (owner decision
/// 2026-11-18; HDR decoding deferred).
fn source_profile(colour: Option<&ColourInfo>) -> Option<ColorProfile> {
    match colour? {
        ColourInfo::Icc(icc) => colour_profile::icc_profile(icc),
        ColourInfo::Nclx { primaries, .. } => {
            let primaries = CicpColorPrimaries::try_from(*primaries).ok()?;
            if matches!(
                primaries,
                CicpColorPrimaries::Bt709
                    | CicpColorPrimaries::Unspecified
                    | CicpColorPrimaries::Reserved
            ) {
                return None;
            }
            Some(ColorProfile::new_from_cicp(CicpProfile {
                color_primaries: primaries,
                transfer_characteristics: TransferCharacteristics::Srgb,
                matrix_coefficients: MatrixCoefficients::Bt709,
                full_range: true,
            }))
        }
    }
}

/// Converts `image` into the working space. Colours outside sRGB are clipped to it, as for
/// every other non-RAW image.
pub fn to_working_space(image: Rgb32FImage, colour: Option<&ColourInfo>) -> Rgb32FImage {
    colour_profile::to_working_space(image, source_profile(colour).as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour_profile::tests::{assert_close, p3_to_srgb};
    use image::Rgb;

    fn single(rgb: [f32; 3]) -> Rgb32FImage {
        Rgb32FImage::from_pixel(2, 2, Rgb(rgb))
    }

    #[test]
    fn display_p3_profiles_and_code_points_convert_alike() {
        let colour = [0.6, 0.4, 0.3];
        let expected = p3_to_srgb(colour);
        let icc = ColorProfile::new_display_p3().encode().unwrap();

        for info in [
            ColourInfo::Icc(icc),
            ColourInfo::Nclx {
                primaries: 12,
                transfer: 13,
            },
        ] {
            let out = to_working_space(single(colour), Some(&info));
            assert_close(out.get_pixel(1, 1).0, expected, 3e-3);
        }
    }

    #[test]
    fn srgb_and_unknown_colour_stay_unchanged() {
        let colour = [0.6, 0.4, 0.3];
        for info in [
            None,
            Some(ColourInfo::Nclx {
                primaries: 1,
                transfer: 1,
            }),
            Some(ColourInfo::Nclx {
                primaries: 2,
                transfer: 2,
            }),
            Some(ColourInfo::Icc(b"not a profile".to_vec())),
        ] {
            let out = to_working_space(single(colour), info.as_ref());
            assert_eq!(out.get_pixel(0, 0).0, colour);
        }
    }

    #[test]
    fn out_of_gamut_colours_clip_to_srgb() {
        let info = ColourInfo::Nclx {
            primaries: 9,
            transfer: 16,
        };
        let out = to_working_space(single([0.0, 1.0, 0.0]), Some(&info));
        assert!(
            out.pixels()
                .flat_map(|p| p.0)
                .all(|v| (0.0..=1.0).contains(&v))
        );
    }

    #[test]
    fn only_pq_and_hlg_count_as_hdr() {
        let nclx = |transfer| ColourInfo::Nclx {
            primaries: 9,
            transfer,
        };
        assert!(is_hdr(Some(&nclx(16))));
        assert!(is_hdr(Some(&nclx(18))));
        assert!(!is_hdr(Some(&nclx(13))));
        assert!(!is_hdr(Some(&nclx(1))));
        assert!(!is_hdr(None));
    }
}
