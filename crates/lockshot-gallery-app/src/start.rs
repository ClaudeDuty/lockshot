//! The first screens: create a gallery or unlock the active one. When the active
//! gallery's folder is missing, the unlock screen says so and offers to try again or, on a drive
//! that is there, to create the gallery again in its place.
//!
//! The password fields are Slint's own, with the characters hidden: each change comes here into
//! a wiped buffer, which the gallery is opened with, and the field is emptied once it was used
//! (the copies Slint made while typing cannot be wiped, which is accepted). Creating and
//! unlocking take about a second of Argon2id, so they run on a worker thread and the result comes back to the interface's thread, where the
//! unlocked gallery then lives until the process ends (closing the window is locking).

use std::cell::RefCell;
use std::path::PathBuf;

use lockshot_core::ports::clock::Clock;
use lockshot_core::ports::folder::FolderPicker;
use lockshot_gallery::algorithms::{self, Choices};
use lockshot_gallery::browse::{self, Day};
use lockshot_gallery::catalog::{self, Catalog, GalleryEntry, Start};
use lockshot_gallery::opening::{self, Opened};
use lockshot_gallery::password::PasswordBuffer;
use lockshot_gallery::{Unlocked, valid_name};
use lockshot_i18n::{FluentArgs, Localizer};
use lockshot_platform_windows::{WindowsClock, WindowsFolderPicker};
use slint::{ComponentHandle, SharedString};

use crate::app::settings_file;
use crate::ui::{GalleryWindow, Screen, SuiteChoice, Texts};

