//! Authenticated encryption. Every sealed object is `nonce (12) || ciphertext || tag (16)`,
//! with a fresh random nonce each time, so a nonce is never reused with a key.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::aes::Aes256;
use aes_gcm::{AesGcm, Nonce};
use zeroize::Zeroizing;

use crate::{AeadId, CryptoError, random};

pub const NONCE_LEN: usize = 12;
pub const TAG_LEN: usize = 16;

type Camellia256Gcm = AesGcm<camellia::Camellia256, aes_gcm::aead::consts::U12>;

/// Encrypts `plaintext` bound to `aad`.
pub fn seal(
    aead: AeadId,
    key: &[u8; 32],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let nonce: [u8; NONCE_LEN] = random::array()?;
    let mut sealed = nonce.to_vec();
    sealed.extend(seal_with_nonce(aead, key, &nonce, aad, plaintext)?);
    Ok(sealed)
}

/// Decrypts what [`seal`] produced; fails if anything was changed, including `aad`.
pub fn open(
    aead: AeadId,
    key: &[u8; 32],
    aad: &[u8],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    if sealed.len() < NONCE_LEN + TAG_LEN {
        return Err(CryptoError::Decrypt);
    }
    let (nonce, ciphertext) = sealed.split_at(NONCE_LEN);
    let nonce: &[u8; NONCE_LEN] = nonce.try_into().expect("split at the nonce length");
    open_with_nonce(aead, key, nonce, aad, ciphertext)
}

/// `ciphertext || tag` for a given nonce. Only [`seal`] picks nonces outside the tests.
pub(crate) fn seal_with_nonce(
    aead: AeadId,
    key: &[u8; 32],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let payload = Payload {
        msg: plaintext,
        aad,
    };
    let nonce = Nonce::from(*nonce);
    let result = match aead {
        AeadId::Aes256Gcm => cipher::<AesGcm<Aes256, _>>(key)?.encrypt(&nonce, payload),
        AeadId::ChaCha20Poly1305 => {
            let nonce = chacha20poly1305::Nonce::from(<[u8; NONCE_LEN]>::from(nonce));
            cipher::<chacha20poly1305::ChaCha20Poly1305>(key)?.encrypt(&nonce, payload)
        }
        AeadId::Serpent256Gcm => wide::<serpent::Serpent>(key)?.encrypt(&nonce, payload),
        AeadId::Twofish256Gcm => wide::<twofish::Twofish>(key)?.encrypt(&nonce, payload),
        AeadId::Camellia256Gcm => cipher::<Camellia256Gcm>(key)?.encrypt(&nonce, payload),
    };
    result.map_err(|_| CryptoError::Encrypt)
}

pub(crate) fn open_with_nonce(
    aead: AeadId,
    key: &[u8; 32],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let payload = Payload {
        msg: ciphertext,
        aad,
    };
    let nonce = Nonce::from(*nonce);
    let result = match aead {
        AeadId::Aes256Gcm => cipher::<AesGcm<Aes256, _>>(key)?.decrypt(&nonce, payload),
        AeadId::ChaCha20Poly1305 => {
            let nonce = chacha20poly1305::Nonce::from(<[u8; NONCE_LEN]>::from(nonce));
            cipher::<chacha20poly1305::ChaCha20Poly1305>(key)?.decrypt(&nonce, payload)
        }
        AeadId::Serpent256Gcm => wide::<serpent::Serpent>(key)?.decrypt(&nonce, payload),
        AeadId::Twofish256Gcm => wide::<twofish::Twofish>(key)?.decrypt(&nonce, payload),
        AeadId::Camellia256Gcm => cipher::<Camellia256Gcm>(key)?.decrypt(&nonce, payload),
    };
    result.map(Zeroizing::new).map_err(|_| CryptoError::Decrypt)
}

fn cipher<C: KeyInit>(key: &[u8; 32]) -> Result<C, CryptoError> {
    C::new_from_slice(key).map_err(|_| CryptoError::InvalidKey)
}

/// GCM over a block cipher whose default key is shorter (Serpent, Twofish): the cipher is keyed
/// with the full 256 bits first, then wrapped.
fn wide<B>(key: &[u8; 32]) -> Result<AesGcm<B, aes_gcm::aead::consts::U12>, CryptoError>
where
    B: KeyInit,
    AesGcm<B, aes_gcm::aead::consts::U12>: From<B>,
{
    let block = B::new_from_slice(key).map_err(|_| CryptoError::InvalidKey)?;
    Ok(AesGcm::from(block))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cipher_round_trips_and_detects_tampering() {
        let key = [7u8; 32];
        for aead in AeadId::ALL {
            let sealed = seal(aead, &key, b"lockshot/v1/test", b"hello").unwrap();
            assert_eq!(sealed.len(), NONCE_LEN + 5 + TAG_LEN);
            let opened = open(aead, &key, b"lockshot/v1/test", &sealed).unwrap();
            assert_eq!(opened.as_slice(), b"hello", "{aead:?}");

            let mut tampered = sealed.clone();
            *tampered.last_mut().unwrap() ^= 1;
            assert!(open(aead, &key, b"lockshot/v1/test", &tampered).is_err());
            assert!(open(aead, &key, b"lockshot/v1/other", &sealed).is_err());
            assert!(open(aead, &[8u8; 32], b"lockshot/v1/test", &sealed).is_err());
        }
    }

    #[test]
    fn nonces_are_fresh() {
        let key = [1u8; 32];
        let a = seal(AeadId::Aes256Gcm, &key, b"", b"same").unwrap();
        let b = seal(AeadId::Aes256Gcm, &key, b"", b"same").unwrap();
        assert_ne!(a[..NONCE_LEN], b[..NONCE_LEN]);
    }

    #[test]
    fn short_input_is_rejected() {
        assert!(open(AeadId::Aes256Gcm, &[0; 32], b"", &[0; 27]).is_err());
    }

    #[test]
    fn ciphers_differ() {
        let (key, nonce) = ([3u8; 32], [4u8; NONCE_LEN]);
        let outputs: Vec<_> = AeadId::ALL
            .iter()
            .map(|aead| seal_with_nonce(*aead, &key, &nonce, b"", b"sixteen byte msg").unwrap())
            .collect();
        for (i, a) in outputs.iter().enumerate() {
            for b in &outputs[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }
}
