//! Password slots, master key, key pairs, lock and unlock.
//!
//! Key hierarchy:
//!
//! 1. Password → Argon2id → slot key, which opens the slot's copy of the master key.
//! 2. Master key (32 random bytes) → HKDF → the key that encrypts private keys and the key
//!    that authenticates the header, the key pairs and the captures (HMAC).
//! 3. Each capture has its own content key, sealed to the current public key, so capturing
//!    needs no password ([`Sealer`]). Reading needs the private key ([`Unlocked`]). A change
//!    of master key gives each capture's scene (everything but the frozen screen) a scene key
//!    of its own, sealed the same way, so a content key someone kept reads no later re-edit.
//!
//! Anyone with the public key can add a capture, so the gallery keeps an authenticated list of
//! the captures it has accepted (`seq`s under an HMAC). A capture outside the list is new; one
//! in the list whose tag fails, or that is gone from the index, was changed on disk. Every read
//! checks the tag again, so nothing changed while the gallery is open is trusted either.
//!
//! Every encrypted object's AAD is `lockshot/v1/` + its kind + `/` + the capture id (or the
//! gallery id for gallery-wide objects), so no object can be moved to another place unnoticed.

mod format;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use lockshot_crypto::password::Argon2Params;
use lockshot_crypto::{AeadId, CryptoError, KdfId, Suite, Zeroizing, aead, kem, mac, random};
use lockshot_store::{
    AuthUpdate, CaptureRow, KeySlot, KeypairRow, MetaRewrite, NewCapture, Rekeyed, SceneUpdate,
    Store, StoreError, VersionRow,
};
use secrecy::{ExposeSecret, SecretSlice};

pub use format::{Kind, MAX_ITERATIONS, aad};

/// Derivations from the master key always use this hash, whatever the suite.
const MASTER_KDF: KdfId = KdfId::HkdfSha384;
/// The slot's cipher for the master key.
const SLOT_AEAD: AeadId = AeadId::Aes256Gcm;
/// Length of an HMAC with [`MASTER_KDF`]'s hash (SHA-384).
const AUTH_TAG_LEN: usize = 48;

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error("wrong password")]
    WrongPassword,
    #[error("a gallery name needs 1 to 100 characters and no control characters")]
    InvalidName,
    #[error("the password cost settings are out of bounds")]
    InvalidCost,
    #[error("the gallery is damaged: {0}")]
    Corrupt(&'static str),
    #[error("the capture was changed on disk since it was authenticated")]
    Tampered,
    #[error("the capture was added since the gallery was unlocked and is not authenticated yet")]
    Unauthenticated,
    #[error("the gallery's public key is not the one seen at the last unlock")]
    KeyChanged,
    /// Changing keys needs a gallery with nothing to warn about: re-signing would
    /// vouch for a capture or a key pair someone changed.
    #[error("the gallery has alerts to look at before its keys can change")]
    NotClean,
    /// Changing keys needs every capture's key: these many cannot be unwrapped.
    #[error("{0} capture(s) cannot be read")]
    Unreadable(usize),
    #[error("a gallery keeps at least one password")]
    LastPassword,
    #[error("a gallery has at most {MAX_SLOTS_TRIED} passwords")]
    TooManyPasswords,
    #[error("a password's label needs 1 to 50 characters and no control characters")]
    InvalidLabel,
    /// A new master key with a password the gallery already has would leave it opening with
    /// the password it is meant to retire.
    #[error("the new password is one the gallery already has")]
    SamePassword,
    /// A new master key signs every version again: these many captures have a version whose
    /// tag fails, which nothing else reports.
    #[error("{0} capture(s) have a damaged version")]
    DamagedVersions(usize),
}

impl VaultError {
    /// Another program held the gallery's index for too long: worth trying again.
    pub fn is_busy(&self) -> bool {
        matches!(self, VaultError::Store(error) if error.is_busy())
    }
}

/// A password of the gallery, as its Settings list it (the label is stored in the clear).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordSlot {
    pub id: i64,
    pub label: String,
}

/// Whether `label` can name a password: 1 to 50 characters once trimmed, no control ones.
pub fn valid_label(label: &str) -> bool {
    let label = label.trim();
    (1..=50).contains(&label.chars().count()) && !label.chars().any(char::is_control)
}

/// The decrypted parts of a capture, all wiped when dropped.
pub struct PlainCapture {
    /// The frozen screen, as PNG.
    pub frame: Zeroizing<Vec<u8>>,
    /// The small preview shown in the gallery, as PNG.
    pub thumbnail: Zeroizing<Vec<u8>>,
    /// The annotations, as JSON.
    pub annotations: Zeroizing<Vec<u8>>,
    /// Date, monitors, selection..., as JSON.
    pub meta: Zeroizing<Vec<u8>>,
}

/// Whether a capture can be trusted.
/// What re-editing changes of a capture: everything but the frozen screen.
pub struct PlainScene {
    /// The small preview shown in the gallery, as PNG.
    pub thumbnail: Zeroizing<Vec<u8>>,
    /// The annotations, as JSON.
    pub annotations: Zeroizing<Vec<u8>>,
    /// Date, monitors, selection..., as JSON.
    pub meta: Zeroizing<Vec<u8>>,
}

/// A scene a re-edit replaced, numbered from 1 (format 4).
pub struct PlainVersion {
    pub number: i64,
    pub scene: PlainScene,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureState {
    /// Its tag verifies.
    Authentic,
    /// Saved since the gallery was unlocked by someone holding only the public key: this
    /// program's own [`Sealer`], or anyone with write access to the folder. Readable, but not
    /// re-editable until [`Unlocked::accept_new`] authenticates it.
    New,
    /// Changed on disk after it was authenticated. Its content is neither shown nor opened.
    Tampered,
    /// Its content does not decrypt: its key pair failed authentication, or the data is
    /// damaged. Listed without content.
    Unreadable,
}

/// A capture's decrypted thumbnail and metadata.
type SummaryContent = (Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>);

/// What a gallery list shows without opening the large images.
pub struct CaptureSummary {
    pub id: [u8; 16],
    pub seq: i64,
    pub state: CaptureState,
    /// Empty for a tampered or unreadable capture.
    pub thumbnail: Zeroizing<Vec<u8>>,
    /// Empty for a tampered or unreadable capture.
    pub meta: Zeroizing<Vec<u8>>,
}

/// What unlocking found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct UnlockReport {
    /// Captures saved while the gallery was locked, now authenticated. Anyone with write
    /// access to the folder could have added them, so they are shown as new.
    pub new_captures: Vec<[u8; 16]>,
    /// Captures whose authentication fails: changed on disk since they were authenticated.
    pub tampered: Vec<[u8; 16]>,
    /// Authenticated captures no longer in the index: deleted (or renumbered) on disk by
    /// something other than this program. Reported once.
    pub missing: usize,
    /// False when the algorithm or the public key were changed on disk: captures made since
    /// may have been readable by whoever changed them. Nothing is sealed while it is false.
    pub header_intact: bool,
    /// Key pairs whose tag fails (or whose private key does not open): left out, so the
    /// captures sealed to them are unreadable.
    pub untrusted_keypairs: usize,
    pub orphans_removed: usize,
    /// Copies of the index made before a format migration, deleted now that the migrated
    /// gallery unlocked with nothing wrong: they kept old key slots and deleted captures.
    pub backups_removed: usize,
}