/// Everything the gallery keeps on the interface's thread.
pub struct State {
    pub localizer: Localizer,
    pub password: PasswordBuffer,
    pub again: PasswordBuffer,
    /// The place chosen on the creation screen; the gallery gets a folder of its own in it.
    folder: Option<PathBuf>,
    /// The name typed on the creation screen, which names that folder.
    name: String,
    /// The gallery being unlocked, then the unlocked one.
    pub root: Option<PathBuf>,
    /// The unlocked gallery; dropping it wipes its keys.
    pub vault: Option<Unlocked>,
    /// The thumbnails' size, in percent.
    pub zoom: u16,
    /// The main window's data, once unlocked.
    pub main: Option<crate::gallery::Main>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Runs `change` on the state; `None` when there is none, or when it is already in use (a
/// system dialog that runs its own message loop can let another callback in).
pub fn with_state<R>(change: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|state| state.try_borrow_mut().ok()?.as_mut().map(change))
}

/// Fills the texts, shows the first screen and connects its callbacks.
pub fn install(window: &GalleryWindow, localizer: Localizer, start: Start, zoom: u16) {
    set_texts(&window.global::<Texts>(), &localizer);
    show_suites(window, &localizer);
    let root = show_start(window, &localizer, start);
    STATE.with(|state| {
        *state.borrow_mut() = Some(State {
            localizer,
            password: PasswordBuffer::default(),
            again: PasswordBuffer::default(),
            folder: None,
            name: String::new(),
            root,
            vault: None,
            zoom,
            main: None,
        })
    });

    let weak = window.as_weak();
    window.on_password_edited(move |field, text| {
        let Some(window) = weak.upgrade() else { return };
        with_state(|state| {
            // The field's whole text, kept in the wiped buffer the gallery opens with.
            let buffer = buffer(state, field);
            buffer.clear();
            buffer.type_text(&text);
            show_lengths(&window, state);
        });
        if window.get_screen() == Screen::Create {
            window.set_error(SharedString::new());
        }
    });
    let weak = window.as_weak();
    window.on_unlock(move || {
        if let Some(window) = weak.upgrade() {
            unlock(&window);
        }
    });
    let weak = window.as_weak();
    window.on_retry(move || {
        if let Some(window) = weak.upgrade() {
            retry(&window);
        }
    });
    let weak = window.as_weak();
    window.on_recreate(move || {
        if let Some(window) = weak.upgrade() {
            recreate(&window);
        }
    });
    let weak = window.as_weak();
    window.on_back(move || {
        if let Some(window) = weak.upgrade() {
            back(&window);
        }
    });
    let weak = window.as_weak();
    window.on_name_edited(move |name| {
        if let Some(window) = weak.upgrade() {
            with_state(|state| {
                state.name = name.to_string();
                show_destination(&window, state);
            });
        }
    });
    let weak = window.as_weak();
    window.on_pick_folder(move || {
        if let Some(window) = weak.upgrade() {
            pick_folder(&window);
        }
    });
    let weak = window.as_weak();
    window.on_create(move |name| {
        if let Some(window) = weak.upgrade() {
            create(&window, &name);
        }
    });
    crate::gallery::connect(window);
    crate::galleries::connect(window);
    let weak = window.as_weak();
    window.on_settings_requested(move || {
        if let Some(window) = weak.upgrade() {
            crate::settings::open(&window);
        }
    });
    let weak = window.as_weak();
    window.on_open_existing(move || {
        if let Some(window) = weak.upgrade() {
            crate::galleries::add(&window);
        }
    });
    window.on_larger_chosen(|choice| {
        crate::editor::choose_larger(match choice {
            0 => Some(crate::editor::Larger::RealSize),
            1 => Some(crate::editor::Larger::Cropped),
            _ => None,
        });
    });
    crate::actions::connect(window);
    crate::versions::connect(window);
}

/// Fills the texts of a window: the main one or a viewer.
pub fn set_texts(texts: &Texts<'_>, localizer: &Localizer) {
    let text = |id: &str| SharedString::from(localizer.message(id, None));
    texts.set_window_title(text("gallery-window-title"));
    texts.set_create_heading(text("gallery-create-heading"));
    texts.set_create_intro(text("gallery-create-intro"));
    texts.set_name_label(text("gallery-name-label"));
    texts.set_folder_label(text("gallery-folder-label"));
    texts.set_folder_choose(text("gallery-folder-choose"));
    texts.set_folder_none(text("gallery-folder-none"));
    texts.set_password_label(text("gallery-password-label"));
    texts.set_password_again_label(text("gallery-password-again-label"));
    texts.set_password_warning(text("gallery-password-warning"));
    texts.set_create_button(text("gallery-create-button"));
    texts.set_creating(text("gallery-creating"));
    texts.set_settings(text("gallery-settings"));
    texts.set_open_existing(text("gallery-open-existing"));
    texts.set_larger_title(text("gallery-larger-title"));
    texts.set_larger_real(text("gallery-larger-real"));
    texts.set_larger_crop(text("gallery-larger-crop"));
    texts.set_galleries(text("gallery-galleries"));
    texts.set_galleries_other(text("gallery-galleries-other"));
    texts.set_galleries_new(text("gallery-galleries-new"));
    texts.set_galleries_add(text("gallery-galleries-add"));
    texts.set_galleries_remove(text("gallery-galleries-remove"));
    texts.set_algorithm_label(text("algorithm-label"));
    texts.set_algorithm_later(text("algorithm-later"));
    texts.set_algorithm_advanced(text("algorithm-advanced"));
    texts.set_algorithm_cipher_label(text("algorithm-cipher-label"));
    texts.set_algorithm_hash_label(text("algorithm-hash-label"));
    texts.set_unlock_intro(text("gallery-unlock-intro"));
    texts.set_unlock_button(text("gallery-unlock-button"));
    texts.set_unlocking(text("gallery-unlocking"));
    texts.set_try_again(text("gallery-try-again"));
    texts.set_recreate_button(text("gallery-recreate-button"));
    texts.set_recreate_heading(text("gallery-recreate-heading"));
    texts.set_recreate_intro(text("gallery-recreate-intro"));
    texts.set_back(text("gallery-back"));
    let mut minutes = FluentArgs::new();
    minutes.set("minutes", crate::app::settings().gallery.lock_minutes());
    texts.set_auto_lock_note(
        localizer
            .message("gallery-auto-lock-note", Some(&minutes))
            .into(),
    );
    texts.set_copy(text("gallery-copy"));
    texts.set_toolbar_export(text("gallery-toolbar-export"));
    texts.set_export_png(text("gallery-export"));
    texts.set_delete(text("gallery-delete"));
    texts.set_open(text("gallery-open"));
    texts.set_reedit(text("gallery-reedit"));
    texts.set_versions(text("gallery-versions"));
    texts.set_versions_none(text("gallery-versions-none"));
    texts.set_restore(text("gallery-restore"));
    texts.set_theme(text("gallery-theme"));
    texts.set_properties(text("gallery-properties"));
    texts.set_shortcut_open(text("gallery-shortcut-open"));
    texts.set_shortcut_copy(text("gallery-shortcut-copy"));
    texts.set_shortcut_export(text("gallery-shortcut-export"));
    texts.set_shortcut_reedit(text("gallery-shortcut-reedit"));
    texts.set_shortcut_properties(text("gallery-shortcut-properties"));
    texts.set_shortcut_delete(text("gallery-shortcut-delete"));
    texts.set_badge_new(text("gallery-badge-new"));
    texts.set_thumbnails(text("gallery-status-thumbnails"));
    texts.set_delete_confirm(text("gallery-delete-confirm"));
    texts.set_cancel(text("gallery-cancel"));
    texts.set_close(text("gallery-close"));
    texts.set_theme_system(text("gallery-theme-system"));
    texts.set_theme_light(text("gallery-theme-light"));
    texts.set_theme_dark(text("gallery-theme-dark"));
    texts.set_previous(text("gallery-previous"));
    texts.set_next(text("gallery-next"));
    texts.set_fit(text("gallery-fit"));
    texts.set_actual_size(text("gallery-actual-size"));
}

fn buffer(state: &mut State, field: i32) -> &mut PasswordBuffer {
    if field == 1 {
        &mut state.again
    } else {
        &mut state.password
    }
}

fn show_lengths(window: &GalleryWindow, state: &State) {
    let count = |buffer: &PasswordBuffer| i32::try_from(buffer.chars()).unwrap_or(i32::MAX);
    window.set_password_length(count(&state.password));
    window.set_again_length(count(&state.again));
}

fn show_error(window: &GalleryWindow, state: &State, id: &str) {
    window.set_error(state.localizer.message(id, None).into());
}

/// Fills the algorithm choices of the creation screen, on the default suite, and keeps
/// their notes in step with the choices.
fn show_suites(window: &GalleryWindow, localizer: &Localizer) {
    let model = |texts: Vec<String>| {
        let texts: Vec<SharedString> = texts.into_iter().map(SharedString::from).collect();
        slint::ModelRc::new(slint::VecModel::from(texts))
    };
    let [kems, kdfs, aeads] = algorithms::option_texts(localizer);
    let choice = window.global::<SuiteChoice>();
    choice.set_kems(model(kems));
    choice.set_aeads(model(aeads));
    choice.set_kdfs(model(kdfs));
    let start = Choices::default_suite();
    choice.set_kem(index(start.kem));
    choice.set_aead(index(start.aead));
    choice.set_kdf(index(start.kdf));
    show_notes(window, localizer);
    let weak = window.as_weak();
    choice.on_changed(move || {
        if let Some(window) = weak.upgrade() {
            with_state(|state| show_notes(&window, &state.localizer));
        }
    });
}

fn index(position: usize) -> i32 {
    i32::try_from(position).unwrap_or(0)
}

/// The suite the creation screen shows chosen.
fn chosen_suite(window: &GalleryWindow) -> algorithms::Suite {
    let choice = window.global::<SuiteChoice>();
    let position = |value: i32| usize::try_from(value).unwrap_or(usize::MAX);
    Choices {
        kem: position(choice.get_kem()),
        kdf: position(choice.get_kdf()),
        aead: position(choice.get_aead()),
    }
    .suite()
}

/// Says what the chosen algorithms protect against, and warns where they fall short.
fn show_notes(window: &GalleryWindow, localizer: &Localizer) {
    let notes = algorithms::notes(chosen_suite(window));
    let join = |ids: Vec<&str>| {
        ids.into_iter()
            .map(|id| localizer.message(id, None))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let choice = window.global::<SuiteChoice>();
    choice.set_notes(join(notes.notes).into());
    choice.set_warnings(join(notes.warnings).into());
}

/// Shows where the new gallery's own folder will be, once a place and a name are chosen.
fn show_destination(window: &GalleryWindow, state: &State) {
    let folder = state
        .folder
        .as_ref()
        .and_then(|place| catalog::gallery_folder(place, &state.name));
    let text = folder.map_or_else(String::new, |folder| {
        let mut args = FluentArgs::new();
        args.set("path", folder.display().to_string());
        state.localizer.message("gallery-destination", Some(&args))
    });
    window.set_destination(text.into());
}

/// Shows the screen for `start` (the creation screen, or a gallery's unlock screen) after the
/// open gallery was locked in place, and keeps which gallery it is.
pub fn show(window: &GalleryWindow, start: Start) {
    reset_creation(window);
    with_state(|state| {
        state.root = show_start(window, &state.localizer, start);
    });
}

/// The creation screen for another gallery, with Back to the one that was shown.
pub fn new_gallery(window: &GalleryWindow) {
    reset_creation(window);
    window.set_can_go_back(true);
    window.set_screen(Screen::Create);
}

/// Empties the creation screen.
fn reset_creation(window: &GalleryWindow) {
    with_state(|state| {
        state.folder = None;
        state.name.clear();
        state.password.clear();
        state.again.clear();
        show_lengths(window, state);
    });
    window.set_folder(SharedString::new());
    window.set_destination(SharedString::new());
    window.set_initial_name(SharedString::new());
    window.set_recreating(false);
    window.set_can_go_back(false);
    window.set_error(SharedString::new());
}

/// Shows the first screen for `start`; returns the gallery to unlock, if any.
fn show_start(window: &GalleryWindow, localizer: &Localizer, start: Start) -> Option<PathBuf> {
    match start {
        Start::Create => {
            window.set_screen(Screen::Create);
            None
        }
        Start::Unlock(entry) => {
            window.set_screen(Screen::Unlock);
            window.set_gallery_name(entry.name.clone().into());
            show_missing(window, localizer, &entry);
            Some(entry.path)
        }
    }
}

/// Tells why a gallery cannot be opened, or clears that when it can.
fn show_missing(window: &GalleryWindow, localizer: &Localizer, entry: &GalleryEntry) {
    window.set_gallery_missing(!entry.available);
    window.set_can_recreate(entry.recreatable);
    let error = match (entry.available, entry.recreatable) {
        (true, _) => SharedString::new(),
        (false, true) => localizer.message("gallery-unlock-missing", None).into(),
        (false, false) => localizer.message("gallery-unlock-unavailable", None).into(),
    };
    window.set_error(error);
}

/// Looks for the missing gallery again, as a drive may have been connected meanwhile.
fn retry(window: &GalleryWindow) {
    let start = Catalog::load(&settings_file())
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "could not read the gallery list");
            Catalog::default()
        })
        .start();
    with_state(|state| {
        state.root = show_start(window, &state.localizer, start);
    });
}

