# Lockshot on-disk format

One section per format version. A version, once released, is never edited: changes go into a
new section, with a migration, a backup before migrating, and a test that opens the fixture of
the previous version (`tests/fixtures/v<N>-basic/`).

## Version 1

Frozen on 2026-12-07. Fixture: `tests/fixtures/v1-basic/` (see
`crates/lockshot-gallery/tests/fixture_v1.rs`).

### Layout

A gallery is a folder:

```text
gallery.lockshot                       SQLite index
blobs/<first byte>/<capture id>.blob   one encrypted frozen screen per capture
```

Ids are 16 random bytes written as 32 lowercase hex digits. Nothing in the folder is plaintext
except the capture ids, their order, the algorithm codes and the public keys.

The index is an SQLite database with `PRAGMA application_id = 0x4C4B5348` ("LKSH") and
`PRAGMA user_version = 1`. It is opened with `secure_delete = ON` and `synchronous = FULL`.

### Tables

```sql
CREATE TABLE meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);
CREATE TABLE key_slots (
    slot_id INTEGER PRIMARY KEY, kind TEXT NOT NULL, kdf_params BLOB NOT NULL,
    salt BLOB NOT NULL, wrapped_master_key BLOB NOT NULL, label TEXT NOT NULL DEFAULT '');
CREATE TABLE keypairs (
    id INTEGER PRIMARY KEY, suite BLOB NOT NULL, public_key BLOB NOT NULL,
    wrapped_private_key BLOB NOT NULL, auth BLOB NOT NULL);
CREATE TABLE captures (
    seq INTEGER PRIMARY KEY AUTOINCREMENT, id BLOB NOT NULL UNIQUE,
    keypair_id INTEGER NOT NULL REFERENCES keypairs (id), wrapped_key BLOB NOT NULL,
    meta BLOB NOT NULL, thumbnail BLOB NOT NULL, annotations BLOB NOT NULL,
    auth BLOB NOT NULL);
```

`meta` keys:

| Key | Value |
| --- | --- |
| `format` | the ASCII bytes `lockshot` |
| `gallery_id` | 16 random bytes |
| `master_kdf` | KDF code (u16, big-endian) for derivations from the master key: `0x0002` (HKDF-SHA-384) |
| `current_keypair` | id (i64, big-endian) of the key pair new captures are sealed to |
| `header_auth` | HMAC of the header message (below) |

### Algorithm codes

A suite is stored as 6 bytes: KEM, KDF and AEAD codes, each u16 big-endian. Codes are the IANA
HPKE ones where they exist.

| KEM | Code | | KDF | Code | | AEAD (256-bit key, 96-bit nonce, 128-bit tag) | Code |
| --- | --- | --- | --- | --- | --- | --- | --- |
| P-256 | `0x0010` | | HKDF-SHA-256 | `0x0001` | | AES-256-GCM | `0x0002` |
| P-384 | `0x0011` | | HKDF-SHA-384 | `0x0002` | | ChaCha20-Poly1305 | `0x0003` |
| P-521 | `0x0012` | | HKDF-SHA-512 | `0x0003` | | Serpent-256-GCM | `0xff01` |
| X25519 | `0x0020` | | | | | Twofish-256-GCM | `0xff02` |
| X448 | `0x0021` | | | | | Camellia-256-GCM | `0xff03` |
| ML-KEM-768 | `0x0041` | | | | | | |
| ML-KEM-1024 | `0x0042` | | | | | | |
| X-Wing (draft 06) | `0x647a` | | | | | | |
| RSA-OAEP-3072, SHA-256 | `0xff30` | | | | | | |
| RSA-OAEP-4096, SHA-256 | `0xff40` | | | | | | |

The default suite is `0042 0002 0002`: ML-KEM-1024, HKDF-SHA-384, AES-256-GCM.

### Encrypted objects

Every AEAD output is `nonce (12) || ciphertext || tag (16)`, with a fresh random nonce.

The AAD of an object is the ASCII `lockshot/v1/` + its kind + `/` + a 16-byte id:

| Kind | Id | Where | Key |
| --- | --- | --- | --- |
| `master-key` | gallery id | `key_slots.wrapped_master_key` | slot key, slot's AEAD |
| `private-key` | gallery id, then the key pair id (i64, big-endian) | `keypairs.wrapped_private_key` | private-key key, the key pair's AEAD |
| `content-key` | capture id | `captures.wrapped_key` | the key pair's public key (below) |
| `frame` | capture id | the blob file | content key, the key pair's AEAD |
| `thumbnail` | capture id | `captures.thumbnail` | content key |
| `annotations` | capture id | `captures.annotations` | content key |
| `meta` | capture id | `captures.meta` | content key |

