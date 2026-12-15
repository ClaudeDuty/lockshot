# Command line

`lockshot-cli.exe` works on galleries from a terminal. It is an advanced tool: its messages are in
English only, and the programs with windows cover everyday use.

Keep it in the same folder as `lockshot.exe`. They share `lockshot.toml`, and so the same list of
galleries.

```text
lockshot-cli init      <folder> <name> [--suite <kem>,<kdf>,<aead>]
lockshot-cli galleries
lockshot-cli activate  <folder>
lockshot-cli forget    <folder>
lockshot-cli add       <folder> <image.png>
lockshot-cli list      <folder>
lockshot-cli export    <folder> <capture id> <out.png>
lockshot-cli fill      <folder|active> <count> [options]
```

`<folder>` is always the gallery's own folder, the one with `gallery.lockshot` in it. Use quotes
around paths and names with spaces.

A command that works ends with exit code 0. One that fails says why and ends with 1.

## Passwords

`init`, `list` and `export` ask for the password, and do not show it as you type. It is never an
argument, so it does not end up in the terminal's history.

A script can send it through the standard input, one line for each question. Think twice before doing
so: the password then has to be stored somewhere.

## init: create a gallery

```powershell
.\lockshot-cli.exe init "D:\Captures\Work" "Work"
```

Creates the folder, or uses an empty one, asks for the new password twice and adds the gallery to the
list. The first gallery becomes the active one.

`--suite` chooses other algorithms, always the three together, in this order:

| Part | Choices, the default in bold |
| --- | --- |
| Public key | **`mlkem1024`**, `mlkem768`, `xwing`, `x25519`, `x448`, `p256`, `p384`, `p521`, `rsa3072`, `rsa4096` |
| Key derivation | `sha256`, **`sha384`**, `sha512` |
| Cipher | **`aes256gcm`**, `chacha20poly1305`, `serpent`, `twofish`, `camellia` |

```powershell
.\lockshot-cli.exe init "D:\Captures\Work" "Work" --suite xwing,sha512,chacha20poly1305
```

## galleries, activate, forget: the list

```powershell
.\lockshot-cli.exe galleries
```

Lists the galleries Lockshot knows, with `*` at the active one, which receives new captures. One whose
folder is missing shows `(not found)`.

- `activate <folder>` makes a gallery from the list the active one.
- `forget <folder>` takes a gallery off the list. Its files stay where they are.

None of them needs a password.

## add: put a picture in a gallery

```powershell
.\lockshot-cli.exe add "D:\Captures\Work" screenshot.png
```

Stores a PNG as a capture, without the password, and prints its identifier. The original file stays
where it is, not encrypted.

## list: see what is in a gallery

```powershell
.\lockshot-cli.exe list "D:\Captures\Work"
```

Prints a line for each capture, the newest first: its identifier (32 characters), its order, and its
details as JSON, with the date in seconds since 1970. `new` marks one added since the gallery was last
opened, and `TAMPERED` one whose files were changed. Lines that start with `ALERT` deserve the same
attention as the [gallery's warnings](gallery.md#warnings).

Listing counts as opening the gallery: the captures shown as `new` are not new the next time.

## export: take a picture out

```powershell
.\lockshot-cli.exe export "D:\Captures\Work" 679649db909942286159e97329f7d008 out.png
```

> **This is not the same as Export in the gallery.** It writes the stored screen as it was frozen: the
> **whole screen**, not only the region you chose, and **without annotations or redactions**. Anything
> you had hidden is visible in it. To get the finished picture, export from the gallery's window.

The file is not encrypted, and an existing file with that name is replaced.

## fill: test captures

Creates captures of random colored rectangles, to try the gallery out. They mix with your own
captures, so use a gallery made for testing.

```powershell
.\lockshot-cli.exe fill "D:\Captures\Test" 50 --random 6m
```

| Option | Captures are dated |
| --- | --- |
| None | Today |
| `--date 2026-12-01` | On that day |
| `--random` | On random days of the last 30 |
| `--random 90d`, or `6m`, or `2y` | On random days of that period |
| `--from 2026-11-01 --to 2026-11-30` | On random days between the two |

`--screen 2560x1440` sets the size of the pretend screens, and `--screen random` varies it. Without it,
they have the size of your main monitor. `active` in place of the folder means the active gallery. One
command makes up to 1000.
