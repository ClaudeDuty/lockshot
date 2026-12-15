//! The algorithm choices a new gallery offers, as the creation screen lists them: the
//! public-key algorithm first, and in an advanced panel the cipher and the HKDF hash, each in
//! the order of `lockshot-crypto`'s lists, with their notes and warnings.

pub use lockshot_crypto::Suite;
use lockshot_crypto::{AeadId, KdfId, KemId};

/// The public-key algorithms, in the order the screen lists them.
pub const KEMS: [KemId; 10] = KemId::ALL;
/// The ciphers of the advanced panel.
pub const AEADS: [AeadId; 5] = AeadId::ALL;
/// The HKDF hashes of the advanced panel.
pub const KDFS: [KdfId; 3] = KdfId::ALL;

/// Positions of the three choices in [`KEMS`], [`KDFS`] and [`AEADS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choices {
    pub kem: usize,
    pub kdf: usize,
    pub aead: usize,
}

impl Choices {
    /// What the screen starts with: [`Suite::DEFAULT`].
    pub fn default_suite() -> Choices {
        Choices::of(Suite::DEFAULT)
    }

    pub fn of(suite: Suite) -> Choices {
        let position = |found: Option<usize>| found.unwrap_or(0);
        Choices {
            kem: position(KEMS.iter().position(|&kem| kem == suite.kem)),
            kdf: position(KDFS.iter().position(|&kdf| kdf == suite.kdf)),
            aead: position(AEADS.iter().position(|&aead| aead == suite.aead)),
        }
    }

    /// The suite chosen, or the default when a position is out of range.
    pub fn suite(self) -> Suite {
        match (KEMS.get(self.kem), KDFS.get(self.kdf), AEADS.get(self.aead)) {
            (Some(&kem), Some(&kdf), Some(&aead)) => Suite { kem, kdf, aead },
            _ => Suite::DEFAULT,
        }
    }
}

/// The texts of the three lists, in their order: each algorithm's name, the default ones
/// marked recommended.
pub fn option_texts(localizer: &lockshot_i18n::Localizer) -> [Vec<String>; 3] {
    let text = |id: &str, recommended: bool| {
        let name = localizer.message(id, None);
        if recommended {
            let mut args = lockshot_i18n::FluentArgs::new();
            args.set("name", name);
            localizer.message("algorithm-recommended", Some(&args))
        } else {
            name
        }
    };
    let default = Suite::DEFAULT;
    [
        KEMS.iter()
            .map(|&kem| text(kem_message(kem), kem == default.kem))
            .collect(),
        KDFS.iter()
            .map(|&kdf| text(kdf_message(kdf), kdf == default.kdf))
            .collect(),
        AEADS
            .iter()
            .map(|&aead| text(aead_message(aead), aead == default.aead))
            .collect(),
    ]
}

/// The Fluent message naming a public-key algorithm.
pub fn kem_message(kem: KemId) -> &'static str {
    match kem {
        KemId::MlKem1024 => "algorithm-ml-kem-1024",
        KemId::MlKem768 => "algorithm-ml-kem-768",
        KemId::XWing => "algorithm-x-wing",
        KemId::X25519 => "algorithm-x25519",
        KemId::X448 => "algorithm-x448",
        KemId::P256 => "algorithm-p-256",
        KemId::P384 => "algorithm-p-384",
        KemId::P521 => "algorithm-p-521",
        KemId::Rsa3072 => "algorithm-rsa-3072",
        KemId::Rsa4096 => "algorithm-rsa-4096",
    }
}

/// The Fluent message naming a cipher.
pub fn aead_message(aead: AeadId) -> &'static str {
    match aead {
        AeadId::Aes256Gcm => "algorithm-aes-256-gcm",
        AeadId::ChaCha20Poly1305 => "algorithm-chacha20-poly1305",
        AeadId::Serpent256Gcm => "algorithm-serpent-256-gcm",
        AeadId::Twofish256Gcm => "algorithm-twofish-256-gcm",
        AeadId::Camellia256Gcm => "algorithm-camellia-256-gcm",
    }
}

/// The Fluent message naming an HKDF hash.
pub fn kdf_message(kdf: KdfId) -> &'static str {
    match kdf {
        KdfId::HkdfSha256 => "algorithm-hkdf-sha-256",
        KdfId::HkdfSha384 => "algorithm-hkdf-sha-384",
        KdfId::HkdfSha512 => "algorithm-hkdf-sha-512",
    }
}

