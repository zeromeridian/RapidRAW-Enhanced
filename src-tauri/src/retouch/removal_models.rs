//! The three OSOR-SDXL models of AI Object Removal: downloaded on first use, run on the graphics
//! card through ONNX Runtime's WebGPU plugin (or on the CPU without one), and freed two minutes
//! after the last use, since they take several GB.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, anyhow};
use ort::ep::CPU;
use ort::session::Session;
use tauri::{AppHandle, Manager};

use crate::ai_processing::{self, AiState, ModelAsset};
use crate::app_state::AppState;

pub const CANCELLED: &str = "Task cancelled";

/// How long unused models stay loaded.
const IDLE_TIME: Duration = Duration::from_secs(120);

pub const ENCODER_FILENAME: &str = "osor-sdxl/osor_sdxl_encoder_fp16.onnx";
pub const DECODER_FILENAME: &str = "osor-sdxl/osor_sdxl_decoder_fp16.onnx";
pub const UNET_FILENAME: &str = "osor-sdxl/osor_sdxl_unet_q8.onnx";
/// The weights `UNET_FILENAME` refers to; both must lie in one folder.
pub const UNET_DATA_FILENAME: &str = "osor-sdxl/osor_sdxl_unet_q8.onnx.data";

const ASSETS: [ModelAsset; 4] = [
    ModelAsset {
        filename: ENCODER_FILENAME,
        url: "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/osor-sdxl/osor_sdxl_encoder_fp16.onnx?download=true",
        sha256: Some("2cf9377bd72dfc58f3a2b66e749f4358999ee7ef4fb7d89106d658cb155197f2"),
        name: "Inpainting Encoder",
    },
    ModelAsset {
        filename: DECODER_FILENAME,
        url: "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/osor-sdxl/osor_sdxl_decoder_fp16.onnx?download=true",
        sha256: Some("413db671e5f4b598797e08878436ea16e38142cba8448efefba70e8a95073fce"),
        name: "Inpainting Decoder",
    },
    ModelAsset {
        filename: UNET_FILENAME,
        url: "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/osor-sdxl/osor_sdxl_unet_q8.onnx?download=true",
        sha256: Some("9659c72c62113eb33b9579b98f2d7c00fee099002a04a72f21fd132499aaf532"),
        name: "Object Inpainting Model",
    },
    ModelAsset {
        filename: UNET_DATA_FILENAME,
        url: "https://huggingface.co/CyberTimon/RapidRAW-Models/resolve/main/osor-sdxl/osor_sdxl_unet_q8.onnx.data?download=true",
        sha256: Some("0b3eb2bf1dfc0edb2555077ed6b6c0cbcdee7fcc775d828f5efe1be9b062e087"),
        name: "Object Inpainting Model",
    },
];

/// ONNX Runtime's WebGPU plugin, which `build.rs` puts beside the runtime on Apple Silicon and
/// Linux. The other targets have none, so they get no graphics card here.
#[cfg(any(all(target_os = "macos", target_arch = "aarch64"), target_os = "linux"))]
mod webgpu {
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    use ort::device::Device;
    use ort::environment::Environment;
    use ort::session::builder::SessionBuilder;

    use crate::ai_processing::environment;

    const PROVIDER: &str = "WebGpuExecutionProvider";
    const PLUGIN_NAME: &str = "WebGpuPlugin";
    const PLUGIN_LIBRARY: &str = if cfg!(target_os = "macos") {
        "libonnxruntime_providers_webgpu.dylib"
    } else {
        "libonnxruntime_providers_webgpu.so"
    };

