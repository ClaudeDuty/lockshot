//! Browsing an unlocked gallery: its captures grouped by day, and the final image
//! of one of them (the selection with its annotations), for viewing, copying and exporting.

use lockshot_core::image::RgbaImage;
use lockshot_core::ports::clock::LocalTime;
use lockshot_core::shape::{Shape, TextLayout};
use lockshot_vault::{CaptureState, Unlocked};

use crate::{CaptureMeta, GalleryError};

/// One capture as the gallery grid shows it.
pub struct Entry {
    pub id: [u8; 16],
    pub state: CaptureState,
    /// `None` when the capture cannot be shown (tampered, unreadable or damaged).
    pub meta: Option<CaptureMeta>,
    /// `None` when the capture cannot be shown.
    pub thumbnail: Option<RgbaImage>,
    /// When it was taken, on the user's wall clock; filled in by [`by_day`].
    pub taken: Option<LocalTime>,
}

impl Entry {
    /// Whether the capture can be opened, copied and exported.
    pub fn viewable(&self) -> bool {
        self.meta.is_some() && self.thumbnail.is_some()
    }
}

/// The captures of one day, newest first.
pub struct Day {
    /// The local date (its time fields are zero); `None` for the captures that cannot be shown.
    pub date: Option<LocalTime>,
    pub entries: Vec<Entry>,
}

/// Every capture, newest first, with its thumbnail decoded.
pub fn list(vault: &Unlocked) -> Result<Vec<Entry>, GalleryError> {
    Ok(vault
        .captures()?
        .into_iter()
        .map(|summary| {
            let readable = matches!(summary.state, CaptureState::Authentic | CaptureState::New);
            let meta = readable
                .then(|| serde_json::from_slice::<CaptureMeta>(&summary.meta).ok())
                .flatten();
            let thumbnail = readable
                .then(|| RgbaImage::decode_png(&summary.thumbnail).ok())
                .flatten();
            Entry {
                id: summary.id,
                state: summary.state,
                meta,
                thumbnail,
                taken: None,
            }
        })
        .collect())
}

/// Groups `entries` (newest first) by the local day they were taken. Captures that
/// cannot be shown come first, in a group of their own, so a problem is never buried.
/// `local` turns seconds since 1970 (UTC) into the user's wall-clock time.
pub fn by_day(entries: Vec<Entry>, local: impl Fn(u64) -> LocalTime) -> Vec<Day> {
    let (shown, hidden): (Vec<Entry>, Vec<Entry>) = entries.into_iter().partition(Entry::viewable);
    let mut days: Vec<Day> = Vec::new();
    if !hidden.is_empty() {
        days.push(Day {
            date: None,
            entries: hidden,
        });
    }
    for mut entry in shown {
        let taken = local(entry.meta.as_ref().map_or(0, |meta| meta.taken_at));
        entry.taken = Some(taken);
        let date = LocalTime {
            year: taken.year,
            month: taken.month,
            day: taken.day,
            ..LocalTime::default()
        };
        match days.last_mut() {
            Some(day) if day.date == Some(date) => day.entries.push(entry),
            _ => days.push(Day {
                date: Some(date),
                entries: vec![entry],
            }),
        }
    }
    days
}

/// Each capture's number, in the order of `days` (as [`by_day`] gives them): the oldest capture
/// that can be shown is 1 and the newest is the count, so a capture keeps its number when new
/// ones arrive. Captures that cannot be shown have none.
pub fn numbers(days: &[Day]) -> Vec<Option<usize>> {
    let shown = days
        .iter()
        .flat_map(|day| &day.entries)
        .filter(|entry| entry.taken.is_some())
        .count();
    let mut next = shown;
    days.iter()
        .flat_map(|day| &day.entries)
        .map(|entry| {
            entry.taken.map(|_| {
                let number = next;
                next -= 1;
                number
            })
        })
        .collect()
}

/// A capture as it was copied, and when it was taken.
pub struct FinalImage {
    pub image: RgbaImage,
    /// Seconds since 1970, UTC.
    pub taken_at: u64,
}

