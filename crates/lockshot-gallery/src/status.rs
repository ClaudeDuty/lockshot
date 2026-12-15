//! The texts of the gallery's main window that depend on data: day titles, times, sizes, the
//! status bar panels and the notices about what unlocking found. Every one is a Fluent
//! message; numbers that the message shows with two digits are padded here.

use lockshot_core::ports::clock::LocalTime;
use lockshot_i18n::{FluentArgs, Localizer};

use crate::{CaptureMeta, UnlockReport};

fn two(value: u8) -> String {
    format!("{value:02}")
}

fn counted(localizer: &Localizer, id: &str, count: usize) -> String {
    let mut args = FluentArgs::new();
    args.set("count", count);
    localizer.message(id, Some(&args))
}

/// A day's heading, or the heading of the captures that cannot be shown.
pub fn day_title(localizer: &Localizer, date: Option<LocalTime>) -> String {
    let Some(date) = date else {
        return localizer.message("gallery-problems-heading", None);
    };
    let mut args = FluentArgs::new();
    args.set("year", date.year);
    args.set("month", date.month);
    args.set("day", date.day);
    localizer.message("gallery-day", Some(&args))
}

/// How many captures a day holds, next to its title.
pub fn day_count(localizer: &Localizer, count: usize) -> String {
    counted(localizer, "gallery-day-count", count)
}

/// How many captures the gallery holds.
pub fn total(localizer: &Localizer, count: usize) -> String {
    counted(localizer, "gallery-subtitle", count)
}

pub fn selected(localizer: &Localizer, count: usize) -> String {
    counted(localizer, "gallery-status-selected", count)
}

/// A time of day, to the second.
pub fn time(localizer: &Localizer, time: LocalTime) -> String {
    let mut args = FluentArgs::new();
    args.set("hour", two(time.hour));
    args.set("minute", two(time.minute));
    args.set("second", two(time.second));
    localizer.message("gallery-time-seconds", Some(&args))
}

/// A capture's size in pixels.
pub fn size(localizer: &Localizer, width: i64, height: i64) -> String {
    let mut args = FluentArgs::new();
    args.set("width", width);
    args.set("height", height);
    localizer.message("gallery-size", Some(&args))
}

/// A thumbnail's title: the capture's number.
pub fn capture_title(localizer: &Localizer, number: usize) -> String {
    let mut args = FluentArgs::new();
    args.set("number", number);
    localizer.message("gallery-capture-title", Some(&args))
}

/// The line under a thumbnail's title: when it was taken, and its size.
pub fn capture_details(localizer: &Localizer, taken: LocalTime, width: i64, height: i64) -> String {
    let mut args = FluentArgs::new();
    args.set("time", time(localizer, taken));
    args.set("size", size(localizer, width, height));
    localizer.message("gallery-capture-details", Some(&args))
}

/// When the current capture was taken, date and time.
pub fn created(localizer: &Localizer, taken: LocalTime) -> String {
    let mut args = FluentArgs::new();
    args.set("year", taken.year);
    args.set("month", two(taken.month));
    args.set("day", two(taken.day));
    args.set("hour", two(taken.hour));
    args.set("minute", two(taken.minute));
    args.set("second", two(taken.second));
    localizer.message("gallery-status-created", Some(&args))
}

/// When the gallery was unlocked and when it will lock itself.
pub fn unlocked(localizer: &Localizer, unlocked: LocalTime, locks: LocalTime) -> String {
    let mut args = FluentArgs::new();
    args.set("unlocked", time(localizer, unlocked));
    args.set("locks", time(localizer, locks));
    localizer.message("gallery-status-unlocked", Some(&args))
}

/// The thumbnails' size, in percent of the default.
pub fn percent(localizer: &Localizer, percent: u16) -> String {
    let mut args = FluentArgs::new();
    args.set("percent", percent);
    localizer.message("gallery-status-percent", Some(&args))
}

/// A date and time, in the Properties dialog.
pub fn date_time(localizer: &Localizer, moment: LocalTime) -> String {
    let mut args = FluentArgs::new();
    args.set("year", moment.year);
    args.set("month", two(moment.month));
    args.set("day", two(moment.day));
    args.set("hour", two(moment.hour));
    args.set("minute", two(moment.minute));
    args.set("second", two(moment.second));
    localizer.message("gallery-property-date-time", Some(&args))
}

