//! Byte layouts the vault stores: AADs, slot parameters and what each HMAC covers. Described
//! in `docs/FORMAT.md`; changing any of them is a format change.

use lockshot_crypto::AeadId;
use lockshot_crypto::password::Argon2Params;
use lockshot_store::{CaptureRow, KeypairRow, VersionRow};

pub const META_FORMAT: &str = "format";
pub const FORMAT_MARK: &[u8] = b"lockshot";
pub const META_GALLERY_ID: &str = "gallery_id";
pub const META_MASTER_KDF: &str = "master_kdf";
pub const META_CURRENT_KEYPAIR: &str = "current_keypair";
pub const META_HEADER_AUTH: &str = "header_auth";
/// The captures already authenticated (format 3): their `seq`s, then an HMAC over them.
pub const META_AUTHENTICATED: &str = "authenticated";
/// The gallery's name: UTF-8, in the clear and not authenticated (cosmetic).
pub const META_NAME: &str = "name";
/// Longest gallery name, in characters.
pub const NAME_MAX_CHARS: usize = 100;
pub const SLOT_PASSWORD: &str = "password";
pub const INFO_PRIVATE_KEY: &[u8] = b"lockshot/v1/private-key";
pub const INFO_AUTH: &[u8] = b"lockshot/v1/auth";

/// What an encrypted object is; part of its AAD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Frame,
    Thumbnail,
    Annotations,
    Meta,
    /// A previous scene of a re-edited capture (format 4).
    VersionThumbnail,
    VersionAnnotations,
    VersionMeta,
    ContentKey,
    /// The key of a capture's scene, when it has one of its own (format 5).
    SceneKey,
    MasterKey,
    PrivateKey,
}

impl Kind {
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Frame => "frame",
            Kind::Thumbnail => "thumbnail",
            Kind::Annotations => "annotations",
            Kind::Meta => "meta",
            Kind::VersionThumbnail => "version-thumbnail",
            Kind::VersionAnnotations => "version-annotations",
            Kind::VersionMeta => "version-meta",
            Kind::ContentKey => "content-key",
            Kind::SceneKey => "scene-key",
            Kind::MasterKey => "master-key",
            Kind::PrivateKey => "private-key",
        }
    }
}

/// `lockshot/v1/` + kind + `/` + the 16-byte id it belongs to.
pub fn aad(kind: Kind, id: &[u8; 16]) -> Vec<u8> {
    let mut aad = format!("lockshot/v1/{}/", kind.name()).into_bytes();
    aad.extend_from_slice(id);
    aad
}

/// The AAD of a key pair's object: the gallery id, then the key pair id (8 bytes, big-endian).
pub fn keypair_aad(kind: Kind, gallery_id: &[u8; 16], keypair_id: i64) -> Vec<u8> {
    let mut aad = aad(kind, gallery_id);
    aad.extend_from_slice(&keypair_id.to_be_bytes());
    aad
}

/// Slot parameters: version 1, memory (KiB), iterations, lanes (u32 each), AEAD code (u16).
pub fn encode_slot_params(argon: Argon2Params, aead: AeadId) -> Vec<u8> {
    let mut bytes = vec![1];
    bytes.extend_from_slice(&argon.memory_kib.to_be_bytes());
    bytes.extend_from_slice(&argon.iterations.to_be_bytes());
    bytes.extend_from_slice(&argon.parallelism.to_be_bytes());
    bytes.extend_from_slice(&aead.code().to_be_bytes());
    bytes
}

/// Most memory a slot may ask for: 4 GiB, in KiB.
pub const MAX_MEMORY_KIB: u32 = 4 * 1024 * 1024;
/// Most passes a slot may ask for.
pub const MAX_ITERATIONS: u32 = 100;
/// Most memory times passes: 16 GiB, in KiB (4 GiB allows 4 passes).
pub const MAX_WORK_KIB: u64 = 16 * 1024 * 1024;
/// Most lanes a slot may ask for.
pub const MAX_LANES: u32 = 16;

/// Whether Argon2 settings stay within what unlocking will run. Slot parameters are read
/// before anything can be authenticated, so they are bounded instead.
pub fn argon_within_bounds(argon: Argon2Params) -> bool {
    (1..=MAX_MEMORY_KIB).contains(&argon.memory_kib)
        && (1..=MAX_ITERATIONS).contains(&argon.iterations)
        && (1..=MAX_LANES).contains(&argon.parallelism)
        && u64::from(argon.memory_kib) * u64::from(argon.iterations) <= MAX_WORK_KIB
}