### Keys

1. **Slot key**: Argon2id (version 0x13, 32-byte output) of the password with the slot's
   `salt` (16 random bytes) and `kdf_params`: `0x01` (layout version), memory in KiB,
   iterations, lanes (u32 big-endian each), the slot's AEAD code (u16 big-endian). Defaults:
   128 MiB, 4 lanes, iterations calibrated to about one second, AES-256-GCM. `kind` is
   `password`; only one slot exists in version 1, the table allows more.
2. **Master key**: 32 random bytes, stored only in slots.
3. **Private-key key** and **authentication key**: HKDF with the `master_kdf` hash, input the
   master key, salt the gallery id, info `lockshot/v1/private-key` and `lockshot/v1/auth`,
   32 bytes each.
4. **Content key**: 32 random bytes per capture, never stored in the clear.

Private keys are the KEM's own encoding (the HPKE `SerializePrivateKey`; PKCS#8 DER for RSA);
public keys likewise (SubjectPublicKeyInfo DER for RSA).

### Sealing a content key (`captures.wrapped_key`)

For every KEM but RSA: HPKE base mode, export-only AEAD (`0xffff`), with the key pair's KEM
and KDF, `info` = `lockshot/v1/key-wrap`. The sender exports 32 bytes with the object's AAD as
the exporter context; that wrapping key seals the content key with the key pair's AEAD and the
same AAD. Stored: `enc || nonce || sealed key || tag`, `enc` having the KEM's fixed length.

For RSA: RSA-OAEP with SHA-256 and MGF1-SHA-256, the AAD as the label, the 32-byte content key
as the message. Stored: the ciphertext.

### Authentication

HMAC with the `master_kdf` hash and the authentication key, over a message made of parts,
each prefixed by its length (u32, big-endian):

| Tag | Parts |
| --- | --- |
| `keypairs.auth` | `keypair`, id (i64), suite, public key, wrapped private key |
| `meta.header_auth` | `header`, gallery id, current key pair id (i64), its suite, its public key |
| `captures.auth` | `capture`, id, key pair id (i64), wrapped key, meta, thumbnail, annotations |

`captures.auth` is empty for a capture saved while the gallery was locked; the next unlock
computes it and reports the capture as new. A tag that does not match marks the capture as
tampered. The blob needs no tag: its AEAD binds it to the content key and the capture id.

### Plaintext of the content objects

- `frame`: PNG, 8-bit RGBA, of the whole frozen screen (or only the selection when that option
  is off).
- `thumbnail`: PNG, 8-bit RGBA, the selection scaled down to at most 256 px on its longer side.
- `annotations`: JSON array; each annotation an object with `kind`, `bounds`
  (`[left, top, right, bottom]`) and the kind's own fields. Kinds this version does not know
  are kept verbatim.
- `meta`: JSON object: `version` (1), `taken_at` (seconds since 1970, UTC), `origin` (`[x, y]`
  of the stored image on the desktop), `monitors` and `selection` (`[x, y, width, height]` in
  stored-image coordinates), `width`, `height`, `annotations_version` (1).

### Writing

A blob is written to `blobs/<id>.tmp`, synced, and renamed into place; only then is its row
inserted, in a transaction. Unlocking deletes blobs without a row and leftover `.tmp` files.
Deleting a capture deletes its row, then its blob.

## Version 2

Frozen on 2026-12-07. Fixture: `tests/fixtures/v2-basic/` (see
`crates/lockshot-gallery/tests/fixture_v2.rs`). `PRAGMA user_version = 2`.

Everything is as in version 1, except the plaintext of the `frame` and `thumbnail` objects:
they may be any lossless PNG (palette, gray, RGB or RGBA, any bit depth), as written by the
oxipng optimizer, not only 8-bit RGBA. Readers decode them to 8-bit RGBA.

Galleries may also carry a `name` in `meta`: UTF-8, 1 to 100 characters, trimmed, no control
characters, in the clear and not authenticated (it only labels the gallery before unlocking).
It is optional, so galleries without it (such as the fixtures) remain valid; readers then show
the folder name. Added before any release, together with the rest of version 2.

Migration from 1: none of the data changes (every version 1 PNG is a valid version 2 PNG); the
index is copied to `gallery.lockshot.v1.backup` and `user_version` is set to 2.

