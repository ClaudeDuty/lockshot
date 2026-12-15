//! Lockshot gallery program (`lockshot-gallery.exe`): the encrypted gallery, in Slint.
//!
//! It is separate from `lockshot.exe`, which captures and seals with the public key: the keys
//! only ever exist in this process, so closing it is locking. Started with `--preferences`, it
//! shows the Preferences window instead, which never opens a gallery.

// Release builds run without a console window; debug builds keep it for the logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod actions;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod editor;
#[cfg(windows)]
mod galleries;
#[cfg(windows)]
mod gallery;
#[cfg(windows)]
mod lock;
#[cfg(windows)]
mod preferences;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod start;
#[cfg(windows)]
mod versions;

#[cfg(windows)]
mod viewer;

/// The code Slint generates from `ui/*.slint`.
#[cfg(windows)]
mod ui {
    slint::include_modules!();
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    if std::env::args().any(|argument| argument == preferences::ARGUMENT) {
        preferences::run()
    } else {
        app::run()
    }
}

/// Until the X11 adapters exist, only Windows has a working binary.
#[cfg(not(windows))]
fn main() {
    std::process::exit(1);
}
