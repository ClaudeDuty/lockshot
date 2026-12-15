//! Key derivation (HKDF) and message authentication (HMAC).

use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Sha256, Sha384, Sha512};

use crate::{CryptoError, KdfId};

/// Fills `output` with key material derived from `ikm` (RFC 5869).
pub fn hkdf(
    kdf: KdfId,
    ikm: &[u8],
    salt: &[u8],
    info: &[u8],
    output: &mut [u8],
) -> Result<(), CryptoError> {
    let result = match kdf {
        KdfId::HkdfSha256 => Hkdf::<Sha256>::new(Some(salt), ikm).expand(info, output),
        KdfId::HkdfSha384 => Hkdf::<Sha384>::new(Some(salt), ikm).expand(info, output),
        KdfId::HkdfSha512 => Hkdf::<Sha512>::new(Some(salt), ikm).expand(info, output),
    };
    result.map_err(|_| CryptoError::InvalidLength)
}

/// The HMAC of `data` under `key`, with the suite's hash.
pub fn hmac(kdf: KdfId, key: &[u8], data: &[u8]) -> Vec<u8> {
    fn tag<M: Mac + KeyInit>(key: &[u8], data: &[u8]) -> Vec<u8> {
        let mut mac = <M as KeyInit>::new_from_slice(key).expect("HMAC takes keys of any length");
        mac.update(data);
        mac.finalize().into_bytes().to_vec()
    }
    match kdf {
        KdfId::HkdfSha256 => tag::<Hmac<Sha256>>(key, data),
        KdfId::HkdfSha384 => tag::<Hmac<Sha384>>(key, data),
        KdfId::HkdfSha512 => tag::<Hmac<Sha512>>(key, data),
    }
}

/// The SHA-256 of public data, to recognize it later (a public key pinned outside the gallery).
/// Not for secrets: it has no key.
pub fn fingerprint(data: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    Sha256::digest(data).into()
}

/// Checks an HMAC in constant time.
pub fn verify_hmac(kdf: KdfId, key: &[u8], data: &[u8], tag: &[u8]) -> bool {
    fn verify<M: Mac + KeyInit>(key: &[u8], data: &[u8], tag: &[u8]) -> bool {
        let mut mac = <M as KeyInit>::new_from_slice(key).expect("HMAC takes keys of any length");
        mac.update(data);
        mac.verify_slice(tag).is_ok()
    }
    match kdf {
        KdfId::HkdfSha256 => verify::<Hmac<Sha256>>(key, data, tag),
        KdfId::HkdfSha384 => verify::<Hmac<Sha384>>(key, data, tag),
        KdfId::HkdfSha512 => verify::<Hmac<Sha512>>(key, data, tag),
    }
}

#[cfg(test)]
mod tests {
    /// FIPS 180-2, appendix B.1: SHA-256 of "abc".
    #[test]
    fn fingerprints_are_sha_256() {
        let expected = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ];
        assert_eq!(super::fingerprint(b"abc"), expected);
    }

    use super::*;

    #[test]
    fn verifies_its_own_tags_only() {
        for kdf in KdfId::ALL {
            let tag = hmac(kdf, b"key", b"data");
            assert!(verify_hmac(kdf, b"key", b"data", &tag));
            assert!(!verify_hmac(kdf, b"key", b"date", &tag));
            assert!(!verify_hmac(kdf, b"kez", b"data", &tag));
        }
    }
}