    fn devices(environment: &Environment) -> impl Iterator<Item = Device<'_>> {
        environment
            .devices()
            .filter(|device| device.ep().is_ok_and(|provider| provider == PROVIDER))
    }

    /// Loads the plugin and returns the index of its first device among `devices`.
    fn register_plugin(environment: &Environment) -> Result<usize, String> {
        let built_in = devices(environment).count();
        let library = std::env::var_os("ORT_DYLIB_PATH")
            .map(|runtime| Path::new(&runtime).with_file_name(PLUGIN_LIBRARY))
            .unwrap_or_else(|| PathBuf::from(PLUGIN_LIBRARY));
        if !library.exists() {
            return Err(format!("{} is missing", library.display()));
        }
        environment
            .register_ep_library(PLUGIN_NAME, &library)
            .map_err(|error| error.to_string())?;
        if devices(environment).nth(built_in).is_none() {
            return Err("no WebGPU adapter was found".to_string());
        }
        Ok(built_in)
    }

    fn device(environment: &Environment) -> Option<Device<'_>> {
        static INDEX: OnceLock<Option<usize>> = OnceLock::new();
        let index = (*INDEX.get_or_init(|| {
            register_plugin(environment)
                .inspect_err(|error| log::warn!("No WebGPU for AI Object Removal: {error}"))
                .ok()
        }))?;
        devices(environment).nth(index)
    }

    pub fn add_provider(builder: SessionBuilder) -> ort::Result<SessionBuilder> {
        let device = device(environment()?).ok_or_else(|| ort::Error::new("No WebGPU adapter"))?;
        let options = [(
            format!("{PROVIDER}.powerPreference"),
            "high-performance".to_string(),
        )];
        Ok(builder.with_devices([device], Some(&options))?)
    }
}

#[cfg(not(any(all(target_os = "macos", target_arch = "aarch64"), target_os = "linux")))]
mod webgpu {
    use ort::session::builder::SessionBuilder;

    pub fn add_provider(_builder: SessionBuilder) -> ort::Result<SessionBuilder> {
        Err(ort::Error::new("No WebGPU on this platform"))
    }
}

/// Whether a run on the graphics card failed; every later run then uses the CPU.
static GPU_FAILED: AtomicBool = AtomicBool::new(false);

/// Lets the graphics card be tried again (`ai_processing::reset_ai_sessions`).
pub fn allow_gpu_again() {
    GPU_FAILED.store(false, Ordering::Release);
}

fn create_session(model: &Path, use_gpu: bool) -> ort::Result<Session> {
    let mut builder = ai_processing::session_builder()?.with_memory_pattern(false)?;
    if use_gpu {
        builder = webgpu::add_provider(builder)?;
    }
    let cpu = CPU::default().with_arena_allocator(false).build();
    builder
        .with_execution_providers([cpu])?
        .commit_from_file(model)
}

/// A model on the graphics card that moves to the CPU when a run there fails.
pub struct ModelSession {
    model: PathBuf,
    session: Session,
    is_on_gpu: bool,
}

impl ModelSession {
    fn open(model: PathBuf, use_gpu: bool) -> Result<Self> {
        if use_gpu && !GPU_FAILED.load(Ordering::Acquire) {
            match create_session(&model, true) {
                Ok(session) => {
                    return Ok(Self {
                        model,
                        session,
                        is_on_gpu: true,
                    });
                }
                Err(error) => {
                    log::warn!("{} runs on the CPU: {error}", model.display());
                }
            }
        }
        Ok(Self {
            session: create_session(&model, false)?,
            model,
            is_on_gpu: false,
        })
    }

    pub fn run<T>(&mut self, infer: impl Fn(&mut Session) -> Result<T>) -> Result<T> {
        if self.is_on_gpu {
            match infer(&mut self.session) {
                Err(error) if error.to_string() != CANCELLED => {
                    log::warn!(
                        "{} failed on the graphics card and runs on the CPU from now on: {error}",
                        self.model.display()
                    );
                    GPU_FAILED.store(true, Ordering::Release);
                    self.session = create_session(&self.model, false)?;
                    self.is_on_gpu = false;
                }
                result => return result,
            }
        }
        infer(&mut self.session)
    }
}

pub struct RemovalModels {
    pub encoder: ModelSession,
    pub unet: ModelSession,
    pub decoder: ModelSession,
}

