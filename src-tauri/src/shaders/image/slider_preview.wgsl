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

// The share of a detail `d` that passes the threshold `t` (0-1), as `sharpen_core` cores it.
fn sharpen_share(d: f32, t: f32) -> f32 {
    if (abs(d) < 1e-6) {
        return 0.0;
    }
    return sharpen_core(d, t) / d;
}

// How much of the pixel's detail `apply_sharpen` sharpens under a Threshold (0-1): the fine
// detail's share, or the micro band's where that is larger (held back on clean edges and
// weakened on a shrunk preview as the render does). Flat areas and noise below the
// Threshold read 0, edges and texture up to 1.
fn sharpen_pass(
    l: f32,
    l1: f32,
    ring: SharpenRing,
    edge: f32,
    threshold: f32,
    luma_nr: f32
) -> f32 {
    let fine = sharpen_share(l - l1, sharpen_fine_threshold(threshold, luma_nr));
    let micro = sharpen_share(sharpen_micro_detail(l, ring), sharpen_micro_threshold(threshold, luma_nr))
        * min(sharpen_micro_scale(), 1.0) * (1.0 - edge);
    return max(fine, micro);
}

// Where sharpening applies under the Threshold in force at the pixel: the photo's, and
// inside each mask that sharpens, that mask's.
fn sharpening_map(
    color: vec3<f32>,
    b1_in: vec3<f32>,
    coords_i: vec2<i32>,
    abs_coord: vec2<u32>,
    luma_nr: f32,
    is_raw: u32
) -> f32 {
    let b1_lin = select(b1_in, srgb_to_linear(b1_in), is_raw == 0u);
    let l = sqrt(max(get_luma(color), 0.0));
    let l1 = sqrt(max(get_luma(b1_lin), 0.0));
    let ring = sharpen_ring(coords_i, is_raw);
    let bounds = sharpen_bounds(l, ring);
    let edge = sharpen_edge(l, ring, bounds.y - bounds.x);
    var share = sharpen_pass(l, l1, ring, edge, adjustments.global.sharpness_threshold, luma_nr);
    for (var i = 0u; i < adjustments.mask_count; i = i + 1u) {
        let influence = get_mask_influence(i, abs_coord);
        let m = &adjustments.mask_adjustments[i];
        if (influence > 0.001 && abs(m.sharpness) > 0.001) {
            share = mix(share, sharpen_pass(l, l1, ring, edge, m.sharpness_threshold, luma_nr), influence);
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
