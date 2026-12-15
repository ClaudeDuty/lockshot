//! Notification area (tray) icon and its menu.
//!
//! The adapter is built by the composition root with a [`TrayConfig`] and a callback that
//! receives a [`TrayCommand`] whenever the user picks a menu item.

use crate::image::RgbaImage;

/// A command the user can pick from the tray menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrayCommand {
    Capture,
    /// Opens the gallery; also sent on a double click of the icon.
    Gallery,
    /// Opens the Preferences window.
    Preferences,
    /// Makes the gallery at this position of the menu's list the one new captures go to.
    SelectGallery(usize),
    Exit,
}

/// One menu entry. Labels are already translated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayItem {
    Command {
        command: TrayCommand,
        label: String,
    },
    /// A check box; the adapter flips its mark when clicked and then reports `command`.
    Toggle {
        command: TrayCommand,
        label: String,
        checked: bool,
    },
    /// A greyed-out line of information.
    Note {
        label: String,
    },
    /// A nested menu.
    Submenu {
        label: String,
        items: Vec<TrayItem>,
    },
    Separator,
}

/// Everything an adapter needs to show the tray icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayConfig {
    pub tooltip: String,
    pub icon: RgbaImage,
    pub items: Vec<TrayItem>,
}

/// Errors reported by a tray adapter.
#[derive(Debug, thiserror::Error)]
pub enum TrayError {
    #[error("the tray icon could not be created: {0}")]
    Create(String),
    #[error("the tray icon could not be updated: {0}")]
    Update(String),
}

/// A visible tray icon. Dropping it removes the icon.
pub trait Tray {
    /// Replaces the tooltip shown when hovering the icon.
    fn set_tooltip(&mut self, tooltip: &str) -> Result<(), TrayError>;
    /// Replaces the menu, for example when the list of galleries changes.
    fn set_items(&mut self, items: Vec<TrayItem>) -> Result<(), TrayError>;
}
