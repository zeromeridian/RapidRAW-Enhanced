use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::{Engine as _, engine::general_purpose};
use image::{DynamicImage, GenericImageView, GrayImage, Rgb, RgbImage};
use ort::session::RunOptions;
use serde::Deserialize;
use serde_json::Value;

use crate::ai_connector;
use crate::ai_processing;
use crate::app_settings::load_settings;
use crate::app_state::{AppState, CancellableTask, cancel_task};
use crate::image_loader::{BaseSize, prepare_base_image};
use crate::image_processing::apply_linear_to_srgb;
use crate::mask_generation::{
    AiPatchDefinition, MaskDefinition, generate_mask_bitmap, resolve_warped_image_for_masks,
};
use crate::retouch::GeneratedPatch;
use crate::retouch::area::{calculate_mask_bounds, generation_masks};
use crate::retouch::lama::run_lama_inpainting;
use crate::retouch::object_removal::{RemovalWindow, Stop};
use crate::retouch::removal_models::{self, ModelsInUse};

/// The image a patch samples from (AI denoise, then every other patch) in sRGB, and whether it was raw.
fn prepare_source_image(
    state: &AppState,
    current_adjustments: &Value,
    patch_id: &str,
) -> Result<(DynamicImage, bool), String> {
    let mut source_image_adjustments = current_adjustments.clone();
    if let Some(patches) = source_image_adjustments
        .get_mut("aiPatches")
        .and_then(|v| v.as_array_mut())
    {
        patches.retain(|p| p.get("id").and_then(|id| id.as_str()) != Some(patch_id));
    }

    let loaded_image = state
        .original_image
        .lock()
        .unwrap()
        .clone()
        .ok_or("No original image loaded")?;

    // Patches are stored for the decoded photo, so they sample its size even
    // when Super Resolution is on.
    let composited = prepare_base_image(
        &loaded_image.image,
        &loaded_image.path,
        &source_image_adjustments,
        BaseSize::Original,
    )
    .map_err(|e| format!("Failed to prepare source image: {}", e))?
    .into_owned();

    let source_image = if loaded_image.is_raw {
        apply_linear_to_srgb(composited)
    } else {
        composited
    };
    Ok((source_image, loaded_image.is_raw))
}

/// `size` with the photo's 90° turns applied.
fn oriented_size((width, height): (u32, u32), current_adjustments: &Value) -> (u32, u32) {
    let orientation_steps = current_adjustments
        .get("orientationSteps")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if orientation_steps % 2 == 1 {
        (height, width)
    } else {
        (width, height)
    }
}

/// The patch's painted area on the decoded photo of `size`.
fn patch_mask(
    state: &tauri::State<'_, AppState>,
    patch_definition: &AiPatchDefinition,
    current_adjustments: &Value,
    size: (u32, u32),
) -> Result<GrayImage, String> {
    let mask_definition = MaskDefinition {
        id: patch_definition.id.clone(),
        name: patch_definition.name.clone(),
        visible: patch_definition.visible,
        invert: patch_definition.invert,
        opacity: 100.0,
        blend_mode: String::new(),
        adjustments: Value::Null,
        sub_masks: patch_definition.sub_masks.clone(),
    };
    let warped_image = resolve_warped_image_for_masks(
        state,
        current_adjustments,
        std::slice::from_ref(&mask_definition),
    );
    let (width, height) = oriented_size(size, current_adjustments);
    let mask = generate_mask_bitmap(
        &mask_definition,
        width,
        height,
        1.0,
        (0.0, 0.0),
        warped_image.as_ref(),
    )
    .ok_or("Failed to generate the mask of this edit")?;
    Ok(crate::image_processing::inverse_transform_mask(
        mask,
        current_adjustments,
    ))
}

