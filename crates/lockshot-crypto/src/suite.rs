//! Algorithm identifiers. Each is stored with the data it protects, so the program can change
//! algorithms later and still read everything written before.
//!
//! Codes come from the IANA HPKE registry where one exists; the rest use the private range.

/// Public-key algorithm that seals each capture's content key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KemId {
    MlKem1024,
    MlKem768,
    XWing,
    X25519,
    X448,
    P256,
    P384,
    P521,
    Rsa3072,
    Rsa4096,
}

/// Hash of the key derivation (HKDF) and the authentication (HMAC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KdfId {
    HkdfSha256,
    HkdfSha384,
    HkdfSha512,
}

/// Authenticated cipher for the content and the key wrapping, always with 256-bit keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AeadId {
    Aes256Gcm,
    ChaCha20Poly1305,
    Serpent256Gcm,
    Twofish256Gcm,
    Camellia256Gcm,
}

impl KemId {
    pub const ALL: [KemId; 10] = [
        KemId::MlKem1024,
        KemId::MlKem768,
        KemId::XWing,
        KemId::X25519,
        KemId::X448,
        KemId::P256,
        KemId::P384,
        KemId::P521,
        KemId::Rsa3072,
        KemId::Rsa4096,
    ];

    pub const fn code(self) -> u16 {
        match self {
            KemId::P256 => 0x0010,
            KemId::P384 => 0x0011,
            KemId::P521 => 0x0012,
            KemId::X25519 => 0x0020,
            KemId::X448 => 0x0021,
            KemId::MlKem768 => 0x0041,
            KemId::MlKem1024 => 0x0042,
            KemId::XWing => 0x647a,
            // Not HPKE: RSA-OAEP-SHA-256 wraps the key directly. Private-use codes.
            KemId::Rsa3072 => 0xff30,
            KemId::Rsa4096 => 0xff40,
        }
    }

    pub fn from_code(code: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|kem| kem.code() == code)
    }

    /// Whether the algorithm resists quantum computers; the others are shown with a warning.
    pub const fn post_quantum(self) -> bool {
        matches!(self, KemId::MlKem1024 | KemId::MlKem768 | KemId::XWing)
    }

    pub const fn is_rsa(self) -> bool {
        matches!(self, KemId::Rsa3072 | KemId::Rsa4096)
    }
}

impl KdfId {
    pub const ALL: [KdfId; 3] = [KdfId::HkdfSha256, KdfId::HkdfSha384, KdfId::HkdfSha512];

    pub const fn code(self) -> u16 {
        match self {
            KdfId::HkdfSha256 => 0x0001,
            KdfId::HkdfSha384 => 0x0002,
            KdfId::HkdfSha512 => 0x0003,
        }
    }

    pub fn from_code(code: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|kdf| kdf.code() == code)
    }
}

impl AeadId {
    pub const ALL: [AeadId; 5] = [
        AeadId::Aes256Gcm,
        AeadId::ChaCha20Poly1305,
        AeadId::Serpent256Gcm,
        AeadId::Twofish256Gcm,
        AeadId::Camellia256Gcm,
    ];

    pub const fn code(self) -> u16 {
        match self {
            AeadId::Aes256Gcm => 0x0002,
            AeadId::ChaCha20Poly1305 => 0x0003,
            // Not in the HPKE registry. Private-use codes.
            AeadId::Serpent256Gcm => 0xff01,
            AeadId::Twofish256Gcm => 0xff02,
            AeadId::Camellia256Gcm => 0xff03,
        }
    }

    pub fn from_code(code: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|aead| aead.code() == code)
    }
}

/// The three algorithms used together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Suite {
    pub kem: KemId,
    pub kdf: KdfId,
    pub aead: AeadId,
}

impl Suite {
    /// ML-KEM-1024, HKDF-SHA-384 and AES-256-GCM: the CNSA 2.0 profile.
    pub const DEFAULT: Suite = Suite {
        kem: KemId::MlKem1024,
        kdf: KdfId::HkdfSha384,
        aead: AeadId::Aes256Gcm,
    };

    /// Six bytes: KEM, KDF and AEAD codes, big-endian.
    pub fn to_bytes(self) -> [u8; 6] {
        let [a, b] = self.kem.code().to_be_bytes();
        let [c, d] = self.kdf.code().to_be_bytes();
        let [e, f] = self.aead.code().to_be_bytes();
        [a, b, c, d, e, f]
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let code = |i: usize| Some(u16::from_be_bytes([*bytes.get(i)?, *bytes.get(i + 1)?]));
        if bytes.len() != 6 {
            return None;
        }
        Some(Suite {
            kem: KemId::from_code(code(0)?)?,
            kdf: KdfId::from_code(code(2)?)?,
            aead: AeadId::from_code(code(4)?)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_suite_round_trips_through_bytes() {
        for kem in KemId::ALL {
            for kdf in KdfId::ALL {
                for aead in AeadId::ALL {
                    let suite = Suite { kem, kdf, aead };
                    assert_eq!(Suite::from_bytes(&suite.to_bytes()), Some(suite));
                }
            }
        }
    }

    #[test]
    fn the_default_is_cnsa_2() {
        assert_eq!(
            Suite::DEFAULT.to_bytes(),
            [0x00, 0x42, 0x00, 0x02, 0x00, 0x02]
        );
        assert!(Suite::DEFAULT.kem.post_quantum());
    }

    #[test]
    fn unknown_codes_are_rejected() {
        assert_eq!(Suite::from_bytes(&[0x12, 0x34, 0, 2, 0, 2]), None);
        assert_eq!(Suite::from_bytes(&[0, 0x42, 0, 2, 0]), None);
    }
}