fn pixels(localizer: &Localizer, width: i64, height: i64) -> String {
    let mut args = FluentArgs::new();
    args.set("width", width);
    args.set("height", height);
    localizer.message("gallery-property-pixels", Some(&args))
}

/// The Properties dialog's lines for one capture, label and value: when it was taken and
/// re-edited (`edited`), its size, what was kept of the screen, the monitors, the annotations
/// (`None` when they could not be read) and the earlier versions.
pub fn properties(
    localizer: &Localizer,
    meta: &CaptureMeta,
    taken: LocalTime,
    edited: Option<LocalTime>,
    annotations: Option<usize>,
) -> Vec<(String, String)> {
    let text = |id: &str| localizer.message(id, None);
    let [_, _, width, height] = meta.selection;
    let screen = if (i64::from(meta.width), i64::from(meta.height)) == (width, height) {
        text("gallery-property-screen-selection")
    } else {
        pixels(localizer, i64::from(meta.width), i64::from(meta.height))
    };
    let annotations = match annotations {
        Some(count) => counted(localizer, "gallery-property-annotations-value", count),
        None => text("gallery-property-unknown"),
    };
    vec![
        (
            text("gallery-property-created"),
            date_time(localizer, taken),
        ),
        (
            text("gallery-property-changed"),
            edited.map_or_else(
                || text("gallery-property-never"),
                |edited| date_time(localizer, edited),
            ),
        ),
        (
            text("gallery-property-size"),
            pixels(localizer, width, height),
        ),
        (text("gallery-property-screen"), screen),
        (
            text("gallery-property-monitors"),
            counted(
                localizer,
                "gallery-property-monitors-value",
                meta.monitors.len(),
            ),
        ),
        (text("gallery-property-annotations"), annotations),
        (
            text("gallery-property-versions"),
            counted(
                localizer,
                "gallery-property-versions-value",
                meta.versions as usize,
            ),
        ),
    ]
}

/// The versions dialog's title.
pub fn versions_title(localizer: &Localizer, capture: usize) -> String {
    let mut args = FluentArgs::new();
    args.set("number", capture);
    localizer.message("gallery-versions-title", Some(&args))
}

/// One earlier version in the versions dialog: its number, then when that scene was made (taken,
/// for the capture as it was first saved, or saved by a re-edit) and its region's size.
pub fn version_lines(
    localizer: &Localizer,
    number: i64,
    meta: &CaptureMeta,
    moment: LocalTime,
) -> (String, String) {
    let mut args = FluentArgs::new();
    args.set("number", number);
    let title = localizer.message("gallery-version-title", Some(&args));
    let [_, _, width, height] = meta.selection;
    let mut args = FluentArgs::new();
    args.set("time", date_time(localizer, moment));
    args.set("size", size(localizer, width, height));
    let id = if meta.edited_at.is_some() {
        "gallery-version-saved"
    } else {
        "gallery-version-taken"
    };
    (title, localizer.message(id, Some(&args)))
}

/// After a version was brought back.
pub fn version_restored(localizer: &Localizer, number: i64) -> String {
    let mut args = FluentArgs::new();
    args.set("number", number);
    localizer.message("gallery-version-restored", Some(&args))
}

/// The delete dialog's question, for one capture or several.
pub fn delete_title(localizer: &Localizer, count: usize) -> String {
    counted(localizer, "gallery-delete-title-count", count)
}

/// The delete dialog's warning.
pub fn delete_text(localizer: &Localizer, count: usize) -> String {
    counted(localizer, "gallery-delete-text-count", count)
}

pub fn exported(localizer: &Localizer, count: usize) -> String {
    counted(localizer, "gallery-exported-count", count)
}

pub fn deleted(localizer: &Localizer, count: usize) -> String {
    counted(localizer, "gallery-deleted-count", count)
}

/// A viewer's place among the captures: `2 of 23`.
pub fn position(localizer: &Localizer, position: usize, total: usize) -> String {
    let mut args = FluentArgs::new();
    args.set("position", position);
    args.set("total", total);
    localizer.message("gallery-viewer-position", Some(&args))
}

/// How many annotations the capture in a viewer has.
pub fn viewer_annotations(localizer: &Localizer, count: usize) -> String {
    counted(localizer, "gallery-viewer-annotations", count)
}