## Version 3

Frozen on 2026-12-07. Fixture: `tests/fixtures/v3-basic/` (see
`crates/lockshot-gallery/tests/fixture_v3.rs`). `PRAGMA user_version = 3`. Everything is as in
version 2, except what follows. It closes the medium findings of a security review.

### Each capture records its cipher

`captures` gains a last column, `content_aead INTEGER NOT NULL DEFAULT 0`: the AEAD code that
encrypted the capture's `frame`, `thumbnail`, `annotations` and `meta`. Readers use it, not the
AEAD of the capture's current key pair, so re-wrapping content keys for a key pair of another
suite leaves the content readable. `0` exists only in rows migrated from version 2,
until their first unlock.

### What a capture's tag covers

| Tag | Parts |
| --- | --- |
| `captures.auth` | `capture-v3`, id, seq (i64), key pair id (i64), content AEAD code (u16), wrapped key, meta, thumbnail, annotations |

Adding `seq` keeps a row from being renumbered unnoticed; adding the code keeps it from being
changed.

### The list of authenticated captures

`meta` gains the key `authenticated`: the `seq` of every capture the gallery has accepted, as
i64 big-endian, strictly ascending, followed by an HMAC (as in version 1, 48 bytes) over the
message `authenticated`, gallery id, the list's bytes. A gallery is created with an empty list.

At unlock, for each capture:

- in the list: its tag must verify, or the capture is tampered;
- not in the list: it is new (saved by someone holding only the public key); it is signed and
  added to the list;
- a `seq` in the list with no capture left is reported as missing (removed on disk), once.

Clearing a capture's tag therefore no longer passes it off as new. While the gallery is open,
every read checks the capture's tag and the list again; a tampered capture is neither shown nor
opened, and only an authenticated capture can be re-edited. Captures saved while the gallery is
open are signed and listed at once. Deleting a capture removes it from the list in the same
transaction. A list whose tag fails makes the gallery unreadable.

### Migration from 2

The index is copied to `gallery.lockshot.v2.backup` (replacing a copy left by an interrupted
migration), then `ALTER TABLE captures ADD COLUMN content_aead INTEGER NOT NULL DEFAULT 0` runs
and `user_version` is set to 3. The first unlock finds no list: it checks every non-empty tag
against the version 2 message (`capture`, id, key pair id, wrapped key, meta, thumbnail,
annotations), fills `content_aead` with the AEAD of the capture's key pair, signs every capture
that passes (and every new one) with the version 3 message, and writes the list, all in one
transaction. Captures that fail stay in the list as tampered. Removing the list later gains
nothing: version 3 tags fail the version 2 check, so every capture shows as tampered.

### Limits readers enforce

Slot parameters are read before anything can be authenticated, so readers skip a slot whose
Argon2id settings ask for more than 4 GiB of memory, 0 or more than 100 iterations, 0 or more
than 16 lanes, or more than 16 GiB of memory times iterations; at most 8 slots are tried. Writers refuse such
settings too.

A key pair whose tag fails, or whose private key does not open, is left out instead of making
the gallery unreadable: captures sealed to it are listed without content, and nothing new is
sealed while the current key pair or the header fails its check.

### Writing

Creating a gallery writes every row in one transaction; an index whose tables are all empty is
what an interrupted creation left, and creating a gallery there replaces it. Unlocking removes
orphan blobs and `.tmp` files only when they are at least 10 minutes old (a capture may be being
saved). A `.tmp` file whose capture has a row but no blob is the blob of a rename lost in a
power cut: it is renamed into place.

### Migration backups

A backup `gallery.lockshot.v<N>.backup` keeps the old key slots, wrapped private keys and every
capture's row of its time, deleted ones included. It is deleted at the first unlock that finds
the header intact, no capture tampered and none missing.

## Version 4

Frozen on 2026-12-08. Fixture: `tests/fixtures/v4-basic/` (see `crates/lockshot-gallery/tests/fixture_v4.rs`).
`PRAGMA user_version = 4`. Everything is as in version 3, except what follows. Re-editing a
capture keeps its previous scenes.

### The versions of a capture

```sql
CREATE TABLE capture_versions (
    capture_id  BLOB NOT NULL REFERENCES captures (id),
    number      INTEGER NOT NULL,
    meta        BLOB NOT NULL,
    thumbnail   BLOB NOT NULL,
    annotations BLOB NOT NULL,
    auth        BLOB NOT NULL,
    PRIMARY KEY (capture_id, number)
);
```

