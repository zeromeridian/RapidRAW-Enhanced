use anyhow::Result;
use image::{DynamicImage, imageops::FilterType};
use ndarray::{Array, Axis};
use ort::value::Tensor;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, State};
use walkdir::WalkDir;

use crate::ai_processing::ClipModels;
use crate::background_activity::{TaskKind, Tasks};
use crate::file_management::{self, xmp_sync_for_path};
use crate::formats::is_supported_image_file;
use crate::hierarchy::TAG_HIERARCHY;
use crate::image_processing::{GpuContext, ImageMetadata};
use crate::{AppState, candidates::TAG_CANDIDATES};

pub const COLOR_TAG_PREFIX: &str = "color:";
pub const FLAG_TAG_PREFIX: &str = "flag:";
pub const USER_TAG_PREFIX: &str = "user:";
/// Separates the levels of a user keyword path such as `user:places|germany|berlin`,
/// as in Lightroom Classic's `lr:hierarchicalSubject`.
pub const KEYWORD_PATH_SEPARATOR: char = '|';
/// A library path with its stored tags.
pub type PathTags = (String, Option<Vec<String>>);

fn apply_flag_to_tags(tags: &mut Vec<String>, flag: &str) {
    tags.retain(|tag| !tag.starts_with(FLAG_TAG_PREFIX));
    if flag != "unflagged" {
        tags.push(format!("{FLAG_TAG_PREFIX}{flag}"));
    }
}

/// AI keywords are stored without a prefix; user keywords, color labels, and flags have one.
pub fn is_ai_tag(tag: &str) -> bool {
    !tag.starts_with(COLOR_TAG_PREFIX)
        && !tag.starts_with(FLAG_TAG_PREFIX)
        && !tag.starts_with(USER_TAG_PREFIX)
}

fn push_unique(values: &mut Vec<String>, value: &str) {
    if !values.iter().any(|existing| existing == value) {
        values.push(value.to_string());
    }
}

/// The keyword bags ThisIsRAW writes to XMP for an image's keyword tags.
#[derive(Debug, Default, PartialEq)]
pub struct XmpKeywords {
    /// `dc:subject`: every level of each user keyword path, plus the AI keywords.
    pub subject: Vec<String>,
    /// `lr:hierarchicalSubject`: the complete user keyword paths.
    pub hierarchical: Vec<String>,
    /// AI keywords, listed so that another installation keeps them apart from user keywords.
    pub ai: Vec<String>,
}

impl XmpKeywords {
    /// `tags` must not contain color-label or flag tags.
    pub fn from_tags(tags: &[String]) -> Self {
        let mut keywords = Self::default();
        for tag in tags {
            if let Some(path) = tag.strip_prefix(USER_TAG_PREFIX) {
                push_unique(&mut keywords.hierarchical, path);
                for level in path.split(KEYWORD_PATH_SEPARATOR) {
                    push_unique(&mut keywords.subject, level);
                }
            } else {
                push_unique(&mut keywords.subject, tag);
                push_unique(&mut keywords.ai, tag);
            }
        }
        keywords
    }
}

/// Which application wrote the plain `dc:subject` keywords of an XMP file.
pub enum XmpKeywordOrigin {
    /// ThisIsRAW 1.18 or later, which lists its AI keywords.
    ThisIsRaw { ai_keywords: Vec<String> },
    /// Earlier ThisIsRAW and RapidRAW versions, which wrote AI keywords plainly and user
    /// keywords with the `user:` prefix.
    LegacyThisIsRaw,
    /// Another application, such as Lightroom Classic, whose keywords are all user keywords.
    Other,
}

/// Converts the keyword bags of an XMP file into stored tags.
pub fn tags_from_xmp_keywords(
    subject: &[String],
    hierarchical: &[String],
    origin: &XmpKeywordOrigin,
) -> Vec<String> {
    let mut tags = Vec::new();
    let mut path_levels = HashSet::new();
    for path in hierarchical {
        let levels: Vec<&str> = path
            .split(KEYWORD_PATH_SEPARATOR)
            .map(str::trim)
            .filter(|level| !level.is_empty())
            .collect();
        if levels.is_empty() {
            continue;
        }
        path_levels.extend(levels.iter().copied());
        let joined = levels.join(&KEYWORD_PATH_SEPARATOR.to_string());
        push_unique(&mut tags, &format!("{USER_TAG_PREFIX}{joined}"));
    }

    for keyword in subject.iter().map(|keyword| keyword.trim()) {
        let is_listed_ai_keyword = matches!(
            origin,
            XmpKeywordOrigin::ThisIsRaw { ai_keywords } if ai_keywords.iter().any(|ai| ai == keyword)
        );
        if keyword.is_empty() || (!is_listed_ai_keyword && path_levels.contains(keyword)) {
            continue;
        }
        let tag = if keyword.starts_with(USER_TAG_PREFIX)
            || is_listed_ai_keyword
            || matches!(origin, XmpKeywordOrigin::LegacyThisIsRaw)
        {
            keyword.to_string()
        } else {
            format!("{USER_TAG_PREFIX}{keyword}")
        };
        push_unique(&mut tags, &tag);
    }
    tags
}

/// Adds the tags read from XMP to `tags`. Earlier versions stored every plain `dc:subject`
/// keyword as an AI tag; such a tag is dropped when the XMP now yields it as a user keyword.
pub fn merge_xmp_keyword_tags(tags: &mut Vec<String>, subject: &[String], xmp_tags: &[String]) {
    tags.retain(|tag| !is_ai_tag(tag) || !subject.contains(tag) || xmp_tags.contains(tag));
    for tag in xmp_tags {
        push_unique(tags, tag);
    }
}

/// The side of the square image CLIP looks at.
const CLIP_INPUT_SIZE: u32 = 224;

