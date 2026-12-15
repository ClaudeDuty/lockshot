//! Windows adapters for the ports of `lockshot-core`.
//!
//! Everything here builds only for Windows; on other hosts the crate is empty, so the
//! workspace still builds and tests on Linux.

#[cfg(windows)]
mod autostart;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod console;
#[cfg(windows)]
mod dialog;
#[cfg(windows)]
mod display;
#[cfg(windows)]
mod folder;
#[cfg(windows)]
mod hotkey;
#[cfg(windows)]
mod instance;
#[cfg(windows)]
mod language;
#[cfg(windows)]
mod save;
#[cfg(windows)]
mod session;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub use autostart::WindowsAutostart;
#[cfg(windows)]
pub use capture::GdiCapturer;
#[cfg(windows)]
pub use clipboard::WindowsClipboard;
#[cfg(windows)]
pub use console::HiddenInput;
#[cfg(windows)]
pub use dialog::WindowsDialogs;
#[cfg(windows)]
pub use display::primary_screen_size;
#[cfg(windows)]
pub use folder::WindowsFolderPicker;
#[cfg(windows)]
pub use hotkey::{
    WindowsHotkeys, is_print_screen, print_screen_opens_snipping_tool, valid_shortcut,
};
#[cfg(windows)]
pub use instance::{WindowsClaim, WindowsInstance};
#[cfg(windows)]
pub use language::preferred_languages;
#[cfg(windows)]
pub use save::{WindowsClock, WindowsSaver};
#[cfg(windows)]
pub use session::WindowsSessionEvents;
#[cfg(windows)]
pub use tray::WindowsTray;
#[cfg(windows)]
pub use window::set_window_animation;