/// The inverse of [`encode_slot_params`]; `None` for an unknown layout or cipher, or settings
/// out of bounds.
pub fn decode_slot_params(bytes: &[u8]) -> Option<(Argon2Params, AeadId)> {
    if bytes.len() != 15 || bytes[0] != 1 {
        return None;
    }
    let word = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().expect("4 bytes"));
    let argon = Argon2Params {
        memory_kib: word(1),
        iterations: word(5),
        parallelism: word(9),
    };
    let aead = AeadId::from_code(u16::from_be_bytes([bytes[13], bytes[14]]))?;
    argon_within_bounds(argon).then_some((argon, aead))
}

/// Joins the parts an HMAC covers, each prefixed with its length so none can bleed into
/// the next.
pub fn frame_parts(parts: &[&[u8]]) -> Vec<u8> {
    let mut framed = Vec::new();
    for part in parts {
        framed.extend_from_slice(&(part.len() as u32).to_be_bytes());
        framed.extend_from_slice(part);
    }
    framed
}

pub fn keypair_message(row: &KeypairRow) -> Vec<u8> {
    let id = row.id.to_be_bytes();
    frame_parts(&[
        b"keypair",
        &id,
        &row.suite,
        &row.public_key,
        &row.wrapped_private_key,
    ])
}

/// The header: which key pair new captures are sealed to, its algorithm and public key.
pub fn header_message(gallery_id: &[u8; 16], current: &KeypairRow) -> Vec<u8> {
    let id = current.id.to_be_bytes();
    frame_parts(&[
        b"header",
        gallery_id,
        &id,
        &current.suite,
        &current.public_key,
    ])
}

/// Everything in a capture's row but `auth` (format 5), the digest of its blob included, so the
/// tag covers the frozen screen too: whoever knows a content key cannot put another image in
/// its place.
pub fn capture_message(row: &CaptureRow) -> Vec<u8> {
    let seq = row.seq.to_be_bytes();
    let keypair = row.keypair_id.to_be_bytes();
    let aead = row.content_aead.to_be_bytes();
    frame_parts(&[
        b"capture-v5",
        &row.id,
        &seq,
        &keypair,
        &aead,
        &row.wrapped_key,
        &row.scene_key,
        &row.blob_digest,
        &row.meta,
        &row.thumbnail,
        &row.annotations,
    ])
}

/// The digest of a blob as stored (format 5): SHA-256 of the encrypted frame.
pub fn blob_digest(blob: &[u8]) -> Vec<u8> {
    lockshot_crypto::mac::fingerprint(blob).to_vec()
}

/// What a capture's tag covered in formats 3 and 4: no blob digest, no scene key. Read only at
/// the first unlock of a gallery migrated to format 5, which signs every capture again.
pub fn capture_message_v3(row: &CaptureRow) -> Vec<u8> {
    let seq = row.seq.to_be_bytes();
    let keypair = row.keypair_id.to_be_bytes();
    let aead = row.content_aead.to_be_bytes();
    frame_parts(&[
        b"capture-v3",
        &row.id,
        &seq,
        &keypair,
        &aead,
        &row.wrapped_key,
        &row.meta,
        &row.thumbnail,
        &row.annotations,
    ])
}

/// What a version's tag covers (format 4): the capture and the version's number bind it to
/// its place, so it cannot be moved to another capture or renumbered.
pub fn version_message(row: &VersionRow) -> Vec<u8> {
    let number = row.number.to_be_bytes();
    frame_parts(&[
        b"capture-version",
        &row.capture_id,
        &number,
        &row.meta,
        &row.thumbnail,
        &row.annotations,
    ])
}

/// What a capture's tag covered in formats 1 and 2: no `seq`, no cipher code. Read only at the
/// first unlock of a migrated gallery, which signs every capture again with
/// [`capture_message`].
pub fn capture_message_v2(row: &CaptureRow) -> Vec<u8> {
    let keypair = row.keypair_id.to_be_bytes();
    frame_parts(&[
        b"capture",
        &row.id,
        &keypair,
        &row.wrapped_key,
        &row.meta,
        &row.thumbnail,
        &row.annotations,
    ])
}