#[tauri::command]
pub async fn generate_manual_cleanup_patch(
    patch_definition: AiPatchDefinition,
    mut current_adjustments: Value,
    source_point: (f64, f64),
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    if let Some(path) = crate::adjustment_utils::editor_image_path(&state) {
        crate::lens_correction::insert_lens_profile(&path, &mut current_adjustments);
    }
    let (source_image, is_raw) =
        prepare_source_image(&state, &current_adjustments, &patch_definition.id)?;

    let (img_w, img_h) = source_image.dimensions();
    let (trans_w, trans_h) = oriented_size((img_w, img_h), &current_adjustments);
    let mask_bitmap = patch_mask(
        &state,
        &patch_definition,
        &current_adjustments,
        (img_w, img_h),
    )?;

    let (min_x, max_x, min_y, max_y) = calculate_mask_bounds(&mask_bitmap)?;
    let center_x = (min_x + max_x) as f64 / 2.0;
    let center_y = (min_y + max_y) as f64 / 2.0;

    let source_point_untransformed = crate::image_processing::inverse_transform_point(
        source_point.0,
        source_point.1,
        trans_w as f64,
        trans_h as f64,
        &current_adjustments,
    );

    let offset_x = (source_point_untransformed.0 - center_x).round() as i32;
    let offset_y = (source_point_untransformed.1 - center_y).round() as i32;

    let min_x_u32 = min_x as u32;
    let min_y_u32 = min_y as u32;
    let crop_w = (max_x - min_x + 1) as u32;
    let crop_h = (max_y - min_y + 1) as u32;

    let sub_masks_val = serde_json::to_value(&patch_definition.sub_masks).unwrap_or(Value::Null);
    let mut is_heal = false;
    if let Some(arr) = sub_masks_val.as_array() {
        for sm in arr {
            if let Some(t) = sm.get("type").and_then(|v| v.as_str())
                && t.eq_ignore_ascii_case("heal")
            {
                is_heal = true;
                break;
            }
        }
    }
    if !is_heal && patch_definition.name.to_lowercase().contains("heal") {
        is_heal = true;
    }

    let mut color_image = RgbImage::new(crop_w, crop_h);

    if !is_heal {
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px_x = x as u32;
                let px_y = y as u32;
                if mask_bitmap.get_pixel(px_x, px_y)[0] > 0 {
                    let src_x = (px_x as i32 + offset_x).clamp(0, img_w as i32 - 1) as u32;
                    let src_y = (px_y as i32 + offset_y).clamp(0, img_h as i32 - 1) as u32;
                    let src_px = source_image.get_pixel(src_x, src_y);

                    let dest_x = px_x - min_x_u32;
                    let dest_y = px_y - min_y_u32;
                    color_image.put_pixel(dest_x, dest_y, Rgb([src_px[0], src_px[1], src_px[2]]));
                }
            }
        }
    } else {
        let bw = max_x - min_x + 3;
        let bh = max_y - min_y + 3;

        let mut v_r = vec![0.0f32; bw * bh];
        let mut v_g = vec![0.0f32; bw * bh];
        let mut v_b = vec![0.0f32; bw * bh];

        let mut region = vec![0u8; bw * bh];

        for y in 0..bh {
            for x in 0..bw {
                let img_x = min_x as i32 + x as i32 - 1;
                let img_y = min_y as i32 + y as i32 - 1;

                if img_x >= 0
                    && img_x < img_w as i32
                    && img_y >= 0
                    && img_y < img_h as i32
                    && mask_bitmap.get_pixel(img_x as u32, img_y as u32)[0] > 0
                {
                    region[y * bw + x] = 1;
                }
            }
        }

        let mut omega_coords = Vec::with_capacity(bw * bh);

        for y in 1..(bh - 1) {
            for x in 1..(bw - 1) {
                if region[y * bw + x] == 0 {
                    if region[(y - 1) * bw + x] == 1
                        || region[(y + 1) * bw + x] == 1
                        || region[y * bw + x - 1] == 1
                        || region[y * bw + x + 1] == 1
                    {
                        region[y * bw + x] = 2;

                        let img_x = (min_x as i32 + x as i32 - 1) as u32;
                        let img_y = (min_y as i32 + y as i32 - 1) as u32;

                        let src_x = (img_x as i32 + offset_x).clamp(0, img_w as i32 - 1) as u32;
                        let src_y = (img_y as i32 + offset_y).clamp(0, img_h as i32 - 1) as u32;

                        let dest_px = source_image.get_pixel(img_x, img_y);
                        let src_px = source_image.get_pixel(src_x, src_y);

                        v_r[y * bw + x] = dest_px[0] as f32 - src_px[0] as f32;
                        v_g[y * bw + x] = dest_px[1] as f32 - src_px[1] as f32;
                        v_b[y * bw + x] = dest_px[2] as f32 - src_px[2] as f32;
                    }
                } else if region[y * bw + x] == 1 {
                    omega_coords.push((x, y));
                }
            }
        }

        let omega = 1.6f32;
        let iterations = 400;

        for _ in 0..iterations {
            for &(x, y) in &omega_coords {
                let idx = y * bw + x;
                let sum_r = v_r[idx - bw] + v_r[idx + bw] + v_r[idx - 1] + v_r[idx + 1];
                let sum_g = v_g[idx - bw] + v_g[idx + bw] + v_g[idx - 1] + v_g[idx + 1];
                let sum_b = v_b[idx - bw] + v_b[idx + bw] + v_b[idx - 1] + v_b[idx + 1];

                v_r[idx] = (1.0 - omega) * v_r[idx] + omega * 0.25 * sum_r;
                v_g[idx] = (1.0 - omega) * v_g[idx] + omega * 0.25 * sum_g;
                v_b[idx] = (1.0 - omega) * v_b[idx] + omega * 0.25 * sum_b;
            }
        }
        for &(x, y) in &omega_coords {
            let img_x = (min_x as i32 + x as i32 - 1) as u32;
            let img_y = (min_y as i32 + y as i32 - 1) as u32;

            let src_x = (img_x as i32 + offset_x).clamp(0, img_w as i32 - 1) as u32;
            let src_y = (img_y as i32 + offset_y).clamp(0, img_h as i32 - 1) as u32;
            let src_px = source_image.get_pixel(src_x, src_y);

            let idx = y * bw + x;
            let out_r = (src_px[0] as f32 + v_r[idx]).clamp(0.0, 255.0) as u8;
            let out_g = (src_px[1] as f32 + v_g[idx]).clamp(0.0, 255.0) as u8;
            let out_b = (src_px[2] as f32 + v_b[idx]).clamp(0.0, 255.0) as u8;

            let out_x = img_x as i32 - min_x as i32;
            let out_y = img_y as i32 - min_y as i32;
            if out_x >= 0 && out_x < crop_w as i32 && out_y >= 0 && out_y < crop_h as i32 {
                color_image.put_pixel(out_x as u32, out_y as u32, Rgb([out_r, out_g, out_b]));
            }
        }
    }

    let quality = 100;

    let output_mask =
        image::imageops::crop_imm(&mask_bitmap, min_x_u32, min_y_u32, crop_w, crop_h).to_image();

    let mut color_buf = Cursor::new(Vec::with_capacity(32768));
    color_image
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut color_buf,
            quality,
        ))
        .map_err(|e| e.to_string())?;
    let color_base64 = general_purpose::STANDARD.encode(color_buf.get_ref());

    let mut mask_buf = Cursor::new(Vec::with_capacity(32768));
    output_mask
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut mask_buf,
            quality,
        ))
        .map_err(|e| e.to_string())?;
    let mask_base64 = general_purpose::STANDARD.encode(mask_buf.get_ref());

    let result_json = serde_json::json!({
        "color": color_base64,
        "mask": mask_base64,
        "offsetX": min_x_u32,
        "offsetY": min_y_u32,
        "width": crop_w,
        "height": crop_h,
        "isSrgbEncoded": is_raw
    })
    .to_string();

    Ok(result_json)
}

