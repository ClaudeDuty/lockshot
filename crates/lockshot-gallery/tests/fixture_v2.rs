//! The format 2 fixture, `tests/fixtures/v2-basic`. It is written once and never
//! overwritten; every later format must still open it.
//!
//! Contents (password `lockshot-fixture-v2`, default suite, cheap Argon2id for tests):
//! - capture A: a 64 x 48 gradient, selection (8, 8, 32, 24), one red arrow, authenticated;
//! - capture B: only its 16 x 16 blue selection kept, saved after the last unlock, so it is
//!   reported as new.

use std::path::{Path, PathBuf};

use lockshot_core::color::Color;
use lockshot_core::geometry::{Point, PointF, Rect};
use lockshot_core::image::RgbaImage;
use lockshot_core::shape::Style;
use lockshot_crypto::Suite;
use lockshot_crypto::password::Argon2Params;
use lockshot_gallery::{CaptureMeta, NewCapture, prepare};
use lockshot_vault::{Sealer, unlock};
use secrecy::SecretSlice;

const PASSWORD: &str = "lockshot-fixture-v2";
const CHEAP: Argon2Params = Argon2Params {
    memory_kib: 1024,
    iterations: 1,
    parallelism: 1,
};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/v2-basic")
}

fn password() -> SecretSlice<u8> {
    SecretSlice::from(PASSWORD.as_bytes().to_vec())
}

fn gradient() -> RgbaImage {
    let pixels = (0..48u32)
        .flat_map(|y| (0..64u32).flat_map(move |x| [(x * 4) as u8, (y * 5) as u8, 128, 255]))
        .collect();
    RgbaImage::new(64, 48, pixels).unwrap()
}

fn blue() -> RgbaImage {
    RgbaImage::new(32, 32, [30, 136, 229, 255].repeat(32 * 32)).unwrap()
}

fn arrow_json() -> Vec<u8> {
    let tools = lockshot_tools::tools();
    let tool = tools.iter().find(|tool| tool.id() == "arrow").unwrap();
    let mut arrow = tool.start(
        PointF::new(10.0, 10.0),
        Style {
            color: Color::rgb(229, 57, 53),
            size: 3.0,
        },
    );
    arrow.extend(PointF::new(30.0, 20.0));
    serde_json::to_vec(&vec![lockshot_tools::encode(arrow.as_ref())]).unwrap()
}

/// Writes the fixture. Run once, by hand, for a new format version only (format 2: images are oxipng-optimized PNGs):
/// `cargo test -p lockshot-gallery --test fixture_v2 -- --ignored`.
#[test]
#[ignore = "writes tests/fixtures/v2-basic, which is never overwritten"]
fn write_fixture() {
    let root = fixture();
    assert!(
        !root.exists(),
        "the v2 fixture exists and must never be overwritten"
    );
    lockshot_vault::create(&root, &password(), Suite::DEFAULT, CHEAP).unwrap();
    let frozen = gradient();
    let a = prepare(
        &NewCapture {
            frozen: &frozen,
            origin: Point::new(0, 0),
            monitors: vec![Rect::new(0, 0, 64, 48)],
            selection: Rect::new(8, 8, 32, 24),
            annotations: arrow_json(),
            keep_full_screen: true,
        },
        1_765_000_000,
    )
    .unwrap();
    Sealer::open(&root).unwrap().seal(&a).unwrap();
    unlock(&root, &password()).unwrap();
    let frozen = blue();
    let b = prepare(
        &NewCapture {
            frozen: &frozen,
            origin: Point::new(100, 200),
            monitors: vec![Rect::new(0, 0, 32, 32)],
            selection: Rect::new(4, 4, 16, 16),
            annotations: b"[]".to_vec(),
            keep_full_screen: false,
        },
        1_765_000_100,
    )
    .unwrap();
    Sealer::open(&root).unwrap().seal(&b).unwrap();
}

/// Copies a folder tree, so the test never touches the committed fixture.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

#[test]
fn opens_the_v2_fixture() {
    let copy = std::env::temp_dir().join(format!("lockshot-fixture-v2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&copy);
    copy_tree(&fixture(), &copy);

    // A wrong password still migrates the index, after backing it up, and leaves the backup.
    let wrong = SecretSlice::from(b"wrong".to_vec());
    assert!(unlock(&copy, &wrong).is_err());
    let backup = copy.join("gallery.lockshot.v2.backup");
    assert!(
        backup.is_file(),
        "format 2 is backed up before it is migrated"
    );

    let (vault, report) = unlock(&copy, &password()).unwrap();
    assert!(report.header_intact);
    assert!(report.tampered.is_empty());
    assert_eq!(report.missing, 0);
    assert_eq!(
        report.backups_removed, 1,
        "the backup goes once the migrated gallery unlocks cleanly"
    );
    assert!(!backup.exists());
    assert_eq!(
        report.new_captures.len(),
        1,
        "capture B was saved while locked"
    );
    let list = vault.captures().unwrap();
    assert_eq!(list.len(), 2);
    let (b, a) = (&list[0], &list[1]);
    assert_eq!(report.new_captures, [b.id]);

    let opened = vault.open(&a.id).unwrap();
    assert_eq!(RgbaImage::decode_png(&opened.frame).unwrap(), gradient());
    let meta: CaptureMeta = serde_json::from_slice(&opened.meta).unwrap();
    assert_eq!(
        (meta.taken_at, meta.selection),
        (1_765_000_000, [8, 8, 32, 24])
    );
    let annotations: Vec<serde_json::Value> = serde_json::from_slice(&opened.annotations).unwrap();
    assert_eq!(annotations.len(), 1);
    assert_eq!(lockshot_tools::decode(&annotations[0]).kind(), "arrow");
    let thumbnail = RgbaImage::decode_png(&opened.thumbnail).unwrap();
    assert_eq!((thumbnail.width(), thumbnail.height()), (32, 24));

    let opened = vault.open(&b.id).unwrap();
    let frame = RgbaImage::decode_png(&opened.frame).unwrap();
    assert_eq!(frame, blue().crop(Rect::new(4, 4, 16, 16)).unwrap());
    let meta: CaptureMeta = serde_json::from_slice(&opened.meta).unwrap();
    assert_eq!((meta.origin, meta.selection), ([104, 204], [0, 0, 16, 16]));

    drop(vault);
    let _ = std::fs::remove_dir_all(&copy);
}