/// The `seq`s of the authenticated captures, ascending, 8 bytes each (big-endian).
pub fn encode_seqs<'a>(seqs: impl IntoIterator<Item = &'a i64>) -> Vec<u8> {
    seqs.into_iter().flat_map(|seq| seq.to_be_bytes()).collect()
}

/// The inverse of [`encode_seqs`]; `None` unless the bytes are whole and strictly ascending.
pub fn decode_seqs(bytes: &[u8]) -> Option<Vec<i64>> {
    let (chunks, rest) = bytes.as_chunks::<8>();
    if !rest.is_empty() {
        return None;
    }
    let seqs: Vec<i64> = chunks
        .iter()
        .map(|chunk| i64::from_be_bytes(*chunk))
        .collect();
    seqs.windows(2)
        .all(|pair| pair[0] < pair[1])
        .then_some(seqs)
}

/// What the tag of the list of authenticated captures covers (format 5). Its own label tells a
/// migrated gallery whose captures were all signed again from one still waiting for it.
pub fn authenticated_message(gallery_id: &[u8; 16], seqs: &[u8]) -> Vec<u8> {
    frame_parts(&[b"authenticated-v5", gallery_id, seqs])
}

/// What that tag covered in formats 3 and 4.
pub fn authenticated_message_v3(gallery_id: &[u8; 16], seqs: &[u8]) -> Vec<u8> {
    frame_parts(&[b"authenticated", gallery_id, seqs])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aads_name_the_kind_and_the_id() {
        let id = [0xab; 16];
        let aad = aad(Kind::ContentKey, &id);
        assert!(aad.starts_with(b"lockshot/v1/content-key/"));
        assert!(aad.ends_with(&id));
        assert_ne!(aad, super::aad(Kind::Frame, &id));
        assert_ne!(aad, super::aad(Kind::ContentKey, &[0xac; 16]));
    }

    #[test]
    fn slot_params_round_trip() {
        let argon = Argon2Params {
            memory_kib: 131_072,
            iterations: 7,
            parallelism: 4,
        };
        let bytes = encode_slot_params(argon, AeadId::ChaCha20Poly1305);
        assert_eq!(bytes.len(), 15);
        assert_eq!(
            decode_slot_params(&bytes),
            Some((argon, AeadId::ChaCha20Poly1305))
        );
        assert_eq!(decode_slot_params(&bytes[1..]), None);
    }

    #[test]
    fn slot_params_out_of_bounds_are_refused() {
        let ok = Argon2Params {
            memory_kib: 128 * 1024,
            iterations: 100,
            parallelism: 4,
        };
        assert!(argon_within_bounds(ok));
        for bad in [
            Argon2Params {
                memory_kib: u32::MAX,
                ..ok
            },
            Argon2Params {
                iterations: u32::MAX,
                ..ok
            },
            Argon2Params {
                iterations: 101,
                ..ok
            },
            Argon2Params {
                memory_kib: 4 * 1024 * 1024,
                iterations: 5,
                ..ok
            },
            Argon2Params {
                parallelism: 0,
                ..ok
            },
            Argon2Params {
                parallelism: 64,
                ..ok
            },
        ] {
            assert!(!argon_within_bounds(bad), "{bad:?}");
            let bytes = encode_slot_params(bad, AeadId::Aes256Gcm);
            assert_eq!(decode_slot_params(&bytes), None);
        }
    }

    #[test]
    fn seq_lists_round_trip_and_must_ascend() {
        let bytes = encode_seqs(&[1, 7, 300]);
        assert_eq!(bytes.len(), 24);
        assert_eq!(decode_seqs(&bytes), Some(vec![1, 7, 300]));
        assert_eq!(decode_seqs(&[]), Some(vec![]));
        assert_eq!(decode_seqs(&bytes[1..]), None);
        assert_eq!(decode_seqs(&encode_seqs(&[7, 1])), None);
        assert_eq!(decode_seqs(&encode_seqs(&[7, 7])), None);
    }

    #[test]
    fn framing_keeps_parts_apart() {
        assert_ne!(frame_parts(&[b"ab", b"c"]), frame_parts(&[b"a", b"bc"]));
    }
}
