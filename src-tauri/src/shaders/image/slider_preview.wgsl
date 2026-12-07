// Alt/Option slider previews (Plan item 32), part of the image shader
// (`gpu_processing::image_shader_source`). While a slider is dragged with Alt/Option held,
// the preview shows only what that slider affects (`AdjustmentsGlobal.slider_preview`,
// `image_processing::SliderPreview`); 0 is the normal render.
const SLIDER_PREVIEW_HIGHLIGHT_CLIPPING: u32 = 1u;
const SLIDER_PREVIEW_SHADOW_CLIPPING: u32 = 2u;
const SLIDER_PREVIEW_GREY: u32 = 3u;
const SLIDER_PREVIEW_SHARPENING_MAP: u32 = 4u;

// A stored value is clipped when it rounds to the first or last 8-bit level, the level the
// histogram counts as clipped (as in Photoshop and Lightroom). Also the clipping warning's.
const HIGHLIGHT_CLIP_THRESHOLD: f32 = 254.5 / 255.0;
const SHADOW_CLIP_THRESHOLD: f32 = 0.5 / 255.0;

// How much of the pixel's fine detail passes Sharpening's Threshold (0-1), the share
// `apply_sharpen` sharpens: flat areas and noise below the Threshold read 0, edges 1.
fn sharpen_pass(color: vec3<f32>, b1_in: vec3<f32>, threshold: f32, luma_nr: f32, is_raw: u32) -> f32 {
    let b1_lin = select(b1_in, srgb_to_linear(b1_in), is_raw == 0u);
    let d = sqrt(max(get_luma(color), 0.0)) - sqrt(max(get_luma(b1_lin), 0.0));
    if (abs(d) < 1e-6) {
        return 0.0;
    }
    return sharpen_core(d, sharpen_fine_threshold(threshold, luma_nr)) / d;
}

// Where sharpening applies under the Threshold in force at the pixel: the photo's, and
// inside each mask that sharpens, that mask's.
fn sharpening_map(
    color: vec3<f32>,
    b1_in: vec3<f32>,
    abs_coord: vec2<u32>,
    luma_nr: f32,
    is_raw: u32
) -> f32 {
    var share = sharpen_pass(color, b1_in, adjustments.global.sharpness_threshold, luma_nr, is_raw);
    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, abs_coord);
        let m = &adjustments.mask_adjustments[i];
        if (influence > 0.001 && abs(m.sharpness) > 0.001) {
            share = mix(share, sharpen_pass(color, b1_in, m.sharpness_threshold, luma_nr, is_raw), influence);
        }
    }
    return share;
}

// The finished display colour as the slider preview `mode` shows it. Clipping views show each
// clipped channel in its colour: black where nothing clips at the top, white where nothing
// is crushed at the bottom.
fn slider_preview_rgb(mode: u32, rgb: vec3<f32>, sharpening: f32) -> vec3<f32> {
    switch mode {
        case SLIDER_PREVIEW_HIGHLIGHT_CLIPPING: {
            return select(vec3<f32>(0.0), vec3<f32>(1.0), rgb >= vec3<f32>(HIGHLIGHT_CLIP_THRESHOLD));
        }
        case SLIDER_PREVIEW_SHADOW_CLIPPING: {
            return select(vec3<f32>(1.0), vec3<f32>(0.0), rgb < vec3<f32>(SHADOW_CLIP_THRESHOLD));
        }
        case SLIDER_PREVIEW_GREY: {
            return vec3<f32>(get_luma(rgb));
        }
        default: {
            return vec3<f32>(sharpening);
        }
    }
}
