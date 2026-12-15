//! Public-key sealing of content keys (capturing never asks for the password).
//!
//! For every algorithm but RSA, HPKE (RFC 9180, and draft-ietf-hpke-pq for ML-KEM and X-Wing)
//! runs in export-only mode: the KEM and the KDF agree on a one-time wrapping key, bound to
//! the object's AAD, and the suite's AEAD seals the content key with it. The cipher the user
//! picked thus protects the keys as well as the content. Stored: `enc || sealed key`.
//!
//! RSA encrypts the content key directly with RSA-OAEP-SHA-256, the AAD as the OAEP label.

use hpke_ng::{Aead, ExportOnly, Hpke, Kdf, Kem};
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey};
use rsa::{Oaep, PrivateKey as RsaPrivateKey, PublicKey as RsaPublicKey};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::{CryptoError, KemId, Suite, aead, random};

/// HPKE `info`: keeps Lockshot's wrapping keys apart from any other use of the same keys.
const WRAP_INFO: &[u8] = b"lockshot/v1/key-wrap";

/// A new key pair. The public key is stored in the clear; the secret key only encrypted.
pub struct KeyPair {
    pub public: Vec<u8>,
    pub secret: Zeroizing<Vec<u8>>,
}

/// Runs `$body` with `$K` set to the HPKE KEM type of `$kem` (not RSA).
macro_rules! with_kem {
    ($kem:expr, $K:ident => $body:expr) => {
        match $kem {
            $crate::KemId::MlKem1024 => {
                type $K = hpke_ng::MlKem1024;
                $body
            }
            $crate::KemId::MlKem768 => {
                type $K = hpke_ng::MlKem768;
                $body
            }
            $crate::KemId::XWing => {
                type $K = hpke_ng::XWingDraft06;
                $body
            }
            $crate::KemId::X25519 => {
                type $K = hpke_ng::DhKemX25519HkdfSha256;
                $body
            }
            $crate::KemId::X448 => {
                type $K = hpke_ng::DhKemX448HkdfSha512;
                $body
            }
            $crate::KemId::P256 => {
                type $K = hpke_ng::DhKemP256HkdfSha256;
                $body
            }
            $crate::KemId::P384 => {
                type $K = hpke_ng::DhKemP384HkdfSha384;
                $body
            }
            $crate::KemId::P521 => {
                type $K = hpke_ng::DhKemP521HkdfSha512;
                $body
            }
            $crate::KemId::Rsa3072 | $crate::KemId::Rsa4096 => {
                unreachable!("RSA does not use HPKE")
            }
        }
    };
}

/// Runs `$body` with `$F` set to the HPKE KDF type of `$kdf`.
macro_rules! with_kdf {
    ($kdf:expr, $F:ident => $body:expr) => {
        match $kdf {
            $crate::KdfId::HkdfSha256 => {
                type $F = hpke_ng::HkdfSha256;
                $body
            }
            $crate::KdfId::HkdfSha384 => {
                type $F = hpke_ng::HkdfSha384;
                $body
            }
            $crate::KdfId::HkdfSha512 => {
                type $F = hpke_ng::HkdfSha512;
                $body
            }
        }
    };
}

#[cfg(test)]
pub(crate) use {with_kdf, with_kem};

/// Generates a key pair for `kem`.
pub fn generate(kem: KemId) -> Result<KeyPair, CryptoError> {
    match kem {
        KemId::Rsa3072 => rsa_generate(3072),
        KemId::Rsa4096 => rsa_generate(4096),
        _ => with_kem!(kem, K => hpke_generate::<K>()),
    }
}

/// Seals a 256-bit content key to `public`, bound to `aad`.
pub fn wrap(
    suite: Suite,
    public: &[u8],
    key: &[u8; 32],
    aad: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    if suite.kem.is_rsa() {
        return rsa_wrap(suite.kem, public, key, aad);
    }
    with_kem!(suite.kem, K => with_kdf!(suite.kdf, F => hpke_wrap::<K, F>(suite, public, key, aad)))
}

/// Opens what [`wrap`] sealed, with the matching secret key and the same `aad`.
pub fn unwrap(
    suite: Suite,
    secret: &[u8],
    wrapped: &[u8],
    aad: &[u8],
) -> Result<Zeroizing<[u8; 32]>, CryptoError> {
    let key = if suite.kem.is_rsa() {
        rsa_decrypt(secret, wrapped, aad)?
    } else {
        with_kem!(suite.kem, K => with_kdf!(suite.kdf, F => hpke_unwrap::<K, F>(suite, secret, wrapped, aad)?))
    };
    if key.len() != 32 {
        return Err(CryptoError::Decrypt);
    }
    // Copied straight into wiped memory: no plain array on the stack.
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(&key);
    Ok(out)
}

fn hpke_generate<K: Kem>() -> Result<KeyPair, CryptoError> {
    let (secret, public) = K::generate(&mut random::rng()).map_err(kem_error)?;
    Ok(KeyPair {
        public: K::pk_to_bytes(&public),
        secret: K::sk_to_bytes(&secret),
    })
}

fn hpke_wrap<K: Kem, F: Kdf>(
    suite: Suite,
    public: &[u8],
    key: &[u8; 32],
    aad: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let public = K::pk_from_bytes(public).map_err(kem_error)?;
    let (enc, wrapping) =
        Hpke::<K, F, ExportOnly>::send_export_base(&mut random::rng(), &public, WRAP_INFO, aad, 32)
            .map_err(kem_error)?;
    let wrapping = to_key(Zeroizing::new(wrapping))?;
    let mut wrapped = enc.as_ref().to_vec();
    wrapped.extend(aead::seal(suite.aead, &wrapping, aad, key)?);
    Ok(wrapped)
}

