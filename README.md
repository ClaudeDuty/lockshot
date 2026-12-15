# Lockshot

A screenshot tool for Windows with the quick flow of Print Screen → select → annotate → copy,
and an encrypted gallery of every capture you keep.

> **Status:** early versions, for Windows 10/11 x64. Download the `.zip` from the
> [releases](https://github.com/ClaudeDuty/lockshot/releases), or [build it](#building). Linux
> (X11) is planned.

**User manual:** [English](docs/manual/en/README.md) ·
[Português (Brasil)](docs/manual/pt-BR/README.md)

## Features

- **Capture.** Print Screen freezes every monitor at once; drag a region, adjust it with eight
  handles or the arrow keys, and see its size in pixels. Per-monitor DPI aware.
- **Annotate.** Pencil, line, arrow, rectangle, ellipse (outlined or filled), highlighter and
  text, a color picker with an advanced mode and an eyedropper with a loupe, stroke size on the
  mouse wheel, undo and redo.
- **Text.** Full editing with the keyboard, the mouse and the clipboard, input methods included;
  bold, italic, underline, strikethrough, alignment, a background and an outline.
- **Redact.** Pixelate or blur an area; it is applied for good to the image you copy or save. For
  real secrets use a filled rectangle: it is the only one that leaves no trace of what is under it.
- **Annotations stay editable.** They are vector objects: select, move, resize, recolor or delete
  them after drawing. The image is only flattened when you copy or save it.
- **Copy or save.** Ctrl+C copies the capture without it entering Windows clipboard history or the
  cloud clipboard. Ctrl+S saves a losslessly optimized PNG.
- **Encrypted gallery.** Every copied or saved capture is kept in a gallery that only opens with
  your password (or any of up to eight): thumbnails by day, a viewer, copy, export, delete, and
  auto-lock.
- **Re-edit.** A capture keeps its whole frozen screen, so you can reopen it later, change the
  selection and the annotations, and save over it (earlier versions are kept) or as a new capture.
- **English and Brazilian Portuguese**, following the Windows display language or as you choose.

## Security

- Capturing never asks for the password. Each capture gets its own content key, sealed to the
  gallery's public key; only reading needs the private key, which the password unlocks.
- Default suite: **ML-KEM-1024 + HKDF-SHA-384 + AES-256-GCM** (post-quantum, CNSA 2.0 profile).
  The password goes through Argon2id. Other suites (X-Wing, X25519, P-384, RSA-OAEP and others)
  are supported, and each one's id is stored with the data it protects.
- No image, thumbnail or capture metadata is written to disk in plain text, except a PNG you
  explicitly save. The gallery's name and the passwords' labels are stored in the clear.
- Keys live in zeroizing buffers and are wiped when the gallery locks.
- Every object is authenticated: a capture changed on disk is detected and not shown.
- No cryptographic primitive is implemented here: everything goes through RustCrypto crates and
  `hpke-ng`, behind a single crate tested with official vectors.
- The keys can be changed later: a new key pair with any suite, or a new master key with new
  passwords, after which an old password opens nothing saved from then on.

What it does not do:

- It does not protect an unlocked gallery from a program running as you, nor the screen itself.
- Copies of the gallery's folder made earlier keep opening with the passwords they had.
- Annotations and redactions hide nothing inside the gallery: a capture keeps the screen under
  them so it can be edited again, and whoever opens the gallery can move them away.
- Text typed into a password field leaves copies in the program's memory that cannot be wiped.
- It has not been audited by an independent third party.

The on-disk format is described in [docs/FORMAT.md](docs/FORMAT.md).

## Building

Everything builds inside Docker; the host only needs Docker.

```sh
docker compose up -d
docker compose exec build sh scripts/build-windows.sh
```

The executables land in `target/x86_64-pc-windows-gnu/release/`:

- `lockshot.exe`, the tray program that captures;
- `lockshot-gallery.exe`, the gallery, next to it;
- `lockshot-cli.exe`, the [command line](docs/manual/en/cli.md);
- `THIRD-PARTY-LICENSES.txt`, the notices of the libraries inside them.

Lockshot is portable: its settings (`lockshot.toml`) live next to the executables.

To pack them for download, as a `.zip` with the licenses and its SHA-256 in `target/dist/`:

```sh
docker compose exec build python3 scripts/package-windows.py
```

Tests and lints:

```sh
docker compose exec build cargo test --workspace
docker compose exec build cargo clippy --workspace --all-targets -- -D warnings
docker compose exec build cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings
```

## Layout

The workspace follows ports and adapters: `lockshot-core` holds the domain and the traits, the
pure crates (tools, actions, gallery, crypto, vault, store, i18n) build and test on any OS, and
the operating system lives only in `lockshot-platform-*`.

| Crate | What it holds |
| --- | --- |
| `lockshot-core` | document model, geometry, undo and redo, the traits the rest implements |
| `lockshot-tools`, `lockshot-actions` | annotation tools and toolbar actions, each with its registry |
| `lockshot-crypto` | the only entry point to cryptography |
| `lockshot-vault`, `lockshot-store` | passwords, keys and locking; the SQLite index and the encrypted files |
| `lockshot-gallery`, `lockshot-i18n` | the gallery's use cases; the translations (Fluent) |
| `lockshot-ui` | the capture overlay |
| `lockshot-platform-windows`, `lockshot-platform-x11` | the operating system's side |
| `lockshot-app`, `lockshot-gallery-app`, `lockshot-cli` | the executables |

## License

Lockshot is free software, licensed under the
[GNU General Public License, version 3 or later](LICENSE). The gallery's interface is built with
[Slint](https://slint.dev), used under its GPLv3 license.

The libraries inside the executables and their licenses are listed in `THIRD-PARTY-LICENSES.txt`,
which the build writes next to them. It and `LICENSE` must go wherever the executables go, as they
do in the `.zip`.

The test vectors in `crates/lockshot-crypto/tests/vectors/` come from
[Wycheproof](https://github.com/C2SP/wycheproof) (Apache License 2.0), RFC 9180 and the HPKE
post-quantum draft.
