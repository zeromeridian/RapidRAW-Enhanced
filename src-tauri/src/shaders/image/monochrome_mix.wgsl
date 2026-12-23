// B&W Mix, part of the image shader (`gpu_processing::image_shader_source`).

// Stops of brightness a slider at ±100 gives a fully saturated colour. Provisional (upstream's
// value) until it is measured against Lightroom Classic (`BW_MIXER_PLAN.md` phase 0).
const MONOCHROME_MIX_EV: f32 = 2.0;

// How much of the mix a colour takes: none for neutral greys, less for pale or dark pixels so
// colour noise does not turn into brightness noise (upstream's `chroma_gate`).
fn monochrome_mix_gate(hsv: vec3<f32>) -> f32 {
    return smoothstep(0.05, 0.4, hsv.y) * smoothstep(0.0, 0.1, hsv.y * hsv.z);
}

// Brightens or darkens `color` by its hue's B&W Mix sliders (`HslColor.gray_mix`, -1 to 1),
// weighed by the colour mixer's bands. The colour stays a colour; the conversion to grey at
// the end of `main` makes it grey, so all sliders at 0 leave the photo exactly as before.
fn apply_monochrome_mix(color: vec3<f32>, hsl: array<HslColor, 8>) -> vec3<f32> {
    var any_mix = false;
    for (var i = 0u; i < 8u; i = i + 1u) {
        any_mix = any_mix || hsl[i].gray_mix != 0.0;
    }
    if (!any_mix) {
        return color;
    }
    let hsv = rgb_to_hsv(max(color, vec3<f32>(0.0)));
    let gate = monochrome_mix_gate(hsv);
    if (gate <= 0.0) {
        return color;
    }
    var weighted_mix = 0.0;
    var total_influence = 0.0;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let range = HSL_RANGES[i];
        let influence = get_raw_hsl_influence(hsv.x, range.center, range.width);
        weighted_mix += hsl[i].gray_mix * influence;
        total_influence += influence;
    }
    if (total_influence <= 0.0) {
        return color;
    }
    return color * exp2(weighted_mix / total_influence * gate * MONOCHROME_MIX_EV);
}
