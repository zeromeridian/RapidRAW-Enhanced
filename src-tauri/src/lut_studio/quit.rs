//! Asks before quitting with unsaved changes in LUT Studio's project (owner, 2026-12-14).
//!
//! Closing the window asks in the UI (`useLutStudioCloseGuard`), which covers Windows and Linux,
//! where quitting closes the window. On macOS, Quit (Cmd+Q, the app menu, the Dock, logging out)
//! calls `-[NSApplication terminate:]`, which never closes the window or sends
//! `RunEvent::ExitRequested`. So the app delegate answers `applicationShouldTerminate:`: with
//! unsaved changes it cancels and asks the UI (`QUIT_REQUESTED_EVENT`), which asks the user and
//! then closes the window to quit.

use std::sync::atomic::{AtomicBool, Ordering};

/// Whether LUT Studio's project has unsaved changes, as the UI last reported.
static HAS_UNSAVED: AtomicBool = AtomicBool::new(false);

/// The UI reports when its project gains or loses unsaved changes.
#[tauri::command]
pub fn lut_studio_set_unsaved(unsaved: bool) {
    HAS_UNSAVED.store(unsaved, Ordering::Relaxed);
}

#[cfg(target_os = "macos")]
mod macos {
    use super::HAS_UNSAVED;
    use crate::window_customizer::MAIN_WINDOW_LABEL;
    use objc2::ffi::{class_addMethod, object_getClass};
    use objc2::runtime::{AnyObject, Imp, Sel};
    use objc2::{class, msg_send, sel};
    use std::sync::OnceLock;
    use std::sync::atomic::Ordering;
    use tauri::{AppHandle, Emitter, Manager};

    /// Sent to the UI when macOS Quit waits for the user to decide about unsaved changes.
    const QUIT_REQUESTED_EVENT: &str = "lut-studio-quit-requested";

    /// `NSApplicationTerminateReply`.
    const TERMINATE_CANCEL: usize = 0;
    const TERMINATE_NOW: usize = 1;

    static APP: OnceLock<AppHandle> = OnceLock::new();

    extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
        if !HAS_UNSAVED.load(Ordering::Relaxed) {
            return TERMINATE_NOW;
        }
        let Some(window) = APP
            .get()
            .and_then(|app| app.get_webview_window(MAIN_WINDOW_LABEL))
        else {
            // Nobody can be asked: quitting is not blocked.
            return TERMINATE_NOW;
        };
        // Quit can come from the Dock while the window is hidden or minimized: it comes forward to ask.
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        match window.emit(QUIT_REQUESTED_EVENT, ()) {
            Ok(()) => TERMINATE_CANCEL,
            Err(_) => TERMINATE_NOW,
        }
    }

    /// Adds `applicationShouldTerminate:` to the class of the app delegate tao installs, which
    /// does not implement it (tao 0.38). Left alone if the delegate ever answers it itself.
    pub fn install(app: &AppHandle) {
        if APP.set(app.clone()).is_err() {
            return;
        }
        let selector = sel!(applicationShouldTerminate:);
        // SAFETY: called on the main thread during setup, after tao set the app delegate. The
        // method's signature matches its type encoding: `NSUInteger (id self, SEL, id sender)`.
        unsafe {
            let ns_app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let delegate: *mut AnyObject = msg_send![ns_app, delegate];
            if delegate.is_null() {
                log::warn!("LUT Studio quit guard: no app delegate");
                return;
            }
            let answers: bool = msg_send![delegate, respondsToSelector: selector];
            if answers {
                log::warn!(
                    "LUT Studio quit guard: the app delegate already answers applicationShouldTerminate:"
                );
                return;
            }
            let class = object_getClass(delegate).cast_mut();
            let imp: extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize =
                should_terminate;
            let added = class_addMethod(
                class,
                selector,
                std::mem::transmute::<
                    extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize,
                    Imp,
                >(imp),
                c"Q@:@".as_ptr(),
            );
            if added.is_false() {
                log::warn!("LUT Studio quit guard: could not add applicationShouldTerminate:");
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos::install;
