//! Re-editing a saved capture: its whole scene comes back (the frozen screen, the
//! selection, the annotations), and the edited scene is saved over the capture, whose old scene
//! becomes a version, or as a new capture of the same screen. The frozen screen never changes.

use lockshot_core::geometry::{Point, Rect};
use lockshot_core::image::RgbaImage;
use lockshot_vault::{PlainScene, Unlocked};

use crate::{CaptureMeta, GalleryError, NewCapture, prepare_showing, thumbnail};

/// A capture opened for re-editing.
pub struct Scene {
    /// The stored screen: the whole frozen screen, or only the selection when that was all
    /// that was kept.
    pub frozen: RgbaImage,
    pub meta: CaptureMeta,
    /// The selected region, in `frozen`'s coordinates.
    pub selection: Rect,
    /// The annotations, as the JSON array `lockshot-tools` reads.
    pub annotations: Vec<u8>,
}

/// A scene a re-edit replaced.
pub struct Version {
    /// From 1, the oldest.
    pub number: i64,
    pub meta: CaptureMeta,
    /// PNG.
    pub thumbnail: Vec<u8>,
    pub annotations: Vec<u8>,
}

/// Opens a capture's scene. Refuses a tampered capture, and one whose versions do not add up.
pub fn open(vault: &Unlocked, id: &[u8; 16]) -> Result<Scene, GalleryError> {
    let plain = vault.open(id)?;
    let meta = parse_meta(&plain.meta)?;
    check_count(&meta, vault.versions(id)?.len())?;
    let frozen = RgbaImage::decode_png(&plain.frame)?;
    let selection = meta.selection_rect().ok_or(GalleryError::Damaged)?;
    if frozen.crop(selection).is_none() {
        return Err(GalleryError::Damaged);
    }
    Ok(Scene {
        frozen,
        selection,
        annotations: plain.annotations.to_vec(),
        meta,
    })
}

/// The scenes earlier re-edits replaced, oldest first.
pub fn versions(vault: &Unlocked, id: &[u8; 16]) -> Result<Vec<Version>, GalleryError> {
    let current = parse_meta(&vault.scene(id)?.meta)?;
    let versions = vault.versions(id)?;
    check_count(&current, versions.len())?;
    versions
        .into_iter()
        .map(|version| {
            Ok(Version {
                number: version.number,
                meta: parse_meta(&version.scene.meta)?,
                thumbnail: version.scene.thumbnail.to_vec(),
                annotations: version.scene.annotations.to_vec(),
            })
        })
        .collect()
}

/// Saves an edited scene over the capture `id`: the old scene becomes its newest version.
/// `frozen` is the capture's stored screen, as [`open`] gave it; the thumbnail shows `picture`
/// (the selection with its annotations drawn) or, without it, the bare selection. Returns the
/// new meta.
pub fn save_over(
    vault: &Unlocked,
    id: &[u8; 16],
    frozen: &RgbaImage,
    selection: Rect,
    annotations: &[u8],
    picture: Option<&RgbaImage>,
    now: u64,
) -> Result<CaptureMeta, GalleryError> {
    let crop = frozen.crop(selection).ok_or(GalleryError::EmptySelection)?;
    let mut meta = parse_meta(&vault.scene(id)?.meta)?;
    meta.selection = [
        selection.x as i64,
        selection.y as i64,
        selection.width as i64,
        selection.height as i64,
    ];
    write_over(
        vault,
        id,
        meta,
        thumbnail(picture.unwrap_or(&crop)).encode_png()?,
        annotations,
        now,
    )
}

/// Brings version `number` back: saved over the capture like any re-edit, so the scene it
/// replaces becomes a version too and nothing is lost. Returns the new meta.
pub fn restore(
    vault: &Unlocked,
    id: &[u8; 16],
    number: i64,
    now: u64,
) -> Result<CaptureMeta, GalleryError> {
    let version = versions(vault, id)?
        .into_iter()
        .find(|version| version.number == number)
        .ok_or(GalleryError::Damaged)?;
    write_over(
        vault,
        id,
        version.meta,
        version.thumbnail,
        &version.annotations,
        now,
    )
}

