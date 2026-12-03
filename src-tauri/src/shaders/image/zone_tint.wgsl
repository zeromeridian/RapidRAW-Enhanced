// Zone Tint (the Zone Editor, `zone_tint.rs`), part of the image shader
// (`gpu_processing::image_shader_source`).

// Zone Tint (`zone_tint::ZoneTintSettings`). Per zone: OKLab a and b at full weight, the
// centre in OKLab L and 1 / (2σ²); then each zone's shift in L, four zones to a vector; then
// the mask smoothing in x.
struct ZoneTint {
    zones: array<vec4<f32>, 11>,
    enabled: u32,
    protect: f32,
    luminance_weight_cap: f32,
    has_luminance: u32,
    luminance: array<vec4<f32>, 3>,
    smoothing: vec4<f32>,
}

// OKLab (Björn Ottosson) from and to linear sRGB.
fn linear_srgb_to_oklab(c: vec3<f32>) -> vec3<f32> {
    let lms = vec3<f32>(
        0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b,
        0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b,
        0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b,
    );
    let root = sign(lms) * pow(abs(lms), vec3<f32>(1.0 / 3.0));
    return vec3<f32>(
        0.2104542553 * root.x + 0.7936177850 * root.y - 0.0040720468 * root.z,
        1.9779984951 * root.x - 2.4285922050 * root.y + 0.4505937099 * root.z,
        0.0259040371 * root.x + 0.7827717662 * root.y - 0.8086757660 * root.z,
    );
}

fn oklab_to_linear_srgb(lab: vec3<f32>) -> vec3<f32> {
    let root = vec3<f32>(
        lab.x + 0.3963377774 * lab.y + 0.2158037573 * lab.z,
        lab.x - 0.1055613458 * lab.y - 0.0638541728 * lab.z,
        lab.x - 0.0894841775 * lab.y - 1.2914855480 * lab.z,
    );
    let lms = root * root * root;
    return vec3<f32>(
        4.0767416621 * lms.x - 3.3077115913 * lms.y + 0.2309699292 * lms.z,
        -1.2684380046 * lms.x + 2.6097574011 * lms.y - 0.3413193965 * lms.z,
        -0.0041960863 * lms.x - 0.7034186147 * lms.y + 1.7076147010 * lms.z,
    );
}

fn in_unit_gamut(c: vec3<f32>) -> bool {
    return all(c >= vec3<f32>(0.0)) && all(c <= vec3<f32>(1.0));
}

// The OKLab colour of display sRGB that Zone Tint reads its zones from.
fn zone_tint_oklab(srgb: vec3<f32>) -> vec3<f32> {
    return linear_srgb_to_oklab(srgb_to_linear(clamp(srgb, vec3<f32>(0.0), vec3<f32>(1.0))));
}

// Zone Tint's mask smoothing (`smoothing.x`, 0–4): how much lighter the pixel's neighbourhood
// is than the pixel itself, as a factor on OKLab L (the cube root of the luminance ratio).
// It reads the pipeline's own input blurs (sharpness ≈ 1 px, tonal ≈ 3.5 px at 1080p, both
// scaled with the image), blending from none at 0 through the fine blur at 1 to the tonal
// blur from 3.5; so grain, which lives in the input, no longer picks the zones. Approximate
// (owner 2026-11-15): where curves or masks change neighbouring tones very differently it
// follows the input's tones. 1 means no smoothing.
fn zone_tint_smoothing_factor(coord: vec2<u32>, is_raw: u32, smoothing: f32) -> f32 {
    if (smoothing <= 0.0) {
        return 1.0;
    }
    let pixel = textureLoad(input_texture, coord, 0).rgb;
    let fine = textureLoad(sharpness_blur_texture, coord, 0).rgb;
    let coarse = textureLoad(tonal_blur_texture, coord, 0).rgb;
    let y = get_luma(select(pixel, srgb_to_linear(pixel), is_raw == 0u));
    let y_fine = get_luma(select(fine, srgb_to_linear(fine), is_raw == 0u));
    let y_coarse = get_luma(select(coarse, srgb_to_linear(coarse), is_raw == 0u));
    let y_blurred = mix(
        mix(y, y_fine, clamp(smoothing, 0.0, 1.0)),
        y_coarse,
        clamp((smoothing - 1.0) / 2.5, 0.0, 1.0)
    );
    if (y < 1e-5 || y_blurred <= 0.0) {
        return 1.0;
    }
    return pow(y_blurred / y, 1.0 / 3.0);
}

// The lightness Zone Tint weighs a pixel's zones by: its own L moved by the smoothing factor,
// by at most one zone.
fn zone_tint_weight_lightness(l: f32, smoothing_factor: f32) -> f32 {
    return clamp(l * smoothing_factor, max(l - 0.1, 0.0), min(l + 0.1, 1.0));
}

