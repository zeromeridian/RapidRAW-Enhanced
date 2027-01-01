use crate::AppState;
use crate::adjustment_utils::is_tool_enabled;
use crate::app_settings::AppSettings;
use crate::fog::FOG_KEYS;
use crate::lens_blur::LENS_BLUR_KEYS;
use crate::relight::RELIGHT_KEYS;
use image::DynamicImage;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::SystemTime;

pub const GEOMETRY_KEYS: &[&str] = &[
    "transformDistortion",
    "transformVertical",
    "transformHorizontal",
    "transformRotate",
    "transformAspect",
    "transformScale",
    "transformXOffset",
    "transformYOffset",
    "transformConstrainCrop",
    "guidedPerspective",
    "lensDistortionAmount",
    "lensVignetteAmount",
    "lensTcaAmount",
    "lensCorrectionVersion",
    "lensCorrectionMode",
    "resolvedLensProfile",
    "lensDistortionParams",
    "lensMaker",
    "lensModel",
    "lensDistortionEnabled",
    "lensTcaEnabled",
    "lensVignetteEnabled",
];

fn hash_effect_keys(adjustments: &serde_json::Value, keys: &[&str], hasher: &mut DefaultHasher) {
    for key in keys {
        if let Some(val) = adjustments.get(*key) {
            key.hash(hasher);
            match val.as_str() {
                Some(s) => s.hash(hasher),
                None => val.to_string().hash(hasher),
            }
        }
    }
}

/// Hashes the inputs of `effects` (tool group, enabled key, adjustment keys).
fn hash_effects(
    adjustments: &serde_json::Value,
    effects: &[(&str, &str, &[&str])],
    hasher: &mut DefaultHasher,
) {
    for (group, enabled_key, keys) in effects {
        let enabled = is_tool_enabled(adjustments, group, enabled_key);
        enabled.hash(hasher);
        if enabled {
            hash_effect_keys(adjustments, keys, hasher);
        }
    }
}

/// Hashes every input of the spatial effects: relight, fog and lens blur.
fn calculate_effects_hash(adjustments: &serde_json::Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    hash_effects(
        adjustments,
        &[
            ("relight", "relightEnabled", RELIGHT_KEYS),
            ("fog", "fogEnabled", FOG_KEYS),
            ("lensBlur", "lensBlurEnabled", LENS_BLUR_KEYS),
        ],
        &mut hasher,
    );

    if is_tool_enabled(adjustments, "fog", "fogEnabled") {
        adjustments["orientationSteps"].as_u64().hash(&mut hasher);
        adjustments["flipHorizontal"].as_bool().hash(&mut hasher);
        adjustments["flipVertical"].as_bool().hash(&mut hasher);
    }

    hasher.finish()
}

/// The AI results that replace the base image: AI Denoise and Super Resolution.
fn hash_ai_base(adjustments: &serde_json::Value, hasher: &mut DefaultHasher) {
    let enabled = crate::ai_denoise::is_enabled(adjustments);
    enabled.hash(hasher);
    if enabled {
        hash_effect_keys(adjustments, &["aiDenoiseAmount", "aiDenoiseDetail"], hasher);
        crate::ai_denoise::cache_epoch().hash(hasher);
    }
    let upscale = crate::ai_upscale::is_enabled(adjustments);
    upscale.hash(hasher);
    if upscale {
        hash_effect_keys(adjustments, &["aiUpscaleDetail"], hasher);
        crate::ai_upscale::cache_epoch().hash(hasher);
    }
}

/// Identifies the patched base (`image_loader::prepare_base_image`): AI Denoise, Super
/// Resolution and the AI patches.
pub fn calculate_patch_hash(adjustments: &serde_json::Value) -> u64 {
    let mut hasher = DefaultHasher::new();

    hash_ai_base(adjustments, &mut hasher);

    // An edit without patches is one edit, whether it holds an empty list or none.
    if has_ai_patches(adjustments) {
        adjustments["aiPatches"].to_string().hash(&mut hasher);
    }

    hasher.finish()
}

