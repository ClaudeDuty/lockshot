//! Developer console tool for the encrypted gallery, before the gallery has a user
//! interface. Its messages are for developers and stay in English, outside the translation
//! layer.
//!
//! ```text
//! lockshot-cli init      <folder> <name> [--suite <kem>,<kdf>,<aead>]
//! lockshot-cli galleries
//! lockshot-cli activate  <folder>
//! lockshot-cli forget    <folder>
//! lockshot-cli add       <folder> <image.png>
//! lockshot-cli list      <folder>
//! lockshot-cli export    <folder> <capture id> <out.png>
//! lockshot-cli fill      <folder|active> <count> [--date <day> | --random [<span>] | --from <day> --to <day>] [--screen <WxH|random>]
//! ```
//!
//! Passwords are read from standard input, one line each, into memory that is wiped after use.

use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::process::ExitCode;

use lockshot_core::geometry::{Point, Rect};
use lockshot_core::image::RgbaImage;
use lockshot_crypto::{AeadId, KdfId, KemId, Suite, Zeroizing};
use lockshot_gallery::catalog::Catalog;
use secrecy::SecretSlice;

mod fill;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["init", folder, name, rest @ ..] => init(Path::new(folder), name, rest),
        ["galleries"] => galleries(),
        ["activate", folder] => activate(Path::new(folder)),
        ["forget", folder] => forget(Path::new(folder)),
        ["add", folder, image] => add(Path::new(folder), Path::new(image)),
        ["list", folder] => list(Path::new(folder)),
        ["export", folder, id, out] => export(Path::new(folder), id, Path::new(out)),
        ["fill", folder, count, rest @ ..] => fill(folder, count, rest),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage:
  lockshot-cli init      <folder> <name> [--suite <kem>,<kdf>,<aead>]
  lockshot-cli galleries
  lockshot-cli activate  <folder>
  lockshot-cli forget    <folder>
  lockshot-cli add       <folder> <image.png>
  lockshot-cli list      <folder>
  lockshot-cli export    <folder> <capture id> <out.png>
  lockshot-cli fill      <folder|active> <count> [--date <day> | --random [<span>] | --from <day> --to <day>]
                         [--screen <WxH|random>]
<folder> is a gallery's own folder, anywhere: init creates it, or takes an empty one, and adds
it to the galleries listed in lockshot.toml next to this program. New captures go to the
active gallery; the first one created becomes active.
kem:  mlkem1024 (default), mlkem768, xwing, x25519, x448, p256, p384, p521, rsa3072, rsa4096
kdf:  sha256, sha384 (default), sha512
aead: aes256gcm (default), chacha20poly1305, serpent, twofish, camellia
fill makes <count> test captures (random rectangles) without the password: taken today by
default, on <day> (YYYY-MM-DD), on random days of the last <span> (30d by default; 6m, 2y...),
or on random days from one <day> to another. \"active\" is the active gallery. The frozen
screens have the primary display's resolution, or --screen's: a size such as 2560x1440, or
random for a common resolution each.";

fn init(folder: &Path, name: &str, options: &[&str]) -> Result<(), String> {
    if !lockshot_vault::valid_name(name) {
        return Err("a gallery name needs 1 to 100 characters".to_owned());
    }
    let suite = match options {
        [] => Suite::DEFAULT,
        ["--suite", names] => parse_suite(names)?,
        _ => return Err(USAGE.to_owned()),
    };
    if !suite.kem.post_quantum() {
        eprintln!(
            "warning: {:?} does not protect against quantum computers",
            suite.kem
        );
    }
    let password = read_password("new password: ")?;
    let again = read_password("repeat it: ")?;
    if secrecy::ExposeSecret::expose_secret(&password)
        != secrecy::ExposeSecret::expose_secret(&again)
    {
        return Err("the passwords differ".to_owned());
    }
    eprintln!("calibrating the password key to about one second...");
    lockshot_gallery::create(folder, name, &password, "Main", suite).map_err(|e| e.to_string())?;
    update_catalog(|catalog| catalog.add(folder))?;
    eprintln!("gallery created. A lost password means a lost gallery.");
    Ok(())
}

