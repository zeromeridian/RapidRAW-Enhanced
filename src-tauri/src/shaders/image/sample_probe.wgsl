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
