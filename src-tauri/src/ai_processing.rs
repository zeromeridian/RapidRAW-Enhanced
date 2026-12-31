use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use image::imageops::{self, FilterType};
use image::{
    DynamicImage, GenericImageView, GrayImage, ImageBuffer, Luma, Rgb32FImage, RgbImage, Rgba,
    RgbaImage,
};
use ndarray::{Array, Array4, ArrayViewD, IxDyn, s};
use once_cell::sync::OnceCell;
use ort::editor::{Graph, Model, Node, ONNX_DOMAIN, Opset};
use ort::environment::Environment;
use ort::ep::{CPU, ExecutionProviderDispatch};
use ort::memory::Allocator;
use ort::session::builder::AutoDevicePolicy;
use ort::session::{OutputSelector, RunOptions, Session};
use ort::value::{
    Outlet, Shape, SymbolicDimensions, Tensor, TensorElementType, TensorRef, ValueType,
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Emitter;
use tokenizers::Tokenizer;
use tokio::sync::Mutex as TokioMutex;

const ENCODER_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/sam_vit_b_01ec64_encoder.onnx?download=true";
const DECODER_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/sam_vit_b_01ec64_decoder.onnx?download=true";
const ENCODER_FILENAME: &str = "sam_vit_b_01ec64_encoder.onnx";
const DECODER_FILENAME: &str = "sam_vit_b_01ec64_decoder.onnx";
const SAM_INPUT_SIZE: u32 = 1024;
const ENCODER_SHA256: &str = "16ab73d9c824886f0de2938c19df22fb9ec3deebfd0de58e65177e479213d7d1";
const DECODER_SHA256: &str = "85d0d672cf5b7fe763edcde429e5533e62f674af4b15c7d688b7673b0ef00bf7";

const BIREFNET_FP16_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/birefnet_general_lite_fp16.onnx?download=true";
const BIREFNET_FP16_FILENAME: &str = "birefnet_general_lite_fp16.onnx";
const BIREFNET_FP16_SHA256: &str =
    "3b72cb3c2138605ced0a4b271e8d13d3b3ca2483cf1665b098b6851767420fa1";
const BIREFNET_FP32_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/birefnet_general_lite.onnx?download=true";
const BIREFNET_FP32_FILENAME: &str = "birefnet_general_lite.onnx";
const BIREFNET_FP32_SHA256: &str =
    "5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333";
const BIREFNET_INPUT_SIZE: u32 = 1024;
const BIREFNET_ZOOM_MIN_IOU: f32 = 0.75;
/// How closely a new Foreground mask follows the photo's colour edges, as Sky (Plan item 126).
const BIREFNET_REFINE_EPS: f32 = 0.001;
/// How far the photo fit may move BiRefNet's outline: two cells of its mask, as
/// [`SAM_OUTLINE_TOLERANCE`] is for SAM.
const BIREFNET_OUTLINE_TOLERANCE: f32 = 2.0 / BIREFNET_INPUT_SIZE as f32;

const ZOOM_MARGIN: f32 = 0.15;
const ZOOM_MAX_FRACTION: f32 = 0.6;
const ZOOM_MIN_SIDE: f32 = 1024.0;
const ZOOM_FEATHER: f32 = 0.1;

const ESAM3_IMAGE_ENCODER_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/efficientsam3_ev_m_image_encoder.onnx?download=true";
const ESAM3_IMAGE_ENCODER_FILENAME: &str = "efficientsam3_ev_m_image_encoder.onnx";
const ESAM3_IMAGE_ENCODER_SHA256: &str =
    "2ed08306579138120dbf9f1110fd31784d1c20fe1b67fa2187a0a2a6d7c82729";
const ESAM3_DECODER_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/efficientsam3_ev_m_decoder.onnx?download=true";
const ESAM3_DECODER_FILENAME: &str = "efficientsam3_ev_m_decoder.onnx";
const ESAM3_DECODER_SHA256: &str =
    "16accc22a07ee99c73ef8a14e286ec567f94c116e0d8efa1a3a6c0bc9a2596a8";
const ESAM3_TEXT_ENCODER_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/efficientsam3_ev_m_text_encoder.onnx?download=true";
const ESAM3_TEXT_ENCODER_FILENAME: &str = "efficientsam3_ev_m_text_encoder.onnx";
const ESAM3_TEXT_ENCODER_SHA256: &str =
    "3065ea6116f21f6e22bc70a0c041e5da9ae05fdec7b48df953394f5657609590";
const ESAM3_SKY_PROMPT_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/efficientsam3_sky_prompt.bin?download=true";
const ESAM3_SKY_PROMPT_FILENAME: &str = "efficientsam3_sky_prompt.bin";
const ESAM3_SKY_PROMPT_SHA256: &str =
    "b8dc43661db640f2e3881466252d154906d90896eb3ed9dbc747bec87a97d180";
const ESAM3_INPUT_SIZE: u32 = 1008;
const ESAM3_INPUT_PADDING: u32 = 30;
const ESAM3_PROMPT_TOKENS: usize = 16;
const ESAM3_EMBED_DIM: usize = 256;
const ESAM3_EXEMPLAR_SLOTS: usize = 8;
pub const ESAM3_SKY_SCORE_THRESHOLD: f32 = 0.6;
pub const ESAM3_TEXT_SCORE_THRESHOLD: f32 = 0.3;
/// Once the best query passes the caller's threshold, weaker queries down to
/// this score are merged too. The model can split one region at a hard
/// contrast edge (a bright band under dark clouds) and score the parts
/// differently. Deliberate deviation from upstream RapidRAW, which merges only
/// queries above the threshold; see "Deliberate fork deviations" in
/// docs/UPSTREAM_FEATURE_GAP.md before changing it.
const ESAM3_SUPPORT_SCORE_THRESHOLD: f32 = 0.3;
const ESAM3_MASK_LOW: f32 = 0.3;
const ESAM3_MASK_HIGH: f32 = 0.7;
/// The long side Sky, Text and Foreground masks are fitted to the photo's colour edges at. The
/// fit's radius spans `PHOTO_FIT_RADIUS × long side / this` photo pixels, so 1024 (before
/// `1.132.0`) left a wide soft border on large photos (Plan items 41 and 126).
const PHOTO_FIT_SIZE: u32 = 2048;
const PHOTO_FIT_RADIUS: usize = 16;
pub const ESAM3_SKY_REFINE_EPS: f32 = 0.001;
pub const ESAM3_TEXT_REFINE_EPS: f32 = 0.01;
const ESAM3_ZOOM_MIN_IOU: f32 = 0.3;
/// How closely a Subject mask follows the photo's edges: lower snaps harder to strong edges
/// and leaves soft ones soft. 0.01 with a blur first before `1.132.0` (Plan item 41).
const SAM_REFINE_EPS: f32 = 0.001;
/// How far the photo fit may move SAM's outline, as a share of the long side SAM saw (the
/// photo, or the close-up): two cells of its 256-cell mask, about how far that outline errs.
const SAM_OUTLINE_TOLERANCE: f32 = 2.0 / 256.0;
/// How closely a close-up Subject mask must agree with the first pass to replace it.
const SAM_CLOSE_UP_MIN_IOU: f32 = 0.3;

/// Model files replaced by EfficientSAM3 and BiRefNet, removed once a
/// replacement has downloaded.
const RETIRED_FOREGROUND_FILES: &[&str] = &["u2net.onnx"];
const RETIRED_SKY_FILES: &[&str] = &["skyseg_u2net.onnx", "skyseg-u2net.onnx"];

const CLIP_MODEL_URL: &str =
    "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/clip_model.onnx?download=true";
const CLIP_MODEL_FILENAME: &str = "clip_model.onnx";
const CLIP_TOKENIZER_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/clip_tokenizer.json?download=true";
const CLIP_TOKENIZER_FILENAME: &str = "clip_tokenizer.json";
const CLIP_MODEL_SHA256: &str = "57879bb1c23cdeb350d23569dd251ed4b740a96d747c529e94a2bb8040ac5d00";

const DENOISE_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/nind_denoise_utnet_684.onnx?download=true";
const DENOISE_FILENAME: &str = "nind_denoise_utnet_684.onnx";
const DENOISE_SHA256: &str = "ee3586279d514df557ff3f7dec6df37fafc51ba5d3a3435b2cc9ac2d9017e7fe";

const UPSCALE_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/2xBHI_small_span_rapidraw.onnx?download=true";
const UPSCALE_FILENAME: &str = "2xBHI_small_span_rapidraw.onnx";
const UPSCALE_SHA256: &str = "9d3a51deab2518cde257048180070b078840f2aa32326b8bf0e86f15f2a689a0";
/// The model's symbolic spatial input dimensions, fixed to the tile size so
/// CoreML can compile it instead of falling back to the CPU.
const UPSCALE_SPATIAL_DIMS: [&str; 2] = ["h", "w"];

const LAMA_URL: &str =
    "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/lama_fp16.onnx?download=true";
const LAMA_FILENAME: &str = "lama_fp16.onnx";
const LAMA_SHA256: &str = "2d6be6277c400d6f1b91819737f7c3da935e5c63d1b521d393be1196a2bfa82c";

const DEPTH_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/depth_anything_v2_vits.onnx?download=true";
const DEPTH_FILENAME: &str = "depth_anything_v2_vits.onnx";
const DEPTH_INPUT_SIZE: u32 = 518;
const DEPTH_SHA256: &str = "d2b11a11c1d4a12b47608fa65a17ee9a4c605b55ee1730c8e3b526304f2562be";

const NORMAL_URL: &str = "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/moge-2-vits-normal-onnx.onnx?download=true";
const NORMAL_FILENAME: &str = "moge-2-vits-normal-onnx.onnx";
const NORMAL_MAX_SIZE: u32 = 768;
const NORMAL_NUM_TOKENS: i64 = 2500;
const NORMAL_SHA256: &str = "24eacb5dc7a2c54c7bc98f7de085ffbed79ad006ea5b664c2c2cdc02ff3a52f0";

type SharedSession = Arc<Mutex<Session>>;

const GPU_IDLE: u8 = 0;
const GPU_ACTIVE: u8 = 1;
const GPU_FAILED: u8 = 2;
const GPU_DISABLED: u8 = 3;

static GPU_STATUS: AtomicU8 = AtomicU8::new(GPU_IDLE);

struct ModelAsset {
    filename: &'static str,
    url: &'static str,
    sha256: Option<&'static str>,
    name: &'static str,
}

const SAM_ENCODER_ASSET: ModelAsset = ModelAsset {
    filename: ENCODER_FILENAME,
    url: ENCODER_URL,
    sha256: Some(ENCODER_SHA256),
    name: "SAM Encoder",
};
const SAM_DECODER_ASSET: ModelAsset = ModelAsset {
    filename: DECODER_FILENAME,
    url: DECODER_URL,
    sha256: Some(DECODER_SHA256),
    name: "SAM Decoder",
};
const BIREFNET_FP16_ASSET: ModelAsset = ModelAsset {
    filename: BIREFNET_FP16_FILENAME,
    url: BIREFNET_FP16_URL,
    sha256: Some(BIREFNET_FP16_SHA256),
    name: "Foreground Model",
};
const BIREFNET_FP32_ASSET: ModelAsset = ModelAsset {
    filename: BIREFNET_FP32_FILENAME,
    url: BIREFNET_FP32_URL,
    sha256: Some(BIREFNET_FP32_SHA256),
    name: "Foreground Model",
};
const ESAM3_IMAGE_ENCODER_ASSET: ModelAsset = ModelAsset {
    filename: ESAM3_IMAGE_ENCODER_FILENAME,
    url: ESAM3_IMAGE_ENCODER_URL,
    sha256: Some(ESAM3_IMAGE_ENCODER_SHA256),
    name: "EfficientSAM3 Encoder",
};
const ESAM3_DECODER_ASSET: ModelAsset = ModelAsset {
    filename: ESAM3_DECODER_FILENAME,
    url: ESAM3_DECODER_URL,
    sha256: Some(ESAM3_DECODER_SHA256),
    name: "EfficientSAM3 Decoder",
};
const ESAM3_TEXT_ENCODER_ASSET: ModelAsset = ModelAsset {
    filename: ESAM3_TEXT_ENCODER_FILENAME,
    url: ESAM3_TEXT_ENCODER_URL,
    sha256: Some(ESAM3_TEXT_ENCODER_SHA256),
    name: "EfficientSAM3 Text Encoder",
};
const ESAM3_SKY_PROMPT_ASSET: ModelAsset = ModelAsset {
    filename: ESAM3_SKY_PROMPT_FILENAME,
    url: ESAM3_SKY_PROMPT_URL,
    sha256: Some(ESAM3_SKY_PROMPT_SHA256),
    name: "Sky Prompt",
};
const DEPTH_ASSET: ModelAsset = ModelAsset {
    filename: DEPTH_FILENAME,
    url: DEPTH_URL,
    sha256: Some(DEPTH_SHA256),
    name: "Depth Model",
};
const CLIP_MODEL_ASSET: ModelAsset = ModelAsset {
    filename: CLIP_MODEL_FILENAME,
    url: CLIP_MODEL_URL,
    sha256: Some(CLIP_MODEL_SHA256),
    name: "CLIP Model",
};
const CLIP_TOKENIZER_ASSET: ModelAsset = ModelAsset {
    filename: CLIP_TOKENIZER_FILENAME,
    url: CLIP_TOKENIZER_URL,
    sha256: None,
    name: "CLIP Tokenizer",
};
const DENOISE_ASSET: ModelAsset = ModelAsset {
    filename: DENOISE_FILENAME,
    url: DENOISE_URL,
    sha256: Some(DENOISE_SHA256),
    name: "NIND Denoise Model",
};
const UPSCALE_ASSET: ModelAsset = ModelAsset {
    filename: UPSCALE_FILENAME,
    url: UPSCALE_URL,
    sha256: Some(UPSCALE_SHA256),
    name: "Super Resolution Model",
};
const LAMA_ASSET: ModelAsset = ModelAsset {
    filename: LAMA_FILENAME,
    url: LAMA_URL,
    sha256: Some(LAMA_SHA256),
    name: "Inpainting Model",
};
const NORMAL_ASSET: ModelAsset = ModelAsset {
    filename: NORMAL_FILENAME,
    url: NORMAL_URL,
    sha256: Some(NORMAL_SHA256),
    name: "Normal Model",
};

/// Every file the models folder holds, moved along when the folder changes
/// (`models_location::move_models_folder`).
pub const MODEL_FILENAMES: &[&str] = &[
    ENCODER_FILENAME,
    DECODER_FILENAME,
    BIREFNET_FP16_FILENAME,
    BIREFNET_FP32_FILENAME,
    ESAM3_IMAGE_ENCODER_FILENAME,
    ESAM3_DECODER_FILENAME,
    ESAM3_TEXT_ENCODER_FILENAME,
    ESAM3_SKY_PROMPT_FILENAME,
    DEPTH_FILENAME,
    CLIP_MODEL_FILENAME,
    CLIP_TOKENIZER_FILENAME,
    DENOISE_FILENAME,
    UPSCALE_FILENAME,
    LAMA_FILENAME,
    NORMAL_FILENAME,
];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AiMaskModel {
    Subject,
    Foreground,
    Sky,
    Text,
    Depth,
}

impl AiMaskModel {
    fn assets(self, gpu_inference: bool) -> &'static [ModelAsset] {
        match self {
            AiMaskModel::Subject => &[SAM_ENCODER_ASSET, SAM_DECODER_ASSET],
            AiMaskModel::Foreground if gpu_inference => &[BIREFNET_FP16_ASSET],
            AiMaskModel::Foreground => &[BIREFNET_FP32_ASSET],
            AiMaskModel::Sky => &[
                ESAM3_IMAGE_ENCODER_ASSET,
                ESAM3_DECODER_ASSET,
                ESAM3_SKY_PROMPT_ASSET,
            ],
            AiMaskModel::Text => &[
                ESAM3_IMAGE_ENCODER_ASSET,
                ESAM3_DECODER_ASSET,
                ESAM3_TEXT_ENCODER_ASSET,
                CLIP_TOKENIZER_ASSET,
            ],
            AiMaskModel::Depth => &[DEPTH_ASSET],
        }
    }

    fn retired_files(self) -> &'static [&'static str] {
        match self {
            AiMaskModel::Foreground => RETIRED_FOREGROUND_FILES,
            AiMaskModel::Sky => RETIRED_SKY_FILES,
            AiMaskModel::Subject | AiMaskModel::Text | AiMaskModel::Depth => &[],
        }
    }
}

pub struct Esam3Features {
    pub path_hash: String,
    pub fpn: [Array<f32, IxDyn>; 3],
    pub pos: Array<f32, IxDyn>,
}

pub struct Esam3Prompt {
    features: Array<f32, IxDyn>,
    padding: Array<f32, IxDyn>,
}

pub struct AiModels {
    models_dir: PathBuf,
    use_gpu: bool,
    downloaded: Mutex<HashSet<AiMaskModel>>,
    sam_encoder: Mutex<Option<SharedSession>>,
    sam_decoder: Mutex<Option<SharedSession>>,
    birefnet: Mutex<Option<SharedSession>>,
    esam3_image_encoder: Mutex<Option<SharedSession>>,
    esam3_decoder: Mutex<Option<SharedSession>>,
    esam3_text_encoder: Mutex<Option<SharedSession>>,
    esam3_sky_prompt: Mutex<Option<Arc<Esam3Prompt>>>,
    clip_tokenizer: Mutex<Option<Arc<Tokenizer>>>,
    depth_anything: Mutex<Option<SharedSession>>,
}