/// Creates a gallery protected by `password`, with a new key pair for `suite`. `argon` must
/// lie within the bounds unlocking accepts; callers pick it with
/// `lockshot_crypto::password::calibrate`. Every write lands in one transaction: an
/// interruption leaves an empty index, which the next `create` replaces.
pub fn create(
    root: &Path,
    password: &SecretSlice<u8>,
    suite: Suite,
    argon: Argon2Params,
) -> Result<(), VaultError> {
    if !format::argon_within_bounds(argon) {
        return Err(VaultError::InvalidCost);
    }
    // The slow parts (Argon2, key generation) come before the transaction.
    let gallery_id: [u8; 16] = random::array()?;
    let master = random::key()?;
    let salt: [u8; 16] = random::array()?;
    let slot_key = lockshot_crypto::password::derive(password.expose_secret(), &salt, argon)?;
    let wrapped_master = aead::seal(
        SLOT_AEAD,
        &slot_key,
        &aad(Kind::MasterKey, &gallery_id),
        &*master,
    )?;
    let keys = MasterKeys::derive(&*master, &gallery_id)?;
    let pair = kem::generate(suite.kem)?;

    let store = Store::create(root)?;
    store.atomically(|store| -> Result<(), VaultError> {
        store.set_meta(format::META_FORMAT, format::FORMAT_MARK)?;
        store.set_meta(format::META_GALLERY_ID, &gallery_id)?;
        store.set_meta(format::META_MASTER_KDF, &MASTER_KDF.code().to_be_bytes())?;
        store.add_slot(&KeySlot {
            slot_id: 0,
            kind: format::SLOT_PASSWORD.to_owned(),
            kdf_params: format::encode_slot_params(argon, SLOT_AEAD),
            salt: salt.to_vec(),
            wrapped_master_key: wrapped_master,
            label: String::new(),
        })?;
        let mut row = KeypairRow {
            id: 0,
            suite: suite.to_bytes().to_vec(),
            public_key: pair.public.clone(),
            wrapped_private_key: Vec::new(),
            auth: Vec::new(),
        };
        row.id = store.add_keypair(&row)?;
        row.wrapped_private_key = aead::seal(
            suite.aead,
            &keys.private_key,
            &format::keypair_aad(Kind::PrivateKey, &gallery_id, row.id),
            &pair.secret,
        )?;
        row.auth = keys.keypair_auth(&row);
        store.update_keypair(&row)?;
        store.set_meta(format::META_CURRENT_KEYPAIR, &row.id.to_be_bytes())?;
        store.set_meta(
            format::META_HEADER_AUTH,
            &keys.header_auth(&gallery_id, &row),
        )?;
        store.set_meta(
            format::META_AUTHENTICATED,
            &keys.authenticated(&gallery_id, &BTreeSet::new()),
        )?;
        Ok(())
    })
}

/// Whether `root` holds a gallery.
pub fn exists(root: &Path) -> bool {
    Store::exists(root)
}

/// How many captures the gallery at `root` holds; read without the password, for the number
/// a new capture's file name may carry.
pub fn capture_count(root: &Path) -> Result<u64, VaultError> {
    Ok(Store::open(root)?.count()?)
}

/// The algorithms new captures of the gallery at `root` are sealed with; public, so read
/// without the password (a key change shows them before asking for it).
pub fn current_suite(root: &Path) -> Result<Suite, VaultError> {
    let current = current_keypair(&Store::open(root)?)?;
    Suite::from_bytes(&current.suite).ok_or(VaultError::Corrupt("suite"))
}

/// Names the gallery at `root`. The name is shown before unlocking, so it is stored in the
/// clear; it is trimmed and must hold 1 to 100 characters, none of them control characters.
pub fn set_name(root: &Path, name: &str) -> Result<(), VaultError> {
    if !valid_name(name) {
        return Err(VaultError::InvalidName);
    }
    let name = name.trim();
    Store::open(root)?.set_meta(format::META_NAME, name.as_bytes())?;
    Ok(())
}

/// Names the gallery's first password, when it has no label yet (a new gallery). Labels are
/// stored in the clear, like the gallery's name, so no password is needed.
pub fn label_first_password(root: &Path, label: &str) -> Result<(), VaultError> {
    if !valid_label(label) {
        return Err(VaultError::InvalidLabel);
    }
    let store = Store::open(root)?;
    let first = store
        .slots()?
        .into_iter()
        .find(|slot| slot.kind == format::SLOT_PASSWORD);
    if let Some(mut slot) = first.filter(|slot| slot.label.is_empty()) {
        slot.label = label.trim().to_owned();
        store.update_slot(&slot)?;
    }
    Ok(())
}

/// Whether [`set_name`] would accept `name`.
pub fn valid_name(name: &str) -> bool {
    let name = name.trim();
    let length = name.chars().count();
    length > 0 && length <= format::NAME_MAX_CHARS && !name.chars().any(char::is_control)
}