Saving over a capture moves its scene (`meta`, `thumbnail`, `annotations`) into a new row here,
numbered from 1, and writes the new scene into the capture's row, in one transaction. Rows are
never rewritten. The frozen screen (the blob) is shared by every version and never changes.

| Object | AAD id | Where | Key |
| --- | --- | --- | --- |
| `version-meta` | capture id | `capture_versions.meta` | the capture's content key |
| `version-thumbnail` | capture id | `capture_versions.thumbnail` | the capture's content key |
| `version-annotations` | capture id | `capture_versions.annotations` | the capture's content key |

Each object is encrypted again under a fresh nonce when it moves into a version, so it carries
its version kind. A version's tag is an HMAC (as for captures) over the message
`capture-version`, capture id, number (i64), meta, thumbnail, annotations.

### What the meta of a re-edited capture adds

The capture's `meta` JSON (and each version's) gains `edited_at` (seconds since 1970, UTC, of
the save that wrote this scene) and `versions` (how many rows the capture has in
`capture_versions`). Both are absent from a capture never re-edited, which has no versions.
The capture's tag covers its `meta`, so a removed or added version row is detected: the rows
must be numbered 1 to `versions`, each with a valid tag.

### Migration from 3

The index is copied to `gallery.lockshot.v3.backup`, then `capture_versions` is created and
`user_version` is set to 4. No row is rewritten and no tag changes.

### Deleting

Deleting a capture deletes its versions and its row in one transaction, then its blob.

## Changing keys, within version 4

Not a format change: version 4 already allows several rows in `keypairs` and names the current
one in `meta.current_keypair`. Recorded here because it rewrites rows.

1. The gallery is unlocked. A gallery with an alert (a header, key pair or capture tag that
   fails) keeps its keys: signing again would vouch for what someone changed.
2. Outside any transaction: a new key pair is generated, and every capture's content key is
   unwrapped with its own key pair and sealed to the new public key (`content-key` AAD, as
   when sealing).
3. One transaction: the new key pair row is added (private key under the private-key key with
   the `private-key` AAD and its own id, then tagged); every capture gets the new `keypair_id`
   and `wrapped_key` (a capture added since step 2, or whose wrapped key changed, is wrapped
   here); captures in the authenticated list are tagged again after their tag is checked;
   `current_keypair` and `header_auth` name the new pair; the old key pair rows are deleted.
   An interruption leaves the gallery as it was.
4. The frame, thumbnail, annotations, meta and versions are not touched: each capture keeps its
   content key and its own cipher (`content_aead`).

Storing a capture checks, inside its insert transaction, that `current_keypair` is still the
key pair it was sealed to; if not, the row is not inserted, the blob is removed and the sealer
reports the key change, so no capture is ever stored for a key pair that is gone.

The transaction reads the list of authenticated captures from `meta` (checking its tag) rather
than from the unlocking program's memory, so a capture another copy accepted meanwhile is tagged
again with the rest. A change is refused while a capture in that list is missing, or while any
capture's content key cannot be unwrapped. A capture whose wrapped key changed on disk since
step 2 fails its tag check if it was accepted, which refuses the whole change. Every write
transaction of the index (storing a capture included) takes the write lock at once (`BEGIN
IMMEDIATE`), so a writer waits for another one through the busy timeout instead of failing.

## Several passwords, within version 4