impl AiModels {
    /// The models in `models_dir`, each loaded when first used.
    pub(crate) fn new(models_dir: PathBuf, use_gpu: bool) -> Self {
        Self {
            models_dir,
            use_gpu,
            downloaded: Mutex::new(HashSet::new()),
            sam_encoder: Mutex::new(None),
            sam_decoder: Mutex::new(None),
            birefnet: Mutex::new(None),
            esam3_image_encoder: Mutex::new(None),
            esam3_decoder: Mutex::new(None),
            esam3_text_encoder: Mutex::new(None),
            esam3_sky_prompt: Mutex::new(None),
            clip_tokenizer: Mutex::new(None),
            depth_anything: Mutex::new(None),
        }
    }

    fn session(
        &self,
        slot: &Mutex<Option<SharedSession>>,
        filename: &str,
        use_gpu: bool,
    ) -> Result<SharedSession> {
        let mut slot = slot.lock().unwrap();
        if let Some(session) = slot.as_ref() {
            return Ok(Arc::clone(session));
        }
        let session = Arc::new(Mutex::new(build_session(
            &self.models_dir.join(filename),
            SessionKind::OneShot,
            self.use_gpu && use_gpu,
            None,
        )?));
        *slot = Some(Arc::clone(&session));
        Ok(session)
    }

    pub fn sam_encoder(&self) -> Result<SharedSession> {
        self.session(&self.sam_encoder, ENCODER_FILENAME, false)
    }

    pub fn sam_decoder(&self) -> Result<SharedSession> {
        self.session(&self.sam_decoder, DECODER_FILENAME, false)
    }

    fn gpu_inference(&self) -> bool {
        self.use_gpu && gpu_allowed_on_platform() && gpu_execution_provider().is_some()
    }

    pub fn birefnet(&self) -> Result<SharedSession> {
        let filename = if self.gpu_inference() {
            BIREFNET_FP16_FILENAME
        } else {
            BIREFNET_FP32_FILENAME
        };
        self.session(&self.birefnet, filename, gpu_allowed_on_platform())
    }

    pub fn esam3_image_encoder(&self) -> Result<SharedSession> {
        self.session(
            &self.esam3_image_encoder,
            ESAM3_IMAGE_ENCODER_FILENAME,
            gpu_allowed_on_platform(),
        )
    }

    pub fn esam3_decoder(&self) -> Result<SharedSession> {
        self.session(
            &self.esam3_decoder,
            ESAM3_DECODER_FILENAME,
            gpu_allowed_on_platform(),
        )
    }

    pub fn depth_anything(&self) -> Result<SharedSession> {
        self.session(&self.depth_anything, DEPTH_FILENAME, true)
    }

    pub fn esam3_sky_prompt(&self) -> Result<Arc<Esam3Prompt>> {
        self.stored_prompt(&self.esam3_sky_prompt, ESAM3_SKY_PROMPT_FILENAME)
    }