impl RemovalModels {
    pub fn open(models_dir: &Path, use_gpu: bool) -> Result<Self> {
        let session = |filename: &str| ModelSession::open(models_dir.join(filename), use_gpu);
        Ok(Self {
            encoder: session(ENCODER_FILENAME)?,
            unet: session(UNET_FILENAME)?,
            decoder: session(DECODER_FILENAME)?,
        })
    }
}

/// The models use 16-bit floats, which not every graphics card on Linux has; Apple Silicon does.
fn gpu_has_half_precision(app_handle: &AppHandle) -> bool {
    !cfg!(target_os = "linux")
        || crate::gpu_processing::get_or_init_gpu_context(
            &app_handle.state::<AppState>(),
            app_handle,
        )
        .is_ok_and(|context| context.has_half_precision)
}

fn cached<T>(app_handle: &AppHandle, get: impl Fn(&AiState) -> Option<T>) -> Option<T> {
    let state = app_handle.state::<AppState>();
    state.ai_state.lock().unwrap().as_ref().and_then(get)
}

fn remember(app_handle: &AppHandle, set: impl FnOnce(&mut AiState)) {
    let state = app_handle.state::<AppState>();
    set(state
        .ai_state
        .lock()
        .unwrap()
        .get_or_insert_with(AiState::default));
}

/// Downloads what is missing and returns the models folder. Dropping the future stops the
/// download.
async fn downloaded(app_handle: &AppHandle) -> Result<PathBuf> {
    if let Some(models_dir) = cached(app_handle, |state| state.removal_models_dir.clone()) {
        return Ok(models_dir);
    }
    let models_dir = {
        // Waits for a move of the models folder. The lock is not held for the download, which
        // takes minutes and would block every other AI tool.
        let state = app_handle.state::<AppState>();
        let _models_lock = state.ai_init_lock.lock().await;
        ai_processing::get_models_dir(app_handle)?
    };
    for asset in &ASSETS {
        ai_processing::download_and_verify_model(app_handle, &models_dir, asset).await?;
    }
    remember(app_handle, |state| {
        state.removal_models_dir = Some(models_dir.clone());
    });
    Ok(models_dir)
}

/// The models, loaded when they are not already.
pub async fn get_or_open(app_handle: &AppHandle) -> Result<Arc<Mutex<RemovalModels>>> {
    let models_dir = downloaded(app_handle).await?;
    if let Some(models) = cached(app_handle, |state| state.removal_models.clone()) {
        return Ok(models);
    }
    let use_gpu = ai_processing::gpu_acceleration_enabled(app_handle);
    let app = app_handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::register_exit_handler();
        let models = RemovalModels::open(&models_dir, use_gpu && gpu_has_half_precision(&app))
            .inspect_err(|_| {
                // A file may be gone or damaged: check them all again next time.
                remember(&app, |state| state.removal_models_dir = None);
            })?;
        let models = Arc::new(Mutex::new(models));
        remember(&app, |state| state.removal_models = Some(models.clone()));
        Ok(models)
    })
    .await
    .map_err(|error| anyhow!(error))?
}

/// Counts the models' uses, so only the latest one's timer frees them.
static USES: AtomicU64 = AtomicU64::new(0);

/// Keeps the models loaded while it lives and frees them `IDLE_TIME` after the last one is gone.
pub struct ModelsInUse(AppHandle);

impl ModelsInUse {
    pub fn new(app_handle: AppHandle) -> Self {
        USES.fetch_add(1, Ordering::AcqRel);
        Self(app_handle)
    }
}

impl Drop for ModelsInUse {
    fn drop(&mut self) {
        let use_count = USES.fetch_add(1, Ordering::AcqRel) + 1;
        let app_handle = self.0.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(IDLE_TIME).await;
            if USES.load(Ordering::Acquire) != use_count {
                return;
            }
            let state = app_handle.state::<AppState>();
            let models = state
                .ai_state
                .lock()
                .unwrap()
                .as_mut()
                .and_then(|state| state.removal_models.take());
            // Freed outside the lock.
            drop(models);
        });
    }
}