/// Saves an edited scene as a new, independent capture of the same screen: its own content
/// key and its own encrypted copy of the screen. `frozen` and `meta` are the re-edited
/// capture's; the thumbnail shows `picture`, as in [`save_over`]. Taken now, as far as the
/// gallery's days go.
pub fn save_as_new(
    vault: &Unlocked,
    frozen: &RgbaImage,
    meta: &CaptureMeta,
    selection: Rect,
    annotations: &[u8],
    picture: Option<&RgbaImage>,
    now: u64,
) -> Result<[u8; 16], GalleryError> {
    let monitors = meta
        .monitors
        .iter()
        .map(|&[x, y, width, height]| {
            Some(Rect::new(
                i32::try_from(x).ok()?,
                i32::try_from(y).ok()?,
                u32::try_from(width).ok()?,
                u32::try_from(height).ok()?,
            ))
        })
        .collect::<Option<Vec<Rect>>>()
        .ok_or(GalleryError::Damaged)?;
    let plain = prepare_showing(
        &NewCapture {
            frozen,
            origin: Point::new(meta.origin[0], meta.origin[1]),
            monitors,
            selection,
            annotations: annotations.to_vec(),
            // What was stored is kept whole: it is the screen this capture can be cut from.
            keep_full_screen: true,
        },
        picture,
        now,
    )?;
    Ok(vault.seal(&plain)?)
}

/// Where the editor's window goes on the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    /// At `origin`; `backdrops` are the monitors the window touches but does not cover, to be
    /// painted black around it.
    At { origin: Point, backdrops: Vec<Rect> },
    /// The stored screen is larger than `monitor`, where the editor would go: the user chooses
    /// how to open it ([`centered_on`] or [`crop_around`]).
    Larger { monitor: Rect },
}

/// Where the editor goes: where the screen was taken (`stored`, in desktop pixels) when the
/// monitors of that time (`then`, in desktop pixels) are all still there as they were;
/// otherwise centered on the monitor that holds `near` (the gallery's window), or on the first
/// monitor, with black around it. A screen larger than that monitor is left to the user.
pub fn placement(stored: Rect, then: &[Rect], monitors: &[Rect], near: Point) -> Placement {
    let touched: Vec<&Rect> = then
        .iter()
        .filter(|monitor| monitor.intersection(&stored).is_some())
        .collect();
    let as_taken = if touched.is_empty() {
        // Older captures without monitors: wherever the current ones show all of it.
        let covered: u64 = monitors
            .iter()
            .filter_map(|monitor| monitor.intersection(&stored))
            .map(area)
            .sum();
        covered >= area(stored)
    } else {
        touched.iter().all(|monitor| monitors.contains(monitor))
    };
    let size = (stored.width, stored.height);
    if as_taken {
        let origin = Point::new(stored.x, stored.y);
        return at(origin, size, monitors);
    }
    let Some(monitor) = monitors
        .iter()
        .find(|monitor| monitor.contains(near))
        .or(monitors.first())
        .copied()
    else {
        return at(Point::new(stored.x, stored.y), size, monitors);
    };
    if stored.width > monitor.width || stored.height > monitor.height {
        return Placement::Larger { monitor };
    }
    let origin = Point::new(
        monitor.x + offset(monitor.width, stored.width),
        monitor.y + offset(monitor.height, stored.height),
    );
    at(origin, size, monitors)
}