    fn stored_prompt(
        &self,
        slot: &Mutex<Option<Arc<Esam3Prompt>>>,
        filename: &str,
    ) -> Result<Arc<Esam3Prompt>> {
        let mut slot = slot.lock().unwrap();
        if let Some(prompt) = slot.as_ref() {
            return Ok(Arc::clone(prompt));
        }
        let bytes = fs::read(self.models_dir.join(filename))?;
        let values: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&chunk| f32::from_le_bytes(chunk))
            .collect();
        let feature_len = ESAM3_PROMPT_TOKENS * ESAM3_EMBED_DIM;
        if values.len() != feature_len + ESAM3_PROMPT_TOKENS {
            return Err(anyhow::anyhow!("Invalid prompt embedding {}", filename));
        }
        let prompt = Arc::new(Esam3Prompt {
            features: Array::from_shape_vec(
                IxDyn(&[ESAM3_PROMPT_TOKENS, 1, ESAM3_EMBED_DIM]),
                values[..feature_len].to_vec(),
            )?,
            padding: Array::from_shape_vec(
                IxDyn(&[1, ESAM3_PROMPT_TOKENS]),
                values[feature_len..].to_vec(),
            )?,
        });
        *slot = Some(Arc::clone(&prompt));
        Ok(prompt)
    }

    pub fn esam3_text_prompt(&self, text: &str) -> Result<Esam3Prompt> {
        let tokenizer = {
            let mut slot = self.clip_tokenizer.lock().unwrap();
            match slot.as_ref() {
                Some(tokenizer) => Arc::clone(tokenizer),
                None => {
                    let tokenizer = Arc::new(
                        Tokenizer::from_file(self.models_dir.join(CLIP_TOKENIZER_FILENAME))
                            .map_err(|e| anyhow::anyhow!(e.to_string()))?,
                    );
                    *slot = Some(Arc::clone(&tokenizer));
                    tokenizer
                }
            }
        };
        let encoding = tokenizer
            .encode(text.trim(), true)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let ids = encoding.get_ids();
        let mut tokens = Array::<i64, _>::zeros((1, ESAM3_PROMPT_TOKENS));
        let kept = ids.len().min(ESAM3_PROMPT_TOKENS);
        for (i, &id) in ids[..kept].iter().enumerate() {
            tokens[[0, i]] = id as i64;
        }
        if let Some(&end) = ids.last()
            && ids.len() > ESAM3_PROMPT_TOKENS
        {
            tokens[[0, ESAM3_PROMPT_TOKENS - 1]] = end as i64;
        }

        let session = self.session(&self.esam3_text_encoder, ESAM3_TEXT_ENCODER_FILENAME, false)?;
        let mut session = session.lock().unwrap();
        let outputs = session.run(ort::inputs!["tokens" => Tensor::from_array(tokens)?])?;
        Ok(Esam3Prompt {
            features: outputs["language_features"]
                .try_extract_array::<f32>()?
                .to_owned(),
            padding: outputs["language_padding"]
                .try_extract_array::<f32>()?
                .to_owned(),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SessionKind {
    OneShot,
    Persistent,
    /// Kept like `Persistent`, but runs only on the calling thread, so background work can lower
    /// its priority and takes one core at most.
    Background,
}

/// ONNX Runtime's process-wide environment, set up by the first session. Telemetry is off:
/// Microsoft's Windows builds of ONNX Runtime otherwise send usage data (other builds send none).
fn environment() -> ort::Result<&'static Environment> {
    static ENVIRONMENT: OnceCell<Environment> = OnceCell::new();
    ENVIRONMENT.get_or_try_init(|| ort::init().with_name("AI").with_telemetry(false).build())
}

#[cfg(target_os = "macos")]
fn gpu_execution_provider() -> Option<ExecutionProviderDispatch> {
    use ort::ep::coreml::{ComputeUnits, ModelFormat};

    Some(
        ort::ep::CoreML::default()
            .with_model_format(ModelFormat::MLProgram)
            .with_compute_units(ComputeUnits::All)
            .build()
            .error_on_failure(),
    )
}

// DirectML on Windows also needs DirectML.dll, which ThisIsRAW does not ship yet; Windows and
// Linux run AI models on the CPU.
#[cfg(not(target_os = "macos"))]
fn gpu_execution_provider() -> Option<ExecutionProviderDispatch> {
    None
}

/// Models that hang, crash, or lose accuracy under CoreML stay on the CPU on macOS.
fn gpu_allowed_on_platform() -> bool {
    !cfg!(target_os = "macos")
}

/// A change to a model's graph. The session still lists the outputs from before it, so runs name
/// the output they want ([`TileParams::output`]).
type ModelPatch = fn() -> ort::Result<Model>;

fn i64_initializer(values: &[i64]) -> ort::Result<Tensor<i64>> {
    let mut tensor = Tensor::<i64>::new(&Allocator::default(), [values.len()])?;
    tensor.extract_tensor_mut().1.copy_from_slice(values);
    Ok(tensor)
}

const DENOISE_OUTPUT: &str = "denoised";

/// Swaps the denoise model's last crop, which CoreML does not support, for the same slice.
fn denoise_crop_as_slice() -> ort::Result<Model> {
    let output_type = ValueType::Tensor {
        ty: TensorElementType::Float32,
        shape: Shape::new([1, 3, -1, -1]),
        dimension_symbols: SymbolicDimensions::empty(4),
    };

    let mut graph = Graph::new()?;
    graph.add_initializer("crop_starts", i64_initializer(&[2, 2])?, false)?;
    graph.add_initializer("crop_ends", i64_initializer(&[-2, -2])?, false)?;
    graph.add_initializer("crop_axes", i64_initializer(&[2, 3])?, false)?;
    graph.add_node(Node::new(
        "Slice",
        ONNX_DOMAIN,
        "crop_slice",
        ["conv2d_9", "crop_starts", "crop_ends", "crop_axes"],
        [DENOISE_OUTPUT],
        [],
    )?)?;
    graph.set_outputs([Outlet::new(DENOISE_OUTPUT, output_type)])?;

    let mut model = Model::new([Opset::new(ONNX_DOMAIN, 18)?])?;
    model.set_graph(graph)?;
    Ok(model)
}

fn create_session(
    model_path: &Path,
    kind: SessionKind,
    gpu_provider: Option<ExecutionProviderDispatch>,
    patch: Option<ModelPatch>,
    fixed_dims: &[(&str, i64)],
) -> ort::Result<Session> {
    let use_gpu = gpu_provider.is_some();
    let cpu_provider = CPU::default()
        .with_arena_allocator(kind != SessionKind::OneShot)
        .build();
    let providers: Vec<_> = gpu_provider.into_iter().chain([cpu_provider]).collect();

    // `ort` otherwise lets ONNX Runtime pick the processor, which would override the choice here.
    let mut builder =
        Session::builder(environment()?)?.with_auto_device(AutoDevicePolicy::PreferCPU)?;
    if use_gpu || kind == SessionKind::OneShot {
        builder = builder.with_memory_pattern(false)?;
    }
    if kind == SessionKind::Background {
        builder = builder.with_intra_threads(1)?;
    }
    for &(name, size) in fixed_dims {
        builder = builder.with_dimension_override(name, size)?;
    }
    let mut builder = builder.with_execution_providers(providers)?;
    match patch {
        Some(patch) => {
            let model = patch()?;
            let mut session = builder.edit_from_file(model_path)?;
            session.apply_model(&model)?;
            session.into_session()
        }
        None => builder.commit_from_file(model_path),
    }
}

fn build_session(
    model_path: &Path,
    kind: SessionKind,
    use_gpu: bool,
    patch: Option<ModelPatch>,
) -> Result<Session> {
    build_session_with_dims(model_path, kind, use_gpu, patch, &[])
}

/// Like `build_session`, with symbolic input dimensions fixed to the given sizes.
fn build_session_with_dims(
    model_path: &Path,
    kind: SessionKind,
    use_gpu: bool,
    patch: Option<ModelPatch>,
    fixed_dims: &[(&str, i64)],
) -> Result<Session> {
    if use_gpu
        && GPU_STATUS.load(Ordering::Acquire) < GPU_FAILED
        && let Some(gpu_provider) = gpu_execution_provider()
    {
        match create_session(model_path, kind, Some(gpu_provider), patch, fixed_dims) {
            Ok(session) => {
                let _ = GPU_STATUS.compare_exchange(
                    GPU_IDLE,
                    GPU_ACTIVE,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                return Ok(session);
            }
            Err(e) => log::warn!(
                "GPU acceleration unavailable for {}, falling back to CPU: {}",
                model_path.display(),
                e
            ),
        }
    }
    Ok(create_session(model_path, kind, None, patch, fixed_dims)?)
}

pub fn gpu_acceleration_enabled(app_handle: &tauri::AppHandle) -> bool {
    GPU_STATUS.load(Ordering::Acquire) < GPU_FAILED
        && crate::app_settings::load_settings(app_handle.clone())
            .map(|settings| settings.ai_gpu_acceleration)
            .unwrap_or(true)
}

/// The error of a model run whose output holds NaN or infinite values.
const INVALID_AI_OUTPUT: &str = "The AI model returned invalid values";

/// Marks GPU inference as failed so every session is rebuilt on the CPU.
pub fn gpu_inference<T>(result: ort::Result<T>) -> Result<T> {
    result.map_err(|e| {
        mark_gpu_failed(&e);
        e.into()
    })
}

/// After a GPU run fails (`reason`), later sessions are built on the CPU.
fn mark_gpu_failed(reason: &dyn std::fmt::Display) {
    if GPU_STATUS
        .compare_exchange(GPU_ACTIVE, GPU_FAILED, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        log::warn!("GPU inference failed, using the CPU for AI models from now on: {reason}");
    }
}

pub fn reset_ai_sessions(ai_state_mutex: &Mutex<Option<AiState>>) {
    if let Some(ai_state) = ai_state_mutex.lock().unwrap().as_mut() {
        ai_state.release_sessions();
    }
    GPU_STATUS.store(GPU_IDLE, Ordering::Release);
}

pub struct ClipModels {
    pub model: Mutex<Session>,
    pub tokenizer: Tokenizer,
    /// The CLIP embedding of every word compared with a photo so far (`tagging`). They depend on
    /// the word alone, so each is made once.
    pub word_embeddings: Mutex<HashMap<String, Vec<f32>>>,
}

impl ClipModels {
    pub fn load(model_path: &Path, tokenizer_path: &Path, use_gpu: bool) -> Result<Self> {
        Ok(Self {
            model: Mutex::new(build_session(
                model_path,
                SessionKind::Background,
                use_gpu,
                None,
            )?),
            tokenizer: Tokenizer::from_file(tokenizer_path)
                .map_err(|e| anyhow::anyhow!(e.to_string()))?,
            word_embeddings: Mutex::default(),
        })
    }
}

#[derive(Clone)]
pub struct ImageEmbeddings {
    pub path_hash: String,
    pub embeddings: Array<f32, IxDyn>,
    pub original_size: (u32, u32),
}

#[derive(Clone)]
pub struct CachedDepthMap {
    pub path_hash: String,
    pub depth_image: GrayImage,
    pub original_size: (u32, u32),
}

#[derive(Default)]
pub struct AiState {
    pub models: Option<Arc<AiModels>>,
    pub denoise_model: Option<Arc<Mutex<Session>>>,
    pub upscale_model: Option<Arc<Mutex<Session>>>,
    pub clip_models: Option<Arc<ClipModels>>,
    pub lama_model: Option<Arc<Mutex<Session>>>,
    pub normal_model: Option<Arc<Mutex<Session>>>,
    pub embeddings: Option<ImageEmbeddings>,
    pub esam3_features: Option<Arc<Esam3Features>>,
    pub depth_map: Option<CachedDepthMap>,
}

impl AiState {
    pub fn release_sessions(&mut self) {
        self.models = None;
        self.denoise_model = None;
        self.upscale_model = None;
        self.clip_models = None;
        self.lama_model = None;
        self.normal_model = None;
    }
}

/// Reads a cached AI state entry, first dropping every session once after a
/// GPU inference failure so they are rebuilt on the CPU.
fn cached_ai_state<T>(
    ai_state_mutex: &Mutex<Option<AiState>>,
    get: impl Fn(&AiState) -> Option<T>,
) -> Option<T> {
    let mut ai_state = ai_state_mutex.lock().unwrap();
    if GPU_STATUS
        .compare_exchange(
            GPU_FAILED,
            GPU_DISABLED,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
        && let Some(ai_state) = ai_state.as_mut()
    {
        ai_state.release_sessions();
    }
    ai_state.as_ref().and_then(get)
}

fn edt_1d(f: &mut [f32], v: &mut [usize], z: &mut [f32], d: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        let mut s = ((f[q] + (q * q) as f32) - (f[v[k]] + (v[k] * v[k]) as f32))
            / (2.0 * (q as f32 - v[k] as f32));
        while s <= z[k] {
            if k == 0 {
                break;
            }
            k -= 1;
            s = ((f[q] + (q * q) as f32) - (f[v[k]] + (v[k] * v[k]) as f32))
                / (2.0 * (q as f32 - v[k] as f32));
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    k = 0;
    for (q, d_q) in d[..n].iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let diff = q as f32 - v[k] as f32;
        *d_q = diff * diff + f[v[k]];
    }
    f.copy_from_slice(&d[..n]);
}

fn edt_2d(grid: &[bool], width: usize, height: usize) -> Vec<f32> {
    let area = width * height;
    let mut f = vec![0.0; area];
    for i in 0..area {
        f[i] = if grid[i] { 1e10 } else { 0.0 };
    }

    let max_dim = width.max(height);
    let mut v = vec![0; max_dim];
    let mut z = vec![0.0; max_dim + 1];
    let mut d = vec![0.0; max_dim];

    for y in 0..height {
        let start = y * width;
        let end = start + width;
        edt_1d(&mut f[start..end], &mut v, &mut z, &mut d);
    }

    let mut col = vec![0.0; height];
    for x in 0..width {
        for y in 0..height {
            col[y] = f[y * width + x];
        }
        edt_1d(&mut col, &mut v, &mut z, &mut d);
        for y in 0..height {
            f[y * width + x] = col[y];
        }
    }

    f.into_iter().map(|v| v.sqrt()).collect()
}

fn box_filter_horiz(src: &[f32], dest: &mut [f32], w: usize, r: usize) {
    dest.par_chunks_exact_mut(w)
        .zip(src.par_chunks_exact(w))
        .for_each(|(dest_row, src_row)| {
            let mut prefix = vec![0.0; w + 1];
            for x in 0..w {
                prefix[x + 1] = prefix[x] + src_row[x];
            }
            for (x, dest_val) in dest_row.iter_mut().enumerate() {
                let x_min = x.saturating_sub(r);
                let x_max = (x + r).min(w - 1);
                let count = (x_max - x_min + 1) as f32;
                *dest_val = (prefix[x_max + 1] - prefix[x_min]) / count;
            }
        });
}

fn transpose(src: &[f32], dest: &mut [f32], w: usize, h: usize) {
    dest.par_chunks_exact_mut(h)
        .enumerate()
        .for_each(|(x, dest_col)| {
            for y in 0..h {
                dest_col[y] = src[y * w + x];
            }
        });
}

fn box_filter_opt(
    src: &[f32],
    dest: &mut [f32],
    temp1: &mut [f32],
    temp2: &mut [f32],
    w: usize,
    h: usize,
    r: usize,
) {
    box_filter_horiz(src, temp1, w, r);
    transpose(temp1, temp2, w, h);
    box_filter_horiz(temp2, temp1, h, r);
    transpose(temp1, dest, h, w);
}

/// The mean of each `(2 * radius + 1)`-square box of `plane`, clipped at the edges.
pub(crate) fn box_mean(plane: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; plane.len()];
    let (mut a, mut b) = (vec![0.0f32; plane.len()], vec![0.0f32; plane.len()]);
    box_filter_opt(plane, &mut out, &mut a, &mut b, w, h, radius);
    out
}

pub fn fast_guided_filter(
    guide_hr: &GrayImage,
    mask_lr: &GrayImage,
    r: usize,
    eps: f32,
) -> GrayImage {
    let (hr_w, hr_h) = guide_hr.dimensions();
    let (lr_w, lr_h) = mask_lr.dimensions();

    let w = lr_w as usize;
    let h = lr_h as usize;
    let area = w * h;

    let guide_lr = if (lr_w, lr_h) == (hr_w, hr_h) {
        std::borrow::Cow::Borrowed(guide_hr)
    } else {
        std::borrow::Cow::Owned(imageops::resize(guide_hr, lr_w, lr_h, FilterType::Triangle))
    };

    let mut i_lr = vec![0.0; area];
    let mut p_lr = vec![0.0; area];
    let mut ip_lr = vec![0.0; area];
    let mut ii_lr = vec![0.0; area];

    let guide_lr_raw = guide_lr.as_raw();
    let mask_lr_raw = mask_lr.as_raw();

    i_lr.par_iter_mut()
        .zip(p_lr.par_iter_mut())
        .zip(ip_lr.par_iter_mut())
        .zip(ii_lr.par_iter_mut())
        .zip(guide_lr_raw.par_iter())
        .zip(mask_lr_raw.par_iter())
        .for_each(|(((((i_out, p_out), ip_out), ii_out), &g_val), &m_val)| {
            let i_val = g_val as f32 / 255.0;
            let p_val = m_val as f32 / 255.0;
            *i_out = i_val;
            *p_out = p_val;
            *ip_out = i_val * p_val;
            *ii_out = i_val * i_val;
        });

    drop(guide_lr);

    let mut temp1 = vec![0.0; area];
    let mut temp2 = vec![0.0; area];

    let box_filter = |src: Vec<f32>, temp1: &mut [f32], temp2: &mut [f32]| {
        let mut mean = vec![0.0; area];
        box_filter_opt(&src, &mut mean, temp1, temp2, w, h, r);
        mean
    };
    let mean_i = box_filter(i_lr, &mut temp1, &mut temp2);
    let mean_p = box_filter(p_lr, &mut temp1, &mut temp2);
    let mut a = box_filter(ip_lr, &mut temp1, &mut temp2);
    let mut b = box_filter(ii_lr, &mut temp1, &mut temp2);

    a.par_iter_mut()
        .zip(b.par_iter_mut())
        .zip(mean_i.par_iter())
        .zip(mean_p.par_iter())
        .for_each(|(((a_out, b_out), &m_i), &m_p)| {
            let (m_ip, m_ii) = (*a_out, *b_out);
            let cov_ip = m_ip - m_i * m_p;
            let var_i = m_ii - m_i * m_i;
            let a_val = cov_ip / (var_i + eps);
            *a_out = a_val;
            *b_out = m_p - a_val * m_i;
        });

    let (mut mean_a, mut mean_b) = (mean_i, mean_p);
    box_filter_opt(&a, &mut mean_a, &mut temp1, &mut temp2, w, h, r);
    box_filter_opt(&b, &mut mean_b, &mut temp1, &mut temp2, w, h, r);
    drop((a, b, temp1, temp2));

    let mean_a_img = ImageBuffer::<Luma<f32>, Vec<f32>>::from_raw(lr_w, lr_h, mean_a).unwrap();
    let mean_b_img = ImageBuffer::<Luma<f32>, Vec<f32>>::from_raw(lr_w, lr_h, mean_b).unwrap();

    let upscale = |img: ImageBuffer<Luma<f32>, Vec<f32>>| {
        if (lr_w, lr_h) == (hr_w, hr_h) {
            img.into_raw()
        } else {
            imageops::resize(&img, hr_w, hr_h, FilterType::Triangle).into_raw()
        }
    };
    let mean_a_hr_raw = upscale(mean_a_img);
    let mean_b_hr_raw = upscale(mean_b_img);
    let guide_hr_raw = guide_hr.as_raw();

    let mut final_mask_raw = vec![0u8; (hr_w * hr_h) as usize];

    final_mask_raw
        .par_iter_mut()
        .zip(mean_a_hr_raw.par_iter())
        .zip(mean_b_hr_raw.par_iter())
        .zip(guide_hr_raw.par_iter())
        .for_each(|(((out, &a_val), &b_val), &i_val)| {
            let i_v = i_val as f32 / 255.0;
            let q = a_val * i_v + b_val;
            *out = (q.clamp(0.0, 1.0) * 255.0).round() as u8;
        });

    GrayImage::from_raw(hr_w, hr_h, final_mask_raw).unwrap()
}

fn bilinear_sample(i: usize, scale: f32, n: usize) -> (usize, usize, f32) {
    let f = ((i as f32 + 0.5) * scale - 0.5).max(0.0);
    let i0 = (f.floor() as usize).min(n - 1);
    let i1 = (i0 + 1).min(n - 1);
    (i0, i1, (f - i0 as f32).clamp(0.0, 1.0))
}

/// A guided filter of `mask` by the colours of `guide` (the same size): per pixel the three slopes
/// and the offset that give the filtered value of a colour (0–1) there, also at a finer size.
pub(crate) fn color_guided_coefficients(
    guide: &RgbImage,
    mask: &GrayImage,
    r: usize,
    eps: f32,
) -> [Vec<f32>; 4] {
    let (w, h) = (mask.width() as usize, mask.height() as usize);
    let area = w * h;

    let guide: [Vec<f32>; 3] =
        std::array::from_fn(|c| guide.pixels().map(|p| p[c] as f32 / 255.0).collect());
    let p: Vec<f32> = mask.as_raw().iter().map(|&v| v as f32 / 255.0).collect();

    let mut temp1 = vec![0.0; area];
    let mut temp2 = vec![0.0; area];
    let mut box_filter = |src: &[f32]| {
        let mut mean = vec![0.0; area];
        box_filter_opt(src, &mut mean, &mut temp1, &mut temp2, w, h, r);
        mean
    };
    let product = |a: &[f32], b: &[f32]| -> Vec<f32> {
        a.par_iter().zip(b.par_iter()).map(|(x, y)| x * y).collect()
    };

    let mean_i = guide.each_ref().map(|c| box_filter(c));
    let mean_p = box_filter(&p);
    let mean_ip: [Vec<f32>; 3] = std::array::from_fn(|c| box_filter(&product(&guide[c], &p)));
    let mean_ii = [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)]
        .map(|(i, j)| box_filter(&product(&guide[i], &guide[j])));
    drop((guide, p));

    let coefficients: Vec<[f32; 4]> = (0..area)
        .into_par_iter()
        .map(|k| {
            let m = [mean_i[0][k], mean_i[1][k], mean_i[2][k]];
            let cov = [0, 1, 2].map(|c| mean_ip[c][k] - m[c] * mean_p[k]);
            let s00 = mean_ii[0][k] - m[0] * m[0] + eps;
            let s01 = mean_ii[1][k] - m[0] * m[1];
            let s02 = mean_ii[2][k] - m[0] * m[2];
            let s11 = mean_ii[3][k] - m[1] * m[1] + eps;
            let s12 = mean_ii[4][k] - m[1] * m[2];
            let s22 = mean_ii[5][k] - m[2] * m[2] + eps;
            let c00 = s11 * s22 - s12 * s12;
            let c01 = s02 * s12 - s01 * s22;
            let c02 = s01 * s12 - s02 * s11;
            let c11 = s00 * s22 - s02 * s02;
            let c12 = s01 * s02 - s00 * s12;
            let c22 = s00 * s11 - s01 * s01;
            let det = s00 * c00 + s01 * c01 + s02 * c02;
            let a0 = (c00 * cov[0] + c01 * cov[1] + c02 * cov[2]) / det;
            let a1 = (c01 * cov[0] + c11 * cov[1] + c12 * cov[2]) / det;
            let a2 = (c02 * cov[0] + c12 * cov[1] + c22 * cov[2]) / det;
            [a0, a1, a2, mean_p[k] - a0 * m[0] - a1 * m[1] - a2 * m[2]]
        })
        .collect();
    drop((mean_i, mean_p, mean_ip, mean_ii));

    std::array::from_fn(|i| box_filter(&coefficients.iter().map(|c| c[i]).collect::<Vec<f32>>()))
}

pub fn fast_color_guided_filter(
    guide_hr: &RgbImage,
    mask_lr: &GrayImage,
    r: usize,
    eps: f32,
) -> GrayImage {
    let (hr_w, hr_h) = guide_hr.dimensions();
    let (lr_w, lr_h) = mask_lr.dimensions();
    let (w, h) = (lr_w as usize, lr_h as usize);

    let guide_lr = imageops::resize(guide_hr, lr_w, lr_h, FilterType::Triangle);
    let mean_coefficients = color_guided_coefficients(&guide_lr, mask_lr, r, eps);
    drop(guide_lr);

    let (hr_w, hr_h) = (hr_w as usize, hr_h as usize);
    let x_samples: Vec<(usize, usize, f32)> = (0..hr_w)
        .map(|x| bilinear_sample(x, w as f32 / hr_w as f32, w))
        .collect();
    let mut final_mask_raw = vec![0u8; hr_w * hr_h];

    final_mask_raw
        .par_chunks_exact_mut(hr_w)
        .zip(guide_hr.as_raw().par_chunks_exact(hr_w * 3))
        .enumerate()
        .for_each(|(y, (out_row, guide_row))| {
            let (y0, y1, ty) = bilinear_sample(y, h as f32 / hr_h as f32, h);
            for (x, (out, pixel)) in out_row
                .iter_mut()
                .zip(guide_row.as_chunks::<3>().0)
                .enumerate()
            {
                let (x0, x1, tx) = x_samples[x];
                let sample = |values: &[f32]| {
                    let top = values[y0 * w + x0] * (1.0 - tx) + values[y0 * w + x1] * tx;
                    let bottom = values[y1 * w + x0] * (1.0 - tx) + values[y1 * w + x1] * tx;
                    top * (1.0 - ty) + bottom * ty
                };
                let q = (0..3)
                    .map(|c| sample(&mean_coefficients[c]) * pixel[c] as f32 / 255.0)
                    .sum::<f32>()
                    + sample(&mean_coefficients[3]);
                *out = (q.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        });

    GrayImage::from_raw(hr_w as u32, hr_h as u32, final_mask_raw).unwrap()
}

fn get_models_dir(app_handle: &tauri::AppHandle) -> Result<PathBuf> {
    crate::models_location::models_dir(app_handle).map_err(anyhow::Error::msg)
}

fn persist_downloaded_asset(dest: &Path, bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() {
        return Err(anyhow::anyhow!(
            "Downloaded asset for {} was empty",
            dest.display()
        ));
    }

    let parent = dest.parent().ok_or_else(|| {
        anyhow::anyhow!(
            "Cannot determine parent directory for downloaded asset {}",
            dest.display()
        )
    })?;
    fs::create_dir_all(parent)?;

    let file_name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow::anyhow!("Invalid downloaded asset path {}", dest.display()))?;
    let tmp_path = dest.with_file_name(format!(".{}.download", file_name));

    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }

    fs::rename(&tmp_path, dest).or_else(|rename_error| -> std::io::Result<()> {
        if dest.exists() {
            fs::remove_file(dest)?;
            fs::rename(&tmp_path, dest)?;
            Ok(())
        } else {
            Err(rename_error)
        }
    })?;
    Ok(())
}

async fn download_model(url: &str, dest: &Path) -> Result<()> {
    // A stalled server fails the download instead of hanging the AI feature waiting for it.
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()?;
    let response = client.get(url).send().await?.error_for_status()?;
    let bytes = response.bytes().await?;
    persist_downloaded_asset(dest, &bytes)
}

fn verify_sha256(path: &Path, expected_hash: &str) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    let hash = hasher.finalize();
    let hex_hash = hex::encode(hash);
    Ok(hex_hash == expected_hash)
}

async fn download_and_verify_model(
    app_handle: &tauri::AppHandle,
    models_dir: &Path,
    asset: &ModelAsset,
) -> Result<()> {
    let dest_path = models_dir.join(asset.filename);
    let is_valid = match asset.sha256 {
        Some(expected_hash) => verify_sha256(&dest_path, expected_hash)?,
        None => dest_path.exists(),
    };

    if !is_valid {
        if dest_path.exists() {
            println!("Model {} has incorrect hash. Re-downloading.", asset.name);
            fs::remove_file(&dest_path)?;
        }
        let _ = app_handle.emit("ai-model-download-start", asset.name);
        let download_result = download_model(asset.url, &dest_path).await;
        let _ = app_handle.emit("ai-model-download-finish", asset.name);
        download_result?;

        if let Some(expected_hash) = asset.sha256
            && !verify_sha256(&dest_path, expected_hash)?
        {
            return Err(anyhow::anyhow!(
                "Failed to verify model {} after download. Hash mismatch.",
                asset.name
            ));
        }
    }
    Ok(())
}

fn remove_retired_model_files(models_dir: &Path, filenames: &[&str]) {
    for filename in filenames {
        let path = models_dir.join(filename);
        if path.exists()
            && let Err(e) = fs::remove_file(&path)
        {
            log::warn!("Failed to remove retired model {}: {}", path.display(), e);
        }
    }
}

pub async fn get_or_init_ai_models(
    app_handle: &tauri::AppHandle,
    ai_state_mutex: &Mutex<Option<AiState>>,
    ai_init_lock: &TokioMutex<()>,
    model: AiMaskModel,
) -> Result<Arc<AiModels>> {
    let is_downloaded = |models: &AiModels| models.downloaded.lock().unwrap().contains(&model);

    if let Some(models) = cached_ai_state(ai_state_mutex, |state| state.models.clone())
        && is_downloaded(&models)
    {
        return Ok(models);
    }

    let _guard = ai_init_lock.lock().await;

    let models = match cached_ai_state(ai_state_mutex, |state| state.models.clone()) {
        Some(models) => models,
        None => {
            crate::register_exit_handler();

            let models = Arc::new(AiModels::new(
                get_models_dir(app_handle)?,
                gpu_acceleration_enabled(app_handle),
            ));
            ai_state_mutex
                .lock()
                .unwrap()
                .get_or_insert_with(AiState::default)
                .models = Some(models.clone());
            models
        }
    };

    if !is_downloaded(&models) {
        for asset in model.assets(models.gpu_inference()) {
            download_and_verify_model(app_handle, &models.models_dir, asset).await?;
        }
        remove_retired_model_files(&models.models_dir, model.retired_files());
        models.downloaded.lock().unwrap().insert(model);
    }

    Ok(models)
}

pub async fn get_or_init_denoise_model(
    app_handle: &tauri::AppHandle,
    ai_state_mutex: &Mutex<Option<AiState>>,
    ai_init_lock: &TokioMutex<()>,
) -> Result<Arc<Mutex<Session>>> {
    if let Some(denoise_model) =
        cached_ai_state(ai_state_mutex, |state| state.denoise_model.clone())
    {
        return Ok(denoise_model);
    }

    let _guard = ai_init_lock.lock().await;

    if let Some(denoise_model) =
        cached_ai_state(ai_state_mutex, |state| state.denoise_model.clone())
    {
        return Ok(denoise_model);
    }

    let models_dir = get_models_dir(app_handle)?;
    download_and_verify_model(app_handle, &models_dir, &DENOISE_ASSET).await?;

    let model_path = models_dir.join(DENOISE_FILENAME);
    let session = build_session(
        &model_path,
        SessionKind::Persistent,
        gpu_acceleration_enabled(app_handle),
        Some(denoise_crop_as_slice),
    )?;
    let denoise_model = Arc::new(Mutex::new(session));

    crate::register_exit_handler();

    ai_state_mutex
        .lock()
        .unwrap()
        .get_or_insert_with(AiState::default)
        .denoise_model = Some(denoise_model.clone());

    Ok(denoise_model)
}

pub async fn get_or_init_upscale_model(
    app_handle: &tauri::AppHandle,
    ai_state_mutex: &Mutex<Option<AiState>>,
    ai_init_lock: &TokioMutex<()>,
) -> Result<Arc<Mutex<Session>>> {
    if let Some(upscale_model) =
        cached_ai_state(ai_state_mutex, |state| state.upscale_model.clone())
    {
        return Ok(upscale_model);
    }

    let _guard = ai_init_lock.lock().await;

    if let Some(upscale_model) =
        cached_ai_state(ai_state_mutex, |state| state.upscale_model.clone())
    {
        return Ok(upscale_model);
    }

    let models_dir = get_models_dir(app_handle)?;
    download_and_verify_model(app_handle, &models_dir, &UPSCALE_ASSET).await?;

    let tile = UPSCALE_TILE.cs as i64;
    let session = build_session_with_dims(
        &models_dir.join(UPSCALE_FILENAME),
        SessionKind::Persistent,
        gpu_acceleration_enabled(app_handle),
        None,
        &UPSCALE_SPATIAL_DIMS.map(|dim| (dim, tile)),
    )?;
    let upscale_model = Arc::new(Mutex::new(session));

    crate::register_exit_handler();

    ai_state_mutex
        .lock()
        .unwrap()
        .get_or_insert_with(AiState::default)
        .upscale_model = Some(upscale_model.clone());

    Ok(upscale_model)
}

pub async fn get_or_init_clip_models(
    app_handle: &tauri::AppHandle,
    ai_state_mutex: &Mutex<Option<AiState>>,
    ai_init_lock: &TokioMutex<()>,
) -> Result<Arc<ClipModels>> {
    if let Some(clip_models) = cached_ai_state(ai_state_mutex, |state| state.clip_models.clone()) {
        return Ok(clip_models);
    }

    let _guard = ai_init_lock.lock().await;

    if let Some(clip_models) = cached_ai_state(ai_state_mutex, |state| state.clip_models.clone()) {
        return Ok(clip_models);
    }

    let models_dir = get_models_dir(app_handle)?;

    download_and_verify_model(app_handle, &models_dir, &CLIP_MODEL_ASSET).await?;
    download_and_verify_model(app_handle, &models_dir, &CLIP_TOKENIZER_ASSET).await?;
    let clip_tokenizer_path = models_dir.join(CLIP_TOKENIZER_FILENAME);

    let clip_models = Arc::new(ClipModels::load(
        &models_dir.join(CLIP_MODEL_FILENAME),
        &clip_tokenizer_path,
        gpu_allowed_on_platform() && gpu_acceleration_enabled(app_handle),
    )?);

    crate::register_exit_handler();

    ai_state_mutex
        .lock()
        .unwrap()
        .get_or_insert_with(AiState::default)
        .clip_models = Some(clip_models.clone());

    Ok(clip_models)
}

pub async fn get_or_init_lama_model(
    app_handle: &tauri::AppHandle,
    ai_state_mutex: &Mutex<Option<AiState>>,
    ai_init_lock: &TokioMutex<()>,
) -> Result<Arc<Mutex<Session>>> {
    if let Some(lama_model) = cached_ai_state(ai_state_mutex, |state| state.lama_model.clone()) {
        return Ok(lama_model);
    }

    let _guard = ai_init_lock.lock().await;

    if let Some(lama_model) = cached_ai_state(ai_state_mutex, |state| state.lama_model.clone()) {
        return Ok(lama_model);
    }

    let models_dir = get_models_dir(app_handle)?;
    download_and_verify_model(app_handle, &models_dir, &LAMA_ASSET).await?;

    let model_path = models_dir.join(LAMA_FILENAME);
    let session = build_session(&model_path, SessionKind::OneShot, false, None)?;
    let lama_model = Arc::new(Mutex::new(session));

    crate::register_exit_handler();

    ai_state_mutex
        .lock()
        .unwrap()
        .get_or_insert_with(AiState::default)
        .lama_model = Some(lama_model.clone());

    Ok(lama_model)
}

pub async fn get_or_init_normal_model(
    app_handle: &tauri::AppHandle,
    ai_state_mutex: &Mutex<Option<AiState>>,
    ai_init_lock: &TokioMutex<()>,
) -> Result<Arc<Mutex<Session>>> {
    if let Some(normal_model) = cached_ai_state(ai_state_mutex, |state| state.normal_model.clone())
    {
        return Ok(normal_model);
    }

    let _guard = ai_init_lock.lock().await;

    if let Some(normal_model) = cached_ai_state(ai_state_mutex, |state| state.normal_model.clone())
    {
        return Ok(normal_model);
    }

    let models_dir = get_models_dir(app_handle)?;
    download_and_verify_model(app_handle, &models_dir, &NORMAL_ASSET).await?;

    let model_path = models_dir.join(NORMAL_FILENAME);
    let session = build_session(
        &model_path,
        SessionKind::OneShot,
        gpu_allowed_on_platform() && gpu_acceleration_enabled(app_handle),
        None,
    )?;
    let normal_model = Arc::new(Mutex::new(session));

    crate::register_exit_handler();

    ai_state_mutex
        .lock()
        .unwrap()
        .get_or_insert_with(AiState::default)
        .normal_model = Some(normal_model.clone());

    Ok(normal_model)
}

#[derive(Clone, Copy)]
struct TileParams {
    cs: usize,
    margin: usize,
    overlap: usize,
    /// The model output that holds the finished tile.
    output: &'static str,
}

const TILE_FASTER: TileParams = TileParams {
    cs: 504,
    margin: 8,
    overlap: 32,
    output: DENOISE_OUTPUT,
};
const TILE_BALANCED: TileParams = TileParams {
    margin: 12,
    overlap: 64,
    ..TILE_FASTER
};
const TILE_HIGHER_QUALITY: TileParams = TileParams {
    margin: 16,
    overlap: 128,
    ..TILE_FASTER
};

fn select_tile_params(quality_0_1: f32) -> TileParams {
    let q = quality_0_1.clamp(0.0, 1.0);
    if q <= 0.25 {
        TILE_FASTER
    } else if q >= 0.75 {
        TILE_HIGHER_QUALITY
    } else {
        TILE_BALANCED
    }
}

const UPSCALE_TILE: TileParams = TileParams {
    cs: 544,
    margin: 16,
    overlap: 16,
    output: "output",
};

#[inline]
fn mirror_coord(c: i32, size: i32) -> i32 {
    if c < 0 {
        (-c).min(size - 1)
    } else if c >= size {
        (2 * size - 1 - c).max(0)
    } else {
        c
    }
}

fn extract_tile_mirror(img: &Rgb32FImage, x0: i32, y0: i32, cs: usize) -> Array4<f32> {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let src = img.as_raw();
    let plane = cs * cs;
    let mut data = vec![0.0f32; 3 * plane];
    let (r, rest) = data.split_at_mut(plane);
    let (g, b) = rest.split_at_mut(plane);
    r.par_chunks_exact_mut(cs)
        .zip(g.par_chunks_exact_mut(cs))
        .zip(b.par_chunks_exact_mut(cs))
        .enumerate()
        .for_each(|(dy, ((r, g), b))| {
            let sy = mirror_coord(y0 + dy as i32, h) as usize;
            let row = &src[sy * w as usize * 3..(sy + 1) * w as usize * 3];
            for dx in 0..cs {
                let sx = mirror_coord(x0 + dx as i32, w) as usize * 3;
                r[dx] = row[sx];
                g[dx] = row[sx + 1];
                b[dx] = row[sx + 2];
            }
        });
    Array4::from_shape_vec((1, 3, cs, cs), data).expect("tile buffer matches its shape")
}

fn tile_origins(len: usize, params: TileParams) -> Vec<i32> {
    let valid = params.cs - 2 * params.margin;
    let step = (valid - params.overlap).max(1);
    let mut origins = Vec::new();
    let mut start = 0;
    loop {
        origins.push(start as i32 - params.margin as i32);
        if start + valid >= len {
            break;
        }
        start += step;
    }
    origins
}

fn tile_blend_weights(params: TileParams) -> Vec<f32> {
    let valid = params.cs - 2 * params.margin;
    let ramp = |d: usize| ((d as f32 + 0.5) / params.overlap.max(1) as f32).min(1.0);
    (0..valid)
        .map(|i| {
            let t = ramp(i).min(ramp(valid - 1 - i));
            t * t * (3.0 - 2.0 * t)
        })
        .collect()
}

/// Runs an image-to-image model over overlapping tiles and blends them. The
/// model's output is `scale` times its input; tiles are prepared on a second
/// thread while the previous one is blended in. Setting `cancelled` stops
/// the run before the next tile with an error.
fn run_tiled(
    img: &Rgb32FImage,
    session: &Mutex<Session>,
    params: TileParams,
    scale: u32,
    on_progress: &dyn Fn(f32),
    cancelled: &AtomicBool,
) -> Result<Rgb32FImage> {
    let ensure_not_cancelled = || -> Result<()> {
        if cancelled.load(Ordering::SeqCst) {
            Err(anyhow::anyhow!("Cancelled"))
        } else {
            Ok(())
        }
    };
    let s = scale as usize;
    let (width, height) = (img.width() as usize, img.height() as usize);
    let (out_w, out_h) = (width * s, height * s);
    let valid = params.cs - 2 * params.margin;
    let weights = tile_blend_weights(TileParams {
        cs: params.cs * s,
        margin: params.margin * s,
        overlap: params.overlap * s,
        ..params
    });
    let xs = tile_origins(width, params);
    let ys = tile_origins(height, params);
    let total = xs.len() * ys.len();

    let mut accumulator = vec![0.0f32; out_w * out_h * 3];
    let mut weight_sum = vec![0.0f32; out_w * out_h];
    let origins: Vec<(i32, i32)> = ys
        .iter()
        .flat_map(|&y| xs.iter().map(move |&x| (y, x)))
        .collect();

    std::thread::scope(|scope| -> Result<()> {
        let (sender, receiver) = std::sync::mpsc::sync_channel::<Result<Array4<f32>>>(1);
        let origins_ref = &origins;
        scope.spawn(move || {
            for &(y0, x0) in origins_ref {
                if cancelled.load(Ordering::SeqCst) {
                    break;
                }
                let tile = (|| -> Result<Array4<f32>> {
                    let crop = extract_tile_mirror(img, x0, y0, params.cs);
                    let t_input = Tensor::from_array(crop)?;
                    let run_options = RunOptions::new()?
                        .with_outputs(OutputSelector::no_default().with(params.output));
                    let mut sess = session.lock().unwrap();
                    let outputs =
                        gpu_inference(sess.run_with_options(ort::inputs![t_input], &run_options))?;
                    let tile = outputs[0]
                        .try_extract_array::<f32>()?
                        .as_standard_layout()
                        .into_owned()
                        .into_dimensionality::<ndarray::Ix4>()
                        .map_err(|e| anyhow::anyhow!("Unexpected output shape: {}", e))?;
                    // A GPU that returns NaN (seen on some drivers) fails the run instead
                    // of leaving black holes in the photo and the AI cache (upstream
                    // `8eba7260`); later runs use the CPU.
                    if tile.iter().any(|v| !v.is_finite()) {
                        mark_gpu_failed(&INVALID_AI_OUTPUT);
                        anyhow::bail!(INVALID_AI_OUTPUT);
                    }
                    Ok(tile)
                })();
                let failed = tile.is_err();
                if sender.send(tile).is_err() || failed {
                    break;
                }
            }
        });

        for (i, (&(y0, x0), tile)) in origins.iter().zip(receiver).enumerate() {
            ensure_not_cancelled()?;
            on_progress(i as f32 / total as f32);
            let tile = tile?;
            let (tile_h, tile_w) = (tile.dim().2, tile.dim().3);
            if tile_h < params.cs * s || tile_w < params.cs * s {
                return Err(anyhow::anyhow!(
                    "Unexpected output tile size {:?} for a {} px input",
                    tile.dim(),
                    params.cs
                ));
            }
            let data = tile
                .as_slice()
                .ok_or_else(|| anyhow::anyhow!("Output tile is not contiguous"))?;
            let plane = tile_h * tile_w;

            let (ox, oy, om) = (x0 * scale as i32, y0 * scale as i32, params.margin * s);
            let top = oy + om as i32;
            let first = top.max(0) as usize;
            let last = (top + (valid * s) as i32).clamp(0, out_h as i32) as usize;
            if first >= last {
                continue;
            }
            accumulator[first * out_w * 3..last * out_w * 3]
                .par_chunks_exact_mut(out_w * 3)
                .zip(weight_sum[first * out_w..last * out_w].par_chunks_exact_mut(out_w))
                .enumerate()
                .for_each(|(row, (acc, wsum))| {
                    let ty = ((first + row) as i32 - top) as usize;
                    let line = (om + ty) * tile_w + om;
                    for tx in 0..valid * s {
                        let gx = ox + (om + tx) as i32;
                        if gx < 0 || gx >= out_w as i32 {
                            continue;
                        }
                        let w = weights[ty] * weights[tx];
                        let gx = gx as usize;
                        for c in 0..3 {
                            let v = data[c * plane + line + tx].clamp(0.0, 1.0);
                            acc[gx * 3 + c] += v * w;
                        }
                        wsum[gx] += w;
                    }
                });
        }
        // The tile thread stops early only when cancelled.
        ensure_not_cancelled()
    })?;

    accumulator
        .par_chunks_exact_mut(3)
        .zip(weight_sum.par_iter())
        .for_each(|(px, &w)| {
            let inv = if w > 0.0 { 1.0 / w } else { 0.0 };
            for v in px {
                *v = (*v * inv).clamp(0.0, 1.0);
            }
        });
    Rgb32FImage::from_raw(out_w as u32, out_h as u32, accumulator)
        .ok_or_else(|| anyhow::anyhow!("Tiled output does not match its dimensions"))
}

pub fn run_ai_denoise(
    rgb_img: &Rgb32FImage,
    intensity: f32,
    session: &Mutex<Session>,
    on_progress: &dyn Fn(f32),
    cancelled: &AtomicBool,
) -> Result<DynamicImage> {
    let params = select_tile_params(intensity);
    let out = run_tiled(rgb_img, session, params, 1, on_progress, cancelled)?;
    Ok(DynamicImage::ImageRgb32F(out))
}

/// Upscales by `scale` with the super resolution model; values outside 0–1
/// are clipped, so callers restore them.
pub fn run_ai_upscale(
    rgb_img: &Rgb32FImage,
    session: &Mutex<Session>,
    scale: u32,
    on_progress: &dyn Fn(f32),
    cancelled: &AtomicBool,
) -> Result<Rgb32FImage> {
    run_tiled(
        rgb_img,
        session,
        UPSCALE_TILE,
        scale,
        on_progress,
        cancelled,
    )
}

/// Box radius of the chroma smoothing in LaMa's output, in inference pixels.
const LAMA_CHROMA_RADIUS: usize = 4;
/// Regularisation of the chroma smoothing: how much luma variance a box needs before its
/// colour follows the luma detail instead of being averaged.
const LAMA_CHROMA_EPSILON: f32 = 3e-4;

/// Removes the colour noise LaMa leaves in erased areas: each channel's chroma (channel minus
/// luma) is guided-filtered with the luma as guide, so colour follows real edges and tone
/// while the speckle averages out; the luma itself is kept (upstream `4a02628a`).
fn smooth_lama_chroma(image: &mut [[f32; 3]], w: usize, h: usize) {
    let mean = |value: &dyn Fn(usize) -> f32| {
        let plane: Vec<f32> = (0..w * h).map(value).collect();
        box_mean(&plane, w, h, LAMA_CHROMA_RADIUS)
    };
    let luma: Vec<f32> = image.iter().map(|p| crate::ai_upscale::luma(p)).collect();
    let mean_luma = mean(&|i| luma[i]);
    let mean_square = mean(&|i| luma[i] * luma[i]);
    for c in 0..3 {
        let mean_chroma = mean(&|i| image[i][c] - luma[i]);
        let mean_product = mean(&|i| (image[i][c] - luma[i]) * luma[i]);
        let slope: Vec<f32> = (0..w * h)
            .map(|i| {
                let covariance = mean_product[i] - mean_chroma[i] * mean_luma[i];
                let variance = mean_square[i] - mean_luma[i] * mean_luma[i];
                covariance / (variance + LAMA_CHROMA_EPSILON)
            })
            .collect();
        let offset = mean(&|i| mean_chroma[i] - slope[i] * mean_luma[i]);
        let slope = mean(&|i| slope[i]);
        for (i, p) in image.iter_mut().enumerate() {
            p[c] = luma[i] + slope[i] * luma[i] + offset[i];
        }
    }
}

pub fn run_lama_inpainting(
    image: &DynamicImage,
    mask: &GrayImage,
    lama_session: &Mutex<Session>,
) -> Result<RgbaImage> {
    let (w, h) = image.dimensions();

    let (mut min_x, mut min_y) = (w, h);
    let (mut max_x, mut max_y) = (0u32, 0u32);
    let mut has_mask = false;

    for (x, y, p) in mask.enumerate_pixels() {
        if p[0] > 0 {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            has_mask = true;
        }
    }

    if !has_mask {
        return Ok(image.to_rgba8());
    }

    let mask_w = max_x - min_x + 1;
    let mask_h = max_y - min_y + 1;

    let pad_x = 128.max((mask_w as f32 * 1.5) as u32);
    let pad_y = 128.max((mask_h as f32 * 1.5) as u32);

    let x0 = min_x.saturating_sub(pad_x);
    let y0 = min_y.saturating_sub(pad_y);
    let x1 = (max_x + pad_x).min(w.saturating_sub(1));
    let y1 = (max_y + pad_y).min(h.saturating_sub(1));

    let crop_w = x1 - x0 + 1;
    let crop_h = y1 - y0 + 1;

    let rgba = image.to_rgba8();

    let cropped_img = imageops::crop_imm(&rgba, x0, y0, crop_w, crop_h).to_image();
    let cropped_mask = imageops::crop_imm(mask, x0, y0, crop_w, crop_h).to_image();

    let max_dim_limit: u32 = 768;
    let needs_downscale = crop_w > max_dim_limit || crop_h > max_dim_limit;

    let (fw, fh, inf_img, inf_mask) = if needs_downscale {
        let scale = max_dim_limit as f32 / crop_w.max(crop_h) as f32;

        let scaled_w = (crop_w as f32 * scale).round().max(1.0) as u32;
        let scaled_h = (crop_h as f32 * scale).round().max(1.0) as u32;

        (
            scaled_w,
            scaled_h,
            imageops::resize(&cropped_img, scaled_w, scaled_h, FilterType::Lanczos3),
            imageops::resize(&cropped_mask, scaled_w, scaled_h, FilterType::Triangle),
        )
    } else {
        (crop_w, crop_h, cropped_img.clone(), cropped_mask.clone())
    };

    let align = 64u32;
    let mut tensor_dim = fw.max(fh);
    if tensor_dim % align != 0 {
        tensor_dim += align - (tensor_dim % align);
    }
    let tensor_dim = tensor_dim.max(align) as usize;

    let mut img_tensor = Array::<f32, _>::zeros((1, 3, tensor_dim, tensor_dim));
    let mut msk_tensor = Array::<f32, _>::zeros((1, 1, tensor_dim, tensor_dim));

    for y in 0..tensor_dim {
        for x in 0..tensor_dim {
            let sx = (x as u32).min(fw.saturating_sub(1));
            let sy = (y as u32).min(fh.saturating_sub(1));

            let p = inf_img.get_pixel(sx, sy);
            let m = inf_mask.get_pixel(sx, sy)[0];

            img_tensor[[0, 0, y, x]] = p[0] as f32 / 255.0;
            img_tensor[[0, 1, y, x]] = p[1] as f32 / 255.0;
            img_tensor[[0, 2, y, x]] = p[2] as f32 / 255.0;
            msk_tensor[[0, 0, y, x]] = if m > 0 { 1.0 } else { 0.0 };
        }
    }

    let t_img = Tensor::from_array(img_tensor.into_dyn().as_standard_layout().into_owned())?;
    let t_msk = Tensor::from_array(msk_tensor.into_dyn().as_standard_layout().into_owned())?;

    let output_tensor = {
        let mut session = lama_session.lock().unwrap();
        let outputs = session.run(ort::inputs!["image" => t_img, "mask" => t_msk])?;
        outputs[0].try_extract_array::<f32>()?.to_owned()
    };

    let (iw, ih) = (fw as usize, fh as usize);
    let mut inpainted: Vec<[f32; 3]> = (0..iw * ih)
        .map(|i| {
            let (x, y) = (i % iw, i / iw);
            [0, 1, 2].map(|c| (output_tensor[[0, c, y, x]] / 255.0).clamp(0.0, 1.0))
        })
        .collect();
    smooth_lama_chroma(&mut inpainted, iw, ih);

    let mut result_inf = RgbaImage::new(fw, fh);
    for (pixel, rgb) in result_inf.pixels_mut().zip(&inpainted) {
        let [r, g, b] = rgb.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
        *pixel = Rgba([r, g, b, 255]);
    }

    let result_crop = if needs_downscale {
        imageops::resize(&result_inf, crop_w, crop_h, FilterType::Lanczos3)
    } else {
        result_inf
    };

    let mut final_image = image.to_rgba8();

    for y in 0..crop_h {
        for x in 0..crop_w {
            let m = cropped_mask.get_pixel(x, y)[0];
            if m > 0 {
                let alpha = m as f32 / 255.0;
                let p = result_crop.get_pixel(x, y);
                let gx = x0 + x;
                let gy = y0 + y;
                let orig = final_image.get_pixel(gx, gy);

                let r = (p[0] as f32 * alpha + orig[0] as f32 * (1.0 - alpha)) as u8;
                let g = (p[1] as f32 * alpha + orig[1] as f32 * (1.0 - alpha)) as u8;
                let b = (p[2] as f32 * alpha + orig[2] as f32 * (1.0 - alpha)) as u8;

                final_image.put_pixel(gx, gy, Rgba([r, g, b, 255]));
            }
        }
    }

    Ok(final_image)
}

pub fn generate_image_embeddings(
    image: &DynamicImage,
    encoder: &Mutex<Session>,
) -> Result<ImageEmbeddings> {
    let (orig_width, orig_height) = image.dimensions();

    let long_side = orig_width.max(orig_height) as f32;
    let scale = SAM_INPUT_SIZE as f32 / long_side;
    let new_width = (orig_width as f32 * scale).round() as u32;
    let new_height = (orig_height as f32 * scale).round() as u32;

    let resized_image = image.resize(new_width, new_height, FilterType::Triangle);
    let rgb_image = resized_image.into_rgb8();
    let (actual_width, actual_height) = rgb_image.dimensions();
    let raw_pixels = rgb_image.as_raw();

    let mut input_tensor: Array<u8, _> =
        Array::zeros((1, 3, SAM_INPUT_SIZE as usize, SAM_INPUT_SIZE as usize));

    let w_usize = actual_width as usize;
    for y in 0..(actual_height as usize) {
        for x in 0..w_usize {
            let idx = (y * w_usize + x) * 3;
            input_tensor[[0, 0, y, x]] = raw_pixels[idx];
            input_tensor[[0, 1, y, x]] = raw_pixels[idx + 1];
            input_tensor[[0, 2, y, x]] = raw_pixels[idx + 2];
        }
    }

    let input_tensor_dyn = input_tensor.into_dyn();
    let input_values = input_tensor_dyn.as_standard_layout();
    let input_tensor_ort = Tensor::from_array(input_values.into_owned())?;
    let mut session = encoder.lock().unwrap();
    let outputs = session.run(ort::inputs![input_tensor_ort])?;

    let embeddings = outputs[0].try_extract_array::<f32>()?.to_owned();

    Ok(ImageEmbeddings {
        path_hash: "".to_string(),
        embeddings: embeddings.into_dyn(),
        original_size: (orig_width, orig_height),
    })
}

/// Signed distance from a pixel centre to a convex quadrilateral, in pixels: negative inside,
/// positive outside (the largest distance past any edge, so the outline keeps square corners).
/// `None` when the quadrilateral has no area.
fn quad_edge_distances(corners: &[(f64, f64); 4]) -> Option<[(f64, f64, f64); 4]> {
    let doubled_area: f64 = (0..4)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    if doubled_area.abs() < 2.0 {
        return None;
    }
    let orientation = doubled_area.signum();
    let mut edges = [(0.0, 0.0, 0.0); 4];
    for (i, edge) in edges.iter_mut().enumerate() {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        if length < 1e-9 {
            return None;
        }
        // Outward unit normal (nx, ny) and offset c, so that nx * x + ny * y - c is the distance.
        let nx = orientation * (b.1 - a.1) / length;
        let ny = -orientation * (b.0 - a.0) / length;
        *edge = (nx, ny, nx * a.0 + ny * a.1);
    }
    Some(edges)
}

/// Keeps an AI subject mask inside the box the user drew (SAM treats the box only as a hint):
/// pixels inside the box are kept, and outside it the mask fades to zero over a margin of 0.5 %
/// of the box's longer side (at least 2 px), so a subject cut by the box edge ends softly without
/// reaching visibly past it (2 % before `1.132.1`; Plan item 41, owner 2026-12-04).
/// `corners` are in the mask's pixel coordinates.
fn clip_mask_to_box(mask: &mut GrayImage, corners: &[(f64, f64); 4]) {
    let Some(edges) = quad_edge_distances(corners) else {
        return;
    };
    let longer_side = (0..2)
        .map(|i| {
            let (a, b) = (corners[i], corners[i + 1]);
            (b.0 - a.0).hypot(b.1 - a.1)
        })
        .fold(0.0, f64::max);
    let margin = (longer_side * 0.005).max(2.0);
    let width = mask.width() as usize;
    if width == 0 {
        return;
    }

    mask.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let py = y as f64 + 0.5;
        for (x, value) in row.iter_mut().enumerate() {
            if *value == 0 {
                continue;
            }
            let px = x as f64 + 0.5;
            let distance = edges
                .iter()
                .map(|&(nx, ny, c)| nx * px + ny * py - c)
                .fold(f64::NEG_INFINITY, f64::max);
            if distance <= 0.0 {
                continue;
            }
            let t = (distance / margin).min(1.0);
            let keep = 1.0 - t * t * (3.0 - 2.0 * t);
            *value = (*value as f64 * keep).round() as u8;
        }
    });
}

