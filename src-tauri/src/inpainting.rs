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
use crate::app_state::{AppState, CancellableTask, LoadedImage, cancel_task};
use crate::image_loader::{BaseSize, draw_repair, prepare_base_image};
use crate::image_processing::apply_linear_to_srgb;
use crate::mask_generation::{
    AiPatchDefinition, MaskDefinition, MaskPhoto, generate_mask_bitmap,
    resolve_warped_image_for_masks,
};
use crate::retouch::GeneratedPatch;
use crate::retouch::area::{calculate_mask_bounds, generation_masks};
use crate::retouch::cleanup::{LiveRepair, PlacedRepair, RepairKind};
use crate::retouch::lama::run_lama_inpainting;
use crate::retouch::object_removal::{RemovalWindow, Stop};
use crate::retouch::removal_models::{self, ModelsInUse};

fn opened_image(state: &AppState) -> Result<LoadedImage, String> {
    let opened = state.original_image.lock().unwrap().clone();
    opened.ok_or_else(|| "No original image loaded".to_string())
}

/// The image a patch samples from (AI denoise, then the patches before it) in sRGB, and whether
/// it was raw.
fn prepare_source_image(
    state: &AppState,
    current_adjustments: &Value,
    patch_id: &str,
) -> Result<(DynamicImage, bool), String> {
    let mut source_image_adjustments = current_adjustments.clone();
    if let Some(patches) = source_image_adjustments
        .get_mut("aiPatches")
        .and_then(|v| v.as_array_mut())
        && let Some(position) = patches
            .iter()
            .position(|p| p.get("id").and_then(|id| id.as_str()) == Some(patch_id))
    {
        patches.truncate(position);
    }

    let loaded_image = opened_image(state)?;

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

fn mask_definition(patch_definition: &AiPatchDefinition) -> MaskDefinition {
    MaskDefinition {
        id: patch_definition.id.clone(),
        name: patch_definition.name.clone(),
        visible: patch_definition.visible,
        invert: patch_definition.invert,
        opacity: 100.0,
        blend_mode: String::new(),
        adjustments: Value::Null,
        sub_masks: patch_definition.sub_masks.clone(),
    }
}

/// A patch's painted area on the photo before its geometry, `size` large and `scale` times the
/// decoded photo. `photo` is what colour and luminance masks sample.
fn patch_mask(
    mask_definition: &MaskDefinition,
    current_adjustments: &Value,
    size: (u32, u32),
    scale: f32,
    photo: Option<&MaskPhoto>,
) -> Result<GrayImage, String> {
    let (width, height) = oriented_size(size, current_adjustments);
    let mask = generate_mask_bitmap(mask_definition, width, height, scale, (0.0, 0.0), photo)
        .ok_or("Failed to generate the mask of this edit")?;
    Ok(crate::image_processing::inverse_transform_mask(
        mask,
        current_adjustments,
    ))
}

/// A Clone or Heal edit's area and source on the photo before its geometry, `size` large and
/// `scale` times the decoded photo. `source_point` is in the decoded photo's pixels, turned
/// and straightened as the edit shows it, like the strokes.
fn cleanup_repair(
    patch_definition: &AiPatchDefinition,
    current_adjustments: &Value,
    (size, scale): ((u32, u32), f32),
    source_point: (f64, f64),
    is_linear: bool,
) -> Result<PlacedRepair, String> {
    let mask = patch_mask(
        &mask_definition(patch_definition),
        current_adjustments,
        size,
        scale,
        None,
    )?;
    let (min_x, max_x, min_y, max_y) = calculate_mask_bounds(&mask)?;

    let (width, height) = oriented_size(size, current_adjustments);
    let (source_x, source_y) = crate::image_processing::inverse_transform_point(
        source_point.0 * scale as f64,
        source_point.1 * scale as f64,
        width as f64,
        height as f64,
        current_adjustments,
    );
    let to_source =
        |source: f64, min: usize, max: usize| (source - (min + max) as f64 / 2.0).round() as i32;

    let is_heal = patch_definition
        .sub_masks
        .iter()
        .any(|sub_mask| sub_mask.mask_type.eq_ignore_ascii_case("heal"))
        || patch_definition.name.to_lowercase().contains("heal");
    let repair = LiveRepair {
        kind: if is_heal {
            RepairKind::Heal
        } else {
            RepairKind::Clone
        },
        source_dx: to_source(source_x, min_x, max_x),
        source_dy: to_source(source_y, min_y, max_y),
        is_linear,
    };

    let offset = (min_x as u32, min_y as u32);
    let (crop_w, crop_h) = ((max_x - min_x + 1) as u32, (max_y - min_y + 1) as u32);
    Ok(PlacedRepair {
        repair,
        mask: image::imageops::crop_imm(&mask, offset.0, offset.1, crop_w, crop_h).to_image(),
        offset,
    })
}

/// A Clone or Heal edit's `patchData`: its area and its source, drawn live by
/// `image_loader::composite_patches_on_image`.
#[tauri::command]
pub async fn generate_manual_cleanup_patch(
    patch_definition: AiPatchDefinition,
    mut current_adjustments: Value,
    source_point: (f64, f64),
    state: tauri::State<'_, AppState>,
) -> Result<String, String> {
    let loaded_image = opened_image(&state)?;
    crate::lens_correction::insert_lens_profile(&loaded_image.path, &mut current_adjustments);
    let PlacedRepair {
        repair,
        mask,
        offset,
    } = cleanup_repair(
        &patch_definition,
        &current_adjustments,
        (loaded_image.image.dimensions(), 1.0),
        source_point,
        loaded_image.is_raw,
    )?;

    let mut patch_data = serde_json::to_value(repair).map_err(|e| e.to_string())?;
    patch_data["mask"] = encode_mask(&mask)?.into();
    patch_data["offsetX"] = offset.0.into();
    patch_data["offsetY"] = offset.1.into();
    patch_data["width"] = mask.width().into();
    patch_data["height"] = mask.height().into();
    Ok(patch_data.to_string())
}

/// Takes the Clone or Heal edit whose stroke is being painted (`isPainting`) out of the edit.
pub fn take_painted_repair(adjustments: &mut Value) -> Option<AiPatchDefinition> {
    let patches = adjustments.get_mut("aiPatches")?.as_array_mut()?;
    let position = patches
        .iter()
        .position(|patch| patch["isPainting"].as_bool() == Some(true))?;
    serde_json::from_value(patches.remove(position)).ok()
}

/// `preview`, the photo before its geometry shrunk to `scale` times its decoded size, with the
/// repair being painted on top; `None` while it has no source or area. `adjustments` carries
/// the lens profile.
pub fn draw_painted_repair(
    preview: &DynamicImage,
    scale: f32,
    painted: &AiPatchDefinition,
    adjustments: &Value,
    is_linear: bool,
) -> Option<DynamicImage> {
    let source_point = painted.sub_masks.iter().find_map(|sub_mask| {
        let at = |key: &str| sub_mask.parameters.get(key)?.as_f64();
        Some((at("sourceX")?, at("sourceY")?))
    })?;
    let size = (preview.dimensions(), scale);
    let repair = cleanup_repair(painted, adjustments, size, source_point, is_linear).ok()?;
    Some(draw_repair(preview, repair))
}

/// A mask as `patchData` stores it.
fn encode_mask(mask: &GrayImage) -> Result<String, String> {
    let mut buffer = Cursor::new(Vec::with_capacity(32768));
    mask.write_to(&mut buffer, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(general_purpose::STANDARD.encode(buffer.get_ref()))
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

    Ok(serde_json::json!({
        "color": general_purpose::STANDARD.encode(color_buf.get_ref()),
        "mask": encode_mask(&mask)?,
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
    let mask_definition = mask_definition(&patch_definition);
    let warped_image = resolve_warped_image_for_masks(
        &state,
        &current_adjustments,
        std::slice::from_ref(&mask_definition),
    );
    let mask = patch_mask(
        &mask_definition,
        &current_adjustments,
        source_image.dimensions(),
        1.0,
        warped_image.as_ref(),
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
    use image::{Luma, Rgb32FImage, Rgba, RgbaImage};

    fn painted_stroke(kind: &str, points: &[(f64, f64)], brush_size: f64) -> Value {
        let points: Vec<Value> = points
            .iter()
            .map(|(x, y)| serde_json::json!({ "x": x, "y": y }))
            .collect();
        serde_json::json!({
            "id": "p", "name": "Repair", "visible": true, "invert": false, "prompt": "",
            "patchData": null, "isPainting": true,
            "subMasks": [{
                "id": "s", "type": kind, "visible": true, "mode": "additive",
                "parameters": {
                    "sourceX": 500.0, "sourceY": 420.0,
                    "lines": [{
                        "tool": "brush", "brushSize": brush_size, "feather": 0.3, "flow": 100.0,
                        "density": 100.0, "buildUp": true, "fillLoops": true, "points": points,
                    }],
                },
            }],
        })
    }

    fn soft_photo(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb32F(Rgb32FImage::from_fn(width, height, |x, y| {
            let (x, y) = (x as f32 / width as f32, y as f32 / height as f32);
            Rgb([0.2 + 0.3 * x, 0.3 + 0.2 * y, 0.5 + 0.1 * (x * 20.0).sin()])
        }))
    }

    /// While it is painted a repair is drawn on the small preview; it must lie where the saved
    /// one does, also on a turned and straightened photo.
    #[test]
    fn a_painted_repair_looks_like_the_saved_one() {
        let (size, scale) = ((1200, 800), 0.5f32);
        let photo = soft_photo(size.0, size.1);
        let preview = soft_photo(600, 400);
        for geometry in [
            serde_json::json!({}),
            serde_json::json!({ "orientationSteps": 1, "flipHorizontal": true, "rotation": 4.0 }),
        ] {
            let mut edit = geometry.clone();
            let points = [(250.0, 300.0), (380.0, 340.0)];
            edit["aiPatches"] = serde_json::json!([painted_stroke("clone", &points, 90.0)]);
            let painted = take_painted_repair(&mut edit).unwrap();
            assert_eq!(edit["aiPatches"], serde_json::json!([]));

            let source = (500.0, 420.0);
            let saved = cleanup_repair(&painted, &geometry, (size, 1.0), source, true).unwrap();
            let saved = draw_repair(&photo, saved)
                .resize_exact(600, 400, image::imageops::FilterType::Triangle)
                .into_rgb32f();
            let shown = draw_painted_repair(&preview, scale, &painted, &geometry, true)
                .unwrap()
                .into_rgb32f();
            let before = preview.to_rgb32f();
            let largest = |a: &Rgb32FImage, b: &Rgb32FImage| {
                let differences = a.as_raw().iter().zip(b.as_raw());
                differences.fold(0.0f32, |most, (a, b)| most.max((a - b).abs()))
            };
            assert!(largest(&shown, &before) > 0.05, "{geometry}");
            let error = largest(&shown, &saved);
            assert!(error < 0.02, "{geometry}: {error}");
        }
    }

    #[test]
    fn an_edit_without_a_stroke_being_painted_stays_as_it_is() {
        let mut edit = serde_json::json!({ "aiPatches": [{ "id": "a" }] });
        assert!(take_painted_repair(&mut edit).is_none());
        assert_eq!(edit["aiPatches"].as_array().unwrap().len(), 1);
    }

    /// One live frame of a stroke, at the size a 2560 px preview is painted at.
    /// `cargo test painted_repair_timing -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn painted_repair_timing() {
        for (width, height) in [(914u32, 610u32), (1828, 1219)] {
            let preview = soft_photo(width, height);
            let scale = width as f32 / 6000.0;
            for (name, brush_size) in [("small", 100.0), ("large", 800.0)] {
                let points: Vec<(f64, f64)> = (0..200)
                    .map(|i| {
                        (
                            800.0 + i as f64 * 15.0,
                            2000.0 + (i as f64 / 20.0).sin() * 500.0,
                        )
                    })
                    .collect();
                let painted =
                    serde_json::from_value(painted_stroke("heal", &points, brush_size)).unwrap();
                let started = std::time::Instant::now();
                for _ in 0..5 {
                    draw_painted_repair(&preview, scale, &painted, &serde_json::json!({}), true)
                        .unwrap();
                }
                println!(
                    "{width} px, {name} brush: {:?} a frame",
                    started.elapsed() / 5
                );
            }
        }
    }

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