fn fill(folder: &str, count: &str, options: &[&str]) -> Result<(), String> {
    let count: usize = count.parse().map_err(|_| USAGE.to_owned())?;
    // `--screen` may come anywhere after the count; the rest says when.
    let mut screen = fill::Screen::current();
    let mut rest = Vec::new();
    let mut options = options.iter();
    while let Some(&option) = options.next() {
        if option == "--screen" {
            let size = options.next().ok_or(USAGE)?;
            screen =
                fill::Screen::parse(size).ok_or_else(|| format!("not a screen size: {size}"))?;
        } else {
            rest.push(option);
        }
    }
    let options = rest.as_slice();
    let day = |text: &str| fill::Date::parse(text).ok_or_else(|| format!("not a day: {text}"));
    let when = match options {
        [] => fill::When::Today,
        ["--date", date] => fill::When::Day(day(date)?),
        ["--random"] => fill::When::Last { days: 30 },
        ["--random", span] => fill::When::Last {
            days: fill::parse_span(span).ok_or_else(|| format!("not a span: {span}"))?,
        },
        ["--from", from, "--to", to] => {
            let (from, to) = (day(from)?, day(to)?);
            if from > to {
                return Err("--from comes after --to".to_owned());
            }
            fill::When::Between(from, to)
        }
        _ => return Err(USAGE.to_owned()),
    };
    let folder = if folder == "active" {
        let catalog = Catalog::load(&catalog_file()?).map_err(|e| e.to_string())?;
        catalog
            .active()
            .map(Path::to_path_buf)
            .ok_or("no active gallery; see lockshot-cli galleries")?
    } else {
        Path::new(folder).to_path_buf()
    };
    let made = fill::fill(&folder, count, when, screen)?;
    eprintln!("{made} test capture(s) stored; the gallery shows them as new at its next unlock");
    Ok(())
}

fn galleries() -> Result<(), String> {
    let catalog = Catalog::load(&catalog_file()?).map_err(|e| e.to_string())?;
    for entry in catalog.entries() {
        let marker = if entry.active { "*" } else { " " };
        let missing = if entry.available { "" } else { "  (not found)" };
        println!("{marker} {}  {}{missing}", entry.name, entry.path.display());
    }
    Ok(())
}

fn activate(folder: &Path) -> Result<(), String> {
    let mut known = false;
    update_catalog(|catalog| known = catalog.set_active(folder))?;
    if known {
        Ok(())
    } else {
        Err("not a known gallery; see lockshot-cli galleries".to_owned())
    }
}

fn forget(folder: &Path) -> Result<(), String> {
    update_catalog(|catalog| catalog.remove(folder))?;
    eprintln!("forgotten; its files are still there");
    Ok(())
}

/// `lockshot.toml` next to this program, as `lockshot.exe` reads it.
fn catalog_file() -> Result<std::path::PathBuf, String> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = executable.parent().ok_or("no program folder")?;
    Ok(folder.join(lockshot_gallery::catalog::FILE))
}

fn update_catalog(change: impl FnOnce(&mut Catalog)) -> Result<(), String> {
    let file = catalog_file()?;
    let mut catalog = Catalog::load(&file).map_err(|e| e.to_string())?;
    change(&mut catalog);
    catalog.save(&file).map_err(|e| e.to_string())
}

fn add(folder: &Path, image: &Path) -> Result<(), String> {
    let bytes = std::fs::read(image).map_err(|e| e.to_string())?;
    let frozen = RgbaImage::decode_png(&bytes).map_err(|e| e.to_string())?;
    let whole = Rect::new(0, 0, frozen.width(), frozen.height());
    let capture = lockshot_gallery::NewCapture {
        frozen: &frozen,
        origin: Point::default(),
        monitors: vec![whole],
        selection: whole,
        annotations: b"[]".to_vec(),
        keep_full_screen: true,
    };
    let id = lockshot_gallery::save(folder, &capture).map_err(|e| e.to_string())?;
    println!("{}", hex(&id));
    Ok(())
}