/// The [`hold_to_outline`] band for a model outline drawn over `seen_long_side` photo pixels:
/// `tolerance` of it, 4–48 px.
fn outline_band(seen_long_side: f32, tolerance: f32) -> usize {
    (seen_long_side * tolerance).round().clamp(4.0, 48.0) as usize
}

/// Keeps a photo-fitted Subject or Foreground mask near the model's outline in `outline` (Plan
/// items 41 and 126, owner 2026-12-04): where the outline is solid for more than `band` pixels
/// around, the mask is solid, and where it is empty, empty, so texture inside the subject
/// (windows, stonework) cannot pull streaks into it while the edge still follows the photo. A soft
/// outline (hair) bounds the mask by its own lowest and highest values nearby. The limits ramp
/// over `band`, so the hold leaves no ring.
fn hold_to_outline(mask: &mut GrayImage, outline: &GrayImage, band: usize) {
    let (w, h) = (outline.width() as usize, outline.height() as usize);
    if w == 0 || h == 0 || band == 0 || mask.dimensions() != outline.dimensions() {
        return;
    }
    let (eroded, dilated) = window_min_max(outline, band);
    let (mut temp1, mut temp2) = (vec![0.0; w * h], vec![0.0; w * h]);
    let mut smooth = |limit: Vec<u8>| {
        let limit: Vec<f32> = limit.into_iter().map(f32::from).collect();
        let mut smoothed = vec![0.0; w * h];
        box_filter_opt(
            &limit,
            &mut smoothed,
            &mut temp1,
            &mut temp2,
            w,
            h,
            band / 2,
        );
        smoothed
    };
    let floor = smooth(eroded);
    let ceiling = smooth(dilated);
    mask.par_iter_mut()
        .zip(floor.par_iter().zip(ceiling.par_iter()))
        .for_each(|(value, (&low, &high))| {
            *value = (*value as f32).clamp(low, high.max(low)).round() as u8;
        });
}