/// A viewer window's title: the capture and its gallery.
pub fn viewer_title(localizer: &Localizer, number: usize, gallery: &str) -> String {
    let mut args = FluentArgs::new();
    args.set("capture", capture_title(localizer, number));
    args.set("gallery", gallery);
    localizer.message("gallery-viewer-title", Some(&args))
}

/// Captures that arrived while the gallery was open, accepted as unlocking accepts them.
pub fn arrived(localizer: &Localizer, count: usize) -> String {
    counted(localizer, "gallery-notice-arrived", count)
}

/// What unlocking found that the user should know, most serious first; empty when nothing.
pub fn notices(localizer: &Localizer, report: &UnlockReport) -> Vec<String> {
    let mut notices = Vec::new();
    if !report.header_intact {
        notices.push(localizer.message("gallery-notice-header", None));
    }
    let counts = [
        ("gallery-notice-untrusted", report.untrusted_keypairs),
        ("gallery-notice-tampered", report.tampered.len()),
        ("gallery-notice-missing", report.missing),
        ("gallery-notice-new", report.new_captures.len()),
    ];
    for (id, count) in counts {
        if count > 0 {
            notices.push(counted(localizer, id, count));
        }
    }
    notices
}

#[cfg(test)]
mod tests {
    use super::*;
    use lockshot_i18n::Locale;

    fn moment() -> LocalTime {
        LocalTime {
            year: 2026,
            month: 12,
            day: 8,
            hour: 5,
            minute: 4,
            second: 3,
        }
    }

    #[test]
    fn english_texts() {
        let l = Localizer::new(Locale::EnUs).unwrap();
        assert_eq!(day_title(&l, Some(moment())), "December 8, 2026");
        assert_eq!(day_title(&l, None), "Captures that cannot be shown");
        assert_eq!(day_count(&l, 1), "one capture");
        assert_eq!(day_count(&l, 9), "9 captures");
        assert_eq!(total(&l, 23), "23 captures");
        assert_eq!(selected(&l, 0), "None selected");
        assert_eq!(selected(&l, 2), "2 selected");
        assert_eq!(time(&l, moment()), "05:04:03");
        assert_eq!(size(&l, 1920, 1080), "1920 × 1080");
        assert_eq!(created(&l, moment()), "Created 12/08/2026 05:04:03");
        let later = LocalTime {
            minute: 9,
            ..moment()
        };
        assert_eq!(
            unlocked(&l, moment(), later),
            "Unlocked 05:04:03 · locks at 05:09:03"
        );
        assert_eq!(percent(&l, 120), "120%");
        assert_eq!(capture_title(&l, 26), "Capture 26");
        assert_eq!(position(&l, 2, 23), "2 of 23");
        assert_eq!(viewer_annotations(&l, 0), "No annotations");
        assert_eq!(viewer_annotations(&l, 1), "1 annotation");
        assert_eq!(viewer_title(&l, 26, "Pessoal"), "Capture 26 – Pessoal");
        assert_eq!(
            capture_details(&l, moment(), 994, 739),
            "05:04:03 · 994 × 739"
        );
    }

    #[test]
    fn brazilian_texts() {
        let l = Localizer::new(Locale::PtBr).unwrap();
        assert_eq!(day_title(&l, Some(moment())), "8 de dezembro de 2026");
        assert_eq!(day_count(&l, 1), "uma captura");
        assert_eq!(day_count(&l, 9), "9 capturas");
        assert_eq!(selected(&l, 1), "Uma selecionada");
        assert_eq!(selected(&l, 2), "2 selecionadas");
        assert_eq!(created(&l, moment()), "Criada 08/12/2026 05:04:03");
        assert_eq!(capture_title(&l, 3), "Captura 3");
        assert_eq!(position(&l, 2, 23), "2 de 23");
        assert_eq!(viewer_annotations(&l, 1), "1 anotação");
        assert_eq!(viewer_annotations(&l, 0), "Nenhuma anotação");
    }

    fn meta(width: u32, height: u32) -> CaptureMeta {
        CaptureMeta {
            version: 1,
            taken_at: 0,
            origin: [0, 0],
            monitors: vec![[0, 0, 1920, 1080], [1920, 0, 1280, 1024]],
            selection: [10, 10, 994, 739],
            width,
            height,
            annotations_version: 1,
            edited_at: None,
            versions: 0,
        }
    }

