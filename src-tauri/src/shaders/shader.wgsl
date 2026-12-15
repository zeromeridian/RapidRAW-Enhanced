// The image shader's upstream part. The fork's features are in `image/*.wgsl`, joined after
// this file by `gpu_processing::image_shader_source`.

struct Point {
    x: f32,
    y: f32,
    _pad1: f32,
    _pad2: f32,
}

struct HslColor {
    hue: f32,
    saturation: f32,
    luminance: f32,
    _pad: f32,
}

struct ColorGradeSettings {
    hue: f32,
    saturation: f32,
    luminance: f32,
    _pad: f32,
}

struct ColorCalibrationSettings {
    shadows_tint: f32,
    red_hue: f32,
    red_saturation: f32,
    green_hue: f32,
    green_saturation: f32,
    blue_hue: f32,
    blue_saturation: f32,
    _pad1: f32,
}

struct GlobalAdjustments {
    exposure: f32,
    brightness: f32,
    contrast: f32,
    highlights: f32,
    shadows: f32,
    whites: f32,
    blacks: f32,
    saturation: f32,
    temperature: f32,
    tint: f32,
    vibrance: f32,
    hue: f32,
    monochrome: u32,
    centre_x: f32,
    centre_y: f32,

    sharpness: f32,
    luma_noise_reduction: f32,
    color_noise_reduction: f32,
    clarity: f32,
    dehaze: f32,
    structure: f32,
    centre: f32,
    vignette_amount: f32,
    vignette_midpoint: f32,
    vignette_roundness: f32,
    vignette_feather: f32,
    grain_amount: f32,
    grain_size: f32,
    grain_roughness: f32,

    chromatic_aberration_red_cyan: f32,
    chromatic_aberration_blue_yellow: f32,
    show_clipping: u32,
    is_raw_image: u32,
    halation_hue_shift: f32,

    has_lut: u32,
    lut_intensity: f32,
    tonemapper_mode: u32,
    natural_exposure_ev: f32,
    vignette_center_x: f32,
    vignette_center_y: f32,
    // A custom profile (`custom_profile.rs`): on, its Amount (0–2) and its shaper's range.
    has_profile: u32,

    profile_amount: f32,
    profile_stops_below: f32,
    profile_stops_above: f32,
    agx_pipe_to_rendering_matrix: mat3x3<f32>,
    agx_rendering_to_pipe_matrix: mat3x3<f32>,
    // A RAW's white in Kelvin as a linear sRGB correction (`white_balance::apply`).
    white_balance_matrix: mat3x3<f32>,

    white_balance_on: u32,
    _pad_cg2: f32,
    _pad_cg3: f32,
    _pad_cg4: f32,
    color_grading_shadows: ColorGradeSettings,
    color_grading_midtones: ColorGradeSettings,
    color_grading_highlights: ColorGradeSettings,
    color_grading_global: ColorGradeSettings,
    color_grading_blending: f32,
    color_grading_balance: f32,
    _pad2: f32,
    _pad3: f32,

    color_calibration: ColorCalibrationSettings,

    hsl: array<HslColor, 8>,
    luma_curve: array<Point, 16>,
    red_curve: array<Point, 16>,
    green_curve: array<Point, 16>,
    blue_curve: array<Point, 16>,
    luma_curve_count: u32,
    red_curve_count: u32,
    green_curve_count: u32,
    blue_curve_count: u32,
    _pad_end1: f32,
    _pad_end2: f32,
    _pad_end3: f32,
    _pad_end4: f32,

    glow_amount: f32,
    halation_amount: f32,
    flare_amount: f32,
    sharpness_threshold: f32,

    gaussian_blur_amount: f32,
    _pad_motion_blur2: f32,
    glow_hue: f32,
    glow_saturation: f32,

    point_colors: array<PointColor, 8>,
    point_color_count: u32,
    point_color_visualize: u32,
    slider_preview: u32,
    _pad_point_color2: f32,

    zone_tint: ZoneTint,

    // The custom profile's own tone curve, applied before the photo's (`CURVE_OWNER_PROFILE`).
    profile_luma_curve: array<Point, 16>,
    profile_red_curve: array<Point, 16>,
    profile_green_curve: array<Point, 16>,
    profile_blue_curve: array<Point, 16>,
    profile_luma_curve_count: u32,
    profile_red_curve_count: u32,
    profile_green_curve_count: u32,
    profile_blue_curve_count: u32,
    // The custom profile's own Zone Editor, applied before the photo's.
    profile_zone_tint: ZoneTint,
}

struct MaskAdjustments {
    exposure: f32,
    brightness: f32,
    contrast: f32,
    highlights: f32,
    shadows: f32,
    whites: f32,
    blacks: f32,
    saturation: f32,
    temperature: f32,
    tint: f32,
    vibrance: f32,
    monochrome: u32,
    blend_mode: u32,
    _pad_color2: f32,
    _pad_color3: f32,

    sharpness: f32,
    luma_noise_reduction: f32,
    color_noise_reduction: f32,
    clarity: f32,
    dehaze: f32,
    structure: f32,

    glow_amount: f32,
    halation_amount: f32,
    flare_amount: f32,
    sharpness_threshold: f32,
    vignette_amount: f32,
    vignette_midpoint: f32,
    vignette_roundness: f32,
    vignette_feather: f32,
    grain_amount: f32,
    grain_size: f32,
    grain_roughness: f32,
    gaussian_blur_amount: f32,
    glow_hue: f32,
    glow_saturation: f32,

    hue: f32,
    color_grading_shadows: ColorGradeSettings,
    color_grading_midtones: ColorGradeSettings,
    color_grading_highlights: ColorGradeSettings,
    color_grading_global: ColorGradeSettings,
    color_grading_blending: f32,
    color_grading_balance: f32,
    _pad5: f32,
    _pad6: f32,

    color_calibration: ColorCalibrationSettings,

    hsl: array<HslColor, 8>,
    luma_curve: array<Point, 16>,
    red_curve: array<Point, 16>,
    green_curve: array<Point, 16>,
    blue_curve: array<Point, 16>,
    luma_curve_count: u32,
    red_curve_count: u32,
    green_curve_count: u32,
    blue_curve_count: u32,
    halation_hue_shift: f32,
    _pad_end5: f32,
    _pad_end6: f32,
    _pad_end7: f32,
}

struct AllAdjustments {
    global: GlobalAdjustments,
    mask_adjustments: array<MaskAdjustments, 32>,
    mask_count: u32,
    tile_offset_x: u32,
    tile_offset_y: u32,
    mask_atlas_cols: u32,
}

struct HslRange {
    center: f32,
    width: f32,
}

const HSL_RANGES: array<HslRange, 8> = array<HslRange, 8>(
    HslRange(358.0, 35.0),  // Red
    HslRange(25.0, 45.0),   // Orange
    HslRange(60.0, 40.0),   // Yellow
    HslRange(115.0, 90.0),  // Green
    HslRange(180.0, 60.0),  // Aqua
    HslRange(225.0, 60.0),  // Blue
    HslRange(280.0, 55.0),  // Purple
    HslRange(330.0, 50.0)   // Magenta
);

@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var output_texture: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<storage, read> adjustments: AllAdjustments;

@group(0) @binding(3) var mask_textures: texture_2d_array<f32>;

@group(0) @binding(4) var lut_texture: texture_3d<f32>;
@group(0) @binding(5) var lut_sampler: sampler;

@group(0) @binding(6) var sharpness_blur_texture: texture_2d<f32>;
@group(0) @binding(7) var tonal_blur_texture: texture_2d<f32>;
@group(0) @binding(8) var clarity_blur_texture: texture_2d<f32>;
@group(0) @binding(9) var structure_blur_texture: texture_2d<f32>;

@group(0) @binding(10) var flare_texture: texture_2d<f32>;
@group(0) @binding(11) var linear_sampler: sampler;

// The custom profile's 3D table, shaper-encoded in and out (`custom_profile.rs`).
@group(0) @binding(12) var profile_texture: texture_3d<f32>;
// Only `bake_profile` (`image/custom_profile.wgsl`) writes it: one shaper-encoded colour per
// lattice point.
@group(0) @binding(13) var<storage, read_write> profile_bake_output: array<vec4<f32>>;

// The guided filter's textures of the input (`guided_filter.rs`; upstream binds them at 12
// to 15), placeholders when no slider reads them (`guided_filter::need`): the tonal
// (a, b) of log2 luminance with Sharpening's wide band and level (`sh_band`), the tone base
// (`tb_stamp`), Dehaze's haze veil, and Dehaze's airlight and scene mean with the tone
// stats at (2, 0) (`tb_peak`). With only positive Sharpening just the first is built.
@group(0) @binding(14) var gf_coeffs_texture: texture_2d<f32>;
@group(0) @binding(15) var tone_base_texture: texture_2d<f32>;
@group(0) @binding(16) var haze_texture: texture_2d<f32>;
@group(0) @binding(17) var airlight_texture: texture_2d<f32>;

const LUMA_COEFF = vec3<f32>(0.2126, 0.7152, 0.0722);

fn get_luma(c: vec3<f32>) -> f32 {
    return dot(c, LUMA_COEFF);
}

fn monochrome_srgb(c: vec3<f32>) -> vec3<f32> {
    return linear_to_srgb(vec3<f32>(get_luma(srgb_to_linear(max(c, vec3<f32>(0.0))))));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let cutoff = vec3<f32>(0.04045);
    let a = vec3<f32>(0.055);
    let higher = pow((c + a) / (1.0 + a), vec3<f32>(2.4));
    let lower = c / 12.92;
    return select(higher, lower, c <= cutoff);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let c_clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let cutoff = vec3<f32>(0.0031308);
    let a = vec3<f32>(0.055);
    let higher = (1.0 + a) * pow(c_clamped, vec3<f32>(1.0 / 2.4)) - a;
    let lower = c_clamped * 12.92;
    return select(higher, lower, c_clamped <= cutoff);
}

fn linear_to_srgb_extended(c: vec3<f32>) -> vec3<f32> {
    let safe_c = max(c, vec3<f32>(0.0));
    let cutoff = vec3<f32>(0.0031308);
    let a = vec3<f32>(0.055);
    let higher = (1.0 + a) * pow(safe_c, vec3<f32>(1.0 / 2.4)) - a;
    let lower = safe_c * 12.92;
    return select(higher, lower, safe_c <= cutoff);
}

fn rgb_to_hsv(c: vec3<f32>) -> vec3<f32> {
    let c_max = max(c.r, max(c.g, c.b));
    let c_min = min(c.r, min(c.g, c.b));
    let delta = c_max - c_min;
    var h: f32 = 0.0;
    if (delta > 0.0) {
        if (c_max == c.r) { h = 60.0 * (((c.g - c.b) / delta) % 6.0); }
        else if (c_max == c.g) { h = 60.0 * (((c.b - c.r) / delta) + 2.0); }
        else { h = 60.0 * (((c.r - c.g) / delta) + 4.0); }
    }
    if (h < 0.0) { h += 360.0; }
    let s = select(0.0, delta / c_max, c_max > 0.0);
    return vec3<f32>(h, s, c_max);
}

fn hsv_to_rgb(c: vec3<f32>) -> vec3<f32> {
    let h = c.x; let s = c.y; let v = c.z;
    let C = v * s;
    let X = C * (1.0 - abs((h / 60.0) % 2.0 - 1.0));
    let m = v - C;
    var rgb_prime: vec3<f32>;
    if (h < 60.0) { rgb_prime = vec3<f32>(C, X, 0.0); }
    else if (h < 120.0) { rgb_prime = vec3<f32>(X, C, 0.0); }
    else if (h < 180.0) { rgb_prime = vec3<f32>(0.0, C, X); }
    else if (h < 240.0) { rgb_prime = vec3<f32>(0.0, X, C); }
    else if (h < 300.0) { rgb_prime = vec3<f32>(X, 0.0, C); }
    else { rgb_prime = vec3<f32>(C, 0.0, X); }
    return rgb_prime + vec3<f32>(m, m, m);
}

fn apply_hue_shift(color: vec3<f32>, shift_degrees: f32) -> vec3<f32> {
    if (abs(shift_degrees) < 0.01) {
        return color;
    }
    let srgb_color = linear_to_srgb_extended(color);
    let hsv = rgb_to_hsv(srgb_color);
    var shifted_h = hsv.x + shift_degrees;
    shifted_h = (shifted_h + 360.0) % 360.0;
    let shifted_srgb = hsv_to_rgb(vec3<f32>(shifted_h, hsv.y, hsv.z));
    return srgb_to_linear(shifted_srgb);
}

fn get_raw_hsl_influence(hue: f32, center: f32, width: f32) -> f32 {
    let dist = min(abs(hue - center), 360.0 - abs(hue - center));
    const sharpness = 1.5;
    let falloff = dist / (width * 0.5);
    return exp(-sharpness * falloff * falloff);
}