/// Runs SAM on a click (all four corners equal) or on the drawn box, given by its corners in the
/// embedded image's pixels (a rotated quadrilateral when the photo is shown rotated). The box is
/// the prompt of both decoder passes and the result is clipped to it.
///
/// With `original_image` the mask is fitted to the photo's edges, and with `encoder` too a box
/// small enough to gain detail is decoded again from a close-up of it (Plan item 41, owner
/// 2026-12-04), as Foreground and Sky masks already are.
pub fn run_sam_decoder(
    decoder: &Mutex<Session>,
    encoder: Option<&Mutex<Session>>,
    embeddings: &ImageEmbeddings,
    box_corners: [(f64, f64); 4],
    original_image: Option<&DynamicImage>,
) -> Result<GrayImage> {
    let (orig_width, orig_height) = embeddings.original_size;
    let is_point = box_corners.iter().all(|&corner| corner == box_corners[0]);
    let gray_mask = decode_sam_mask(decoder, embeddings, box_corners)?;

    let mut final_mask = if let Some(img) = original_image {
        let (orig_width, orig_height) = img.dimensions();
        let guide_hr = img.to_luma8();

        let long_edge = orig_width.max(orig_height) as f32;
        let radius = (long_edge * 0.0075).clamp(8.0, 24.0);

        let mut outline =
            image::imageops::resize(&gray_mask, orig_width, orig_height, FilterType::Triangle);
        let mut seen_long_side = long_edge;
        if let Some(encoder) = encoder
            && !is_point
            && let Some((x, y, crop_width, crop_height)) =
                sam_close_up_region(&box_corners, orig_width, orig_height)
        {
            let crop = img.crop_imm(x, y, crop_width, crop_height);
            let crop_embeddings = generate_image_embeddings(&crop, encoder)?;
            let crop_corners = box_corners.map(|(px, py)| (px - x as f64, py - y as f64));
            let detail = image::imageops::resize(
                &decode_sam_mask(decoder, &crop_embeddings, crop_corners)?,
                crop_width,
                crop_height,
                FilterType::Triangle,
            );
            // A close-up that lost the subject (too little context) keeps the first result.
            if mask_iou(&outline, &detail, x, y) >= SAM_CLOSE_UP_MIN_IOU {
                imageops::replace(&mut outline, &detail, x as i64, y as i64);
                seen_long_side = crop_width.max(crop_height) as f32;
            }
        }

        // Fitted to the photo without blurring first (Plan item 41, owner: crisp only where
        // justified): the edge is as sharp or soft as the photo is there.
        let mut refined_mask =
            fast_guided_filter(&guide_hr, &outline, radius as usize, SAM_REFINE_EPS);

        for p in refined_mask.pixels_mut() {
            let v = p[0] as f32 / 255.0;
            p[0] = (((v - 0.03) / 0.94).clamp(0.0, 1.0) * 255.0).round() as u8;
        }

        hold_to_outline(
            &mut refined_mask,
            &outline,
            outline_band(seen_long_side, SAM_OUTLINE_TOLERANCE),
        );

        refined_mask
    } else {
        let feathered_mask = image::imageops::blur(&gray_mask, 2.0);
        image::imageops::resize(
            &feathered_mask,
            orig_width,
            orig_height,
            FilterType::Triangle,
        )
    };

    // Clip after the edge refinement, which could otherwise spread the mask past the box again.
    if !is_point {
        let (sx, sy) = (
            final_mask.width() as f64 / orig_width as f64,
            final_mask.height() as f64 / orig_height as f64,
        );
        clip_mask_to_box(&mut final_mask, &box_corners.map(|(x, y)| (x * sx, y * sy)));
    }

    Ok(final_mask)
}

/// The close-up a drawn box is decoded again from: the zoom crop around the box's bounds, or
/// `None` when the box already fills most of the photo.
fn sam_close_up_region(
    box_corners: &[(f64, f64); 4],
    width: u32,
    height: u32,
) -> Option<(u32, u32, u32, u32)> {
    let (min, max) = box_corners.iter().fold(
        (
            (f32::INFINITY, f32::INFINITY),
            (f32::NEG_INFINITY, f32::NEG_INFINITY),
        ),
        |(min, max), &(x, y)| {
            let (x, y) = (x as f32, y as f32);
            ((min.0.min(x), min.1.min(y)), (max.0.max(x), max.1.max(y)))
        },
    );
    zoom_crop(min, max, width, height)
}

