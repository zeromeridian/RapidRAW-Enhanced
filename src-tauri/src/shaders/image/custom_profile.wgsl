// Custom profiles (`custom_profile.rs`), part of the image shader
// (`gpu_processing::image_shader_source`). Their bindings, `profile_texture` and
// `profile_bake_output`, are declared with the others in `shader.wgsl`.

// The custom profile's shaper (`custom_profile::Shaper`): linear light to 0–1 in even log2
// steps, from `profile_stops_below` stops under 1.0 to `profile_stops_above` stops over it.
fn profile_shaper_encode(linear: vec3<f32>) -> vec3<f32> {
    let below = adjustments.global.profile_stops_below;
    let span = below + adjustments.global.profile_stops_above;
    let stops = log2(max(linear, vec3<f32>(exp2(-below))));
    return clamp((stops + below) / span, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn profile_shaper_decode(encoded: vec3<f32>) -> vec3<f32> {
    let below = adjustments.global.profile_stops_below;
    let span = below + adjustments.global.profile_stops_above;
    return exp2(encoded * span - vec3<f32>(below));
}

// The custom profile on linear, unclipped light, blended by its Amount (0–2). A colour brighter
// or darker than the shaper reaches is scaled into its range and back, as exposure would, so
// the look never caps a value and every later adjustment works on the whole result.
fn apply_profile(color: vec3<f32>) -> vec3<f32> {
    let safe = max(color, vec3<f32>(0.0));
    let peak = max(safe.r, max(safe.g, safe.b));
    var looked = vec3<f32>(0.0);
    if (peak > 0.0) {
        let reference = clamp(
            peak,
            exp2(-adjustments.global.profile_stops_below),
            exp2(adjustments.global.profile_stops_above)
        );
        let scale = peak / reference;
        let encoded = profile_shaper_encode(safe / scale);
        looked = profile_shaper_decode(sample_tetrahedral(profile_texture, encoded)) * scale;
    }
    return max(color + adjustments.global.profile_amount * (looked - color), vec3<f32>(0.0));
}

// The key (log2 median) a baked Contrast curves around: middle grey, as a table cannot see the
// photo's own median.
const PROFILE_BAKE_KEY: f32 = -2.4739312;

// Bakes a custom profile (`custom_profile::bake_lattice`): each lattice point, a shaper-encoded
// colour, goes through the bakeable stages with the photo's own (global) values, in `main`'s
// order: Exposure, White Balance and Brightness (which run before the profile's slot), Color
// Calibration and the photo's current profile when it is baked in (`has_profile`), then the
// slot's tonal and colour stages up to the tone mapper. A table cannot see neighbouring pixels
// or the photo's stats, so the tone sliders take their per-pixel form (the pixel is its own
// base, no detail), the white level sits at 1.0 and Contrast pivots on middle grey.
@compute @workgroup_size(4, 4, 4)
fn bake_profile(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = u32(round(pow(f32(arrayLength(&profile_bake_output)), 1.0 / 3.0)));
    if (any(id >= vec3<u32>(size))) { return; }
    let g = adjustments.global;
    let has_profile = g.has_profile == 1u;

    var color = profile_shaper_decode(vec3<f32>(id) / f32(size - 1u));
    color = apply_linear_exposure(color, g.exposure);
    color = apply_white_balance(color, g.temperature, g.tint);
    color = apply_filmic_exposure(color, g.brightness);
    if (has_profile) {
        color = apply_color_calibration(color, g.color_calibration);
        color = apply_profile(color);
    }
    // As in `main`, the tone sliders see the light as the tone mapper shows it; the bake carries
    // no file's exposure compensation (`natural_exposure_ev` is 0), so a profile fits any photo.
    let tone_reference = tone_reference_ev();
    let tone_scale = exp2(tone_reference);
    let exposed = g.exposure + tone_reference;
    let toned = apply_tonal_adjustments(color * tone_scale, 0.0, 0.0, 0.0, 0.0, g.highlights, g.shadows, exposed);
    color = apply_contrast(toned.rgb, g.contrast, toned_key(PROFILE_BAKE_KEY + exposed, exposed));
    color = apply_tone_ends(color, toned.w, 0.0, 0.0, g.highlights, g.whites, g.blacks) / tone_scale;
    if (!has_profile) {
        color = apply_color_calibration(color, g.color_calibration);
    }
    color = apply_monochrome_mix(color, g.hsl);
    color = apply_hsl_panel(color, g.hsl, vec2<i32>(0));
    color = apply_point_colors(color, point_color_coords(color));
    color = apply_hue_shift(color, g.hue);
    color = apply_creative_color(color, g.saturation, g.vibrance);
    color = apply_color_grading(
        color,
        g.color_grading_shadows,
        g.color_grading_midtones,
        g.color_grading_highlights,
        g.color_grading_global,
        g.color_grading_blending,
        g.color_grading_balance
    );

    let index = id.x + size * (id.y + size * id.z);
    profile_bake_output[index] = vec4<f32>(profile_shaper_encode(color), 1.0);
}