/// Opens the creation screen in place of the missing gallery: same name and folder to start
/// from, both of which the user may change.
fn recreate(window: &GalleryWindow) {
    with_state(|state| {
        let Some(root) = state.root.clone() else {
            return;
        };
        // Same place and same name: the new gallery's folder is the missing one.
        let place = root.parent().map(std::path::Path::to_path_buf);
        window.set_initial_name(window.get_gallery_name());
        window.set_folder(
            place
                .as_ref()
                .map(|place| place.display().to_string())
                .unwrap_or_default()
                .into(),
        );
        window.set_recreating(true);
        window.set_error(SharedString::new());
        state.folder = place;
        state.name = window.get_gallery_name().to_string();
        show_destination(window, state);
        window.set_screen(Screen::Create);
    });
}

/// Leaves the creation of a missing gallery for the screen that reported it missing.
fn back(window: &GalleryWindow) {
    if window.get_busy() {
        return;
    }
    with_state(|state| {
        state.password.clear();
        state.again.clear();
        state.folder = None;
        state.name.clear();
        show_lengths(window, state);
    });
    window.set_folder(SharedString::new());
    window.set_destination(SharedString::new());
    window.set_recreating(false);
    window.set_can_go_back(false);
    retry(window);
}

fn unlock(window: &GalleryWindow) {
    if window.get_busy() {
        return;
    }
    let started = with_state(|state| {
        let root = state.root.clone()?;
        if state.password.is_empty() {
            return None;
        }
        let password = state.password.take();
        show_lengths(window, state);
        Some((root, password))
    })
    .flatten();
    let Some((root, password)) = started else {
        return;
    };
    window.set_busy(true);
    window.set_error(SharedString::new());
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let opened = opening::unlock(&root, &password);
        drop(password);
        finish(weak, root, opened);
    });
}

