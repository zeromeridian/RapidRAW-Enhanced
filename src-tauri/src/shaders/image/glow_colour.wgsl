// Glow and Halation colour (their hue and saturation, also in masks), part of the image
// shader (`gpu_processing::image_shader_source`).

// A hue (degrees) with a strength as a 2D vector, so colours can be averaged around the hue circle.
fn hue_vector(hue: f32, strength: f32) -> vec2<f32> {
    let angle = radians(hue);
    return vec2<f32>(cos(angle), sin(angle)) * strength;
}

// The hue (0–360 degrees) a `hue_vector` sum points to.
fn vector_hue(v: vec2<f32>) -> f32 {
    let hue = degrees(atan2(v.y, v.x));
    return select(hue, hue + 360.0, hue < 0.0);
}

// Rotates a colour's hue by `shift` degrees at the same saturation and luminance,
// so a tint keeps its strength whatever hue it is turned to.
fn rotate_hue(color: vec3<f32>, shift: f32) -> vec3<f32> {
    if (shift == 0.0) { return color; }
    let hsv = rgb_to_hsv(color);
    var h = (hsv.x + shift) % 360.0;
    if (h < 0.0) { h += 360.0; }
    let rotated = hsv_to_rgb(vec3<f32>(h, hsv.y, hsv.z));
    return rotated * (get_luma(color) / max(get_luma(rotated), 0.0001));
}