fn preprocess_clip_image(image: &DynamicImage) -> Array<f32, ndarray::Dim<[usize; 4]>> {
    let input_size = CLIP_INPUT_SIZE;
    let resized = image.resize_to_fill(input_size, input_size, FilterType::Triangle);
    let rgb_image = resized.to_rgb8();

    let mean = [0.48145466, 0.4578275, 0.40821073];
    let std = [0.26862954, 0.261_302_6, 0.275_777_1];

    let mut array = Array::zeros((1, 3, input_size as usize, input_size as usize));
    for (x, y, pixel) in rgb_image.enumerate_pixels() {
        array[[0, 0, y as usize, x as usize]] = (pixel[0] as f32 / 255.0 - mean[0]) / std[0];
        array[[0, 1, y as usize, x as usize]] = (pixel[1] as f32 / 255.0 - mean[1]) / std[1];
        array[[0, 2, y as usize, x as usize]] = (pixel[2] as f32 / 255.0 - mean[2]) / std[2];
    }
    array
}

fn softmax(array: &Array<f32, ndarray::Dim<[usize; 2]>>) -> Array<f32, ndarray::Dim<[usize; 2]>> {
    let mut new_array = array.clone();
    for mut row in new_array.axis_iter_mut(Axis(0)) {
        let max_val = row.iter().fold(f32::NEG_INFINITY, |a, &b| a.max(b));
        row.mapv_inplace(|x| (x - max_val).exp());
        let sum = row.sum();
        if sum > 0.0 {
            row.mapv_inplace(|x| x / sum);
        }
    }
    new_array
}

fn rgb_to_hsv((r, g, b): (u8, u8, u8)) -> (f32, f32, f32) {
    let r = r as f32 / 255.0;
    let g = g as f32 / 255.0;
    let b = b as f32 / 255.0;

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let h = if delta.abs() < f32::EPSILON {
        0.0
    } else if (max - r).abs() < f32::EPSILON {
        60.0 * (((g - b) / delta) % 6.0)
    } else if (max - g).abs() < f32::EPSILON {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };

    let s = if max.abs() < f32::EPSILON {
        0.0
    } else {
        delta / max
    };
    let v = max;

    (h, s, v)
}

pub fn extract_color_tags(image: &DynamicImage) -> Vec<String> {
    let resized = image.resize(100, 100, FilterType::Triangle);
    let rgb_image = resized.to_rgb8();
    let mut color_counts: HashMap<String, u32> = HashMap::new();

    for pixel in rgb_image.pixels() {
        let rgb = (pixel[0], pixel[1], pixel[2]);
        let (h, s, v) = rgb_to_hsv(rgb);

        let color_name = if v < 0.2 {
            "black".to_string()
        } else if s < 0.1 {
            if v > 0.8 {
                "white".to_string()
            } else {
                "gray".to_string()
            }
        } else {
            match h {
                _ if !(20.0..340.0).contains(&h) => "red".to_string(),
                _ if (20.0..45.0).contains(&h) => "orange".to_string(),
                _ if (45.0..70.0).contains(&h) => "yellow".to_string(),
                _ if (70.0..160.0).contains(&h) => "green".to_string(),
                _ if (160.0..260.0).contains(&h) => "blue".to_string(),
                _ if (260.0..340.0).contains(&h) => "purple".to_string(),
                _ => "unknown".to_string(),
            }
        };

        if (color_name == "orange" || color_name == "red") && v < 0.6 && s < 0.7 {
            *color_counts.entry("brown".to_string()).or_insert(0) += 1;
        } else {
            *color_counts.entry(color_name).or_insert(0) += 1;
        }
    }

    let mut colorful_tags: Vec<(String, u32)> = color_counts
        .iter()
        .filter(|(name, _)| !matches!(name.as_str(), "black" | "white" | "gray"))
        .map(|(name, &count)| (name.clone(), count))
        .collect();

    colorful_tags.sort_by_key(|b| std::cmp::Reverse(b.1));

    if !colorful_tags.is_empty() {
        colorful_tags
            .into_iter()
            .take(2)
            .map(|(name, _)| name)
            .collect()
    } else {
        color_counts
            .into_iter()
            .max_by_key(|&(_, count)| count)
            .map(|(name, _)| vec![name])
            .unwrap_or_default()
    }
}

/// CLIP probabilities below this are not treated as a match.
const CLIP_CONFIDENCE_THRESHOLD: f32 = 0.005;

/// The words AI tagging compares an image with: the custom AI tag list when the user set one,
/// otherwise the built-in list.
fn clip_candidates(custom_tags: Option<&[String]>) -> Vec<String> {
    match custom_tags {
        Some(tags) if !tags.is_empty() => tags.to_vec(),
        _ => TAG_CANDIDATES.iter().map(|&s| s.to_string()).collect(),
    }
}

/// CLIP's learned factor (`logit_scale`) between an embedding similarity and its logit.
const CLIP_LOGIT_SCALE: f32 = 100.0;

/// Words embedded in one model run: enough that the image each run also takes costs little, few
/// enough that keyword suggestions waiting for the model get it between two runs.
const CLIP_WORD_BATCH: usize = 128;

/// Runs CLIP on a preprocessed image and `words`, and returns the rows of the model output named
/// `output`. The model always takes both, so a caller that wants the embedding of only one side
/// passes the least it can for the other.
fn run_clip(
    clip_models: &ClipModels,
    image_input: Array<f32, ndarray::Dim<[usize; 4]>>,
    words: &[String],
    output: &str,
) -> Result<Vec<Vec<f32>>> {
    let encodings = clip_models
        .tokenizer
        .encode_batch(words.to_vec(), true)
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;

    let max_len = encodings
        .iter()
        .map(|e| e.get_ids().len())
        .max()
        .unwrap_or(0);

    let mut ids_data = Vec::new();
    let mut mask_data = Vec::new();
    for encoding in encodings {
        let mut ids = encoding
            .get_ids()
            .iter()
            .map(|&i| i as i64)
            .collect::<Vec<_>>();
        let mut mask = encoding
            .get_attention_mask()
            .iter()
            .map(|&m| m as i64)
            .collect::<Vec<_>>();
        ids.resize(max_len, 0);
        mask.resize(max_len, 0);
        ids_data.extend_from_slice(&ids);
        mask_data.extend_from_slice(&mask);
    }

    let ids_array = Array::from_shape_vec((words.len(), max_len), ids_data)?;
    let mask_array = Array::from_shape_vec((words.len(), max_len), mask_data)?;

    let image_input_dyn = image_input.into_dyn();
    let ids_array_dyn = ids_array.into_dyn();
    let mask_array_dyn = mask_array.into_dyn();

    let image_layout = image_input_dyn.as_standard_layout();
    let ids_layout = ids_array_dyn.as_standard_layout();
    let mask_layout = mask_array_dyn.as_standard_layout();

    let image_val = Tensor::from_array(image_layout.into_owned())?;
    let ids_val = Tensor::from_array(ids_layout.into_owned())?;
    let mask_val = Tensor::from_array(mask_layout.into_owned())?;

    let mut clip_session = clip_models.model.lock().unwrap();
    let outputs = crate::ai_processing::gpu_inference(
        clip_session.run(ort::inputs![ids_val, image_val, mask_val]),
    )?;
    let rows = outputs[output]
        .try_extract_array::<f32>()?
        .outer_iter()
        .map(|row| row.iter().copied().collect())
        .collect();
    Ok(rows)
}

