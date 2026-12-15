use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use lockshot_crypto::KemId;
use rusqlite::{Connection, params};

use super::*;

/// A fresh folder under the system's temporary folder, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "lockshot-vault-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Cheap Argon2 settings: the tests check the logic, not the cost.
const FAST: Argon2Params = Argon2Params {
    memory_kib: 64,
    iterations: 1,
    parallelism: 1,
};

fn password(text: &str) -> SecretSlice<u8> {
    SecretSlice::from(text.as_bytes().to_vec())
}

fn capture(tag: u8) -> PlainCapture {
    PlainCapture {
        frame: Zeroizing::new(vec![tag; 1000]),
        thumbnail: Zeroizing::new(vec![tag; 50]),
        annotations: Zeroizing::new(b"[]".to_vec()),
        meta: Zeroizing::new(format!("{{\"tag\":{tag}}}").into_bytes()),
    }
}

fn scene(annotations: &[u8]) -> PlainScene {
    PlainScene {
        thumbnail: Zeroizing::new(vec![9; 20]),
        annotations: Zeroizing::new(annotations.to_vec()),
        meta: Zeroizing::new(b"{\"edited\":true}".to_vec()),
    }
}

fn gallery(suite: Suite) -> TempDir {
    let dir = TempDir::new();
    create(&dir.0, &password("correct horse"), suite, FAST).unwrap();
    dir
}

#[test]
fn captures_are_sealed_without_the_password_and_read_with_it() {
    for suite in [
        Suite::DEFAULT,
        Suite {
            kem: KemId::X25519,
            kdf: KdfId::HkdfSha256,
            aead: AeadId::Serpent256Gcm,
        },
    ] {
        let dir = gallery(suite);
        assert_eq!(capture_count(&dir.0).unwrap(), 0);
        let mut sealer = Sealer::open(&dir.0).unwrap();
        let first = sealer.seal(&capture(1)).unwrap();
        let second = sealer.seal(&capture(2)).unwrap();
        assert_eq!(capture_count(&dir.0).unwrap(), 2);

        let (vault, report) = unlock(&dir.0, &password("correct horse")).unwrap();
        assert!(report.header_intact);
        assert_eq!(report.new_captures.len(), 2);
        let list = vault.captures().unwrap();
        assert_eq!(
            list.iter().map(|c| c.id).collect::<Vec<_>>(),
            [second, first]
        );
        assert_eq!(list[1].meta.as_slice(), b"{\"tag\":1}");
        let opened = vault.open(&first).unwrap();
        assert_eq!(opened.frame.as_slice(), vec![1; 1000]);
        assert_eq!(opened.thumbnail.as_slice(), vec![1; 50]);
    }
}

/// Every public-key algorithm the creation screen offers makes a gallery that seals
/// without the password and reads back with it.
#[test]
fn every_public_key_algorithm_makes_a_working_gallery() {
    for kem in KemId::ALL {
        let suite = Suite {
            kem,
            ..Suite::DEFAULT
        };
        let dir = gallery(suite);
        let id = Sealer::open(&dir.0).unwrap().seal(&capture(7)).unwrap();
        let (vault, report) = unlock(&dir.0, &password("correct horse")).unwrap();
        assert!(report.header_intact, "{kem:?}");
        let opened = vault.open(&id).unwrap();
        assert_eq!(opened.frame.as_slice(), vec![7; 1000], "{kem:?}");
    }
}

