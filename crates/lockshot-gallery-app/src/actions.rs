//! The actions on captures: copy, export, delete and properties, from the main window (on the
//! selection) and from viewers (on the capture shown).
//!
//! Copy and Properties take one capture; Export and Delete take one or several. A system
//! dialog runs its own message loop, so the state is never held while one is open. Each action returns
//! the sentence that tells how it went, for the window that asked to show.

use std::path::Path;

use lockshot_core::ports::clipboard::Clipboard;
use lockshot_core::ports::clock::Clock;
use lockshot_core::ports::clock::LocalTime;
use lockshot_core::ports::folder::FolderPicker;
use lockshot_core::ports::save::{ImageSaver, SaveError, SaveOutcome, SaveRequest};
use lockshot_gallery::browse::{self, FinalImage};
use lockshot_gallery::{GalleryError, export, status};
use lockshot_i18n::Localizer;
use lockshot_platform_windows::{
    WindowsClipboard, WindowsClock, WindowsFolderPicker, WindowsSaver,
};
use lockshot_ui::text::TextRenderer;
use lockshot_vault::VaultError;
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::gallery::{refresh, show_status};
use crate::start::{State, with_state};
use crate::ui::{GalleryWindow, PropertyRow};

/// Copies keep the capture out of the clipboard history and the cloud clipboard unless the
/// user turned it off.
pub fn private_clipboard() -> bool {
    crate::app::settings().capture.private_clipboard
}

pub fn connect(window: &GalleryWindow) {
    let weak = window.as_weak();
    window.on_copy(move || {
        if let Some(window) = weak.upgrade() {
            let id = with_state(|state| {
                let main = state.main.as_mut()?;
                main.touch();
                main.current()
                    .filter(|item| item.viewable && main.selected().len() == 1)
                    .map(|item| item.id)
            })
            .flatten();
            if let Some(text) = id.and_then(|id| copy(&id)) {
                notice(&window, text);
            }
        }
    });
    let weak = window.as_weak();
    window.on_export(move || {
        if let Some(window) = weak.upgrade() {
            let captures = with_state(|state| {
                if let Some(main) = &mut state.main {
                    main.touch();
                }
                exportable(state)
            })
            .unwrap_or_default();
            if let Some(text) = export_captures(&captures) {
                notice(&window, text);
            }
        }
    });
    let weak = window.as_weak();
    window.on_delete_requested(move || {
        if let Some(window) = weak.upgrade() {
            ask_delete(&window);
        }
    });
    let weak = window.as_weak();
    window.on_delete_confirmed(move || {
        if let Some(window) = weak.upgrade() {
            window.set_delete_open(false);
            let ids = with_state(|state| {
                state.main.as_ref().map(|main| {
                    main.selected()
                        .iter()
                        .map(|item| item.id)
                        .collect::<Vec<_>>()
                })
            })
            .flatten()
            .unwrap_or_default();
            if let Some(text) = delete(&window, &ids) {
                notice(&window, text);
            }
        }
    });
    let weak = window.as_weak();
    window.on_properties_requested(move || {
        if let Some(window) = weak.upgrade() {
            properties(&window);
        }
    });
}

pub(crate) fn notice(window: &GalleryWindow, text: String) {
    window.set_notice(text.into());
}

/// Logs a failure and gives the sentence that tells the user.
pub(crate) fn failure(localizer: &Localizer, error: &GalleryError) -> String {
    tracing::warn!(%error, "gallery action failed");
    let id = match error {
        GalleryError::Vault(VaultError::Tampered) => "gallery-error-tampered",
        _ => "gallery-error-action",
    };
    localizer.message(id, None)
}

/// The final image of capture `id`: its selection with the annotations drawn.
pub fn render(state: &mut State, id: &[u8; 16]) -> Result<FinalImage, GalleryError> {
    let State { vault, main, .. } = state;
    let vault = vault.as_ref().ok_or(GalleryError::Damaged)?;
    let main = main.as_mut().ok_or(GalleryError::Damaged)?;
    let text = main.text.get_or_insert_with(TextRenderer::new);
    browse::final_image(vault, id, text)
}

/// The selected captures that can be exported, with when they were taken; empty when any of
/// the selection cannot be.
fn exportable(state: &State) -> Vec<Exported> {
    let Some(main) = &state.main else {
        return Vec::new();
    };
    let selected = main.selected();
    if !selected.iter().all(|item| item.viewable) {
        return Vec::new();
    }
    selected
        .iter()
        .filter_map(|item| {
            Some(Exported {
                id: item.id,
                taken: item.taken?,
                number: item.number.and_then(|number| u64::try_from(number).ok()),
            })
        })
        .collect()
}

/// A capture to export, with what its file name is made of.
pub struct Exported {
    pub id: [u8; 16],
    pub taken: LocalTime,
    /// "Capture N".
    pub number: Option<u64>,
}

impl Exported {
    /// The file name the user's pattern gives it.
    fn file_name(&self) -> String {
        let pattern = crate::app::settings().capture.file_name;
        export::file_name(&pattern, self.taken, self.number)
    }
}

/// Copies capture `id` with its annotations.
pub fn copy(id: &[u8; 16]) -> Option<String> {
    with_state(|state| {
        let copied = render(state, id).and_then(|image| {
            WindowsClipboard
                .set_image(&image.image, private_clipboard())
                .map_err(|error| GalleryError::Copy(error.to_string()))
        });
        match copied {
            Ok(()) => state.localizer.message("gallery-copied", None),
            Err(error) => failure(&state.localizer, &error),
        }
    })
}