Not a format change: `key_slots` always allowed several rows. Each password is a row of kind
`password`, with its own salt, Argon2id cost and wrapped master key (the same master key), and a
`label` of 1 to 50 characters stored in the clear and not authenticated (it only names the
password in the gallery's Settings). Adding, changing or removing a password needs one of the
gallery's passwords, which opens the master key; the last password cannot be removed. Unlocking
tries at most 8 slots, so a gallery has at most 8 passwords; each password tried costs one
Argon2id derivation.

## Version 5

Frozen on 2026-12-14. Fixture: `tests/fixtures/v5-basic/` (see `crates/lockshot-gallery/tests/fixture_v5.rs`).
`PRAGMA user_version = 5`. Everything is as in version 4, except what follows. A capture's tag
now covers its frozen screen, and a capture's scene may have a key of its own, so that a content
key someone kept (with an old password and an old copy of the folder) neither replaces a frozen
screen unnoticed nor reads what is re-edited after a change of master key.

### Two columns

```sql
ALTER TABLE captures ADD COLUMN blob_digest BLOB NOT NULL DEFAULT x'';
ALTER TABLE captures ADD COLUMN scene_key BLOB NOT NULL DEFAULT x'';
```

- `blob_digest`: the SHA-256 of the blob as stored (the encrypted frame). Written by whoever
  stores the capture, and covered by the capture's tag. Opening a capture reads its blob and
  refuses it (as tampered) when the digest differs or is empty.
- `scene_key`: empty, or a 32-byte scene key sealed to the capture's key pair like the content
  key, with the AAD `lockshot/v1/scene-key/` + capture id. When it is not empty, the capture's
  `meta`, `thumbnail` and `annotations`, and every row of its `capture_versions`, are encrypted
  under it instead of the content key (same cipher, `content_aead`; same AADs). The frame always
  stays under the content key. Storing a capture writes no scene key; changing the master key
  gives every capture a new one.

### Tags

A capture's tag is an HMAC over the message `capture-v5`, capture id, `seq` (i64), key pair id
(i64), `content_aead` (u16), wrapped key, scene key, blob digest, meta, thumbnail, annotations,
framed as in version 3. The list of authenticated captures is tagged over `authenticated-v5`,
gallery id, `seq`s (version 3 used `authenticated`): a format 5 list never lets a version 3 tag
through, so a version 4 row put back after the migration shows as tampered.

### Migration from 4

The index is copied to `gallery.lockshot.v4.backup`, the two columns are added and
`user_version` is set to 5. The first unlock finds a list tagged the version 3 way: it checks
every listed capture against the version 3 message, and for those that pass (and every new one)
writes the digest of the blob as it is then and signs them with the version 5 message; then it
writes the list, tagged the version 5 way, all in one transaction. A capture whose tag fails
stays in the list as tampered.

### Writing the list

Every write that rewrites the list (accepting new captures, saving over a capture, deleting one,
unlocking) reads it from `meta` inside its own transaction and checks its tag with the keys the
program holds, then writes it changed. When the check fails (another copy of the program changed
the master key since this one unlocked), nothing is written and the program locks. Unlocking
writes the list only if it is still the one it read.

## Changing the master key, within version 5

Not a format change. Done from the Master Key page of the gallery's Settings, with one of the
current passwords and 1 to 8 new passwords, each with a label: they must all differ and open no
slot yet. The gallery must have no alert (as for a key change),
its header and key pairs must still check with the keys held, and every version of every capture
must pass its tag. Then:

1. Outside any transaction: a new master key and a slot for each new password (Argon2id), a
   new key pair with the current algorithms, and for every capture: its content key sealed to the
   new public key; a new scene key sealed to it; its scene and versions decrypted with their key
   (scene key or content key) and encrypted again under the new scene key.
2. One transaction: the new key pair row (private key under the new master key's private-key
   key, tagged with its auth key); every capture's keys and scene written, its versions written
   and tagged with the new auth key, and the captures in the list (read from `meta` and checked
   with the old auth key) tagged again after their old tag is checked; a capture stored or
   changed since step 1 is done again here; `current_keypair`, `header_auth` and the list tagged
   with the new auth key; the old key pair rows deleted; every slot deleted, whatever its kind,
   as each wraps the old master key, and the new passwords' slots added.

The frame of a capture that existed before keeps its content key: whoever had it before still
reads that frame, but cannot replace it (its digest is tagged), and reads nothing written
afterwards. The new key is then pinned in `lockshot.toml`.

## Annotation fields added within version 5

Not a format change: each annotation is a JSON object, its new fields are written only when they
differ from the default, and a reader keeps the fields and kinds it does not know. Colors are
written as in every annotation.

| Kind | Field | Type | Absent means |
| --- | --- | --- | --- |
| `rectangle`, `ellipse` | `filled` | bool | the outline only |
| `text` | `bold`, `italic`, `underline`, `strikethrough` | bool | no |
| `text` | `align` | `left`, `center`, `right` | `left` |
| `text` | `background` | color | no box behind the text |
| `text` | `outline` | color | no line around the letters |
| `text` | `font` | family name | the reader's default sans-serif family |

`font` is no longer written for new texts (every text uses the default family), but a text saved
with one keeps it. `extent` is measured with the fonts of the machine that last edited the text.

The kind `redact` covers a rectangle of the frozen screen: `corner` and `opposite` (two opposite
corners), `effect` (`pixelate` or `blur`; an unknown one is kept and drawn pixelated),
`strength` (the shared size, 1 to 60) and `color` (kept, not drawn). The look is worked out from
the frozen screen on every draw, so nothing of it is stored: whoever can open the capture can
also see what is under it.
