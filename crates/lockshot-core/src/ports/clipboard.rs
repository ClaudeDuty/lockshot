//! The system clipboard.

use crate::image::RgbaImage;

#[derive(Debug, thiserror::Error)]
pub enum ClipboardError {
    #[error("the clipboard could not be written: {0}")]
    Platform(String),
}

pub trait Clipboard {
    /// Puts an image on the clipboard straight from memory. When `private` is set, the copy is
    /// kept out of clipboard history and cloud clipboard where the system has them.
    fn set_image(&mut self, image: &RgbaImage, private: bool) -> Result<(), ClipboardError>;

    /// Puts plain text on the clipboard (text copied while typing an annotation), kept out of
    /// clipboard history and cloud clipboard when `private` is set.
    fn set_text(&mut self, text: &str, private: bool) -> Result<(), ClipboardError>;

    /// Hands the clipboard's text, if any, to `sink`, and wipes the adapter's own copy of it
    /// afterwards: a pasted password goes straight into wiped memory.
    fn read_text(&mut self, sink: &mut dyn FnMut(&str)) -> Result<(), ClipboardError>;
}