/// The embeddings of `words`, in their order; the model runs only for words not embedded before.
fn clip_word_embeddings(clip_models: &ClipModels, words: &[String]) -> Result<Vec<Vec<f32>>> {
    let missing: Vec<String> = {
        let known = clip_models.word_embeddings.lock().unwrap();
        words
            .iter()
            .filter(|word| !known.contains_key(*word))
            .cloned()
            .collect()
    };
    for batch in missing.chunks(CLIP_WORD_BATCH) {
        let no_image = Array::zeros((1, 3, CLIP_INPUT_SIZE as usize, CLIP_INPUT_SIZE as usize));
        let embeddings = run_clip(clip_models, no_image, batch, "text_embeds")?;
        clip_models
            .word_embeddings
            .lock()
            .unwrap()
            .extend(batch.iter().cloned().zip(embeddings));
    }
    let known = clip_models.word_embeddings.lock().unwrap();
    Ok(words.iter().map(|word| known[word].clone()).collect())
}

/// Scores every candidate text against the image with CLIP and returns the candidates whose
/// probability passes `CLIP_CONFIDENCE_THRESHOLD`, best first.
fn score_clip_candidates(
    image: &DynamicImage,
    clip_models: &ClipModels,
    text_inputs: &[String],
) -> Result<Vec<(String, f32)>> {
    let word_embeddings = clip_word_embeddings(clip_models, text_inputs)?;
    let image_embedding = run_clip(
        clip_models,
        preprocess_clip_image(image),
        &text_inputs[..1],
        "image_embeds",
    )?
    .pop()
    .ok_or_else(|| anyhow::anyhow!("CLIP returned no image embedding"))?;

    // Both sides are unit vectors, so their dot product is the cosine similarity.
    let logits: Vec<f32> = word_embeddings
        .iter()
        .map(|word| {
            let similarity: f32 = word.iter().zip(&image_embedding).map(|(a, b)| a * b).sum();
            similarity * CLIP_LOGIT_SCALE
        })
        .collect();
    let probs = softmax(&Array::from_shape_vec((1, logits.len()), logits)?);

    let mut scored_tags: Vec<(String, f32)> = Vec::new();

    let prob_row = probs.row(0);
    for (i, &prob) in prob_row.iter().enumerate() {
        if prob > CLIP_CONFIDENCE_THRESHOLD {
            scored_tags.push((text_inputs[i].clone(), prob));
        }
    }

    scored_tags.sort_by(|a, b| b.1.total_cmp(&a.1));
    Ok(scored_tags)
}

pub fn generate_tags_with_clip(
    image: &DynamicImage,
    clip_models: &ClipModels,
    custom_tags: Option<&[String]>,
    max_tags: usize,
) -> Result<Vec<String>> {
    let is_custom = custom_tags.is_some_and(|tags| !tags.is_empty());
    let text_inputs = clip_candidates(custom_tags);
    let scored_tags = score_clip_candidates(image, clip_models, &text_inputs)?;
    let initial_tags: Vec<String> = scored_tags
        .into_iter()
        .take(max_tags)
        .map(|(tag, _)| tag)
        .collect();

    let mut final_tags_set: HashSet<String> = initial_tags.iter().cloned().collect();

    if !is_custom {
        let color_tags = extract_color_tags(image);
        for color_tag in color_tags {
            final_tags_set.insert(color_tag);
        }

        for tag in &initial_tags {
            if let Some(parents) = TAG_HIERARCHY.get(tag.as_str()) {
                for &parent in parents {
                    final_tags_set.insert(parent.to_string());
                }
            }
        }
    }

    let final_tags = final_tags_set.into_iter().collect();

    Ok(final_tags)
}

/// The image AI tagging analyses: the cached thumbnail, or a freshly rendered one. AI analysis
/// must not populate the thumbnail cache; cache generation belongs to visible requests and
/// explicit folder refreshes only.
fn clip_analysis_image(
    path: &str,
    gpu_context: Option<&GpuContext>,
    app_handle: &AppHandle,
) -> Result<DynamicImage> {
    file_management::get_cached_thumbnail_image(path, app_handle)
        .map(Ok)
        .unwrap_or_else(|| {
            file_management::generate_thumbnail_data(path, gpu_context, None, app_handle)
        })
}

/// Picks AI keyword suggestions from CLIP scores. A candidate that is the last level of one of
/// the user's keyword paths is suggested as that path; scores may contain both.
fn select_ai_keyword_suggestions(
    scored: &[(String, f32)],
    user_keywords: &[String],
    limit: usize,
) -> Vec<String> {
    let mut paths_by_level: HashMap<String, &str> = HashMap::new();
    for path in user_keywords {
        if let Some(level) = path.rsplit(KEYWORD_PATH_SEPARATOR).next() {
            paths_by_level
                .entry(level.trim().to_lowercase())
                .or_insert(path.as_str());
        }
    }

    let mut suggestions = Vec::new();
    for (candidate, _) in scored {
        if suggestions.len() == limit {
            break;
        }
        let keyword = paths_by_level
            .get(&candidate.to_lowercase())
            .map_or(candidate.as_str(), |path| path);
        push_unique(&mut suggestions, keyword);
    }
    suggestions
}