/// SAM's mask (0 or 255) for a click or box given by its corners in the embedded image's pixels,
/// from two decoder passes: the second adds the first result's centre as a positive point and
/// the farthest background inside the box as a negative one.
fn decode_sam_mask(
    decoder: &Mutex<Session>,
    embeddings: &ImageEmbeddings,
    box_corners: [(f64, f64); 4],
) -> Result<GrayImage> {
    let (orig_width, orig_height) = embeddings.original_size;
    let long_side = orig_width.max(orig_height) as f64;
    let scale = SAM_INPUT_SIZE as f64 / long_side;

    let iters = 2;

    let box_min = box_corners
        .iter()
        .fold((f64::INFINITY, f64::INFINITY), |m, p| {
            (m.0.min(p.0), m.1.min(p.1))
        });
    let box_max = box_corners
        .iter()
        .fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |m, p| {
            (m.0.max(p.0), m.1.max(p.1))
        });
    let is_point = (box_max.0 - box_min.0).abs() < 1e-6 && (box_max.1 - box_min.1).abs() < 1e-6;
    let mut point_coords = Vec::new();
    let mut point_labels = Vec::new();
    let box_prompt = [
        ((box_min.0 * scale) as f32, (box_min.1 * scale) as f32),
        ((box_max.0 * scale) as f32, (box_max.1 * scale) as f32),
    ];

    if is_point {
        point_coords.push(box_prompt[0]);
        point_labels.push(1.0f32);
    } else {
        point_coords.extend(box_prompt);
        point_labels.push(2.0f32);
        point_labels.push(3.0f32);
    }

    let mut mask_input = Array::zeros((1, 1, 256, 256)).into_dyn();
    let mut has_mask_input = 0.0f32;

    let orig_im_size =
        Array::from_shape_vec((2,), vec![orig_height as f32, orig_width as f32])?.into_dyn();

    let mut final_mask_data: Vec<u8> = Vec::new();
    let mut final_w = 0;
    let mut final_h = 0;

    for i in 0..iters {
        let pc_len = point_coords.len();
        let pl_len = point_labels.len();

        let coords_flat: Vec<f32> = point_coords.iter().flat_map(|&(x, y)| vec![x, y]).collect();
        let coords_array = Array::from_shape_vec((1, pc_len, 2), coords_flat)?.into_dyn();
        let labels_array = Array::from_shape_vec((1, pl_len), point_labels.clone())?.into_dyn();

        let t_embeddings = Tensor::from_array(
            embeddings
                .embeddings
                .clone()
                .as_standard_layout()
                .into_owned(),
        )?;
        let t_point_coords = Tensor::from_array(coords_array.as_standard_layout().into_owned())?;
        let t_point_labels = Tensor::from_array(labels_array.as_standard_layout().into_owned())?;
        let t_mask_input =
            Tensor::from_array(mask_input.clone().as_standard_layout().into_owned())?;
        let t_has_mask = Tensor::from_array(
            Array::from_elem((1,), has_mask_input)
                .into_dyn()
                .as_standard_layout()
                .into_owned(),
        )?;
        let t_orig_im_size =
            Tensor::from_array(orig_im_size.clone().as_standard_layout().into_owned())?;

        let mask_tensor = {
            let mut session = decoder.lock().unwrap();
            let outputs = session.run(ort::inputs![
                t_embeddings,
                t_point_coords,
                t_point_labels,
                t_mask_input,
                t_has_mask,
                t_orig_im_size
            ])?;
            outputs[0].try_extract_array::<f32>()?.to_owned()
        };

        let mask_dims = mask_tensor.shape();
        let h = mask_dims[2];
        let w = mask_dims[3];
        let area = h * w;

        let mask_slice = mask_tensor.as_slice().unwrap();
        let first_mask_slice = &mask_slice[0..area];

        if i == iters - 1 {
            final_mask_data = first_mask_slice
                .iter()
                .map(|&val| if val > 0.0 { 255 } else { 0 })
                .collect();
            final_w = w;
            final_h = h;
            break;
        }

        let mut binary_mask = vec![false; area];
        let mut mask_area = 0.0;
        let mut min_x = w;
        let mut min_y = h;
        let mut max_x = 0;
        let mut max_y = 0;

        for (idx, &val) in first_mask_slice.iter().enumerate() {
            if val > 0.0 {
                binary_mask[idx] = true;
                let x = idx % w;
                let y = idx / w;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                mask_area += 1.0;
            }
        }

        if mask_area == 0.0 || min_x > max_x {
            final_mask_data = first_mask_slice
                .iter()
                .map(|&val| if val > 0.0 { 255 } else { 0 })
                .collect();
            final_w = w;
            final_h = h;
            break;
        }

        let dt_in = edt_2d(&binary_mask, w, h);
        let mut max_in = 0.0;
        let mut pos_idx = 0;
        for (idx, &v) in dt_in.iter().enumerate() {
            if v > max_in {
                max_in = v;
                pos_idx = idx;
            }
        }
        let pos_y = pos_idx / w;
        let pos_x = pos_idx % w;

        let mut rev_mask = vec![false; area];
        for (idx, is_true) in binary_mask.iter().enumerate() {
            rev_mask[idx] = !is_true;
        }
        let mut dt_out = edt_2d(&rev_mask, w, h);

        // The negative point is searched within the user's box (a click has none, so the first
        // result's bounds stand in for it), so the second pass never looks outside it.
        let (search_min, search_max) = if is_point {
            ((min_x, min_y), (max_x, max_y))
        } else {
            let to_mask = |v: f64, size: usize, orig: u32| {
                ((v * size as f64 / orig as f64).floor().max(0.0) as usize).min(size - 1)
            };
            (
                (
                    to_mask(box_min.0, w, orig_width),
                    to_mask(box_min.1, h, orig_height),
                ),
                (
                    to_mask(box_max.0, w, orig_width),
                    to_mask(box_max.1, h, orig_height),
                ),
            )
        };
        for y in 0..h {
            for x in 0..w {
                if x < search_min.0 || x > search_max.0 || y < search_min.1 || y > search_max.1 {
                    dt_out[y * w + x] = 0.0;
                }
            }
        }

        let mut max_out = 0.0;
        let mut neg_idx = 0;
        for (idx, &v) in dt_out.iter().enumerate() {
            if v > max_out {
                max_out = v;
                neg_idx = idx;
            }
        }
        let neg_y = neg_idx / w;
        let neg_x = neg_idx % w;

        point_coords.clear();
        point_labels.clear();

        point_coords.push(((pos_x as f64 * scale) as f32, (pos_y as f64 * scale) as f32));
        point_labels.push(1.0);
        // With the mask covering the whole search area there is no background to point at.
        if max_out > 0.0 {
            point_coords.push(((neg_x as f64 * scale) as f32, (neg_y as f64 * scale) as f32));
            point_labels.push(0.0);
        }
        // The user's box stays the prompt; only a click falls back to the first result's bounds.
        if is_point {
            point_coords.push(((min_x as f64 * scale) as f32, (min_y as f64 * scale) as f32));
            point_coords.push(((max_x as f64 * scale) as f32, (max_y as f64 * scale) as f32));
        } else {
            point_coords.extend(box_prompt);
        }
        point_labels.push(2.0);
        point_labels.push(3.0);

        let mut gaus_dt = vec![0.0f32; area];
        let variance = (mask_area / 4.0_f32).max(1.0_f32);
        for (idx, &is_true) in binary_mask.iter().enumerate() {
            if is_true {
                let diff = dt_in[idx] - max_in;
                gaus_dt[idx] = (-(diff * diff) / variance).exp();
            }
        }

        let mask_f32_vec: Vec<f32> = first_mask_slice
            .iter()
            .map(|&v| if v > 0.0 { 15.0 } else { -15.0 })
            .collect();

        let img_mask_f32 =
            ImageBuffer::<Luma<f32>, Vec<f32>>::from_raw(w as u32, h as u32, mask_f32_vec).unwrap();
        let img_gaus_f32 =
            ImageBuffer::<Luma<f32>, Vec<f32>>::from_raw(w as u32, h as u32, gaus_dt).unwrap();

        let resized_mask = imageops::resize(&img_mask_f32, 256, 256, FilterType::Triangle);
        let resized_gaus = imageops::resize(&img_gaus_f32, 256, 256, FilterType::Triangle);

        let rm_raw = resized_mask.as_raw();
        let rg_raw = resized_gaus.as_raw();
        let mut mask_input_flat = vec![0.0f32; 256 * 256];

        for i in 0..(256 * 256) {
            let m_val = rm_raw[i];
            let mut g_val = rg_raw[i];
            if g_val <= 0.0 {
                g_val = 1.0;
            }
            mask_input_flat[i] = m_val * g_val;
        }

        mask_input = Array::from_shape_vec((1, 1, 256, 256), mask_input_flat)
            .unwrap()
            .into_dyn();
        has_mask_input = 1.0;
    }

    GrayImage::from_raw(final_w as u32, final_h as u32, final_mask_data)
        .ok_or_else(|| anyhow::anyhow!("Failed to create mask image from raw data"))
}

fn sigmoid(value: f32) -> f32 {
    1.0 / (1.0 + (-value).exp())
}

pub fn run_esam3_image_encoder(
    image: &DynamicImage,
    encoder_session: &Mutex<Session>,
) -> Result<Esam3Features> {
    let size = ESAM3_INPUT_SIZE as usize;
    let padding = ESAM3_INPUT_PADDING as i64;
    let inner = ESAM3_INPUT_SIZE - 2 * ESAM3_INPUT_PADDING;
    let resized_rgb = image
        .resize_exact(inner, inner, FilterType::Triangle)
        .into_rgb8();

    let reflect = |i: usize| -> u32 {
        let (i, n) = (i as i64 - padding, inner as i64);
        let i = if i < 0 { -i } else { i };
        (if i >= n { 2 * n - 2 - i } else { i }) as u32
    };
    let mut input_tensor = Array4::<f32>::zeros((1, 3, size, size));
    for y in 0..size {
        let src_y = reflect(y);
        for x in 0..size {
            let pixel = resized_rgb.get_pixel(reflect(x), src_y);
            for c in 0..3 {
                input_tensor[[0, c, y, x]] = pixel[c] as f32 / 127.5 - 1.0;
            }
        }
    }

    let mut session = encoder_session.lock().unwrap();
    let outputs =
        gpu_inference(session.run(ort::inputs!["image" => Tensor::from_array(input_tensor)?]))?;
    let extract = |name: &str| -> Result<Array<f32, IxDyn>> {
        Ok(outputs[name].try_extract_array::<f32>()?.to_owned())
    };

    Ok(Esam3Features {
        path_hash: String::new(),
        fpn: [extract("fpn_0")?, extract("fpn_1")?, extract("fpn_2")?],
        pos: extract("pos_2")?,
    })
}

fn run_esam3_queries<T>(
    decoder_session: &Mutex<Session>,
    features: &Esam3Features,
    prompt: &Esam3Prompt,
    read: impl FnOnce(Vec<f32>, ArrayViewD<f32>, ArrayViewD<f32>) -> T,
) -> Result<T> {
    let exemplar_boxes = Array::<f32, _>::zeros((ESAM3_EXEMPLAR_SLOTS, 1, 4));
    let exemplar_labels = Array::<i64, _>::zeros((ESAM3_EXEMPLAR_SLOTS, 1));
    let exemplar_mask = Array::<f32, _>::ones((1, ESAM3_EXEMPLAR_SLOTS));

    let mut session = decoder_session.lock().unwrap();
    let outputs = gpu_inference(session.run(ort::inputs![
        "fpn_0" => TensorRef::from_array_view(&features.fpn[0])?,
        "fpn_1" => TensorRef::from_array_view(&features.fpn[1])?,
        "fpn_2" => TensorRef::from_array_view(&features.fpn[2])?,
        "pos_2" => TensorRef::from_array_view(&features.pos)?,
        "language_features" => TensorRef::from_array_view(&prompt.features)?,
        "language_padding" => TensorRef::from_array_view(&prompt.padding)?,
        "exemplar_boxes" => Tensor::from_array(exemplar_boxes)?,
        "exemplar_labels" => Tensor::from_array(exemplar_labels)?,
        "exemplar_mask" => Tensor::from_array(exemplar_mask)?,
    ]))?;

    let presence = outputs["presence_logit"]
        .try_extract_array::<f32>()?
        .iter()
        .next()
        .map_or(0.0, |&v| sigmoid(v));
    let scores = outputs["pred_logits"]
        .try_extract_array::<f32>()?
        .iter()
        .map(|&logit| sigmoid(logit) * presence)
        .collect();
    Ok(read(
        scores,
        outputs["pred_boxes"].try_extract_array::<f32>()?,
        outputs["pred_masks"].try_extract_array::<f32>()?,
    ))
}

/// Queries to merge into a mask: none unless the best query beats
/// `score_threshold`, then every query above the support threshold.
fn select_esam3_queries(scores: &[f32], score_threshold: f32) -> Vec<usize> {
    if !scores.iter().any(|&score| score > score_threshold) {
        return Vec::new();
    }
    let support_threshold = score_threshold.min(ESAM3_SUPPORT_SCORE_THRESHOLD);
    scores
        .iter()
        .enumerate()
        .filter(|&(_, &score)| score > support_threshold)
        .map(|(query, _)| query)
        .collect()
}

pub fn run_esam3_decoder(
    decoder_session: &Mutex<Session>,
    features: &Esam3Features,
    prompt: &Esam3Prompt,
    image: &DynamicImage,
    score_threshold: f32,
    refine_eps: f32,
) -> Result<Option<GrayImage>> {
    let (coarse_mask, mask_w, mask_h) =
        run_esam3_queries(decoder_session, features, prompt, |scores, _, masks| {
            let (mask_h, mask_w) = (masks.shape()[2], masks.shape()[3]);
            let mut coarse_mask: Option<Vec<f32>> = None;
            for query in select_esam3_queries(&scores, score_threshold) {
                let combined = coarse_mask.get_or_insert_with(|| vec![0.0; mask_h * mask_w]);
                let query_mask = masks.slice(s![0, query, .., ..]);
                for (out, &value) in combined.iter_mut().zip(query_mask.iter()) {
                    *out = out.max(sigmoid(value));
                }
            }
            (coarse_mask, mask_w, mask_h)
        })?;

    let Some(coarse_mask) = coarse_mask else {
        return Ok(None);
    };

    let coarse_mask = GrayImage::from_raw(
        mask_w as u32,
        mask_h as u32,
        coarse_mask
            .iter()
            .map(|&v| {
                let v = ((v - ESAM3_MASK_LOW) / (ESAM3_MASK_HIGH - ESAM3_MASK_LOW)).clamp(0.0, 1.0);
                (v * 255.0).round() as u8
            })
            .collect(),
    )
    .ok_or_else(|| anyhow::anyhow!("Failed to create mask from EfficientSAM3 output"))?;

    let input_mask = imageops::resize(
        &coarse_mask,
        ESAM3_INPUT_SIZE,
        ESAM3_INPUT_SIZE,
        FilterType::Triangle,
    );
    let inner = ESAM3_INPUT_SIZE - 2 * ESAM3_INPUT_PADDING;
    let image_mask = imageops::crop_imm(
        &input_mask,
        ESAM3_INPUT_PADDING,
        ESAM3_INPUT_PADDING,
        inner,
        inner,
    )
    .to_image();

    Ok(Some(fit_to_photo_colour_edges(
        image,
        &image_mask,
        refine_eps,
    )))
}

/// Fits a model's `mask` (any size, covering the whole photo) to the photo's colour edges at
/// [`PHOTO_FIT_SIZE`], so the edge is as sharp or soft as the photo is there; the result has the
/// photo's size.
fn fit_to_photo_colour_edges(image: &DynamicImage, mask: &GrayImage, eps: f32) -> GrayImage {
    let (width, height) = image.dimensions();
    let scale = (PHOTO_FIT_SIZE as f32 / width.max(height) as f32).min(1.0);
    let fit_width = ((width as f32 * scale).round() as u32).max(1);
    let fit_height = ((height as f32 * scale).round() as u32).max(1);
    let fit_mask = imageops::resize(mask, fit_width, fit_height, FilterType::Triangle);
    fast_color_guided_filter(&image.to_rgb8(), &fit_mask, PHOTO_FIT_RADIUS, eps)
}

pub fn run_esam3_zoomed_decoder(
    encoder_session: &Mutex<Session>,
    decoder_session: &Mutex<Session>,
    features: &Esam3Features,
    prompt: &Esam3Prompt,
    image: &DynamicImage,
    score_threshold: f32,
    refine_eps: f32,
) -> Result<Option<GrayImage>> {
    let Some(mut mask) = run_esam3_decoder(
        decoder_session,
        features,
        prompt,
        image,
        score_threshold,
        refine_eps,
    )?
    else {
        return Ok(None);
    };

    let (width, height) = image.dimensions();
    let grid_size = ZOOM_MIN_SIDE as u32;
    let grid = imageops::resize(&mask, grid_size, grid_size, FilterType::Triangle);
    if let Some((x, y, crop_width, crop_height)) = zoom_region(&grid, width, height) {
        let crop = image.crop_imm(x, y, crop_width, crop_height);
        let crop_features = run_esam3_image_encoder(&crop, encoder_session)?;
        if let Some(detail) = run_esam3_decoder(
            decoder_session,
            &crop_features,
            prompt,
            &crop,
            score_threshold,
            refine_eps,
        )? && mask_iou(&mask, &detail, x, y) >= ESAM3_ZOOM_MIN_IOU
        {
            blend_feathered(&mut mask, &detail, x, y);
        }
    }

    Ok(Some(mask))
}

/// A Foreground mask: BiRefNet on the photo, a close-up pass when the subject is small enough,
/// then fitted to the photo's edges (Plan item 126).
pub fn run_birefnet_model(
    image: &DynamicImage,
    birefnet_session: &Mutex<Session>,
) -> Result<GrayImage> {
    let (width, height) = image.dimensions();
    let mut session = birefnet_session.lock().unwrap();
    let coarse = run_birefnet_pass(image, &mut session)?;
    let mut outline = imageops::resize(&coarse, width, height, FilterType::Triangle);
    let mut seen_long_side = width.max(height) as f32;

    if let Some((x, y, crop_width, crop_height)) = zoom_region(&coarse, width, height) {
        let detail =
            run_birefnet_pass(&image.crop_imm(x, y, crop_width, crop_height), &mut session)?;
        let detail = imageops::resize(&detail, crop_width, crop_height, FilterType::Triangle);
        if mask_iou(&outline, &detail, x, y) >= BIREFNET_ZOOM_MIN_IOU {
            blend_feathered(&mut outline, &detail, x, y);
            seen_long_side = crop_width.max(crop_height) as f32;
        }
    }
    drop(session);

    Ok(fit_foreground_to_photo(image, &outline, seen_long_side))
}

