//! Choosing a folder, for a new gallery.

#[derive(Debug, thiserror::Error)]
#[error("the folder dialog failed: {0}")]
pub struct FolderError(pub String);

pub trait FolderPicker {
    /// Shows the system's folder dialog with an already translated title and waits for it to
    /// close. `None` when the user cancels.
    fn pick_folder(&mut self, title: &str) -> Result<Option<std::path::PathBuf>, FolderError>;
}