pub fn has_ai_patches(adjustments: &serde_json::Value) -> bool {
    adjustments["aiPatches"]
        .as_array()
        .is_some_and(|patches| !patches.is_empty())
}

pub fn calculate_geometry_hash(adjustments: &serde_json::Value) -> u64 {
    let mut hasher = DefaultHasher::new();

    calculate_patch_hash(adjustments).hash(&mut hasher);

    adjustments["orientationSteps"].as_u64().hash(&mut hasher);

    for key in GEOMETRY_KEYS {
        if let Some(val) = adjustments.get(key) {
            key.hash(&mut hasher);
            val.to_string().hash(&mut hasher);
        }
    }

    hasher.finish()
}

pub fn calculate_visual_hash(path: &str, adjustments: &serde_json::Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);

    if let Some(obj) = adjustments.as_object() {
        for (key, value) in obj {
            if GEOMETRY_KEYS.contains(&key.as_str()) {
                continue;
            }

            match key.as_str() {
                "crop" | "rotation" | "orientationSteps" | "flipHorizontal" | "flipVertical" => (),
                _ => {
                    key.hash(&mut hasher);
                    value.to_string().hash(&mut hasher);
                }
            }
        }
    }

    hasher.finish()
}

pub fn calculate_transform_hash(adjustments: &serde_json::Value) -> u64 {
    let mut hasher = DefaultHasher::new();

    let orientation_steps = adjustments["orientationSteps"].as_u64().unwrap_or(0);
    orientation_steps.hash(&mut hasher);

    let rotation = adjustments["rotation"].as_f64().unwrap_or(0.0);
    (rotation.to_bits()).hash(&mut hasher);

    let flip_h = adjustments["flipHorizontal"].as_bool().unwrap_or(false);
    flip_h.hash(&mut hasher);

    let flip_v = adjustments["flipVertical"].as_bool().unwrap_or(false);
    flip_v.hash(&mut hasher);

    calculate_effects_hash(adjustments).hash(&mut hasher);
    hash_ai_base(adjustments, &mut hasher);

    if let Some(crop_val) = adjustments.get("crop")
        && !crop_val.is_null()
    {
        crop_val.to_string().hash(&mut hasher);
    }

    for key in GEOMETRY_KEYS {
        if let Some(val) = adjustments.get(key) {
            key.hash(&mut hasher);
            val.to_string().hash(&mut hasher);
        }
    }

    if let Some(patches_val) = adjustments.get("aiPatches")
        && let Some(patches_arr) = patches_val.as_array()
    {
        patches_arr.len().hash(&mut hasher);

        for patch in patches_arr {
            if let Some(id) = patch.get("id").and_then(|v| v.as_str()) {
                id.hash(&mut hasher);
            }

            let is_visible = patch
                .get("visible")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            is_visible.hash(&mut hasher);

            if let Some(patch_data) = patch.get("patchData") {
                let color_len = patch_data
                    .get("color")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .len();
                color_len.hash(&mut hasher);

                let mask_len = patch_data
                    .get("mask")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .len();
                mask_len.hash(&mut hasher);

                // Live Clone and Heal (`retouch::cleanup`).
                for key in ["live", "sourceDx", "sourceDy"] {
                    if let Some(value) = patch_data.get(key) {
                        value.to_string().hash(&mut hasher);
                    }
                }
            } else {
                let data_len = patch
                    .get("patchDataBase64")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .len();
                data_len.hash(&mut hasher);
            }

            if let Some(sub_masks_val) = patch.get("subMasks") {
                sub_masks_val.to_string().hash(&mut hasher);
            }

            let invert = patch
                .get("invert")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            invert.hash(&mut hasher);
        }
    }

    hasher.finish()
}

/// Streams written bytes into a hasher, so large JSON is hashed without building its text.
struct HashWriter<'a, H: Hasher>(&'a mut H);