/// The gallery's name, without the password; `None` if it has none.
pub fn name(root: &Path) -> Result<Option<String>, VaultError> {
    let bytes = Store::open(root)?.meta(format::META_NAME)?;
    Ok(bytes.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
}

/// Saves captures with the public key alone (capturing never asks for the password).
pub struct Sealer {
    store: Store,
    keypair_id: i64,
    suite: Suite,
    public: Vec<u8>,
}

/// What identifies a key pair to [`Sealer::open_pinned`]: the SHA-256 of its suite and public
/// key. Public, so it may be kept outside the gallery.
pub fn key_fingerprint(suite: &[u8], public_key: &[u8]) -> [u8; 32] {
    mac::fingerprint(&format::frame_parts(&[b"keypair-pin", suite, public_key]))
}

impl Sealer {
    /// Seals to whatever key pair the gallery names as current. Anyone with write access to the
    /// folder can change it; [`Sealer::open_pinned`] guards against that.
    pub fn open(root: &Path) -> Result<Sealer, VaultError> {
        Sealer::open_pinned(root, None)
    }

    /// Like [`Sealer::open`], but refuses with [`VaultError::KeyChanged`] when the current key
    /// pair is not the one `pin` names ([`Unlocked::key_fingerprint`] at the last unlock), so
    /// no capture is sealed to a key someone put in its place.
    pub fn open_pinned(root: &Path, pin: Option<&[u8; 32]>) -> Result<Sealer, VaultError> {
        let store = Store::open(root)?;
        let current = current_keypair(&store)?;
        if pin.is_some_and(|pin| *pin != key_fingerprint(&current.suite, &current.public_key)) {
            return Err(VaultError::KeyChanged);
        }
        let suite = Suite::from_bytes(&current.suite).ok_or(VaultError::Corrupt("suite"))?;
        Ok(Sealer {
            keypair_id: current.id,
            suite,
            public: current.public_key,
            store,
        })
    }

    /// Encrypts and stores a capture; returns its id. The content key is wiped right after.
    /// [`VaultError::KeyChanged`] when the gallery changed its key pair since the sealer was
    /// opened: the capture is not stored, and a new sealer takes the new key.
    pub fn seal(&mut self, capture: &PlainCapture) -> Result<[u8; 16], VaultError> {
        let (row, frame) = encrypt(self.keypair_id, self.suite, &self.public, capture)?;
        match self.store.add_capture(&row, &frame) {
            Ok(_) => Ok(row.id),
            Err(StoreError::KeyPairChanged) => Err(VaultError::KeyChanged),
            Err(error) => Err(error.into()),
        }
    }
}

/// A new capture's row and blob, encrypted under a fresh content key sealed to `public`.
fn encrypt(
    keypair_id: i64,
    suite: Suite,
    public: &[u8],
    capture: &PlainCapture,
) -> Result<(NewCapture, Vec<u8>), VaultError> {
    let id: [u8; 16] = random::array()?;
    let content_key = random::key()?;
    let seal =
        |kind: Kind, data: &[u8]| aead::seal(suite.aead, &content_key, &aad(kind, &id), data);
    let row = NewCapture {
        id,
        keypair_id,
        wrapped_key: kem::wrap(suite, public, &content_key, &aad(Kind::ContentKey, &id))?,
        meta: seal(Kind::Meta, &capture.meta)?,
        thumbnail: seal(Kind::Thumbnail, &capture.thumbnail)?,
        annotations: seal(Kind::Annotations, &capture.annotations)?,
        content_aead: suite.aead.code(),
        blob_digest: Vec::new(),
    };
    let frame = seal(Kind::Frame, &capture.frame)?;
    let row = NewCapture {
        blob_digest: format::blob_digest(&frame),
        ..row
    };
    Ok((row, frame))
}

/// The keys derived from the master key.
struct MasterKeys {
    private_key: Zeroizing<[u8; 32]>,
    auth_key: Zeroizing<[u8; 32]>,
}

impl MasterKeys {
    /// Derived straight into a heap box, so the keys are never moved (which would leave
    /// unwiped copies behind) for as long as the gallery is open.
    fn derive(master: &[u8], gallery_id: &[u8; 16]) -> Result<Box<Self>, VaultError> {
        let mut keys = Box::new(MasterKeys {
            private_key: Zeroizing::new([0u8; 32]),
            auth_key: Zeroizing::new([0u8; 32]),
        });
        let info = [
            (format::INFO_PRIVATE_KEY, keys.private_key.as_mut()),
            (format::INFO_AUTH, keys.auth_key.as_mut()),
        ];
        for (info, key) in info {
            mac::hkdf(MASTER_KDF, master, gallery_id, info, key)?;
        }
        Ok(keys)
    }

    fn tag(&self, message: &[u8]) -> Vec<u8> {
        mac::hmac(MASTER_KDF, &*self.auth_key, message)
    }

    fn check(&self, message: &[u8], tag: &[u8]) -> bool {
        mac::verify_hmac(MASTER_KDF, &*self.auth_key, message, tag)
    }

    fn keypair_auth(&self, row: &KeypairRow) -> Vec<u8> {
        self.tag(&format::keypair_message(row))
    }

    fn header_auth(&self, gallery_id: &[u8; 16], current: &KeypairRow) -> Vec<u8> {
        self.tag(&format::header_message(gallery_id, current))
    }

    fn capture_auth(&self, row: &CaptureRow) -> Vec<u8> {
        self.tag(&format::capture_message(row))
    }

    /// The `meta` value listing the authenticated captures: their `seq`s, then the tag.
    fn authenticated(&self, gallery_id: &[u8; 16], seqs: &BTreeSet<i64>) -> Vec<u8> {
        let mut value = format::encode_seqs(seqs);
        let tag = self.tag(&format::authenticated_message(gallery_id, &value));
        value.extend(tag);
        value
    }

    /// Reads that list back, with whether it was signed by format 5 (`false`: a gallery
    /// migrated from format 3 or 4 that was not unlocked since). `None` when there is none: a
    /// gallery migrated from format 2 that was not unlocked since. A list whose tag fails makes
    /// the gallery unreadable.
    fn read_list(
        &self,
        gallery_id: &[u8; 16],
        value: Option<Vec<u8>>,
    ) -> Result<Option<(BTreeSet<i64>, bool)>, VaultError> {
        const DAMAGED: VaultError = VaultError::Corrupt("list of authenticated captures");
        let Some(value) = value else {
            return Ok(None);
        };
        let split = value.len().checked_sub(AUTH_TAG_LEN).ok_or(DAMAGED)?;
        let (seqs, tag) = value.split_at(split);
        let current = if self.check(&format::authenticated_message(gallery_id, seqs), tag) {
            true
        } else if self.check(&format::authenticated_message_v3(gallery_id, seqs), tag) {
            false
        } else {
            return Err(DAMAGED);
        };
        let seqs = format::decode_seqs(seqs).ok_or(DAMAGED)?;
        Ok(Some((seqs.into_iter().collect(), current)))
    }

    /// The list as a gallery signed by format 5 has it; anything else is refused.
    fn read_authenticated(
        &self,
        gallery_id: &[u8; 16],
        value: Option<Vec<u8>>,
    ) -> Result<BTreeSet<i64>, VaultError> {
        match self.read_list(gallery_id, value)? {
            Some((seqs, true)) => Ok(seqs),
            _ => Err(VaultError::Corrupt("list of authenticated captures")),
        }
    }
}

/// An open gallery. Dropping it wipes the master key and the private keys.
pub struct Unlocked {
    store: Store,
    keys: Box<MasterKeys>,
    gallery_id: [u8; 16],
    /// Private keys by key pair id, with their suites.
    private: HashMap<i64, (Suite, Zeroizing<Vec<u8>>)>,
    /// The key pair new captures are sealed to: id, suite, public key. `None` when its tag
    /// fails: nothing is sealed to a key pair that may not be ours.
    current: Option<(i64, Suite, Vec<u8>)>,
    /// The `seq`s of the authenticated captures, as last written to the index.
    authenticated: Mutex<BTreeSet<i64>>,
}

/// Opens the gallery with the password: checks the header, authenticates captures saved
/// while it was locked, flags tampered and missing ones, removes orphan blobs and, if nothing
/// is wrong, the backups of a format migration.
pub fn unlock(
    root: &Path,
    password: &SecretSlice<u8>,
) -> Result<(Unlocked, UnlockReport), VaultError> {
    let store = Store::open(root)?;
    let gallery_id = gallery_id(&store)?;
    let master = open_master(&store, &gallery_id, password)?;
    let keys = MasterKeys::derive(&master, &gallery_id)?;

    let mut report = UnlockReport::default();
    // A key pair whose tag fails (or whose private key does not open) is left out, not fatal:
    // the rest of the gallery stays readable and the report raises the alert.
    let mut private = HashMap::new();
    for row in store.keypairs()? {
        let opened = keys
            .check(&format::keypair_message(&row), &row.auth)
            .then(|| Suite::from_bytes(&row.suite))
            .flatten()
            .and_then(|suite| {
                let aad = format::keypair_aad(Kind::PrivateKey, &gallery_id, row.id);
                let secret = aead::open(
                    suite.aead,
                    &keys.private_key,
                    &aad,
                    &row.wrapped_private_key,
                );
                Some((suite, secret.ok()?))
            });
        match opened {
            Some(key) => {
                private.insert(row.id, key);
            }
            None => report.untrusted_keypairs += 1,
        }
    }
    let current = current_keypair(&store)?;
    let current = private
        .get(&current.id)
        .map(|(suite, _)| (current.id, *suite, current.public_key.clone()))
        .filter(|_| {
            let header = store.meta(format::META_HEADER_AUTH).ok().flatten();
            keys.check(
                &format::header_message(&gallery_id, &current),
                &header.unwrap_or_default(),
            )
        });
    report.header_intact = current.is_some();

    // Without a list, the gallery comes from format 2: its tags cover the format 2 message,
    // and every capture is signed again below. (Deleting the list on purpose gains nothing:
    // later tags fail the format 2 check, so every capture shows as tampered.) A list signed
    // by format 3 or 4 means a migrated gallery: its captures are checked with the format 3
    // message, then signed again with format 5's, which covers the blob's digest. A format 5
    // list never lets a format 3 tag through, so an old row put back fails.
    let stored = store.meta(format::META_AUTHENTICATED)?;
    let listed = keys.read_list(&gallery_id, stored.clone())?;
    let migrating = !matches!(listed, Some((_, true)));
    let mut authenticated = BTreeSet::new();
    let mut updates = Vec::new();
    for row in store.captures()? {
        authenticated.insert(row.seq);
        match &listed {
            Some((listed, true)) if listed.contains(&row.seq) => {
                if !keys.check(&format::capture_message(&row), &row.auth) {
                    report.tampered.push(row.id);
                }
                continue;
            }
            Some((listed, false)) if listed.contains(&row.seq) => {
                if !keys.check(&format::capture_message_v3(&row), &row.auth) {
                    report.tampered.push(row.id);
                    continue;
                }
            }
            None if !row.auth.is_empty() => {
                if !keys.check(&format::capture_message_v2(&row), &row.auth) {
                    report.tampered.push(row.id);
                    continue;
                }
            }
            _ => report.new_captures.push(row.id),
        }
        updates.push(sign(&keys, &private, &store, &row, migrating));
    }
    if let Some((listed, _)) = &listed {
        report.missing = listed.difference(&authenticated).count();
    }
    if migrating || !updates.is_empty() || report.missing > 0 {
        let value = keys.authenticated(&gallery_id, &authenticated);
        // Written only over the list read above: another program may have changed it since.
        let rewrite = |now: Option<Vec<u8>>| (now == stored).then(|| value.clone());
        store
            .authenticate(&updates, (format::META_AUTHENTICATED, &rewrite))
            .map_err(changed_under)?;
    }
    report.orphans_removed = store.remove_orphans()?;
    if report.header_intact
        && report.untrusted_keypairs == 0
        && report.tampered.is_empty()
        && report.missing == 0
    {
        report.backups_removed = store.remove_backups()?;
    }
    Ok((
        Unlocked {
            store,
            keys,
            gallery_id,
            private,
            current,
            authenticated: Mutex::new(authenticated),
        },
        report,
    ))
}

/// The format 5 tag of a capture being accepted. A row migrated from format 2 gets its cipher
/// code here: the AEAD of its key pair, the one format 2 used. A row with no blob digest, or one
/// being migrated (`fresh_digest`), gets the digest of its blob as it is now; with no blob, the
/// digest stays as it was, and opening the capture fails.
fn sign(
    keys: &MasterKeys,
    private: &HashMap<i64, (Suite, Zeroizing<Vec<u8>>)>,
    store: &Store,
    row: &CaptureRow,
    fresh_digest: bool,
) -> AuthUpdate {
    let mut row = row.clone();
    if row.content_aead == 0 {
        row.content_aead = private
            .get(&row.keypair_id)
            .map_or(0, |(suite, _)| suite.aead.code());
    }
    if (fresh_digest || row.blob_digest.is_empty())
        && let Ok(blob) = store.read_blob(&row.id)
    {
        row.blob_digest = format::blob_digest(&blob);
    }
    AuthUpdate {
        id: row.id,
        content_aead: row.content_aead,
        auth: keys.capture_auth(&row),
        blob_digest: row.blob_digest,
    }
}

/// A write refused because the list of authenticated captures changed under the program:
/// another copy changed the master key, say. Nothing was written.
fn changed_under(error: StoreError) -> VaultError {
    match error {
        StoreError::Refused => VaultError::KeyChanged,
        error => error.into(),
    }
}

impl Unlocked {
    /// Thumbnails and metadata of every capture, newest first, with whether each is trusted.
    /// One capture that cannot be read never hides the others: it comes back as tampered or
    /// unreadable, with no content.
    pub fn captures(&self) -> Result<Vec<CaptureSummary>, VaultError> {
        Ok(self
            .store
            .captures()?
            .into_iter()
            .map(|row| {
                let mut state = self.state(&row);
                let mut content = None;
                if state != CaptureState::Tampered {
                    content = self.summary_content(&row).ok();
                    if content.is_none() {
                        state = CaptureState::Unreadable;
                    }
                }
                let (thumbnail, meta) = content.unwrap_or_default();
                CaptureSummary {
                    id: row.id,
                    seq: row.seq,
                    state,
                    thumbnail,
                    meta,
                }
            })
            .collect())
    }

    fn summary_content(&self, row: &CaptureRow) -> Result<SummaryContent, VaultError> {
        let (cipher, key) = self.scene_key(row)?;
        let open = |kind: Kind, data: &[u8]| aead::open(cipher, &key, &aad(kind, &row.id), data);
        Ok((
            open(Kind::Thumbnail, &row.thumbnail)?,
            open(Kind::Meta, &row.meta)?,
        ))
    }

    /// Everything about one capture, the frozen screen included. Refuses a tampered one, and
    /// one whose blob is not the one its row names (format 5).
    pub fn open(&self, id: &[u8; 16]) -> Result<PlainCapture, VaultError> {
        let row = self.store.capture(id)?;
        if self.state(&row) == CaptureState::Tampered {
            return Err(VaultError::Tampered);
        }
        let blob = self.store.read_blob(id)?;
        if row.blob_digest.is_empty() || format::blob_digest(&blob) != row.blob_digest {
            return Err(VaultError::Tampered);
        }
        let (frame_cipher, frame_key) = self.content_key(&row)?;
        let frame = aead::open(frame_cipher, &frame_key, &aad(Kind::Frame, id), &blob)?;
        let (cipher, key) = self.scene_key(&row)?;
        let open = |kind: Kind, data: &[u8]| aead::open(cipher, &key, &aad(kind, id), data);
        Ok(PlainCapture {
            frame,
            thumbnail: open(Kind::Thumbnail, &row.thumbnail)?,
            annotations: open(Kind::Annotations, &row.annotations)?,
            meta: open(Kind::Meta, &row.meta)?,
        })
    }

    /// A capture's current scene, without decrypting its frozen screen. Refuses a tampered one.
    pub fn scene(&self, id: &[u8; 16]) -> Result<PlainScene, VaultError> {
        let row = self.store.capture(id)?;
        if self.state(&row) == CaptureState::Tampered {
            return Err(VaultError::Tampered);
        }
        let (cipher, key) = self.scene_key(&row)?;
        let open = |kind: Kind, data: &[u8]| aead::open(cipher, &key, &aad(kind, id), data);
        Ok(PlainScene {
            thumbnail: open(Kind::Thumbnail, &row.thumbnail)?,
            annotations: open(Kind::Annotations, &row.annotations)?,
            meta: open(Kind::Meta, &row.meta)?,
        })
    }

    /// Re-editing: the capture's current scene becomes its next version and `scene`
    /// takes its place, all under the same scene key with fresh nonces, with new tags, in one
    /// transaction, refused if the gallery's keys changed under the program. Returns the number the old scene got. Only an authentic capture can be
    /// re-edited, so a changed one is never signed as if it were ours. The caller keeps the
    /// meta's `versions` count right (see `docs/FORMAT.md`).
    pub fn save_over(&self, id: &[u8; 16], scene: &PlainScene) -> Result<i64, VaultError> {
        let mut row = self.store.capture(id)?;
        match self.state(&row) {
            CaptureState::Authentic => {}
            CaptureState::New => return Err(VaultError::Unauthenticated),
            CaptureState::Tampered | CaptureState::Unreadable => {
                return Err(VaultError::Tampered);
            }
        }
        let number = self.checked_versions(&row)?.len() as i64 + 1;
        let (cipher, key) = self.scene_key(&row)?;
        let open = |kind: Kind, data: &[u8]| aead::open(cipher, &key, &aad(kind, id), data);
        let seal = |kind: Kind, data: &[u8]| aead::seal(cipher, &key, &aad(kind, id), data);
        let mut previous = VersionRow {
            capture_id: *id,
            number,
            meta: seal(Kind::VersionMeta, &open(Kind::Meta, &row.meta)?)?,
            thumbnail: seal(
                Kind::VersionThumbnail,
                &open(Kind::Thumbnail, &row.thumbnail)?,
            )?,
            annotations: seal(
                Kind::VersionAnnotations,
                &open(Kind::Annotations, &row.annotations)?,
            )?,
            auth: Vec::new(),
        };
        previous.auth = self.keys.tag(&format::version_message(&previous));
        row.meta = seal(Kind::Meta, &scene.meta)?;
        row.thumbnail = seal(Kind::Thumbnail, &scene.thumbnail)?;
        row.annotations = seal(Kind::Annotations, &scene.annotations)?;
        let update = SceneUpdate {
            auth: self.keys.capture_auth(&row),
            meta: row.meta,
            thumbnail: row.thumbnail,
            annotations: row.annotations,
        };
        self.with_list(
            |_| {},
            |check| self.store.save_over(id, &update, &previous, Some(check)),
        )?;
        Ok(number)
    }

    /// The scenes re-edits replaced, oldest first. Refuses a tampered capture, and a version
    /// that fails its tag or is out of place.
    pub fn versions(&self, id: &[u8; 16]) -> Result<Vec<PlainVersion>, VaultError> {
        let row = self.store.capture(id)?;
        if self.state(&row) == CaptureState::Tampered {
            return Err(VaultError::Tampered);
        }
        let rows = self.checked_versions(&row)?;
        let (cipher, key) = self.scene_key(&row)?;
        let open = |kind: Kind, data: &[u8]| aead::open(cipher, &key, &aad(kind, id), data);
        rows.iter()
            .map(|version| {
                Ok(PlainVersion {
                    number: version.number,
                    scene: PlainScene {
                        thumbnail: open(Kind::VersionThumbnail, &version.thumbnail)?,
                        annotations: open(Kind::VersionAnnotations, &version.annotations)?,
                        meta: open(Kind::VersionMeta, &version.meta)?,
                    },
                })
            })
            .collect()
    }

    /// A capture's version rows, each with a valid tag and numbered 1, 2, 3...; whether none
    /// is missing at the end is checked against the meta's count by the caller.
    fn checked_versions(&self, row: &CaptureRow) -> Result<Vec<VersionRow>, VaultError> {
        let rows = self.store.versions(&row.id)?;
        for (expected, version) in (1..).zip(&rows) {
            if version.number != expected
                || !self
                    .keys
                    .check(&format::version_message(version), &version.auth)
            {
                return Err(VaultError::Tampered);
            }
        }
        Ok(rows)
    }

    /// The fingerprint of the current key pair, to pin outside the gallery; `None` when the
    /// header failed its check, so a substituted key is never pinned.
    pub fn key_fingerprint(&self) -> Option<[u8; 32]> {
        let (_, suite, public) = self.current.as_ref()?;
        Some(key_fingerprint(&suite.to_bytes(), public))
    }

    /// Saves a capture while the gallery is open, authenticated at once (it never shows as new).
    /// Refused when the header failed its check at unlock.
    pub fn seal(&self, capture: &PlainCapture) -> Result<[u8; 16], VaultError> {
        let (keypair_id, suite, public) = self
            .current
            .as_ref()
            .ok_or(VaultError::Corrupt("current key pair"))?;
        let (new, frame) = encrypt(*keypair_id, *suite, public, capture)?;
        let seq = match self.store.add_capture(&new, &frame) {
            Ok(seq) => seq,
            Err(StoreError::KeyPairChanged) => return Err(VaultError::KeyChanged),
            Err(error) => return Err(error.into()),
        };
        // Signs the row as it was built here, not as read back, so a change made on disk in
        // between fails its tag.
        let row = CaptureRow {
            seq,
            id: new.id,
            keypair_id: new.keypair_id,
            wrapped_key: new.wrapped_key,
            meta: new.meta,
            thumbnail: new.thumbnail,
            annotations: new.annotations,
            auth: Vec::new(),
            content_aead: new.content_aead,
            blob_digest: new.blob_digest,
            scene_key: Vec::new(),
        };
        self.accept(&[row])?;
        Ok(new.id)
    }

    /// Authenticates the captures saved since the gallery was unlocked (by the [`Sealer`]
    /// while it was open) and returns their ids, as unlocking does. Anyone with write access
    /// to the folder could have added them, so they should be shown as new.
    pub fn accept_new(&self) -> Result<Vec<[u8; 16]>, VaultError> {
        let fresh: Vec<CaptureRow> = {
            let authenticated = self.authenticated();
            self.store
                .captures()?
                .into_iter()
                .filter(|row| !authenticated.contains(&row.seq))
                .collect()
        };
        self.accept(&fresh)?;
        Ok(fresh.iter().map(|row| row.id).collect())
    }

    /// Deletes a capture for good, and drops it from the authenticated list in the
    /// same transaction.
    pub fn delete(&self, id: &[u8; 16]) -> Result<(), VaultError> {
        let row = self.store.capture(id)?;
        self.with_list(
            |list| {
                list.remove(&row.seq);
            },
            |rewrite| self.store.delete_capture(id, Some(rewrite)),
        )
    }

    /// Signs `rows` and adds them to the authenticated list, in one transaction.
    fn accept(&self, rows: &[CaptureRow]) -> Result<(), VaultError> {
        if rows.is_empty() {
            return Ok(());
        }
        let updates: Vec<AuthUpdate> = rows
            .iter()
            .map(|row| sign(&self.keys, &self.private, &self.store, row, false))
            .collect();
        self.with_list(
            |list| list.extend(rows.iter().map(|row| row.seq)),
            |rewrite| self.store.authenticate(&updates, rewrite),
        )
    }

    /// Runs `write` with a rewrite of the authenticated list that starts from the list on
    /// disk, checked with this program's keys, and applies `change` to it. When the check
    /// fails (another copy changed the master key since this one unlocked), nothing is written
    /// and the answer is [`VaultError::KeyChanged`]: the program should lock. On success the
    /// list in memory becomes the one written.
    fn with_list<T>(
        &self,
        change: impl Fn(&mut BTreeSet<i64>),
        write: impl FnOnce(MetaRewrite<'_>) -> Result<T, StoreError>,
    ) -> Result<T, VaultError> {
        let written = RefCell::new(None);
        let rewrite = |value: Option<Vec<u8>>| {
            let mut list = self.keys.read_authenticated(&self.gallery_id, value).ok()?;
            change(&mut list);
            let value = self.keys.authenticated(&self.gallery_id, &list);
            *written.borrow_mut() = Some(list);
            Some(value)
        };
        let result = write((format::META_AUTHENTICATED, &rewrite)).map_err(changed_under)?;
        if let Some(list) = written.into_inner() {
            *self.authenticated() = list;
        }
        Ok(result)
    }

    fn authenticated(&self) -> std::sync::MutexGuard<'_, BTreeSet<i64>> {
        self.authenticated
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Checked on every read: the row on disk may have changed since the gallery was unlocked.
    fn state(&self, row: &CaptureRow) -> CaptureState {
        if !self.authenticated().contains(&row.seq) {
            CaptureState::New
        } else if self.keys.check(&format::capture_message(row), &row.auth) {
            CaptureState::Authentic
        } else {
            CaptureState::Tampered
        }
    }

    /// The gallery's passwords, in the order they were added.
    pub fn passwords(&self) -> Result<Vec<PasswordSlot>, VaultError> {
        Ok(self
            .store
            .slots()?
            .into_iter()
            .filter(|slot| slot.kind == format::SLOT_PASSWORD)
            .map(|slot| PasswordSlot {
                id: slot.slot_id,
                label: slot.label,
            })
            .collect())
    }

    /// Whether `password` opens the gallery (any of its passwords).
    pub fn check_password(&self, password: &SecretSlice<u8>) -> bool {
        open_master(&self.store, &self.gallery_id, password).is_ok()
    }

    /// Adds a password that opens the gallery too, named `label`. `current` is one of the
    /// passwords it has: the master key it wraps comes from there. `argon` is the new one's cost.
    pub fn add_password(
        &self,
        current: &SecretSlice<u8>,
        new: &SecretSlice<u8>,
        label: &str,
        argon: Argon2Params,
    ) -> Result<i64, VaultError> {
        if !valid_label(label) {
            return Err(VaultError::InvalidLabel);
        }
        if self.store.slots()?.len() >= MAX_SLOTS_TRIED {
            return Err(VaultError::TooManyPasswords);
        }
        let slot = self.slot(current, new, label, argon, 0)?;
        Ok(self.store.add_slot(&slot)?)
    }

    /// Replaces password `id` with `new` (and its label), after `current` (any password of the
    /// gallery) opens it. The master key stays: old copies of the folder still open with the
    /// old password.
    pub fn change_password(
        &self,
        id: i64,
        current: &SecretSlice<u8>,
        new: &SecretSlice<u8>,
        label: &str,
        argon: Argon2Params,
    ) -> Result<(), VaultError> {
        if !valid_label(label) {
            return Err(VaultError::InvalidLabel);
        }
        let slot = self.slot(current, new, label, argon, id)?;
        Ok(self.store.update_slot(&slot)?)
    }

    /// Renames password `id`; the label is not secret, so no password is asked.
    pub fn rename_password(&self, id: i64, label: &str) -> Result<(), VaultError> {
        if !valid_label(label) {
            return Err(VaultError::InvalidLabel);
        }
        let mut slot = self
            .store
            .slots()?
            .into_iter()
            .find(|slot| slot.slot_id == id)
            .ok_or(StoreError::NotFound)?;
        slot.label = label.trim().to_owned();
        Ok(self.store.update_slot(&slot)?)
    }

    /// Removes password `id`, after `current` opens the gallery. The last one stays.
    pub fn remove_password(&self, id: i64, current: &SecretSlice<u8>) -> Result<(), VaultError> {
        open_master(&self.store, &self.gallery_id, current)?;
        if self.passwords()?.len() <= 1 {
            return Err(VaultError::LastPassword);
        }
        Ok(self.store.delete_slot(id)?)
    }

    /// A password slot wrapping the master key that `current` opens, for `new`.
    fn slot(
        &self,
        current: &SecretSlice<u8>,
        new: &SecretSlice<u8>,
        label: &str,
        argon: Argon2Params,
        slot_id: i64,
    ) -> Result<KeySlot, VaultError> {
        if !format::argon_within_bounds(argon) {
            return Err(VaultError::InvalidCost);
        }
        let master = open_master(&self.store, &self.gallery_id, current)?;
        let salt: [u8; 16] = random::array()?;
        let slot_key = lockshot_crypto::password::derive(new.expose_secret(), &salt, argon)?;
        let wrapped = aead::seal(
            SLOT_AEAD,
            &slot_key,
            &aad(Kind::MasterKey, &self.gallery_id),
            &master,
        )?;
        Ok(KeySlot {
            slot_id,
            kind: format::SLOT_PASSWORD.to_owned(),
            kdf_params: format::encode_slot_params(argon, SLOT_AEAD),
            salt: salt.to_vec(),
            wrapped_master_key: wrapped,
            label: label.trim().to_owned(),
        })
    }

    /// The capture's own cipher and its content key, which encrypts the frozen screen.
    fn content_key(&self, row: &CaptureRow) -> Result<(AeadId, Zeroizing<[u8; 32]>), VaultError> {
        Ok((
            content_cipher(row)?,
            unwrap_content_key(&self.private, row)?,
        ))
    }

    /// The capture's own cipher and the key of its scene (meta, thumbnail, annotations and
    /// versions): its scene key, or its content key when it has none (format 5).
    fn scene_key(&self, row: &CaptureRow) -> Result<(AeadId, Zeroizing<[u8; 32]>), VaultError> {
        Ok((content_cipher(row)?, unwrap_scene_key(&self.private, row)?))
    }

    /// Changes the gallery's key pair: a new one with `suite`, every capture's content
    /// key unwrapped with its own key pair and sealed to the new one, then the old key pairs
    /// removed, all in one transaction, so an interruption changes nothing. The images are not
    /// encrypted again: each capture keeps its own cipher. `progress` hears how many of the
    /// captures are done. Returns the new key's fingerprint, for the pin outside the gallery.
    ///
    /// Refused with [`VaultError::NotClean`] while the header, a key pair or a capture failed
    /// its check: re-signing would vouch for them.
    pub fn rekey(
        &mut self,
        suite: Suite,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<[u8; 32], VaultError> {
        self.renew(suite, None, progress)
    }

    /// Changes the master key: after `current` (any password of the gallery) opens it, the
    /// gallery opens with the `new` passwords alone, each with its label, and every password
    /// it had is removed, as each opens the old master key only. A copy of the gallery and a
    /// password someone kept then open nothing saved from now on: the key pair changes too, as
    /// in [`Unlocked::rekey`] with the current algorithm; each capture's scene (meta,
    /// thumbnail, annotations and versions) moves to a new scene key, so re-edits stay out of
    /// reach of an old content key; and the whole gallery is signed again with the new master
    /// key. All in one transaction.
    ///
    /// Refused as `rekey` is while the gallery has alerts; with
    /// [`VaultError::DamagedVersions`] while a version fails its tag; with
    /// [`VaultError::SamePassword`] when a new password already opens the gallery or two new
    /// ones are the same; with [`VaultError::TooManyPasswords`] for none, or more than a
    /// gallery may have.
    pub fn change_master_key(
        &mut self,
        current: &SecretSlice<u8>,
        new: &[(SecretSlice<u8>, String)],
        argon: Argon2Params,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<[u8; 32], VaultError> {
        if new.is_empty() || new.len() > MAX_SLOTS_TRIED {
            return Err(VaultError::TooManyPasswords);
        }
        if new.iter().any(|(_, label)| !valid_label(label)) {
            return Err(VaultError::InvalidLabel);
        }
        if !format::argon_within_bounds(argon) {
            return Err(VaultError::InvalidCost);
        }
        for (index, (password, _)) in new.iter().enumerate() {
            if new[..index]
                .iter()
                .any(|(other, _)| other.expose_secret() == password.expose_secret())
            {
                return Err(VaultError::SamePassword);
            }
        }
        open_master(&self.store, &self.gallery_id, current)?;
        // Tries every slot, so a password about to be removed counts too.
        for (password, _) in new {
            if open_master(&self.store, &self.gallery_id, password).is_ok() {
                return Err(VaultError::SamePassword);
            }
        }
        let (_, suite, _) = self.current.as_ref().ok_or(VaultError::NotClean)?;
        let suite = *suite;
        let master = random::key()?;
        let mut slots = Vec::with_capacity(new.len());
        for (password, label) in new {
            let salt: [u8; 16] = random::array()?;
            let slot_key =
                lockshot_crypto::password::derive(password.expose_secret(), &salt, argon)?;
            slots.push(KeySlot {
                slot_id: 0,
                kind: format::SLOT_PASSWORD.to_owned(),
                kdf_params: format::encode_slot_params(argon, SLOT_AEAD),
                salt: salt.to_vec(),
                wrapped_master_key: aead::seal(
                    SLOT_AEAD,
                    &slot_key,
                    &aad(Kind::MasterKey, &self.gallery_id),
                    &*master,
                )?,
                label: label.trim().to_owned(),
            });
        }
        let keys = MasterKeys::derive(&*master, &self.gallery_id)?;
        self.renew(suite, Some((keys, slots)), progress)
    }

    /// A new key pair with `suite` for every capture and, with `master`, a new master key: its
    /// keys sign the gallery again, every scene moves to a new scene key, and its slots replace
    /// every slot.
    fn renew(
        &mut self,
        suite: Suite,
        master: Option<(Box<MasterKeys>, Vec<KeySlot>)>,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<[u8; 32], VaultError> {
        if self.current.is_none() {
            return Err(VaultError::NotClean);
        }
        // As they are now, not only as unlocking found them: a key pair or header changed on
        // disk since is not replaced without a word.
        let keypairs = self.store.keypairs()?;
        let header = self
            .store
            .meta(format::META_HEADER_AUTH)?
            .unwrap_or_default();
        if keypairs.iter().any(|row| {
            !self.private.contains_key(&row.id)
                || !self.keys.check(&format::keypair_message(row), &row.auth)
        }) || !self.keys.check(
            &format::header_message(&self.gallery_id, &current_keypair(&self.store)?),
            &header,
        ) {
            return Err(VaultError::NotClean);
        }
        let rows = self.store.captures()?;
        if rows
            .iter()
            .any(|row| self.state(row) == CaptureState::Tampered)
        {
            return Err(VaultError::NotClean);
        }
        // A capture removed on disk is an alert too, whoever reported it first.
        let listed = self
            .keys
            .read_authenticated(
                &self.gallery_id,
                self.store.meta(format::META_AUTHENTICATED)?,
            )
            .map_err(|_| VaultError::NotClean)?;
        if listed
            .iter()
            .any(|seq| !rows.iter().any(|row| row.seq == *seq))
        {
            return Err(VaultError::NotClean);
        }
        // Every capture's keys are needed: their key pairs go.
        let unreadable = rows
            .iter()
            .filter(|row| {
                unwrap_content_key(&self.private, row).is_err()
                    || unwrap_scene_key(&self.private, row).is_err()
            })
            .count();
        if unreadable > 0 {
            return Err(VaultError::Unreadable(unreadable));
        }
        let fresh = master.is_some();
        // A new master key signs every version again, so each must pass first. Unlocking does
        // not read versions, so these get an answer of their own.
        if fresh {
            let mut damaged = 0;
            for row in &rows {
                if self.checked_versions(row).is_err() {
                    damaged += 1;
                }
            }
            if damaged > 0 {
                return Err(VaultError::DamagedVersions(damaged));
            }
        }
        // The slow part (key generation, unwrapping, wrapping and encrypting again) comes
        // before the transaction, so the tray program is not kept waiting to store a capture.
        let pair = kem::generate(suite.kem)?;
        let total = rows.len();
        let mut prepared: HashMap<[u8; 16], Prepared> = HashMap::new();
        for (done, row) in rows.iter().enumerate() {
            progress(done, total);
            let versions = if fresh {
                self.store.versions(&row.id)?
            } else {
                Vec::new()
            };
            let (keys, new_versions) =
                rekey_row(&self.private, suite, &pair.public, row, &versions, fresh)?;
            prepared.insert(
                row.id,
                Prepared {
                    row: row.clone(),
                    versions,
                    keys,
                    new_versions,
                },
            );
        }
        let (keys, private, gallery_id) = (&self.keys, &self.private, self.gallery_id);
        // What signs the gallery from now on: the new master key's, or the same.
        let signer: &MasterKeys = master.as_ref().map_or(keys, |(new, _)| new);
        let (new, list) =
            self.store
                .atomically(|store| -> Result<(KeypairRow, BTreeSet<i64>), VaultError> {
                    let mut new = KeypairRow {
                        id: 0,
                        suite: suite.to_bytes().to_vec(),
                        public_key: pair.public.clone(),
                        wrapped_private_key: Vec::new(),
                        auth: Vec::new(),
                    };
                    new.id = store.add_keypair(&new)?;
                    new.wrapped_private_key = aead::seal(
                        suite.aead,
                        &signer.private_key,
                        &format::keypair_aad(Kind::PrivateKey, &gallery_id, new.id),
                        &pair.secret,
                    )?;
                    new.auth = signer.keypair_auth(&new);
                    store.update_keypair(&new)?;
                    // The list as it is now, checked: another copy of the program may have
                    // accepted captures since this one read it.
                    let authenticated = keys
                        .read_authenticated(&gallery_id, store.meta(format::META_AUTHENTICATED)?)
                        .map_err(|_| VaultError::NotClean)?;
                    for mut row in store.captures()? {
                        let accepted = authenticated.contains(&row.seq);
                        // A capture changed since the check above is not signed again.
                        if accepted && !keys.check(&format::capture_message(&row), &row.auth) {
                            return Err(VaultError::NotClean);
                        }
                        // So is a version: the new master key would vouch for it.
                        let versions = if fresh {
                            store.versions(&row.id)?
                        } else {
                            Vec::new()
                        };
                        if versions.iter().any(|version| {
                            !keys.check(&format::version_message(version), &version.auth)
                        }) {
                            return Err(VaultError::NotClean);
                        }
                        let (mut rekeyed, new_versions) = match prepared.get(&row.id) {
                            Some(ready) if ready.row == row && ready.versions == versions => {
                                (ready.keys.clone(), ready.new_versions.clone())
                            }
                            // Stored by the tray program (or changed) meanwhile: done here.
                            _ => rekey_row(private, suite, &pair.public, &row, &versions, fresh)?,
                        };
                        rekeyed.keypair_id = new.id;
                        store.set_keys(&row.id, &rekeyed)?;
                        for mut version in new_versions {
                            version.auth = signer.tag(&format::version_message(&version));
                            store.set_version(&version)?;
                        }
                        if accepted {
                            row.keypair_id = new.id;
                            row.wrapped_key = rekeyed.wrapped_key;
                            row.scene_key = rekeyed.scene_key;
                            row.meta = rekeyed.meta;
                            row.thumbnail = rekeyed.thumbnail;
                            row.annotations = rekeyed.annotations;
                            store.set_capture_auth(&row.id, &signer.capture_auth(&row))?;
                        }
                    }
                    store.set_meta(format::META_CURRENT_KEYPAIR, &new.id.to_be_bytes())?;
                    store.set_meta(
                        format::META_HEADER_AUTH,
                        &signer.header_auth(&gallery_id, &new),
                    )?;
                    for old in store.keypairs()? {
                        if old.id != new.id {
                            store.delete_keypair(old.id)?;
                        }
                    }
                    if let Some((_, slots)) = &master {
                        store.set_meta(
                            format::META_AUTHENTICATED,
                            &signer.authenticated(&gallery_id, &authenticated),
                        )?;
                        // Every slot there wraps the old master key, whatever its kind: none
                        // would open anything.
                        for old in store.slots()? {
                            store.delete_slot(old.slot_id)?;
                        }
                        for slot in slots {
                            store.add_slot(slot)?;
                        }
                    }
                    Ok((new, authenticated))
                })?;
        progress(total, total);
        // The old private keys and master keys are wiped as they are dropped.
        if let Some((keys, _)) = master {
            self.keys = keys;
        }
        self.private.clear();
        self.private.insert(new.id, (suite, pair.secret));
        self.current = Some((new.id, suite, new.public_key.clone()));
        *self.authenticated() = list;
        Ok(key_fingerprint(&new.suite, &new.public_key))
    }
}

/// A capture as a key change found it, and what it becomes.
struct Prepared {
    row: CaptureRow,
    versions: Vec<VersionRow>,
    keys: Rekeyed,
    new_versions: Vec<VersionRow>,
}

/// A capture's keys sealed to `public` (its key pair id is set by the caller). With
/// `fresh_scene`, its scene and `versions` move to a new scene key, and come back untagged;
/// without, the scene stays as it is and no version is returned.
fn rekey_row(
    private: &HashMap<i64, (Suite, Zeroizing<Vec<u8>>)>,
    suite: Suite,
    public: &[u8],
    row: &CaptureRow,
    versions: &[VersionRow],
    fresh_scene: bool,
) -> Result<(Rekeyed, Vec<VersionRow>), VaultError> {
    let id = &row.id;
    let content = unwrap_content_key(private, row)?;
    let wrapped_key = kem::wrap(suite, public, &content, &aad(Kind::ContentKey, id))?;
    if !fresh_scene {
        let scene_key = if row.scene_key.is_empty() {
            Vec::new()
        } else {
            let key = unwrap_key(private, row, &row.scene_key, Kind::SceneKey)?;
            kem::wrap(suite, public, &key, &aad(Kind::SceneKey, id))?
        };
        let rekeyed = Rekeyed {
            keypair_id: 0,
            wrapped_key,
            scene_key,
            meta: row.meta.clone(),
            thumbnail: row.thumbnail.clone(),
            annotations: row.annotations.clone(),
        };
        return Ok((rekeyed, Vec::new()));
    }
    let cipher = content_cipher(row)?;
    let old = unwrap_scene_key(private, row)?;
    let new = random::key()?;
    let again = |kind: Kind, data: &[u8]| -> Result<Vec<u8>, VaultError> {
        let plain = aead::open(cipher, &old, &aad(kind, id), data)?;
        Ok(aead::seal(cipher, &new, &aad(kind, id), &plain)?)
    };
    let rekeyed = Rekeyed {
        keypair_id: 0,
        wrapped_key,
        scene_key: kem::wrap(suite, public, &new, &aad(Kind::SceneKey, id))?,
        meta: again(Kind::Meta, &row.meta)?,
        thumbnail: again(Kind::Thumbnail, &row.thumbnail)?,
        annotations: again(Kind::Annotations, &row.annotations)?,
    };
    let versions = versions
        .iter()
        .map(|version| {
            Ok(VersionRow {
                meta: again(Kind::VersionMeta, &version.meta)?,
                thumbnail: again(Kind::VersionThumbnail, &version.thumbnail)?,
                annotations: again(Kind::VersionAnnotations, &version.annotations)?,
                auth: Vec::new(),
                ..version.clone()
            })
        })
        .collect::<Result<_, VaultError>>()?;
    Ok((rekeyed, versions))
}

/// A capture's content key, unwrapped with the private key of the key pair it was sealed to.
fn unwrap_content_key(
    private: &HashMap<i64, (Suite, Zeroizing<Vec<u8>>)>,
    row: &CaptureRow,
) -> Result<Zeroizing<[u8; 32]>, VaultError> {
    unwrap_key(private, row, &row.wrapped_key, Kind::ContentKey)
}

/// A capture's scene key, or its content key when it has none.
fn unwrap_scene_key(
    private: &HashMap<i64, (Suite, Zeroizing<Vec<u8>>)>,
    row: &CaptureRow,
) -> Result<Zeroizing<[u8; 32]>, VaultError> {
    if row.scene_key.is_empty() {
        unwrap_content_key(private, row)
    } else {
        unwrap_key(private, row, &row.scene_key, Kind::SceneKey)
    }
}

/// A key of the capture, sealed to its key pair under `kind`'s AAD.
fn unwrap_key(
    private: &HashMap<i64, (Suite, Zeroizing<Vec<u8>>)>,
    row: &CaptureRow,
    wrapped: &[u8],
    kind: Kind,
) -> Result<Zeroizing<[u8; 32]>, VaultError> {
    let (suite, secret) = private
        .get(&row.keypair_id)
        .ok_or(VaultError::Corrupt("unknown key pair"))?;
    Ok(kem::unwrap(*suite, secret, wrapped, &aad(kind, &row.id))?)
}

/// The cipher of a capture's content and scene.
fn content_cipher(row: &CaptureRow) -> Result<AeadId, VaultError> {
    AeadId::from_code(row.content_aead).ok_or(VaultError::Corrupt("content cipher"))
}

fn gallery_id(store: &Store) -> Result<[u8; 16], VaultError> {
    store
        .meta(format::META_GALLERY_ID)?
        .and_then(|id| id.try_into().ok())
        .ok_or(VaultError::Corrupt("gallery id"))
}

fn current_keypair(store: &Store) -> Result<KeypairRow, VaultError> {
    let id = store
        .meta(format::META_CURRENT_KEYPAIR)?
        .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok())
        .map(i64::from_be_bytes)
        .ok_or(VaultError::Corrupt("current key pair"))?;
    store
        .keypairs()?
        .into_iter()
        .find(|row| row.id == id)
        .ok_or(VaultError::Corrupt("current key pair"))
}

/// At most this many slots are tried: each costs a full Argon2 run.
const MAX_SLOTS_TRIED: usize = 8;

/// The master key, on the heap where the slot's AEAD put it (no stack copy).
fn open_master(
    store: &Store,
    gallery_id: &[u8; 16],
    password: &SecretSlice<u8>,
) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    // The slot parameters cannot be authenticated (they come before the master key), so
    // out-of-bounds ones are skipped rather than run: they could take hours or all memory.
    let slots = store.slots()?;
    let usable = slots
        .iter()
        .filter_map(|slot| Some((slot, format::decode_slot_params(&slot.kdf_params)?)))
        .take(MAX_SLOTS_TRIED);
    for (slot, (argon, slot_aead)) in usable {
        let Ok(slot_key) =
            lockshot_crypto::password::derive(password.expose_secret(), &slot.salt, argon)
        else {
            continue;
        };
        if let Ok(master) = aead::open(
            slot_aead,
            &slot_key,
            &aad(Kind::MasterKey, gallery_id),
            &slot.wrapped_master_key,
        ) {
            if master.len() != 32 {
                return Err(VaultError::Corrupt("master key"));
            }
            return Ok(master);
        }
    }
    Err(VaultError::WrongPassword)
}

#[cfg(test)]
mod tests;