fn pick_folder(window: &GalleryWindow) {
    if window.get_busy() {
        return;
    }
    let Some(title) =
        with_state(|state| state.localizer.message("gallery-folder-dialog-title", None))
    else {
        return;
    };
    match WindowsFolderPicker.pick_folder(&title) {
        Ok(Some(folder)) => {
            window.set_folder(folder.display().to_string().into());
            window.set_error(SharedString::new());
            with_state(|state| {
                state.folder = Some(folder);
                show_destination(window, state);
            });
        }
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(%error, "the folder dialog failed");
            with_state(|state| show_error(window, state, "gallery-error-open-failed"));
        }
    }
}

fn create(window: &GalleryWindow, name: &str) {
    if window.get_busy() {
        return;
    }
    let started = with_state(|state| {
        if !valid_name(name) {
            show_error(window, state, "gallery-error-name");
            return None;
        }
        if !state.password.same_as(&state.again) {
            state.again.clear();
            show_lengths(window, state);
            show_error(window, state, "gallery-error-passwords-differ");
            return None;
        }
        let root = catalog::gallery_folder(state.folder.as_ref()?, name)?;
        if !catalog::folder_free(&root) {
            let mut args = FluentArgs::new();
            args.set("path", root.display().to_string());
            let text = state
                .localizer
                .message("gallery-error-folder-taken", Some(&args));
            window.set_error(text.into());
            return None;
        }
        if state.password.is_empty() {
            return None;
        }
        state.again.clear();
        let password = state.password.take();
        show_lengths(window, state);
        Some((root, password))
    })
    .flatten();
    let Some((root, password)) = started else {
        return;
    };
    window.set_busy(true);
    window.set_error(SharedString::new());
    let suite = chosen_suite(window);
    let label = with_state(|state| state.localizer.message("settings-first-password", None))
        .unwrap_or_default();
    let (weak, name) = (window.as_weak(), name.to_owned());
    std::thread::spawn(move || {
        let opened = opening::create_and_unlock(&root, &name, &password, &label, suite);
        drop(password);
        finish(weak, root, opened);
    });
}