impl<H: Hasher> std::io::Write for HashWriter<'_, H> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Feeds `value`'s compact JSON into `hasher` without building the text, so embedded
/// bitmaps are hashed without being copied.
pub fn hash_json<T: serde::Serialize + ?Sized>(value: &T, hasher: &mut impl Hasher) {
    // Serializing plain data into a writer that never fails cannot fail.
    let _ = serde_json::to_writer(HashWriter(hasher), value);
}

/// In-memory render cache key; never persisted, so its value may change between builds.
pub fn calculate_full_job_hash(path: &str, adjustments: &serde_json::Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    hash_json(adjustments, &mut hasher);
    hasher.finish()
}

/// Every setting `load_base_image_from_bytes` reads in a fast decode, so caches of decoded
/// pixels (thumbnails too) can key on it; full decodes also read `removes_hot_pixels`
/// (`DecodeFingerprint`). The text is stable across builds, which on-disk cache keys rely on.
pub fn raw_decode_settings_key(settings: &AppSettings) -> String {
    format!(
        "{:?}|{:?}|{:?}|{:?}",
        settings.raw_highlight_compression,
        settings.raw_preprocessing_color_nr,
        settings.capture_sharpening,
        settings.apply_preprocessing_to_non_raws,
    )
}

/// A path alone goes stale: files are rewritten in place and raw settings change the pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeFingerprint {
    len: u64,
    modified: Option<SystemTime>,
    settings_hash: u64,
}

impl DecodeFingerprint {
    pub fn for_file(path: &Path, settings: &AppSettings) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;
        let mut hasher = DefaultHasher::new();
        raw_decode_settings_key(settings).hash(&mut hasher);
        settings.removes_hot_pixels().hash(&mut hasher);
        Some(Self {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            settings_hash: hasher.finish(),
        })
    }
}

/// The open photo warped for masks and the AI tools (`get_cached_full_warped_image`), tied to
/// the decoded photo it came from, so it never stands in for another photo with the same
/// geometry. The photo is held weakly: the cache does not keep a closed photo in memory.
pub struct WarpedImageCache {
    source: Weak<DynamicImage>,
    geometry_hash: u64,
    image: Arc<DynamicImage>,
}

impl WarpedImageCache {
    pub fn new(source: &Arc<DynamicImage>, geometry_hash: u64, image: Arc<DynamicImage>) -> Self {
        Self {
            source: Arc::downgrade(source),
            geometry_hash,
            image,
        }
    }

    /// The warped image when it was made from `source` with `geometry_hash`.
    pub fn get(&self, source: &Arc<DynamicImage>, geometry_hash: u64) -> Option<Arc<DynamicImage>> {
        (self.geometry_hash == geometry_hash && Weak::ptr_eq(&self.source, &Arc::downgrade(source)))
            .then(|| Arc::clone(&self.image))
    }
}

/// What the user is told about a decoded file each time it opens in Develop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DecodeNotice {
    /// The RAW could not be decoded, so this is the camera's embedded JPEG preview.
    EmbeddedPreview,
    /// A HEIF image with an HDR curve (PQ or HLG), shown with the curve not decoded.
    HdrHeif,
}

/// A source file decoded at full size for Develop.
#[derive(Clone)]
pub struct DecodedImage {
    pub image: Arc<DynamicImage>,
    pub exif: HashMap<String, String>,
    pub notice: Option<DecodeNotice>,
}

struct DecodedEntry {
    path: String,
    fingerprint: DecodeFingerprint,
    decoded: DecodedImage,
}

pub struct DecodedImageCache {
    capacity: usize,
    items: Vec<DecodedEntry>,
}

