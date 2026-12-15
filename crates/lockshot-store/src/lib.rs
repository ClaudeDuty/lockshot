//! SQLite index and encrypted blob files, with migrations.
//!
//! The store keeps bytes it is given and never sees a key or a plaintext: everything but the
//! capture ids, their order and the algorithm codes arrives already encrypted. A gallery is a folder:
//!
//! ```text
//! gallery.lockshot        SQLite index (application_id 0x4C4B5348, user_version = format)
//! blobs/3f/3f9a…e1.blob   one encrypted frozen screen per capture, named by its id
//! ```
//!
//! Writes are crash-safe: a blob goes to a temporary file in `blobs/`, is synced and renamed,
//! and only then is its row inserted, in a transaction. A crash in between leaves an orphan
//! blob, never a broken capture; [`Store::remove_orphans`] clears them (on unlock). Creating a
//! gallery is one transaction too: an interrupted creation leaves an empty index, which the
//! next [`Store::create`] replaces.

mod migrate;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior, params,
};

pub use migrate::FORMAT_VERSION;

/// "LKSH": marks an SQLite file as a Lockshot gallery.
pub const APPLICATION_ID: i32 = 0x4C4B_5348;
pub const INDEX_FILE: &str = "gallery.lockshot";
const BLOBS: &str = "blobs";
const TEMP_SUFFIX: &str = ".tmp";
/// Orphans younger than this are left alone: a capture may be being saved at that moment,
/// its blob written but its row not yet inserted.
const ORPHAN_MIN_AGE: Duration = Duration::from_secs(10 * 60);

/// Version of the SQLite library embedded in the executable.
pub fn sqlite_version() -> &'static str {
    rusqlite::version()
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error")]
    Sqlite(#[from] rusqlite::Error),
    #[error("file error")]
    Io(#[from] std::io::Error),
    #[error("not a Lockshot gallery")]
    NotAGallery,
    #[error("a gallery already exists here")]
    AlreadyExists,
    #[error("the folder is not empty: a gallery needs a folder of its own")]
    FolderNotEmpty,
    #[error("the gallery was written by a newer version (format {0})")]
    NewerFormat(u32),
    #[error("capture not found")]
    NotFound,
    /// The gallery moved to another key pair while a capture was being sealed to the old one.
    #[error("the gallery's key pair changed while the capture was being stored")]
    KeyPairChanged,
    /// A write found a `meta` value it was told to check, and the check refused it: the
    /// gallery changed under the program (another copy changed its master key, say).
    #[error("the gallery changed since it was read")]
    Refused,
}

impl StoreError {
    /// Another program held the gallery's index for longer than the wait: trying again later
    /// may work (a key change writes every capture in one transaction).
    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            StoreError::Sqlite(rusqlite::Error::SqliteFailure(error, _))
                if matches!(error.code, ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
        )
    }
}

/// A password slot; a gallery has one for each of its passwords.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeySlot {
    pub slot_id: i64,
    pub kind: String,
    pub kdf_params: Vec<u8>,
    pub salt: Vec<u8>,
    pub wrapped_master_key: Vec<u8>,
    pub label: String,
}

/// A key pair: public key in the clear, private key encrypted by the master key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeypairRow {
    pub id: i64,
    pub suite: Vec<u8>,
    pub public_key: Vec<u8>,
    pub wrapped_private_key: Vec<u8>,
    pub auth: Vec<u8>,
}

/// A capture as stored: all encrypted but `id`, `seq` and the cipher's code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureRow {
    /// Order of the gallery, without storing a date in the clear.
    pub seq: i64,
    /// 16 random bytes; also names the blob file.
    pub id: [u8; 16],
    /// The key pair the content key is sealed to.
    pub keypair_id: i64,
    pub wrapped_key: Vec<u8>,
    pub meta: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub annotations: Vec<u8>,
    /// Empty until the first unlock after the capture authenticates it.
    pub auth: Vec<u8>,
    /// The AEAD code that encrypted the content (format 3); 0 in rows migrated from format 2
    /// until the vault fills it in.
    pub content_aead: u16,
    /// A digest of the blob as stored (format 5), so the row's tag covers the frozen screen
    /// too; empty in rows migrated from format 4 until the vault fills it in.
    pub blob_digest: Vec<u8>,
    /// The scene key (format 5), sealed to the same key pair as the content key: empty when
    /// the scene (meta, thumbnail, annotations and versions) is under the content key.
    pub scene_key: Vec<u8>,
}

/// What a new capture brings besides its blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCapture {
    pub id: [u8; 16],
    pub keypair_id: i64,
    pub wrapped_key: Vec<u8>,
    pub meta: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub annotations: Vec<u8>,
    pub content_aead: u16,
    pub blob_digest: Vec<u8>,
}

/// A previous scene of a re-edited capture (format 4): its meta, thumbnail and annotations,
/// encrypted with the capture's content key, and its own tag. Numbered from 1, never rewritten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRow {
    pub capture_id: [u8; 16],
    pub number: i64,
    pub meta: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub annotations: Vec<u8>,
    pub auth: Vec<u8>,
}

/// A capture's new scene, written by [`Store::save_over`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneUpdate {
    pub meta: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub annotations: Vec<u8>,
    pub auth: Vec<u8>,
}

