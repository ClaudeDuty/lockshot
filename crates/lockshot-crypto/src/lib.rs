//! The only entry point to cryptography. Never implements primitives: every algorithm
//! comes from RustCrypto crates or `hpke-ng`, and each is named by a stable [`Suite`] code
//! stored with the data it protects.
//!
//! - [`aead`]: authenticated encryption of objects (`nonce || ciphertext || tag`).
//! - [`kem`]: sealing content keys to a public key, so capturing needs no password.
//! - [`password`]: Argon2id, from the password to the key that opens a slot.
//! - [`mac`]: HKDF and HMAC.
//! - [`random`]: keys and nonces from the operating system.
//!
//! Secrets are returned in zeroizing buffers.

pub mod aead;
pub mod kem;
pub mod mac;
pub mod password;
pub mod random;
mod suite;

#[cfg(test)]
mod vectors;

pub use suite::{AeadId, KdfId, KemId, Suite};
pub use zeroize::Zeroizing;

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("the system could not provide random bytes")]
    Random,
    #[error("encryption failed")]
    Encrypt,
    /// Wrong key, wrong context or modified data: indistinguishable on purpose.
    #[error("decryption failed: wrong key or damaged data")]
    Decrypt,
    #[error("the key is invalid for this algorithm")]
    InvalidKey,
    #[error("invalid length")]
    InvalidLength,
    #[error("public-key operation failed: {0}")]
    Kem(String),
}
