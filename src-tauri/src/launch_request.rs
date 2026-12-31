use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use tauri::Emitter;

static PROCESS_EXIT_CODE: AtomicI32 = AtomicI32::new(0);

pub fn set_process_exit_code(code: i32) {
    PROCESS_EXIT_CODE.store(code, Ordering::SeqCst);
}

pub fn process_exit_code() -> i32 {
    PROCESS_EXIT_CODE.load(Ordering::SeqCst)
}

/// A non-zero code requested at exit wins; otherwise a failure recorded
/// earlier (for example by a headless export) is kept.
pub fn resolve_exit_code(requested: Option<i32>, recorded: i32) -> i32 {
    match requested {
        Some(code) if code != 0 => code,
        _ => recorded,
    }
}

/// The environment ThisIsRAW was started with. It sets variables for itself (`WGPU_BACKEND`, for
/// one, from the settings), which the next process must take from its own settings.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
static START_ENVIRONMENT: std::sync::OnceLock<Vec<(std::ffi::OsString, std::ffi::OsString)>> =
    std::sync::OnceLock::new();

/// Set for a process `start_again` starts.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const STARTED_AGAIN_VARIABLE: &str = "THIS_IS_RAW_STARTED_AGAIN";
static STARTED_AGAIN: AtomicBool = AtomicBool::new(false);

/// Keeps the environment for `start_again`; called before anything changes it, and before any
/// other thread exists.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn remember_start_environment() {
    if std::env::var_os(STARTED_AGAIN_VARIABLE).is_some() {
        STARTED_AGAIN.store(true, Ordering::Relaxed);
        // Programs started from here must not hand it on to a later ThisIsRAW.
        // SAFETY: no other thread exists yet that could read the environment.
        unsafe { std::env::remove_var(STARTED_AGAIN_VARIABLE) };
    }
    START_ENVIRONMENT.get_or_init(|| std::env::vars_os().collect());
}

/// Whether ThisIsRAW started itself (to open another library, say), not the user.
pub fn was_started_again() -> bool {
    STARTED_AGAIN.load(Ordering::Relaxed)
}

/// Starts ThisIsRAW anew; the caller then ends this process. Tauri's own restart waits for
/// `RunEvent::Exit`, which never comes: the app ends at `ExitRequested`. A photo named on the
/// command line is not opened again.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn start_again(app_handle: &tauri::AppHandle) {
    use tauri::Manager;

    // The new process would otherwise find this one and hand over to it.
    tauri_plugin_single_instance::destroy(app_handle);
    let started = tauri::process::current_binary(&app_handle.env()).and_then(|binary| {
        let mut command = std::process::Command::new(binary);
        if let Some(environment) = START_ENVIRONMENT.get() {
            command.env_clear().envs(environment.iter().cloned());
        }
        command.env(STARTED_AGAIN_VARIABLE, "1").spawn()
    });
    if let Err(error) = started {
        log::error!("ThisIsRAW could not be started again: {error}");
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalEditSession {
    pub source: String,
    pub output: String,
    pub format: String,
    pub jpeg_quality: u8,
}

#[derive(Clone, Debug)]
pub struct HeadlessExportSession {
    pub source: String,
    pub output: String,
    pub format: String,
    pub quality: u8,
    pub keep_metadata: bool,
    pub adjustments_override: Option<String>,
}

#[derive(Clone, Debug)]
pub enum LaunchRequest {
    None,
    OpenFile(String),
    EditSession(ExternalEditSession),
    HeadlessExport(HeadlessExportSession),
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LaunchPayload {
    pub open_with_file: Option<String>,
    pub edit_session: Option<ExternalEditSession>,
}

pub fn parse_launch_args(args: &[String]) -> LaunchRequest {
    if args.first().map(|s| s.as_str()) == Some("export") {
        let mut iter = args.iter().skip(1);

        let mut source = String::new();
        let mut output = String::new();
        let mut format = String::from("jpeg");
        let mut quality = 90;
        let mut keep_metadata = false;
        let mut adjustments_override = None;

        if let Some(src) = iter.next()
            && !src.starts_with('-')
        {
            source = src.clone();
        }

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--output" => {
                    if let Some(out) = iter.next() {
                        output = out.clone();
                    }
                }
                "--format" => {
                    if let Some(fmt) = iter.next() {
                        format = fmt.clone();
                    }
                }
                "--quality" => {
                    if let Some(q) = iter.next() {
                        quality = q.parse().unwrap_or(90);
                    }
                }
                "--keep-metadata" => keep_metadata = true,
                "--adjustments" => {
                    if let Some(adj) = iter.next() {
                        adjustments_override = Some(adj.clone());
                    }
                }
                _ => {}
            }
        }

        return LaunchRequest::HeadlessExport(HeadlessExportSession {
            source,
            output,
            format,
            quality,
            keep_metadata,
            adjustments_override,
        });
    }

    let mut edit: Option<String> = None;
    let mut output: Option<String> = None;
    let mut format: Option<String> = None;
    let mut quality: Option<u8> = None;
    let mut plain: Option<String> = None;

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--edit" => edit = iter.next().cloned(),
            "--output" => output = iter.next().cloned(),
            "--format" => format = iter.next().cloned(),
            "--quality" => quality = iter.next().and_then(|q| q.parse().ok()),
            s if !s.starts_with('-') && plain.is_none() => plain = Some(s.to_string()),
            _ => {}
        }
    }

    match (edit, output) {
        (Some(source), Some(output)) => {
            let format = format.unwrap_or_else(|| {
                std::path::Path::new(&output)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_lowercase())
                    .unwrap_or_else(|| "jpg".to_string())
            });
            let format = match format.as_str() {
                "tif" => "tiff".to_string(),
                _ => format,
            };
            LaunchRequest::EditSession(ExternalEditSession {
                source,
                output,
                format,
                jpeg_quality: quality.unwrap_or(90),
            })
        }
        (Some(source), None) => LaunchRequest::OpenFile(source),
        _ => match plain {
            Some(path) => LaunchRequest::OpenFile(path),
            None => LaunchRequest::None,
        },
    }
}