    #[test]
    fn properties_of_a_capture() {
        let l = Localizer::new(Locale::EnUs).unwrap();
        let lines = properties(&l, &meta(3200, 1080), moment(), None, Some(3));
        let lines: Vec<(&str, &str)> = lines
            .iter()
            .map(|(label, value)| (label.as_str(), value.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("Created", "12/08/2026 05:04:03"),
                ("Changed", "Never"),
                ("Size", "994 × 739 pixels"),
                ("Screen kept", "3200 × 1080 pixels"),
                ("Monitors", "2 monitors"),
                ("Annotations", "3 annotations"),
                ("Versions", "None"),
            ]
        );
        let mut edited = meta(994, 739);
        edited.versions = 2;
        let lines = properties(&l, &edited, moment(), Some(moment()), Some(1));
        assert_eq!(lines[1].1, "12/08/2026 05:04:03");
        assert_eq!(lines[6].1, "2 earlier versions");
        let lines = properties(&l, &meta(994, 739), moment(), None, None);
        assert_eq!(lines[3].1, "Only the selected region");
        assert_eq!(lines[5].1, "Could not be read");
        let l = Localizer::new(Locale::PtBr).unwrap();
        let lines = properties(&l, &meta(994, 739), moment(), None, Some(0));
        assert_eq!(lines[0].1, "08/12/2026 05:04:03");
        assert_eq!(lines[5].1, "Nenhuma");
    }

    #[test]
    fn versions_texts() {
        let l = Localizer::new(Locale::EnUs).unwrap();
        assert_eq!(versions_title(&l, 4), "Versions of capture 4");
        let original = meta(994, 739);
        assert_eq!(
            version_lines(&l, 1, &original, moment()),
            (
                "Version 1".to_string(),
                "Taken 12/08/2026 05:04:03 · 994 × 739".to_string()
            )
        );
        let mut saved = meta(994, 739);
        saved.edited_at = Some(1);
        assert_eq!(
            version_lines(&l, 2, &saved, moment()).1,
            "Saved 12/08/2026 05:04:03 · 994 × 739"
        );
        assert!(version_restored(&l, 2).contains('2'));
        let l = Localizer::new(Locale::PtBr).unwrap();
        assert_eq!(versions_title(&l, 4), "Versões da captura 4");
        assert_eq!(
            version_lines(&l, 2, &saved, moment()).1,
            "Salva 08/12/2026 05:04:03 · 994 × 739"
        );
    }

    #[test]
    fn delete_and_result_texts() {
        let l = Localizer::new(Locale::EnUs).unwrap();
        assert_eq!(delete_title(&l, 1), "Delete this capture?");
        assert_eq!(delete_title(&l, 3), "Delete these 3 captures?");
        assert!(delete_text(&l, 1).starts_with("It is deleted for good"));
        assert!(delete_text(&l, 3).starts_with("They are deleted for good"));
        assert_eq!(exported(&l, 1), "The capture was exported.");
        assert_eq!(exported(&l, 4), "4 captures were exported.");
        assert_eq!(deleted(&l, 2), "2 captures were deleted.");
        assert!(arrived(&l, 1).starts_with("One capture was added while the gallery was open."));
        let l = Localizer::new(Locale::PtBr).unwrap();
        assert_eq!(delete_title(&l, 1), "Excluir esta captura?");
        assert_eq!(delete_title(&l, 3), "Excluir estas 3 capturas?");
    }

    #[test]
    fn notices_list_what_unlocking_found() {
        let l = Localizer::new(Locale::EnUs).unwrap();
        let mut report = UnlockReport {
            new_captures: Vec::new(),
            tampered: Vec::new(),
            missing: 0,
            header_intact: true,
            untrusted_keypairs: 0,
            orphans_removed: 3,
            backups_removed: 1,
        };
        assert!(notices(&l, &report).is_empty(), "cleanup is not news");
        report.new_captures = vec![[1; 16], [2; 16]];
        report.missing = 1;
        report.header_intact = false;
        let found = notices(&l, &report);
        assert_eq!(found.len(), 3);
        assert!(found[0].starts_with("Warning:"));
        assert_eq!(
            found[1],
            "One capture was removed from the gallery outside Lockshot."
        );
        assert!(found[2].starts_with("2 captures were saved while the gallery was locked."));
    }
}
