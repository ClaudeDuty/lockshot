//! Randomness from the operating system.

use zeroize::Zeroizing;

use crate::CryptoError;

/// `N` random bytes.
pub fn array<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|_| CryptoError::Random)?;
    Ok(bytes)
}

/// A random 256-bit secret key, wiped when dropped.
pub fn key() -> Result<Zeroizing<[u8; 32]>, CryptoError> {
    let mut key = Zeroizing::new([0u8; 32]);
    getrandom::fill(key.as_mut()).map_err(|_| CryptoError::Random)?;
    Ok(key)
}

/// The operating system's generator, in the form the HPKE and RSA libraries take.
pub(crate) fn rng() -> getrandom::rand_core::UnwrapErr<getrandom::SysRng> {
    getrandom::rand_core::UnwrapErr(getrandom::SysRng)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_different_values() {
        assert_ne!(array::<16>().unwrap(), array::<16>().unwrap());
        assert_ne!(*key().unwrap(), *key().unwrap());
    }
}