fn hash(p: vec2<f32>) -> f32 {
    var p3  = fract(vec3<f32>(p.xyx) * .1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn gradient_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);

    let ga = vec2<f32>(hash(i + vec2(0.0, 0.0)), hash(i + vec2(0.0, 0.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;
    let gb = vec2<f32>(hash(i + vec2(1.0, 0.0)), hash(i + vec2(1.0, 0.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;
    let gc = vec2<f32>(hash(i + vec2(0.0, 1.0)), hash(i + vec2(0.0, 1.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;
    let gd = vec2<f32>(hash(i + vec2(1.0, 1.0)), hash(i + vec2(1.0, 1.0) + vec2(11.0, 37.0))) * 2.0 - 1.0;

    let dot_00 = dot(ga, f - vec2(0.0, 0.0));
    let dot_10 = dot(gb, f - vec2(1.0, 0.0));
    let dot_01 = dot(gc, f - vec2(0.0, 1.0));
    let dot_11 = dot(gd, f - vec2(1.0, 1.0));

    let bottom_interp = mix(dot_00, dot_10, u.x);
    let top_interp = mix(dot_01, dot_11, u.x);

    return mix(bottom_interp, top_interp, u.y);
}

fn dither(coords: vec2<u32>) -> f32 {
    let p = vec2<f32>(coords);
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
}

fn interpolate_cubic_hermite(x: f32, p1: Point, p2: Point, m1: f32, m2: f32) -> f32 {
    let dx = p2.x - p1.x;
    if (dx <= 0.0) { return p1.y; }
    let t = (x - p1.x) / dx;
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    return h00 * p1.y + h10 * m1 * dx + h01 * p2.y + h11 * m2 * dx;
}

// Curves are read where they are, in the uniform buffer: passed by value, each 16-point curve
// was copied into slow per-thread memory for every pixel. A curve is named by its owner (the
// photo, `CURVE_OWNER_PHOTO`, its custom profile, `CURVE_OWNER_PROFILE`, or a mask's index) and
// its channel.
const CURVE_OWNER_PHOTO: u32 = 0xffffffffu;
const CURVE_OWNER_PROFILE: u32 = 0xfffffffeu;
const CURVE_LUMA: u32 = 0u;
const CURVE_RED: u32 = 1u;
const CURVE_GREEN: u32 = 2u;
const CURVE_BLUE: u32 = 3u;

fn curve_point(owner: u32, channel: u32, index: u32) -> Point {
    if (owner == CURVE_OWNER_PROFILE) {
        switch channel {
            case 0u: { return adjustments.global.profile_luma_curve[index]; }
            case 1u: { return adjustments.global.profile_red_curve[index]; }
            case 2u: { return adjustments.global.profile_green_curve[index]; }
            default: { return adjustments.global.profile_blue_curve[index]; }
        }
    }
    if (owner == CURVE_OWNER_PHOTO) {
        switch channel {
            case 0u: { return adjustments.global.luma_curve[index]; }
            case 1u: { return adjustments.global.red_curve[index]; }
            case 2u: { return adjustments.global.green_curve[index]; }
            default: { return adjustments.global.blue_curve[index]; }
        }
    }
    let mask = &adjustments.mask_adjustments[owner];
    switch channel {
        case 0u: { return mask.luma_curve[index]; }
        case 1u: { return mask.red_curve[index]; }
        case 2u: { return mask.green_curve[index]; }
        default: { return mask.blue_curve[index]; }
    }
}

fn curve_count(owner: u32, channel: u32) -> u32 {
    if (owner == CURVE_OWNER_PROFILE) {
        switch channel {
            case 0u: { return adjustments.global.profile_luma_curve_count; }
            case 1u: { return adjustments.global.profile_red_curve_count; }
            case 2u: { return adjustments.global.profile_green_curve_count; }
            default: { return adjustments.global.profile_blue_curve_count; }
        }
    }
    if (owner == CURVE_OWNER_PHOTO) {
        switch channel {
            case 0u: { return adjustments.global.luma_curve_count; }
            case 1u: { return adjustments.global.red_curve_count; }
            case 2u: { return adjustments.global.green_curve_count; }
            default: { return adjustments.global.blue_curve_count; }
        }
    }
    let mask = &adjustments.mask_adjustments[owner];
    switch channel {
        case 0u: { return mask.luma_curve_count; }
        case 1u: { return mask.red_curve_count; }
        case 2u: { return mask.green_curve_count; }
        default: { return mask.blue_curve_count; }
    }
}

fn apply_curve(val: f32, owner: u32, channel: u32) -> f32 {
    let count = curve_count(owner, channel);
    if (count < 2u) { return val; }
    let x = val * 255.0;
    let first = curve_point(owner, channel, 0u);
    if (x <= first.x) { return first.y / 255.0; }
    let last = curve_point(owner, channel, count - 1u);
    if (x >= last.x) { return last.y / 255.0; }
    for (var i = 0u; i < 15u; i = i + 1u) {
        if (i >= count - 1u) { break; }
        let p1 = curve_point(owner, channel, i);
        let p2 = curve_point(owner, channel, i + 1u);
        if (x <= p2.x) {
            // p0 is read only for i > 0 (the first segment's tangent ignores it).
            let p0 = curve_point(owner, channel, select(i - 1u, 0u, i == 0u));
            let p3 = curve_point(owner, channel, min(count - 1u, i + 2u));
            let delta_before = (p1.y - p0.y) / max(0.001, p1.x - p0.x);
            let delta_current = (p2.y - p1.y) / max(0.001, p2.x - p1.x);
            let delta_after = (p3.y - p2.y) / max(0.001, p3.x - p2.x);
            var tangent_at_p1: f32;
            var tangent_at_p2: f32;
            if (i == 0u) { tangent_at_p1 = delta_current; } else {
                if (delta_before * delta_current <= 0.0) { tangent_at_p1 = 0.0; } else { tangent_at_p1 = (delta_before + delta_current) / 2.0; }
            }
            if (i + 1u == count - 1u) { tangent_at_p2 = delta_current; } else {
                if (delta_current * delta_after <= 0.0) { tangent_at_p2 = 0.0; } else { tangent_at_p2 = (delta_current + delta_after) / 2.0; }
            }
            if (delta_current != 0.0) {
                let alpha = tangent_at_p1 / delta_current;
                let beta = tangent_at_p2 / delta_current;
                if (alpha * alpha + beta * beta > 9.0) {
                    let tau = 3.0 / sqrt(alpha * alpha + beta * beta);
                    tangent_at_p1 = tangent_at_p1 * tau;
                    tangent_at_p2 = tangent_at_p2 * tau;
                }
            }
            let result_y = interpolate_cubic_hermite(x, p1, p2, tangent_at_p1, tangent_at_p2);
            return clamp(result_y / 255.0, 0.0, 1.0);
        }
    }
    return last.y / 255.0;
}

// Upstream's Furka tone sliders (`ec9a583a` … `30cbd32d`): Highlights and Shadows move each
// pixel's edge-aware tone base (`sample_tone_base`) in log2, keeping its detail; Whites and
// Blacks shape the ends after Contrast; Contrast curves around the photo's own median; Clarity
// and Structure boost the base's fine and broad detail (in `main`).
const GF_LUMA_FLOOR: f32 = 1.0e-4;
const GF_NOISE_LO: f32 = 0.0;
const GF_NOISE_HI: f32 = 0.01;
const TB_UP_SIGMA: f32 = 0.25;
const TB_FIT_SIGMA: f32 = 1.5;
const TB_FIT_EPS: f32 = 0.15;
const LC_FINE_CORE: f32 = 0.07;
const LC_BROAD_CORE: f32 = 0.25;
const LC_TEXTURE_LO: f32 = 0.33;
const LC_TEXTURE_HI: f32 = 0.62;
const LC_FINE_SIGMA: f32 = 1.0;
const LC_EDGE_LO: f32 = 0.25;
const LC_EDGE_HI: f32 = 0.8;
const LC_BROAD_SIGMA: f32 = 1.0;
const LC_CLARITY_GAIN: f32 = 2.3;
const LC_CLARITY_BROAD: f32 = 1.5;
const LC_CLARITY_SOFTEN: f32 = 0.45;
const LC_STRUCTURE_FINE: f32 = 2.0;
const LC_STRUCTURE_BROAD: f32 = 5.0;
const LC_STRUCTURE_SOFTEN: f32 = 0.45;
const LC_BRIGHT_LIMIT: f32 = 1.0;
const LC_DARK_LIMIT: f32 = 2.0;
const TONE_FLOOR: f32 = 1.0e-6;
const TONE_DETAIL_KEEP: f32 = 0.9;
const TONE_DETAIL_SIGMA: f32 = 2.5;
const PULL_DETAIL_KEEP: f32 = 1.0;
const TONE_HS_UNIT: f32 = 1.2;
const TONE_WB_UNIT: f32 = 0.4;
// Upstream scales the Whites slider by 40 and the fork by 30 (`image_processing::SCALES`,
// also read by glow, halation and flare), so the fork's unit is 0.4 × 30 / 40: the same
// strength per slider step as upstream.
const TONE_WHITES_UNIT: f32 = 0.3;
const TONE_MAX: f32 = 1.1;
const TONE_SLOPE_FLOOR: f32 = 0.25;
const HIGHLIGHT_PIVOT: f32 = -3.0;
const HIGHLIGHT_KNEE: f32 = 1.0;
const HIGHLIGHT_PULL: f32 = 1.5;
const HIGHLIGHT_PUSH: f32 = 1.5;
const HIGHLIGHT_MAX: f32 = 1.3;
const HIGHLIGHT_PUSH_MAX: f32 = 1.6;
const HIGHLIGHT_CEILING: f32 = -0.1;
const HIGHLIGHT_CLIP_HOLD: f32 = 1.0;
const HIGHLIGHT_HOLD_RANGE: f32 = 2.0;
const HIGHLIGHT_HOLD_TOP: f32 = 0.5;
const AGX_WHITE_LEVEL: f32 = 2.53;
const HIGHLIGHT_SHOULDER: f32 = 1.5;
const HIGHLIGHT_WHITE_LO: f32 = -1.0;
const HIGHLIGHT_WHITE_HI: f32 = 1.0;
const HIGHLIGHT_NEUTRAL: f32 = 0.6;
const HIGHLIGHT_TINT_LO: f32 = 0.25;
const HIGHLIGHT_TINT_HI: f32 = 0.6;
const SHADOW_PIVOT: f32 = -2.4;
const SHADOW_KNEE: f32 = 0.8;
const SHADOW_LIFT: f32 = 1.4;
const SHADOW_DROP: f32 = 2.0;
const SHADOW_MAX: f32 = 2.0;
const SHADOW_DROP_MAX: f32 = 2.0;
const SHADOW_BLACK_LO: f32 = -10.0;
const SHADOW_BLACK_HI: f32 = -6.5;
const SHADOW_POP: f32 = 0.7;
const SHADOW_POP_SIGMA: f32 = 1.0;
// Whites and Blacks reach as far as Lightroom Classic's (fork, owner 2026-12-05, measured with
// `reference_renders::tone_sweep_responses`): positive Whites lifts from the deep shadows up,
// like LrC moving the white point, and Blacks pulls or lifts into the midtones, like LrC moving
// the black point. Negative Whites already matched LrC and keeps upstream's values. Upstream's
// values, for hand merges: positive Whites used `WHITE_PIVOT`, `WHITE_KNEE`, `WHITE_PUSH` 0.82
// and `WHITE_PUSH_MAX` 3.0; `BLACK_PIVOT` -3.0, `BLACK_DROP_PIVOT` -3.75, `BLACK_KNEE` 1.5 for
// both directions, `BLACK_LIFT` 1.0, `BLACK_MAX` 3.0, `BLACK_DROP` 6.0, `BLACK_DROP_MAX` 2.0.
const WHITE_PIVOT: f32 = -2.3;
const WHITE_KNEE: f32 = 0.3;
const WHITE_PUSH_PIVOT: f32 = -6.7;
const WHITE_PUSH_KNEE: f32 = 1.5;
const WHITE_PULL: f32 = 1.0;
const WHITE_PUSH: f32 = 1.15;
const WHITE_MAX: f32 = 4.0;
const WHITE_PUSH_MAX: f32 = 1.1;
const BLACK_PIVOT: f32 = -1.0;
const BLACK_DROP_PIVOT: f32 = -1.1;
const BLACK_EASE: f32 = 0.8;
const BLACK_KNEE: f32 = 3.0;
const BLACK_DROP_KNEE: f32 = 0.5;
const BLACK_LIFT: f32 = 1.1;
const BLACK_DROP: f32 = 1.25;
const BLACK_MAX: f32 = 1.3;
const BLACK_DROP_MAX: f32 = 8.0;
const BLACK_POP: f32 = 0.7;
const BLACK_FINE_POP: f32 = 0.35;
const BLACK_FINE_CORE: f32 = 0.1;
const BLACK_FLOOR: f32 = 0.0025;
const BLACK_FLOOR_SPREAD: f32 = 0.05;
const BLACK_TOE: f32 = 0.5;
const BLACK_TOE_END: f32 = 0.3;
const BLACK_TOE_GAIN: f32 = 16.0;
const CONTRAST_GAIN: f32 = 1.25;
const CONTRAST_END_KEEP: f32 = 0.75;
const CONTRAST_PIVOT_LO: f32 = 0.15;
const CONTRAST_PIVOT_HI: f32 = 0.6;

fn tone_ramp(x: f32, knee: f32) -> f32 {
    let u = max(x, 0.0);
    return u * u / (u + knee);
}

fn tone_ramp_slope(x: f32, knee: f32) -> f32 {
    let u = max(x, 0.0);
    return u * (u + 2.0 * knee) / ((u + knee) * (u + knee));
}

fn tone_lift(amount: f32, depth: f32, lift: f32, drop: f32, limit: f32, drop_limit: f32) -> f32 {
    let rate = select(lift, drop, amount < 0.0);
    let cap = select(limit, drop_limit, amount < 0.0);
    return amount * cap * (1.0 - exp(-rate * depth / cap));
}

fn shape_detail(d: f32, sigma: f32) -> f32 {
    let x = d / sigma;
    return d / (1.0 + x * x);
}

fn detail_core(d: f32, core: f32) -> f32 {
    return d * d / (d * d + core * core);
}

fn limit_local_gain(x: f32) -> f32 {
    return x / (1.0 + abs(x) / select(LC_DARK_LIMIT, LC_BRIGHT_LIMIT, x > 0.0));
}

// How many EV brighter the tone sliders measure the light than it is, so they act on the tones
// the tone mapper shows (fork, Plan item 1): for RAWs under Natural, which shows mid-grey
// brighter than the sliders' constants expect (`NATURAL_TONE_OFFSET`, from the curve) and adds
// the file's exposure compensation after them; 0 under Basic and AgX.
fn tone_reference_ev() -> f32 {
    if (adjustments.global.tonemapper_mode == TONE_MAPPER_MODE_NATURAL && adjustments.global.is_raw_image == 1u) {
        return NATURAL_TONE_OFFSET + adjustments.global.natural_exposure_ev;
    }
    return 0.0;
}

// The log2 level just under where the tone mapper shows white, which Highlights keeps the
// photo's own white from passing, as the tone sliders measure it (`tone_reference_ev`): 1.0
// for Basic, AgX's white (upstream), and for RAWs under Natural its headroom (fork; Natural
// maps `NATURAL_HEADROOM` to white).
fn highlight_ceiling() -> f32 {
    let mode = adjustments.global.tonemapper_mode;
    if (mode == TONE_MAPPER_MODE_AGX) {
        return AGX_WHITE_LEVEL + HIGHLIGHT_CEILING;
    }
    if (mode == TONE_MAPPER_MODE_NATURAL && adjustments.global.is_raw_image == 1u) {
        return log2(NATURAL_HEADROOM) + NATURAL_TONE_OFFSET + HIGHLIGHT_CEILING;
    }
    return HIGHLIGHT_CEILING;
}

fn highlight_shift(level: f32, hl: f32, white_level: f32, clipped: f32) -> f32 {
    var shift = tone_lift(-hl, tone_ramp(level - HIGHLIGHT_PIVOT, HIGHLIGHT_KNEE), HIGHLIGHT_PULL, HIGHLIGHT_PUSH, HIGHLIGHT_MAX, HIGHLIGHT_PUSH_MAX);
    if (shift > 0.0) {
        let at_white = tone_lift(-hl, tone_ramp(white_level - HIGHLIGHT_PIVOT, HIGHLIGHT_KNEE), HIGHLIGHT_PULL, HIGHLIGHT_PUSH, HIGHLIGHT_MAX, HIGHLIGHT_PUSH_MAX);
        let ceiling = highlight_ceiling();
        let pinned = clamp((white_level - ceiling) / max(at_white, TONE_FLOOR), 0.0, 1.0);
        let dull = clamp(ceiling - white_level, 0.0, 1.0);
        shift *= mix(1.0, max(pinned, dull), smoothstep(white_level - HIGHLIGHT_SHOULDER, white_level, level));
        shift *= 1.0 - HIGHLIGHT_CLIP_HOLD * clipped * smoothstep(white_level - HIGHLIGHT_HOLD_RANGE, white_level - HIGHLIGHT_HOLD_TOP, level);
    }
    return shift;
}

fn shadow_shift(shade: f32, log_luma: f32, sh: f32) -> f32 {
    return select(1.0, smoothstep(SHADOW_BLACK_LO, SHADOW_BLACK_HI, log_luma), sh > 0.0) * tone_lift(sh, tone_ramp(SHADOW_PIVOT - shade, SHADOW_KNEE), SHADOW_LIFT, SHADOW_DROP, SHADOW_MAX, SHADOW_DROP_MAX);
}

// The photo's key (median log2 luminance) after the photo's own Highlights and Shadows:
// Contrast's pivot.
fn toned_key(key: f32, white_level: f32) -> f32 {
    let hl = clamp(adjustments.global.highlights * TONE_HS_UNIT, -TONE_MAX, TONE_MAX);
    let sh = clamp(adjustments.global.shadows * TONE_HS_UNIT, -TONE_MAX, TONE_MAX);
    let level = key - highlight_shift(key, hl, white_level, 0.0);
    return level + shadow_shift(level, key, sh);
}

// Highlights and Shadows. Returns the colour and, in w, the slope Highlights leaves at the
// pixel, which Whites reads (`apply_tone_ends`).
fn apply_tonal_adjustments(
    color: vec3<f32>,
    fine_detail: f32,
    broad_detail: f32,
    tone_detail: f32,
    clipped: f32,
    highlights: f32,
    shadows: f32,
    white_level: f32
) -> vec4<f32> {
    if (highlights == 0.0 && shadows == 0.0) {
        return vec4<f32>(color, 1.0);
    }
    let hl = clamp(highlights * TONE_HS_UNIT, -TONE_MAX, TONE_MAX);
    let sh = clamp(shadows * TONE_HS_UNIT, -TONE_MAX, TONE_MAX);
    let luma = get_luma(max(color, vec3<f32>(0.0)));
    if (luma < TONE_FLOOR) {
        return vec4<f32>(color, 1.0);
    }

    let log_luma = log2(luma);
    let shaped = shape_detail(fine_detail + broad_detail, TONE_DETAIL_SIGMA);
    let kept = TONE_DETAIL_KEEP * shaped;
    let kept_tone = TONE_DETAIL_KEEP * shape_detail(fine_detail + tone_detail, TONE_DETAIL_SIGMA);
    let kept_broad = kept_tone - TONE_DETAIL_KEEP * shape_detail(fine_detail, TONE_DETAIL_SIGMA);
    let region = log_luma - kept;

    var level = region;
    let lead = log_luma - select(TONE_DETAIL_KEEP, PULL_DETAIL_KEEP, hl < 0.0) * shaped;
    let depth = tone_ramp(lead - HIGHLIGHT_PIVOT, HIGHLIGHT_KNEE);
    let slope = 1.0 - max(-hl, 0.0) * HIGHLIGHT_PULL * exp(-HIGHLIGHT_PULL * depth / HIGHLIGHT_MAX)
              * tone_ramp_slope(lead - HIGHLIGHT_PIVOT, HIGHLIGHT_KNEE);
    level -= highlight_shift(lead, hl, white_level, clipped);
    let pull = min(level - region, 0.0);
    let lit = level;
    let shade = log_luma - kept_tone + level - region;
    level += shadow_shift(shade, log_luma, sh);
    let lift = level - lit;

    let pop = max(lift, 0.0) * SHADOW_POP * shape_detail(kept_broad, SHADOW_POP_SIGMA);
    let gain = exp2(level - region + pop);
    var rgb = color * gain;

    if (pull < 0.0) {
        let top = max(color.r, max(color.g, color.b));
        let saturation = (top - min(color.r, min(color.g, color.b))) / max(top, TONE_FLOOR);
        let neutral = smoothstep(HIGHLIGHT_WHITE_LO, HIGHLIGHT_WHITE_HI, log_luma) * min(-pull, 1.0) * HIGHLIGHT_NEUTRAL
                    * (1.0 - smoothstep(HIGHLIGHT_TINT_LO, HIGHLIGHT_TINT_HI, saturation));
        rgb = mix(rgb, vec3<f32>(luma * gain), neutral);
    }
    if (lift > 0.0) {
        rgb = mix(rgb, vec3<f32>(get_luma(rgb)), clamp(lift * 0.03, 0.0, 0.12));
    }
    return vec4<f32>(rgb, slope);
}

fn black_floor(luma: f32, bl: f32) -> f32 {
    return max(bl, 0.0) * BLACK_FLOOR * BLACK_FLOOR_SPREAD / (BLACK_FLOOR_SPREAD + max(luma, 0.0));
}

fn black_toe(rgb: vec3<f32>, bl: f32) -> vec3<f32> {
    let positive = max(rgb, vec3<f32>(0.0));
    let luma = get_luma(positive);
    if (bl <= 0.0 || luma < TONE_FLOOR) {
        return rgb;
    }
    let u = min(pow(luma, 1.0 / 2.2) / BLACK_TOE_END, 1.0);
    let w = (1.0 - u) * (1.0 - u);
    let gain = min(pow(u, -2.2 * bl * BLACK_TOE * w), BLACK_TOE_GAIN);
    return rgb + positive * (gain - 1.0);
}

// Whites and Blacks, after Contrast. `slope` is `apply_tonal_adjustments`' w.
fn apply_tone_ends(
    color: vec3<f32>,
    slope: f32,
    fine_detail: f32,
    tone_detail: f32,
    highlights: f32,
    whites: f32,
    blacks: f32
) -> vec3<f32> {
    if (whites == 0.0 && blacks == 0.0) {
        return color;
    }
    let hl = clamp(highlights * TONE_HS_UNIT, -TONE_MAX, TONE_MAX);
    let wh = clamp(whites * TONE_WHITES_UNIT, -TONE_MAX, TONE_MAX);
    let bl = clamp(blacks * TONE_WB_UNIT, -TONE_MAX, TONE_MAX);
    let luma = get_luma(max(color, vec3<f32>(0.0)));
    if (luma < TONE_FLOOR) {
        return color + vec3<f32>(black_floor(luma, bl));
    }

    let own = log2(luma);
    let shaped = shape_detail(fine_detail + tone_detail, TONE_DETAIL_SIGMA);
    let kept = TONE_DETAIL_KEEP * shaped;
    let kept_broad = kept - TONE_DETAIL_KEEP * shape_detail(fine_detail, TONE_DETAIL_SIGMA);
    var ends = own;
    let white_pivot = select(WHITE_PIVOT, WHITE_PUSH_PIVOT, wh > 0.0) - max(tone_lift(-hl, tone_ramp(WHITE_PIVOT - HIGHLIGHT_PIVOT, HIGHLIGHT_KNEE), HIGHLIGHT_PULL, HIGHLIGHT_PUSH, HIGHLIGHT_MAX, HIGHLIGHT_PUSH_MAX), 0.0);
    let white_knee = select(WHITE_KNEE, WHITE_PUSH_KNEE, wh > 0.0);
    let white_pull = min(WHITE_PULL, max(1.0 - TONE_SLOPE_FLOOR / max(slope, TONE_SLOPE_FLOOR), 0.0) / max(-wh, TONE_FLOOR));
    let white_held = select(TONE_DETAIL_KEEP, PULL_DETAIL_KEEP, wh < 0.0) * shaped;
    let white_shift = tone_lift(-wh, tone_ramp(ends - white_held - white_pivot, white_knee), white_pull, WHITE_PUSH, WHITE_MAX, WHITE_PUSH_MAX);
    ends -= white_shift;
    let pulled = min(ends - own, 0.0);
    let black_amount = select(bl, bl * (1.0 + BLACK_EASE * (1.0 - bl)), bl > 0.0);
    let black_shift = tone_lift(black_amount, tone_ramp(select(BLACK_PIVOT, BLACK_DROP_PIVOT, bl < 0.0) - (ends - kept), select(BLACK_KNEE, BLACK_DROP_KNEE, bl < 0.0)), BLACK_LIFT, BLACK_DROP, BLACK_MAX, BLACK_DROP_MAX);
    let black_lift = max(black_shift, 0.0);
    let fine_kept = TONE_DETAIL_KEEP * shape_detail(fine_detail, TONE_DETAIL_SIGMA);
    ends += black_shift + black_lift * (BLACK_POP * shape_detail(kept_broad, SHADOW_POP_SIGMA)
          + BLACK_FINE_POP * shape_detail(fine_kept, SHADOW_POP_SIGMA) * detail_core(fine_kept, BLACK_FINE_CORE));

    let gain = exp2(ends - own);
    var rgb = color * gain;

    if (pulled < 0.0) {
        let top = max(color.r, max(color.g, color.b));
        let saturation = (top - min(color.r, min(color.g, color.b))) / max(top, TONE_FLOOR);
        let neutral = smoothstep(HIGHLIGHT_WHITE_LO, HIGHLIGHT_WHITE_HI, own) * min(-pulled, 1.0) * HIGHLIGHT_NEUTRAL
                    * (1.0 - smoothstep(HIGHLIGHT_TINT_LO, HIGHLIGHT_TINT_HI, saturation));
        rgb = mix(rgb, vec3<f32>(luma * gain), neutral);
    }
    let raised = max(ends - own, 0.0);
    if (raised > 0.0) {
        rgb = mix(rgb, vec3<f32>(get_luma(rgb)), clamp(raised * 0.03, 0.0, 0.12));
    }
    let toed = black_toe(rgb, bl);
    return toed + vec3<f32>(black_floor(get_luma(max(toed, vec3<f32>(0.0))), bl));
}

fn contrast_half(t: vec3<f32>, mid: f32, end: f32) -> vec3<f32> {
    return t * (end + t * ((3.0 - 2.0 * end - mid) + t * (end + mid - 2.0)));
}

// Contrast: a smooth S-curve in display space around `key` (log2 linear), which keeps
// detail at both ends.
fn apply_contrast(color: vec3<f32>, con: f32, key: f32) -> vec3<f32> {
    if (con == 0.0) {
        return color;
    }
    let safe_rgb = max(color, vec3<f32>(0.0));
    let g = 2.2;
    let perceptual = clamp(pow(safe_rgb, vec3<f32>(1.0 / g)), vec3<f32>(0.0), vec3<f32>(1.0));
    let strength = pow(2.0, con * CONTRAST_GAIN);
    let end = pow(strength, -CONTRAST_END_KEEP);
    let scale = min(1.0, 3.0 / sqrt(strength * strength + end * end));
    let pivot = clamp(pow(exp2(key), 1.0 / g), CONTRAST_PIVOT_LO, CONTRAST_PIVOT_HI);
    let low_part = pivot * contrast_half(perceptual / pivot, strength * scale, end * scale);
    let high_part = 1.0 - (1.0 - pivot) * contrast_half((1.0 - perceptual) / (1.0 - pivot), strength * scale, end * scale);
    let curved_perceptual = select(high_part, low_part, perceptual < vec3<f32>(pivot));
    let contrast_adjusted_rgb = pow(max(curved_perceptual, vec3<f32>(0.0)), vec3<f32>(g));
    let mix_factor = smoothstep(vec3<f32>(1.0), vec3<f32>(1.01), safe_rgb);
    return mix(contrast_adjusted_rgb, color, mix_factor);
}

// The Whites gain glow, halation and lens flare (`flare.wgsl`) apply to their light source,
// unchanged since before the Furka tone sliders.
fn apply_light_whites(color: vec3<f32>, wh: f32) -> vec3<f32> {
    if (wh == 0.0) {
        return color;
    }
    return color / max(1.0 - wh * 0.25, 0.01);
}

// A guided texture at a pixel of the full input, bilinearly.
fn sample_gf_tex(tex: texture_2d<f32>, abs_coord: vec2<u32>) -> vec4<f32> {
    let full = vec2<f32>(textureDimensions(input_texture));
    let low_i = vec2<i32>(textureDimensions(tex));
    let p = (vec2<f32>(abs_coord) + 0.5) / full * vec2<f32>(low_i) - 0.5;
    let fl = floor(p);
    let w = p - fl;
    let max_idx = low_i - vec2<i32>(1);
    let c0 = clamp(vec2<i32>(fl), vec2<i32>(0), max_idx);
    let c1 = clamp(vec2<i32>(fl) + vec2<i32>(1), vec2<i32>(0), max_idx);
    let v00 = textureLoad(tex, c0, 0);
    let v10 = textureLoad(tex, vec2<i32>(c1.x, c0.y), 0);
    let v01 = textureLoad(tex, vec2<i32>(c0.x, c1.y), 0);
    let v11 = textureLoad(tex, c1, 0);
    return mix(mix(v00, v10, w.x), mix(v01, v11, w.x), w.y);
}

struct ToneBase {
    base: vec4<f32>,
    tone_detail: f32,
    clipped: f32,
}

// The tone base at a pixel whose log2 luminance is `log_luma`: x its own level (fitted to the
// pixel's brightness, so soft edges do not staircase), y the broad detail, z the texture and
// w the edge range; plus the tone detail and the clipped share.
fn sample_tone_base(abs_coord: vec2<u32>, log_luma: f32) -> ToneBase {
    let full = vec2<f32>(textureDimensions(input_texture));
    let low = vec2<i32>(textureDimensions(tone_base_texture));
    let pos = (vec2<f32>(abs_coord) + 0.5) / full * vec2<f32>(low) - 0.5;
    let centre = vec2<i32>(round(pos));
    var total = vec2<f32>(0.0);
    var tone_total = vec2<f32>(0.0);
    var weight_sum = 0.0;
    var edge = 0.0;
    var fit = vec3<f32>(0.0);
    var fit_moments = vec2<f32>(0.0);
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let q = centre + vec2<i32>(i, j);
            let offset = abs(vec2<f32>(q) - pos);
            let tent = max(1.0 - offset / 1.5, vec2<f32>(0.0));
            let bilinear = max(1.0 - offset, vec2<f32>(0.0));
            let texel = textureLoad(tone_base_texture, clamp(q, vec2<i32>(0), low - vec2<i32>(1)), 0);
            let texture_range = unpack2x16float(bitcast<u32>(texel.z));
            let broad_guide = unpack2x16float(bitcast<u32>(texel.y));
            let level = texel.x;
            let broad = broad_guide.x;
            let guide = level + broad_guide.y;
            let g = (guide - log_luma) / TB_FIT_SIGMA;
            let r = tent.x * tent.y * exp(-0.5 * g * g) + 1.0e-7;
            fit += vec3<f32>(r, r * guide, r * level);
            fit_moments += vec2<f32>(r * guide * guide, r * guide * level);
            edge += texture_range.y * bilinear.x * bilinear.y;
            let d = (level - log_luma) / TB_UP_SIGMA;
            let e = (level - broad - log_luma) / TB_UP_SIGMA;
            let w = tent.x * tent.y / (1.0 + d * d + e * e) + 1.0e-7;
            total += vec2<f32>(broad, texture_range.x) * w;
            tone_total += unpack2x16float(bitcast<u32>(texel.w)) * w;
            weight_sum += w;
        }
    }
    let tone = tone_total / weight_sum;
    let fit_guide = fit.y / fit.x;
    let fit_level = fit.z / fit.x;
    let spread = max(fit_moments.x / fit.x - fit_guide * fit_guide, 0.0);
    let slope = clamp((fit_moments.y / fit.x - fit_guide * fit_level) / (spread + TB_FIT_EPS), 0.0, 1.0);
    let follow = fit_level + slope * (log_luma - fit_guide);
    return ToneBase(vec4<f32>(follow, total / weight_sum, edge), tone.x, tone.y);
}

fn apply_linear_exposure(color_in: vec3<f32>, exposure_adj: f32) -> vec3<f32> {
    if (exposure_adj == 0.0) {
        return color_in;
    }
    return color_in * pow(2.0, exposure_adj);
}

fn apply_filmic_exposure(color_in: vec3<f32>, brightness_adj: f32) -> vec3<f32> {
    if (brightness_adj == 0.0) {
        return color_in;
    }
    const RATIONAL_CURVE_MIX: f32 = 0.95;
    const MIDTONE_STRENGTH: f32 = 1.2;
    const TOP_ANCHOR: f32 = 1.06;
    let original_luma = get_luma(color_in);
    if (abs(original_luma) < 0.00001) {
        return color_in;
    }
    let direct_adj = brightness_adj * (1.0 - RATIONAL_CURVE_MIX);
    let rational_adj = brightness_adj * RATIONAL_CURVE_MIX;
    let scale = pow(2.0, direct_adj);
    let k = pow(2.0, -rational_adj * MIDTONE_STRENGTH);
    let luma_abs = abs(original_luma);
    let luma_floor = floor(luma_abs / TOP_ANCHOR) * TOP_ANCHOR;
    let luma_norm = (luma_abs - luma_floor) / TOP_ANCHOR;
    let shaped_norm = luma_norm / (luma_norm + (1.0 - luma_norm) * k);
    let shaped_luma_abs = luma_floor + (shaped_norm * TOP_ANCHOR);
    let new_luma = sign(original_luma) * shaped_luma_abs * scale;
    let chroma = color_in - vec3<f32>(original_luma);
    let total_luma_scale = new_luma / original_luma;
    let luma_weight = clamp(new_luma, 0.0, 2.0) * 0.5;
    let dynamic_exp = mix(0.95, 0.65, luma_weight);
    let base_chroma_scale = pow(total_luma_scale, dynamic_exp);
    let highlight_rolloff = 1.0 / (1.0 + max(0.0, new_luma - 0.9) * 2.0);
    let chroma_scale = base_chroma_scale * highlight_rolloff;
    return vec3<f32>(new_luma) + chroma * chroma_scale;
}

fn apply_color_calibration(color: vec3<f32>, cal: ColorCalibrationSettings) -> vec3<f32> {
    let h_r = cal.red_hue;
    let h_g = cal.green_hue;
    let h_b = cal.blue_hue;
    let r_prime = vec3<f32>(1.0 - abs(h_r), max(0.0, h_r), max(0.0, -h_r));
    let g_prime = vec3<f32>(max(0.0, -h_g), 1.0 - abs(h_g), max(0.0, h_g));
    let b_prime = vec3<f32>(max(0.0, h_b), max(0.0, -h_b), 1.0 - abs(h_b));
    let hue_matrix = mat3x3<f32>(r_prime, g_prime, b_prime);
    var c = hue_matrix * color;

    let luma = get_luma(max(vec3(0.0), c));
    let desaturated_color = vec3<f32>(luma);
    let sat_vector = c - desaturated_color;

    let color_sum = c.r + c.g + c.b;
    var masks = vec3<f32>(0.0);
    if (color_sum > 0.001) {
        masks = c / color_sum;
    }

    let total_sat_adjustment =
        masks.r * cal.red_saturation +
        masks.g * cal.green_saturation +
        masks.b * cal.blue_saturation;

    c += sat_vector * total_sat_adjustment;

    let st = cal.shadows_tint;
    if (abs(st) > 0.001) {
        let shadow_luma = get_luma(max(vec3(0.0), c));
        let mask = 1.0 - smoothstep(0.0, 0.3, shadow_luma);
        let tint_mult = vec3<f32>(1.0 + st * 0.25, 1.0 - st * 0.25, 1.0 + st * 0.25);
        c = mix(c, c * tint_mult, mask);
    }

    return c;
}

fn apply_white_balance(color: vec3<f32>, temp: f32, tnt: f32) -> vec3<f32> {
    var rgb = color;
    let temp_kelvin_mult = vec3<f32>(1.0 + temp * 0.2, 1.0 + temp * 0.05, 1.0 - temp * 0.2);
    let tint_mult = vec3<f32>(1.0 + tnt * 0.25, 1.0 - tnt * 0.25, 1.0 + tnt * 0.25);
    rgb *= temp_kelvin_mult * tint_mult;
    return rgb;
}

fn apply_creative_color(color: vec3<f32>, sat: f32, vib: f32) -> vec3<f32> {
    var processed = color;
    let luma = get_luma(processed);

    if (sat != 0.0) {
        processed = mix(vec3<f32>(luma), processed, 1.0 + sat);
    }
    if (vib == 0.0) { return processed; }
    let c_max = max(processed.r, max(processed.g, processed.b));
    let c_min = min(processed.r, min(processed.g, processed.b));
    let delta = c_max - c_min;
    if (delta < 0.02) {
        return processed;
    }
    let current_sat = delta / max(c_max, 0.001);
    if (vib > 0.0) {
        let sat_mask = 1.0 - smoothstep(0.4, 0.9, current_sat);
        let hsv = rgb_to_hsv(processed);
        let hue = hsv.x;
        let skin_center = 25.0;
        let hue_dist = min(abs(hue - skin_center), 360.0 - abs(hue - skin_center));
        let is_skin = smoothstep(35.0, 10.0, hue_dist);
        let skin_dampener = mix(1.0, 0.6, is_skin);
        let amount = vib * sat_mask * skin_dampener * 3.0;
        processed = mix(vec3<f32>(luma), processed, 1.0 + amount);
    } else {
        let desat_mask = 1.0 - smoothstep(0.2, 0.8, current_sat);
        let amount = vib * desat_mask;
        processed = mix(vec3<f32>(luma), processed, 1.0 + amount);
    }
    return processed;
}

fn apply_hsl_panel(color: vec3<f32>, hsl_adjustments: array<HslColor, 8>, coords_i: vec2<i32>) -> vec3<f32> {
    let safe_color = max(color, vec3<f32>(0.0));
    if (distance(safe_color.r, safe_color.g) < 0.001 && distance(safe_color.g, safe_color.b) < 0.001) {
        return safe_color;
    }
    let original_hsv = rgb_to_hsv(safe_color);
    let original_luma = get_luma(safe_color);

    let saturation_mask = smoothstep(0.05, 0.20, original_hsv.y);
    let luminance_weight = smoothstep(0.0, 1.0, original_hsv.y);

    if (saturation_mask < 0.001 && luminance_weight < 0.001) {
        return safe_color;
    }

    let original_hue = original_hsv.x;

    var raw_influences: array<f32, 8>;
    var total_raw_influence: f32 = 0.0;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let range = HSL_RANGES[i];
        let influence = get_raw_hsl_influence(original_hue, range.center, range.width);
        raw_influences[i] = influence;
        total_raw_influence += influence;
    }

    var total_hue_shift: f32 = 0.0;
    var total_sat_multiplier: f32 = 0.0;
    var total_lum_adjust: f32 = 0.0;

    for (var i = 0u; i < 8u; i = i + 1u) {
        let normalized_influence = raw_influences[i] / total_raw_influence;

        let hue_sat_influence = normalized_influence * saturation_mask;
        let luma_influence = normalized_influence * luminance_weight;

        total_hue_shift += hsl_adjustments[i].hue * 2.0 * hue_sat_influence;
        total_sat_multiplier += hsl_adjustments[i].saturation * hue_sat_influence;
        total_lum_adjust += hsl_adjustments[i].luminance * luma_influence;
    }

    return shift_hsv(original_hsv, original_luma, total_hue_shift, total_sat_multiplier, total_lum_adjust);
}

// Rotates a colour's hue by `hue_shift` degrees, scales its saturation by 1 + `sat_multiplier`
// and its luma by 1 + `lum_adjust`; shared by the colour mixer and Point Color.
fn shift_hsv(original_hsv: vec3<f32>, original_luma: f32, hue_shift: f32, sat_multiplier: f32, lum_adjust: f32) -> vec3<f32> {
    if (original_hsv.y * (1.0 + sat_multiplier) < 0.0001) {
        let final_luma = original_luma * (1.0 + lum_adjust);
        return vec3<f32>(final_luma);
    }
    var hsv = original_hsv;
    hsv.x = (hsv.x + hue_shift + 360.0) % 360.0;
    hsv.y = clamp(hsv.y * (1.0 + sat_multiplier), 0.0, 1.0);
    let hs_shifted_rgb = hsv_to_rgb(vec3<f32>(hsv.x, hsv.y, original_hsv.z));
    let new_luma = get_luma(hs_shifted_rgb);
    let target_luma = original_luma * (1.0 + lum_adjust);
    if (new_luma < 0.0001) {
        return vec3<f32>(max(0.0, target_luma));
    }
    return hs_shifted_rgb * (target_luma / new_luma);
}

fn apply_color_grading(color: vec3<f32>, shadows: ColorGradeSettings, midtones: ColorGradeSettings, highlights: ColorGradeSettings, global: ColorGradeSettings, blending: f32, balance: f32) -> vec3<f32> {
    let luma = get_luma(max(vec3(0.0), color));
    let base_shadow_crossover = 0.1;
    let base_highlight_crossover = 0.5;
    let balance_range = 0.5;
    let shadow_crossover = base_shadow_crossover + max(0.0, -balance) * balance_range;
    let highlight_crossover = base_highlight_crossover - max(0.0, balance) * balance_range;
    let feather = 0.2 * blending;
    let final_shadow_crossover = min(shadow_crossover, highlight_crossover - 0.01);
    let shadow_mask = 1.0 - smoothstep(final_shadow_crossover - feather, final_shadow_crossover + feather, luma);
    let highlight_mask = smoothstep(highlight_crossover - feather, highlight_crossover + feather, luma);
    let midtone_mask = max(0.0, 1.0 - shadow_mask - highlight_mask);
    let global_mask = 1.0;
    var graded_color = color;
    let shadow_sat_strength = 0.3;
    let shadow_lum_strength = 0.5;
    let midtone_sat_strength = 0.6;
    let midtone_lum_strength = 0.8;
    let highlight_sat_strength = 0.8;
    let highlight_lum_strength = 1.0;
    let global_sat_strength = 1.0;
    let global_lum_strength = 1.0;
    if (shadows.saturation > 0.001) { let tint_rgb = hsv_to_rgb(vec3<f32>(shadows.hue, 1.0, 1.0)); graded_color += (tint_rgb - 0.5) * shadows.saturation * shadow_mask * shadow_sat_strength; }
    graded_color += shadows.luminance * shadow_mask * shadow_lum_strength;
    if (midtones.saturation > 0.001) { let tint_rgb = hsv_to_rgb(vec3<f32>(midtones.hue, 1.0, 1.0)); graded_color += (tint_rgb - 0.5) * midtones.saturation * midtone_mask * midtone_sat_strength; }
    graded_color += midtones.luminance * midtone_mask * midtone_lum_strength;
    if (highlights.saturation > 0.001) { let tint_rgb = hsv_to_rgb(vec3<f32>(highlights.hue, 1.0, 1.0)); graded_color += (tint_rgb - 0.5) * highlights.saturation * highlight_mask * highlight_sat_strength; }
    graded_color += highlights.luminance * highlight_mask * highlight_lum_strength;
    if (global.saturation > 0.001) { let tint_rgb = hsv_to_rgb(vec3<f32>(global.hue, 1.0, 1.0)); graded_color += (tint_rgb - 0.5) * global.saturation * global_mask * global_sat_strength; }
    graded_color += global.luminance * global_mask * global_lum_strength;
    return graded_color;
}

// Sharpening, upstream's as of `30cbd32d` (`93d60247`: halo-free and independent of
// Exposure): on the sqrt of linear luminance, the fine detail against the sharpness blur
// plus the guided wide band (`sh_band`), cored by Threshold, held within the 3×3
// neighbourhood's range and kept off deep shadows and near-white. Negative amounts soften
// toward the sharpness blur.
const SH_NR_FINE: f32 = 0.5;
const SH_WIDE_SPAN: f32 = 2.0;

fn sharpen_tap(coords: vec2<i32>, max_idx: vec2<i32>, is_raw: u32) -> f32 {
    var s = textureLoad(input_texture, vec2<u32>(clamp(coords, vec2<i32>(0), max_idx)), 0).rgb;
    if (is_raw == 0u) { s = srgb_to_linear(s); }
    return sqrt(max(get_luma(s), 0.0));
}

// Upstream's luma noise reduction strength as a noise level (`luma_nr_sigma`, upstream's
// NR rework, not ported): raises the fine detail's threshold with Luminance NR, so
// sharpening does not bring back the noise it removed.
fn luma_nr_sigma(amount: f32) -> f32 {
    return 0.002 + 0.06 * pow(amount, 1.3);
}

fn sharpen_nr_sigma(luma_nr: f32) -> f32 {
    let nr = clamp(luma_nr, 0.0, 1.0);
    let to_sensor = exp2(-0.5 * clamp(adjustments.global.exposure, -10.0, 10.0));
    return select(0.0, luma_nr_sigma(nr) * to_sensor, nr > 0.001);
}

fn sharpen_core(d: f32, t: f32) -> f32 {
    return d * d * d / (d * d + t * t);
}

fn sharpen_threshold(threshold: f32) -> f32 {
    return max(threshold * 0.07, 1e-4);
}

// The fine detail's Threshold, raised with Luminance NR (`slider_preview.wgsl` maps it).
fn sharpen_fine_threshold(threshold: f32, luma_nr: f32) -> f32 {
    return max(sharpen_threshold(threshold), SH_NR_FINE * sharpen_nr_sigma(luma_nr));
}

fn apply_sharpen(
    color: vec3<f32>,
    b1_in: vec3<f32>,
    coords_i: vec2<i32>,
    abs_coord: vec2<u32>,
    amount: f32,
    threshold: f32,
    luma_nr: f32,
    is_raw: u32
) -> vec3<f32> {
    if (abs(amount) < 0.0005) {
        return color;
    }

    var b1_lin = b1_in;
    if (is_raw == 0u) { b1_lin = srgb_to_linear(b1_in); }

    if (amount < 0.0) {
        return mix(color, b1_lin, clamp(-amount * 0.5, 0.0, 1.0));
    }

    let l = sqrt(max(get_luma(color), 0.0));
    let l1 = sqrt(max(get_luma(b1_lin), 0.0));
    let band = sample_gf_tex(gf_coeffs_texture, abs_coord).zw;
    let wide = band.x * min(l, SH_WIDE_SPAN * band.y);

    let max_idx = vec2<i32>(textureDimensions(input_texture)) - vec2<i32>(1);
    var lo = l;
    var hi = l;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let s = sharpen_tap(coords_i + vec2<i32>(dx, dy), max_idx, is_raw);
            lo = min(lo, s);
            hi = max(hi, s);
        }
    }

    let t = sharpen_threshold(threshold);
    let t_fine = sharpen_fine_threshold(threshold, luma_nr);
    let detail = sharpen_core(l - l1, t_fine) + 0.5 * sharpen_core(wide, t);
    let tapered = detail / (1.0 + abs(detail) * 12.0);
    let delta = tapered * amount * 5.2 / (1.0 + 0.4 * max(amount - 1.0, 0.0));
    let range = hi - lo;
    let up_room = (hi - l + range * 0.15 + 0.004) * 0.7;
    let down_room = (l - lo + range * 0.05 + 0.002) * 0.7;
    let up = max(delta, 0.0);
    let down = max(-delta, 0.0) * 0.7;
    var l_new = l + up * up_room / (up_room + up) - down * down_room / (down_room + down);

    let shadow_floor = select(0.03, 0.10, is_raw == 1u);
    let prot = smoothstep(0.0, shadow_floor, l) * (1.0 - smoothstep(0.92, 1.0, l));
    l_new = max(mix(l, l_new, prot), 0.0);

    let ratio = l_new / max(l, 1e-4);
    return color * (ratio * ratio);
}

// Centré's weight at a pixel: 1 at its centre (`centre_pos`, 0–1 in the frame), fading to 0 outside.
fn centre_mask_at(centre_pos: vec2<f32>, coords_i: vec2<i32>) -> f32 {
    let full_dims_f = vec2<f32>(textureDimensions(input_texture));
    let coord_f = vec2<f32>(coords_i);
    let midpoint = 0.4;
    let feather = 0.375;
    let aspect = full_dims_f.y / full_dims_f.x;
    let uv_centered = (coord_f / full_dims_f - centre_pos) * 2.0;
    let d = length(uv_centered * vec2<f32>(1.0, aspect)) * 0.5;
    return 1.0 - smoothstep(midpoint - feather, midpoint + feather, d);
}

// Centré's clarity at a pixel, added to Clarity: positive at its centre, negative outside.
fn centre_clarity_strength(centre_amount: f32, centre_pos: vec2<f32>, coords_i: vec2<i32>) -> f32 {
    if (centre_amount == 0.0) {
        return 0.0;
    }
    const CLARITY_SCALE: f32 = 0.9;
    return centre_amount * (2.0 * centre_mask_at(centre_pos, coords_i) - 1.0) * CLARITY_SCALE;
}

fn apply_centre_tonal_and_color(
    color_in: vec3<f32>,
    centre_amount: f32,
    centre_pos: vec2<f32>,
    coords_i: vec2<i32>
) -> vec3<f32> {
    if (centre_amount == 0.0) {
        return color_in;
    }
    let centre_mask = centre_mask_at(centre_pos, coords_i);

    const EXPOSURE_SCALE: f32 = 0.5;
    const VIBRANCE_SCALE: f32 = 0.4;
    const SATURATION_CENTER_SCALE: f32 = 0.3;
    const SATURATION_EDGE_SCALE: f32 = 0.8;

    var processed_color = color_in;

    let exposure_boost = centre_mask * centre_amount * EXPOSURE_SCALE;
    processed_color = apply_filmic_exposure(processed_color, exposure_boost);

    let vibrance_center_boost = centre_mask * centre_amount * VIBRANCE_SCALE;
    let saturation_center_boost = centre_mask * centre_amount * SATURATION_CENTER_SCALE;
    let saturation_edge_effect = -(1.0 - centre_mask) * centre_amount * SATURATION_EDGE_SCALE;
    let total_saturation_effect = saturation_center_boost + saturation_edge_effect;
    processed_color = apply_creative_color(processed_color, total_saturation_effect, vibrance_center_boost);

    return processed_color;
}

fn apply_vignette_effect(
    color_in: vec3<f32>,
    amount: f32,
    midpoint: f32,
    roundness: f32,
    feather: f32,
    center: vec2<f32>,
    coords: vec2<u32>
) -> vec3<f32> {
    if (amount == 0.0) {
        return color_in;
    }
    let full_dims = vec2<f32>(textureDimensions(input_texture));
    let coord = vec2<f32>(coords);
    let aspect = full_dims.y / full_dims.x;
    let uv_centered = (coord / full_dims - center) * 2.0;
    let power = 1.0 - roundness;
    let uv_round = sign(uv_centered) * pow(abs(uv_centered), vec2<f32>(power, power));
    let distance = length(uv_round * vec2<f32>(1.0, aspect)) * 0.5;
    let falloff = smoothstep(midpoint - feather * 0.5, midpoint + feather * 0.5, distance);
    const VIGNETTE_STRENGTH: f32 = 1.3;
    let effect = clamp(amount * VIGNETTE_STRENGTH * falloff, -1.0, 1.0);
    if (effect < 0.0) {
        return color_in * (1.0 + effect);
    }
    return mix(color_in, vec3<f32>(1.0), effect);
}

fn grain_delta(
    color_in: vec3<f32>,
    coords: vec2<i32>,
    amount: f32,
    size: f32,
    roughness: f32,
    scale: f32
) -> vec3<f32> {
    if (amount <= 0.0) {
        return vec3<f32>(0.0);
    }
    let coord = vec2<f32>(coords);
    let grain_frequency = (1.0 / max(size, 0.1)) / scale;
    let luma = max(0.0, get_luma(color_in));
    let luma_mask = smoothstep(0.0, 0.15, luma) * (1.0 - smoothstep(0.6, 1.0, luma));
    let base_coord = coord * grain_frequency;
    let rough_coord = coord * grain_frequency * 0.6;
    let noise_base = gradient_noise(base_coord);
    let noise_rough = gradient_noise(rough_coord + vec2<f32>(5.2, 1.3));
    let noise_val = mix(noise_base, noise_rough, roughness);
    return vec3<f32>(noise_val) * amount * 0.5 * luma_mask;
}

const HZ_OMEGA: f32 = 0.95;
const HZ_FLOOR: f32 = 0.35;
const HZ_KNEE: f32 = 0.1;
const HZ_T_MIN: f32 = 0.1;
const HZ_TOLERANCE: f32 = 0.25;
const HZ_BRIGHT_LO: f32 = 0.8;
const HZ_BRIGHT_HI: f32 = 1.25;
const HZ_GUIDE_GAMMA: f32 = 0.4545;
const HZ_GUIDE_MAX: f32 = 1.5;
const HZ_MIST: f32 = 0.5;
const HZ_LIFT: f32 = 0.55;
const HZ_DETAIL_MAX: f32 = 2.5;
const HZ_DETAIL_SIGMA: f32 = 0.8;
const HZ_CHROMA_MAX: f32 = 1.45;
const HZ_CHROMA_FLOOR: f32 = 0.01;

// Upstream's Dehaze (`9fc41e4a`): a dark channel prior against the photo's estimated
// airlight, its veil edge-aware (`hz_*` in `guided.wgsl`), with detail and colour kept;
// negative values add a mist tinted by the scene. `local_luma` is the tonal guided filter's
// local brightness. Runs before Exposure, in the input's own light, like the airlight.
fn apply_dehaze(color: vec3<f32>, abs_coord: vec2<u32>, local_luma: f32, amount: f32) -> vec3<f32> {
    if (amount == 0.0) { return color; }

    let air = textureLoad(airlight_texture, vec2<i32>(0, 0), 0);
    let rgb = max(color, vec3<f32>(0.0));
    let guide = min(pow(get_luma(rgb) / air.w, HZ_GUIDE_GAMMA), HZ_GUIDE_MAX);
    let ab = sample_gf_tex(haze_texture, abs_coord).xy;
    let veil = clamp(ab.x * guide + ab.y, 0.0, 1.0);

    if (amount < 0.0) {
        let scene = textureLoad(airlight_texture, vec2<i32>(1, 0), 0);
        let mist_tint = mix(vec3<f32>(1.0), scene.rgb / scene.w, 0.5);
        let mist_light = mist_tint * sqrt(scene.w * air.w);
        let density = min(-amount, 1.0) * HZ_MIST * mix(0.4, 1.0, veil);
        return mix(color, mist_light, density);
    }

    let detail = clamp(get_luma(rgb) / max(local_luma, 1.0e-6), 0.25, 4.0);
    let local_rgb = rgb / detail;
    let n = local_rgb / air.rgb;
    let pixel_dark = min(n.r, min(n.g, n.b));
    let strength = 1.0 - (1.0 - min(amount, 1.0)) * (1.0 - min(amount, 1.0));
    let t_smooth = max(1.0 - strength * HZ_OMEGA * veil, HZ_T_MIN);
    let t_floor = (1.0 - min(pixel_dark, 1.0)) / (1.0 - HZ_FLOOR * min(pixel_dark, 1.0));
    let knee = max(HZ_KNEE - abs(t_smooth - t_floor), 0.0) / HZ_KNEE;
    var t = min(max(t_smooth, t_floor) + knee * knee * HZ_KNEE * 0.25, 1.0);
    let distance = max(abs(n.r - 1.0), max(abs(n.g - 1.0), abs(n.b - 1.0)));
    let near_air = distance / HZ_TOLERANCE;
    let bright = smoothstep(HZ_BRIGHT_LO, HZ_BRIGHT_HI, max(n.r, max(n.g, n.b)));
    t = mix(t, 1.0, max(exp(-near_air * near_air), bright));
    var recovered = max(local_rgb + (1.0 / t - 1.0) * min(local_rgb - air.rgb, vec3<f32>(0.0)), vec3<f32>(0.0));
    let local_l = max(get_luma(local_rgb), 1.0e-6);
    let recovered_l = max(get_luma(recovered), 1.0e-6);
    let chroma_in = length(local_rgb / local_l - 1.0);
    let chroma_out = recovered / recovered_l - 1.0;
    let chroma_limit = HZ_CHROMA_MAX * chroma_in + HZ_CHROMA_FLOOR;
    recovered = max(recovered_l * (1.0 + chroma_out * min(chroma_limit / max(length(chroma_out), 1.0e-6), 1.0)), vec3<f32>(0.0));
    let contrast_gain = get_luma(local_rgb) / max(t * get_luma(recovered), 1.0e-6);
    let detail_gain = clamp(contrast_gain, 1.0, HZ_DETAIL_MAX);
    let detail_log = log2(detail);
    let detail_out = exp2(detail_log + (detail_gain - 1.0) * shape_detail(detail_log, HZ_DETAIL_SIGMA));
    let lift = pow(t_smooth, -HZ_LIFT);
    let dehazed = recovered * detail_out;
    let rolloff = min(get_luma(dehazed) / air.w, 1.0);
    return dehazed * (lift / (1.0 + (lift - 1.0) * rolloff));
}

fn apply_noise_reduction(
    center_linear: vec3<f32>,
    coords_i: vec2<i32>,
    luma_amount: f32,
    color_amount: f32,
    scale: f32,
    is_raw: u32
) -> vec3<f32> {
    let luma_a  = clamp(luma_amount,  0.0, 1.0);
    let color_a = clamp(color_amount, 0.0, 1.0);
    if (luma_a < 0.001 && color_a < 0.001) {
        return center_linear;
    }

    let dims = vec2<i32>(textureDimensions(input_texture));
    let max_idx = dims - vec2<i32>(1);
    let center_safe   = max(center_linear, vec3<f32>(0.0));
    let center_luma   = get_luma(center_safe);
    let center_chroma = center_linear - vec3<f32>(center_luma);

    let res_factor = clamp(sqrt(scale), 0.5, 2.0);

    var new_luma   = center_luma;
    var new_chroma = center_chroma;

    // --- LUMA NOISE REDUCTION ---
    if (luma_a > 0.001) {
        let l_curve = sqrt(luma_a);

        let stride_f = mix(1.0, 2.0, smoothstep(0.45, 0.95, luma_a)) * res_factor;
        let extra    = clamp(stride_f - 1.0, 0.0, 1.0);

        let l_spatial = mix(1.0, 1.5, l_curve);
        let l_spat_n  = -1.0 / max(2.0 * l_spatial * l_spatial, 1e-6);

        let h1 = hash(vec2<f32>(coords_i));
        let h2 = hash(vec2<f32>(coords_i) + vec2<f32>(17.31, 71.13));

        var samp_luma: array<f32, 25>;
        var samp_spat: array<f32, 25>;
        var lmin: f32 = center_luma;
        var lmax: f32 = center_luma;

        samp_luma[0] = center_luma;
        samp_spat[0] = 1.0;

        var idx: u32 = 1u;
        for (var dy: i32 = -2; dy <= 2; dy = dy + 1) {
            for (var dx: i32 = -2; dx <= 2; dx = dx + 1) {
                if (dx == 0 && dy == 0) { continue; }

                let ring = max(abs(dx), abs(dy));
                let ring_factor = select(0.5, 1.0, ring == 2);
                let grow = 1.0 + extra * ring_factor;

                let jx = (h1 - 0.5) * 2.0 * extra;
                let jy = (h2 - 0.5) * 2.0 * extra;

                let off_f = vec2<f32>(f32(dx) * grow + jx, f32(dy) * grow + jy);
                let off   = vec2<i32>(i32(round(off_f.x)), i32(round(off_f.y)));
                let coord = clamp(coords_i + off, vec2<i32>(0), max_idx);

                var s = textureLoad(input_texture, vec2<u32>(coord), 0).rgb;
                if (is_raw == 0u) { s = srgb_to_linear(s); }
                let s_luma = get_luma(max(s, vec3<f32>(0.0)));
                samp_luma[idx] = s_luma;
                samp_spat[idx] = exp(f32(dx * dx + dy * dy) * l_spat_n);
                lmin = min(lmin, s_luma);
                lmax = max(lmax, s_luma);
                idx = idx + 1u;
            }
        }

        let luma_range    = lmax - lmin;
        let edge_strength = smoothstep(0.04, 0.20, luma_range);
        let edge_midpoint = (lmin + lmax) * 0.5;
        let center_side   = center_luma > edge_midpoint;

        let l_range_tol = mix(
            mix(0.025, 0.075, l_curve),
            mix(0.010, 0.025, l_curve),
            edge_strength
        );

        var samp_gate: array<f32, 25>;
        var sum_a: f32 = 0.0;
        var w_a:   f32 = 0.0;
        for (var k: u32 = 0u; k < 25u; k = k + 1u) {
            let diff = abs(samp_luma[k] - center_luma);
            let g_range = 1.0 - smoothstep(l_range_tol * 0.6, l_range_tol, diff);
            let s_side  = samp_luma[k] > edge_midpoint;
            let g_side  = select(0.0, 1.0, s_side == center_side);
            let g_edge  = mix(1.0, g_side, edge_strength);
            let w = samp_spat[k] * g_range * g_edge;
            samp_gate[k] = w;
            sum_a += samp_luma[k] * w;
            w_a   += w;
        }
        let initial_mean = sum_a / max(w_a, 1e-4);

        let outlier_tol = mix(0.07, 0.025, edge_strength);
        var sum_b: f32 = 0.0;
        var w_b:   f32 = 0.0;
        for (var k: u32 = 0u; k < 25u; k = k + 1u) {
            let init_w = samp_gate[k];
            if (init_w > 0.0001) {
                let d = samp_luma[k] - initial_mean;
                let r = abs(d) / outlier_tol;
                let bisq = max(0.0, 1.0 - r * r);
                let outlier_w = bisq * bisq;
                let w = init_w * outlier_w;
                sum_b += samp_luma[k] * w;
                w_b   += w;
            }
        }
        let robust_luma = select(initial_mean, sum_b / max(w_b, 1e-6), w_b > 0.01);

        let strength = luma_a * mix(1.0, 0.6, edge_strength);
        new_luma = mix(center_luma, robust_luma, strength);
    }

    if (color_a > 0.001) {
        let center_r_y = center_linear.r - center_luma;
        let center_b_y = center_linear.b - center_luma;
        let c_curve = sqrt(color_a);
        let stride_f = mix(2.0, 3.5, c_curve) * res_factor;

        let c_spatial = mix(2.0, 3.5, c_curve);
        let c_spat_n  = -1.0 / max(2.0 * c_spatial * c_spatial, 1e-6);

        let luma_tol = mix(0.12, 0.04, c_curve);
        let luma_n   = -1.0 / max(2.0 * luma_tol * luma_tol, 1e-6);

        let chroma_tol = mix(0.20, 0.08, c_curve);
        let chroma_n   = -1.0 / max(2.0 * chroma_tol * chroma_tol, 1e-6);

        let jh1 = hash(vec2<f32>(coords_i) + vec2<f32>(43.7, 91.1));
        let jh2 = hash(vec2<f32>(coords_i) + vec2<f32>(73.3, 17.9));
        let jx  = (jh1 - 0.5) * stride_f * 0.5;
        let jy  = (jh2 - 0.5) * stride_f * 0.5;

        var sum_r: f32 = center_r_y;
        var sum_b: f32 = center_b_y;
        var w_sum: f32 = 1.0;

        for (var dy: i32 = -2; dy <= 2; dy = dy + 1) {
            for (var dx: i32 = -2; dx <= 2; dx = dx + 1) {
                if (dx == 0 && dy == 0) { continue; }
                let off_f = vec2<f32>(f32(dx) * stride_f + jx, f32(dy) * stride_f + jy);
                let off   = vec2<i32>(i32(round(off_f.x)), i32(round(off_f.y)));
                let coord = clamp(coords_i + off, vec2<i32>(0), max_idx);
                var s = textureLoad(input_texture, vec2<u32>(coord), 0).rgb;

                if (is_raw == 0u) { s = srgb_to_linear(s); }

                let s_safe = max(s, vec3<f32>(0.0));
                let s_luma = get_luma(s_safe);
                let s_r_y  = s.r - s_luma;
                let s_b_y  = s.b - s_luma;

                let r2  = f32(dx * dx + dy * dy);
                let w_s = exp(r2 * c_spat_n);
                let dl  = s_luma - center_luma;
                let w_l = exp(dl * dl * luma_n);
                let dr  = s_r_y - center_r_y;
                let db  = s_b_y - center_b_y;
                let dc2 = dr * dr + db * db;
                let w_c = exp(dc2 * chroma_n);
                let w = w_s * w_l * w_c;

                sum_r += s_r_y * w;
                sum_b += s_b_y * w;
                w_sum += w;
            }
        }
        let filtered_r_y = sum_r / max(w_sum, 1e-6);
        let filtered_b_y = sum_b / max(w_sum, 1e-6);

        let new_r_y = mix(center_r_y, filtered_r_y, color_a);
        let new_b_y = mix(center_b_y, filtered_b_y, color_a);
        let new_g_y = -(LUMA_COEFF.r * new_r_y + LUMA_COEFF.b * new_b_y) / LUMA_COEFF.g;

        new_chroma = vec3<f32>(new_r_y, new_g_y, new_b_y);
    }

    return vec3<f32>(new_luma) + new_chroma;
}

// The input at a subpixel position, bilinear between its four pixels (upstream `68504f7f`).
// The fork interpolates the input as stored (display-encoded for non-RAW files), as its CA
// correction always worked; upstream interpolates in its linear working space.
fn sample_ca_bilinear(position: vec2<f32>, max_coords: vec2<i32>) -> vec3<f32> {
    let p = clamp(position, vec2<f32>(0.0), vec2<f32>(max_coords));
    let lo = vec2<i32>(floor(p));
    let hi = min(lo + vec2<i32>(1), max_coords);
    let weight = p - vec2<f32>(lo);
    let top = mix(textureLoad(input_texture, lo, 0).rgb,
                  textureLoad(input_texture, vec2<i32>(hi.x, lo.y), 0).rgb, weight.x);
    let bottom = mix(textureLoad(input_texture, vec2<i32>(lo.x, hi.y), 0).rgb,
                     textureLoad(input_texture, hi, 0).rgb, weight.x);
    return mix(top, bottom, weight.y);
}

// Lateral chromatic aberration: red and blue sampled at radially shifted, subpixel
// positions; green stays.
fn apply_ca_correction(coords: vec2<u32>, ca_rc: f32, ca_by: f32) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(input_texture));
    let center = dims / 2.0;
    let current_pos = vec2<f32>(coords);

    let to_center = current_pos - center;
    let dist = length(to_center);

    if (dist == 0.0) {
        return textureLoad(input_texture, coords, 0).rgb;
    }

    let dir = to_center / dist;

    let red_shift = dir * dist * ca_rc;
    let blue_shift = dir * dist * ca_by;

    let max_coords = vec2<i32>(dims - 1.0);

    let r = sample_ca_bilinear(current_pos - red_shift, max_coords).r;
    let g = textureLoad(input_texture, coords, 0).g;
    let b = sample_ca_bilinear(current_pos - blue_shift, max_coords).b;

    return vec3<f32>(r, g, b);
}

const AGX_EPSILON: f32 = 1.0e-6;
const AGX_MIN_EV: f32 = -15.2;
const AGX_MAX_EV: f32 = 5.0;
const AGX_RANGE_EV: f32 = AGX_MAX_EV - AGX_MIN_EV;
const AGX_GAMMA: f32 = 2.4;
const AGX_SLOPE: f32 = 2.3843;
const AGX_TOE_POWER: f32 = 1.5;
const AGX_SHOULDER_POWER: f32 = 1.5;
const AGX_TOE_TRANSITION_X: f32 = 0.6060606;
const AGX_TOE_TRANSITION_Y: f32 = 0.43446;
const AGX_SHOULDER_TRANSITION_X: f32 = 0.6060606;
const AGX_SHOULDER_TRANSITION_Y: f32 = 0.43446;
const AGX_INTERCEPT: f32 = -1.0112;
const AGX_TOE_SCALE: f32 = -1.0359;
const AGX_SHOULDER_SCALE: f32 = 1.3475;
const AGX_TARGET_BLACK_PRE_GAMMA: f32 = 0.0;
const AGX_TARGET_WHITE_PRE_GAMMA: f32 = 1.0;

fn agx_sigmoid(x: f32, power: f32) -> f32 {
    return x / pow(1.0 + pow(x, power), 1.0 / power);
}

fn agx_scaled_sigmoid(x: f32, scale: f32, slope: f32, power: f32, transition_x: f32, transition_y: f32) -> f32 {
    return scale * agx_sigmoid(slope * (x - transition_x) / scale, power) + transition_y;
}

fn agx_apply_curve_channel(x: f32) -> f32 {
    var result: f32 = 0.0;
    if (x < AGX_TOE_TRANSITION_X) {
        result = agx_scaled_sigmoid(x, AGX_TOE_SCALE, AGX_SLOPE, AGX_TOE_POWER, AGX_TOE_TRANSITION_X, AGX_TOE_TRANSITION_Y);
    } else if (x <= AGX_SHOULDER_TRANSITION_X) {
        result = AGX_SLOPE * x + AGX_INTERCEPT;
    } else {
        result = agx_scaled_sigmoid(x, AGX_SHOULDER_SCALE, AGX_SLOPE, AGX_SHOULDER_POWER, AGX_SHOULDER_TRANSITION_X, AGX_SHOULDER_TRANSITION_Y);
    }
    return clamp(result, AGX_TARGET_BLACK_PRE_GAMMA, AGX_TARGET_WHITE_PRE_GAMMA);
}

fn agx_compress_gamut(c: vec3<f32>) -> vec3<f32> {
    let min_c = min(c.r, min(c.g, c.b));
    if (min_c < 0.0) {
        return c - min_c;
    }
    return c;
}

fn agx_tonemap(c: vec3<f32>) -> vec3<f32> {
    let x_relative = max(c / 0.18, vec3<f32>(AGX_EPSILON));
    let log_encoded = (log2(x_relative) - AGX_MIN_EV) / AGX_RANGE_EV;
    let mapped = clamp(log_encoded, vec3<f32>(0.0), vec3<f32>(1.0));

    var curved: vec3<f32>;
    curved.r = agx_apply_curve_channel(mapped.r);
    curved.g = agx_apply_curve_channel(mapped.g);
    curved.b = agx_apply_curve_channel(mapped.b);

    let final_color = pow(max(curved, vec3<f32>(0.0)), vec3<f32>(AGX_GAMMA));

    return final_color;
}

fn agx_full_transform(color_in: vec3<f32>) -> vec3<f32> {
    let compressed_color = agx_compress_gamut(color_in);
    let color_in_agx_space = adjustments.global.agx_pipe_to_rendering_matrix * compressed_color;
    let tonemapped_agx = agx_tonemap(color_in_agx_space);
    let final_color = adjustments.global.agx_rendering_to_pipe_matrix * tonemapped_agx;
    return final_color;
}

fn legacy_tonemap(c: vec3<f32>) -> vec3<f32> {
    const a: f32 = 2.51;
    const b: f32 = 0.03;
    const c_const: f32 = 2.43;
    const d: f32 = 0.59;
    const e: f32 = 0.14;

    let x = max(c, vec3<f32>(0.0));

    let numerator = x * (a * x + b);
    let denominator = x * (c_const * x + d) + e;

    let tonemapped = select(vec3<f32>(0.0), numerator / denominator, denominator > vec3<f32>(0.00001));

    return clamp(tonemapped, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn no_tonemap(c: vec3<f32>) -> vec3<f32> {
    return c;
}

fn is_default_curve(owner: u32, channel: u32) -> bool {
    let count = curve_count(owner, channel);
    if (count < 2u) {
        return false;
    }

    var is_identity = true;
    for (var i = 0u; i < count; i = i + 1u) {
        let point = curve_point(owner, channel, i);
        if (abs(point.x - point.y) > 0.5) {
            is_identity = false;
            break;
        }
    }

    let p0 = curve_point(owner, channel, 0u);
    let p_last = curve_point(owner, channel, count - 1u);
    let p0_is_origin = abs(p0.x - 0.0) < 0.1 && abs(p0.y - 0.0) < 0.1;
    let p_last_is_end = abs(p_last.x - 255.0) < 0.1 && abs(p_last.y - 255.0) < 0.1;

    return is_identity && p0_is_origin && p_last_is_end;
}

// Whether the custom profile carries no tone curve, or only straight ones.
fn is_profile_curve_identity() -> bool {
    for (var channel = 0u; channel < 4u; channel = channel + 1u) {
        if (curve_count(CURVE_OWNER_PROFILE, channel) >= 2u && !is_default_curve(CURVE_OWNER_PROFILE, channel)) {
            return false;
        }
    }
    return true;
}

/// The photo's curves (`owner` = `CURVE_OWNER_PHOTO`), its profile's or a mask's (its index).
fn apply_all_curves(color: vec3<f32>, owner: u32) -> vec3<f32> {
    let red_is_default = is_default_curve(owner, CURVE_RED);
    let green_is_default = is_default_curve(owner, CURVE_GREEN);
    let blue_is_default = is_default_curve(owner, CURVE_BLUE);
    let rgb_curves_are_active = !red_is_default || !green_is_default || !blue_is_default;

    if (rgb_curves_are_active) {
        let color_graded = vec3<f32>(apply_curve(color.r, owner, CURVE_RED), apply_curve(color.g, owner, CURVE_GREEN), apply_curve(color.b, owner, CURVE_BLUE));
        let luma_initial = get_luma(color);
        let luma_target = apply_curve(luma_initial, owner, CURVE_LUMA);
        let luma_graded = get_luma(color_graded);
        var final_color: vec3<f32>;
        if (luma_graded > 0.001) { final_color = color_graded * (luma_target / luma_graded); } else { final_color = vec3<f32>(luma_target); }
        let max_comp = max(final_color.r, max(final_color.g, final_color.b));
        if (max_comp > 1.0) { final_color = final_color / max_comp; }
        return final_color;
    } else {
        return vec3<f32>(apply_curve(color.r, owner, CURVE_LUMA), apply_curve(color.g, owner, CURVE_LUMA), apply_curve(color.b, owner, CURVE_LUMA));
    }
}

fn get_mask_influence(mask_index: u32, coords: vec2<u32>) -> f32 {
    return textureLoad(mask_textures, vec2<i32>(coords), i32(mask_index), 0).r;
}

// A 3D table (the finishing LUT or the custom profile) at `uv` (0–1), tetrahedrally interpolated.
fn sample_tetrahedral(table: texture_3d<f32>, uv: vec3<f32>) -> vec3<f32> {
    let dims = vec3<f32>(textureDimensions(table));
    let size = dims - vec3<f32>(1.0);
    let scaled = clamp(uv, vec3<f32>(0.0), vec3<f32>(1.0)) * size;
    let i_base = floor(scaled);
    let f = scaled - i_base;
    let coord0 = vec3<i32>(i_base);
    let coord1 = min(coord0 + vec3<i32>(1), vec3<i32>(dims) - vec3<i32>(1));
    let c000 = textureLoad(table, coord0, 0).rgb;
    let c111 = textureLoad(table, coord1, 0).rgb;

    var res = vec3<f32>(0.0);

    if (f.r > f.g) {
        if (f.g > f.b) {
            let c100 = textureLoad(table, vec3<i32>(coord1.x, coord0.y, coord0.z), 0).rgb;
            let c110 = textureLoad(table, vec3<i32>(coord1.x, coord1.y, coord0.z), 0).rgb;

            res = c000 * (1.0 - f.r) +
                  c100 * (f.r - f.g) +
                  c110 * (f.g - f.b) +
                  c111 * (f.b);
        } else if (f.r > f.b) {
            let c100 = textureLoad(table, vec3<i32>(coord1.x, coord0.y, coord0.z), 0).rgb;
            let c101 = textureLoad(table, vec3<i32>(coord1.x, coord0.y, coord1.z), 0).rgb;

            res = c000 * (1.0 - f.r) +
                  c100 * (f.r - f.b) +
                  c101 * (f.b - f.g) +
                  c111 * (f.g);
        } else {
            let c001 = textureLoad(table, vec3<i32>(coord0.x, coord0.y, coord1.z), 0).rgb;
            let c101 = textureLoad(table, vec3<i32>(coord1.x, coord0.y, coord1.z), 0).rgb;

            res = c000 * (1.0 - f.b) +
                  c001 * (f.b - f.r) +
                  c101 * (f.r - f.g) +
                  c111 * (f.g);
        }
    } else {
        if (f.b > f.g) {
            let c001 = textureLoad(table, vec3<i32>(coord0.x, coord0.y, coord1.z), 0).rgb;
            let c011 = textureLoad(table, vec3<i32>(coord0.x, coord1.y, coord1.z), 0).rgb;

            res = c000 * (1.0 - f.b) +
                  c001 * (f.b - f.g) +
                  c011 * (f.g - f.r) +
                  c111 * (f.r);
        } else if (f.b > f.r) {
            let c010 = textureLoad(table, vec3<i32>(coord0.x, coord1.y, coord0.z), 0).rgb;
            let c011 = textureLoad(table, vec3<i32>(coord0.x, coord1.y, coord1.z), 0).rgb;

            res = c000 * (1.0 - f.g) +
                  c010 * (f.g - f.b) +
                  c011 * (f.b - f.r) +
                  c111 * (f.r);
        } else {
            let c010 = textureLoad(table, vec3<i32>(coord0.x, coord1.y, coord0.z), 0).rgb;
            let c110 = textureLoad(table, vec3<i32>(coord1.x, coord1.y, coord0.z), 0).rgb;

            res = c000 * (1.0 - f.g) +
                  c010 * (f.g - f.r) +
                  c110 * (f.r - f.b) +
                  c111 * (f.b);
        }
    }

    return res;
}

// Color Calibration of the photo, then of each mask by its influence.
fn apply_calibrations(color: vec3<f32>, coord: vec2<u32>) -> vec3<f32> {
    var calibrated = apply_color_calibration(color, adjustments.global.color_calibration);
    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, coord);
        if (influence > 0.001) {
            let masked = apply_color_calibration(calibrated, adjustments.mask_adjustments[i].color_calibration);
            calibrated = mix(calibrated, masked, influence);
        }
    }
    return calibrated;
}

fn apply_glow_bloom(
    color: vec3<f32>,
    blurred_color_input_space: vec3<f32>,
    amount: f32,
    is_raw: u32,
    exp: f32, bright: f32, con: f32, wh: f32,
    glow_hue: f32, glow_saturation: f32
) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }

    var blurred_linear: vec3<f32>;
    if (is_raw == 1u) {
        blurred_linear = blurred_color_input_space;
    } else {
        blurred_linear = srgb_to_linear(blurred_color_input_space);
    }

    blurred_linear = apply_linear_exposure(blurred_linear, exp);
    blurred_linear = apply_filmic_exposure(blurred_linear, bright);
    blurred_linear = apply_light_whites(blurred_linear, wh);

    let linear_luma = get_luma(max(blurred_linear, vec3<f32>(0.0)));

    var perceptual_luma: f32;
    if (linear_luma <= 1.0) {
        perceptual_luma = pow(max(linear_luma, 0.0), 1.0 / 2.2);
    } else {
        perceptual_luma = 1.0 + pow(linear_luma - 1.0, 1.0 / 2.2);
    }

    let luma_cutoff = mix(0.75, 0.08, clamp(amount, 0.0, 1.0));

    let cutoff_fade = smoothstep(
        luma_cutoff,
        luma_cutoff + 0.15,
        perceptual_luma
    );

    let excess = max(perceptual_luma - luma_cutoff, 0.0);

    let falloff_range = 5.5;
    let normalized = excess / falloff_range;

    let bloom_intensity =
        pow(smoothstep(0.0, 1.0, normalized), 0.45);

    var bloom_color: vec3<f32>;
    if (linear_luma > 0.01) {
        let color_ratio = blurred_linear / linear_luma;
        let warm_tint = vec3<f32>(1.03, 1.0, 0.97);
        bloom_color = color_ratio * warm_tint;
    } else {
        bloom_color = vec3<f32>(1.0, 0.99, 0.98);
    }
    // Colour: move the glow toward the chosen hue at the same brightness.
    if (glow_saturation > 0.0) {
        let target_rgb = hsv_to_rgb(vec3<f32>(glow_hue % 360.0, 1.0, 1.0));
        let target_color = target_rgb / max(get_luma(target_rgb), 0.0001) * get_luma(max(bloom_color, vec3<f32>(0.0)));
        bloom_color = mix(bloom_color, target_color, clamp(glow_saturation, 0.0, 1.0));
    }

    let luma_factor = pow(linear_luma, 0.6);

    let black_gate_width = 0.5;
    let black_gate_raw = smoothstep(0.0, black_gate_width, linear_luma);
    let black_gate = pow(black_gate_raw, 0.5);

    bloom_color *= bloom_intensity * luma_factor * cutoff_fade * black_gate;

    let current_luma = get_luma(max(color, vec3<f32>(0.0)));
    let protection = 1.0 - smoothstep(1.0, 2.2, current_luma);

    return color + bloom_color * amount * 3.8 * protection;
}