/// For a screen larger than `monitor`: the window at real size, placed so the selection is in
/// the middle of the monitor as far as the screen's edges allow. A side that fits is centered.
pub fn centered_on(
    selection: Rect,
    size: (u32, u32),
    monitor: Rect,
    monitors: &[Rect],
) -> Placement {
    let axis = |start: i32, length: u32, image: u32, from: i32, extent: u32| -> i32 {
        if image <= length {
            return start + offset(length, image);
        }
        let wanted = start + (length / 2) as i32 - (from + (extent / 2) as i32);
        let lowest = start + length as i32 - image as i32;
        wanted.clamp(lowest, start)
    };
    let origin = Point::new(
        axis(
            monitor.x,
            monitor.width,
            size.0,
            selection.x,
            selection.width,
        ),
        axis(
            monitor.y,
            monitor.height,
            size.1,
            selection.y,
            selection.height,
        ),
    );
    at(origin, size, monitors)
}

/// For a screen larger than a monitor of `monitor_size`: the part of the screen, as large as
/// the monitor allows, with the selection in its middle as far as the screen's edges allow.
pub fn crop_around(selection: Rect, size: (u32, u32), monitor_size: (u32, u32)) -> Rect {
    let axis = |from: i32, extent: u32, image: u32, length: u32| -> (i32, u32) {
        let length = length.min(image);
        let wanted = from + (extent / 2) as i32 - (length / 2) as i32;
        (wanted.clamp(0, (image - length) as i32), length)
    };
    let (x, width) = axis(selection.x, selection.width, size.0, monitor_size.0);
    let (y, height) = axis(selection.y, selection.height, size.1, monitor_size.1);
    Rect::new(x, y, width, height)
}

/// The scene cut down to `crop` (in the stored screen's coordinates), to edit as a new capture:
/// the selection and the annotations move with it, and the meta says where the cut part was.
/// `None` when the annotations do not read as a list. The stored capture is not touched.
pub fn crop_scene(scene: &Scene, crop: Rect) -> Option<Scene> {
    let frozen = scene.frozen.crop(crop)?;
    let shift = |rect: Rect| {
        rect.intersection(&crop).map(|inside| {
            Rect::new(
                inside.x - crop.x,
                inside.y - crop.y,
                inside.width,
                inside.height,
            )
        })
    };
    let selection = shift(scene.selection).unwrap_or(Rect::new(0, 0, crop.width, crop.height));
    let mut shapes = lockshot_tools::decode_all(&scene.annotations)?;
    let encoded: Vec<serde_json::Value> = shapes
        .iter_mut()
        .map(|shape| {
            shape.translate(-crop.x as f32, -crop.y as f32);
            lockshot_tools::encode(shape.as_ref())
        })
        .collect();
    let annotations = serde_json::to_vec(&encoded).ok()?;
    let mut meta = scene.meta.clone();
    meta.origin = [meta.origin[0] + crop.x, meta.origin[1] + crop.y];
    meta.monitors = meta
        .monitors
        .iter()
        .filter_map(|&[x, y, width, height]| {
            let monitor = Rect::new(
                i32::try_from(x).ok()?,
                i32::try_from(y).ok()?,
                u32::try_from(width).ok()?,
                u32::try_from(height).ok()?,
            );
            let inside = shift(monitor)?;
            Some([
                i64::from(inside.x),
                i64::from(inside.y),
                i64::from(inside.width),
                i64::from(inside.height),
            ])
        })
        .collect();
    meta.selection = [
        i64::from(selection.x),
        i64::from(selection.y),
        i64::from(selection.width),
        i64::from(selection.height),
    ];
    meta.width = selection.width;
    meta.height = selection.height;
    Some(Scene {
        frozen,
        meta,
        selection,
        annotations,
    })
}

fn area(rect: Rect) -> u64 {
    rect.width as u64 * rect.height as u64
}

/// How far into `outer` a centered `inner` starts.
fn offset(outer: u32, inner: u32) -> i32 {
    ((i64::from(outer) - i64::from(inner)) / 2) as i32
}

/// The window at `origin`, with black on the monitors it touches but does not cover.
fn at(origin: Point, size: (u32, u32), monitors: &[Rect]) -> Placement {
    let window = Rect::new(origin.x, origin.y, size.0, size.1);
    let backdrops = monitors
        .iter()
        .filter(|monitor| {
            monitor
                .intersection(&window)
                .is_some_and(|covered| covered != **monitor)
        })
        .copied()
        .collect();
    Placement::At { origin, backdrops }
}

