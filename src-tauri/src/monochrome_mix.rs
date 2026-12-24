//! The B&W Mix's strength and how far it reaches into pale colours (Plan item 164), shared by
//! the image shader (`shaders/image/monochrome_mix.wgsl`) and the Lightroom import, so both
//! read the same scale. Fitted from Lightroom Classic exports of the colour chart
//! (`reference_renders` `bw_mix_fit`); `BW_MIXER_PLAN.md` holds the measurements and the
//! owner's decisions.

/// Stops a fully saturated colour darkens at −100: dark enough for black, as Lightroom's −100
/// and a strong colour filter reach.
pub(crate) const DARKEN_EV: f64 = 6.0;
/// Stops a fully saturated colour lightens at +100, a little past Lightroom's strongest +100.
pub(crate) const LIGHTEN_EV: f64 = 3.5;

/// How fast each band's mix fades out in pale colours, red to magenta in the order of
/// `HSL_RANGES`: a colour takes `saturation^k` of the mix, its saturation read on the
/// gamma-encoded scale. Larger for the warm hues of skin, which Lightroom spares more when
/// pale; smaller for the cool hues of a pale sky, which still respond. Fitted at each band's
/// centre at −50, where no pure colour clips (`bw_mix_fit`, owner's exports 2026-12-23).
pub(crate) const PALE_COLOUR_EXPONENTS: [f64; 8] = [1.7, 1.8, 1.1, 1.0, 0.7, 1.3, 0.9, 1.5];

/// The slider value (−100 to 100) that gives a fully saturated colour `stops`, clamped to the
/// slider's range. The scale is linear in stops (as the shader's `apply_monochrome_mix`), so
/// each step changes the grey by the same visible amount.
pub(crate) fn value_for_stops(stops: f64) -> f64 {
    let strength = if stops < 0.0 { DARKEN_EV } else { LIGHTEN_EV };
    (stops / strength * 100.0).clamp(-100.0, 100.0)
}

/// WGSL declarations of these constants, prepended to the image shader
/// (`gpu_processing::image_shader_source`).
pub(crate) fn wgsl_constants() -> String {
    let exponents: Vec<String> = PALE_COLOUR_EXPONENTS
        .iter()
        .map(|exponent| format!("{:?}", *exponent as f32))
        .collect();
    format!(
        "const MONOCHROME_MIX_DARKEN_EV: f32 = {:?};\n\
         const MONOCHROME_MIX_LIGHTEN_EV: f32 = {:?};\n\
         const MONOCHROME_MIX_PALE_EXPONENTS: array<f32, 8> = array<f32, 8>({});\n",
        DARKEN_EV as f32,
        LIGHTEN_EV as f32,
        exponents.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_become_even_slider_values() {
        assert_eq!(value_for_stops(-DARKEN_EV), -100.0);
        assert_eq!(value_for_stops(-DARKEN_EV / 2.0), -50.0);
        assert_eq!(value_for_stops(LIGHTEN_EV), 100.0);
        assert_eq!(value_for_stops(LIGHTEN_EV / 4.0), 25.0);
        assert_eq!(value_for_stops(0.0), 0.0);
        assert_eq!(value_for_stops(-20.0), -100.0);
        assert_eq!(value_for_stops(9.0), 100.0);
    }

    #[test]
    fn shader_constants_hold_every_band() {
        let wgsl = wgsl_constants();
        assert!(wgsl.contains("const MONOCHROME_MIX_DARKEN_EV: f32 = 6.0;"));
        assert!(wgsl.contains("const MONOCHROME_MIX_LIGHTEN_EV: f32 = 3.5;"));
        assert!(wgsl.contains(
            "const MONOCHROME_MIX_PALE_EXPONENTS: array<f32, 8> = array<f32, 8>(1.7, 1.8, 1.1, 1.0, 0.7, 1.3, 0.9, 1.5);"
        ));
    }
}