fn apply_halation(
    color: vec3<f32>,
    blurred_color_input_space: vec3<f32>,
    amount: f32,
    is_raw: u32,
    exp: f32, bright: f32, con: f32, wh: f32,
    hue_shift: f32
) -> vec3<f32> {
    if (amount <= 0.0) { return color; }

    var blurred_linear: vec3<f32>;
    if (is_raw == 1u) {
        blurred_linear = blurred_color_input_space;
    } else {
        blurred_linear = srgb_to_linear(blurred_color_input_space);
    }

    blurred_linear = apply_linear_exposure(blurred_linear, exp);
    blurred_linear = apply_filmic_exposure(blurred_linear, bright);
    blurred_linear = apply_light_whites(blurred_linear, wh);

    let linear_luma = get_luma(max(blurred_linear, vec3<f32>(0.0)));

    var perceptual_luma: f32;
    if (linear_luma <= 1.0) {
        perceptual_luma = pow(max(linear_luma, 0.0), 1.0 / 2.2);
    } else {
        perceptual_luma = 1.0 + pow(linear_luma - 1.0, 1.0 / 2.2);
    }

    let luma_cutoff = mix(0.85, 0.1, clamp(amount, 0.0, 1.0));

    if (perceptual_luma <= luma_cutoff) { return color; }

    let excess = perceptual_luma - luma_cutoff;
    let range = max(1.5 - luma_cutoff, 0.1);
    let halation_mask = smoothstep(0.0, range * 0.6, excess);

    let halation_core = rotate_hue(vec3<f32>(1.0, 0.15, 0.03), hue_shift);
    let halation_fringe = rotate_hue(vec3<f32>(1.0, 0.32, 0.10), hue_shift);

    let intensity_blend = smoothstep(0.0, 0.7, halation_mask);
    let halation_tint = mix(halation_fringe, halation_core, intensity_blend);

    let glow_intensity = halation_mask * linear_luma;
    let halation_glow = halation_tint * glow_intensity;

    let color_luma = get_luma(max(color, vec3<f32>(0.0)));
    let desat_strength = halation_mask * 0.12;
    let affected_color = mix(color, vec3<f32>(color_luma), desat_strength);

    let contrast_reduced = mix(vec3<f32>(0.5), affected_color, 1.0 - halation_mask * 0.06);

    return contrast_reduced + halation_glow * amount * 2.5;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let out_dims = vec2<u32>(textureDimensions(output_texture));
    if (id.x >= out_dims.x || id.y >= out_dims.y) { return; }

    const REFERENCE_DIMENSION: f32 = 1080.0;
    let full_dims = vec2<f32>(textureDimensions(input_texture));
    let current_ref_dim = min(full_dims.x, full_dims.y);
    let scale = max(0.1, current_ref_dim / REFERENCE_DIMENSION);

    let absolute_coord = id.xy + vec2<u32>(adjustments.tile_offset_x, adjustments.tile_offset_y);
    let absolute_coord_i = vec2<i32>(absolute_coord);

    let ca_rc = adjustments.global.chromatic_aberration_red_cyan;
    let ca_by = adjustments.global.chromatic_aberration_blue_yellow;
    var color_from_texture = textureLoad(input_texture, absolute_coord, 0).rgb;
    if (ca_rc != 0.0 || ca_by != 0.0) {
        color_from_texture = apply_ca_correction(absolute_coord, ca_rc, ca_by);
    }
    let original_alpha = textureLoad(input_texture, absolute_coord, 0).a;

    var initial_linear_rgb: vec3<f32>;
    let is_raw = adjustments.global.is_raw_image;
    if (is_raw == 0u) {
        initial_linear_rgb = srgb_to_linear(color_from_texture);
    } else {
        initial_linear_rgb = color_from_texture;
    }
    let blend_backdrop_rgb = select(
        linear_to_srgb_extended(initial_linear_rgb),
        clamp(color_from_texture, vec3<f32>(0.0), vec3<f32>(1.0)),
        is_raw == 0u
    );
    let zone_smoothing_factor = zone_tint_smoothing_factor(
        absolute_coord,
        is_raw,
        adjustments.global.zone_tint.smoothing.x
    );
    // LUT Studio's preview runs the steps after the LUT itself; these probes give it what those
    // steps read that does not depend on the LUT.
    if (SAMPLE_PROBE == SAMPLE_PROBE_BLEND_BACKDROP) {
        // `blend_colors` clamps its backdrop, so the stored 0–1 value is exactly what it reads.
        let backdrop = select(
            blend_backdrop_rgb,
            monochrome_blend_backdrop(blend_backdrop_rgb, absolute_coord, is_raw, zone_smoothing_factor),
            adjustments.global.monochrome == 1u
        );
        store_output(id.xy, vec4<f32>(clamp(backdrop, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
        return;
    }
    if (SAMPLE_PROBE == SAMPLE_PROBE_ZONE_SMOOTHING) {
        // The photo's and the profile's factors, each as f / (1 + f) so any factor fits in 0–1.
        let profile_factor = zone_tint_smoothing_factor(
            absolute_coord,
            is_raw,
            adjustments.global.profile_zone_tint.smoothing.x
        );
        let factors = vec2<f32>(zone_smoothing_factor, profile_factor);
        store_output(id.xy, vec4<f32>(factors / (1.0 + factors), 0.0, 1.0));
        return;
    }

    var t_exposure = adjustments.global.exposure;
    var t_brightness = adjustments.global.brightness;
    var t_contrast = adjustments.global.contrast;
    var t_highlights = adjustments.global.highlights;
    var t_shadows = adjustments.global.shadows;
    var t_whites = adjustments.global.whites;
    var t_blacks = adjustments.global.blacks;
    var t_saturation = adjustments.global.saturation;
    var t_temperature = adjustments.global.temperature;
    var t_tint = adjustments.global.tint;
    var t_vibrance = adjustments.global.vibrance;
    var t_luma_nr = adjustments.global.luma_noise_reduction;
    var t_color_nr = adjustments.global.color_noise_reduction;
    var t_clarity = adjustments.global.clarity;
    var t_dehaze = adjustments.global.dehaze;
    var t_structure = adjustments.global.structure;
    var t_glow = adjustments.global.glow_amount;
    var t_halation = adjustments.global.halation_amount;
    // Glow and halation colours, weighted by each contribution's amount. They are used only
    // when a mask brings a colour of its own, so the photo's colour alone renders unchanged.
    var glow_tint = hue_vector(adjustments.global.glow_hue, adjustments.global.glow_saturation) * max(t_glow, 0.0);
    var halation_tint = hue_vector(adjustments.global.halation_hue_shift, 1.0) * max(t_halation, 0.0);
    var glow_colour_mixed = false;
    var halation_colour_mixed = false;
    var t_flare = adjustments.global.flare_amount;
    var t_sharpness = adjustments.global.sharpness;
    var t_hue = adjustments.global.hue;

    var h0_h = adjustments.global.hsl[0].hue; var h0_s = adjustments.global.hsl[0].saturation; var h0_l = adjustments.global.hsl[0].luminance;
    var h1_h = adjustments.global.hsl[1].hue; var h1_s = adjustments.global.hsl[1].saturation; var h1_l = adjustments.global.hsl[1].luminance;
    var h2_h = adjustments.global.hsl[2].hue; var h2_s = adjustments.global.hsl[2].saturation; var h2_l = adjustments.global.hsl[2].luminance;
    var h3_h = adjustments.global.hsl[3].hue; var h3_s = adjustments.global.hsl[3].saturation; var h3_l = adjustments.global.hsl[3].luminance;
    var h4_h = adjustments.global.hsl[4].hue; var h4_s = adjustments.global.hsl[4].saturation; var h4_l = adjustments.global.hsl[4].luminance;
    var h5_h = adjustments.global.hsl[5].hue; var h5_s = adjustments.global.hsl[5].saturation; var h5_l = adjustments.global.hsl[5].luminance;
    var h6_h = adjustments.global.hsl[6].hue; var h6_s = adjustments.global.hsl[6].saturation; var h6_l = adjustments.global.hsl[6].luminance;
    var h7_h = adjustments.global.hsl[7].hue; var h7_s = adjustments.global.hsl[7].saturation; var h7_l = adjustments.global.hsl[7].luminance;

    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        if (influence > 0.001) {
            let m = &adjustments.mask_adjustments[i];

            t_exposure += m.exposure * influence;
            t_brightness += m.brightness * influence;
            t_contrast += m.contrast * influence;
            t_highlights += m.highlights * influence;
            t_shadows += m.shadows * influence;
            t_whites += m.whites * influence;
            t_blacks += m.blacks * influence;

            t_saturation += m.saturation * influence;
            t_temperature += m.temperature * influence;
            t_tint += m.tint * influence;
            t_vibrance += m.vibrance * influence;

            t_luma_nr += m.luma_noise_reduction * influence;
            t_color_nr += m.color_noise_reduction * influence;
            t_clarity += m.clarity * influence;
            t_dehaze += m.dehaze * influence;
            t_structure += m.structure * influence;

            let glow_weight = m.glow_amount * influence;
            t_glow += glow_weight;
            if (glow_weight > 0.0) {
                glow_tint += hue_vector(m.glow_hue, m.glow_saturation) * glow_weight;
                glow_colour_mixed = glow_colour_mixed
                    || m.glow_hue != adjustments.global.glow_hue
                    || m.glow_saturation != adjustments.global.glow_saturation;
            }
            let halation_weight = m.halation_amount * influence;
            t_halation += halation_weight;
            if (halation_weight > 0.0) {
                halation_tint += hue_vector(m.halation_hue_shift, 1.0) * halation_weight;
                halation_colour_mixed = halation_colour_mixed
                    || m.halation_hue_shift != adjustments.global.halation_hue_shift;
            }
            t_flare += m.flare_amount * influence;
            t_hue += m.hue * influence;

            h0_h += m.hsl[0].hue * influence; h0_s += m.hsl[0].saturation * influence; h0_l += m.hsl[0].luminance * influence;
            h1_h += m.hsl[1].hue * influence; h1_s += m.hsl[1].saturation * influence; h1_l += m.hsl[1].luminance * influence;
            h2_h += m.hsl[2].hue * influence; h2_s += m.hsl[2].saturation * influence; h2_l += m.hsl[2].luminance * influence;
            h3_h += m.hsl[3].hue * influence; h3_s += m.hsl[3].saturation * influence; h3_l += m.hsl[3].luminance * influence;
            h4_h += m.hsl[4].hue * influence; h4_s += m.hsl[4].saturation * influence; h4_l += m.hsl[4].luminance * influence;
            h5_h += m.hsl[5].hue * influence; h5_s += m.hsl[5].saturation * influence; h5_l += m.hsl[5].luminance * influence;
            h6_h += m.hsl[6].hue * influence; h6_s += m.hsl[6].saturation * influence; h6_l += m.hsl[6].luminance * influence;
            h7_h += m.hsl[7].hue * influence; h7_s += m.hsl[7].saturation * influence; h7_l += m.hsl[7].luminance * influence;
        }
    }

    let final_hsl = array<HslColor, 8>(
        HslColor(h0_h, h0_s, h0_l, 0.0), HslColor(h1_h, h1_s, h1_l, 0.0),
        HslColor(h2_h, h2_s, h2_l, 0.0), HslColor(h3_h, h3_s, h3_l, 0.0),
        HslColor(h4_h, h4_s, h4_l, 0.0), HslColor(h5_h, h5_s, h5_l, 0.0),
        HslColor(h6_h, h6_s, h6_l, 0.0), HslColor(h7_h, h7_s, h7_l, 0.0)
    );

    initial_linear_rgb = apply_noise_reduction(
        initial_linear_rgb, absolute_coord_i,
        t_luma_nr, t_color_nr, scale, is_raw
    );

    let sharpness_blurred = textureLoad(sharpness_blur_texture, absolute_coord, 0).rgb;
    let clarity_blurred = textureLoad(clarity_blur_texture, absolute_coord, 0).rgb;
    let structure_blurred = textureLoad(structure_blur_texture, absolute_coord, 0).rgb;

    // Gaussian Blur mixes toward the structure blur: first the whole photo's, then each mask's.
    let structure_blurred_linear = select(
        structure_blurred,
        srgb_to_linear(structure_blurred),
        is_raw == 0u
    );
    let global_blur_amount = adjustments.global.gaussian_blur_amount;
    if (global_blur_amount > 0.001) {
        initial_linear_rgb = mix(initial_linear_rgb, structure_blurred_linear, clamp(global_blur_amount, 0.0, 1.0));
    }
    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        let blur_amount = adjustments.mask_adjustments[i].gaussian_blur_amount * influence;
        if (blur_amount > 0.001) {
            initial_linear_rgb = mix(initial_linear_rgb, structure_blurred_linear, clamp(blur_amount, 0.0, 1.0));
        }
    }

    // Sharpening: the photo's, then each mask's with its own Threshold (fork; upstream adds
    // the masks' amounts to the photo's under the photo's Threshold).
    var locally_contrasted_rgb = apply_sharpen(
        initial_linear_rgb, sharpness_blurred,
        absolute_coord_i, absolute_coord, t_sharpness,
        adjustments.global.sharpness_threshold, t_luma_nr, is_raw
    );

    var sharpness_total = t_sharpness;
    var sharpness_delta = vec3<f32>(0.0);
    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        if (influence > 0.001) {
            let m = &adjustments.mask_adjustments[i];
            sharpness_total += m.sharpness * influence;
            if (abs(m.sharpness) > 0.001) {
                let local_sharp_result = apply_sharpen(
                    initial_linear_rgb, sharpness_blurred,
                    absolute_coord_i, absolute_coord, m.sharpness,
                    m.sharpness_threshold, t_luma_nr, is_raw
                );
                sharpness_delta += (local_sharp_result - initial_linear_rgb) * influence;
            }
        }
    }
    locally_contrasted_rgb += sharpness_delta;
    var sharpening_preview = 0.0;
    if (adjustments.global.slider_preview == SLIDER_PREVIEW_SHARPENING_MAP) {
        sharpening_preview = sharpening_map(initial_linear_rgb, sharpness_blurred, absolute_coord, t_luma_nr, is_raw);
    }

    // Negative Sharpening also softens the detail the sliders below keep or boost, measured
    // before the softening so edges do not turn wormy (upstream `93d60247`).
    let detail_keep = 1.0 - clamp(-sharpness_total * 0.5, 0.0, 1.0);
    let detail_rgb = select(locally_contrasted_rgb, initial_linear_rgb, detail_keep < 1.0);

    // Clarity, Structure and Centré's clarity boost (or, negative, soften) the tone base's
    // fine and broad detail; the tone sliders below keep that detail while they move the base.
    let centre_pos = vec2<f32>(adjustments.global.centre_x, adjustments.global.centre_y);
    let clarity_total = t_clarity + centre_clarity_strength(adjustments.global.centre, centre_pos, absolute_coord_i);
    let gf_luma = max(get_luma(max(detail_rgb, vec3<f32>(0.0))), GF_LUMA_FLOOR);
    let gf_i = log2(gf_luma);
    let has_local_contrast = clarity_total != 0.0 || t_structure != 0.0;
    // Without a slider that reads it the pixel is its own base (no detail).
    var sampled_base = ToneBase(vec4<f32>(gf_i, 0.0, 0.0, 0.0), 0.0, 0.0);
    if (has_local_contrast || t_highlights != 0.0 || t_shadows != 0.0 || t_whites != 0.0 || t_blacks != 0.0) {
        sampled_base = sample_tone_base(absolute_coord, gf_i);
    }
    let tone_base = sampled_base.base;
    let detail_fine = (gf_i - tone_base.x) * detail_keep;
    let textured = smoothstep(LC_TEXTURE_LO, LC_TEXTURE_HI, tone_base.z);
    let detail_broad = tone_base.y * max(detail_core(tone_base.y, LC_BROAD_CORE), textured);
    var lc_log_gain = 0.0;
    if (has_local_contrast) {
        let boost_fine = shape_detail(detail_fine, LC_FINE_SIGMA) * max(detail_core(detail_fine, LC_FINE_CORE), textured)
                       * (1.0 - smoothstep(LC_EDGE_LO, LC_EDGE_HI, tone_base.w));
        let boost_broad = shape_detail(detail_broad, LC_BROAD_SIGMA);

        var lc_gate = smoothstep(GF_NOISE_LO, GF_NOISE_HI, gf_luma);
        if (is_raw == 0u) {
            lc_gate *= 1.0 - smoothstep(0.9, 1.0, gf_luma);
        }

        let structure_smooth = clamp(-t_structure, 0.0, 1.0);
        let clarity_overlap = select(1.0, 1.0 - structure_smooth, clarity_total < 0.0);
        let clarity_term = select(
            detail_fine * LC_CLARITY_SOFTEN * clarity_overlap,
            (LC_CLARITY_GAIN * boost_fine + LC_CLARITY_BROAD * boost_broad) * lc_gate,
            clarity_total > 0.0
        ) * clarity_total;
        let structure_term = select(
            (detail_fine + detail_broad) * LC_STRUCTURE_SOFTEN,
            (LC_STRUCTURE_FINE * boost_fine + LC_STRUCTURE_BROAD * boost_broad) * lc_gate,
            t_structure > 0.0
        ) * t_structure;

        lc_log_gain = limit_local_gain(clarity_term + structure_term);
        locally_contrasted_rgb *= exp2(lc_log_gain);
    }

    if (t_dehaze != 0.0) {
        let gf = sample_gf_tex(gf_coeffs_texture, absolute_coord).xy;
        let local_luma = exp2(gf.x * gf_i + gf.y);
        locally_contrasted_rgb = apply_dehaze(locally_contrasted_rgb, absolute_coord, local_luma, t_dehaze);
    }

    var processed_rgb = apply_linear_exposure(locally_contrasted_rgb, t_exposure);

    if (t_glow > 0.0) {
        var glow_hue = adjustments.global.glow_hue;
        var glow_saturation = adjustments.global.glow_saturation;
        if (glow_colour_mixed) {
            glow_hue = vector_hue(glow_tint);
            glow_saturation = length(glow_tint) / t_glow;
        }
        processed_rgb = apply_glow_bloom(
            processed_rgb, structure_blurred, t_glow, is_raw,
            t_exposure, t_brightness, t_contrast, t_whites,
            glow_hue, glow_saturation
        );
    }
    if (t_halation > 0.0) {
        let halation_hue_shift = select(
            adjustments.global.halation_hue_shift, vector_hue(halation_tint), halation_colour_mixed
        );
        processed_rgb = apply_halation(
            processed_rgb, clarity_blurred, t_halation, is_raw,
            t_exposure, t_brightness, t_contrast, t_whites,
            halation_hue_shift
        );
    }
    if (t_flare > 0.0) {
        let uv = vec2<f32>(absolute_coord) / full_dims;
        var flare_color = textureSampleLevel(flare_texture, linear_sampler, uv, 0.0).rgb;
        flare_color *= 1.4;
        flare_color = flare_color * flare_color;
        let linear_luma = get_luma(max(processed_rgb, vec3<f32>(0.0)));
        var perceptual_luma: f32;
        if (linear_luma <= 1.0) {
            perceptual_luma = pow(max(linear_luma, 0.0), 1.0 / 2.2);
        } else {
            perceptual_luma = 1.0 + pow(linear_luma - 1.0, 1.0 / 2.2);
        }
        let protection = 1.0 - smoothstep(0.7, 1.8, perceptual_luma);
        processed_rgb += flare_color * t_flare * protection;
    }

    var composite_rgb_linear = apply_centre_tonal_and_color(processed_rgb, adjustments.global.centre, centre_pos, absolute_coord_i);
    if (SAMPLE_PROBE == SAMPLE_PROBE_WHITE_BALANCE) {
        store_output(id.xy, white_balance_probe(composite_rgb_linear));
        return;
    }
    if (adjustments.global.white_balance_on == 1u) {
        composite_rgb_linear = adjustments.global.white_balance_matrix * composite_rgb_linear;
    }
    composite_rgb_linear = apply_white_balance(composite_rgb_linear, t_temperature, t_tint);
    composite_rgb_linear = apply_filmic_exposure(composite_rgb_linear, t_brightness);
    // A custom profile is the base of the look, as in Adobe Camera Raw: Color Calibration adjusts
    // the colour under it, and every adjustment from here on works on its result.
    let has_profile = adjustments.global.has_profile == 1u;
    if (has_profile) {
        composite_rgb_linear = apply_calibrations(composite_rgb_linear, absolute_coord);
        composite_rgb_linear = apply_profile(composite_rgb_linear);
    }
    // Tone stats (`tb_peak`): the photo's white level and key, both before Exposure. The tone
    // sliders work on the light as the tone mapper shows it (`tone_reference_ev`).
    let tone_stats = textureLoad(airlight_texture, vec2<i32>(2, 0), 0);
    let tone_reference = tone_reference_ev();
    let tone_scale = exp2(tone_reference);
    let white_level = tone_stats.x + t_exposure + tone_reference;
    let tone_broad = sampled_base.tone_detail * max(detail_core(sampled_base.tone_detail, LC_BROAD_CORE), textured);
    let toned = apply_tonal_adjustments(composite_rgb_linear * tone_scale, detail_fine + lc_log_gain, detail_broad, tone_broad, sampled_base.clipped, t_highlights, t_shadows, white_level);
    var contrast_key = 0.0;
    if (t_contrast != 0.0) {
        let exposed = adjustments.global.exposure + tone_reference;
        contrast_key = toned_key(tone_stats.w + exposed, tone_stats.x + exposed);
    }
    composite_rgb_linear = apply_contrast(toned.rgb, t_contrast, contrast_key);
    composite_rgb_linear = apply_tone_ends(composite_rgb_linear, toned.w, detail_fine + lc_log_gain, tone_broad, t_highlights, t_whites, t_blacks) / tone_scale;
    if (!has_profile) {
        composite_rgb_linear = apply_calibrations(composite_rgb_linear, absolute_coord);
    }
    if (SAMPLE_PROBE == SAMPLE_PROBE_HSL) {
        store_output(id.xy, hsl_probe(composite_rgb_linear));
        return;
    }
    composite_rgb_linear = apply_hsl_panel(composite_rgb_linear, final_hsl, absolute_coord_i);
    let point_coords = point_color_coords(composite_rgb_linear);
    if (SAMPLE_PROBE == SAMPLE_PROBE_POINT_COLOR) {
        store_output(id.xy, vec4<f32>(point_coords.x / 360.0, point_coords.y, point_coords.z, 1.0));
        return;
    }
    composite_rgb_linear = apply_point_colors(composite_rgb_linear, point_coords);
    // Visualize Range: the shown Point Color's range keeps its colour, the rest turns grey.
    var point_color_visualized = 1.0;
    if (adjustments.global.point_color_visualize > 0u) {
        point_color_visualized = point_color_weight(
            adjustments.global.point_colors[adjustments.global.point_color_visualize - 1u], point_coords);
    }
    composite_rgb_linear = apply_hue_shift(composite_rgb_linear, t_hue);
    composite_rgb_linear = apply_creative_color(composite_rgb_linear, t_saturation, t_vibrance);

    composite_rgb_linear = apply_color_grading(
        composite_rgb_linear,
        adjustments.global.color_grading_shadows,
        adjustments.global.color_grading_midtones,
        adjustments.global.color_grading_highlights,
        adjustments.global.color_grading_global,
        adjustments.global.color_grading_blending,
        adjustments.global.color_grading_balance
    );

    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        if (influence > 0.001) {
            let m = &adjustments.mask_adjustments[i];
            let mask_graded = apply_color_grading(
                composite_rgb_linear,
                m.color_grading_shadows, m.color_grading_midtones, m.color_grading_highlights, m.color_grading_global, m.color_grading_blending, m.color_grading_balance
            );
            composite_rgb_linear = mix(composite_rgb_linear, mask_graded, influence);
        }
    }

    composite_rgb_linear = apply_vignette_effect(
        composite_rgb_linear,
        adjustments.global.vignette_amount,
        adjustments.global.vignette_midpoint,
        adjustments.global.vignette_roundness,
        adjustments.global.vignette_feather,
        vec2<f32>(adjustments.global.vignette_center_x, adjustments.global.vignette_center_y),
        absolute_coord
    );
    // Masks offer no vignette any more; an older mask's vignette stays centred on the frame.
    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        if (influence > 0.001) {
            let m = &adjustments.mask_adjustments[i];
            let vignetted = apply_vignette_effect(
                composite_rgb_linear,
                m.vignette_amount,
                m.vignette_midpoint,
                m.vignette_roundness,
                m.vignette_feather,
                vec2<f32>(0.5, 0.5),
                absolute_coord
            );
            composite_rgb_linear = mix(composite_rgb_linear, vignetted, influence);
        }
    }

    var base_srgb: vec3<f32>;
    if (adjustments.global.tonemapper_mode == TONE_MAPPER_MODE_AGX) {
        base_srgb = agx_full_transform(composite_rgb_linear);
    } else if (adjustments.global.tonemapper_mode == TONE_MAPPER_MODE_NATURAL) {
        // Non-RAW images already carry a display tone curve, so Natural
        // renders them like Basic.
        if (is_raw == 1u) {
            let compensated = composite_rgb_linear * exp2(adjustments.global.natural_exposure_ev);
            base_srgb = linear_to_srgb(natural_tonemap(compensated));
        } else {
            base_srgb = linear_to_srgb(composite_rgb_linear);
        }
    } else if (is_raw == 1u) {
        var srgb_emulated = linear_to_srgb(composite_rgb_linear);
        const BRIGHTNESS_GAMMA: f32 = 1.1;
        srgb_emulated = pow(srgb_emulated, vec3<f32>(1.0 / BRIGHTNESS_GAMMA));
        const CONTRAST_MIX: f32 = 0.75;
        let contrast_curve = srgb_emulated * srgb_emulated * (3.0 - 2.0 * srgb_emulated);
        base_srgb = mix(srgb_emulated, contrast_curve, CONTRAST_MIX);
    } else {
        base_srgb = linear_to_srgb(composite_rgb_linear);
    }

    // The profile's own tone curve comes before the photo's, blended by the same Amount.
    if (has_profile && !is_profile_curve_identity()) {
        let profile_curved = apply_all_curves(base_srgb, CURVE_OWNER_PROFILE);
        base_srgb = max(base_srgb + adjustments.global.profile_amount * (profile_curved - base_srgb), vec3<f32>(0.0));
    }

    if (SAMPLE_PROBE == SAMPLE_PROBE_CURVE) {
        store_output(id.xy, curve_probe(base_srgb));
        return;
    }
    var final_rgb = apply_all_curves(base_srgb, CURVE_OWNER_PHOTO);
    if (SAMPLE_PROBE == SAMPLE_PROBE_MASK_CURVE) {
        store_output(id.xy, curve_probe(final_rgb));
        return;
    }

    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        if (influence > 0.001) {
            let mask_curved_srgb = apply_all_curves(final_rgb, i);
            final_rgb = mix(final_rgb, mask_curved_srgb, influence);
        }
    }

    if (SAMPLE_PROBE == SAMPLE_PROBE_LUT_INPUT) {
        store_output(id.xy, vec4<f32>(final_rgb, 1.0));
        return;
    }
    if (adjustments.global.has_lut == 1u) {
        let lut_color = sample_tetrahedral(lut_texture, final_rgb);
        final_rgb = mix(final_rgb, lut_color, adjustments.global.lut_intensity);
    }

    if (adjustments.global.monochrome == 1u) {
        final_rgb = monochrome_srgb(final_rgb);
    }
    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        if (influence > 0.001 && adjustments.mask_adjustments[i].monochrome == 1u) {
            final_rgb = mix(final_rgb, monochrome_srgb(final_rgb), influence);
        }
    }
    // After every tonal step and the Black & White conversion, before grain, so the zones
    // follow the tones on screen and grain stays neutral.
    if (SAMPLE_PROBE == SAMPLE_PROBE_ZONE_TINT) {
        // Red: the pixel's L (the pickers); green: the smoothed L the colour is weighed by
        // (the mask preview).
        let l = zone_tint_oklab(final_rgb).x;
        let weight_l = zone_tint_weight_lightness(l, zone_smoothing_factor);
        store_output(id.xy, vec4<f32>(l, weight_l, 0.0, 1.0));
        return;
    }
    final_rgb = apply_zone_tints(final_rgb, absolute_coord, is_raw, zone_smoothing_factor);

    final_rgb += grain_delta(
        final_rgb,
        absolute_coord_i,
        adjustments.global.grain_amount,
        adjustments.global.grain_size,
        adjustments.global.grain_roughness,
        scale
    );
    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, absolute_coord);
        if (influence > 0.001) {
            let m = &adjustments.mask_adjustments[i];
            final_rgb += grain_delta(
                final_rgb,
                absolute_coord_i,
                m.grain_amount,
                m.grain_size,
                m.grain_roughness,
                scale
            ) * influence;
        }
    }

    // Normal retains the established local-adjustment rendering. Other modes
    // composite that adjusted result against the input in mask-list order.
    // A Black & White image blends against a monochrome input so the
    // backdrop cannot reintroduce color; it carries the Zone Tint so the blend keeps it.
    var backdrop_rgb = blend_backdrop_rgb;
    var backdrop_ready = adjustments.global.monochrome == 0u;
    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let mode = adjustments.mask_adjustments[i].blend_mode;
        if (mode != 0u) {
            let influence = get_mask_influence(i, absolute_coord);
            if (influence > 0.001) {
                if (!backdrop_ready) {
                    backdrop_rgb = monochrome_blend_backdrop(
                        backdrop_rgb,
                        absolute_coord,
                        is_raw,
                        zone_smoothing_factor
                    );
                    backdrop_ready = true;
                }
                let blended = blend_colors(backdrop_rgb, final_rgb, mode);
                final_rgb = mix(final_rgb, blended, influence);
            }
        }
    }

    if (adjustments.global.point_color_visualize > 0u) {
        final_rgb = mix(vec3<f32>(get_luma(final_rgb)), final_rgb, point_color_visualized);
    }

    if (HIGH_PRECISION_OUTPUT == 0u) {
        let dither_amount = 1.0 / 255.0;
        final_rgb += dither(id.xy) * dither_amount;
    }

    // After the dither (fork): the clipping warning and slider previews test the pixel as it is
    // stored, so they mark exactly the levels the histogram counts as clipped.
    if (adjustments.global.slider_preview != 0u) {
        final_rgb = slider_preview_rgb(adjustments.global.slider_preview, final_rgb, sharpening_preview);
    } else if (adjustments.global.show_clipping == 1u) {
        let HIGHLIGHT_WARNING_COLOR = vec3<f32>(1.0, 0.0, 0.0);
        let SHADOW_WARNING_COLOR = vec3<f32>(0.0, 0.0, 1.0);
        if (any(final_rgb >= vec3<f32>(HIGHLIGHT_CLIP_THRESHOLD))) {
            final_rgb = HIGHLIGHT_WARNING_COLOR;
        } else if (any(final_rgb < vec3<f32>(SHADOW_CLIP_THRESHOLD))) {
            final_rgb = SHADOW_WARNING_COLOR;
        }
    }

    store_output(id.xy, vec4<f32>(clamp(final_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), original_alpha));
}