fn list(folder: &Path) -> Result<(), String> {
    let password = read_password("password: ")?;
    let (vault, report) = lockshot_vault::unlock(folder, &password).map_err(|e| e.to_string())?;
    if !report.header_intact {
        eprintln!("ALERT: the algorithm or public key changed on disk");
    }
    for capture in vault.captures().map_err(|e| e.to_string())? {
        let flag = if report.tampered.contains(&capture.id) {
            " TAMPERED"
        } else if report.new_captures.contains(&capture.id) {
            " new"
        } else {
            ""
        };
        println!(
            "{} #{}{} {}",
            hex(&capture.id),
            capture.seq,
            flag,
            String::from_utf8_lossy(&capture.meta)
        );
    }
    if report.missing > 0 {
        eprintln!(
            "ALERT: {} authenticated capture(s) were removed on disk",
            report.missing
        );
    }
    if report.orphans_removed > 0 {
        eprintln!("removed {} orphan blob(s)", report.orphans_removed);
    }
    Ok(())
}

/// Writes the stored image in the clear: an explicit export, like Save.
fn export(folder: &Path, id: &str, out: &Path) -> Result<(), String> {
    let id: [u8; 16] = unhex(id)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or("a capture id is 32 hex digits")?;
    let password = read_password("password: ")?;
    let (vault, _) = lockshot_vault::unlock(folder, &password).map_err(|e| e.to_string())?;
    let capture = vault.open(&id).map_err(|e| e.to_string())?;
    std::fs::write(out, &*capture.frame).map_err(|e| e.to_string())?;
    Ok(())
}

fn parse_suite(names: &str) -> Result<Suite, String> {
    let parts: Vec<&str> = names.split(',').collect();
    let [kem, kdf, aead] = parts[..] else {
        return Err(USAGE.to_owned());
    };
    let kem = match kem {
        "mlkem1024" => KemId::MlKem1024,
        "mlkem768" => KemId::MlKem768,
        "xwing" => KemId::XWing,
        "x25519" => KemId::X25519,
        "x448" => KemId::X448,
        "p256" => KemId::P256,
        "p384" => KemId::P384,
        "p521" => KemId::P521,
        "rsa3072" => KemId::Rsa3072,
        "rsa4096" => KemId::Rsa4096,
        _ => return Err(USAGE.to_owned()),
    };
    let kdf = match kdf {
        "sha256" => KdfId::HkdfSha256,
        "sha384" => KdfId::HkdfSha384,
        "sha512" => KdfId::HkdfSha512,
        _ => return Err(USAGE.to_owned()),
    };
    let aead = match aead {
        "aes256gcm" => AeadId::Aes256Gcm,
        "chacha20poly1305" => AeadId::ChaCha20Poly1305,
        "serpent" => AeadId::Serpent256Gcm,
        "twofish" => AeadId::Twofish256Gcm,
        "camellia" => AeadId::Camellia256Gcm,
        _ => return Err(USAGE.to_owned()),
    };
    Ok(Suite { kem, kdf, aead })
}

/// One line from standard input, without its line ending, in wiped memory.
fn read_password(prompt: &str) -> Result<SecretSlice<u8>, String> {
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    // Room for the whole line up front, and never more read, so the buffer is never
    // reallocated (a reallocation would leave an unwiped copy behind).
    const MAX_LINE: usize = 1024;
    let mut line = Zeroizing::new(Vec::with_capacity(MAX_LINE));
    // The password is not shown while typed, where the console allows it.
    #[cfg(windows)]
    let hidden = lockshot_platform_windows::HiddenInput::start();
    std::io::stdin()
        .lock()
        .take(MAX_LINE as u64)
        .read_until(b'\n', &mut line)
        .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if hidden.is_some() {
        drop(hidden);
        // Enter was not echoed either.
        eprintln!();
    }
    while line.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
        line.pop();
    }
    if line.is_empty() {
        return Err("an empty password is not allowed".to_owned());
    }
    Ok(SecretSlice::from(line.to_vec()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_suites() {
        assert_eq!(
            parse_suite("x25519,sha256,serpent").unwrap(),
            Suite {
                kem: KemId::X25519,
                kdf: KdfId::HkdfSha256,
                aead: AeadId::Serpent256Gcm
            }
        );
        assert!(parse_suite("x25519,sha256").is_err());
        assert!(parse_suite("des,sha256,aes256gcm").is_err());
    }

    #[test]
    fn hex_round_trips() {
        assert_eq!(unhex(&hex(&[0, 1, 0xfe])), Some(vec![0, 1, 0xfe]));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }
}
