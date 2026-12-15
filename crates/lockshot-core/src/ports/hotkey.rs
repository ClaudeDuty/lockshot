//! Global shortcuts: capture and gallery.

#[derive(Debug, thiserror::Error)]
pub enum HotkeyError {
    /// Another program already registered the shortcut.
    #[error("the shortcut is already in use by another program")]
    Taken,
    /// The text does not name a shortcut.
    #[error("the shortcut is not valid")]
    Invalid,
    #[error("the shortcut could not be registered: {0}")]
    Platform(String),
}