/// What the screen says under the choices, as Fluent message ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notes {
    /// About the public-key algorithm, and about the whole suite when it is the CNSA 2.0 one.
    pub notes: Vec<&'static str>,
    /// Shown as warnings: no protection against quantum computers, and RSA's library caveats.
    pub warnings: Vec<&'static str>,
}

/// The notes and warnings for `suite`.
pub fn notes(suite: Suite) -> Notes {
    let about = match suite.kem {
        KemId::MlKem1024 => "algorithm-note-ml-kem-1024",
        KemId::MlKem768 => "algorithm-note-ml-kem-768",
        KemId::XWing => "algorithm-note-x-wing",
        KemId::X25519 | KemId::X448 => "algorithm-note-curve",
        KemId::P256 | KemId::P521 => "algorithm-note-nist",
        KemId::P384 => "algorithm-note-p-384",
        KemId::Rsa3072 | KemId::Rsa4096 => "algorithm-note-rsa",
    };
    let mut notes = vec![about];
    if suite == Suite::DEFAULT {
        notes.push("algorithm-note-cnsa");
    }
    let mut warnings = Vec::new();
    if !suite.kem.post_quantum() {
        warnings.push("algorithm-warning-quantum");
    }
    if suite.kem.is_rsa() {
        warnings.push("algorithm-warning-rsa");
    }
    Notes { notes, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lockshot_i18n::{Locale, Localizer};

    #[test]
    fn the_screen_starts_on_the_default_suite() {
        let choices = Choices::default_suite();
        assert_eq!(choices.suite(), Suite::DEFAULT);
        assert_eq!(choices.kem, 0, "ML-KEM-1024 comes first");
        let out_of_range = Choices { kem: 99, ..choices };
        assert_eq!(out_of_range.suite(), Suite::DEFAULT);
    }

    #[test]
    fn every_suite_survives_the_screen() {
        for kem in KEMS {
            for kdf in KDFS {
                for aead in AEADS {
                    let suite = Suite { kem, kdf, aead };
                    assert_eq!(Choices::of(suite).suite(), suite);
                }
            }
        }
    }

    #[test]
    fn only_post_quantum_algorithms_go_without_the_warning() {
        let with = |kem| {
            notes(Suite {
                kem,
                ..Suite::DEFAULT
            })
        };
        for kem in KEMS {
            let quantum = with(kem).warnings.contains(&"algorithm-warning-quantum");
            assert_eq!(quantum, !kem.post_quantum(), "{kem:?}");
        }
        assert_eq!(
            with(KemId::Rsa4096).warnings,
            ["algorithm-warning-quantum", "algorithm-warning-rsa"]
        );
        assert_eq!(
            notes(Suite::DEFAULT).notes,
            ["algorithm-note-ml-kem-1024", "algorithm-note-cnsa"]
        );
        let chacha = Suite {
            aead: AeadId::ChaCha20Poly1305,
            ..Suite::DEFAULT
        };
        assert_eq!(notes(chacha).notes, ["algorithm-note-ml-kem-1024"]);
    }

    #[test]
    fn the_default_algorithms_are_marked_recommended() {
        let localizer = Localizer::new(Locale::EnUs).unwrap();
        let [kems, kdfs, aeads] = option_texts(&localizer);
        assert_eq!(kems[0], "ML-KEM-1024 (Recommended)");
        assert_eq!(kems[1], "ML-KEM-768");
        assert_eq!(kdfs[1], "HKDF-SHA-384 (Recommended)");
        assert_eq!(aeads[0], "AES-256-GCM (Recommended)");
        assert_eq!(aeads[1], "ChaCha20-Poly1305");
    }

    #[test]
    fn every_name_and_note_is_translated() {
        let mut ids: Vec<&str> = KEMS.into_iter().map(kem_message).collect();
        ids.extend(AEADS.into_iter().map(aead_message));
        ids.extend(KDFS.into_iter().map(kdf_message));
        for kem in KEMS {
            let notes = notes(Suite {
                kem,
                ..Suite::DEFAULT
            });
            ids.extend(notes.notes);
            ids.extend(notes.warnings);
        }
        for locale in Locale::ALL {
            let localizer = Localizer::new(locale).unwrap();
            for id in &ids {
                assert_ne!(localizer.message(id, None), *id, "{}: {id}", locale.tag());
            }
        }
    }
}
