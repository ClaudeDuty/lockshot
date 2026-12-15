//! Lockshot binary: composition root, event loop and state machine.

// Release builds run without a console window; debug builds keep it for the logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod app;

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    app::run()
}

/// Until the X11 adapters exist, only Windows has a working binary.
#[cfg(not(windows))]
fn main() {
    std::process::exit(1);
}
