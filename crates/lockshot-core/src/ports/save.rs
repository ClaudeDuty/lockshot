//! Saving the final image where the user chooses. This is the only way, with the
//! clipboard, that a capture leaves the program unencrypted, and only on request.

/// What the save dialog shows; texts are already translated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRequest {
    /// File name suggested in the dialog, extension included.
    pub file_name: String,
    /// Name of the PNG file type in the dialog's type list.
    pub file_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// The user closed the dialog without saving.
    Cancelled,
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("the save dialog failed: {0}")]
    Dialog(String),
    #[error("the file could not be written")]
    Write(#[source] std::io::Error),
    #[error("the image could not be encoded: {0}")]
    Encode(String),
}

/// Produces the PNG once a destination is chosen, so the dialog opens without waiting for the
/// encoding.
pub type Encode<'a> = &'a mut dyn FnMut() -> Result<Vec<u8>, SaveError>;

pub trait ImageSaver {
    /// Asks the user where to save, then calls `encode` and writes the PNG there. Blocks until
    /// the dialog closes and the file is written; `encode` is not called if the user cancels.
    fn save(&mut self, request: &SaveRequest, encode: Encode<'_>)
    -> Result<SaveOutcome, SaveError>;
}