/// Writes `meta` (stamped and counted), `thumbnail` and `annotations` over the capture.
fn write_over(
    vault: &Unlocked,
    id: &[u8; 16],
    mut meta: CaptureMeta,
    thumbnail: Vec<u8>,
    annotations: &[u8],
    now: u64,
) -> Result<CaptureMeta, GalleryError> {
    let count = vault.versions(id)?.len();
    check_count(&parse_meta(&vault.scene(id)?.meta)?, count)?;
    meta.edited_at = Some(now);
    meta.versions = u32::try_from(count + 1).map_err(|_| GalleryError::Damaged)?;
    vault.save_over(
        id,
        &PlainScene {
            thumbnail: thumbnail.into(),
            annotations: annotations.to_vec().into(),
            meta: serde_json::to_vec(&meta)
                .expect("plain data serializes")
                .into(),
        },
    )?;
    Ok(meta)
}

fn parse_meta(bytes: &[u8]) -> Result<CaptureMeta, GalleryError> {
    serde_json::from_slice(bytes).map_err(|_| GalleryError::Damaged)
}

/// The vault checks each version's tag and number; the capture's meta, which its own tag
/// covers, says how many there are, so one removed from the end is caught here.
fn check_count(meta: &CaptureMeta, versions: usize) -> Result<(), GalleryError> {
    if meta.versions as usize == versions {
        Ok(())
    } else {
        Err(GalleryError::Vault(lockshot_vault::VaultError::Tampered))
    }
}

#[cfg(test)]
mod tests {
    use lockshot_crypto::Suite;
    use lockshot_crypto::password::Argon2Params;
    use lockshot_vault::{CaptureState, Sealer, VaultError, unlock};
    use secrecy::SecretSlice;

    use super::*;

    const CHEAP: Argon2Params = Argon2Params {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
    };

    fn password() -> SecretSlice<u8> {
        SecretSlice::from(b"reedit".to_vec())
    }

