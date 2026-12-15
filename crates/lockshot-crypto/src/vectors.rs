//! Official test vectors, from `tests/vectors/`:
//!
//! - RFC 9180 and draft-ietf-hpke-pq: base mode only, the fields used here. For each vector,
//!   the key pair derived from `ikmR` must match, and decapsulating `enc` must export the
//!   listed values; that runs the receiver side of our key wrapping end to end.
//! - Wycheproof (C2SP): AES-256-GCM, ChaCha20-Poly1305, HKDF, HMAC, RSA-OAEP 3072 and 4096.
//! - Block ciphers of the GCM alternatives: NESSIE (Serpent), the Twofish paper and RFC 3713
//!   (Camellia). Their GCM layer is the one the AES-GCM vectors exercise.
//!
//! RFC 9106 (Argon2id) is in `password`.

use std::collections::BTreeMap;

use hpke_ng::{Aead, Aes128Gcm, Aes256Gcm, ChaCha20Poly1305, ExportOnly, Kdf, Kem};
use serde_json::Value;

use crate::kem::{export, rsa_decrypt, with_kdf, with_kem};
use crate::{AeadId, KdfId, KemId, aead, mac};

fn load(name: &str) -> Value {
    let path = format!("{}/tests/vectors/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap()
}

fn hex(value: &Value) -> Vec<u8> {
    let text = value.as_str().unwrap_or_default();
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn hex_str(text: &str) -> Vec<u8> {
    hex(&Value::String(text.to_owned()))
}

// --- HPKE --------------------------------------------------------------------------------

/// Checks one vector with the AEAD type it was made for (the export depends on it).
fn hpke_vector<K: Kem, F: Kdf>(vector: &Value) {
    match vector["aead_id"].as_u64().unwrap() {
        1 => hpke_exports::<K, F, Aes128Gcm>(vector),
        2 => hpke_exports::<K, F, Aes256Gcm>(vector),
        3 => hpke_exports::<K, F, ChaCha20Poly1305>(vector),
        0xffff => hpke_exports::<K, F, ExportOnly>(vector),
        other => panic!("unexpected AEAD {other}"),
    }
}

fn hpke_exports<K: Kem, F: Kdf, A: Aead>(vector: &Value) {
    let (secret, public) = K::derive_key_pair(&hex(&vector["ikmR"])).unwrap();
    assert_eq!(K::pk_to_bytes(&public), hex(&vector["pkRm"]), "public key");
    // X25519 and X448 keep their secret key already clamped (RFC 7748); the vectors do not.
    let mut expected = hex(&vector["skRm"]);
    match K::ID {
        0x0020 => {
            expected[0] &= 248;
            expected[31] = (expected[31] & 127) | 64;
        }
        0x0021 => {
            expected[0] &= 252;
            expected[55] |= 128;
        }
        _ => {}
    }
    assert_eq!(*K::sk_to_bytes(&secret), expected, "secret key");
    let enc = K::enc_from_bytes(&hex(&vector["enc"])).unwrap();
    let info = hex(&vector["info"]);
    for check in vector["exports"].as_array().unwrap() {
        let length = check["L"].as_u64().unwrap() as usize;
        let exported = export::<K, F, A>(
            &enc,
            &secret,
            &info,
            &hex(&check["exporter_context"]),
            length,
        )
        .unwrap();
        assert_eq!(*exported, hex(&check["exported_value"]));
    }
}

#[test]
fn hpke_matches_rfc_9180_and_draft_ietf_hpke_pq() {
    let mut covered: BTreeMap<u16, usize> = BTreeMap::new();
    for file in ["rfc9180_base.json", "hpke_pq_base.json"] {
        for vector in load(file).as_array().unwrap() {
            let kem = KemId::from_code(vector["kem_id"].as_u64().unwrap() as u16);
            let kdf = KdfId::from_code(vector["kdf_id"].as_u64().unwrap() as u16);
            // Vectors for algorithms Lockshot does not offer (SHAKE KDFs, ML-KEM-512...).
            let (Some(kem), Some(kdf)) = (kem, kdf) else {
                continue;
            };
            with_kem!(kem, K => with_kdf!(kdf, F => hpke_vector::<K, F>(vector)));
            *covered.entry(kem.code()).or_default() += 1;
        }
    }
    // Every HPKE algorithm offered has vectors, except P-384, which neither source covers;
    // it is still checked by the seal and reopen tests.
    for kem in KemId::ALL
        .into_iter()
        .filter(|k| !k.is_rsa() && *k != KemId::P384)
    {
        assert!(covered.contains_key(&kem.code()), "no vectors for {kem:?}");
    }
}

// --- Wycheproof --------------------------------------------------------------------------

fn wycheproof_tests(file: &str) -> Vec<(Value, Value)> {
    let data = load(file);
    data["testGroups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| {
            group["tests"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |test| (group.clone(), test.clone()))
        })
        .collect()
}

fn aead_vectors(file: &str, aead_id: AeadId) {
    let mut checked = 0;
    for (group, test) in wycheproof_tests(file) {
        let key: Result<[u8; 32], _> = hex(&test["key"]).try_into();
        let nonce: Result<[u8; aead::NONCE_LEN], _> = hex(&test["iv"]).try_into();
        let (Ok(key), Ok(nonce)) = (key, nonce) else {
            continue; // Other key or nonce sizes: not used by Lockshot.
        };
        if group["tagSize"].as_u64() != Some(128) {
            continue;
        }
        let (aad, message) = (hex(&test["aad"]), hex(&test["msg"]));
        let mut sealed = hex(&test["ct"]);
        sealed.extend(hex(&test["tag"]));
        let opened = aead::open_with_nonce(aead_id, &key, &nonce, &aad, &sealed);
        match test["result"].as_str().unwrap() {
            "valid" => {
                assert_eq!(
                    aead::seal_with_nonce(aead_id, &key, &nonce, &aad, &message).unwrap(),
                    sealed,
                    "tcId {}",
                    test["tcId"]
                );
                assert_eq!(opened.unwrap().as_slice(), message, "tcId {}", test["tcId"]);
            }
            _ => assert!(opened.is_err(), "tcId {} must be rejected", test["tcId"]),
        }
        checked += 1;
    }
    assert!(checked > 20, "{file}: only {checked} vectors apply");
}

#[test]
fn aes_256_gcm_matches_wycheproof() {
    aead_vectors("wycheproof_aes_gcm_test.json", AeadId::Aes256Gcm);
}

#[test]
fn chacha20_poly1305_matches_wycheproof() {
    aead_vectors(
        "wycheproof_chacha20_poly1305_test.json",
        AeadId::ChaCha20Poly1305,
    );
}

#[test]
fn hkdf_matches_wycheproof() {
    for (file, kdf) in [
        ("wycheproof_hkdf_sha256_test.json", KdfId::HkdfSha256),
        ("wycheproof_hkdf_sha384_test.json", KdfId::HkdfSha384),
        ("wycheproof_hkdf_sha512_test.json", KdfId::HkdfSha512),
    ] {
        for (_, test) in wycheproof_tests(file) {
            let size = test["size"].as_u64().unwrap() as usize;
            let mut output = vec![0; size];
            let result = mac::hkdf(
                kdf,
                &hex(&test["ikm"]),
                &hex(&test["salt"]),
                &hex(&test["info"]),
                &mut output,
            );
            match test["result"].as_str().unwrap() {
                "valid" => {
                    result.unwrap();
                    assert_eq!(output, hex(&test["okm"]), "{file} tcId {}", test["tcId"]);
                }
                _ => assert!(result.is_err(), "{file} tcId {}", test["tcId"]),
            }
        }
    }
}

#[test]
fn hmac_matches_wycheproof() {
    for (file, kdf) in [
        ("wycheproof_hmac_sha256_test.json", KdfId::HkdfSha256),
        ("wycheproof_hmac_sha384_test.json", KdfId::HkdfSha384),
        ("wycheproof_hmac_sha512_test.json", KdfId::HkdfSha512),
    ] {
        for (_, test) in wycheproof_tests(file) {
            let tag = hex(&test["tag"]);
            let full = mac::hmac(kdf, &hex(&test["key"]), &hex(&test["msg"]));
            let matches = full.starts_with(&tag);
            let valid = test["result"].as_str() == Some("valid");
            assert_eq!(matches, valid, "{file} tcId {}", test["tcId"]);
            if valid && tag.len() == full.len() {
                assert!(mac::verify_hmac(
                    kdf,
                    &hex(&test["key"]),
                    &hex(&test["msg"]),
                    &tag
                ));
            }
        }
    }
}

#[test]
fn rsa_oaep_matches_wycheproof() {
    for file in [
        "wycheproof_rsa_oaep_3072_sha256_mgf1sha256_test.json",
        "wycheproof_rsa_oaep_4096_sha256_mgf1sha256_test.json",
    ] {
        for (group, test) in wycheproof_tests(file) {
            let secret = hex(&group["privateKeyPkcs8"]);
            let opened = rsa_decrypt(&secret, &hex(&test["ct"]), &hex(&test["label"]));
            // Known deviation of `rsa` 0.10: its OAEP decoder ignores the first octet on
            // purpose (see its test `decrypt_ignores_first_octet`), where RFC 8017 section 7.1.2
            // step 3g says to reject a non-zero one. Harmless here: anyone with the public key
            // can already encrypt. When the library starts rejecting it, this fails so the note
            // can go.
            if test["comment"] == "First byte is 1" {
                assert!(
                    opened.is_ok(),
                    "{file}: rsa now rejects a non-zero first octet"
                );
                continue;
            }
            match test["result"].as_str().unwrap() {
                "invalid" => assert!(opened.is_err(), "{file} tcId {}", test["tcId"]),
                _ => assert_eq!(
                    opened.unwrap().as_slice(),
                    hex(&test["msg"]),
                    "{file} tcId {}",
                    test["tcId"]
                ),
            }
        }
    }
}

// --- Block ciphers -----------------------------------------------------------------------

fn encrypt_block<C: serpent::cipher::KeyInit + serpent::cipher::BlockCipherEncrypt>(
    key: &[u8],
    block: &[u8],
) -> Vec<u8> {
    let cipher = C::new_from_slice(key).unwrap();
    let mut block = serpent::cipher::Array::try_from(block).unwrap();
    cipher.encrypt_block(&mut block);
    block.to_vec()
}

#[test]
fn block_ciphers_match_their_official_vectors() {
    // NESSIE, Serpent 256-bit, set 1, vector 0.
    let mut key = [0u8; 32];
    key[0] = 0x80;
    assert_eq!(
        encrypt_block::<serpent::Serpent>(&key, &[0; 16]),
        hex_str("a223aa1288463c0e2be38ebd825616c0")
    );
    // Twofish paper, 256-bit key of zeros.
    assert_eq!(
        encrypt_block::<twofish::Twofish>(&[0; 32], &[0; 16]),
        hex_str("57ff739d4dc92c1bd7fc01700cc8216f")
    );
    // RFC 3713, appendix A, Camellia 256-bit.
    assert_eq!(
        encrypt_block::<camellia::Camellia256>(
            &hex_str("0123456789abcdeffedcba987654321000112233445566778899aabbccddeeff"),
            &hex_str("0123456789abcdeffedcba9876543210")
        ),
        hex_str("9acc237dff16d76c20ef7c919e3a7509")
    );
}