/// A capture's new tag (and cipher code and blob digest), written by [`Store::authenticate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthUpdate {
    pub id: [u8; 16],
    pub content_aead: u16,
    pub blob_digest: Vec<u8>,
    pub auth: Vec<u8>,
}

/// A `meta` entry rewritten inside a write's transaction: its key, and what turns its value as
/// stored then into the value to write, or `None` to refuse the whole write
/// ([`StoreError::Refused`]).
pub type MetaRewrite<'a> = (&'a str, &'a dyn Fn(Option<Vec<u8>>) -> Option<Vec<u8>>);

/// A capture's keys and scene as a key change rewrites them (format 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rekeyed {
    pub keypair_id: i64,
    pub wrapped_key: Vec<u8>,
    pub scene_key: Vec<u8>,
    pub meta: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub annotations: Vec<u8>,
}

pub struct Store {
    connection: Connection,
    root: PathBuf,
}

impl Store {
    /// Whether `root` holds a gallery index.
    pub fn exists(root: &Path) -> bool {
        root.join(INDEX_FILE).is_file()
    }

    /// Creates an empty gallery in `root`, a folder of its own: created if missing, refused if
    /// it already holds anything, so gallery files never mix with others.
    pub fn create(root: &Path) -> Result<Store, StoreError> {
        if Self::exists(root) {
            if !Self::unfinished(root) {
                return Err(StoreError::AlreadyExists);
            }
            // What an interrupted creation left: an index with the schema and nothing in it.
            fs::remove_file(root.join(INDEX_FILE))?;
            let _ = fs::remove_file(root.join(format!("{INDEX_FILE}-journal")));
            let _ = fs::remove_dir(root.join(BLOBS));
        }
        if root.exists() && fs::read_dir(root)?.next().is_some() {
            return Err(StoreError::FolderNotEmpty);
        }
        fs::create_dir_all(root.join(BLOBS))?;
        let connection = Connection::open(root.join(INDEX_FILE))?;
        configure(&connection)?;
        migrate::create(&connection)?;
        Ok(Store {
            connection,
            root: root.to_owned(),
        })
    }

    /// Opens a gallery, migrating an older format after backing it up.
    pub fn open(root: &Path) -> Result<Store, StoreError> {
        if !Self::exists(root) {
            return Err(StoreError::NotAGallery);
        }
        let connection = Connection::open(root.join(INDEX_FILE))?;
        configure(&connection)?;
        let application_id: i32 =
            connection.pragma_query_value(None, "application_id", |row| row.get(0))?;
        if application_id != APPLICATION_ID {
            return Err(StoreError::NotAGallery);
        }
        migrate::upgrade(&connection, &root.join(INDEX_FILE))?;
        fs::create_dir_all(root.join(BLOBS))?;
        Ok(Store {
            connection,
            root: root.to_owned(),
        })
    }

