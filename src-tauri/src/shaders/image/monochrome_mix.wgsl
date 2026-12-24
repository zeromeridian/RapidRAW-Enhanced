// B&W Mix, part of the image shader (`gpu_processing::image_shader_source`). Its strengths and
// pale-colour exponents (`MONOCHROME_MIX_*`) come from `monochrome_mix.rs`, shared with the
// Lightroom import.

// The gamma a colour's saturation is read at for the pale-colour fade: about sRGB's, so a
// colour's saturation is close to how colourful it looks and does not change with exposure.
const MONOCHROME_MIX_SATURATION_GAMMA: f32 = 2.2;

// How much of the mix a colour takes: its saturation (gamma-encoded) raised to its hue's
// pale-colour exponent, so pale skin hues are spared more than a pale sky; nothing for neutral
// greys, and less for dark pixels so colour noise does not turn into brightness noise.
fn monochrome_mix_gate(color: vec3<f32>, hsv: vec3<f32>, pale_exponent: f32) -> f32 {
    let c_max = max(color.r, max(color.g, color.b));
    if (c_max <= 0.0) {
        return 0.0;
    }
    let c_min = min(color.r, min(color.g, color.b));
    let saturation = 1.0 - pow(max(c_min, 0.0) / c_max, 1.0 / MONOCHROME_MIX_SATURATION_GAMMA);
    let neutral = smoothstep(0.02, 0.08, saturation);
    let dark = smoothstep(0.0, 0.1, hsv.y * hsv.z);
    return pow(saturation, pale_exponent) * neutral * dark;
}

// Brightens or darkens `color` by its hue's B&W Mix sliders (`HslColor.gray_mix`, -1 to 1),
// weighed by the colour mixer's bands: -1 darkens a fully saturated colour by
// MONOCHROME_MIX_DARKEN_EV stops, 1 lightens it by MONOCHROME_MIX_LIGHTEN_EV, in even steps.
// The colour stays a colour; the conversion to grey at the end of `main` makes it grey, so all
// sliders at 0 leave the photo exactly as before.
fn apply_monochrome_mix(color: vec3<f32>, hsl: array<HslColor, 8>) -> vec3<f32> {
    var any_mix = false;
    for (var i = 0u; i < 8u; i = i + 1u) {
        any_mix = any_mix || hsl[i].gray_mix != 0.0;
    }
    if (!any_mix) {
        return color;
    }
    let hsv = rgb_to_hsv(max(color, vec3<f32>(0.0)));
    var weighted_mix = 0.0;
    var weighted_exponent = 0.0;
    var total_influence = 0.0;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let range = HSL_RANGES[i];
        let influence = get_raw_hsl_influence(hsv.x, range.center, range.width);
        weighted_mix += hsl[i].gray_mix * influence;
        weighted_exponent += MONOCHROME_MIX_PALE_EXPONENTS[i] * influence;
        total_influence += influence;
    }
    if (total_influence <= 0.0) {
        return color;
    }
    let gate = monochrome_mix_gate(color, hsv, weighted_exponent / total_influence);
    if (gate <= 0.0) {
        return color;
    }
    let mix = weighted_mix / total_influence;
    let strength = select(MONOCHROME_MIX_LIGHTEN_EV, MONOCHROME_MIX_DARKEN_EV, mix < 0.0);
    return color * exp2(mix * gate * strength);
}