/// Fits BiRefNet's `outline` (photo size, drawn over `seen_long_side` photo pixels) to the photo's
/// colour edges, as Sky masks are, and holds it near the outline, as Subject masks are, so new
/// Foreground masks are crisp only where the photo's edge is (Plan item 126, owner 2026-12-10).
fn fit_foreground_to_photo(
    image: &DynamicImage,
    outline: &GrayImage,
    seen_long_side: f32,
) -> GrayImage {
    let mut mask = fit_to_photo_colour_edges(image, outline, BIREFNET_REFINE_EPS);
    hold_to_outline(
        &mut mask,
        outline,
        outline_band(seen_long_side, BIREFNET_OUTLINE_TOLERANCE),
    );
    mask
}

fn mask_iou(mask: &GrayImage, detail: &GrayImage, x0: u32, y0: u32) -> f32 {
    let (mut intersection, mut union) = (0u64, 0u64);
    for (u, v, refined) in detail.enumerate_pixels() {
        let base = mask.get_pixel(x0 + u, y0 + v)[0] >= 128;
        let refined = refined[0] >= 128;
        intersection += (base && refined) as u64;
        union += (base || refined) as u64;
    }
    if union == 0 {
        0.0
    } else {
        intersection as f32 / union as f32
    }
}

fn blend_feathered(mask: &mut GrayImage, detail: &GrayImage, x0: u32, y0: u32) {
    let (width, height) = mask.dimensions();
    let (crop_width, crop_height) = detail.dimensions();
    let feather = (crop_width.min(crop_height) as f32 * ZOOM_FEATHER).max(1.0);
    let ramp = |start: u32, length: u32, extent: u32| -> Vec<f32> {
        (0..length)
            .map(|i| {
                let head = if start == 0 { f32::MAX } else { i as f32 + 0.5 };
                let tail = if start + length == extent {
                    f32::MAX
                } else {
                    (length - i) as f32 - 0.5
                };
                (head.min(tail) / feather).min(1.0)
            })
            .collect()
    };
    let weights_x = ramp(x0, crop_width, width);
    let weights_y = ramp(y0, crop_height, height);

    for (v, weight_y) in weights_y.iter().enumerate() {
        for (u, weight_x) in weights_x.iter().enumerate() {
            let weight = weight_x.min(*weight_y);
            let base = mask.get_pixel(x0 + u as u32, y0 + v as u32)[0] as f32;
            let refined = detail.get_pixel(u as u32, v as u32)[0] as f32;
            mask.put_pixel(
                x0 + u as u32,
                y0 + v as u32,
                Luma([(base + (refined - base) * weight).round() as u8]),
            );
        }
    }
}

fn zoom_region(coarse: &GrayImage, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, pixel) in coarse.enumerate_pixels() {
        if pixel[0] >= 128 {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + 1);
            max_y = max_y.max(y + 1);
        }
    }
    if min_x == u32::MAX {
        return None;
    }

    let scale_x = width as f32 / coarse.width() as f32;
    let scale_y = height as f32 / coarse.height() as f32;
    zoom_crop(
        (min_x as f32 * scale_x, min_y as f32 * scale_y),
        (max_x as f32 * scale_x, max_y as f32 * scale_y),
        width,
        height,
    )
}

/// The square crop `(x, y, width, height)` of a `width` × `height` photo centred on the area
/// from `min` to `max` (photo pixels) with `ZOOM_MARGIN` around it, at least `ZOOM_MIN_SIDE` and
/// clamped to the photo; `None` when it would span more than `ZOOM_MAX_FRACTION` of the long
/// side, where a zoomed pass adds little detail.
fn zoom_crop(
    min: (f32, f32),
    max: (f32, f32),
    width: u32,
    height: u32,
) -> Option<(u32, u32, u32, u32)> {
    let long_side = width.max(height) as f32;
    let subject_side = (max.0 - min.0).max(max.1 - min.1);
    let side = (subject_side * (1.0 + 2.0 * ZOOM_MARGIN))
        .max(ZOOM_MIN_SIDE)
        .min(long_side);
    if side > ZOOM_MAX_FRACTION * long_side {
        return None;
    }

    let place = |min: f32, max: f32, extent: u32| {
        let center = (min + max) * 0.5;
        let length = side.min(extent as f32);
        let start = (center - length * 0.5).clamp(0.0, extent as f32 - length);
        (start as u32, (length as u32).min(extent - start as u32))
    };
    let (x, crop_width) = place(min.0, max.0, width);
    let (y, crop_height) = place(min.1, max.1, height);
    Some((x, y, crop_width, crop_height))
}

fn run_birefnet_pass(image: &DynamicImage, session: &mut Session) -> Result<GrayImage> {
    let size = BIREFNET_INPUT_SIZE as usize;
    let resized_rgb = image
        .resize_exact(
            BIREFNET_INPUT_SIZE,
            BIREFNET_INPUT_SIZE,
            FilterType::Triangle,
        )
        .into_rgb8();

    let mean = [0.485, 0.456, 0.406];
    let std = [0.229, 0.224, 0.225];

    let mut input_tensor = Array4::<f32>::zeros((1, 3, size, size));
    for (x, y, pixel) in resized_rgb.enumerate_pixels() {
        for c in 0..3 {
            input_tensor[[0, c, y as usize, x as usize]] =
                (pixel[c] as f32 / 255.0 - mean[c]) / std[c];
        }
    }

    let outputs = gpu_inference(session.run(ort::inputs![Tensor::from_array(input_tensor)?]))?;
    let mask_data: Vec<u8> = outputs[0]
        .try_extract_array::<f32>()?
        .iter()
        .map(|&v| (sigmoid(v) * 255.0).round() as u8)
        .collect();

    GrayImage::from_raw(BIREFNET_INPUT_SIZE, BIREFNET_INPUT_SIZE, mask_data)
        .ok_or_else(|| anyhow::anyhow!("Failed to create mask from BiRefNet output"))
}

pub fn run_depth_anything_model(
    image: &DynamicImage,
    depth_session: &Mutex<Session>,
) -> Result<GrayImage> {
    let resized_image = image.resize(DEPTH_INPUT_SIZE, DEPTH_INPUT_SIZE, FilterType::Triangle);
    let (resized_w, resized_h) = resized_image.dimensions();
    let resized_rgb = resized_image.into_rgb8();
    let raw_pixels = resized_rgb.as_raw();

    let paste_x = ((DEPTH_INPUT_SIZE - resized_w) / 2) as usize;
    let paste_y = ((DEPTH_INPUT_SIZE - resized_h) / 2) as usize;

    let mut input_tensor: Array<f32, _> =
        Array::zeros((1, 3, DEPTH_INPUT_SIZE as usize, DEPTH_INPUT_SIZE as usize));

    let mean = [0.485, 0.456, 0.406];
    let std = [0.229, 0.224, 0.225];

    let rw = resized_w as usize;
    let rh = resized_h as usize;

    // The padding repeats the photo's edge pixels: a flat fill made the model bend the depth of
    // the rows next to it, which showed as a line along that edge of depth masks.
    for dest_y in 0..DEPTH_INPUT_SIZE as usize {
        let y = dest_y.saturating_sub(paste_y).min(rh - 1);
        for dest_x in 0..DEPTH_INPUT_SIZE as usize {
            let x = dest_x.saturating_sub(paste_x).min(rw - 1);
            let idx = (y * rw + x) * 3;

            input_tensor[[0, 0, dest_y, dest_x]] =
                (raw_pixels[idx] as f32 / 255.0 - mean[0]) / std[0];
            input_tensor[[0, 1, dest_y, dest_x]] =
                (raw_pixels[idx + 1] as f32 / 255.0 - mean[1]) / std[1];
            input_tensor[[0, 2, dest_y, dest_x]] =
                (raw_pixels[idx + 2] as f32 / 255.0 - mean[2]) / std[2];
        }
    }

    let input_tensor_dyn = input_tensor.into_dyn();
    let t_input = Tensor::from_array(input_tensor_dyn.as_standard_layout().into_owned())?;

    let mut session = depth_session.lock().unwrap();
    let outputs = gpu_inference(session.run(ort::inputs![t_input]))?;
    let output_tensor = outputs[0].try_extract_array::<f32>()?.to_owned();
    let out_slice = output_tensor.as_slice().unwrap();

    let usize_size = DEPTH_INPUT_SIZE as usize;

    let mut min_val = f32::MAX;
    let mut max_val = f32::MIN;
    for y in 0..rh {
        let src_y = y + paste_y;
        for x in 0..rw {
            let src_x = x + paste_x;
            let val = out_slice[src_y * usize_size + src_x];
            min_val = min_val.min(val);
            max_val = max_val.max(val);
        }
    }

    let range = max_val - min_val;
    let scale = if range > 1e-6 { 255.0 / range } else { 0.0 };

    let mut cropped_depth_data = Vec::with_capacity(rw * rh);

    for y in 0..rh {
        let src_y = y + paste_y;
        for x in 0..rw {
            let src_x = x + paste_x;
            let val = out_slice[src_y * usize_size + src_x];
            let pixel = if range > 1e-6 {
                ((val - min_val) * scale) as u8
            } else {
                0
            };
            cropped_depth_data.push(pixel);
        }
    }

    let depth_map = GrayImage::from_raw(resized_w, resized_h, cropped_depth_data)
        .ok_or_else(|| anyhow::anyhow!("Failed to create mask from Depth output"))?;

    Ok(depth_map)
}

/// Sliding minimum and maximum of `line` over `[i - radius, i + radius]`, clamped to the line.
fn sliding_min_max(line: &[u8], radius: usize, min_out: &mut [u8], max_out: &mut [u8]) {
    let n = line.len();
    let mut lows = std::collections::VecDeque::new();
    let mut highs = std::collections::VecDeque::new();
    for j in 0..n + radius {
        if j < n {
            while lows.back().is_some_and(|&k: &usize| line[k] >= line[j]) {
                lows.pop_back();
            }
            lows.push_back(j);
            while highs.back().is_some_and(|&k: &usize| line[k] <= line[j]) {
                highs.pop_back();
            }
            highs.push_back(j);
        }
        let Some(i) = j.checked_sub(radius) else {
            continue;
        };
        let first = i.saturating_sub(radius);
        while lows.front().is_some_and(|&k| k < first) {
            lows.pop_front();
        }
        while highs.front().is_some_and(|&k| k < first) {
            highs.pop_front();
        }
        min_out[i] = line[lows[0]];
        max_out[i] = line[highs[0]];
    }
}

/// Square-window minimum and maximum of `image`, separably.
fn window_min_max(image: &GrayImage, radius: usize) -> (Vec<u8>, Vec<u8>) {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let transpose = |src: &[u8], w: usize, h: usize| {
        let mut out = vec![0u8; w * h];
        out.par_chunks_mut(h).enumerate().for_each(|(x, column)| {
            for (y, value) in column.iter_mut().enumerate() {
                *value = src[y * w + x];
            }
        });
        out
    };
    // Minimum of `lows` and maximum of `highs` along each line of length `len`.
    let pass = |lows: &[u8], highs: &[u8], len: usize| {
        let mut min_out = vec![0u8; lows.len()];
        let mut max_out = vec![0u8; lows.len()];
        min_out
            .par_chunks_mut(len)
            .zip(max_out.par_chunks_mut(len))
            .zip(lows.par_chunks(len).zip(highs.par_chunks(len)))
            .for_each(|((min_line, max_line), (low_line, high_line))| {
                let mut unused = vec![0u8; len];
                sliding_min_max(low_line, radius, min_line, &mut unused);
                sliding_min_max(high_line, radius, &mut unused, max_line);
            });
        (min_out, max_out)
    };
    let raw = image.as_raw();
    let (row_min, row_max) = pass(raw, raw, w);
    let (col_min, col_max) = pass(&transpose(&row_min, w, h), &transpose(&row_max, w, h), h);
    (transpose(&col_min, h, w), transpose(&col_max, h, w))
}

/// Snaps depth across object edges to the nearer side. The model blurs a near/far edge into a
/// ramp several pixels wide that passes through every depth between, so a depth range in the
/// middle outlined near objects. Pixels whose window spans more than `threshold` take the
/// window's minimum or maximum, whichever is closer; smooth slopes stay below it and are kept.
pub fn snap_depth_edges(depth: &GrayImage, radius: u32, threshold: u8) -> GrayImage {
    let (lows, highs) = window_min_max(depth, radius as usize);
    let mut out = depth.clone();
    for ((value, &lo), &hi) in out.iter_mut().zip(&lows).zip(&highs) {
        if hi - lo > threshold {
            *value = if *value - lo <= hi - *value { lo } else { hi };
        }
    }
    out
}

