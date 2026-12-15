//! The format's schema and its migrations. Each format version is described in
//! `docs/FORMAT.md`; an older gallery is backed up before it is migrated.

use std::path::Path;

use rusqlite::Connection;

use crate::{APPLICATION_ID, StoreError};

/// The format this version writes.
pub const FORMAT_VERSION: u32 = 5;

/// Format 4: the previous scenes of re-edited captures, in the capture's content key.
macro_rules! capture_versions_table {
    () => {
        "
CREATE TABLE capture_versions (
    capture_id  BLOB NOT NULL REFERENCES captures (id),
    number      INTEGER NOT NULL,
    meta        BLOB NOT NULL,
    thumbnail   BLOB NOT NULL,
    annotations BLOB NOT NULL,
    auth        BLOB NOT NULL,
    PRIMARY KEY (capture_id, number)
);
"
    };
}

/// Format 5: each capture's tag covers a digest of its blob, and its scene may have a key of its
/// own (see `docs/FORMAT.md`).
macro_rules! capture_columns_v5 {
    () => {
        "
ALTER TABLE captures ADD COLUMN blob_digest BLOB NOT NULL DEFAULT x'';
ALTER TABLE captures ADD COLUMN scene_key BLOB NOT NULL DEFAULT x'';
"
    };
}

/// The current schema: see `docs/FORMAT.md`. `content_aead`, `blob_digest` and `scene_key` come
/// last, where the migrations add them, so new and migrated galleries have the same table.
const SCHEMA: &str = concat!(
    "
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value BLOB NOT NULL
);
CREATE TABLE key_slots (
    slot_id            INTEGER PRIMARY KEY,
    kind               TEXT NOT NULL,
    kdf_params         BLOB NOT NULL,
    salt               BLOB NOT NULL,
    wrapped_master_key BLOB NOT NULL,
    label              TEXT NOT NULL DEFAULT ''
);
CREATE TABLE keypairs (
    id                  INTEGER PRIMARY KEY,
    suite               BLOB NOT NULL,
    public_key          BLOB NOT NULL,
    wrapped_private_key BLOB NOT NULL,
    auth                BLOB NOT NULL
);
CREATE TABLE captures (
    seq         INTEGER PRIMARY KEY AUTOINCREMENT,
    id          BLOB NOT NULL UNIQUE,
    keypair_id  INTEGER NOT NULL REFERENCES keypairs (id),
    wrapped_key BLOB NOT NULL,
    meta        BLOB NOT NULL,
    thumbnail   BLOB NOT NULL,
    annotations BLOB NOT NULL,
    auth        BLOB NOT NULL,
    content_aead INTEGER NOT NULL DEFAULT 0
);
",
    capture_versions_table!(),
    capture_columns_v5!()
);

/// Migrations from format N to N + 1, in order: `MIGRATIONS[0]` goes from 1 to 2.
const MIGRATIONS: &[&str] = &[
    // 1 to 2: images may now be any lossless PNG (palette, gray, RGB...), not only 8-bit
    // RGBA. Every format 1 image is still valid: nothing to rewrite.
    "",
    // 2 to 3: each capture records the AEAD of its content. Zero until the vault fills it in,
    // at the first unlock, from the capture's key pair (the cipher format 2 implied).
    "ALTER TABLE captures ADD COLUMN content_aead INTEGER NOT NULL DEFAULT 0;",
    // 3 to 4: re-edited captures keep their previous scenes. Nothing to rewrite: a capture
    // without versions says so in its (encrypted) meta by having no `versions` field.
    capture_versions_table!(),
    // 4 to 5: a digest of each blob and an optional scene key. Empty until the vault fills
    // the digest in, at the first unlock, and signs every capture again.
    capture_columns_v5!(),
];

pub(crate) fn create(connection: &Connection) -> Result<(), StoreError> {
    connection.execute_batch(&format!(
        "BEGIN; {SCHEMA}
         PRAGMA application_id = {APPLICATION_ID};
         PRAGMA user_version = {FORMAT_VERSION};
         COMMIT;"
    ))?;
    Ok(())
}

/// Brings an older gallery up to [`FORMAT_VERSION`], after copying it next to itself.
pub(crate) fn upgrade(connection: &Connection, index: &Path) -> Result<(), StoreError> {
    let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > FORMAT_VERSION {
        return Err(StoreError::NewerFormat(version));
    }
    if version == FORMAT_VERSION {
        return Ok(());
    }
    // The backup holds only what the gallery holds: encrypted data. One left by an interrupted
    // migration is replaced, or `VACUUM INTO` would refuse to run. The vault deletes it once
    // the migrated gallery unlocks cleanly.
    let backup = backup_path(index, version);
    match std::fs::remove_file(&backup) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    connection.execute_batch(&format!(
        "VACUUM INTO '{}'",
        backup.to_string_lossy().replace('\'', "''")
    ))?;
    for (from, migration) in MIGRATIONS
        .iter()
        .enumerate()
        .skip(version.saturating_sub(1) as usize)
    {
        connection.execute_batch(&format!(
            "BEGIN; {migration} PRAGMA user_version = {}; COMMIT;",
            from + 2
        ))?;
    }
    Ok(())
}

/// Where the copy of a format `version` index is kept while migrating.
pub(crate) fn backup_path(index: &Path, version: u32) -> std::path::PathBuf {
    index.with_extension(format!("lockshot.v{version}.backup"))
}

/// Whether `name` is the name of a migration backup.
pub(crate) fn is_backup(name: &str) -> bool {
    name.strip_prefix("gallery.lockshot.v")
        .and_then(|rest| rest.strip_suffix(".backup"))
        .is_some_and(|version| !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit()))
}