/// Exports captures: one through the save dialog, several into a folder. `None` when the user
/// cancelled.
pub fn export_captures(captures: &[Exported]) -> Option<String> {
    match captures {
        [] => None,
        [one] => export_one(one),
        _ => export_several(captures),
    }
}

/// One capture: the save dialog, as the overlay's Save.
fn export_one(capture: &Exported) -> Option<String> {
    let id = &capture.id;
    let prepared = with_state(|state| {
        let request = SaveRequest {
            file_name: capture.file_name(),
            file_type: state.localizer.message("save-file-type", None),
        };
        render(state, id)
            .map(|image| (request, image))
            .map_err(|error| failure(&state.localizer, &error))
    })?;
    let (request, image) = match prepared {
        Ok(prepared) => prepared,
        Err(text) => return Some(text),
    };
    let mut encode = || {
        image
            .image
            .encode_png()
            .map_err(|error| SaveError::Encode(error.to_string()))
    };
    // The dialog runs its own message loop: the state is not held meanwhile.
    let outcome = WindowsSaver.save(&request, &mut encode);
    with_state(|state| match outcome {
        Ok(SaveOutcome::Saved) => Some(status::exported(&state.localizer, 1)),
        Ok(SaveOutcome::Cancelled) => None,
        Err(error) => {
            tracing::warn!(%error, "export failed");
            Some(state.localizer.message("gallery-error-action", None))
        }
    })
    .flatten()
}

/// Several captures: a folder, then one file each, named after when it was taken.
fn export_several(captures: &[Exported]) -> Option<String> {
    let title = with_state(|state| state.localizer.message("gallery-export-folder-title", None))?;
    let folder = match WindowsFolderPicker.pick_folder(&title) {
        Ok(Some(folder)) => folder,
        Ok(None) => return None,
        Err(error) => {
            tracing::warn!(%error, "the folder dialog failed");
            return with_state(|state| state.localizer.message("gallery-error-action", None));
        }
    };
    with_state(|state| {
        let names = captures.iter().map(Exported::file_name).collect();
        let names = export::unique_names(names, |name| folder.join(name).exists());
        let mut written = 0;
        let mut first_error = None;
        for (capture, name) in captures.iter().zip(names) {
            match write_png(state, &capture.id, &folder.join(name)) {
                Ok(()) => written += 1,
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        match first_error {
            None => status::exported(&state.localizer, written),
            Some(error) => failure(&state.localizer, &error),
        }
    })
}

/// The user's explicit export: the only plaintext written to disk.
fn write_png(state: &mut State, id: &[u8; 16], file: &Path) -> Result<(), GalleryError> {
    let image = render(state, id)?;
    let png = image.image.encode_png()?;
    std::fs::write(file, png).map_err(|error| GalleryError::Copy(error.to_string()))
}

fn ask_delete(window: &GalleryWindow) {
    with_state(|state| {
        let Some(main) = &mut state.main else {
            return;
        };
        main.touch();
        let count = main.selected().len();
        if count == 0 {
            return;
        }
        window.set_delete_title(status::delete_title(&state.localizer, count).into());
        window.set_delete_text(status::delete_text(&state.localizer, count).into());
        window.set_delete_open(true);
    });
}

/// Deletes captures for good, lists the gallery again and moves the viewers on.
pub fn delete(gallery: &GalleryWindow, ids: &[[u8; 16]]) -> Option<String> {
    if ids.is_empty() {
        return None;
    }
    let mut keys_changed = false;
    let text = with_state(|state| {
        let vault = state.vault.as_ref()?;
        let mut deleted = 0;
        let mut first_error = None;
        for id in ids {
            match vault.delete(id) {
                Ok(()) => deleted += 1,
                Err(error) if crate::lock::changed_elsewhere(&error) => {
                    keys_changed = true;
                    break;
                }
                Err(error) => {
                    first_error.get_or_insert(GalleryError::from(error));
                }
            }
        }
        refresh(gallery, state);
        Some(match first_error {
            None => status::deleted(&state.localizer, deleted),
            Some(error) => failure(&state.localizer, &error),
        })
    })
    .flatten();
    if keys_changed {
        crate::lock::lock_changed_elsewhere();
        return None;
    }
    crate::viewer::sync_all();
    text
}

fn properties(window: &GalleryWindow) {
    with_state(|state| {
        let Some(main) = &state.main else {
            return;
        };
        let Some(item) = main.current().filter(|item| item.viewable) else {
            return;
        };
        let (Some(meta), Some(taken), Some(number)) = (&item.meta, item.taken, item.number) else {
            return;
        };
        let annotations = state
            .vault
            .as_ref()
            .and_then(|vault| browse::annotation_count(vault, &item.id).ok());
        let edited = meta.edited_at.map(|seconds| WindowsClock.local(seconds));
        let rows: Vec<PropertyRow> =
            status::properties(&state.localizer, meta, taken, edited, annotations)
                .into_iter()
                .map(|(label, value)| PropertyRow {
                    label: label.into(),
                    value: value.into(),
                })
                .collect();
        window.set_properties_title(status::capture_title(&state.localizer, number).into());
        window.set_properties_rows(ModelRc::new(VecModel::from(rows)));
        window.set_properties_open(true);
        if let Some(main) = &mut state.main {
            main.touch();
        }
        show_status(window, state);
    });
}