    /// Whether `root` holds a Lockshot index that was never filled: a creation that stopped
    /// before its transaction committed.
    fn unfinished(root: &Path) -> bool {
        let Ok(connection) = Connection::open(root.join(INDEX_FILE)) else {
            return false;
        };
        let count = |table: &str| -> rusqlite::Result<i64> {
            connection.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
        };
        let application_id: rusqlite::Result<i32> =
            connection.pragma_query_value(None, "application_id", |row| row.get(0));
        matches!(application_id, Ok(APPLICATION_ID))
            && ["meta", "key_slots", "keypairs", "captures"]
                .iter()
                .all(|table| matches!(count(table), Ok(0)))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A write transaction that takes the write lock at once, so waiting for another writer
    /// goes through the busy timeout (a deferred one that reads first is refused at once when
    /// it asks to write).
    fn write(&self) -> rusqlite::Result<Transaction<'_>> {
        Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)
    }

    /// Runs `writes` in one transaction: all of them land, or none (an error rolls back).
    /// [`Store::add_capture`] cannot run inside, as it has its own transaction.
    pub fn atomically<T, E: From<StoreError>>(
        &self,
        writes: impl FnOnce(&Store) -> Result<T, E>,
    ) -> Result<T, E> {
        let transaction = self.write().map_err(StoreError::from)?;
        let value = writes(self)?;
        transaction.commit().map_err(StoreError::from)?;
        Ok(value)
    }

    // --- meta ----------------------------------------------------------------------------

    pub fn set_meta(&self, key: &str, value: &[u8]) -> Result<(), StoreError> {
        upsert_meta(&self.connection, key, value)
    }

    pub fn meta(&self, key: &str) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self
            .connection
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    // --- key slots and key pairs --------------------------------------------------------

    pub fn add_slot(&self, slot: &KeySlot) -> Result<i64, StoreError> {
        self.connection.execute(
            "INSERT INTO key_slots (kind, kdf_params, salt, wrapped_master_key, label)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                slot.kind,
                slot.kdf_params,
                slot.salt,
                slot.wrapped_master_key,
                slot.label
            ],
        )?;
        Ok(self.connection.last_insert_rowid())
    }

    /// Replaces a slot's password (its cost, salt and wrapped master key) and label.
    pub fn update_slot(&self, slot: &KeySlot) -> Result<(), StoreError> {
        let changed = self.connection.execute(
            "UPDATE key_slots SET kdf_params = ?2, salt = ?3, wrapped_master_key = ?4,
             label = ?5 WHERE slot_id = ?1",
            params![
                slot.slot_id,
                slot.kdf_params,
                slot.salt,
                slot.wrapped_master_key,
                slot.label
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Removes a slot, overwritten by `secure_delete`.
    pub fn delete_slot(&self, slot_id: i64) -> Result<(), StoreError> {
        let changed = self
            .connection
            .execute("DELETE FROM key_slots WHERE slot_id = ?1", [slot_id])?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    pub fn slots(&self) -> Result<Vec<KeySlot>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT slot_id, kind, kdf_params, salt, wrapped_master_key, label
             FROM key_slots ORDER BY slot_id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(KeySlot {
                slot_id: row.get(0)?,
                kind: row.get(1)?,
                kdf_params: row.get(2)?,
                salt: row.get(3)?,
                wrapped_master_key: row.get(4)?,
                label: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Adds a key pair; its `id` is assigned here.
    pub fn add_keypair(&self, keypair: &KeypairRow) -> Result<i64, StoreError> {
        self.connection.execute(
            "INSERT INTO keypairs (suite, public_key, wrapped_private_key, auth)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                keypair.suite,
                keypair.public_key,
                keypair.wrapped_private_key,
                keypair.auth
            ],
        )?;
        Ok(self.connection.last_insert_rowid())
    }

    pub fn update_keypair(&self, keypair: &KeypairRow) -> Result<(), StoreError> {
        let changed = self.connection.execute(
            "UPDATE keypairs SET suite = ?2, public_key = ?3, wrapped_private_key = ?4,
             auth = ?5 WHERE id = ?1",
            params![
                keypair.id,
                keypair.suite,
                keypair.public_key,
                keypair.wrapped_private_key,
                keypair.auth
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    pub fn keypairs(&self) -> Result<Vec<KeypairRow>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT id, suite, public_key, wrapped_private_key, auth FROM keypairs ORDER BY id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(KeypairRow {
                id: row.get(0)?,
                suite: row.get(1)?,
                public_key: row.get(2)?,
                wrapped_private_key: row.get(3)?,
                auth: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    // --- captures ------------------------------------------------------------------------

    /// Stores a capture: the blob first (temporary file, synced, renamed), then its row.
    pub fn add_capture(&self, capture: &NewCapture, blob: &[u8]) -> Result<i64, StoreError> {
        let final_path = self.blob_path(&capture.id);
        let temp_path = self
            .root
            .join(BLOBS)
            .join(format!("{}{TEMP_SUFFIX}", hex(&capture.id)));
        {
            let mut file = fs::File::create(&temp_path)?;
            file.write_all(blob)?;
            file.sync_all()?;
        }
        if let Some(parent) = final_path.parent()
            && !parent.is_dir()
        {
            fs::create_dir(parent)?;
            sync_directory(Some(&self.root.join(BLOBS)));
        }
        fs::rename(&temp_path, &final_path)?;
        sync_directory(final_path.parent());
        sync_directory(Some(&self.root.join(BLOBS)));

        let transaction = self.write()?;
        // A key change may have committed since the capture was sealed: its key pair
        // is gone, or about to be. The capture is not stored, and its blob goes.
        let current: Option<Vec<u8>> = transaction
            .query_row(
                "SELECT value FROM meta WHERE key = 'current_keypair'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if current.is_some_and(|value| value != capture.keypair_id.to_be_bytes()) {
            drop(transaction);
            let _ = fs::remove_file(&final_path);
            return Err(StoreError::KeyPairChanged);
        }
        transaction.execute(
            "INSERT INTO captures
             (id, keypair_id, wrapped_key, meta, thumbnail, annotations, auth, content_aead,
              blob_digest)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, x'', ?7, ?8)",
            params![
                capture.id,
                capture.keypair_id,
                capture.wrapped_key,
                capture.meta,
                capture.thumbnail,
                capture.annotations,
                capture.content_aead,
                capture.blob_digest
            ],
        )?;
        let seq = transaction.last_insert_rowid();
        transaction.commit()?;
        Ok(seq)
    }

    /// How many captures the gallery holds; their ids are not secret, so no key is needed.
    pub fn count(&self) -> Result<u64, StoreError> {
        let count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM captures", [], |row| row.get(0))?;
        Ok(u64::try_from(count).unwrap_or(0))
    }

    /// Every capture, newest first.
    pub fn captures(&self) -> Result<Vec<CaptureRow>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT seq, id, keypair_id, wrapped_key, meta, thumbnail, annotations, auth,
             content_aead, blob_digest, scene_key FROM captures ORDER BY seq DESC",
        )?;
        let rows = statement.query_map([], capture_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn capture(&self, id: &[u8; 16]) -> Result<CaptureRow, StoreError> {
        self.connection
            .query_row(
                "SELECT seq, id, keypair_id, wrapped_key, meta, thumbnail, annotations, auth,
                 content_aead, blob_digest, scene_key FROM captures WHERE id = ?1",
                [id],
                capture_row,
            )
            .optional()?
            .ok_or(StoreError::NotFound)
    }

    pub fn read_blob(&self, id: &[u8; 16]) -> Result<Vec<u8>, StoreError> {
        Ok(fs::read(self.blob_path(id))?)
    }

    /// Saving over a re-edited capture: its previous scene becomes `previous`, a new version
    /// row, and the capture gets `scene`, in one transaction, which `check` may refuse. The
    /// frozen screen is untouched.
    pub fn save_over(
        &self,
        id: &[u8; 16],
        scene: &SceneUpdate,
        previous: &VersionRow,
        check: Option<MetaRewrite<'_>>,
    ) -> Result<(), StoreError> {
        let transaction = self.write()?;
        if let Some(check) = check {
            rewrite_meta(&transaction, check)?;
        }
        let changed = transaction.execute(
            "UPDATE captures SET meta = ?2, thumbnail = ?3, annotations = ?4, auth = ?5
             WHERE id = ?1",
            params![
                id,
                scene.meta,
                scene.thumbnail,
                scene.annotations,
                scene.auth
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        transaction.execute(
            "INSERT INTO capture_versions
             (capture_id, number, meta, thumbnail, annotations, auth)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                previous.number,
                previous.meta,
                previous.thumbnail,
                previous.annotations,
                previous.auth
            ],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// The previous scenes of a capture, oldest first.
    pub fn versions(&self, id: &[u8; 16]) -> Result<Vec<VersionRow>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT capture_id, number, meta, thumbnail, annotations, auth
             FROM capture_versions WHERE capture_id = ?1 ORDER BY number",
        )?;
        let rows = statement.query_map([id], |row| {
            Ok(VersionRow {
                capture_id: row.get(0)?,
                number: row.get(1)?,
                meta: row.get(2)?,
                thumbnail: row.get(3)?,
                annotations: row.get(4)?,
                auth: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Writes the tags (and cipher codes and blob digests) of some captures and one `meta`
    /// entry, all in one transaction, so the list of authenticated captures never disagrees
    /// with their tags. The entry is rewritten from its value as stored then, and the
    /// rewrite may refuse the whole write.
    pub fn authenticate(
        &self,
        updates: &[AuthUpdate],
        meta: MetaRewrite<'_>,
    ) -> Result<(), StoreError> {
        let transaction = self.write()?;
        rewrite_meta(&transaction, meta)?;
        for update in updates {
            let changed = transaction.execute(
                "UPDATE captures SET content_aead = ?2, blob_digest = ?3, auth = ?4 WHERE id = ?1",
                params![
                    update.id,
                    update.content_aead,
                    update.blob_digest,
                    update.auth
                ],
            )?;
            if changed == 0 {
                return Err(StoreError::NotFound);
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// A capture's tag, written inside a transaction of [`Store::atomically`].
    pub fn set_capture_auth(&self, id: &[u8; 16], auth: &[u8]) -> Result<(), StoreError> {
        let changed = self.connection.execute(
            "UPDATE captures SET auth = ?2 WHERE id = ?1",
            params![id, auth],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// A version as a new master key rewrites it (its scene under a new scene key, and its
    /// tag), inside a transaction of [`Store::atomically`].
    pub fn set_version(&self, version: &VersionRow) -> Result<(), StoreError> {
        let changed = self.connection.execute(
            "UPDATE capture_versions SET meta = ?3, thumbnail = ?4, annotations = ?5, auth = ?6
             WHERE capture_id = ?1 AND number = ?2",
            params![
                version.capture_id,
                version.number,
                version.meta,
                version.thumbnail,
                version.annotations,
                version.auth
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Removes a key pair no capture is sealed to any more (the foreign key refuses otherwise).
    pub fn delete_keypair(&self, id: i64) -> Result<(), StoreError> {
        let changed = self
            .connection
            .execute("DELETE FROM keypairs WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Rekeying: the content key (and scene key) sealed to another key pair, with the scene
    /// as encrypted then, inside a transaction of [`Store::atomically`].
    pub fn set_keys(&self, id: &[u8; 16], keys: &Rekeyed) -> Result<(), StoreError> {
        let changed = self.connection.execute(
            "UPDATE captures SET keypair_id = ?2, wrapped_key = ?3, scene_key = ?4, meta = ?5,
             thumbnail = ?6, annotations = ?7 WHERE id = ?1",
            params![
                id,
                keys.keypair_id,
                keys.wrapped_key,
                keys.scene_key,
                keys.meta,
                keys.thumbnail,
                keys.annotations
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Deletes a capture for good: its versions and its row, overwritten by SQLite's
    /// `secure_delete`, then the blob. `meta`, if given, is rewritten in the same transaction
    /// as the row's removal, and may refuse it. Backups and old copies are out of reach, as the
    /// dialog says.
    pub fn delete_capture(
        &self,
        id: &[u8; 16],
        meta: Option<MetaRewrite<'_>>,
    ) -> Result<(), StoreError> {
        let transaction = self.write()?;
        if let Some(meta) = meta {
            rewrite_meta(&transaction, meta)?;
        }
        transaction.execute("DELETE FROM capture_versions WHERE capture_id = ?1", [id])?;
        let changed = transaction.execute("DELETE FROM captures WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        transaction.commit()?;
        match fs::remove_file(self.blob_path(id)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// Deletes blobs without a row and unfinished temporary files older than a few minutes;
    /// returns how many. A temporary file whose capture has a row but no blob is the blob of a
    /// rename lost in a power cut: it is put in place instead.
    pub fn remove_orphans(&self) -> Result<usize, StoreError> {
        let known: std::collections::HashSet<String> = self
            .captures()?
            .iter()
            .map(|capture| hex(&capture.id))
            .collect();
        let mut removed = 0;
        let blobs = self.root.join(BLOBS);
        for entry in fs::read_dir(&blobs)? {
            let path = entry?.path();
            let files: Vec<PathBuf> = if path.is_dir() {
                fs::read_dir(&path)?
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .collect()
            } else {
                vec![path]
            };
            for file in files {
                let name = file
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                let orphan = match (name.strip_suffix(".blob"), name.strip_suffix(TEMP_SUFFIX)) {
                    (Some(stem), _) => !known.contains(stem),
                    (None, Some(stem)) => {
                        if known.contains(stem)
                            && let Some(id) = unhex_id(stem)
                            && !self.blob_path(&id).exists()
                        {
                            self.finish_rename(&file, &id)?;
                            continue;
                        }
                        true
                    }
                    (None, None) => false,
                };
                if orphan && old_enough(&file) {
                    fs::remove_file(&file)?;
                    removed += 1;
                }
            }
        }
        Ok(removed)
    }

    /// Deletes the copies of the index made before migrating (they keep old key slots and
    /// deleted captures); returns how many. Call it once the migrated gallery is known good.
    pub fn remove_backups(&self) -> Result<usize, StoreError> {
        let mut removed = 0;
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_name().to_str().is_some_and(migrate::is_backup) {
                fs::remove_file(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    fn finish_rename(&self, temp: &Path, id: &[u8; 16]) -> Result<(), StoreError> {
        let final_path = self.blob_path(id);
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(temp, &final_path)?;
        sync_directory(final_path.parent());
        Ok(())
    }

    fn blob_path(&self, id: &[u8; 16]) -> PathBuf {
        let name = hex(id);
        self.root
            .join(BLOBS)
            .join(&name[..2])
            .join(format!("{name}.blob"))
    }
}

fn capture_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CaptureRow> {
    Ok(CaptureRow {
        seq: row.get(0)?,
        id: row.get(1)?,
        keypair_id: row.get(2)?,
        wrapped_key: row.get(3)?,
        meta: row.get(4)?,
        thumbnail: row.get(5)?,
        annotations: row.get(6)?,
        auth: row.get(7)?,
        content_aead: row.get(8)?,
        blob_digest: row.get(9)?,
        scene_key: row.get(10)?,
    })
}

/// Reads `meta[key]` inside a write transaction and writes what `rewrite` makes of it, or
/// refuses the write.
fn rewrite_meta(
    connection: &Connection,
    (key, rewrite): MetaRewrite<'_>,
) -> Result<(), StoreError> {
    let value: Option<Vec<u8>> = connection
        .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?;
    let new = rewrite(value).ok_or(StoreError::Refused)?;
    upsert_meta(connection, key, &new)
}

fn upsert_meta(connection: &Connection, key: &str, value: &[u8]) -> Result<(), StoreError> {
    connection.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn configure(connection: &Connection) -> Result<(), StoreError> {
    connection.pragma_update(None, "secure_delete", "ON")?;
    connection.pragma_update(None, "foreign_keys", "ON")?;
    connection.pragma_update(None, "synchronous", "FULL")?;
    // A capture may be saved while the gallery is open elsewhere in the program.
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(())
}

/// Makes a rename durable where the system allows syncing a folder (not on Windows, where
/// the rename itself is journaled by NTFS).
fn sync_directory(directory: Option<&Path>) {
    if let Some(directory) = directory
        && let Ok(handle) = fs::File::open(directory)
    {
        let _ = handle.sync_all();
    }
}

/// Whether a file was last changed at least [`ORPHAN_MIN_AGE`] ago (a time in the future, or
/// none, counts as young).
fn old_enough(file: &Path) -> bool {
    fs::metadata(file)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age >= ORPHAN_MIN_AGE)
}

fn unhex_id(text: &str) -> Option<[u8; 16]> {
    if text.len() != 32 {
        return None;
    }
    let mut id = [0u8; 16];
    for (byte, pair) in id.iter_mut().zip(text.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(id)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A fresh folder under the system's temporary folder, removed when dropped.
    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new() -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "lockshot-store-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::TempDir;
    use super::*;

    fn capture(id: u8) -> NewCapture {
        NewCapture {
            id: [id; 16],
            keypair_id: 1,
            wrapped_key: vec![1, 2, 3],
            meta: vec![4],
            thumbnail: vec![5, 6],
            annotations: vec![7],
            content_aead: 2,
            blob_digest: vec![9],
        }
    }

    fn store_with_keypair(dir: &TempDir) -> Store {
        let store = Store::create(&dir.0).unwrap();
        store
            .add_keypair(&KeypairRow {
                id: 0,
                suite: vec![0, 0x42, 0, 2, 0, 2],
                public_key: vec![9; 8],
                wrapped_private_key: vec![8; 8],
                auth: vec![],
            })
            .unwrap();
        store
    }

    #[test]
    fn creates_a_marked_gallery_and_reopens_it() {
        let dir = TempDir::new();
        let store = Store::create(&dir.0).unwrap();
        store.set_meta("suite", &[1, 2, 3]).unwrap();
        drop(store);
        assert!(Store::exists(&dir.0));
        assert!(matches!(
            Store::create(&dir.0),
            Err(StoreError::AlreadyExists)
        ));
        let store = Store::open(&dir.0).unwrap();
        assert_eq!(store.meta("suite").unwrap(), Some(vec![1, 2, 3]));
        assert_eq!(store.meta("missing").unwrap(), None);
        let (application_id, version): (i32, u32) = (
            store
                .connection
                .pragma_query_value(None, "application_id", |r| r.get(0))
                .unwrap(),
            store
                .connection
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap(),
        );
        assert_eq!((application_id, version), (APPLICATION_ID, FORMAT_VERSION));
    }

    #[test]
    fn needs_a_folder_of_its_own() {
        let dir = TempDir::new();
        fs::write(dir.0.join("notes.txt"), b"mine").unwrap();
        assert!(matches!(
            Store::create(&dir.0),
            Err(StoreError::FolderNotEmpty)
        ));
        let inside = dir.0.join("Lockshot");
        Store::create(&inside).unwrap();
        assert!(Store::exists(&inside));
    }

    /// Turns the gallery's index back into a format 1 or 2 one (they share a schema).
    fn downgrade(dir: &TempDir, version: u32) {
        Connection::open(dir.0.join(INDEX_FILE))
            .unwrap()
            .execute_batch(&format!(
                "DROP TABLE IF EXISTS capture_versions;
                 ALTER TABLE captures DROP COLUMN scene_key;
                 ALTER TABLE captures DROP COLUMN blob_digest;
                 ALTER TABLE captures DROP COLUMN content_aead; PRAGMA user_version = {version};"
            ))
            .unwrap();
    }

    #[test]
    fn older_formats_are_backed_up_then_migrated() {
        let dir = TempDir::new();
        drop(Store::create(&dir.0).unwrap());
        downgrade(&dir, 1);
        let store = Store::open(&dir.0).unwrap();
        let version: u32 = store
            .connection
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, FORMAT_VERSION);
        let backup = dir.0.join("gallery.lockshot.v1.backup");
        let old: u32 = Connection::open(&backup)
            .unwrap()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(old, 1, "the backup is the gallery as it was");
        drop(store);

        // A backup left by an interrupted migration is replaced, not an obstacle.
        downgrade(&dir, 1);
        let store = Store::open(&dir.0).unwrap();
        fs::write(dir.0.join("notes.backup"), b"not ours").unwrap();
        assert_eq!(store.remove_backups().unwrap(), 1);
        assert!(!backup.exists());
        assert!(dir.0.join("notes.backup").exists());
    }

    #[test]
    fn format_3_galleries_get_a_versions_table() {
        let dir = TempDir::new();
        let store = store_with_keypair(&dir);
        store.add_capture(&capture(1), b"blob").unwrap();
        drop(store);
        Connection::open(dir.0.join(INDEX_FILE))
            .unwrap()
            .execute_batch(
                "DROP TABLE capture_versions; ALTER TABLE captures DROP COLUMN scene_key;
                 ALTER TABLE captures DROP COLUMN blob_digest; PRAGMA user_version = 3;",
            )
            .unwrap();
        let store = Store::open(&dir.0).unwrap();
        assert!(dir.0.join("gallery.lockshot.v3.backup").is_file());
        assert_eq!(store.capture(&[1; 16]).unwrap().content_aead, 2);
        assert!(store.versions(&[1; 16]).unwrap().is_empty());
    }

    #[test]
    fn format_4_captures_get_a_blob_digest_and_a_scene_key() {
        let dir = TempDir::new();
        let store = store_with_keypair(&dir);
        store.add_capture(&capture(1), b"blob").unwrap();
        drop(store);
        Connection::open(dir.0.join(INDEX_FILE))
            .unwrap()
            .execute_batch(
                "ALTER TABLE captures DROP COLUMN scene_key;
                 ALTER TABLE captures DROP COLUMN blob_digest; PRAGMA user_version = 4;",
            )
            .unwrap();
        let store = Store::open(&dir.0).unwrap();
        assert!(dir.0.join("gallery.lockshot.v4.backup").is_file());
        let row = store.capture(&[1; 16]).unwrap();
        assert!(row.blob_digest.is_empty() && row.scene_key.is_empty());
        assert_eq!((row.content_aead, row.annotations), (2, vec![7]));
    }

    #[test]
    fn saving_over_keeps_the_previous_scene() {
        let dir = TempDir::new();
        let store = store_with_keypair(&dir);
        store.add_capture(&capture(1), b"blob").unwrap();
        store.add_capture(&capture(2), b"blob").unwrap();
        let version = |number: i64| VersionRow {
            capture_id: [1; 16],
            number,
            meta: vec![10, number as u8],
            thumbnail: vec![11],
            annotations: vec![12],
            auth: vec![13],
        };
        let scene = |byte: u8| SceneUpdate {
            meta: vec![byte],
            thumbnail: vec![byte + 1],
            annotations: vec![byte + 2],
            auth: vec![byte + 3],
        };
        store
            .save_over(&[1; 16], &scene(20), &version(1), None)
            .unwrap();
        store
            .save_over(&[1; 16], &scene(30), &version(2), None)
            .unwrap();
        let row = store.capture(&[1; 16]).unwrap();
        assert_eq!(
            (row.meta, row.thumbnail, row.annotations, row.auth),
            (vec![30], vec![31], vec![32], vec![33])
        );
        assert_eq!(store.read_blob(&[1; 16]).unwrap(), b"blob");
        assert_eq!(store.versions(&[1; 16]).unwrap(), [version(1), version(2)]);
        assert!(store.versions(&[2; 16]).unwrap().is_empty());

        // A number already taken fails, and the capture keeps its scene.
        assert!(
            store
                .save_over(&[1; 16], &scene(40), &version(2), None)
                .is_err()
        );
        assert_eq!(store.capture(&[1; 16]).unwrap().meta, vec![30]);
        assert!(matches!(
            store.save_over(&[3; 16], &scene(40), &version(1), None),
            Err(StoreError::NotFound)
        ));

        // A new master key rewrites the versions, one by one; a check may refuse a save.
        let rewritten = VersionRow {
            auth: vec![99],
            ..version(2)
        };
        store.set_version(&rewritten).unwrap();
        let versions = store.versions(&[1; 16]).unwrap();
        assert_eq!(versions, [version(1), rewritten]);
        assert!(matches!(
            store.set_version(&version(3)),
            Err(StoreError::NotFound)
        ));
        let refuse = |_: Option<Vec<u8>>| None;
        assert!(matches!(
            store.save_over(&[1; 16], &scene(40), &version(3), Some(("list", &refuse))),
            Err(StoreError::Refused)
        ));
        assert_eq!(store.versions(&[1; 16]).unwrap().len(), 2);

        store.delete_capture(&[1; 16], None).unwrap();
        assert!(store.versions(&[1; 16]).unwrap().is_empty());
        assert_eq!(store.captures().unwrap().len(), 1);
    }

    #[test]
    fn format_2_rows_get_a_cipher_column() {
        let dir = TempDir::new();
        let store = store_with_keypair(&dir);
        store.add_capture(&capture(1), b"blob").unwrap();
        drop(store);
        downgrade(&dir, 2);
        let store = Store::open(&dir.0).unwrap();
        let row = store.capture(&[1; 16]).unwrap();
        assert_eq!((row.content_aead, row.annotations), (0, vec![7]));
        assert!(dir.0.join("gallery.lockshot.v2.backup").is_file());
    }

    #[test]
    fn refuses_other_sqlite_files() {
        let dir = TempDir::new();
        Connection::open(dir.0.join(INDEX_FILE))
            .unwrap()
            .execute_batch("CREATE TABLE x (y)")
            .unwrap();
        assert!(matches!(Store::open(&dir.0), Err(StoreError::NotAGallery)));
    }

    #[test]
    fn refuses_newer_formats() {
        let dir = TempDir::new();
        drop(Store::create(&dir.0).unwrap());
        Connection::open(dir.0.join(INDEX_FILE))
            .unwrap()
            .pragma_update(None, "user_version", FORMAT_VERSION + 1)
            .unwrap();
        assert!(matches!(
            Store::open(&dir.0),
            Err(StoreError::NewerFormat(v)) if v == FORMAT_VERSION + 1
        ));
    }

    #[test]
    fn stores_captures_newest_first_with_their_blobs() {
        let dir = TempDir::new();
        let store = store_with_keypair(&dir);
        store.add_capture(&capture(1), b"first blob").unwrap();
        store.add_capture(&capture(2), b"second blob").unwrap();
        assert_eq!(store.count().unwrap(), 2);
        let captures = store.captures().unwrap();
        assert_eq!(captures.iter().map(|c| c.id[0]).collect::<Vec<_>>(), [2, 1]);
        assert!(captures[0].seq > captures[1].seq);
        assert!(captures[0].auth.is_empty());
        assert_eq!(store.read_blob(&[1; 16]).unwrap(), b"first blob");
        assert!(
            dir.0
                .join("blobs/01/01010101010101010101010101010101.blob")
                .is_file()
        );
    }

    #[test]
    fn updates_and_deletes_captures() {
        let dir = TempDir::new();
        let store = store_with_keypair(&dir);
        store.add_capture(&capture(1), b"blob").unwrap();
        assert_eq!(store.capture(&[1; 16]).unwrap().content_aead, 2);
        assert_eq!(store.capture(&[1; 16]).unwrap().blob_digest, vec![9]);
        let keys = Rekeyed {
            keypair_id: 1,
            wrapped_key: vec![44],
            scene_key: vec![48],
            meta: vec![49],
            thumbnail: vec![50],
            annotations: vec![51],
        };
        store.set_keys(&[1; 16], &keys).unwrap();
        let row = store.capture(&[1; 16]).unwrap();
        assert_eq!(
            (row.wrapped_key, row.scene_key, row.meta, row.annotations),
            (vec![44], vec![48], vec![49], vec![51])
        );
        let update = AuthUpdate {
            id: [1; 16],
            content_aead: 3,
            blob_digest: vec![52],
            auth: vec![45],
        };
        // The meta entry is rewritten from what is stored, and the rewrite can refuse.
        let refuse = |_: Option<Vec<u8>>| None;
        assert!(matches!(
            store.authenticate(std::slice::from_ref(&update), ("list", &refuse)),
            Err(StoreError::Refused)
        ));
        assert!(
            store.capture(&[1; 16]).unwrap().auth.is_empty(),
            "nothing written"
        );
        let first = |old: Option<Vec<u8>>| old.is_none().then(|| vec![46]);
        store.authenticate(&[update], ("list", &first)).unwrap();
        let row = store.capture(&[1; 16]).unwrap();
        assert_eq!(
            (row.content_aead, row.blob_digest, row.auth),
            (3, vec![52], vec![45])
        );
        assert_eq!(store.meta("list").unwrap(), Some(vec![46]));

        assert!(matches!(
            store.delete_capture(&[1; 16], Some(("list", &refuse))),
            Err(StoreError::Refused)
        ));
        assert_eq!(store.count().unwrap(), 1, "nothing deleted");
        let next = |old: Option<Vec<u8>>| (old == Some(vec![46])).then(|| vec![47]);
        store
            .delete_capture(&[1; 16], Some(("list", &next)))
            .unwrap();
        assert_eq!(store.meta("list").unwrap(), Some(vec![47]));
        assert!(store.captures().unwrap().is_empty());
        assert!(store.read_blob(&[1; 16]).is_err());
        assert!(matches!(
            store.delete_capture(&[1; 16], None),
            Err(StoreError::NotFound)
        ));
    }

    #[test]
    fn orphans_and_leftovers_are_removed() {
        let dir = TempDir::new();
        let store = store_with_keypair(&dir);
        store.add_capture(&capture(1), b"kept").unwrap();
        // A crash after the blob was renamed but before its row: an orphan.
        fs::create_dir_all(dir.0.join("blobs/02")).unwrap();
        fs::write(
            dir.0.join("blobs/02/02020202020202020202020202020202.blob"),
            b"x",
        )
        .unwrap();
        // A crash while writing: a temporary file.
        fs::write(dir.0.join("blobs/0303.tmp"), b"y").unwrap();
        // A save happening right now: left alone.
        fs::write(dir.0.join("blobs/0404.tmp"), b"z").unwrap();
        age(&dir.0.join("blobs/02/02020202020202020202020202020202.blob"));
        age(&dir.0.join("blobs/0303.tmp"));
        assert_eq!(store.remove_orphans().unwrap(), 2);
        assert_eq!(store.read_blob(&[1; 16]).unwrap(), b"kept");
        assert!(dir.0.join("blobs/0404.tmp").exists());
        assert_eq!(store.remove_orphans().unwrap(), 0);
    }

    /// Makes a file look an hour old.
    fn age(file: &Path) {
        let hour_ago = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(hour_ago)
            .unwrap();
    }

    #[test]
    fn a_rename_lost_in_a_power_cut_is_finished() {
        let dir = TempDir::new();
        let store = store_with_keypair(&dir);
        store.add_capture(&capture(5), b"frame").unwrap();
        let blob = dir.0.join("blobs/05/05050505050505050505050505050505.blob");
        let temp = dir.0.join("blobs/05050505050505050505050505050505.tmp");
        fs::rename(&blob, &temp).unwrap();
        age(&temp);
        assert_eq!(store.remove_orphans().unwrap(), 0);
        assert_eq!(store.read_blob(&[5; 16]).unwrap(), b"frame");
        assert!(!temp.exists());
    }

    #[test]
    fn writes_run_together_or_not_at_all() {
        let dir = TempDir::new();
        let store = Store::create(&dir.0).unwrap();
        let failed: Result<(), StoreError> = store.atomically(|store| {
            store.set_meta("a", &[1])?;
            Err(StoreError::NotFound)
        });
        assert!(failed.is_err());
        assert_eq!(store.meta("a").unwrap(), None);
        store.atomically(|store| store.set_meta("a", &[2])).unwrap();
        assert_eq!(store.meta("a").unwrap(), Some(vec![2]));
    }

    #[test]
    fn an_interrupted_creation_is_replaced() {
        let dir = TempDir::new();
        drop(Store::create(&dir.0).unwrap());
        // Nothing was written: the creation stopped before its transaction.
        let store = Store::create(&dir.0).unwrap();
        store.set_meta("format", b"lockshot").unwrap();
        drop(store);
        assert!(matches!(
            Store::create(&dir.0),
            Err(StoreError::AlreadyExists)
        ));
    }

    #[test]
    fn keeps_slots_and_keypairs() {
        let dir = TempDir::new();
        let store = store_with_keypair(&dir);
        let slot = KeySlot {
            slot_id: 0,
            kind: "password".into(),
            kdf_params: vec![1],
            salt: vec![2; 16],
            wrapped_master_key: vec![3; 60],
            label: String::new(),
        };
        let slot_id = store.add_slot(&slot).unwrap();
        assert_eq!(store.slots().unwrap(), [KeySlot { slot_id, ..slot }]);
        let mut keypair = store.keypairs().unwrap().remove(0);
        keypair.auth = vec![7];
        store.update_keypair(&keypair).unwrap();
        assert_eq!(store.keypairs().unwrap(), [keypair]);
    }
}