// Zone Tint on display sRGB: adds the zones' chroma at the pixel's OKLab L, never changing L.
// Chroma that would leave sRGB is reduced along the same hue instead of clipped. The zones'
// colour weights use the smoothed lightness (`smoothing_factor`); Protect and the luminance
// shifts use the pixel's own L, so black and white stay neutral and tones keep their order.
fn apply_zone_tint(srgb: vec3<f32>, tint: ZoneTint, smoothing_factor: f32) -> vec3<f32> {
    let lab = zone_tint_oklab(srgb);
    let l = lab.x;
    let weight_l = zone_tint_weight_lightness(l, smoothing_factor);

    // Normalised Gaussian weights, offset by the nearest zone's exponent so a narrow zone
    // far from L cannot underflow every weight.
    var nearest = 1e30;
    for (var n = 0u; n < 11u; n = n + 1u) {
        let d = weight_l - tint.zones[n].z;
        nearest = min(nearest, d * d * tint.zones[n].w);
    }
    var weight_sum = 0.0;
    var chroma = vec2<f32>(0.0);
    for (var n = 0u; n < 11u; n = n + 1u) {
        let zone = tint.zones[n];
        let d = weight_l - zone.z;
        let weight = exp(nearest - d * d * zone.w);
        weight_sum += weight;
        chroma += weight * zone.xy;
    }
    var protection = 1.0;
    if (tint.protect > 0.0) {
        protection = smoothstep(0.0, tint.protect, l) * (1.0 - smoothstep(1.0 - tint.protect, 1.0, l));
    }
    chroma *= protection / weight_sum;

    // Luminance: the zones' shifts in L, weighed like the colours but never narrower than
    // the cap allows, so the tones keep their order. Protect does not hold it back.
    var new_l = l;
    if (tint.has_luminance == 1u) {
        var nearest_l = 1e30;
        for (var n = 0u; n < 11u; n = n + 1u) {
            let d = l - tint.zones[n].z;
            nearest_l = min(nearest_l, d * d * min(tint.zones[n].w, tint.luminance_weight_cap));
        }
        var luminance_weight_sum = 0.0;
        var shift = 0.0;
        for (var n = 0u; n < 11u; n = n + 1u) {
            let d = l - tint.zones[n].z;
            let weight = exp(nearest_l - d * d * min(tint.zones[n].w, tint.luminance_weight_cap));
            luminance_weight_sum += weight;
            shift += weight * tint.luminance[n / 4u][n % 4u];
        }
        new_l = clamp(l + shift / luminance_weight_sum, 0.0, 1.0);
    }
    if (all(chroma == vec2<f32>(0.0)) && new_l == l) {
        return srgb;
    }

    let full = oklab_to_linear_srgb(vec3<f32>(new_l, lab.yz + chroma));
    if (in_unit_gamut(full)) {
        return linear_to_srgb(full);
    }
    // Search the largest share of the added chroma that fits. The pixel's own chroma is in
    // gamut at its own L; at a moved L it may not be, and then it is reduced with the tint
    // (a grey at any L in 0–1 always fits).
    var kept = lab.yz;
    var added = chroma;
    if (!in_unit_gamut(oklab_to_linear_srgb(vec3<f32>(new_l, lab.yz)))) {
        kept = vec2<f32>(0.0);
        added = lab.yz + chroma;
    }
    var inside = 0.0;
    var outside = 1.0;
    for (var i = 0u; i < 12u; i = i + 1u) {
        let share = 0.5 * (inside + outside);
        if (in_unit_gamut(oklab_to_linear_srgb(vec3<f32>(new_l, kept + added * share)))) {
            inside = share;
        } else {
            outside = share;
        }
    }
    return linear_to_srgb(oklab_to_linear_srgb(vec3<f32>(new_l, kept + added * inside)));
}

// The custom profile's Zone Editor, blended by its Amount, then the photo's own (whose mask
// smoothing factor `main` has already measured).
fn apply_zone_tints(srgb: vec3<f32>, coord: vec2<u32>, is_raw: u32, photo_smoothing_factor: f32) -> vec3<f32> {
    var toned = srgb;
    if (adjustments.global.has_profile == 1u && adjustments.global.profile_zone_tint.enabled == 1u) {
        let factor = zone_tint_smoothing_factor(coord, is_raw, adjustments.global.profile_zone_tint.smoothing.x);
        let profile_toned = apply_zone_tint(toned, adjustments.global.profile_zone_tint, factor);
        toned = clamp(
            toned + adjustments.global.profile_amount * (profile_toned - toned),
            vec3<f32>(0.0),
            vec3<f32>(1.0)
        );
    }
    if (adjustments.global.zone_tint.enabled == 1u) {
        toned = apply_zone_tint(toned, adjustments.global.zone_tint, photo_smoothing_factor);
    }
    return toned;
}
