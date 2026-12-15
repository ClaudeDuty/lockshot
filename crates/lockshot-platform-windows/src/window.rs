//! Tweaks to windows created by winit.

use std::ffi::c_void;
use std::num::NonZeroIsize;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows::core::BOOL;

/// Turns the system's show and hide animation of a window on or off. Call it before the window
/// is shown. Failure only leaves the system default, so it is logged and otherwise ignored.
pub fn set_window_animation(hwnd: NonZeroIsize, enabled: bool) {
    let disabled = BOOL::from(!enabled);
    // SAFETY: `hwnd` is a live window handle owned by this thread (given by winit), and the
    // attribute is a BOOL passed by pointer with its exact size.
    let result = unsafe {
        DwmSetWindowAttribute(
            HWND(hwnd.get() as *mut c_void),
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&disabled as *const BOOL).cast(),
            size_of::<BOOL>() as u32,
        )
    };
    if let Err(error) = result {
        tracing::warn!(%error, "could not change the window animation");
    }
}
