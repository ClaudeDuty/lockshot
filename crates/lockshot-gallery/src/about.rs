//! What the gallery's Settings show about it: its folder, when it was created, how many
//! captures and passwords it has, the room it takes on disk and its algorithms.

use std::path::{Path, PathBuf};

use lockshot_core::ports::clock::LocalTime;
use lockshot_crypto::Suite;
use lockshot_i18n::{FluentArgs, Localizer};
use lockshot_vault::Unlocked;

/// Facts about an open gallery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct About {
    pub folder: PathBuf,
    /// When its index was created, in seconds since 1970 (UTC), where the system keeps it.
    pub created: Option<u64>,
    pub captures: u64,
    pub passwords: usize,
    /// Every file in its folder, in bytes.
    pub bytes: u64,
    pub suite: Option<Suite>,
}

pub fn about(root: &Path, vault: &Unlocked) -> About {
    let created = std::fs::metadata(root.join(lockshot_store::INDEX_FILE))
        .and_then(|metadata| metadata.created())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_secs());
    About {
        folder: root.to_path_buf(),
        created,
        captures: lockshot_vault::capture_count(root).unwrap_or(0),
        passwords: vault.passwords().map(|list| list.len()).unwrap_or(0),
        bytes: folder_bytes(root),
        suite: lockshot_vault::current_suite(root).ok(),
    }
}

fn folder_bytes(folder: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(metadata) if metadata.is_dir() => folder_bytes(&entry.path()),
            Ok(metadata) => metadata.len(),
            Err(_) => 0,
        })
        .sum()
}

/// A moment written out: "December 13, 2026 at 23:44:53", "13 de dezembro de 2026, às
/// 23:44:53".
pub fn moment_text(localizer: &Localizer, moment: LocalTime) -> String {
    let mut args = FluentArgs::new();
    args.set("year", moment.year);
    args.set("month", moment.month);
    args.set("day", moment.day);
    args.set(
        "time",
        format!(
            "{:02}:{:02}:{:02}",
            moment.hour, moment.minute, moment.second
        ),
    );
    localizer.message("settings-moment", Some(&args))
}

/// A size as people read it: `540 KB`, `12.5 MB`, `1.2 GB`, with the locale's decimal mark.
pub fn size_text(localizer: &Localizer, bytes: u64) -> String {
    const KB: u64 = 1024;
    let (unit, value) = match bytes {
        b if b < KB * KB => ("kb", b as f64 / KB as f64),
        b if b < KB * KB * KB => ("mb", b as f64 / (KB * KB) as f64),
        b => ("gb", b as f64 / (KB * KB * KB) as f64),
    };
    let tenths = (value * 10.0).round() as u64;
    let mut args = FluentArgs::new();
    args.set("unit", unit);
    args.set("whole", (tenths / 10).to_string());
    args.set("fraction", (tenths % 10).to_string());
    localizer.message("settings-size-value", Some(&args))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lockshot_i18n::Locale;

    #[test]
    fn sizes_read_in_the_nearest_unit() {
        let english = Localizer::new(Locale::EnUs).unwrap();
        let portuguese = Localizer::new(Locale::PtBr).unwrap();
        assert_eq!(size_text(&english, 0), "0 KB");
        assert_eq!(size_text(&english, 540 * 1024), "540 KB");
        assert_eq!(
            size_text(&english, 12 * 1024 * 1024 + 512 * 1024),
            "12.5 MB"
        );
        assert_eq!(
            size_text(&portuguese, 12 * 1024 * 1024 + 512 * 1024),
            "12,5 MB"
        );
        assert_eq!(size_text(&english, 3 * 1024 * 1024 * 1024 / 2), "1.5 GB");
    }

    #[test]
    fn moments_are_written_out() {
        let moment = LocalTime {
            year: 2026,
            month: 12,
            day: 13,
            hour: 23,
            minute: 4,
            second: 5,
        };
        let english = Localizer::new(Locale::EnUs).unwrap();
        let portuguese = Localizer::new(Locale::PtBr).unwrap();
        assert_eq!(
            moment_text(&english, moment),
            "December 13, 2026 at 23:04:05"
        );
        assert_eq!(
            moment_text(&portuguese, moment),
            "13 de dezembro de 2026, às 23:04:05"
        );
    }

    #[test]
    fn a_folder_counts_every_file_inside() {
        let root = std::env::temp_dir().join(format!("lockshot-about-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("blobs/ab")).unwrap();
        std::fs::write(root.join("index"), [0u8; 100]).unwrap();
        std::fs::write(root.join("blobs/ab/x.blob"), [0u8; 50]).unwrap();
        assert_eq!(folder_bytes(&root), 150);
        let _ = std::fs::remove_dir_all(&root);
    }
}