    struct Folder(std::path::PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn gallery(name: &str) -> Folder {
        let path =
            std::env::temp_dir().join(format!("lockshot-reedit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        lockshot_vault::create(&path, &password(), Suite::DEFAULT, CHEAP).unwrap();
        Folder(path)
    }

    fn screen() -> RgbaImage {
        let pixels = (0..40u32 * 30)
            .flat_map(|i| [(i % 251) as u8, (i % 7) as u8 * 30, 90, 255])
            .collect();
        RgbaImage::new(40, 30, pixels).unwrap()
    }

    /// Stands for a selection with its annotations drawn.
    fn drawn() -> RgbaImage {
        RgbaImage::new(8, 6, [200, 30, 30, 255].repeat(8 * 6)).unwrap()
    }

    fn store(root: &std::path::Path, keep_full_screen: bool) -> [u8; 16] {
        let frozen = screen();
        let plain = crate::prepare(
            &NewCapture {
                frozen: &frozen,
                origin: Point::new(-40, 0),
                monitors: vec![Rect::new(0, 0, 40, 30)],
                selection: Rect::new(10, 5, 20, 10),
                annotations: b"[]".to_vec(),
                keep_full_screen,
            },
            100,
        )
        .unwrap();
        Sealer::open(root).unwrap().seal(&plain).unwrap()
    }

    fn unlocked(folder: &Folder) -> Unlocked {
        let (vault, _) = unlock(&folder.0, &password()).unwrap();
        vault
    }

    #[test]
    fn the_scene_comes_back_and_saves_over_keeping_versions() {
        let folder = gallery("over");
        let id = store(&folder.0, true);
        let vault = unlocked(&folder);
        let scene = open(&vault, &id).unwrap();
        assert_eq!(scene.frozen, screen());
        assert_eq!(scene.selection, Rect::new(10, 5, 20, 10));
        assert_eq!(scene.annotations, b"[]");
        assert_eq!((scene.meta.edited_at, scene.meta.versions), (None, 0));

        let meta = save_over(
            &vault,
            &id,
            &scene.frozen,
            Rect::new(0, 0, 8, 6),
            b"[1]",
            Some(&drawn()),
            200,
        )
        .unwrap();
        assert_eq!((meta.edited_at, meta.versions), (Some(200), 1));
        let thumbnail = RgbaImage::decode_png(&vault.scene(&id).unwrap().thumbnail).unwrap();
        assert_eq!(thumbnail, drawn(), "the thumbnail shows the annotations");
        save_over(
            &vault,
            &id,
            &scene.frozen,
            Rect::new(2, 2, 4, 4),
            b"[2]",
            None,
            300,
        )
        .unwrap();
        drop(vault);

        let vault = unlocked(&folder);
        let scene = open(&vault, &id).unwrap();
        assert_eq!(scene.frozen, screen(), "the screen never changes");
        assert_eq!(scene.selection, Rect::new(2, 2, 4, 4));
        assert_eq!(scene.annotations, b"[2]");
        assert_eq!((scene.meta.taken_at, scene.meta.origin), (100, [-40, 0]));
        assert_eq!((scene.meta.edited_at, scene.meta.versions), (Some(300), 2));
        let thumbnail = RgbaImage::decode_png(&vault.scene(&id).unwrap().thumbnail).unwrap();
        assert_eq!(thumbnail, screen().crop(Rect::new(2, 2, 4, 4)).unwrap());

        let versions = versions(&vault, &id).unwrap();
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].number, 1);
        assert_eq!(versions[0].meta.selection, [10, 5, 20, 10]);
        assert_eq!(versions[0].meta.edited_at, None);
        assert_eq!(versions[0].annotations, b"[]");
        assert_eq!(versions[1].meta.selection, [0, 0, 8, 6]);
        assert_eq!(versions[1].meta.edited_at, Some(200));
        assert_eq!(versions[1].annotations, b"[1]");
    }

    #[test]
    fn restoring_a_version_keeps_the_scene_it_replaces() {
        let folder = gallery("restore");
        let id = store(&folder.0, true);
        let vault = unlocked(&folder);
        let frozen = open(&vault, &id).unwrap().frozen;
        save_over(
            &vault,
            &id,
            &frozen,
            Rect::new(0, 0, 8, 6),
            b"[1]",
            None,
            200,
        )
        .unwrap();
        let meta = restore(&vault, &id, 1, 300).unwrap();
        assert_eq!(meta.selection, [10, 5, 20, 10]);
        assert_eq!((meta.edited_at, meta.versions), (Some(300), 2));
        let scene = open(&vault, &id).unwrap();
        assert_eq!(scene.annotations, b"[]");
        let versions = versions(&vault, &id).unwrap();
        assert_eq!(versions[1].annotations, b"[1]");
        assert!(matches!(
            restore(&vault, &id, 7, 400),
            Err(GalleryError::Damaged)
        ));
    }

    #[test]
    fn saving_as_new_makes_an_independent_capture() {
        let folder = gallery("new");
        let id = store(&folder.0, false);
        let vault = unlocked(&folder);
        let scene = open(&vault, &id).unwrap();
        // Only the selection was kept: it is the whole stored screen.
        assert_eq!(scene.selection, Rect::new(0, 0, 20, 10));
        let new = save_as_new(
            &vault,
            &scene.frozen,
            &scene.meta,
            Rect::new(5, 0, 10, 10),
            b"[3]",
            Some(&drawn()),
            500,
        )
        .unwrap();
        vault.delete(&id).unwrap();
        drop(vault);

        let vault = unlocked(&folder);
        let list = vault.captures().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].id, list[0].state), (new, CaptureState::Authentic));
        let copy = open(&vault, &new).unwrap();
        assert_eq!(copy.frozen, scene.frozen);
        assert_eq!(copy.selection, Rect::new(5, 0, 10, 10));
        assert_eq!(copy.annotations, b"[3]");
        let thumbnail = RgbaImage::decode_png(&vault.scene(&new).unwrap().thumbnail).unwrap();
        assert_eq!(thumbnail, drawn());
        assert_eq!(copy.meta.origin, scene.meta.origin);
        assert_eq!(copy.meta.monitors, scene.meta.monitors);
        assert_eq!((copy.meta.taken_at, copy.meta.versions), (500, 0));
    }

    #[test]
    fn a_version_removed_from_the_end_is_caught() {
        let folder = gallery("removed");
        let id = store(&folder.0, true);
        let vault = unlocked(&folder);
        let frozen = open(&vault, &id).unwrap().frozen;
        save_over(
            &vault,
            &id,
            &frozen,
            Rect::new(0, 0, 8, 6),
            b"[1]",
            None,
            200,
        )
        .unwrap();
        rusqlite::Connection::open(folder.0.join(lockshot_store::INDEX_FILE))
            .unwrap()
            .execute("DELETE FROM capture_versions", [])
            .unwrap();
        let tampered = |result: Result<(), GalleryError>| {
            matches!(result, Err(GalleryError::Vault(VaultError::Tampered)))
        };
        assert!(tampered(open(&vault, &id).map(drop)));
        assert!(tampered(versions(&vault, &id).map(drop)));
        assert!(tampered(
            save_over(
                &vault,
                &id,
                &frozen,
                Rect::new(0, 0, 8, 6),
                b"[]",
                None,
                300
            )
            .map(drop)
        ));
    }

    fn at(x: i32, y: i32, backdrops: &[Rect]) -> Placement {
        Placement::At {
            origin: Point::new(x, y),
            backdrops: backdrops.to_vec(),
        }
    }

    #[test]
    fn the_editor_goes_where_the_screen_was_while_the_monitors_are_the_same() {
        let left = Rect::new(-1920, 0, 1920, 1080);
        let main = Rect::new(0, 0, 2560, 1440);
        let near = Point::new(100, 100);
        // Both monitors as they were; the shorter one's lower corner is on neither.
        let both = Rect::new(-1920, 0, 4480, 1440);
        let then = [left, main];
        assert_eq!(placement(both, &then, &then, near), at(-1920, 0, &[]));
        // A selection kept alone, where it was, with black around it on its monitor.
        let part = Rect::new(-500, 200, 300, 300);
        assert_eq!(placement(part, &then, &then, near), at(-500, 200, &[left]));
        // The left monitor is gone, and the screen is wider than the gallery's monitor.
        assert_eq!(
            placement(both, &then, &[main], near),
            Placement::Larger { monitor: main }
        );
        // The left monitor now stands lower: the selection goes to the middle of the monitor the
        // gallery is on.
        let lower = Rect::new(-1920, 500, 1920, 1080);
        assert_eq!(
            placement(part, &then, &[main, lower], Point::new(-10, 600)),
            at(-1920 + 810, 500 + 390, &[lower])
        );
        // Older captures without monitors: where they were while the monitors show them.
        let far = Rect::new(5000, 0, 100, 100);
        assert_eq!(placement(far, &[], &[], near), at(5000, 0, &[]));
        let nowhere = Point::new(9000, 9000);
        assert_eq!(
            placement(far, &[], &[main, left], nowhere),
            at(1230, 670, &[main])
        );
    }

    #[test]
    fn a_smaller_screen_is_centered_with_black_around_it() {
        // Taken on a 1366 x 768 monitor at the corner, opened on a 1920 x 1080 one.
        let small = Rect::new(0, 0, 1366, 768);
        let monitor = Rect::new(0, 0, 1920, 1080);
        assert_eq!(
            placement(small, &[small], &[monitor], Point::new(10, 10)),
            at(277, 156, &[monitor])
        );
    }

    #[test]
    fn a_larger_screen_opens_around_its_selection() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        let size = (3840, 2160);
        // In the middle of the monitor.
        let middle = Rect::new(2000, 1000, 200, 100);
        assert_eq!(
            centered_on(middle, size, monitor, &[monitor]),
            at(960 - 2100, 540 - 1050, &[])
        );
        // At the screen's corner: the screen's edge stays on the monitor's edge.
        let corner = Rect::new(10, 10, 100, 100);
        assert_eq!(
            centered_on(corner, size, monitor, &[monitor]),
            at(0, 0, &[])
        );
        let far = Rect::new(3800, 2100, 30, 30);
        assert_eq!(
            centered_on(far, size, monitor, &[monitor]),
            at(-1920, -1080, &[])
        );
        // Only wider: centered up and down, black above and below.
        assert_eq!(
            centered_on(corner, (2560, 1000), monitor, &[monitor]),
            at(0, 40, &[monitor])
        );
        assert_eq!(
            crop_around(middle, size, (1920, 1080)),
            Rect::new(2100 - 960, 1050 - 540, 1920, 1080)
        );
        assert_eq!(
            crop_around(corner, size, (1920, 1080)),
            Rect::new(0, 0, 1920, 1080)
        );
        assert_eq!(
            crop_around(far, size, (1920, 1080)),
            Rect::new(1920, 1080, 1920, 1080)
        );
        assert_eq!(
            crop_around(corner, (2560, 1000), (1920, 1080)),
            Rect::new(0, 0, 1920, 1000)
        );
    }

    #[test]
    fn a_cropped_scene_keeps_its_annotations_on_the_same_pixels() {
        use lockshot_core::color::Color;
        use lockshot_core::geometry::PointF;
        use lockshot_core::shape::Style;
        let folder = gallery("crop");
        let id = store(&folder.0, true);
        let vault = unlocked(&folder);
        let mut scene = open(&vault, &id).unwrap();
        let tool = lockshot_tools::tools()
            .into_iter()
            .find(|tool| tool.id() == "rectangle")
            .unwrap();
        let style = Style {
            color: Color::rgb(255, 0, 0),
            size: 2.0,
        };
        let mut shape = tool.start(PointF { x: 12.0, y: 6.0 }, style);
        shape.extend(PointF { x: 20.0, y: 12.0 });
        let before = shape.bounds().unwrap();
        scene.annotations = serde_json::to_vec(&[lockshot_tools::encode(shape.as_ref())]).unwrap();

        let crop = Rect::new(8, 4, 24, 16);
        let cropped = crop_scene(&scene, crop).unwrap();
        assert_eq!((cropped.frozen.width(), cropped.frozen.height()), (24, 16));
        assert_eq!(cropped.selection, Rect::new(2, 1, 20, 10));
        assert_eq!(cropped.meta.origin, [-40 + 8, 4]);
        assert_eq!(cropped.meta.monitors, vec![[0, 0, 24, 16]]);
        let shapes = lockshot_tools::decode_all(&cropped.annotations).unwrap();
        let after = shapes[0].bounds().unwrap();
        assert_eq!(after.left(), before.left() - 8.0);
        assert_eq!(after.top(), before.top() - 4.0);
        // The same pixel of the screen under the same corner.
        assert_eq!(
            cropped.frozen.crop(Rect::new(0, 0, 1, 1)).unwrap().pixels(),
            scene.frozen.crop(Rect::new(8, 4, 1, 1)).unwrap().pixels()
        );
    }

    #[test]
    fn a_selection_outside_the_screen_is_refused() {
        let folder = gallery("outside");
        let id = store(&folder.0, true);
        let vault = unlocked(&folder);
        let scene = open(&vault, &id).unwrap();
        assert!(matches!(
            save_over(
                &vault,
                &id,
                &scene.frozen,
                Rect::new(100, 100, 5, 5),
                b"[]",
                None,
                1
            ),
            Err(GalleryError::EmptySelection)
        ));
        assert!(versions(&vault, &id).unwrap().is_empty());
    }
}