/// On the worker thread: lists the captures by day, decoding their thumbnails, then hands the
/// result to the interface's thread.
fn finish(weak: slint::Weak<GalleryWindow>, root: PathBuf, opened: Opened) {
    let days = match &opened {
        Ok((vault, _)) => match browse::list(vault) {
            Ok(entries) => browse::by_day(entries, |seconds| WindowsClock.local(seconds)),
            Err(error) => {
                tracing::warn!(%error, "the gallery could not be listed");
                Vec::new()
            }
        },
        Err(_) => Vec::new(),
    };
    let _ = weak.upgrade_in_event_loop(move |window| opened_on_ui(&window, root, opened, days));
}

fn opened_on_ui(window: &GalleryWindow, root: PathBuf, opened: Opened, days: Vec<Day>) {
    window.set_busy(false);
    match opened {
        Ok((vault, report)) => {
            let name = remember(&root, &vault).unwrap_or_else(|| window.get_gallery_name().into());
            window.set_folder(SharedString::new());
            window.set_destination(SharedString::new());
            window.set_recreating(false);
            window.set_can_go_back(false);
            with_state(|state| {
                state.vault = Some(vault);
                state.root = Some(root);
                state.folder = None;
                state.name.clear();
                crate::gallery::show(window, state, &name, days, &report);
            });
        }
        Err(failure) => {
            with_state(|state| show_error(window, state, failure.message()));
        }
    }
}

/// Makes the gallery the active one in lockshot.toml and pins its key, as `lockshot.exe` does:
/// captures are then sealed only to this key. Returns the gallery's name.
fn remember(root: &std::path::Path, vault: &Unlocked) -> Option<String> {
    let file = settings_file();
    let mut catalog = Catalog::load(&file).unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read the gallery list");
        Catalog::default()
    });
    catalog.add(root);
    catalog.set_active(root);
    if let Some(fingerprint) = vault.key_fingerprint() {
        catalog.set_key(root, &fingerprint);
    }
    if let Err(error) = catalog.save(&file) {
        tracing::warn!(%error, "could not save the gallery list");
    }
    catalog
        .entries()
        .into_iter()
        .find(|entry| entry.active)
        .map(|entry| entry.name)
}
