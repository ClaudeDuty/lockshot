//! Changing a gallery's keys, as the Security page of the gallery's Settings does it:
//! on the gallery the program has open, after its password confirms the change; every capture
//! moves to a new key pair, and the new key's fingerprint comes back, to pin outside the
//! gallery as an unlock does.

use std::path::Path;

use lockshot_crypto::Suite;
use lockshot_vault::{Unlocked, VaultError};
use secrecy::SecretSlice;

use crate::algorithms;

/// Why the keys did not change, as the page explains it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeFailure {
    WrongPassword,
    /// The gallery has alerts (a changed key or capture, a removed capture) to look at first.
    NotClean,
    /// These many captures cannot be read: their keys could not move.
    Unreadable(usize),
    Other,
}

impl ChangeFailure {
    /// The Fluent message the page shows; [`ChangeFailure::Unreadable`] takes `$count`.
    pub fn message(self) -> &'static str {
        match self {
            ChangeFailure::WrongPassword => "gallery-error-wrong-password",
            ChangeFailure::NotClean => "settings-security-not-clean",
            ChangeFailure::Unreadable(_) => "settings-security-unreadable",
            ChangeFailure::Other => "settings-security-failed",
        }
    }

    fn from_vault(error: &VaultError) -> ChangeFailure {
        match error {
            VaultError::WrongPassword => ChangeFailure::WrongPassword,
            VaultError::NotClean => ChangeFailure::NotClean,
            VaultError::Unreadable(count) => ChangeFailure::Unreadable(*count),
            _ => ChangeFailure::Other,
        }
    }
}

/// The algorithms the gallery at `root` seals new captures with.
pub fn current_suite(root: &Path) -> Option<Suite> {
    lockshot_vault::current_suite(root).ok()
}

/// The algorithms by name, for the page: `ML-KEM-1024 · HKDF-SHA-384 · AES-256-GCM`. Each
/// name is a Fluent message (the same in every language), given by `name`.
pub fn suite_text(suite: Suite, name: impl Fn(&str) -> String) -> String {
    [
        algorithms::kem_message(suite.kem),
        algorithms::kdf_message(suite.kdf),
        algorithms::aead_message(suite.aead),
    ]
    .map(name)
    .join(" · ")
}

/// Moves the open gallery to a new key pair with `suite` (the same suite makes only a new key
/// pair), after `password` (one of its passwords) confirms it. `progress` hears how many
/// captures are done. Returns the new key's fingerprint, to pin.
///
/// It works on the gallery the program already unlocked, so nothing is accepted or reported
/// here that its window did not already show.
pub fn change_keys(
    vault: &mut Unlocked,
    password: &SecretSlice<u8>,
    suite: Suite,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<[u8; 32], ChangeFailure> {
    if !vault.check_password(password) {
        return Err(ChangeFailure::WrongPassword);
    }
    vault
        .rekey(suite, progress)
        .map_err(|error| ChangeFailure::from_vault(&error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lockshot_crypto::password::Argon2Params;
    use lockshot_crypto::{AeadId, KemId};
    use lockshot_i18n::{Locale, Localizer};

    const CHEAP: Argon2Params = Argon2Params {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
    };

    #[test]
    fn keys_change_with_the_password_only() {
        let root = std::env::temp_dir().join(format!("lockshot-security-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let password = SecretSlice::from(b"pass".to_vec());
        lockshot_vault::create(&root, &password, Suite::DEFAULT, CHEAP).unwrap();
        assert_eq!(current_suite(&root), Some(Suite::DEFAULT));
        let target = Suite {
            kem: KemId::X25519,
            aead: AeadId::Serpent256Gcm,
            ..Suite::DEFAULT
        };
        let wrong = SecretSlice::from(b"nope".to_vec());
        let (mut vault, _) = lockshot_vault::unlock(&root, &password).unwrap();
        assert_eq!(
            change_keys(&mut vault, &wrong, target, &mut |_, _| {}),
            Err(ChangeFailure::WrongPassword)
        );
        drop(vault);
        assert_eq!(current_suite(&root), Some(Suite::DEFAULT));
        let (mut vault, _) = lockshot_vault::unlock(&root, &password).unwrap();
        let pin = change_keys(&mut vault, &password, target, &mut |_, _| {}).unwrap();
        drop(vault);
        assert_eq!(current_suite(&root), Some(target));
        assert!(lockshot_vault::Sealer::open_pinned(&root, Some(&pin)).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_algorithms_read_by_name() {
        let localizer = Localizer::new(Locale::PtBr).unwrap();
        assert_eq!(
            suite_text(Suite::DEFAULT, |id| localizer.message(id, None)),
            "ML-KEM-1024 · HKDF-SHA-384 · AES-256-GCM"
        );
        assert_eq!(
            ChangeFailure::NotClean.message(),
            "settings-security-not-clean"
        );
    }
}