/// How many annotations a capture has, for its properties. Decrypts it.
pub fn annotation_count(vault: &Unlocked, id: &[u8; 16]) -> Result<usize, GalleryError> {
    let plain = vault.open(id)?;
    let values: Vec<serde_json::Value> =
        serde_json::from_slice(&plain.annotations).map_err(|_| GalleryError::Damaged)?;
    Ok(values.len())
}

/// The capture as it was copied: the selected region with its annotations drawn on it.
/// `text` lays out text annotations.
pub fn final_image(
    vault: &Unlocked,
    id: &[u8; 16],
    text: &mut dyn TextLayout,
) -> Result<FinalImage, GalleryError> {
    let plain = vault.open(id)?;
    let frame = RgbaImage::decode_png(&plain.frame)?;
    let meta: CaptureMeta =
        serde_json::from_slice(&plain.meta).map_err(|_| GalleryError::Damaged)?;
    let selection = meta.selection_rect().ok_or(GalleryError::Damaged)?;
    let values: Vec<serde_json::Value> =
        serde_json::from_slice(&plain.annotations).map_err(|_| GalleryError::Damaged)?;
    let shapes: Vec<Box<dyn Shape>> = values.iter().map(lockshot_tools::decode).collect();
    let shapes: Vec<&dyn Shape> = shapes.iter().map(AsRef::as_ref).collect();
    let image = lockshot_tools::flatten(&frame, selection, &shapes, text)
        .ok_or(GalleryError::EmptySelection)?;
    Ok(FinalImage {
        image,
        taken_at: meta.taken_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NewCapture, prepare};

    #[test]
    fn the_oldest_capture_is_number_one() {
        let entry = |shown: bool| Entry {
            id: [0; 16],
            state: CaptureState::Authentic,
            meta: None,
            thumbnail: None,
            taken: shown.then(LocalTime::default),
        };
        let days = [
            Day {
                date: None,
                entries: vec![entry(false)],
            },
            Day {
                date: Some(LocalTime::default()),
                entries: vec![entry(true), entry(true)],
            },
            Day {
                date: Some(LocalTime::default()),
                entries: vec![entry(true)],
            },
        ];
        assert_eq!(numbers(&days), [None, Some(3), Some(2), Some(1)]);
        assert!(numbers(&[]).is_empty());
    }
    use lockshot_core::color::Color;
    use lockshot_core::geometry::{Point, PointF, Rect};
    use lockshot_core::shape::{Style, TextFormat, TextMetrics};
    use lockshot_crypto::Suite;
    use lockshot_crypto::password::Argon2Params;
    use lockshot_vault::Sealer;
    use secrecy::SecretSlice;
    use tiny_skia::PixmapMut;

    struct NoText;

    impl TextLayout for NoText {
        fn measure(&mut self, _: &str, _: &TextFormat) -> TextMetrics {
            TextMetrics::default()
        }
        fn draw(
            &mut self,
            _: &mut PixmapMut<'_>,
            _: &str,
            _: &TextFormat,
            _: Color,
            _: f32,
            _: f32,
        ) {
        }
    }

    const CHEAP: Argon2Params = Argon2Params {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
    };

    fn password() -> SecretSlice<u8> {
        SecretSlice::from(b"browse".to_vec())
    }

    struct Folder(std::path::PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn gallery(name: &str) -> Folder {
        let path =
            std::env::temp_dir().join(format!("lockshot-browse-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        lockshot_vault::create(&path, &password(), Suite::DEFAULT, CHEAP).unwrap();
        Folder(path)
    }

    fn white(width: u32, height: u32) -> RgbaImage {
        RgbaImage::new(width, height, vec![255; (width * height * 4) as usize]).unwrap()
    }

    fn red_rectangle() -> Vec<u8> {
        let tools = lockshot_tools::tools();
        let tool = tools.iter().find(|tool| tool.id() == "rectangle").unwrap();
        let mut shape = tool.start(
            PointF::new(12.0, 12.0),
            Style {
                color: Color::rgb(255, 0, 0),
                size: 2.0,
            },
        );
        shape.extend(PointF::new(28.0, 28.0));
        serde_json::to_vec(&vec![lockshot_tools::encode(shape.as_ref())]).unwrap()
    }

    fn store(root: &std::path::Path, taken_at: u64, annotations: Vec<u8>) -> [u8; 16] {
        let frozen = white(40, 40);
        let plain = prepare(
            &NewCapture {
                frozen: &frozen,
                origin: Point::default(),
                monitors: vec![Rect::new(0, 0, 40, 40)],
                selection: Rect::new(10, 10, 20, 20),
                annotations,
                keep_full_screen: true,
            },
            taken_at,
        )
        .unwrap();
        Sealer::open(root).unwrap().seal(&plain).unwrap()
    }

    /// One "day" per 100 seconds, so the test needs no time zone.
    fn fake_local(seconds: u64) -> LocalTime {
        LocalTime {
            year: 2026,
            month: 12,
            day: (seconds / 100) as u8,
            hour: 1,
            ..LocalTime::default()
        }
    }

    #[test]
    fn captures_are_grouped_by_day_with_problems_first() {
        let folder = gallery("days");
        let first = store(&folder.0, 150, b"[]".to_vec());
        let second = store(&folder.0, 160, b"[]".to_vec());
        let third = store(&folder.0, 250, b"[]".to_vec());
        let broken = store(&folder.0, 260, b"[]".to_vec());
        // Damaged before it was authenticated: it cannot be decrypted.
        rusqlite::Connection::open(folder.0.join("gallery.lockshot"))
            .unwrap()
            .execute(
                "UPDATE captures SET thumbnail = x'00' WHERE id = ?1",
                [broken],
            )
            .unwrap();

        let (vault, _) = lockshot_vault::unlock(&folder.0, &password()).unwrap();
        let days = by_day(list(&vault).unwrap(), fake_local);
        let ids = |day: &Day| day.entries.iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(days.len(), 3);
        assert_eq!(days[0].date, None);
        assert_eq!(ids(&days[0]), [broken]);
        assert_eq!(days[1].date.map(|d| d.day), Some(2));
        assert_eq!(ids(&days[1]), [third]);
        assert_eq!(ids(&days[2]), [second, first]);
        assert_eq!(days[2].date.map(|d| d.hour), Some(0), "a date has no time");
        assert_eq!(
            days[2].entries[0].taken.map(|t| t.hour),
            Some(1),
            "each capture has its time"
        );
        assert!(days[0].entries[0].taken.is_none());
        let thumbnail = days[2].entries[0].thumbnail.as_ref().unwrap();
        assert_eq!((thumbnail.width(), thumbnail.height()), (20, 20));
    }

    #[test]
    fn the_final_image_is_the_selection_with_its_annotations() {
        let folder = gallery("final");
        let id = store(&folder.0, 100, red_rectangle());
        let (vault, _) = lockshot_vault::unlock(&folder.0, &password()).unwrap();
        let FinalImage { image, taken_at } = final_image(&vault, &id, &mut NoText).unwrap();
        assert_eq!(taken_at, 100);
        assert_eq!((image.width(), image.height()), (20, 20));
        // The rectangle's left edge (x = 12) lands at x = 2 of the selection.
        assert_eq!(image.pixel(2, 8), Some([255, 0, 0, 255]));
        assert_eq!(image.pixel(10, 10), Some([255, 255, 255, 255]));
    }

    #[test]
    fn annotations_are_counted() {
        let folder = gallery("count");
        let one = store(&folder.0, 100, red_rectangle());
        let none = store(&folder.0, 200, b"[]".to_vec());
        let (vault, _) = lockshot_vault::unlock(&folder.0, &password()).unwrap();
        assert_eq!(annotation_count(&vault, &one).unwrap(), 1);
        assert_eq!(annotation_count(&vault, &none).unwrap(), 0);
        assert!(annotation_count(&vault, &[9; 16]).is_err());
    }
}