/// Resolves relative paths of a GUI open request against `cwd`, the caller's
/// working directory: the app's own directory differs once it is launched,
/// and a forwarded second launch has its own. Absolute paths and headless
/// exports are unchanged.
pub fn resolve_gui_launch_paths(request: LaunchRequest, cwd: &Path) -> LaunchRequest {
    let resolve = |path: String| {
        if path.is_empty() || Path::new(&path).is_absolute() || !cwd.is_absolute() {
            return path;
        }
        let joined = cwd.join(&path);
        std::path::absolute(&joined)
            .unwrap_or(joined)
            .to_string_lossy()
            .into_owned()
    };
    match request {
        LaunchRequest::OpenFile(path) => LaunchRequest::OpenFile(resolve(path)),
        LaunchRequest::EditSession(mut session) => {
            session.source = resolve(session.source);
            session.output = resolve(session.output);
            LaunchRequest::EditSession(session)
        }
        other => other,
    }
}

fn handle_file_open(app_handle: &tauri::AppHandle, path: PathBuf) {
    if let Some(path_str) = path.to_str()
        && let Err(e) = app_handle.emit("open-with-file", path_str)
    {
        log::error!("Failed to emit open-with-file event: {}", e);
    }
}

pub fn emit_launch_request(app_handle: &tauri::AppHandle, request: LaunchRequest) {
    match request {
        LaunchRequest::EditSession(session) => {
            if let Err(e) = app_handle.emit("external-edit-session", &session) {
                log::error!("Failed to emit external-edit-session event: {}", e);
            }
        }
        LaunchRequest::OpenFile(path) => {
            handle_file_open(app_handle, PathBuf::from(path));
        }
        LaunchRequest::HeadlessExport(_) => {
            println!(
                "Error: Headless export cannot be attached to an already running GUI instance."
            );
        }
        LaunchRequest::None => {}
    }
}

#[cfg(test)]
mod exit_code_tests {
    use super::resolve_exit_code;

    #[test]
    fn requested_failures_keep_their_codes() {
        assert_eq!(resolve_exit_code(Some(1), 0), 1);
        assert_eq!(resolve_exit_code(Some(2), 1), 2);
    }

    #[test]
    fn recorded_failure_survives_a_plain_exit() {
        assert_eq!(resolve_exit_code(None, 1), 1);
        assert_eq!(resolve_exit_code(Some(0), 1), 1);
    }

    #[test]
    fn success_and_window_close_exit_zero() {
        assert_eq!(resolve_exit_code(Some(0), 0), 0);
        assert_eq!(resolve_exit_code(None, 0), 0);
    }
}

#[cfg(test)]
mod launch_path_tests {
    use super::{LaunchRequest, resolve_gui_launch_paths};

    #[test]
    fn relative_gui_paths_resolve_against_the_callers_directory() {
        let cwd = std::env::temp_dir();
        let LaunchRequest::OpenFile(path) =
            resolve_gui_launch_paths(LaunchRequest::OpenFile("photo.jpg".into()), &cwd)
        else {
            panic!("expected an open request");
        };
        assert_eq!(std::path::PathBuf::from(path), cwd.join("photo.jpg"));

        let absolute = cwd.join("other.jpg").to_string_lossy().into_owned();
        let LaunchRequest::OpenFile(path) =
            resolve_gui_launch_paths(LaunchRequest::OpenFile(absolute.clone()), &cwd)
        else {
            panic!("expected an open request");
        };
        assert_eq!(path, absolute);

        let LaunchRequest::OpenFile(path) = resolve_gui_launch_paths(
            LaunchRequest::OpenFile("photo.jpg".into()),
            std::path::Path::new("relative"),
        ) else {
            panic!("expected an open request");
        };
        assert_eq!(path, "photo.jpg");
    }
}
