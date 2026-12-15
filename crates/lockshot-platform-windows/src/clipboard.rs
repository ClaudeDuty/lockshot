//! Clipboard adapter backed by `arboard`.

use std::borrow::Cow;

use arboard::{ImageData, SetExtWindows};
use lockshot_core::image::RgbaImage;
use lockshot_core::ports::clipboard::{Clipboard, ClipboardError};
use zeroize::Zeroize;

#[derive(Debug, Default)]
pub struct WindowsClipboard;

impl Clipboard for WindowsClipboard {
    fn set_image(&mut self, image: &RgbaImage, private: bool) -> Result<(), ClipboardError> {
        let error = |error: arboard::Error| ClipboardError::Platform(error.to_string());
        let mut clipboard = arboard::Clipboard::new().map_err(error)?;
        let data = ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Borrowed(image.pixels()),
        };
        let set = clipboard.set();
        // The formats that keep the copy out of Win+V history and the cloud clipboard.
        let set = if private {
            set.exclude_from_history().exclude_from_cloud()
        } else {
            set
        };
        set.image(data).map_err(error)
    }

    fn set_text(&mut self, text: &str, private: bool) -> Result<(), ClipboardError> {
        let error = |error: arboard::Error| ClipboardError::Platform(error.to_string());
        let mut clipboard = arboard::Clipboard::new().map_err(error)?;
        let set = clipboard.set();
        // As for images.
        let set = if private {
            set.exclude_from_history().exclude_from_cloud()
        } else {
            set
        };
        set.text(text).map_err(error)
    }

    fn read_text(&mut self, sink: &mut dyn FnMut(&str)) -> Result<(), ClipboardError> {
        let error = |error: arboard::Error| ClipboardError::Platform(error.to_string());
        let mut clipboard = arboard::Clipboard::new().map_err(error)?;
        match clipboard.get_text() {
            Ok(mut text) => {
                sink(&text);
                text.zeroize();
                Ok(())
            }
            // Nothing to paste is not a failure.
            Err(arboard::Error::ContentNotAvailable) => Ok(()),
            Err(other) => Err(error(other)),
        }
    }
}
