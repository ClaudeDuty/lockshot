//! Creating and unlocking a gallery, as the gallery program's first screen needs them: each
//! takes about a second of Argon2id, so they run on a worker thread, and a failure comes back
//! as the Fluent message the screen shows.

use std::path::Path;

use lockshot_crypto::Suite;
use lockshot_store::StoreError;
use lockshot_vault::VaultError;
use secrecy::SecretSlice;

use crate::{GalleryError, UnlockReport, Unlocked};

/// Why a gallery did not open, as the screen explains it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenFailure {
    WrongPassword,
    FolderNotEmpty,
    InvalidName,
    Other,
}

impl OpenFailure {
    pub fn from_gallery(error: &GalleryError) -> OpenFailure {
        match error {
            GalleryError::Vault(error) => OpenFailure::from_vault(error),
            _ => OpenFailure::Other,
        }
    }

    pub fn from_vault(error: &VaultError) -> OpenFailure {
        match error {
            VaultError::WrongPassword => OpenFailure::WrongPassword,
            VaultError::InvalidName => OpenFailure::InvalidName,
            VaultError::Store(StoreError::FolderNotEmpty | StoreError::AlreadyExists) => {
                OpenFailure::FolderNotEmpty
            }
            _ => OpenFailure::Other,
        }
    }

    /// The Fluent message that explains it.
    pub fn message(self) -> &'static str {
        match self {
            OpenFailure::WrongPassword => "gallery-error-wrong-password",
            OpenFailure::FolderNotEmpty => "gallery-error-folder-not-empty",
            OpenFailure::InvalidName => "gallery-error-name",
            OpenFailure::Other => "gallery-error-open-failed",
        }
    }
}

pub type Opened = Result<(Unlocked, UnlockReport), OpenFailure>;

/// Unlocks the gallery at `root`.
pub fn unlock(root: &Path, password: &SecretSlice<u8>) -> Opened {
    lockshot_vault::unlock(root, password).map_err(|error| OpenFailure::from_vault(&error))
}

/// Creates a gallery named `name` in the empty folder `root`, then unlocks it.
pub fn create_and_unlock(
    root: &Path,
    name: &str,
    password: &SecretSlice<u8>,
    password_label: &str,
    suite: Suite,
) -> Opened {
    crate::create(root, name.trim(), password, password_label, suite)
        .map_err(|error| OpenFailure::from_gallery(&error))?;
    unlock(root, password)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_map_to_their_messages() {
        let cases = [
            (VaultError::WrongPassword, "gallery-error-wrong-password"),
            (VaultError::InvalidName, "gallery-error-name"),
            (
                VaultError::Store(StoreError::FolderNotEmpty),
                "gallery-error-folder-not-empty",
            ),
            (
                VaultError::Store(StoreError::AlreadyExists),
                "gallery-error-folder-not-empty",
            ),
        ];
        for (error, message) in cases {
            assert_eq!(OpenFailure::from_vault(&error).message(), message);
            let error = GalleryError::Vault(error);
            assert_eq!(OpenFailure::from_gallery(&error).message(), message);
        }
        assert_eq!(
            OpenFailure::from_gallery(&GalleryError::Damaged),
            OpenFailure::Other
        );
    }

    #[test]
    fn a_bad_name_fails_before_touching_the_folder() {
        let root = std::env::temp_dir().join(format!("lockshot-opening-{}", std::process::id()));
        let password = SecretSlice::from(b"senha".to_vec());
        let opened = create_and_unlock(&root, "   ", &password, "Main", Suite::DEFAULT);
        assert!(matches!(opened, Err(OpenFailure::InvalidName)));
        assert!(!root.exists());
    }
}
