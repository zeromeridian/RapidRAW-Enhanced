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

// The linear level the tone mapper shows as white, in the light the mix sees (as
// `highlight_ceiling`, without its margin and the tone sliders' reference).
fn monochrome_mix_white() -> f32 {
    return exp2(highlight_ceiling() - HIGHLIGHT_CEILING - tone_reference_ev());
}

// `color` made `gain` times as light (gain > 1) without any channel passing white: a lifted
// saturated colour's strongest channel would be cut there before the conversion to grey, so its
// grey would rise far less than the slider says. Where it would pass, the colour moves toward its
// own grey just enough to stay under white, which keeps the full rise in luminance (the grey is
// all a Black & White photo shows). A colour already past white is held at its own level.
fn monochrome_mix_lift(color: vec3<f32>, gain: f32) -> vec3<f32> {
    let lifted = color * gain;
    let ceiling = max(monochrome_mix_white(), max(color.r, max(color.g, color.b)));
    let grey = get_luma(lifted);
    let spread = lifted - vec3<f32>(grey);
    let top = max(spread.r, max(spread.g, spread.b));
    if (top <= 0.0 || grey + top <= ceiling) {
        return lifted;
    }
    return vec3<f32>(grey) + spread * clamp((ceiling - grey) / top, 0.0, 1.0);
}

// Brightens or darkens `color` by its hue's B&W Mix sliders (`HslColor.gray_mix`, -1 to 1),
// weighed by the colour mixer's bands: -1 darkens a fully saturated colour by
// MONOCHROME_MIX_DARKEN_EV stops, 1 lightens it by MONOCHROME_MIX_LIGHTEN_EV (until white), in
// even steps.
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
    if (mix > 0.0) {
        return monochrome_mix_lift(color, exp2(mix * gate * MONOCHROME_MIX_LIGHTEN_EV));
    }
    return color * exp2(mix * gate * MONOCHROME_MIX_DARKEN_EV);
}