impl DecodedImageCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            items: Vec::with_capacity(capacity),
        }
    }

    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity;
        while self.items.len() > self.capacity {
            self.items.remove(0);
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn contains(&self, path: &str, fingerprint: &DecodeFingerprint) -> bool {
        self.items
            .iter()
            .any(|e| e.path == path && e.fingerprint == *fingerprint)
    }

    pub fn get(&mut self, path: &str, fingerprint: &DecodeFingerprint) -> Option<DecodedImage> {
        let pos = self.items.iter().position(|e| e.path == path)?;
        let entry = self.items.remove(pos);
        if entry.fingerprint != *fingerprint {
            return None;
        }
        let result = entry.decoded.clone();
        self.items.push(entry);
        Some(result)
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn insert(&mut self, path: String, fingerprint: DecodeFingerprint, decoded: DecodedImage) {
        if let Some(pos) = self.items.iter().position(|e| e.path == path) {
            self.items.remove(pos);
        } else if self.items.len() >= self.capacity {
            self.items.remove(0);
        }
        self.items.push(DecodedEntry {
            path,
            fingerprint,
            decoded,
        });
    }
}

/// A photo's patched base shrunk for the Fit view's upload to the GPU, so the editor's first
/// frame needs no full-size work (`lib::prepare_preview_source`).
#[derive(Clone)]
pub struct PreparedPreview {
    /// The size of the patched base it was made from.
    pub base_size: (u32, u32),
    /// The size asked for, which the image's own can miss by a pixel.
    pub upload_size: (u32, u32),
    pub image: Arc<DynamicImage>,
}

struct PreparedEntry {
    path: String,
    source: Weak<DynamicImage>,
    patch_hash: u64,
    preview: PreparedPreview,
}

/// The prepared previews of the photos around the open one (`image_preload`), one per photo,
/// oldest first. An entry counts only for the very decode it was made from and goes when that
/// leaves `DecodedImageCache`. Edits with AI patches are never kept: those also depend on the
/// geometry.
#[derive(Default)]
pub struct PreparedPreviews(Vec<PreparedEntry>);

impl PreparedPreviews {
    pub fn get(
        &self,
        path: &str,
        source: &Arc<DynamicImage>,
        patch_hash: u64,
    ) -> Option<PreparedPreview> {
        self.0
            .iter()
            .find(|entry| {
                entry.path == path
                    && entry.patch_hash == patch_hash
                    && Weak::ptr_eq(&entry.source, &Arc::downgrade(source))
            })
            .map(|entry| entry.preview.clone())
    }

    pub fn insert(
        &mut self,
        path: &str,
        source: &Arc<DynamicImage>,
        patch_hash: u64,
        preview: PreparedPreview,
        capacity: usize,
    ) {
        self.0
            .retain(|entry| entry.path != path && entry.source.strong_count() > 0);
        self.0.push(PreparedEntry {
            path: path.to_string(),
            source: Arc::downgrade(source),
            patch_hash,
            preview,
        });
        let excess = self.0.len().saturating_sub(capacity);
        self.0.drain(..excess);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[tauri::command]
pub fn clear_image_caches(state: tauri::State<AppState>) {
    if let Ok(mut decoded_cache) = state.decoded_image_cache.lock() {
        decoded_cache.clear();
    }
    state
        .prepared_previews
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    state.editor_gpu.clear_sources();
    state.thumbnail_gpu.clear_sources();
    for preview_cache in [&state.cached_preview, &state.cached_original_preview] {
        *preview_cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    if let Ok(mut warped_cache) = state.full_warped_cache.lock() {
        *warped_cache = None;
    }
    clear_preview_stage_caches(&state);
}

pub fn clear_preview_stage_caches(state: &AppState) {
    for cache in [&state.patched_cache, &state.upload_cache] {
        *cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_job_hash_follows_path_and_every_adjustment() {
        let adjustments = serde_json::json!({ "exposure": 0.5, "masks": [{ "id": "a" }] });
        let base = calculate_full_job_hash("a.raw", &adjustments);

        assert_eq!(base, calculate_full_job_hash("a.raw", &adjustments.clone()));
        assert_ne!(base, calculate_full_job_hash("b.raw", &adjustments));
        let mut changed = adjustments.clone();
        changed["masks"][0]["id"] = serde_json::json!("b");
        assert_ne!(base, calculate_full_job_hash("a.raw", &changed));
    }

    #[test]
    fn an_empty_patch_list_is_the_same_edit_as_none() {
        let without = serde_json::json!({ "exposure": 0.5 });
        let empty = serde_json::json!({ "exposure": 0.5, "aiPatches": [] });
        let patched = serde_json::json!({ "exposure": 0.5, "aiPatches": [{ "id": "a" }] });

        assert_eq!(calculate_patch_hash(&without), calculate_patch_hash(&empty));
        assert_ne!(
            calculate_patch_hash(&without),
            calculate_patch_hash(&patched)
        );
    }

    #[test]
    fn a_prepared_preview_counts_only_for_its_own_decode_and_edit() {
        let photo = || Arc::new(DynamicImage::new_rgb8(4, 4));
        let preview = || PreparedPreview {
            base_size: (4, 4),
            upload_size: (2, 2),
            image: Arc::new(DynamicImage::new_rgb8(2, 2)),
        };
        let (a, b, c) = (photo(), photo(), photo());
        let mut prepared = PreparedPreviews::default();
        prepared.insert("a", &a, 1, preview(), 2);
        assert!(prepared.get("a", &a, 1).is_some());
        assert!(prepared.get("a", &a, 2).is_none());
        assert!(prepared.get("a?vc=1", &a, 1).is_none());
        // The same file decoded again.
        assert!(prepared.get("a", &photo(), 1).is_none());

        prepared.insert("b", &b, 1, preview(), 2);
        prepared.insert("c", &c, 1, preview(), 2);
        assert!(prepared.get("a", &a, 1).is_none());
        assert!(prepared.get("b", &b, 1).is_some());

        drop(b);
        prepared.insert("c", &c, 2, preview(), 2);
        assert_eq!(prepared.0.len(), 1);
        assert!(prepared.get("c", &c, 2).is_some());
    }

    fn fingerprint(len: u64) -> DecodeFingerprint {
        DecodeFingerprint {
            len,
            modified: None,
            settings_hash: 0,
        }
    }

    #[test]
    fn decoded_cache_drops_entries_whose_fingerprint_changed() {
        let mut cache = DecodedImageCache::new(2);
        cache.insert(
            "a.raf".to_string(),
            fingerprint(1),
            DecodedImage {
                image: Arc::new(DynamicImage::new_rgb8(1, 1)),
                exif: HashMap::new(),
                notice: Some(DecodeNotice::EmbeddedPreview),
            },
        );

        assert!(cache.contains("a.raf", &fingerprint(1)));
        assert!(
            cache
                .get("a.raf", &fingerprint(1))
                .is_some_and(|decoded| decoded.notice == Some(DecodeNotice::EmbeddedPreview))
        );
        assert!(!cache.contains("a.raf", &fingerprint(2)));
        assert!(cache.get("a.raf", &fingerprint(2)).is_none());
        assert!(!cache.contains("a.raf", &fingerprint(1)));
    }

    #[test]
    fn warped_cache_answers_only_for_its_own_photo_and_geometry() {
        let photo = Arc::new(DynamicImage::new_rgb8(2, 2));
        let warped = Arc::new(DynamicImage::new_rgb8(2, 2));
        let cache = WarpedImageCache::new(&photo, 7, Arc::clone(&warped));

        assert!(
            cache
                .get(&photo, 7)
                .is_some_and(|hit| Arc::ptr_eq(&hit, &warped))
        );
        assert!(cache.get(&photo, 8).is_none());
        // Another photo with the same pixels and geometry: a shot of the same scene.
        let next_photo = Arc::new(DynamicImage::new_rgb8(2, 2));
        assert!(cache.get(&next_photo, 7).is_none());
    }

    #[test]
    fn decode_fingerprint_tracks_raw_preprocessing_settings() {
        let path = std::env::temp_dir().join("thisisraw-decode-fingerprint-test");
        std::fs::write(&path, b"x").unwrap();
        let settings = AppSettings::default();
        let changed = AppSettings {
            capture_sharpening: Some(40.0),
            ..AppSettings::default()
        };

        let base = DecodeFingerprint::for_file(&path, &settings);
        assert!(base.is_some());
        assert_eq!(base, DecodeFingerprint::for_file(&path, &settings));
        assert_ne!(base, DecodeFingerprint::for_file(&path, &changed));
        let _ = std::fs::remove_file(&path);
    }
}
