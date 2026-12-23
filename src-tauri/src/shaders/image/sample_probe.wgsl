// Sample probes (the pickers of targeted adjustments), part of the image shader
// (`gpu_processing::image_shader_source`).

// A sample probe writes the colour a targeted adjustment reads at its stage
// instead of the finished pixel (`gpu_processing::SampleProbe`).
override SAMPLE_PROBE: u32 = 0u;
const SAMPLE_PROBE_HSL: u32 = 1u;
const SAMPLE_PROBE_CURVE: u32 = 2u;
const SAMPLE_PROBE_MASK_CURVE: u32 = 3u;
const SAMPLE_PROBE_POINT_COLOR: u32 = 4u;
const SAMPLE_PROBE_ZONE_TINT: u32 = 5u;
const SAMPLE_PROBE_WHITE_BALANCE: u32 = 6u;
const SAMPLE_PROBE_LUT_INPUT: u32 = 7u;
const SAMPLE_PROBE_BLEND_BACKDROP: u32 = 8u;
const SAMPLE_PROBE_ZONE_SMOOTHING: u32 = 9u;
const SAMPLE_PROBE_DEHAZE_BASE: u32 = 10u;

// Dehaze version 2's probe renders the whole photo on the small grid of its output
// (`guided_filter::haze_grid`): each probe pixel stands for the input pixels it covers.
// The input pixel at the centre of probe pixel `id` of `probe_dims`.
fn dehaze_probe_coord(id: vec2<u32>, probe_dims: vec2<u32>) -> vec2<u32> {
    let full = textureDimensions(input_texture);
    let centre = (vec2<f32>(id) + 0.5) * vec2<f32>(full) / vec2<f32>(probe_dims);
    return min(vec2<u32>(centre), full - vec2<u32>(1u));
}

// The input under probe pixel `id`, averaged in linear light over up to 8 × 8 taps (as the
// guided filter's `hz_downsample`), stored as the input is (display-encoded unless RAW).
fn dehaze_probe_input(id: vec2<u32>, probe_dims: vec2<u32>, is_raw: u32) -> vec3<f32> {
    let full = vec2<i32>(textureDimensions(input_texture));
    let ratio = vec2<f32>(full) / vec2<f32>(probe_dims);
    let taps = vec2<i32>(clamp(ceil(ratio), vec2<f32>(1.0), vec2<f32>(8.0)));
    let origin = vec2<f32>(id) * ratio;
    var sum = vec3<f32>(0.0);
    for (var j = 0; j < taps.y; j = j + 1) {
        for (var i = 0; i < taps.x; i = i + 1) {
            let position = origin + (vec2<f32>(f32(i), f32(j)) + 0.5) / vec2<f32>(taps) * ratio;
            let coord = clamp(vec2<i32>(position), vec2<i32>(0), full - vec2<i32>(1));
            let stored = textureLoad(input_texture, coord, 0).rgb;
            sum += select(stored, srgb_to_linear(stored), is_raw == 0u);
        }
    }
    let mean = sum / f32(taps.x * taps.y);
    return select(mean, linear_to_srgb(mean), is_raw == 0u);
}

// The hue (0-1), saturation and value `apply_hsl_panel` weighs its bands by;
// neutral pixels, which it leaves alone, read as zero.
fn hsl_probe(color: vec3<f32>) -> vec4<f32> {
    let safe_color = max(color, vec3<f32>(0.0));
    if (distance(safe_color.r, safe_color.g) < 0.001 && distance(safe_color.g, safe_color.b) < 0.001) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let hsv = rgb_to_hsv(safe_color);
    return vec4<f32>(hsv.x / 360.0, hsv.y, hsv.z, 1.0);
}

// The colour the white balance eyedropper reads, before any white balance: its channels over
// the largest (the ratios that say its white, kept at full 8-bit precision at any brightness),
// alpha 0 for black, which says nothing.
fn white_balance_probe(color: vec3<f32>) -> vec4<f32> {
    let safe_color = max(color, vec3<f32>(0.0));
    let largest = max(safe_color.r, max(safe_color.g, safe_color.b));
    if (largest < 1e-6) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(safe_color / largest, 1.0);
}

// The values a tone curve reads: red, green, blue and the luma its luma curve uses.
fn curve_probe(color: vec3<f32>) -> vec4<f32> {
    let safe_color = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(safe_color, get_luma(safe_color));
}
