//! Turning the password into a key with Argon2id (RFC 9106).

use std::time::{Duration, Instant};

use argon2::{Algorithm, Argon2, Version};
use zeroize::Zeroizing;

use crate::CryptoError;

/// Cost settings, stored with each password slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Argon2Params {
    /// Memory in KiB.
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Argon2Params {
    /// 128 MiB with 4 lanes; iterations come from [`calibrate`].
    pub const MEMORY_KIB: u32 = 128 * 1024;
    pub const PARALLELISM: u32 = 4;
}

/// Derives a 256-bit key from the password and a random salt.
pub fn derive(
    password: &[u8],
    salt: &[u8],
    params: Argon2Params,
) -> Result<Zeroizing<[u8; 32]>, CryptoError> {
    derive_with(password, salt, &[], &[], params)
}

/// Argon2id with the optional secret and associated data of RFC 9106 (used by its vector).
pub(crate) fn derive_with(
    password: &[u8],
    salt: &[u8],
    secret: &[u8],
    associated: &[u8],
    params: Argon2Params,
) -> Result<Zeroizing<[u8; 32]>, CryptoError> {
    let mut builder = argon2::ParamsBuilder::new();
    builder
        .m_cost(params.memory_kib)
        .t_cost(params.iterations)
        .p_cost(params.parallelism)
        .output_len(32);
    if !associated.is_empty() {
        builder
            .data(argon2::AssociatedData::new(associated).map_err(|_| CryptoError::InvalidLength)?);
    }
    let argon_params = builder.build().map_err(|_| CryptoError::InvalidLength)?;
    let argon = if secret.is_empty() {
        Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params)
    } else {
        Argon2::new_with_secret(secret, Algorithm::Argon2id, Version::V0x13, argon_params)
            .map_err(|_| CryptoError::InvalidLength)?
    };
    let mut key = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(password, salt, key.as_mut())
        .map_err(|_| CryptoError::InvalidLength)?;
    Ok(key)
}

/// Finds how many iterations take about `target` on this machine (at least 1), with the
/// given memory and lanes. Run once, when the password is created or changed.
pub fn calibrate(target: Duration, memory_kib: u32, parallelism: u32) -> Argon2Params {
    let one = Argon2Params {
        memory_kib,
        iterations: 1,
        parallelism,
    };
    let start = Instant::now();
    let _ = derive(b"calibration", &[0u8; 16], one);
    let per_iteration = start.elapsed().max(Duration::from_millis(1));
    let iterations = (target.as_secs_f64() / per_iteration.as_secs_f64()).round() as u32;
    Argon2Params {
        iterations: iterations.max(1),
        ..one
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 9106, section 5.3: Argon2id with secret and associated data.
    #[test]
    fn matches_rfc_9106() {
        let params = Argon2Params {
            memory_kib: 32,
            iterations: 3,
            parallelism: 4,
        };
        let key = derive_with(&[1; 32], &[2; 16], &[3; 8], &[4; 12], params).unwrap();
        let expected = [
            0x0d, 0x64, 0x0d, 0xf5, 0x8d, 0x78, 0x76, 0x6c, 0x08, 0xc0, 0x37, 0xa3, 0x4a, 0x8b,
            0x53, 0xc9, 0xd0, 0x1e, 0xf0, 0x45, 0x2d, 0x75, 0xb6, 0x5e, 0xb5, 0x25, 0x20, 0xe9,
            0x6b, 0x01, 0xe6, 0x59,
        ];
        assert_eq!(*key, expected);
    }

    #[test]
    fn different_passwords_and_salts_give_different_keys() {
        let params = Argon2Params {
            memory_kib: 64,
            iterations: 1,
            parallelism: 1,
        };
        let a = derive(b"one", &[0; 16], params).unwrap();
        assert_ne!(*a, *derive(b"two", &[0; 16], params).unwrap());
        assert_ne!(*a, *derive(b"one", &[1; 16], params).unwrap());
        assert_eq!(*a, *derive(b"one", &[0; 16], params).unwrap());
    }

    #[test]
    fn calibration_gives_at_least_one_iteration() {
        let params = calibrate(Duration::from_millis(1), 64, 1);
        assert!(params.iterations >= 1);
        assert_eq!((params.memory_kib, params.parallelism), (64, 1));
    }
}
