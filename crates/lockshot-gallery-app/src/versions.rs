//! The versions dialog: the scenes earlier re-edits of a capture replaced, each with its
//! thumbnail, and bringing one back. Restoring is itself a re-edit saved over the capture, so
//! the scene it replaces becomes a version too and nothing is lost.

use lockshot_core::image::RgbaImage;
use lockshot_core::ports::clock::Clock;
use lockshot_gallery::{reedit, status};
use lockshot_platform_windows::WindowsClock;
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::actions::{failure, notice};
use crate::gallery::{image, refresh};
use crate::start::with_state;
use crate::ui::{GalleryWindow, VersionRow};

pub fn connect(window: &GalleryWindow) {
    let weak = window.as_weak();
    window.on_versions_requested(move || {
        if let Some(window) = weak.upgrade() {
            show(&window);
        }
    });
    let weak = window.as_weak();
    window.on_restore_version(move |number| {
        if let Some(window) = weak.upgrade() {
            restore(&window, i64::from(number));
        }
    });
}

/// The one selected capture, if it can be shown, and its number.
fn selected() -> Option<([u8; 16], usize)> {
    with_state(|state| {
        let main = state.main.as_mut()?;
        main.touch();
        let item = main
            .current()
            .filter(|item| item.viewable && main.selected().len() == 1)?;
        Some((item.id, item.number?))
    })
    .flatten()
}

fn show(window: &GalleryWindow) {
    let Some((id, number)) = selected() else {
        return;
    };
    let listed = with_state(|state| {
        let vault = state.vault.as_ref()?;
        let localizer = &state.localizer;
        Some(match reedit::versions(vault, &id) {
            Ok(versions) => {
                let rows: Vec<VersionRow> = versions
                    .iter()
                    .rev()
                    .map(|version| {
                        let moment = WindowsClock
                            .local(version.meta.edited_at.unwrap_or(version.meta.taken_at));
                        let (title, details) =
                            status::version_lines(localizer, version.number, &version.meta, moment);
                        VersionRow {
                            number: i32::try_from(version.number).unwrap_or(i32::MAX),
                            thumbnail: RgbaImage::decode_png(&version.thumbnail)
                                .map(|picture| image(&picture))
                                .unwrap_or_default(),
                            title: title.into(),
                            details: details.into(),
                        }
                    })
                    .collect();
                Ok((status::versions_title(localizer, number), rows))
            }
            Err(error) => Err(failure(localizer, &error)),
        })
    })
    .flatten();
    match listed {
        Some(Ok((title, rows))) => {
            window.set_versions_title(title.into());
            window.set_versions_rows(ModelRc::new(VecModel::from(rows)));
            window.set_versions_open(true);
        }
        Some(Err(text)) => notice(window, text),
        None => {}
    }
}

fn restore(window: &GalleryWindow, number: i64) {
    let Some((id, _)) = selected() else {
        return;
    };
    let restored = with_state(|state| {
        let vault = state.vault.as_ref()?;
        let text = match reedit::restore(vault, &id, number, lockshot_gallery::now()) {
            Ok(_) => status::version_restored(&state.localizer, number),
            Err(error) => failure(&state.localizer, &error),
        };
        refresh(window, state);
        Some(text)
    })
    .flatten();
    window.set_versions_open(false);
    crate::viewer::sync_all();
    if let Some(text) = restored {
        notice(window, text);
    }
}