fn hpke_unwrap<K: Kem, F: Kdf>(
    suite: Suite,
    secret: &[u8],
    wrapped: &[u8],
    aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let (enc, sealed) = wrapped
        .split_at_checked(K::ENCAPPED_KEY_LEN)
        .ok_or(CryptoError::Decrypt)?;
    let enc = K::enc_from_bytes(enc).map_err(|_| CryptoError::Decrypt)?;
    let secret = K::sk_from_bytes(secret).map_err(kem_error)?;
    let wrapping = export::<K, F, ExportOnly>(&enc, &secret, WRAP_INFO, aad, 32)
        .map_err(|_| CryptoError::Decrypt)?;
    aead::open(suite.aead, &*to_key(wrapping)?, aad, sealed)
}

/// The receiver side of an HPKE export, for any AEAD (the vectors use several).
pub(crate) fn export<K: Kem, F: Kdf, A: Aead>(
    enc: &K::EncappedKey,
    secret: &K::PrivateKey,
    info: &[u8],
    context: &[u8],
    length: usize,
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    Hpke::<K, F, A>::receiver_export_base(enc, secret, info, context, length)
        .map(Zeroizing::new)
        .map_err(kem_error)
}

fn to_key(bytes: Zeroizing<Vec<u8>>) -> Result<Zeroizing<[u8; 32]>, CryptoError> {
    if bytes.len() != 32 {
        return Err(CryptoError::InvalidLength);
    }
    let mut key = Zeroizing::new([0u8; 32]);
    key.copy_from_slice(&bytes);
    Ok(key)
}

fn kem_error(error: hpke_ng::HpkeError) -> CryptoError {
    CryptoError::Kem(error.to_string())
}

fn rsa_generate(bits: usize) -> Result<KeyPair, CryptoError> {
    let secret = RsaPrivateKey::new(&mut random::rng(), bits)
        .map_err(|error| CryptoError::Kem(error.to_string()))?;
    let public = RsaPublicKey::from(&secret)
        .to_public_key_der()
        .map_err(|error| CryptoError::Kem(error.to_string()))?;
    let secret = secret
        .to_pkcs8_der()
        .map_err(|error| CryptoError::Kem(error.to_string()))?;
    Ok(KeyPair {
        public: public.as_bytes().to_vec(),
        secret: Zeroizing::new(secret.as_bytes().to_vec()),
    })
}

fn rsa_wrap(
    kem: KemId,
    public: &[u8],
    key: &[u8; 32],
    label: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    use rsa::traits::PublicKeyParts;
    let public = RsaPublicKey::from_public_key_der(public)
        .map_err(|error| CryptoError::Kem(error.to_string()))?;
    let expected = if kem == KemId::Rsa3072 { 3072 } else { 4096 };
    if public.n_bits_precision() as usize != expected {
        return Err(CryptoError::InvalidKey);
    }
    public
        .encrypt(
            &mut random::rng(),
            Oaep::<Sha256>::new_with_label(label.to_vec()),
            key,
        )
        .map_err(|_| CryptoError::Encrypt)
}

/// RSA-OAEP-SHA-256 decryption with `label`; also used by the Wycheproof vectors.
pub(crate) fn rsa_decrypt(
    secret: &[u8],
    ciphertext: &[u8],
    label: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let secret = RsaPrivateKey::from_pkcs8_der(secret)
        .map_err(|error| CryptoError::Kem(error.to_string()))?;
    secret
        .decrypt(Oaep::<Sha256>::new_with_label(label.to_vec()), ciphertext)
        .map(Zeroizing::new)
        .map_err(|_| CryptoError::Decrypt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AeadId, KdfId};

    fn round_trip(suite: Suite, pair: &KeyPair) {
        let key = random::key().unwrap();
        let aad = b"lockshot/v1/content-key/0123456789abcdef";
        let wrapped = wrap(suite, &pair.public, &key, aad).unwrap();
        let opened = unwrap(suite, &pair.secret, &wrapped, aad).unwrap();
        assert_eq!(*opened, *key, "{suite:?}");
        assert!(
            unwrap(
                suite,
                &pair.secret,
                &wrapped,
                b"lockshot/v1/content-key/other"
            )
            .is_err(),
            "{suite:?} must bind the AAD"
        );
        let mut tampered = wrapped.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(unwrap(suite, &pair.secret, &tampered, aad).is_err());
    }

    /// Seal, then open, for every KEM with every KDF and AEAD (RSA once per size).
    #[test]
    fn every_suite_seals_and_reopens() {
        for kem in KemId::ALL.into_iter().filter(|kem| !kem.is_rsa()) {
            let pair = generate(kem).unwrap();
            for kdf in KdfId::ALL {
                for aead in AeadId::ALL {
                    round_trip(Suite { kem, kdf, aead }, &pair);
                }
            }
        }
    }

    #[test]
    fn rsa_seals_and_reopens() {
        for kem in [KemId::Rsa3072, KemId::Rsa4096] {
            let pair = generate(kem).unwrap();
            round_trip(
                Suite {
                    kem,
                    ..Suite::DEFAULT
                },
                &pair,
            );
        }
    }

    #[test]
    fn another_key_pair_cannot_open() {
        let suite = Suite::DEFAULT;
        let (mine, theirs) = (generate(suite.kem).unwrap(), generate(suite.kem).unwrap());
        let key = random::key().unwrap();
        let wrapped = wrap(suite, &mine.public, &key, b"aad").unwrap();
        assert!(unwrap(suite, &theirs.secret, &wrapped, b"aad").is_err());
    }
}
