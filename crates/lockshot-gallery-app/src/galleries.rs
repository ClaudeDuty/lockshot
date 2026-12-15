//! Several galleries: the Galleries menu of the main window and of the unlock screen
//! switches to another gallery, creates a new one, adds one that exists or forgets one.
//!
//! Leaving the open gallery locks it in place: its keys are wiped, its viewers close and its
//! thumbnails are dropped, as closing the program would do, but the program stays.

use std::path::{Path, PathBuf};

use lockshot_core::ports::dialog::Dialogs;
use lockshot_core::ports::folder::FolderPicker;
use lockshot_gallery::catalog::{Catalog, GalleryEntry, Start};
use lockshot_i18n::FluentArgs;
use lockshot_platform_windows::{WindowsDialogs, WindowsFolderPicker};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::app::settings_file;
use crate::start::with_state;
use crate::ui::{Galleries, GalleryRow, GalleryWindow, Texts};

pub fn connect(window: &GalleryWindow) {
    let galleries = window.global::<Galleries>();
    let weak = window.as_weak();
    galleries.on_refresh(move || {
        if let Some(window) = weak.upgrade() {
            show_rows(&window);
        }
    });
    // The menu closes after each of these; the work runs once it has, since it may replace the
    // screen the menu belongs to.
    let weak = window.as_weak();
    galleries.on_chosen(move |index| {
        later(&weak, move |window| switch(window, index));
    });
    let weak = window.as_weak();
    galleries.on_create(move || later(&weak, create));
    let weak = window.as_weak();
    galleries.on_add(move || later(&weak, add));
    let weak = window.as_weak();
    galleries.on_remove(move || later(&weak, remove));
}

fn later(weak: &slint::Weak<GalleryWindow>, work: impl FnOnce(&GalleryWindow) + 'static) {
    let weak = weak.clone();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        if let Some(window) = weak.upgrade() {
            work(&window);
        }
    });
}

fn catalog() -> Catalog {
    Catalog::load(&settings_file()).unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read the gallery list");
        Catalog::default()
    })
}

fn save(catalog: &Catalog) {
    if let Err(error) = catalog.save(&settings_file()) {
        tracing::warn!(%error, "could not save the gallery list");
    }
}

/// The gallery being shown, open or waiting for its password.
fn current() -> Option<PathBuf> {
    with_state(|state| state.root.clone()).flatten()
}

fn show_rows(window: &GalleryWindow) {
    let current = current();
    let rows: Vec<GalleryRow> = catalog()
        .entries()
        .into_iter()
        .map(|entry| GalleryRow {
            current: Some(&entry.path) == current.as_ref(),
            name: entry.name.into(),
        })
        .collect();
    window
        .global::<Galleries>()
        .set_rows(ModelRc::new(VecModel::from(rows)));
}

/// The editor of a re-edit covers the screens; nothing changes galleries under it.
fn busy(window: &GalleryWindow) -> bool {
    window.get_busy() || crate::editor::is_open() || crate::settings::is_busy()
}

/// Locks the open gallery without ending the program: the keys are wiped (dropping the vault
/// zeroes them), the viewers close and the decrypted thumbnails leave the window.
pub fn lock_in_place(window: &GalleryWindow) {
    with_state(|state| {
        state.vault = None;
        state.main = None;
        state.password.clear();
        state.again.clear();
    });
    crate::viewer::close_all();
    crate::settings::close();
    window.set_days(ModelRc::default());
    window.set_versions_rows(ModelRc::default());
    window.set_delete_open(false);
    window.set_properties_open(false);
    window.set_versions_open(false);
    window.set_notice(SharedString::new());
    window.set_password_length(0);
    window.set_again_length(0);
    if let Some(title) = with_state(|state| state.localizer.message("gallery-window-title", None)) {
        window.global::<Texts>().set_window_title(title.into());
    }
}

/// Shows `entry`'s unlock screen, as the active gallery, after locking the open one.
fn open_entry(window: &GalleryWindow, entry: GalleryEntry) {
    lock_in_place(window);
    let mut catalog = catalog();
    catalog.set_active(&entry.path);
    save(&catalog);
    crate::start::show(window, Start::Unlock(entry));
}

fn switch(window: &GalleryWindow, index: i32) {
    if busy(window) {
        return;
    }
    let Some(entry) = usize::try_from(index)
        .ok()
        .and_then(|index| catalog().entries().into_iter().nth(index))
    else {
        return;
    };
    let open = with_state(|state| state.vault.is_some()).unwrap_or(false);
    if open && current().as_ref() == Some(&entry.path) {
        return;
    }
    open_entry(window, entry);
}

/// The creation screen, with Back to the gallery that was shown.
fn create(window: &GalleryWindow) {
    if busy(window) {
        return;
    }
    lock_in_place(window);
    crate::start::new_gallery(window);
}

/// Asks for a gallery's folder and opens that gallery, adding it to the list: from the
/// Galleries menu, and from the creation screen instead of creating one.
pub fn add(window: &GalleryWindow) {
    if busy(window) {
        return;
    }
    let Some(title) = with_state(|state| state.localizer.message("gallery-add-dialog-title", None))
    else {
        return;
    };
    let folder = match WindowsFolderPicker.pick_folder(&title) {
        Ok(Some(folder)) => folder,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(%error, "the folder dialog failed");
            return;
        }
    };
    if !lockshot_vault::exists(&folder) {
        warn("gallery-add-not-gallery");
        return;
    }
    let mut catalog = catalog();
    catalog.add(&folder);
    save(&catalog);
    if let Some(entry) = catalog
        .entries()
        .into_iter()
        .find(|entry| same(&entry.path, &folder))
    {
        open_entry(window, entry);
    }
}

/// Forgets the gallery being shown, after asking; its files stay where they are.
fn remove(window: &GalleryWindow) {
    if busy(window) {
        return;
    }
    let Some(root) = current() else { return };
    let mut catalog = catalog();
    let Some(entry) = catalog
        .entries()
        .into_iter()
        .find(|entry| entry.path == root)
    else {
        return;
    };
    let mut args = FluentArgs::new();
    args.set("name", entry.name);
    args.set("path", entry.path.display().to_string());
    let Some((title, question)) = with_state(|state| {
        (
            state.localizer.message("gallery-window-title", None),
            state
                .localizer
                .message("gallery-remove-question", Some(&args)),
        )
    }) else {
        return;
    };
    if !WindowsDialogs.ask(&title, &question) {
        return;
    }
    lock_in_place(window);
    catalog.remove(&root);
    save(&catalog);
    crate::start::show(window, catalog.start());
}

fn warn(message: &str) {
    let texts = with_state(|state| {
        (
            state.localizer.message("gallery-window-title", None),
            state.localizer.message(message, None),
        )
    });
    if let Some((title, text)) = texts {
        WindowsDialogs.warn(&title, &text);
    }
}

fn same(a: &Path, b: &Path) -> bool {
    std::path::absolute(a).ok() == std::path::absolute(b).ok()
}