/// How an AI edit fills its area.
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum InpaintMode {
    /// LaMa, on the CPU.
    Fast,
    /// AI Object Removal: also takes out the object's shadow and reflection.
    Object,
    /// The cloud or a connected AI server, from a prompt.
    Generative,
}

async fn fill_fast(
    app_handle: &tauri::AppHandle,
    state: &AppState,
    source_image: Arc<DynamicImage>,
    mask: &GrayImage,
) -> Result<GeneratedPatch, String> {
    let (fill_mask, blend_mask) = generation_masks(mask)?;
    let model =
        ai_processing::get_or_init_lama_model(app_handle, &state.ai_state, &state.ai_init_lock)
            .await
            .map_err(|e| e.to_string())?;
    let (patch, offset) = tauri::async_runtime::spawn_blocking(move || {
        run_lama_inpainting(&source_image, &fill_mask, &model)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    Ok(GeneratedPatch {
        patch,
        offset,
        blend_mask,
    })
}

/// Ends the model run of `RunOptions` when dropped, so a cancelled edit stops at once.
struct StopOnDrop(Arc<RunOptions>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        let _ = self.0.terminate();
    }
}

async fn remove_object(
    app_handle: &tauri::AppHandle,
    source_image: Arc<DynamicImage>,
    mask: &GrayImage,
    is_repeated: bool,
    cancelled: Arc<AtomicBool>,
) -> Result<GeneratedPatch, String> {
    let (fill_mask, _) = generation_masks(mask)?;
    let in_use = ModelsInUse::new(app_handle.clone());
    let models = removal_models::get_or_open(app_handle)
        .await
        .map_err(|e| e.to_string())?;
    let options = Arc::new(RunOptions::new().map_err(|e| e.to_string())?);
    let _stop = StopOnDrop(options.clone());
    // The first fill of an area is always the same; filling it again gives another one.
    let variation = if is_repeated {
        uuid::Uuid::new_v4().as_u128() as u16
    } else {
        0
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _in_use = in_use;
        let window = RemovalWindow::new(&source_image, &fill_mask).map_err(anyhow::Error::msg)?;
        let stop = Stop {
            options: &options,
            requested: &|| cancelled.load(Ordering::SeqCst),
        };
        let mut models = models.lock().unwrap_or_else(|error| error.into_inner());
        window.remove(&mut models, variation.into(), &stop)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

async fn generate_from_prompt(
    app_handle: &tauri::AppHandle,
    path: &str,
    source_image: &DynamicImage,
    mask: GrayImage,
    prompt: String,
    token: Option<String>,
) -> Result<GeneratedPatch, String> {
    let settings = load_settings(app_handle.clone()).unwrap_or_default();
    let (base_url, token) = match (settings.ai_provider.as_deref(), token) {
        (Some("cloud"), Some(token)) => ("https://getrapidraw.com/api".to_string(), Some(token)),
        (Some("ai-connector"), _) if settings.ai_connector_address.is_some() => {
            let address = settings.ai_connector_address.unwrap_or_default();
            (format!("http://{address}"), None)
        }
        _ => {
            return Err(
                "No generative backend configured or connection invalid. Please check your AI settings."
                    .to_string(),
            );
        }
    };
    let (real_path, _) = crate::file_management::parse_virtual_path(path);
    let patch = ai_connector::process_inpainting(
        &base_url,
        &real_path.to_string_lossy(),
        source_image,
        &DynamicImage::ImageRgba8(DynamicImage::ImageLuma8(mask.clone()).into_rgba8()),
        prompt,
        token.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let (width, height) = source_image.dimensions();
    let patch = if patch.dimensions() == (width, height) {
        patch
    } else {
        image::imageops::resize(&patch, width, height, image::imageops::FilterType::Lanczos3)
    };
    Ok(GeneratedPatch {
        patch,
        offset: (0, 0),
        blend_mask: mask,
    })
}

/// How much of the photo a stored patch keeps around its area, so JPEG compression does not
/// carry a hard edge into the visible part.
const PATCH_MARGIN: u32 = 16;

/// The patch as an edit stores it (`patchData`).
fn encode_generated_patch(
    source_image: &DynamicImage,
    generated: &GeneratedPatch,
    is_raw: bool,
) -> Result<String, String> {
    let (min_x, max_x, min_y, max_y) = calculate_mask_bounds(&generated.blend_mask)?;
    let (width, height) = generated.blend_mask.dimensions();
    let min_x = (min_x as u32).saturating_sub(PATCH_MARGIN);
    let min_y = (min_y as u32).saturating_sub(PATCH_MARGIN);
    let crop_w = (max_x as u32 + PATCH_MARGIN).min(width - 1) - min_x + 1;
    let crop_h = (max_y as u32 + PATCH_MARGIN).min(height - 1) - min_y + 1;

    let (patch_x, patch_y) = generated.offset;
    let color = RgbImage::from_fn(crop_w, crop_h, |x, y| {
        let (x, y) = (x + min_x, y + min_y);
        let inside = x >= patch_x && y >= patch_y;
        let [r, g, b, _] = inside
            .then(|| generated.patch.get_pixel_checked(x - patch_x, y - patch_y))
            .flatten()
            .copied()
            .unwrap_or_else(|| source_image.get_pixel(x, y))
            .0;
        Rgb([r, g, b])
    });
    let mask =
        image::imageops::crop_imm(&generated.blend_mask, min_x, min_y, crop_w, crop_h).to_image();

    let mut color_buf = Cursor::new(Vec::with_capacity(32768));
    color
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut color_buf,
            95,
        ))
        .map_err(|e| e.to_string())?;
    let mut mask_buf = Cursor::new(Vec::with_capacity(32768));
    mask.write_to(&mut mask_buf, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;

    Ok(serde_json::json!({
        "color": general_purpose::STANDARD.encode(color_buf.get_ref()),
        "mask": general_purpose::STANDARD.encode(mask_buf.get_ref()),
        "offsetX": min_x,
        "offsetY": min_y,
        "width": crop_w,
        "height": crop_h,
        "isSrgbEncoded": is_raw
    })
    .to_string())
}

/// Fills an AI edit's area; `None` when `cancel_generative_replace` stopped it.
#[tauri::command]
pub async fn invoke_generative_replace_with_mask_def(
    path: String,
    patch_definition: AiPatchDefinition,
    mut current_adjustments: Value,
    mode: InpaintMode,
    token: Option<String>,
    app_handle: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Option<String>, String> {
    let task = CancellableTask::start(
        &state.inpaint_task_token,
        "Another AI edit is still running.",
    )?;
    crate::lens_correction::insert_lens_profile(&path, &mut current_adjustments);

    let (source_image, is_raw) =
        prepare_source_image(&state, &current_adjustments, &patch_definition.id)?;
    let mask = patch_mask(
        &state,
        &patch_definition,
        &current_adjustments,
        source_image.dimensions(),
    )?;
    let source_image = Arc::new(source_image);

    let generate = async {
        match mode {
            InpaintMode::Fast => fill_fast(&app_handle, &state, source_image.clone(), &mask).await,
            InpaintMode::Object => {
                remove_object(
                    &app_handle,
                    source_image.clone(),
                    &mask,
                    patch_definition.patch_data.is_some(),
                    task.token.clone(),
                )
                .await
            }
            InpaintMode::Generative => {
                generate_from_prompt(
                    &app_handle,
                    &path,
                    &source_image,
                    mask,
                    patch_definition.prompt,
                    token,
                )
                .await
            }
        }
    };
    let generated = tokio::select! {
        generated = generate => generated?,
        () = task.cancelled() => return Ok(None),
    };
    encode_generated_patch(&source_image, &generated, is_raw).map(Some)
}

/// Stops the running AI edit, also while it downloads its model; false when none runs.
#[tauri::command]
pub fn cancel_generative_replace(state: tauri::State<'_, AppState>) -> bool {
    cancel_task(&state.inpaint_task_token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Luma, Rgba, RgbaImage};

    /// Around the filled area a stored patch holds the photo, not black, and the mask is exact.
    #[test]
    fn a_stored_patch_carries_the_photo_around_it() {
        let photo =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(200, 150, Rgba([200, 200, 200, 255])));
        let blend_mask = GrayImage::from_fn(200, 150, |x, y| {
            Luma([if (5..60).contains(&x) && (70..100).contains(&y) {
                37
            } else {
                0
            }])
        });
        let generated = GeneratedPatch {
            patch: RgbaImage::from_pixel(64, 40, Rgba([60, 60, 60, 255])),
            offset: (0, 65),
            blend_mask,
        };
        let stored: Value =
            serde_json::from_str(&encode_generated_patch(&photo, &generated, true).unwrap())
                .unwrap();
        assert_eq!(
            (stored["offsetX"].as_u64(), stored["offsetY"].as_u64()),
            (Some(0), Some(54))
        );
        let decoded = |key: &str| {
            let bytes = general_purpose::STANDARD.decode(stored[key].as_str().unwrap());
            image::load_from_memory(&bytes.unwrap()).unwrap()
        };
        let (color, mask) = (decoded("color").to_rgb8(), decoded("mask").to_luma8());
        assert_eq!(color.dimensions(), (76, 62));
        assert_eq!(mask.dimensions(), (76, 62));
        assert!(color.get_pixel(30, 30)[0].abs_diff(60) < 6);
        assert!(color.get_pixel(74, 2)[0].abs_diff(200) < 6);
        assert_eq!(
            (mask.get_pixel(30, 30)[0], mask.get_pixel(2, 2)[0]),
            (37, 0)
        );
    }
}
