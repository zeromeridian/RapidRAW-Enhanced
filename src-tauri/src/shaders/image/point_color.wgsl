// Point Color, part of the image shader (`gpu_processing::image_shader_source`).

// One Point Color (`image_processing::PointColorSettings`). Ranges are min, max, min fade
// and max fade relative to the target, hue in degrees.
struct PointColor {
    hue: f32,
    saturation: f32,
    luminance: f32,
    hue_shift: f32,
    saturation_shift: f32,
    luminance_shift: f32,
    _pad1: f32,
    _pad2: f32,
    hue_range: vec4<f32>,
    saturation_range: vec4<f32>,
    luminance_range: vec4<f32>,
}

// The values Point Color selects by: hue (degrees) and saturation of the display-encoded
// colour, and its luma, so ranges follow what the eye sees rather than linear light.
fn point_color_coords(color: vec3<f32>) -> vec3<f32> {
    let srgb = linear_to_srgb(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
    let hsv = rgb_to_hsv(srgb);
    return vec3<f32>(hsv.x, hsv.y, get_luma(srgb));
}

// Full inside [min, max] of `range` (min, max, min fade, max fade), easing to zero over the
// fades; mirrors `mask_generation::range_band_weight`.
fn range_band(range: vec4<f32>, x: f32) -> f32 {
    let lower = clamp((x - (range.x - range.z)) / max(range.z, 0.0001), 0.0, 1.0);
    let upper = clamp(((range.y + range.w) - x) / max(range.w, 0.0001), 0.0, 1.0);
    return lower * lower * (3.0 - 2.0 * lower) * upper * upper * (3.0 - 2.0 * upper);
}

fn point_color_weight(point: PointColor, coords: vec3<f32>) -> f32 {
    let hue_offset = ((coords.x - point.hue + 540.0) % 360.0) - 180.0;
    return range_band(point.hue_range, hue_offset)
        * range_band(point.saturation_range, coords.y - point.saturation)
        * range_band(point.luminance_range, coords.z - point.luminance);
}

fn apply_point_colors(color: vec3<f32>, coords: vec3<f32>) -> vec3<f32> {
    var hue_shift = 0.0;
    var sat_multiplier = 0.0;
    var lum_adjust = 0.0;
    for (var i = 0u; i < adjustments.global.point_color_count; i = i + 1u) {
        let point = adjustments.global.point_colors[i];
        let weight = point_color_weight(point, coords);
        hue_shift += point.hue_shift * weight;
        sat_multiplier += point.saturation_shift * weight;
        lum_adjust += point.luminance_shift * weight;
    }
    if (hue_shift == 0.0 && sat_multiplier == 0.0 && lum_adjust == 0.0) {
        return color;
    }
    let safe_color = max(color, vec3<f32>(0.0));
    return shift_hsv(rgb_to_hsv(safe_color), get_luma(safe_color), hue_shift, sat_multiplier, lum_adjust);
}
