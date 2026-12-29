//! Which modifier keys are held, for choices in macOS's own menu bar: its menu items report a click
//! without them. Everywhere else the menus are the app's own, and their clicks carry the keys.

/// Whether Shift is held right now; always `false` off macOS, where nothing asks.
#[tauri::command]
pub fn is_shift_held() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_core_graphics::{CGEventFlags, CGEventSource, CGEventSourceStateID};
        CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState)
            .contains(CGEventFlags::MaskShift)
    }
    #[cfg(not(target_os = "macos"))]
    false
}