/// Suggests keyword paths (without the `user:` prefix) for one image with CLIP. The image is
/// compared with the usual AI tag candidates plus the last level of each of `user_keywords`,
/// so the user's own keywords are suggested with their hierarchy.
#[tauri::command]
pub async fn suggest_ai_keywords(
    path: String,
    user_keywords: Vec<String>,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    const SUGGESTION_COUNT: usize = 9;

    let settings = crate::load_settings(app_handle.clone())?;
    let clip_models = crate::ai_processing::get_or_init_clip_models(
        &app_handle,
        &state.ai_state,
        &state.ai_init_lock,
    )
    .await
    .map_err(|error| error.to_string())?;
    let gpu_context = crate::gpu_processing::get_or_init_gpu_context(&state, &app_handle).ok();

    tokio::task::spawn_blocking(move || {
        let image = clip_analysis_image(&path, gpu_context.as_ref(), &app_handle)
            .map_err(|error| error.to_string())?;
        let mut candidates = clip_candidates(settings.custom_ai_tags.as_deref());
        for path in &user_keywords {
            let level = path
                .rsplit(KEYWORD_PATH_SEPARATOR)
                .next()
                .unwrap_or_default();
            let level = level.trim().to_lowercase();
            if !level.is_empty() {
                push_unique(&mut candidates, &level);
            }
        }
        let scored = score_clip_candidates(&image, &clip_models, &candidates)
            .map_err(|error| error.to_string())?;
        Ok(select_ai_keyword_suggestions(
            &scored,
            &user_keywords,
            SUGGESTION_COUNT,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn start_background_indexing(
    folder_path: String,
    app_handle: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let job_id = state.indexing_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let settings = crate::load_settings(app_handle.clone())?;
    let is_enabled = settings.enable_ai_tagging.unwrap_or(false);
    update_tagging_task(&app_handle, job_id, |tasks| {
        // The previous folder's tagging ends, also a cancelled one.
        tasks.clear(TaskKind::AiTagging);
        if is_enabled {
            tasks.start(TaskKind::AiTagging, 0);
            *state.indexing_folder.lock().unwrap() = Some(folder_path.clone());
        }
    });
    if !is_enabled {
        return Ok(());
    }

    let custom_ai_tags = settings.custom_ai_tags.clone();
    let ai_tag_count = settings.ai_tag_count.unwrap_or(10) as usize;
    let finish_task = move |app_handle: &AppHandle| {
        update_tagging_task(app_handle, job_id, |tasks| {
            tasks.finish(TaskKind::AiTagging)
        });
    };

    let clip_models = crate::ai_processing::get_or_init_clip_models(
        &app_handle,
        &state.ai_state,
        &state.ai_init_lock,
    )
    .await
    .map_err(|error| {
        finish_task(&app_handle);
        error.to_string()
    })?;

    if !is_current_tagging(&state, job_id) {
        return Ok(());
    }

    let worker_handle = app_handle.clone();
    std::thread::Builder::new()
        .name("ai-tagging".to_string())
        .spawn(move || {
            crate::image_preload::set_current_thread_background(true);
            let changed_count = tag_folder(
                &worker_handle,
                job_id,
                &folder_path,
                &clip_models,
                custom_ai_tags.as_deref(),
                ai_tag_count,
            );
            finish_task(&worker_handle);
            // The Library reloads the folder to show the new tags, also after a cancel.
            if changed_count > 0 {
                let _ = worker_handle.emit("indexing-finished", folder_path);
            }
        })
        .map(|_| ())
        .map_err(|error| {
            finish_task(&app_handle);
            format!("Failed to start AI tagging: {error}")
        })
}

/// Whether no newer AI tagging was started and this one was not cancelled.
fn is_current_tagging(state: &AppState, job_id: usize) -> bool {
    state.indexing_generation.load(Ordering::SeqCst) == job_id
}

/// Changes the AI tagging task, unless a newer job owns it.
fn update_tagging_task(app_handle: &AppHandle, job_id: usize, change: impl FnOnce(&mut Tasks)) {
    let state = app_handle.state::<AppState>();
    state.background_activity.update(app_handle, |tasks| {
        if is_current_tagging(&state, job_id) {
            change(tasks);
        }
    });
}

/// Stops AI tagging after the photo it is at.
pub fn cancel_ai_tagging(app_handle: &AppHandle) {
    let state = app_handle.state::<AppState>();
    state.background_activity.update(app_handle, |tasks| {
        state.indexing_generation.fetch_add(1, Ordering::SeqCst);
        tasks.cancel(TaskKind::AiTagging);
    });
}

/// Tags the photos that a cancelled run left out; the others already have their tags.
pub async fn restart_ai_tagging(app_handle: AppHandle) -> Result<(), String> {
    let state = app_handle.state::<AppState>();
    let folder_path = state.indexing_folder.lock().unwrap().clone();
    match folder_path {
        Some(folder_path) => {
            start_background_indexing(folder_path, app_handle.clone(), state).await
        }
        None => Ok(()),
    }
}

/// Tags the photos of a folder that have no AI tags yet, one at a time on the calling thread;
/// stops before the next photo once it is cancelled or a newer job started. Returns how many
/// photos received new tags.
fn tag_folder(
    app_handle: &AppHandle,
    job_id: usize,
    folder_path: &str,
    clip_models: &ClipModels,
    custom_ai_tags: Option<&[String]>,
    ai_tag_count: usize,
) -> usize {
    let state = app_handle.state::<AppState>();
    let is_current = || is_current_tagging(&state, job_id);

    let image_paths: Vec<PathBuf> = match fs::read_dir(folder_path) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file() && is_supported_image_file(path.to_string_lossy().as_ref())
            })
            .collect(),
        Err(error) => {
            log::warn!("Failed to read directory '{folder_path}' for AI tagging: {error}");
            return 0;
        }
    };

    let gpu_context = crate::gpu_processing::get_or_init_gpu_context(&state, app_handle).ok();
    let total = image_paths.len();
    let mut changed_count = 0;
    for (index, path) in image_paths.iter().enumerate() {
        if !is_current() {
            break;
        }
        let path_str = path.to_string_lossy();
        let has_ai_tags = crate::sidecar_store::read(&path_str)
            .tags
            .is_some_and(|tags| tags.iter().any(|tag| is_ai_tag(tag)));
        if !has_ai_tags {
            // After the folder's thumbnails, which the analysis then reads from the cache instead
            // of rendering its own.
            if !state.wait_for_task_turn(TaskKind::AiTagging, is_current) {
                break;
            }
            match tag_photo(
                app_handle,
                path,
                gpu_context.as_ref(),
                clip_models,
                custom_ai_tags,
                ai_tag_count,
            ) {
                Ok(true) => changed_count += 1,
                Ok(false) => {}
                Err(error) => log::warn!("AI tagging failed for '{path_str}': {error}"),
            }
        }
        update_tagging_task(app_handle, job_id, |tasks| {
            tasks.set_progress(TaskKind::AiTagging, index + 1, total)
        });
    }
    changed_count
}

/// Adds AI tags to one photo; returns whether its sidecar was written.
fn tag_photo(
    app_handle: &AppHandle,
    path: &Path,
    gpu_context: Option<&GpuContext>,
    clip_models: &ClipModels,
    custom_ai_tags: Option<&[String]>,
    ai_tag_count: usize,
) -> Result<bool> {
    // The photo may have been deleted or moved while the job waited.
    if !path.exists() {
        return Ok(false);
    }
    let path_str = path.to_string_lossy();
    let image = clip_analysis_image(&path_str, gpu_context, app_handle)?;
    let ai_tags = generate_tags_with_clip(&image, clip_models, custom_ai_tags, ai_tag_count)?;
    // Merged into the tags as they are now: the photo may have changed while the model ran, or be
    // gone (then no new `.tirdata` is written for it).
    crate::sidecar_store::update(&path_str, None, |metadata| {
        if !path.exists() {
            return Ok(false);
        }
        let mut tags: HashSet<String> = metadata
            .tags
            .take()
            .unwrap_or_default()
            .into_iter()
            .collect();
        tags.extend(ai_tags);
        let mut tags: Vec<String> = tags.into_iter().collect();
        tags.sort_unstable();
        metadata.tags = Some(tags);
        Ok(true)
    })
    .map(|updated| updated.written)
    .map_err(|error| anyhow::anyhow!(error))
}

/// Changes one path's tags and saves them, to its XMP too with `xmp` (`xmp_sync_for_path`).
fn modify_tags_for_path(
    path_str: &str,
    modify_fn: impl Fn(&mut Vec<String>),
    xmp: Option<bool>,
) -> Result<ImageMetadata, String> {
    crate::sidecar_store::update(path_str, xmp, |metadata| {
        let mut tags = metadata.tags.take().unwrap_or_default();
        modify_fn(&mut tags);
        tags.sort_unstable();
        tags.dedup();
        if !tags.is_empty() {
            metadata.tags = Some(tags);
        }
        Ok(true)
    })
    .map(|updated| updated.metadata)
}

/// Changes the tags of every path, synchronizes physical images to XMP, and returns each
/// path's new tags.
fn modify_tags_for_paths(
    paths: &[String],
    app_handle: AppHandle,
    modify_fn: impl Fn(&mut Vec<String>) + Sync,
) -> Result<Vec<PathTags>, String> {
    let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();

    let updated_tags = paths
        .par_iter()
        .map(|path| -> Result<PathTags, String> {
            let metadata =
                modify_tags_for_path(path, &modify_fn, xmp_sync_for_path(&settings, path))?;
            Ok((path.clone(), metadata.tags))
        })
        .collect::<Result<Vec<_>, String>>()
        .map_err(|error| {
            eprintln!("{error}");
            error
        })?;
    Ok(updated_tags)
}

/// Whether two stored tags are the same tag: user keywords match apart from case.
fn is_same_tag(left: &str, right: &str) -> bool {
    left == right
        || (left.starts_with(USER_TAG_PREFIX)
            && right.starts_with(USER_TAG_PREFIX)
            && left.to_lowercase() == right.to_lowercase())
}

/// Adds `tag` to every path and returns it as stored: a user keyword takes the spelling the
/// library already uses (`keyword_index::existing_keyword_spelling`), and an image that has
/// the keyword in another case keeps its own.
#[tauri::command]
pub async fn add_tag_for_paths(
    paths: Vec<String>,
    tag: String,
    app_handle: AppHandle,
) -> Result<String, String> {
    crate::blocking_command::run_blocking(move || {
        let tag = crate::keyword_index::existing_keyword_spelling(&app_handle, &tag);
        modify_tags_for_paths(&paths, app_handle, |tags| add_tag(tags, &tag))?;
        Ok(tag)
    })
    .await
}

/// Adds `tag` to `tags` unless they already hold it (`is_same_tag`).
fn add_tag(tags: &mut Vec<String>, tag: &str) {
    if !tags.iter().any(|existing| is_same_tag(existing, tag)) {
        tags.push(tag.to_string());
    }
}

/// Adds every tag of `tags` to `paths` in one write per image, each spelled as
/// the library already spells it, as `add_tag_for_paths` does one at a time
/// (Import's keywords, Plan item 64).
pub(crate) fn add_tags_to_paths(
    paths: &[String],
    tags: &[String],
    app_handle: &AppHandle,
) -> Result<(), String> {
    let tags: Vec<String> = tags
        .iter()
        .map(|tag| crate::keyword_index::existing_keyword_spelling(app_handle, tag))
        .collect();
    modify_tags_for_paths(paths, app_handle.clone(), |existing| {
        for tag in &tags {
            add_tag(existing, tag);
        }
    })?;
    Ok(())
}

#[tauri::command]
pub async fn remove_tag_for_paths(
    paths: Vec<String>,
    tag: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    crate::blocking_command::run_blocking(move || {
        modify_tags_for_paths(&paths, app_handle, |tags| tags.retain(|t| t != &tag))?;
        Ok(())
    })
    .await
}

/// Lets `change` edit each path's tags and saves only the paths it changed (to the XMP too, as
/// `xmp_sync_for_path` says); returns those paths.
fn change_tags_where_needed(
    paths: &[String],
    app_handle: &AppHandle,
    change: impl Fn(&mut Vec<String>) -> bool + Sync,
) -> Result<Vec<String>, String> {
    let settings = crate::app_settings::load_settings(app_handle.clone()).unwrap_or_default();
    let changed: Vec<Option<String>> = paths
        .par_iter()
        .map(|path| -> Result<Option<String>, String> {
            let mut is_changed = false;
            crate::sidecar_store::update(path, xmp_sync_for_path(&settings, path), |metadata| {
                let mut tags = metadata.tags.take().unwrap_or_default();
                is_changed = change(&mut tags);
                metadata.tags = (!tags.is_empty()).then_some(tags);
                Ok(is_changed)
            })?;
            Ok(is_changed.then(|| path.clone()))
        })
        .collect::<Result<_, _>>()?;
    Ok(changed.into_iter().flatten().collect())
}

/// Adds `tag` to the paths that lack it (`is_same_tag`), spelled as the library already spells
/// it; returns the tag as stored and the paths that gained it (the duplicate finder's marks).
pub(crate) fn add_tag_where_missing(
    paths: &[String],
    tag: &str,
    app_handle: &AppHandle,
) -> Result<(String, Vec<String>), String> {
    let tag = crate::keyword_index::existing_keyword_spelling(app_handle, tag);
    let gained = change_tags_where_needed(paths, app_handle, |tags| {
        let is_missing = !tags.iter().any(|existing| is_same_tag(existing, &tag));
        if is_missing {
            tags.push(tag.clone());
            tags.sort_unstable();
        }
        is_missing
    })?;
    Ok((tag, gained))
}

/// Removes `tag` from the paths that hold it exactly; returns those paths.
pub(crate) fn remove_tag_where_present(
    paths: &[String],
    tag: &str,
    app_handle: &AppHandle,
) -> Result<Vec<String>, String> {
    change_tags_where_needed(paths, app_handle, |tags| {
        let count = tags.len();
        tags.retain(|existing| existing != tag);
        tags.len() != count
    })
}

#[tauri::command]
pub async fn set_flag_for_paths(
    paths: Vec<String>,
    flag: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    if !matches!(
        flag.as_str(),
        "rejected" | "selected" | "deferred" | "unflagged"
    ) {
        return Err(format!("Unsupported image flag: {flag}"));
    }

    crate::blocking_command::run_blocking(move || {
        modify_tags_for_paths(&paths, app_handle, |tags| apply_flag_to_tags(tags, &flag))?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod flag_tests {
    use super::apply_flag_to_tags;

    #[test]
    fn replacing_and_clearing_flags_preserves_other_tags() {
        let mut tags = vec![
            "color:red".to_string(),
            "user:portrait".to_string(),
            "flag:rejected".to_string(),
        ];

        apply_flag_to_tags(&mut tags, "selected");
        assert_eq!(tags, ["color:red", "user:portrait", "flag:selected"]);

        apply_flag_to_tags(&mut tags, "unflagged");
        assert_eq!(tags, ["color:red", "user:portrait"]);
    }
}

#[cfg(test)]
mod keyword_tests {
    use super::*;

    #[test]
    fn user_keywords_are_the_same_tag_apart_from_case_but_other_tags_are_not() {
        assert!(is_same_tag("user:Places|Berlin", "user:places|berlin"));
        assert!(!is_same_tag("user:places|berlin", "user:places"));
        assert!(!is_same_tag("Sky", "sky"));
        assert!(!is_same_tag("user:sky", "sky"));
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn keyword_paths_are_written_as_lightroom_keyword_bags() {
        let keywords = XmpKeywords::from_tags(&strings(&[
            "sky",
            "user:places|germany|berlin",
            "user:places|germany|munich",
            "user:dog",
        ]));
        assert_eq!(
            keywords.hierarchical,
            strings(&["places|germany|berlin", "places|germany|munich", "dog"])
        );
        assert_eq!(
            keywords.subject,
            strings(&["sky", "places", "germany", "berlin", "munich", "dog"])
        );
        assert_eq!(keywords.ai, strings(&["sky"]));
    }

    #[test]
    fn written_keywords_read_back_unchanged() {
        let tags = strings(&["sky", "user:places|germany|berlin", "user:sky", "user:R&D"]);
        let keywords = XmpKeywords::from_tags(&tags);
        let origin = XmpKeywordOrigin::ThisIsRaw {
            ai_keywords: keywords.ai.clone(),
        };
        let mut read = tags_from_xmp_keywords(&keywords.subject, &keywords.hierarchical, &origin);
        read.sort();
        let mut expected = tags;
        expected.sort();
        assert_eq!(read, expected);
    }

    #[test]
    fn lightroom_keywords_are_user_keywords() {
        let subject = strings(&["Berlin", "Germany", "Places", "sunset"]);
        let hierarchical = strings(&["Places|Germany|Berlin", " | ", "sunset"]);
        assert_eq!(
            tags_from_xmp_keywords(&subject, &hierarchical, &XmpKeywordOrigin::Other),
            strings(&["user:Places|Germany|Berlin", "user:sunset"])
        );
        assert_eq!(
            tags_from_xmp_keywords(&subject, &[], &XmpKeywordOrigin::Other),
            strings(&["user:Berlin", "user:Germany", "user:Places", "user:sunset"])
        );
    }

    #[test]
    fn earlier_this_is_raw_keywords_keep_their_meaning() {
        let subject = strings(&["sky", "user:portrait"]);
        assert_eq!(
            tags_from_xmp_keywords(&subject, &[], &XmpKeywordOrigin::LegacyThisIsRaw),
            subject
        );
    }

    #[test]
    fn merging_replaces_keywords_earlier_imported_as_ai_tags() {
        let subject = strings(&["Berlin", "Germany", "sky"]);
        let hierarchical = strings(&["Germany|Berlin"]);
        let origin = XmpKeywordOrigin::ThisIsRaw {
            ai_keywords: strings(&["sky"]),
        };
        let xmp_tags = tags_from_xmp_keywords(&subject, &hierarchical, &origin);

        let mut tags = strings(&["Berlin", "Germany", "sky", "tree", "color:red"]);
        merge_xmp_keyword_tags(&mut tags, &subject, &xmp_tags);
        assert_eq!(
            tags,
            strings(&["sky", "tree", "color:red", "user:Germany|Berlin"])
        );
    }

    #[test]
    fn ai_suggestions_use_the_users_keyword_paths() {
        let scored: Vec<(String, f32)> =
            [("berlin", 0.4), ("sky", 0.3), ("dog", 0.2), ("cat", 0.1)]
                .iter()
                .map(|(candidate, score)| (candidate.to_string(), *score))
                .collect();
        let user_keywords = strings(&["places|germany|Berlin", "animals|dog"]);
        assert_eq!(
            select_ai_keyword_suggestions(&scored, &user_keywords, 3),
            strings(&["places|germany|Berlin", "sky", "animals|dog"])
        );
    }

    #[test]
    fn only_unprefixed_tags_are_ai_tags() {
        assert!(is_ai_tag("sky"));
        assert!(!is_ai_tag("user:sky"));
        assert!(!is_ai_tag("flag:selected"));
        assert!(!is_ai_tag("color:red"));
    }
}

/// Removes the tags that `keep` rejects from every image under `root_path` like any other tag
/// change, so XMP and the keyword index follow, and returns how many images changed.
fn clear_tags_under_root(
    root_path: &str,
    app_handle: AppHandle,
    keep: impl Fn(&str) -> bool + Sync,
) -> Result<usize, String> {
    if !Path::new(root_path).exists() {
        return Err(format!("Root path does not exist: {}", root_path));
    }

    let paths: Vec<String> = WalkDir::new(root_path)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            let file_name = path.file_name()?.to_string_lossy();
            let (source_name, copy_id) = file_management::parse_sidecar_filename(&file_name)?;
            let content = fs::read_to_string(path).ok()?;
            let metadata = serde_json::from_str::<ImageMetadata>(&content).ok()?;
            if !metadata.tags?.iter().any(|tag| !keep(tag)) {
                return None;
            }
            let source = path
                .parent()?
                .join(source_name)
                .to_string_lossy()
                .into_owned();
            Some(match copy_id {
                Some(id) => format!("{source}?vc={id}"),
                None => source,
            })
        })
        .collect();

    modify_tags_for_paths(&paths, app_handle, |tags| tags.retain(|tag| keep(tag)))?;
    Ok(paths.len())
}

#[tauri::command]
pub fn clear_ai_tags(root_path: String, app_handle: AppHandle) -> Result<usize, String> {
    clear_tags_under_root(&root_path, app_handle, |tag| !is_ai_tag(tag))
}

#[tauri::command]
pub fn clear_all_tags(root_path: String, app_handle: AppHandle) -> Result<usize, String> {
    // Flags and color labels are independent of the editable tag list.
    clear_tags_under_root(&root_path, app_handle, |tag| {
        tag.starts_with(COLOR_TAG_PREFIX) || tag.starts_with(FLAG_TAG_PREFIX)
    })
}

/// A library-wide change to one stored tag. Renaming a user keyword also renames its child
/// keywords; renaming onto an existing keyword merges the two; moving is renaming the path.
#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum KeywordOperation {
    Rename { from: String, to: String },
    Delete { tag: String },
}

const KEYWORD_JOB_BATCH_SIZE: usize = 100;
static KEYWORD_JOB_RUNNING: AtomicBool = AtomicBool::new(false);
static KEYWORD_JOB_CANCELLED: AtomicBool = AtomicBool::new(false);

/// Whether a keyword is being renamed, moved or deleted in the library's photos.
pub fn is_keyword_job_running() -> bool {
    KEYWORD_JOB_RUNNING.load(Ordering::SeqCst)
}

/// True for `keyword_tag` itself and, for a user keyword, its child keywords.
fn matches_keyword(tag: &str, keyword_tag: &str) -> bool {
    tag == keyword_tag
        || (keyword_tag.starts_with(USER_TAG_PREFIX)
            && tag
                .strip_prefix(keyword_tag)
                .is_some_and(|rest| rest.starts_with(KEYWORD_PATH_SEPARATOR)))
}

impl KeywordOperation {
    fn tag(&self) -> &str {
        match self {
            Self::Rename { from, .. } => from,
            Self::Delete { tag } => tag,
        }
    }

    fn validate(&self) -> Result<(), String> {
        if let Self::Rename { from, to } = self {
            if !from.starts_with(USER_TAG_PREFIX) || !to.starts_with(USER_TAG_PREFIX) {
                return Err("Only user keywords can be renamed or moved.".to_string());
            }
            if to.len() <= USER_TAG_PREFIX.len() || from == to {
                return Err("The new keyword is empty or unchanged.".to_string());
            }
            if matches_keyword(to, from) {
                return Err("A keyword cannot be moved under itself.".to_string());
            }
        }
        Ok(())
    }

    fn apply(&self, tags: &mut Vec<String>) {
        match self {
            Self::Rename { from, to } => {
                for tag in tags.iter_mut() {
                    if matches_keyword(tag, from) {
                        *tag = format!("{to}{}", &tag[from.len()..]);
                    }
                }
            }
            Self::Delete { tag } => tags.retain(|existing| !matches_keyword(existing, tag)),
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct KeywordJobProgress {
    done: usize,
    total: usize,
    /// The new tags of the images changed since the previous event.
    updated: Vec<PathTags>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct KeywordJobFinished {
    done: usize,
    total: usize,
    failed: usize,
    cancelled: bool,
}

/// Applies a keyword operation to every library image carrying the tag in the background,
/// reporting `keyword-job-progress` and `keyword-job-finished`. Returns the number of images.
#[tauri::command]
pub fn start_keyword_job(
    operation: KeywordOperation,
    app_handle: AppHandle,
) -> Result<usize, String> {
    operation.validate()?;
    if KEYWORD_JOB_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("Another keyword change is still running.".to_string());
    }
    let paths = match crate::keyword_index::get_keyword_image_paths(
        operation.tag().to_string(),
        app_handle.clone(),
    ) {
        Ok(paths) => paths,
        Err(error) => {
            KEYWORD_JOB_RUNNING.store(false, Ordering::SeqCst);
            return Err(error);
        }
    };
    let total = paths.len();
    KEYWORD_JOB_CANCELLED.store(false, Ordering::SeqCst);

    std::thread::spawn(move || {
        let mut done = 0;
        let mut failed = 0;
        for batch in paths.chunks(KEYWORD_JOB_BATCH_SIZE) {
            if KEYWORD_JOB_CANCELLED.load(Ordering::SeqCst) {
                break;
            }
            let updated =
                modify_tags_for_paths(batch, app_handle.clone(), |tags| operation.apply(tags))
                    .unwrap_or_else(|_| {
                        failed += batch.len();
                        Vec::new()
                    });
            done += batch.len();
            let _ = app_handle.emit(
                "keyword-job-progress",
                KeywordJobProgress {
                    done,
                    total,
                    updated,
                },
            );
        }
        KEYWORD_JOB_RUNNING.store(false, Ordering::SeqCst);
        let _ = app_handle.emit(
            "keyword-job-finished",
            KeywordJobFinished {
                done,
                total,
                failed,
                cancelled: KEYWORD_JOB_CANCELLED.load(Ordering::SeqCst),
            },
        );
    });
    Ok(total)
}

#[tauri::command]
pub fn cancel_keyword_job() {
    KEYWORD_JOB_CANCELLED.store(true, Ordering::SeqCst);
}

/// Needs the CLIP model and photos, so it runs only on request:
/// `THISISRAW_MODELS_DIR=<models> THISISRAW_CLIP_PHOTOS=<folder of JPEGs>
/// cargo test --lib clip_scores -- --ignored --nocapture`.
#[cfg(test)]
mod clip_tests {
    use super::*;
    use std::time::Instant;

    #[test]
    #[ignore = "needs the CLIP model and photos"]
    fn clip_scores_match_the_model_comparing_every_word_itself() {
        let models_dir = PathBuf::from(std::env::var_os("THISISRAW_MODELS_DIR").unwrap());
        let photos_dir = std::env::var_os("THISISRAW_CLIP_PHOTOS").unwrap();
        if std::env::var_os("ORT_DYLIB_PATH").is_none() {
            let library = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("resources")
                .join(crate::ORT_LIBRARY_NAME);
            // SAFETY: set once, before any thread of this test reads the environment.
            unsafe { std::env::set_var("ORT_DYLIB_PATH", library) };
        }
        crate::ai_processing::init_onnx_runtime("AI-Tagging");
        let clip_models = ClipModels::load(
            &models_dir.join("clip_model.onnx"),
            &models_dir.join("clip_tokenizer.json"),
            false,
        )
        .unwrap();
        let words = clip_candidates(None);

        let start = Instant::now();
        clip_word_embeddings(&clip_models, &words).unwrap();
        println!("{} words embedded in {:.2?}", words.len(), start.elapsed());

        let mut compared = 0;
        for path in fs::read_dir(photos_dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
        {
            let Ok(image) = image::open(&path) else {
                continue;
            };
            let image = image.thumbnail(1280, 1280);
            let start = Instant::now();
            let scored = score_clip_candidates(&image, &clip_models, &words).unwrap();
            let split_time = start.elapsed();

            let start = Instant::now();
            let logits = run_clip(
                &clip_models,
                preprocess_clip_image(&image),
                &words,
                "logits_per_image",
            )
            .unwrap()
            .remove(0);
            let whole_time = start.elapsed();
            let probs = softmax(&Array::from_shape_vec((1, words.len()), logits).unwrap());
            let mut expected: Vec<(String, f32)> = words
                .iter()
                .cloned()
                .zip(probs.iter().copied())
                .filter(|(_, prob)| *prob > CLIP_CONFIDENCE_THRESHOLD)
                .collect();
            expected.sort_by(|a, b| b.1.total_cmp(&a.1));

            println!(
                "{}: {split_time:.2?} instead of {whole_time:.2?}, {:?}",
                path.file_name().unwrap().display(),
                scored.first()
            );
            let names = |scores: &[(String, f32)]| -> Vec<String> {
                scores.iter().map(|(word, _)| word.clone()).collect()
            };
            assert_eq!(names(&scored), names(&expected), "{}", path.display());
            for ((_, score), (_, expected)) in scored.iter().zip(&expected) {
                assert!((score - expected).abs() < 1e-3, "{score} vs {expected}");
            }
            compared += 1;
        }
        assert!(compared > 0, "no photos compared");
    }
}

#[cfg(test)]
mod keyword_operation_tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    fn rename(from: &str, to: &str) -> KeywordOperation {
        KeywordOperation::Rename {
            from: from.to_string(),
            to: to.to_string(),
        }
    }

    #[test]
    fn renaming_moves_child_keywords_and_merges_duplicates() {
        let mut tags = strings(&[
            "user:places|germany",
            "user:places|germany|berlin",
            "user:places|germanyx",
            "user:de",
            "sky",
        ]);
        rename("user:places|germany", "user:de").apply(&mut tags);
        assert_eq!(
            tags,
            strings(&[
                "user:de",
                "user:de|berlin",
                "user:places|germanyx",
                "user:de",
                "sky"
            ])
        );
    }

    #[test]
    fn deleting_removes_the_keyword_and_its_children_only() {
        let mut tags = strings(&[
            "user:dog",
            "user:dog|puppy",
            "user:dogs",
            "dog",
            "flag:selected",
        ]);
        KeywordOperation::Delete {
            tag: "user:dog".to_string(),
        }
        .apply(&mut tags);
        assert_eq!(tags, strings(&["user:dogs", "dog", "flag:selected"]));

        KeywordOperation::Delete {
            tag: "dog".to_string(),
        }
        .apply(&mut tags);
        assert_eq!(tags, strings(&["user:dogs", "flag:selected"]));
    }

    #[test]
    fn invalid_renames_are_rejected() {
        assert!(rename("user:a", "user:a|b").validate().is_err());
        assert!(rename("user:a", "user:a").validate().is_err());
        assert!(rename("user:a", "user:").validate().is_err());
        assert!(rename("sky", "user:sky").validate().is_err());
        assert!(rename("user:a|b", "user:a").validate().is_ok());
        assert!(rename("user:a", "user:ab").validate().is_ok());
    }
}
