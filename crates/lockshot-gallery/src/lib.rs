//! Gallery use cases: saving a capture, then listing, opening, re-editing and
//! deleting (phases 5 and 6). Pure: images arrive in memory and leave encrypted.

pub mod about;
pub mod algorithms;
pub mod browse;
pub mod catalog;
pub mod export;
pub mod idle;
pub mod opening;
pub mod password;
pub mod preferences;
pub mod reedit;
pub mod security;
pub mod selection;
pub mod status;
pub mod viewing;

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lockshot_core::geometry::{Point, Rect};
use lockshot_core::image::{PngError, RgbaImage};
use lockshot_crypto::Suite;
use lockshot_crypto::password::{Argon2Params, calibrate};
pub use lockshot_vault::{CaptureState, UnlockReport, Unlocked, valid_name};

/// The gallery program's name in the user's session: it runs once, and `lockshot.exe` finds it
/// by this name to bring it forward or close it.
pub const PROGRAM: &str = "Gallery";
use lockshot_vault::{PlainCapture, Sealer, VaultError};
use secrecy::SecretSlice;
use serde::{Deserialize, Serialize};

/// The longest side of a thumbnail, in pixels.
pub const THUMBNAIL_SIZE: u32 = 256;
/// Version of the metadata JSON.
pub const META_VERSION: u32 = 1;
/// Version of the annotation list JSON.
pub const ANNOTATIONS_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum GalleryError {
    #[error(transparent)]
    Vault(#[from] VaultError),
    #[error(transparent)]
    Png(#[from] PngError),
    #[error("the selection is outside the captured screen")]
    EmptySelection,
    #[error("the capture's data is damaged")]
    Damaged,
    #[error("the image could not be copied: {0}")]
    Copy(String),
}

/// What is known about a capture besides its pixels; stored encrypted, as JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureMeta {
    pub version: u32,
    /// Seconds since 1970, UTC.
    pub taken_at: u64,
    /// Where the stored image's top-left corner was on the desktop.
    pub origin: [i32; 2],
    /// Monitors, in stored-image coordinates: `[x, y, width, height]`.
    pub monitors: Vec<[i64; 4]>,
    /// The selected region, in stored-image coordinates.
    pub selection: [i64; 4],
    pub width: u32,
    pub height: u32,
    pub annotations_version: u32,
    /// When this scene was saved by a re-edit (format 4); absent until the first one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<u64>,
    /// How many earlier scenes re-edits kept (format 4); absent when none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub versions: u32,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

impl CaptureMeta {
    /// The selected region, in stored-image coordinates; `None` when it does not fit.
    pub fn selection_rect(&self) -> Option<Rect> {
        let [x, y, width, height] = self.selection;
        Some(Rect::new(
            i32::try_from(x).ok()?,
            i32::try_from(y).ok()?,
            u32::try_from(width).ok()?,
            u32::try_from(height).ok()?,
        ))
    }
}

/// A capture ready to be saved.
pub struct NewCapture<'a> {
    /// The frozen screen, never modified.
    pub frozen: &'a RgbaImage,
    pub origin: Point,
    pub monitors: Vec<Rect>,
    pub selection: Rect,
    /// The annotations as a JSON array, each object with its `kind` (`lockshot-tools`).
    pub annotations: Vec<u8>,
    /// Keep the whole frozen screen (default, for re-editing) or only the selected region.
    pub keep_full_screen: bool,
}

/// Creates a gallery named `name` in `root`: the password's Argon2id cost is calibrated
/// to about one second on this machine, with 128 MiB of memory and 4 lanes. Takes that
/// second, so run it away from the interface's thread.
pub fn create(
    root: &Path,
    name: &str,
    password: &SecretSlice<u8>,
    password_label: &str,
    suite: Suite,
) -> Result<(), GalleryError> {
    if !lockshot_vault::valid_name(name) {
        return Err(VaultError::InvalidName.into());
    }
    lockshot_vault::create(root, password, suite, password_cost())?;
    lockshot_vault::label_first_password(root, password_label)?;
    lockshot_vault::set_name(root, name)?;
    Ok(())
}

/// The Argon2id cost of a new password: calibrated to about one second on this machine, with
/// 128 MiB of memory and 4 lanes, within the vault's bounds. Takes that second.
pub fn password_cost() -> Argon2Params {
    let mut argon = calibrate(
        Duration::from_secs(1),
        Argon2Params::MEMORY_KIB,
        Argon2Params::PARALLELISM,
    );
    argon.iterations = argon.iterations.min(lockshot_vault::MAX_ITERATIONS);
    argon
}

/// Encrypts and stores a capture in the gallery at `root`, without asking for the password.
/// Returns its id.
pub fn save(root: &Path, capture: &NewCapture<'_>) -> Result<[u8; 16], GalleryError> {
    let plain = prepare(capture, now())?;
    Ok(Sealer::open(root)?.seal(&plain)?)
}

/// Builds what is stored: the image as PNG, a thumbnail of the selection, the metadata.
pub fn prepare(capture: &NewCapture<'_>, taken_at: u64) -> Result<PlainCapture, GalleryError> {
    prepare_showing(capture, None, taken_at)
}

/// Like [`prepare`], with the thumbnail made from `picture` when given: the final image (the
/// selection with its annotations drawn), so the gallery shows the capture as it was copied.
pub fn prepare_showing(
    capture: &NewCapture<'_>,
    picture: Option<&RgbaImage>,
    taken_at: u64,
) -> Result<PlainCapture, GalleryError> {
    let crop = capture
        .frozen
        .crop(capture.selection)
        .ok_or(GalleryError::EmptySelection)?;
    // Without the full screen, the stored image is the selection, which then starts at 0,0.
    let (stored, offset) = if capture.keep_full_screen {
        (capture.frozen.clone(), Point::default())
    } else {
        (
            crop.clone(),
            Point::new(capture.selection.x, capture.selection.y),
        )
    };
    let rect = |r: Rect| {
        [
            (r.x - offset.x) as i64,
            (r.y - offset.y) as i64,
            r.width as i64,
            r.height as i64,
        ]
    };
    let meta = CaptureMeta {
        version: META_VERSION,
        taken_at,
        origin: [capture.origin.x + offset.x, capture.origin.y + offset.y],
        monitors: capture.monitors.iter().map(|m| rect(*m)).collect(),
        selection: rect(capture.selection),
        width: stored.width(),
        height: stored.height(),
        annotations_version: ANNOTATIONS_VERSION,
        edited_at: None,
        versions: 0,
    };
    Ok(PlainCapture {
        frame: stored.encode_png()?.into(),
        thumbnail: thumbnail(picture.unwrap_or(&crop)).encode_png()?.into(),
        annotations: capture.annotations.clone().into(),
        meta: serde_json::to_vec(&meta)
            .expect("plain data serializes")
            .into(),
    })
}

/// Seconds since 1970 (UTC), the time a capture is stamped with.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Shrinks `image` to fit [`THUMBNAIL_SIZE`], averaging the pixels each one covers. Smaller
/// images are kept as they are.
pub fn thumbnail(image: &RgbaImage) -> RgbaImage {
    let (width, height) = (image.width(), image.height());
    let longest = width.max(height);
    if longest <= THUMBNAIL_SIZE {
        return image.clone();
    }
    let scale = longest as f64 / THUMBNAIL_SIZE as f64;
    let (out_width, out_height) = (
        ((width as f64 / scale).round() as u32).max(1),
        ((height as f64 / scale).round() as u32).max(1),
    );
    let mut pixels = Vec::with_capacity((out_width * out_height * 4) as usize);
    for y in 0..out_height {
        let (top, bottom) = span(y, out_height, height);
        for x in 0..out_width {
            let (left, right) = span(x, out_width, width);
            let mut sum = [0u64; 4];
            for sy in top..bottom {
                for sx in left..right {
                    let pixel = image.pixel(sx, sy).expect("inside the image");
                    for (total, channel) in sum.iter_mut().zip(pixel) {
                        *total += channel as u64;
                    }
                }
            }
            let count = ((bottom - top) * (right - left)) as u64;
            pixels.extend(sum.map(|total| ((total + count / 2) / count) as u8));
        }
    }
    RgbaImage::new(out_width, out_height, pixels).expect("sized from the output dimensions")
}

/// The source pixels `[start, end)` that output pixel `index` covers.
fn span(index: u32, output: u32, input: u32) -> (u32, u32) {
    let start = (index as u64 * input as u64 / output as u64) as u32;
    let end = (((index + 1) as u64 * input as u64).div_ceil(output as u64) as u32).max(start + 1);
    (start, end.min(input))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: u32, height: u32) -> RgbaImage {
        let pixels = (0..width * height)
            .flat_map(|i| [(i % 256) as u8, 0, 0, 255])
            .collect();
        RgbaImage::new(width, height, pixels).unwrap()
    }

    fn capture(frozen: &RgbaImage, keep_full_screen: bool) -> NewCapture<'_> {
        NewCapture {
            frozen,
            origin: Point::new(-1920, 0),
            monitors: vec![Rect::new(0, 0, 1920, 1080), Rect::new(1920, 0, 1920, 1080)],
            selection: Rect::new(100, 50, 600, 300),
            annotations: b"[]".to_vec(),
            keep_full_screen,
        }
    }

    #[test]
    fn keeps_the_full_screen_and_describes_it() {
        let frozen = gradient(3840, 1080);
        let plain = prepare(&capture(&frozen, true), 1_765_000_000).unwrap();
        assert_eq!(RgbaImage::decode_png(&plain.frame).unwrap(), frozen);
        let meta: CaptureMeta = serde_json::from_slice(&plain.meta).unwrap();
        assert_eq!(meta.selection, [100, 50, 600, 300]);
        assert_eq!((meta.width, meta.height), (3840, 1080));
        assert_eq!(meta.origin, [-1920, 0]);
        assert_eq!(meta.taken_at, 1_765_000_000);
        let thumb = RgbaImage::decode_png(&plain.thumbnail).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (256, 128));
    }

    #[test]
    fn can_keep_only_the_selection() {
        let frozen = gradient(3840, 1080);
        let plain = prepare(&capture(&frozen, false), 0).unwrap();
        let stored = RgbaImage::decode_png(&plain.frame).unwrap();
        assert_eq!((stored.width(), stored.height()), (600, 300));
        let meta: CaptureMeta = serde_json::from_slice(&plain.meta).unwrap();
        assert_eq!(meta.selection, [0, 0, 600, 300]);
        assert_eq!(meta.origin, [-1820, 50]);
        assert_eq!(meta.monitors[1], [1820, -50, 1920, 1080]);
    }

    #[test]
    fn thumbnails_average_and_keep_small_images() {
        let small = gradient(10, 10);
        assert_eq!(thumbnail(&small), small);
        let checker = RgbaImage::new(
            512,
            2,
            (0..1024)
                .flat_map(|i| {
                    if i % 2 == 0 {
                        [0, 0, 0, 255]
                    } else {
                        [254, 254, 254, 255]
                    }
                })
                .collect(),
        )
        .unwrap();
        let thumb = thumbnail(&checker);
        assert_eq!((thumb.width(), thumb.height()), (256, 1));
        assert_eq!(thumb.pixel(10, 0), Some([127, 127, 127, 255]));
    }

    #[test]
    fn an_empty_selection_is_refused() {
        let frozen = gradient(10, 10);
        let mut new = capture(&frozen, true);
        new.selection = Rect::new(50, 50, 10, 10);
        assert!(matches!(
            prepare(&new, 0),
            Err(GalleryError::EmptySelection)
        ));
    }
}