fn build_normal_depth(points: &[f32], mask: &[f32]) -> Vec<u8> {
    let valid = |point: &[f32; 3], m: f32| {
        m >= 0.5 && point.iter().all(|v| v.is_finite()) && point[2] > 0.0
    };

    let mut depths: Vec<f32> = points
        .as_chunks::<3>()
        .0
        .iter()
        .zip(mask)
        .filter(|(point, m)| valid(point, **m))
        .map(|(point, _)| point[2])
        .collect();

    if depths.len() < 16 {
        return vec![255; mask.len()];
    }

    depths.sort_unstable_by(|a, b| a.total_cmp(b));
    let percentile = |p: f32| depths[((depths.len() - 1) as f32 * p) as usize];
    let near = percentile(0.005);
    let range = (percentile(0.995) - near).max(1e-6);

    points
        .as_chunks::<3>()
        .0
        .iter()
        .zip(mask)
        .map(|(point, m)| {
            if valid(point, *m) {
                (((point[2] - near) / range).clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                255
            }
        })
        .collect()
}

pub fn run_normal_model(
    image: &DynamicImage,
    normal_session: &Mutex<Session>,
) -> Result<RgbaImage> {
    let resized_image = if image.width().max(image.height()) > NORMAL_MAX_SIZE {
        image.resize(NORMAL_MAX_SIZE, NORMAL_MAX_SIZE, FilterType::Triangle)
    } else {
        image.clone()
    };
    let (resized_w, resized_h) = resized_image.dimensions();
    let resized_rgb = resized_image.into_rgb8();
    let raw_pixels = resized_rgb.as_raw();

    let rw = resized_w as usize;
    let rh = resized_h as usize;

    let mut input_tensor: Array<f32, _> = Array::zeros((1, 3, rh, rw));
    for y in 0..rh {
        for x in 0..rw {
            let idx = (y * rw + x) * 3;
            input_tensor[[0, 0, y, x]] = raw_pixels[idx] as f32 / 255.0;
            input_tensor[[0, 1, y, x]] = raw_pixels[idx + 1] as f32 / 255.0;
            input_tensor[[0, 2, y, x]] = raw_pixels[idx + 2] as f32 / 255.0;
        }
    }

    let t_image = Tensor::from_array(input_tensor.into_dyn())?;
    let t_num_tokens = Tensor::from_array(ndarray::arr0(NORMAL_NUM_TOKENS))?;

    let mut session = normal_session.lock().unwrap();
    let outputs = gpu_inference(session.run(ort::inputs![
        "image" => t_image,
        "num_tokens" => t_num_tokens,
    ]))?;

    let normal_tensor = outputs["normal"].try_extract_array::<f32>()?;
    let mask_tensor = outputs["mask"].try_extract_array::<f32>()?;
    let points_tensor = outputs["points"].try_extract_array::<f32>()?;

    if normal_tensor.shape() != [1, rh, rw, 3]
        || mask_tensor.shape() != [1, rh, rw]
        || points_tensor.shape() != [1, rh, rw, 3]
    {
        return Err(anyhow::anyhow!(
            "Unexpected normal model output shape: {:?} / {:?} / {:?}",
            normal_tensor.shape(),
            mask_tensor.shape(),
            points_tensor.shape()
        ));
    }

    let normals = normal_tensor.as_standard_layout();
    let normals = normals.as_slice().unwrap();
    let mask = mask_tensor.as_standard_layout();
    let mask = mask.as_slice().unwrap();
    let points = points_tensor.as_standard_layout();
    let depth = build_normal_depth(points.as_slice().unwrap(), mask);

    let pack = |v: f32| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;

    let mut normal_data = Vec::with_capacity(rw * rh * 4);
    for (n, d) in normals.as_chunks::<3>().0.iter().zip(depth) {
        let (nx, ny, nz) = (n[0], -n[1], -n[2]);
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        if len.is_finite() && len > 1e-6 {
            normal_data.extend_from_slice(&[pack(nx / len), pack(ny / len), pack(nz / len)]);
        } else {
            normal_data.extend_from_slice(&[128, 128, 255]);
        }
        normal_data.push(d);
    }

    RgbaImage::from_raw(resized_w, resized_h, normal_data)
        .ok_or_else(|| anyhow::anyhow!("Failed to create normal map from model output"))
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiSubjectMaskParameters {
    pub start_x: f64,
    pub start_y: f64,
    pub end_x: f64,
    pub end_y: f64,
    #[serde(default)]
    pub mask_data_base64: Option<String>,
    #[serde(default)]
    pub rotation: Option<f32>,
    #[serde(default)]
    pub flip_horizontal: Option<bool>,
    #[serde(default)]
    pub flip_vertical: Option<bool>,
    #[serde(default)]
    pub orientation_steps: Option<u8>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiSkyMaskParameters {
    #[serde(default)]
    pub mask_data_base64: Option<String>,
    #[serde(default)]
    pub rotation: Option<f32>,
    #[serde(default)]
    pub flip_horizontal: Option<bool>,
    #[serde(default)]
    pub flip_vertical: Option<bool>,
    #[serde(default)]
    pub orientation_steps: Option<u8>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiTextMaskParameters {
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub mask_data_base64: Option<String>,
    #[serde(default)]
    pub rotation: Option<f32>,
    #[serde(default)]
    pub flip_horizontal: Option<bool>,
    #[serde(default)]
    pub flip_vertical: Option<bool>,
    #[serde(default)]
    pub orientation_steps: Option<u8>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiForegroundMaskParameters {
    #[serde(default)]
    pub mask_data_base64: Option<String>,
    #[serde(default)]
    pub rotation: Option<f32>,
    #[serde(default)]
    pub flip_horizontal: Option<bool>,
    #[serde(default)]
    pub flip_vertical: Option<bool>,
    #[serde(default)]
    pub orientation_steps: Option<u8>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiDepthMaskParameters {
    #[serde(default)]
    pub min_depth: f32,
    #[serde(default)]
    pub max_depth: f32,
    #[serde(default)]
    pub min_fade: f32,
    #[serde(default)]
    pub max_fade: f32,
    #[serde(default)]
    pub feather: f32,
    /// Masks the depth range at full strength. Masks made before `1.41.5` lack it and keep
    /// upstream's strength scaled by nearness, so far ranges stay weak there.
    #[serde(default)]
    pub full_strength: bool,
    #[serde(default)]
    pub mask_data_base64: Option<String>,
    #[serde(default)]
    pub rotation: Option<f32>,
    #[serde(default)]
    pub flip_horizontal: Option<bool>,
    #[serde(default)]
    pub flip_vertical: Option<bool>,
    #[serde(default)]
    pub orientation_steps: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::{
        ESAM3_SKY_SCORE_THRESHOLD, ESAM3_TEXT_SCORE_THRESHOLD, clip_mask_to_box,
        fit_foreground_to_photo, hold_to_outline, sam_close_up_region, select_esam3_queries,
        sliding_min_max, smooth_lama_chroma, snap_depth_edges, window_min_max,
    };
    use image::{DynamicImage, GrayImage, RgbImage};

    /// Runs every AI model on `THISISRAW_AI_PHOTO` with the models in `THISISRAW_MODELS_DIR`. The
    /// first run records the results in `THISISRAW_AI_RESULTS`; later runs, with another ONNX
    /// Runtime (`ORT_DYLIB_PATH`) or on another processor, print how far they are from those.
    #[test]
    #[ignore = "needs the AI models and a photo"]
    fn models_match_the_recorded_results() {
        use super::*;
        let path = |name: &str| PathBuf::from(std::env::var_os(name).unwrap());
        let (dir, results) = (path("THISISRAW_MODELS_DIR"), path("THISISRAW_AI_RESULTS"));
        let use_gpu = std::env::var_os("THISISRAW_AI_CPU").is_none();
        let photo = image::open(path("THISISRAW_AI_PHOTO")).unwrap().resize(
            1200,
            1200,
            FilterType::Triangle,
        );
        let small = photo.crop_imm(300, 200, 520, 520).to_rgb32f();
        let (w, h) = photo.dimensions();
        let idle = AtomicBool::new(false);
        let models = AiModels::new(dir.clone(), use_gpu);
        let grey = |mask: GrayImage| mask.iter().map(|v| *v as f32 / 255.0).collect::<Vec<f32>>();

        let check = |name: &str, run: &dyn Fn() -> Result<Vec<f32>>| {
            let start = std::time::Instant::now();
            let output = run().unwrap_or_else(|e| panic!("{name}: {e}"));
            let seconds = start.elapsed().as_secs_f32();
            let file = results.join(format!("{name}.f32"));
            let Ok(recorded) = fs::read(&file) else {
                fs::write(&file, bytemuck::cast_slice::<f32, u8>(&output)).unwrap();
                println!("{name}: recorded, {seconds:.2} s");
                return;
            };
            let recorded: Vec<f32> = bytemuck::pod_collect_to_vec(&recorded);
            assert_eq!(recorded.len(), output.len(), "{name}");
            let differences = recorded.iter().zip(&output).map(|(a, b)| (a - b).abs());
            let worst = differences.clone().fold(0.0, f32::max);
            let mean = differences.sum::<f32>() / output.len() as f32;
            println!("{name}: worst {worst:.5}, mean {mean:.7}, {seconds:.2} s");
        };
        let session = |name: &str, gpu: bool, patch: Option<ModelPatch>, dims: &[(&str, i64)]| {
            let path = dir.join(name);
            build_session_with_dims(&path, SessionKind::Persistent, use_gpu && gpu, patch, dims)
                .map(Mutex::new)
        };

        check("subject", &|| {
            let embeddings = generate_image_embeddings(&photo, &*models.sam_encoder()?)?;
            let (x, y) = (w as f64, h as f64);
            let corners = [(0.3, 0.3), (0.7, 0.3), (0.7, 0.7), (0.3, 0.7)];
            let corners = corners.map(|(u, v)| (u * x, v * y));
            let decoder = models.sam_decoder()?;
            run_sam_decoder(&decoder, None, &embeddings, corners, Some(&photo)).map(grey)
        });
        check("foreground", &|| {
            run_birefnet_model(&photo, &*models.birefnet()?).map(grey)
        });
        check("sky", &|| {
            let features = run_esam3_image_encoder(&photo, &*models.esam3_image_encoder()?)?;
            let prompt = models.esam3_sky_prompt()?;
            let decoder = models.esam3_decoder()?;
            run_esam3_queries(&decoder, &features, &prompt, |scores, _, masks| {
                scores.into_iter().chain(masks.iter().copied()).collect()
            })
        });
        check("text", &|| {
            Ok(models
                .esam3_text_prompt("tree")?
                .features
                .iter()
                .copied()
                .collect())
        });
        check("depth", &|| {
            run_depth_anything_model(&photo, &*models.depth_anything()?).map(grey)
        });
        check("normal", &|| {
            let session = session(NORMAL_FILENAME, gpu_allowed_on_platform(), None, &[])?;
            let normal = run_normal_model(&photo, &session)?;
            Ok(normal.iter().map(|v| *v as f32 / 255.0).collect())
        });
        check("denoise", &|| {
            let session = session(DENOISE_FILENAME, true, Some(denoise_crop_as_slice), &[])?;
            Ok(run_ai_denoise(&small, 0.5, &session, &|_| {}, &idle)?
                .into_rgb32f()
                .into_raw())
        });
        check("upscale", &|| {
            let dims = UPSCALE_SPATIAL_DIMS.map(|dim| (dim, UPSCALE_TILE.cs as i64));
            let session = session(UPSCALE_FILENAME, true, None, &dims)?;
            Ok(run_ai_upscale(&small, &session, 2, &|_| {}, &idle)?.into_raw())
        });
        check("inpaint", &|| {
            let mask = GrayImage::from_fn(w, h, |x, y| {
                Luma([255 * (x.abs_diff(w / 2) < 60 && y.abs_diff(h / 2) < 60) as u8])
            });
            let session = session(LAMA_FILENAME, false, None, &[])?;
            let filled = run_lama_inpainting(&photo, &mask, &session)?;
            Ok(filled.iter().map(|v| *v as f32 / 255.0).collect())
        });
    }

    #[test]
    fn lama_chroma_noise_averages_out_while_luma_stays() {
        // Mid grey with a red/cyan speckle that leaves the luma unchanged, as LaMa's colour
        // noise does in a flat erased area.
        let (w, h) = (32, 32);
        let mut image: Vec<[f32; 3]> = (0..w * h)
            .map(|i| {
                let d = if (i * 7919) % 3 == 0 { 0.08 } else { -0.04 };
                let r = 0.5 + d;
                let gb = 0.5 - d * 0.2126 / (0.7152 + 0.0722);
                [r, gb, gb]
            })
            .collect();
        let luma_before: Vec<f32> = image.iter().map(|p| crate::ai_upscale::luma(p)).collect();
        smooth_lama_chroma(&mut image, w, h);
        let centre = image[(h / 2) * w + w / 2];
        let spread = centre.iter().fold(0.0f32, |m, v| m.max((v - 0.5).abs()));
        assert!(spread < 0.01, "colour noise left: {centre:?}");
        for (p, before) in image.iter().zip(&luma_before) {
            assert!((crate::ai_upscale::luma(p) - before).abs() < 1e-3);
        }
    }

    #[test]
    fn foreground_mask_snaps_to_a_hard_photo_edge_and_stays_solid_inside() {
        // An orange subject left of x = 100 on a blue background; BiRefNet's upscaled outline
        // fades over 24 px around the edge, from x = 88 (solid) to x = 112 (empty).
        let photo = DynamicImage::ImageRgb8(RgbImage::from_fn(200, 200, |x, _| {
            image::Rgb(if x < 100 {
                [200, 120, 40]
            } else {
                [40, 80, 200]
            })
        }));
        let outline = GrayImage::from_fn(200, 200, |x, _| {
            let t = ((112.0 - x as f32) / 24.0).clamp(0.0, 1.0);
            image::Luma([(t * 255.0).round() as u8])
        });
        let fitted = fit_foreground_to_photo(&photo, &outline, 200.0);
        let at = |image: &GrayImage, x: u32| i32::from(image.get_pixel(x, 100)[0]);
        assert_eq!(at(&fitted, 20), 255, "inside solid");
        assert_eq!(at(&fitted, 180), 0, "outside empty");
        assert!(
            at(&fitted, 95) > at(&outline, 95),
            "subject side of the edge firmer: {} vs {}",
            at(&fitted, 95),
            at(&outline, 95)
        );
        assert!(
            at(&fitted, 105) < at(&outline, 105),
            "background side of the edge weaker: {} vs {}",
            at(&fitted, 105),
            at(&outline, 105)
        );
        assert!(
            at(&fitted, 99) - at(&fitted, 100) > at(&outline, 99) - at(&outline, 100),
            "the step sits on the photo's edge"
        );
    }

    #[test]
    fn subject_mask_is_clipped_to_the_drawn_box_with_a_soft_margin() {
        // A 400 px box: the margin is 2 px (0.5 % of its longer side).
        let corners = [(50.0, 50.0), (50.0, 450.0), (450.0, 450.0), (450.0, 50.0)];
        for corners in [corners, [corners[3], corners[2], corners[1], corners[0]]] {
            let mut mask = GrayImage::from_pixel(500, 500, image::Luma([255]));
            clip_mask_to_box(&mut mask, &corners);
            assert_eq!(mask.get_pixel(50, 250)[0], 255, "inside the box");
            assert_eq!(mask.get_pixel(449, 449)[0], 255, "inside corner");
            let fading = mask.get_pixel(450, 250)[0];
            assert!(fading > 0 && fading < 255, "fading margin, got {fading}");
            assert!(fading > mask.get_pixel(451, 250)[0]);
            assert_eq!(mask.get_pixel(452, 250)[0], 0, "past the margin");
            assert_eq!(mask.get_pixel(20, 20)[0], 0, "outside a corner");
        }
    }

    #[test]
    fn subject_mask_inside_stays_solid_while_its_edge_follows_the_photo() {
        // SAM's outline: a square from 40 to 160. The fit punched a streak through the middle
        // (texture inside the subject) and moved the edge 3 px in on the left.
        let outline = GrayImage::from_fn(200, 200, |x, y| {
            image::Luma([if (40..160).contains(&x) && (40..160).contains(&y) {
                255
            } else {
                0
            }])
        });
        let mut fitted = outline.clone();
        for y in 0..200 {
            fitted.put_pixel(100, y, image::Luma([0]));
            for x in 40..43 {
                fitted.put_pixel(x, y, image::Luma([0]));
            }
        }
        fitted.put_pixel(20, 100, image::Luma([255]));
        hold_to_outline(&mut fitted, &outline, 8);
        assert_eq!(
            fitted.get_pixel(100, 100)[0],
            255,
            "streak deep inside filled"
        );
        assert_eq!(
            fitted.get_pixel(41, 100)[0],
            0,
            "edge moved by the fit kept"
        );
        assert_eq!(fitted.get_pixel(20, 100)[0], 0, "speck far outside removed");
        assert_eq!(fitted.get_pixel(150, 100)[0], 255);
    }

    #[test]
    fn a_small_box_gets_a_close_up_and_a_large_one_does_not() {
        let small = [
            (1000.0, 1000.0),
            (1000.0, 1400.0),
            (1300.0, 1400.0),
            (1300.0, 1000.0),
        ];
        let (x, y, width, height) = sam_close_up_region(&small, 6000, 4000).unwrap();
        assert_eq!(
            (width, height),
            (1024, 1024),
            "at least the minimum zoom side"
        );
        assert!(x <= 1000 && x + width >= 1300 && y <= 1000 && y + height >= 1400);

        let large = [
            (500.0, 200.0),
            (500.0, 3800.0),
            (5500.0, 3800.0),
            (5500.0, 200.0),
        ];
        assert!(sam_close_up_region(&large, 6000, 4000).is_none());
    }

    #[test]
    fn subject_mask_follows_a_rotated_box_and_ignores_a_box_without_area() {
        // A diamond (the drawn box rotated by 45°) centred at (250, 250), 141 px from centre to corner.
        let diamond = [
            (250.0, 109.0),
            (391.0, 250.0),
            (250.0, 391.0),
            (109.0, 250.0),
        ];
        let mut mask = GrayImage::from_pixel(500, 500, image::Luma([255]));
        clip_mask_to_box(&mut mask, &diamond);
        assert_eq!(mask.get_pixel(250, 250)[0], 255);
        assert_eq!(mask.get_pixel(380, 250)[0], 255);
        // Inside the box containing the diamond, but outside the diamond itself.
        assert_eq!(mask.get_pixel(130, 130)[0], 0);

        let line = [(50.0, 50.0), (50.0, 450.0), (50.0, 450.0), (50.0, 50.0)];
        let mut untouched = GrayImage::from_pixel(100, 100, image::Luma([200]));
        clip_mask_to_box(&mut untouched, &line);
        assert!(untouched.pixels().all(|p| p[0] == 200));
    }

    #[test]
    fn sliding_min_max_matches_a_brute_force_window() {
        let line: Vec<u8> = (0..40u32).map(|i| ((i * 37 + 11) % 97) as u8).collect();
        for radius in [0, 1, 3, 50] {
            let (mut lo, mut hi) = (vec![0; line.len()], vec![0; line.len()]);
            sliding_min_max(&line, radius, &mut lo, &mut hi);
            for i in 0..line.len() {
                let window = &line[i.saturating_sub(radius)..(i + radius + 1).min(line.len())];
                assert_eq!(lo[i], *window.iter().min().unwrap());
                assert_eq!(hi[i], *window.iter().max().unwrap());
            }
        }
        let image = GrayImage::from_fn(9, 5, |x, y| image::Luma([(x * 10 + y * 3) as u8]));
        let (lows, highs) = window_min_max(&image, 1);
        assert_eq!(lows[2 * 9 + 4], 3 * 10 + 3);
        assert_eq!(highs[2 * 9 + 4], 5 * 10 + 9);
    }

    #[test]
    fn depth_edges_snap_to_a_side_and_slopes_are_kept() {
        // A near object (200) beside the far background (20), with the model's ramp between.
        let ramp = [20u8, 20, 20, 65, 110, 155, 200, 200, 200];
        let edge = GrayImage::from_fn(9, 3, |x, _| image::Luma([ramp[x as usize]]));
        let snapped = snap_depth_edges(&edge, 3, 24);
        let row: Vec<u8> = (0..9).map(|x| snapped.get_pixel(x, 1)[0]).collect();
        assert_eq!(row, [20, 20, 20, 20, 20, 200, 200, 200, 200]);

        let slope = GrayImage::from_fn(9, 3, |x, _| image::Luma([100 + 2 * x as u8]));
        assert_eq!(snap_depth_edges(&slope, 3, 24), slope);
    }

    #[test]
    fn sky_masks_merge_weaker_parts_of_a_detected_sky() {
        let scores = [0.05, 0.738, 0.548, 0.314, 0.176];
        assert_eq!(
            select_esam3_queries(&scores, ESAM3_SKY_SCORE_THRESHOLD),
            vec![1, 2, 3]
        );
    }

    #[test]
    fn weak_queries_alone_do_not_produce_a_sky_mask() {
        let scores = [0.55, 0.4, 0.31];
        assert!(select_esam3_queries(&scores, ESAM3_SKY_SCORE_THRESHOLD).is_empty());
    }

    #[test]
    fn text_masks_keep_their_single_threshold() {
        let scores = [0.29, 0.31, 0.9];
        assert_eq!(
            select_esam3_queries(&scores, ESAM3_TEXT_SCORE_THRESHOLD),
            vec![1, 2]
        );
    }
}