#[test]
fn nothing_is_stored_in_the_clear() {
    let dir = gallery(Suite::DEFAULT);
    let mut sealer = Sealer::open(&dir.0).unwrap();
    let mut secret = capture(0);
    secret.frame = Zeroizing::new(b"SECRET-FRAME-CONTENT".repeat(10));
    secret.meta = Zeroizing::new(b"SECRET-META".to_vec());
    sealer.seal(&secret).unwrap();
    drop(sealer);
    let mut everything = std::fs::read(dir.0.join(lockshot_store::INDEX_FILE)).unwrap();
    for entry in walk(&dir.0.join("blobs")) {
        everything.extend(std::fs::read(entry).unwrap());
    }
    let contains = |needle: &[u8]| everything.windows(needle.len()).any(|w| w == needle);
    assert!(!contains(b"SECRET-FRAME"));
    assert!(!contains(b"SECRET-META"));
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn a_wrong_password_opens_nothing() {
    let dir = gallery(Suite::DEFAULT);
    assert!(matches!(
        unlock(&dir.0, &password("wrong")),
        Err(VaultError::WrongPassword)
    ));
}

#[test]
fn captures_are_new_only_until_the_next_unlock() {
    let dir = gallery(Suite::DEFAULT);
    Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    let (_, report) = unlock(&dir.0, &password("correct horse")).unwrap();
    assert_eq!(report.new_captures.len(), 1);
    let (_, report) = unlock(&dir.0, &password("correct horse")).unwrap();
    assert!(report.new_captures.is_empty());
    assert!(report.tampered.is_empty());
}

#[test]
fn changes_on_disk_are_detected() {
    let dir = gallery(Suite::DEFAULT);
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    unlock(&dir.0, &password("correct horse")).unwrap();

    // Someone swaps the thumbnail of an authenticated capture for garbage.
    let index = Connection::open(dir.0.join(lockshot_store::INDEX_FILE)).unwrap();
    index
        .execute(
            "UPDATE captures SET thumbnail = x'00112233' WHERE id = ?1",
            [id],
        )
        .unwrap();
    let (vault, report) = unlock(&dir.0, &password("correct horse")).unwrap();
    assert_eq!(report.tampered, [id]);
    assert!(matches!(vault.open(&id), Err(VaultError::Tampered)));

    // Someone replaces the public key captures are sealed to: the gallery still opens, raises
    // the alert, lists the capture as unreadable and seals nothing more.
    index
        .execute("UPDATE keypairs SET public_key = x'00'", [])
        .unwrap();
    let (vault, report) = unlock(&dir.0, &password("correct horse")).unwrap();
    assert!(!report.header_intact);
    assert_eq!(report.untrusted_keypairs, 1);
    assert!(matches!(
        vault.seal(&capture(2)),
        Err(VaultError::Corrupt(_))
    ));
}

#[test]
fn one_unreadable_capture_does_not_hide_the_others() {
    let dir = gallery(Suite::DEFAULT);
    let mut sealer = Sealer::open(&dir.0).unwrap();
    let good = sealer.seal(&capture(1)).unwrap();
    let bad = sealer.seal(&capture(2)).unwrap();
    // Damaged before it was ever authenticated: it is signed as new but cannot be decrypted.
    open_index(&dir)
        .execute("UPDATE captures SET thumbnail = x'00' WHERE id = ?1", [bad])
        .unwrap();
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let list = vault.captures().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(state_of(&vault, &good), CaptureState::Authentic);
    assert_eq!(state_of(&vault, &bad), CaptureState::Unreadable);
    assert_eq!(list[1].meta.as_slice(), b"{\"tag\":1}");
}

#[test]
fn password_costs_are_bounded() {
    let dir = TempDir::new();
    let huge = Argon2Params {
        memory_kib: u32::MAX,
        ..FAST
    };
    assert!(matches!(
        create(&dir.0, &password(PASSWORD), Suite::DEFAULT, huge),
        Err(VaultError::InvalidCost)
    ));
    assert!(!exists(&dir.0), "nothing is written for refused settings");

    // A slot edited on disk to cost hours is skipped, not run.
    let dir = gallery(Suite::DEFAULT);
    let index = open_index(&dir);
    let params = format::encode_slot_params(huge, AeadId::Aes256Gcm);
    index
        .execute("UPDATE key_slots SET kdf_params = ?1", [params])
        .unwrap();
    assert!(matches!(
        unlock(&dir.0, &password(PASSWORD)),
        Err(VaultError::WrongPassword)
    ));
}

#[test]
fn an_interrupted_creation_does_not_block_the_folder() {
    let dir = TempDir::new();
    // What a creation that stopped before its transaction leaves: the empty schema.
    drop(lockshot_store::Store::create(&dir.0).unwrap());
    create(&dir.0, &password(PASSWORD), Suite::DEFAULT, FAST).unwrap();
    unlock(&dir.0, &password(PASSWORD)).unwrap();
}

#[test]
fn annotations_can_be_rewritten_and_captures_deleted() {
    let dir = gallery(Suite::DEFAULT);
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    let (vault, _) = unlock(&dir.0, &password("correct horse")).unwrap();
    vault
        .save_over(&id, &scene(b"[{\"kind\":\"arrow\"}]"))
        .unwrap();
    assert_eq!(
        vault.open(&id).unwrap().annotations.as_slice(),
        b"[{\"kind\":\"arrow\"}]"
    );
    drop(vault);
    let (vault, report) = unlock(&dir.0, &password("correct horse")).unwrap();
    assert!(
        report.tampered.is_empty(),
        "re-editing keeps the capture authenticated"
    );
    vault.delete(&id).unwrap();
    assert!(vault.captures().unwrap().is_empty());
}

#[test]
fn orphan_blobs_are_removed_on_unlock() {
    let dir = gallery(Suite::DEFAULT);
    std::fs::create_dir_all(dir.0.join("blobs/aa")).unwrap();
    std::fs::write(dir.0.join("blobs/aa/aaaa.blob"), b"left over").unwrap();
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(dir.0.join("blobs/aa/aaaa.blob"))
        .unwrap()
        .set_modified(hour_ago)
        .unwrap();
    let (_, report) = unlock(&dir.0, &password("correct horse")).unwrap();
    assert_eq!(report.orphans_removed, 1);
}

#[test]
fn galleries_have_a_name_readable_without_the_password() {
    let dir = gallery(Suite::DEFAULT);
    assert_eq!(name(&dir.0).unwrap(), None);
    set_name(&dir.0, "  Trabalho  ").unwrap();
    assert_eq!(name(&dir.0).unwrap().as_deref(), Some("Trabalho"));
    for bad in ["", "   ", "tab\there", &"x".repeat(101)] {
        assert!(
            matches!(set_name(&dir.0, bad), Err(VaultError::InvalidName)),
            "{bad:?}"
        );
    }
    set_name(&dir.0, &"é".repeat(100)).unwrap();
}

const PASSWORD: &str = "correct horse";

fn open_index(dir: &TempDir) -> Connection {
    Connection::open(dir.0.join(lockshot_store::INDEX_FILE)).unwrap()
}

fn state_of(vault: &Unlocked, id: &[u8; 16]) -> CaptureState {
    let list = vault.captures().unwrap();
    list.iter().find(|c| &c.id == id).unwrap().state
}

#[test]
fn changes_made_while_unlocked_are_caught_on_every_read() {
    let dir = gallery(Suite::DEFAULT);
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(state_of(&vault, &id), CaptureState::Authentic);

    open_index(&dir)
        .execute("UPDATE captures SET meta = x'00' WHERE id = ?1", [id])
        .unwrap();
    let list = vault.captures().unwrap();
    assert_eq!(list[0].state, CaptureState::Tampered);
    assert!(list[0].meta.is_empty() && list[0].thumbnail.is_empty());
    assert!(matches!(vault.open(&id), Err(VaultError::Tampered)));
    assert!(matches!(
        vault.save_over(&id, &scene(b"[]")),
        Err(VaultError::Tampered)
    ));
}

#[test]
fn a_cleared_tag_is_tampering_not_a_new_capture() {
    let dir = gallery(Suite::DEFAULT);
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    unlock(&dir.0, &password(PASSWORD)).unwrap();
    open_index(&dir)
        .execute("UPDATE captures SET auth = x'' WHERE id = ?1", [id])
        .unwrap();
    let (vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(report.tampered, [id]);
    assert!(report.new_captures.is_empty());
    // Re-editing cannot launder it either.
    assert!(matches!(
        vault.save_over(&id, &scene(b"[]")),
        Err(VaultError::Tampered)
    ));
}

#[test]
fn captures_removed_on_disk_are_reported_once() {
    let dir = gallery(Suite::DEFAULT);
    let mut sealer = Sealer::open(&dir.0).unwrap();
    let first = sealer.seal(&capture(1)).unwrap();
    let second = sealer.seal(&capture(2)).unwrap();
    let third = sealer.seal(&capture(3)).unwrap();
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    vault.delete(&third).unwrap();
    drop(vault);
    let (_, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(
        report.missing, 0,
        "deleting through the vault is not tampering"
    );

    let index = open_index(&dir);
    index
        .execute("DELETE FROM captures WHERE id = ?1", [first])
        .unwrap();
    // Renumbering a capture is a removal plus a new capture.
    index
        .execute(
            "UPDATE captures SET seq = seq + 100 WHERE id = ?1",
            [second],
        )
        .unwrap();
    let (_, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(report.missing, 2);
    assert_eq!(report.new_captures, [second]);
    let (_, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(report.missing, 0);
}

#[test]
fn captures_saved_while_unlocked() {
    let dir = gallery(Suite::DEFAULT);
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let own = vault.seal(&capture(1)).unwrap();
    let other = Sealer::open(&dir.0).unwrap().seal(&capture(2)).unwrap();
    assert_eq!(state_of(&vault, &own), CaptureState::Authentic);
    assert_eq!(state_of(&vault, &other), CaptureState::New);
    assert_eq!(vault.open(&other).unwrap().frame.as_slice(), vec![2; 1000]);
    assert!(matches!(
        vault.save_over(&other, &scene(b"[]")),
        Err(VaultError::Unauthenticated)
    ));

    assert_eq!(vault.accept_new().unwrap(), [other]);
    assert!(vault.accept_new().unwrap().is_empty());
    vault.save_over(&other, &scene(b"[1]")).unwrap();
    vault.save_over(&own, &scene(b"[2]")).unwrap();
    drop(vault);
    let (_, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert!(report.new_captures.is_empty());
    assert!(report.tampered.is_empty());
    assert_eq!(report.missing, 0);
}

#[test]
fn each_capture_keeps_its_cipher() {
    let serpent = Suite {
        kem: KemId::X25519,
        kdf: KdfId::HkdfSha256,
        aead: AeadId::Serpent256Gcm,
    };
    let dir = gallery(serpent);
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let row = vault.store.capture(&id).unwrap();
    assert_eq!(row.content_aead, AeadId::Serpent256Gcm.code());
    drop(vault);
    // The code is covered by the capture's tag.
    open_index(&dir)
        .execute("UPDATE captures SET content_aead = 2 WHERE id = ?1", [id])
        .unwrap();
    let (_, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(report.tampered, [id]);
}

#[test]
fn a_format_2_gallery_is_signed_again_at_its_first_unlock() {
    let dir = gallery(Suite::DEFAULT);
    let old = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    // Turn the gallery into what format 2 left: format 2 tags, no cipher codes, no list.
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let mut row = vault.store.capture(&old).unwrap();
    row.content_aead = 0;
    let tag = vault.keys.tag(&format::capture_message_v2(&row));
    drop(vault);
    let index = open_index(&dir);
    index
        .execute(
            "UPDATE captures SET auth = ?1, content_aead = 0 WHERE id = ?2",
            params![tag, old],
        )
        .unwrap();
    index
        .execute("DELETE FROM meta WHERE key = 'authenticated'", [])
        .unwrap();
    let fresh = Sealer::open(&dir.0).unwrap().seal(&capture(2)).unwrap();

    let (vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert!(report.header_intact);
    assert!(report.tampered.is_empty());
    assert_eq!(report.new_captures, [fresh]);
    assert_eq!(vault.open(&old).unwrap().frame.as_slice(), vec![1; 1000]);
    assert_eq!(
        vault.store.capture(&old).unwrap().content_aead,
        AeadId::Aes256Gcm.code()
    );
    drop(vault);
    let (_, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert!(report.new_captures.is_empty() && report.tampered.is_empty());

    // Deleting the list again does not make forged captures pass: format 3 tags fail the
    // format 2 check, so everything shows as tampered.
    index
        .execute("DELETE FROM meta WHERE key = 'authenticated'", [])
        .unwrap();
    let (_, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(report.tampered.len(), 2);
}

#[test]
fn a_damaged_list_of_authenticated_captures_is_refused() {
    let dir = gallery(Suite::DEFAULT);
    let index = open_index(&dir);
    let mut value: Vec<u8> = index
        .query_row(
            "SELECT value FROM meta WHERE key = 'authenticated'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    // Someone slips a capture into the list: its tag no longer matches.
    value.splice(0..0, 1i64.to_be_bytes());
    index
        .execute(
            "UPDATE meta SET value = ?1 WHERE key = 'authenticated'",
            [value],
        )
        .unwrap();
    assert!(matches!(
        unlock(&dir.0, &password(PASSWORD)),
        Err(VaultError::Corrupt(_))
    ));
}

#[test]
fn a_pinned_sealer_refuses_a_substituted_key() {
    let dir = gallery(Suite::DEFAULT);
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let pin = vault.key_fingerprint().unwrap();
    drop(vault);
    Sealer::open_pinned(&dir.0, Some(&pin))
        .unwrap()
        .seal(&capture(1))
        .unwrap();

    // Someone puts their own public key in place.
    let other = kem::generate(Suite::DEFAULT.kem).unwrap();
    open_index(&dir)
        .execute("UPDATE keypairs SET public_key = ?1", [other.public])
        .unwrap();
    assert!(matches!(
        Sealer::open_pinned(&dir.0, Some(&pin)),
        Err(VaultError::KeyChanged)
    ));
    assert!(Sealer::open(&dir.0).is_ok(), "without a pin it cannot tell");
    let (vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert!(!report.header_intact);
    assert_eq!(
        vault.key_fingerprint(),
        None,
        "a substituted key is never pinned"
    );
}

#[test]
fn saving_over_keeps_every_previous_scene() {
    let dir = gallery(Suite::DEFAULT);
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let id = vault.seal(&capture(1)).unwrap();
    assert!(vault.versions(&id).unwrap().is_empty());
    assert_eq!(vault.save_over(&id, &scene(b"[1]")).unwrap(), 1);
    assert_eq!(vault.save_over(&id, &scene(b"[2]")).unwrap(), 2);
    drop(vault);

    let (vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert!(report.tampered.is_empty());
    let opened = vault.open(&id).unwrap();
    assert_eq!(
        opened.frame.as_slice(),
        vec![1; 1000],
        "the screen never changes"
    );
    assert_eq!(opened.annotations.as_slice(), b"[2]");
    assert_eq!(opened.meta.as_slice(), b"{\"edited\":true}");
    let versions = vault.versions(&id).unwrap();
    assert_eq!(versions.len(), 2);
    let first = &versions[0];
    assert_eq!(first.number, 1);
    assert_eq!(first.scene.annotations.as_slice(), b"[]");
    assert_eq!(first.scene.thumbnail.as_slice(), vec![1; 50]);
    assert_eq!(first.scene.meta.as_slice(), b"{\"tag\":1}");
    assert_eq!(versions[1].scene.annotations.as_slice(), b"[1]");

    // Deleting the capture takes its versions with it.
    vault.delete(&id).unwrap();
    let count: i64 = open_index(&dir)
        .query_row("SELECT count(*) FROM capture_versions", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn versions_changed_on_disk_are_caught() {
    let dir = gallery(Suite::DEFAULT);
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let id = vault.seal(&capture(1)).unwrap();
    let other = vault.seal(&capture(2)).unwrap();
    for _ in 0..2 {
        vault.save_over(&id, &scene(b"[]")).unwrap();
    }
    vault.save_over(&other, &scene(b"[]")).unwrap();
    let index = open_index(&dir);
    index
        .execute_batch("CREATE TEMP TABLE saved AS SELECT * FROM capture_versions")
        .unwrap();
    let tampered = |sql: &str| {
        index.execute(sql, [id]).unwrap();
        let caught = matches!(vault.versions(&id), Err(VaultError::Tampered))
            && matches!(
                vault.save_over(&id, &scene(b"[]")),
                Err(VaultError::Tampered)
            );
        index
            .execute_batch(
                "DELETE FROM capture_versions;
                 INSERT INTO capture_versions SELECT * FROM saved;",
            )
            .unwrap();
        caught
    };
    assert!(tampered(
        "UPDATE capture_versions SET annotations = x'00' WHERE capture_id = ?1 AND number = 2"
    ));
    assert!(tampered(
        "DELETE FROM capture_versions WHERE capture_id = ?1 AND number = 1"
    ));
    assert!(tampered(
        "UPDATE capture_versions SET number = 3 WHERE capture_id = ?1 AND number = 2"
    ));
    // A version moved from another capture fails its tag.
    assert!(tampered(
        "UPDATE capture_versions SET capture_id = ?1, number = 3 WHERE number = 1 AND capture_id <> ?1"
    ));
    assert_eq!(vault.versions(&id).unwrap().len(), 2);
}

fn keypair_count(dir: &TempDir) -> i64 {
    Connection::open(dir.0.join(lockshot_store::INDEX_FILE))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM keypairs", [], |row| row.get(0))
        .unwrap()
}

fn blob_count(dir: &TempDir) -> usize {
    walk(&dir.0.join("blobs"))
        .into_iter()
        .filter(|file| file.extension().is_some_and(|ext| ext == "blob"))
        .count()
}

/// Every capture moves to the new key pair, and the gallery reopens with nothing to warn
/// about, whatever the algorithms before and after.
#[test]
fn changing_keys_keeps_every_capture_readable() {
    let targets = [
        Suite {
            kem: KemId::X25519,
            kdf: KdfId::HkdfSha256,
            aead: AeadId::ChaCha20Poly1305,
        },
        Suite {
            kem: KemId::XWing,
            kdf: KdfId::HkdfSha512,
            aead: AeadId::Camellia256Gcm,
        },
        Suite {
            kem: KemId::Rsa3072,
            ..Suite::DEFAULT
        },
        // The same algorithms: only a new key pair.
        Suite::DEFAULT,
    ];
    for target in targets {
        let dir = gallery(Suite::DEFAULT);
        let first = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
        let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
        let second = vault.seal(&capture(2)).unwrap();
        let before = vault.key_fingerprint().unwrap();
        let mut steps = Vec::new();
        let pin = vault
            .rekey(target, &mut |done, total| steps.push((done, total)))
            .unwrap();
        assert_ne!(pin, before, "{target:?}");
        assert_eq!(vault.key_fingerprint(), Some(pin));
        assert_eq!(steps.first(), Some(&(0, 2)));
        assert_eq!(steps.last(), Some(&(2, 2)));
        assert_eq!(vault.open(&first).unwrap().frame.as_slice(), vec![1; 1000]);
        drop(vault);

        assert_eq!(current_suite(&dir.0).unwrap(), target);
        assert_eq!(keypair_count(&dir), 1, "the old key pair is gone");
        let third = Sealer::open_pinned(&dir.0, Some(&pin))
            .unwrap()
            .seal(&capture(3))
            .unwrap();
        let (vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
        assert!(report.header_intact, "{target:?}");
        assert_eq!(report.untrusted_keypairs, 0);
        assert!(report.tampered.is_empty());
        assert_eq!(report.new_captures, [third]);
        for (id, tag) in [(first, 1), (second, 2), (third, 3)] {
            assert_eq!(vault.open(&id).unwrap().frame.as_slice(), vec![tag; 1000]);
        }
    }
}

/// A capture the tray program stores with the old key once the change committed is refused,
/// not stored where nobody could read it; a new sealer takes the new key.
#[test]
fn a_sealer_opened_before_the_change_stores_nothing() {
    let dir = gallery(Suite::DEFAULT);
    let mut stale = Sealer::open(&dir.0).unwrap();
    let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    vault.rekey(Suite::DEFAULT, &mut |_, _| {}).unwrap();
    let blobs = blob_count(&dir);
    assert!(matches!(
        stale.seal(&capture(1)),
        Err(VaultError::KeyChanged)
    ));
    assert_eq!(blob_count(&dir), blobs, "its blob is removed");
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    assert!(vault.accept_new().unwrap().contains(&id));
    assert_eq!(vault.open(&id).unwrap().frame.as_slice(), vec![1; 1000]);
}

/// A capture stored while the change prepares (before its transaction) moves to the new key
/// too, and stays new: the change does not vouch for it.
#[test]
fn a_capture_stored_during_the_change_moves_along() {
    let dir = gallery(Suite::DEFAULT);
    Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let mut sealer = Sealer::open(&dir.0).unwrap();
    let mut meanwhile = None;
    let target = Suite {
        kem: KemId::P384,
        ..Suite::DEFAULT
    };
    vault
        .rekey(target, &mut |done, _| {
            if done == 0 {
                meanwhile = Some(sealer.seal(&capture(9)).unwrap());
            }
        })
        .unwrap();
    let meanwhile = meanwhile.unwrap();
    drop(vault);
    assert_eq!(keypair_count(&dir), 1);
    let (vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert!(report.header_intact && report.tampered.is_empty());
    assert_eq!(report.new_captures, [meanwhile]);
    assert_eq!(
        vault.open(&meanwhile).unwrap().frame.as_slice(),
        vec![9; 1000]
    );
}

/// With a capture changed on disk, keys do not change: signing it again would hide the change.
#[test]
fn a_gallery_with_alerts_keeps_its_keys() {
    let dir = gallery(Suite::DEFAULT);
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    unlock(&dir.0, &password(PASSWORD)).unwrap();
    Connection::open(dir.0.join(lockshot_store::INDEX_FILE))
        .unwrap()
        .execute("UPDATE captures SET meta = x'00' WHERE id = ?1", [id])
        .unwrap();
    let (mut vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(report.tampered, [id]);
    let before = vault.key_fingerprint();
    assert!(matches!(
        vault.rekey(Suite::DEFAULT, &mut |_, _| {}),
        Err(VaultError::NotClean)
    ));
    assert_eq!(vault.key_fingerprint(), before);
    assert_eq!(keypair_count(&dir), 1);
    assert_eq!(current_suite(&dir.0).unwrap(), Suite::DEFAULT);
}

#[test]
fn a_gallery_can_have_several_passwords() {
    let dir = gallery(Suite::DEFAULT);
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(4)).unwrap();
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(vault.passwords().unwrap().len(), 1);
    let office = vault
        .add_password(
            &password(PASSWORD),
            &password("office pass"),
            " Office ",
            FAST,
        )
        .unwrap();
    let listed = vault.passwords().unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(
        listed[1],
        PasswordSlot {
            id: office,
            label: "Office".into()
        }
    );
    assert!(vault.check_password(&password("office pass")));
    assert!(!vault.check_password(&password("nope")));
    // A wrong current password adds nothing; bad labels are refused.
    assert!(matches!(
        vault.add_password(&password("nope"), &password("x"), "X", FAST),
        Err(VaultError::WrongPassword)
    ));
    assert!(matches!(
        vault.add_password(&password(PASSWORD), &password("x"), "  ", FAST),
        Err(VaultError::InvalidLabel)
    ));
    drop(vault);

    // Each password opens the same gallery.
    let (vault, _) = unlock(&dir.0, &password("office pass")).unwrap();
    assert_eq!(vault.open(&id).unwrap().frame.as_slice(), vec![4; 1000]);

    // Changing one: the old one stops opening, the new one opens; the other is untouched.
    vault
        .change_password(
            office,
            &password(PASSWORD),
            &password("new office"),
            "Work",
            FAST,
        )
        .unwrap();
    vault.rename_password(office, "Desk").unwrap();
    assert_eq!(vault.passwords().unwrap()[1].label, "Desk");
    drop(vault);
    assert!(matches!(
        unlock(&dir.0, &password("office pass")),
        Err(VaultError::WrongPassword)
    ));
    let (vault, _) = unlock(&dir.0, &password("new office")).unwrap();

    // Removing one: it no longer opens; the last one cannot go.
    let first = vault.passwords().unwrap()[0].id;
    vault
        .remove_password(first, &password("new office"))
        .unwrap();
    assert!(matches!(
        vault.remove_password(office, &password("new office")),
        Err(VaultError::LastPassword)
    ));
    drop(vault);
    assert!(matches!(
        unlock(&dir.0, &password(PASSWORD)),
        Err(VaultError::WrongPassword)
    ));
    assert!(unlock(&dir.0, &password("new office")).is_ok());
}

#[test]
fn a_gallery_keeps_at_most_eight_passwords() {
    let dir = gallery(Suite::DEFAULT);
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    for n in 1..MAX_SLOTS_TRIED {
        vault
            .add_password(&password(PASSWORD), &password(&format!("p{n}")), "P", FAST)
            .unwrap();
    }
    assert!(matches!(
        vault.add_password(&password(PASSWORD), &password("one more"), "P", FAST),
        Err(VaultError::TooManyPasswords)
    ));
}

/// A capture removed on disk after the unlock still blocks a key
/// change.
#[test]
fn a_capture_removed_since_the_unlock_blocks_a_key_change() {
    let dir = gallery(Suite::DEFAULT);
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    Sealer::open(&dir.0).unwrap().seal(&capture(2)).unwrap();
    let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    Connection::open(dir.0.join(lockshot_store::INDEX_FILE))
        .unwrap()
        .execute("DELETE FROM captures WHERE id = ?1", [id])
        .unwrap();
    assert!(matches!(
        vault.rekey(Suite::DEFAULT, &mut |_, _| {}),
        Err(VaultError::NotClean)
    ));
}

/// A capture whose key cannot be unwrapped is named as the cause.
#[test]
fn an_unreadable_capture_is_counted() {
    let dir = gallery(Suite::DEFAULT);
    let id = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    Connection::open(dir.0.join(lockshot_store::INDEX_FILE))
        .unwrap()
        .execute(
            "UPDATE captures SET wrapped_key = x'0011' WHERE id = ?1",
            [id],
        )
        .unwrap();
    let (mut vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert!(
        report.tampered.is_empty(),
        "a new capture is accepted, not tampered"
    );
    assert!(matches!(
        vault.rekey(Suite::DEFAULT, &mut |_, _| {}),
        Err(VaultError::Unreadable(1))
    ));
    assert_eq!(keypair_count(&dir), 1);
}

/// A capture another copy accepts during the change is signed again
/// with the rest, not left with its old tag.
#[test]
fn a_capture_accepted_elsewhere_during_the_change_stays_authentic() {
    let dir = gallery(Suite::DEFAULT);
    Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let (other, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let mut sealer = Sealer::open(&dir.0).unwrap();
    let mut arrived = None;
    vault
        .rekey(Suite::DEFAULT, &mut |done, _| {
            if done == 0 {
                let id = sealer.seal(&capture(7)).unwrap();
                assert_eq!(other.accept_new().unwrap(), [id]);
                arrived = Some(id);
            }
        })
        .unwrap();
    let arrived = arrived.unwrap();
    drop((vault, other));
    let (vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert!(report.tampered.is_empty(), "{:?}", report.tampered);
    assert_eq!(
        vault.open(&arrived).unwrap().frame.as_slice(),
        vec![7; 1000]
    );
}

#[test]
fn the_first_password_gets_a_label_once() {
    let dir = gallery(Suite::DEFAULT);
    label_first_password(&dir.0, " Main password ").unwrap();
    label_first_password(&dir.0, "Other").unwrap();
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(vault.passwords().unwrap()[0].label, "Main password");
    assert!(matches!(
        label_first_password(&dir.0, ""),
        Err(VaultError::InvalidLabel)
    ));
}

/// A copy of the folder (all its files) as it is now.
fn copy_of(dir: &TempDir) -> TempDir {
    let copy = TempDir::new();
    for file in walk(&dir.0) {
        let target = copy.0.join(file.strip_prefix(&dir.0).unwrap());
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(&file, &target).unwrap();
    }
    copy
}

/// A stored password slot: id, cost, salt, wrapped master key, label.
type SlotRow = (i64, Vec<u8>, Vec<u8>, Vec<u8>, String);

/// The password slot rows of a gallery, as stored.
fn slot_rows(dir: &TempDir) -> Vec<SlotRow> {
    let index = open_index(dir);
    let mut statement = index
        .prepare("SELECT slot_id, kdf_params, salt, wrapped_master_key, label FROM key_slots")
        .unwrap();
    statement
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// Changing the master key with a password: every capture and every re-edit stays readable
/// and authentic with the new password alone; the other passwords go; and the old password,
/// kept in an old copy of the folder, opens the old master key only, which neither reads nor
/// vouches for anything in the gallery any more.
#[test]
fn a_new_master_key_leaves_old_passwords_behind() {
    let dir = gallery(Suite::DEFAULT);
    let first = Sealer::open(&dir.0).unwrap().seal(&capture(1)).unwrap();
    let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let second = vault.seal(&capture(2)).unwrap();
    vault.save_over(&second, &scene(b"[1]")).unwrap();
    vault
        .add_password(&password(PASSWORD), &password("office"), "Office", FAST)
        .unwrap();
    let before = vault.key_fingerprint().unwrap();
    let old = copy_of(&dir);

    // A wrong current password, or a bad label, changes nothing.
    assert!(matches!(
        vault.change_master_key(
            &password("nope"),
            &[(password("x"), "Mine".to_owned())],
            FAST,
            &mut |_, _| {}
        ),
        Err(VaultError::WrongPassword)
    ));
    assert!(matches!(
        vault.change_master_key(
            &password(PASSWORD),
            &[(password("x"), " ".to_owned())],
            FAST,
            &mut |_, _| {}
        ),
        Err(VaultError::InvalidLabel)
    ));
    let mut steps = Vec::new();
    let pin = vault
        .change_master_key(
            &password("office"),
            &[
                (password("brand new"), "Mine".to_owned()),
                (password("second new"), "Office".to_owned()),
            ],
            FAST,
            &mut |done, total| steps.push((done, total)),
        )
        .unwrap();
    assert_ne!(pin, before, "the key pair changes too");
    assert_eq!(vault.key_fingerprint(), Some(pin));
    assert_eq!(steps.last(), Some(&(2, 2)));
    let labels: Vec<String> = vault
        .passwords()
        .unwrap()
        .into_iter()
        .map(|slot| slot.label)
        .collect();
    assert_eq!(labels, ["Mine", "Office"], "only the new passwords stay");
    assert!(vault.check_password(&password("second new")));
    // Still open: the new keys read and write.
    assert_eq!(vault.open(&first).unwrap().frame.as_slice(), vec![1; 1000]);
    assert_eq!(vault.save_over(&second, &scene(b"[2]")).unwrap(), 2);
    drop(vault);

    for gone in [PASSWORD, "office"] {
        assert!(matches!(
            unlock(&dir.0, &password(gone)),
            Err(VaultError::WrongPassword)
        ));
    }
    let third = Sealer::open_pinned(&dir.0, Some(&pin))
        .unwrap()
        .seal(&capture(3))
        .unwrap();
    let (vault, report) = unlock(&dir.0, &password("brand new")).unwrap();
    assert!(report.header_intact);
    assert_eq!(report.untrusted_keypairs, 0);
    assert!(report.tampered.is_empty());
    assert_eq!(report.missing, 0);
    assert_eq!(report.new_captures, [third]);
    for (id, tag) in [(first, 1), (second, 2), (third, 3)] {
        assert_eq!(vault.open(&id).unwrap().frame.as_slice(), vec![tag; 1000]);
    }
    let versions = vault.versions(&second).unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[1].scene.annotations.as_slice(), b"[1]");
    drop(vault);

    // The old copy still opens with the old password: it is a copy.
    assert!(unlock(&old.0, &password(PASSWORD)).is_ok());
    // But its slot, put back into the gallery, opens a master key the gallery no longer
    // trusts: the list of authenticated captures fails, and nothing opens.
    let (_, params, salt, wrapped, label) = slot_rows(&old).remove(0);
    open_index(&dir)
        .execute(
            "INSERT INTO key_slots (kind, kdf_params, salt, wrapped_master_key, label)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![format::SLOT_PASSWORD, params, salt, wrapped, label],
        )
        .unwrap();
    assert!(matches!(
        unlock(&dir.0, &password(PASSWORD)),
        Err(VaultError::Corrupt(_))
    ));
}

/// Like a key change, a new master key waits until the gallery has nothing to warn about.
#[test]
fn a_gallery_with_alerts_keeps_its_master_key() {
    let dir = gallery(Suite::DEFAULT);
    let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let id = vault.seal(&capture(1)).unwrap();
    vault.save_over(&id, &scene(b"[1]")).unwrap();
    open_index(&dir)
        .execute("UPDATE capture_versions SET annotations = x'00'", [])
        .unwrap();
    let slots = slot_rows(&dir);
    // A damaged version: no unlock reports it, so the answer says what it is.
    assert!(matches!(
        vault.change_master_key(
            &password(PASSWORD),
            &[(password("new"), "Mine".to_owned())],
            FAST,
            &mut |_, _| {}
        ),
        Err(VaultError::DamagedVersions(1))
    ));
    assert_eq!(slot_rows(&dir), slots, "nothing changed");
    drop(vault);
    assert!(unlock(&dir.0, &password(PASSWORD)).is_ok());
}

/// Format 5: a capture's tag covers its blob, so whoever knows its content key (from an old
/// password and an old copy, say) cannot put another frozen screen in its place.
#[test]
fn a_frozen_screen_replaced_with_the_right_key_is_caught() {
    let dir = gallery(Suite::DEFAULT);
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let id = vault.seal(&capture(1)).unwrap();
    let row = vault.store.capture(&id).unwrap();
    let key = unwrap_content_key(&vault.private, &row).unwrap();
    let cipher = AeadId::from_code(row.content_aead).unwrap();
    let forged = aead::seal(cipher, &key, &aad(Kind::Frame, &id), &[7; 1000]).unwrap();
    let path = walk(&dir.0.join("blobs"))
        .into_iter()
        .find(|file| file.extension().is_some_and(|ext| ext == "blob"))
        .unwrap();
    let original = std::fs::read(&path).unwrap();
    std::fs::write(&path, &forged).unwrap();
    assert!(matches!(vault.open(&id), Err(VaultError::Tampered)));
    // Its digest cleared to match: the row's tag fails.
    std::fs::write(&path, &original).unwrap();
    open_index(&dir)
        .execute("UPDATE captures SET blob_digest = x''", [])
        .unwrap();
    assert_eq!(state_of(&vault, &id), CaptureState::Tampered);
}

/// A new master key gives each capture's scene a new key: whoever kept an old content key
/// does not read what is re-edited afterwards, and the versions still read with the new one.
#[test]
fn re_edits_after_a_new_master_key_need_the_new_keys() {
    let dir = gallery(Suite::DEFAULT);
    let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let id = vault.seal(&capture(1)).unwrap();
    vault.save_over(&id, &scene(b"[1]")).unwrap();
    let row = vault.store.capture(&id).unwrap();
    let kept = unwrap_content_key(&vault.private, &row).unwrap();
    let cipher = AeadId::from_code(row.content_aead).unwrap();
    vault
        .change_master_key(
            &password(PASSWORD),
            &[(password("brand new"), "Mine".to_owned())],
            FAST,
            &mut |_, _| {},
        )
        .unwrap();
    vault.save_over(&id, &scene(b"[secret]")).unwrap();
    let row = vault.store.capture(&id).unwrap();
    assert!(!row.scene_key.is_empty());
    assert!(
        aead::open(
            cipher,
            &kept,
            &aad(Kind::Annotations, &id),
            &row.annotations
        )
        .is_err()
    );
    // The frozen screen keeps its key: it predates the change.
    let blob = vault.store.read_blob(&id).unwrap();
    assert!(aead::open(cipher, &kept, &aad(Kind::Frame, &id), &blob).is_ok());
    drop(vault);

    let (vault, report) = unlock(&dir.0, &password("brand new")).unwrap();
    assert!(report.tampered.is_empty());
    assert_eq!(vault.open(&id).unwrap().annotations.as_slice(), b"[secret]");
    let versions = vault.versions(&id).unwrap();
    let texts: Vec<&[u8]> = versions
        .iter()
        .map(|version| version.scene.annotations.as_slice())
        .collect();
    assert_eq!(texts, [b"[]".as_slice(), b"[1]"]);
    // A key change without a new master key moves the scene key along.
    drop(vault);
    let (mut vault, _) = unlock(&dir.0, &password("brand new")).unwrap();
    vault.rekey(Suite::DEFAULT, &mut |_, _| {}).unwrap();
    assert_eq!(
        vault.scene(&id).unwrap().annotations.as_slice(),
        b"[secret]"
    );
    assert_eq!(vault.versions(&id).unwrap().len(), 2);
}

/// A copy of the program that unlocked before another changed the master key writes nothing
/// after it: its keys no longer check the list, so the gallery stays readable.
#[test]
fn a_copy_left_open_cannot_write_after_a_new_master_key() {
    let dir = gallery(Suite::DEFAULT);
    let (mut first, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let id = first.seal(&capture(1)).unwrap();
    let (stale, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let pin = first
        .change_master_key(
            &password(PASSWORD),
            &[(password("brand new"), "Mine".to_owned())],
            FAST,
            &mut |_, _| {},
        )
        .unwrap();
    drop(first);
    Sealer::open_pinned(&dir.0, Some(&pin))
        .unwrap()
        .seal(&capture(2))
        .unwrap();
    assert!(matches!(stale.accept_new(), Err(VaultError::KeyChanged)));
    assert!(matches!(stale.delete(&id), Err(VaultError::KeyChanged)));
    assert!(matches!(
        stale.save_over(&id, &scene(b"[1]")),
        Err(VaultError::KeyChanged) | Err(VaultError::Tampered)
    ));
    drop(stale);
    let (vault, report) = unlock(&dir.0, &password("brand new")).unwrap();
    assert!(report.tampered.is_empty() && report.missing == 0);
    assert_eq!(report.new_captures.len(), 1);
    assert_eq!(vault.open(&id).unwrap().frame.as_slice(), vec![1; 1000]);
}

/// The new password must be a new one: not the one typed as current, nor any other the
/// gallery has (they are about to be removed, and would otherwise keep opening it).
#[test]
fn a_new_master_key_needs_a_new_password() {
    let dir = gallery(Suite::DEFAULT);
    let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    vault
        .add_password(&password(PASSWORD), &password("office"), "Office", FAST)
        .unwrap();
    // Twice the same new password, none, or more than eight: refused too.
    let twice = [
        (password("fresh"), "One".to_owned()),
        (password("fresh"), "Two".to_owned()),
    ];
    assert!(matches!(
        vault.change_master_key(&password(PASSWORD), &twice, FAST, &mut |_, _| {}),
        Err(VaultError::SamePassword)
    ));
    assert!(matches!(
        vault.change_master_key(&password(PASSWORD), &[], FAST, &mut |_, _| {}),
        Err(VaultError::TooManyPasswords)
    ));
    let nine: Vec<_> = (0..9)
        .map(|n| (password(&format!("pass {n}")), format!("Pass {n}")))
        .collect();
    assert!(matches!(
        vault.change_master_key(&password(PASSWORD), &nine, FAST, &mut |_, _| {}),
        Err(VaultError::TooManyPasswords)
    ));
    for same in [PASSWORD, "office"] {
        assert!(matches!(
            vault.change_master_key(
                &password(PASSWORD),
                &[(password(same), "Mine".to_owned())],
                FAST,
                &mut |_, _| {}
            ),
            Err(VaultError::SamePassword)
        ));
    }
    assert_eq!(vault.passwords().unwrap().len(), 2);
}

/// A gallery of format 4 (tags without blob digests, a list signed the old way) is signed again
/// at its first unlock, and from then on a format 4 row put back fails.
#[test]
fn a_format_4_gallery_is_signed_again_at_its_first_unlock() {
    let dir = gallery(Suite::DEFAULT);
    let (vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    let id = vault.seal(&capture(1)).unwrap();
    vault.save_over(&id, &scene(b"[1]")).unwrap();
    let rows = vault.store.captures().unwrap();
    let old_tags: Vec<([u8; 16], Vec<u8>)> = rows
        .iter()
        .map(|row| {
            let old = CaptureRow {
                blob_digest: Vec::new(),
                scene_key: Vec::new(),
                ..row.clone()
            };
            (row.id, vault.keys.tag(&format::capture_message_v3(&old)))
        })
        .collect();
    let seqs = format::encode_seqs(rows.iter().map(|row| &row.seq).collect::<Vec<_>>());
    let mut list = seqs.clone();
    list.extend(
        vault
            .keys
            .tag(&format::authenticated_message_v3(&vault.gallery_id, &seqs)),
    );
    drop(vault);
    let index = open_index(&dir);
    for (id, tag) in &old_tags {
        index
            .execute(
                "UPDATE captures SET auth = ?2 WHERE id = ?1",
                params![id, tag],
            )
            .unwrap();
    }
    index
        .execute(
            "UPDATE meta SET value = ?1 WHERE key = 'authenticated'",
            params![list],
        )
        .unwrap();
    index
        .execute_batch(
            "ALTER TABLE captures DROP COLUMN scene_key;
             ALTER TABLE captures DROP COLUMN blob_digest; PRAGMA user_version = 4;",
        )
        .unwrap();
    drop(index);

    let (vault, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert!(report.header_intact);
    assert!(report.tampered.is_empty() && report.new_captures.is_empty());
    assert_eq!((report.missing, report.backups_removed), (0, 1));
    assert_eq!(vault.open(&id).unwrap().frame.as_slice(), vec![1; 1000]);
    assert_eq!(vault.versions(&id).unwrap().len(), 1);
    drop(vault);

    // The format 4 row put back, digest cleared: its old tag no longer passes.
    open_index(&dir)
        .execute(
            "UPDATE captures SET auth = ?2, blob_digest = x'' WHERE id = ?1",
            params![id, old_tags[0].1],
        )
        .unwrap();
    let (_, report) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    assert_eq!(report.tampered, [id]);
}

/// A key pair changed on disk after the unlock is not replaced as if nothing happened.
#[test]
fn a_key_pair_changed_since_the_unlock_blocks_a_key_change() {
    let dir = gallery(Suite::DEFAULT);
    let (mut vault, _) = unlock(&dir.0, &password(PASSWORD)).unwrap();
    open_index(&dir)
        .execute("UPDATE keypairs SET public_key = x'00'", [])
        .unwrap();
    assert!(matches!(
        vault.rekey(Suite::DEFAULT, &mut |_, _| {}),
        Err(VaultError::NotClean)
    ));
}
