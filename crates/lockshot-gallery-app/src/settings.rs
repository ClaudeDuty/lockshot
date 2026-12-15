//! The open gallery's Settings window: its name and facts, its passwords (up to eight) and
//! its keys. Everything runs on the gallery this program has open, so no second unlock
//! happens and one process holds the keys.
//!
//! The slow work (Argon2id for a password, the key change) runs on a worker thread that takes
//! the unlocked gallery along and hands it back; meanwhile the gallery cannot be switched.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use lockshot_core::ports::clock::Clock;
use lockshot_gallery::about;
use lockshot_gallery::algorithms::{self, Choices, Suite};
use lockshot_gallery::catalog::Catalog;
use lockshot_gallery::password::PasswordBuffer;
use lockshot_gallery::security::{self, ChangeFailure};
use lockshot_i18n::FluentArgs;
use lockshot_platform_windows::WindowsClock;
use lockshot_vault::{PasswordSlot, Unlocked, VaultError};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::start::with_state;
use crate::ui::{
    GallerySettingsWindow, GalleryWindow, InfoRow, MasterEntry, SettingsTexts, Texts, Theme,
};

/// The password form: none, adding one, changing one or removing one.
const NO_FORM: i32 = 0;
const ADD: i32 = 1;
const CHANGE: i32 = 2;
const REMOVE: i32 = 3;
/// Most passwords a gallery has (the vault refuses more).
const MAX_PASSWORDS: usize = 8;

/// One of the new passwords on the Master Key page, in wiped memory.
#[derive(Default)]
struct MasterFields {
    label: String,
    new: PasswordBuffer,
    again: PasswordBuffer,
}

struct Open {
    window: GallerySettingsWindow,
    gallery: slint::Weak<GalleryWindow>,
    /// The new password, its repetition, the current one and the Security page's, in wiped
    /// memory.
    fields: [PasswordBuffer; 4],
    slots: Vec<PasswordSlot>,
    /// The password the form changes or removes.
    slot: Option<i64>,
    /// The Master Key page: one of the current passwords, and the new ones with their rows.
    master_current: PasswordBuffer,
    master: Vec<MasterFields>,
    master_model: Rc<VecModel<MasterEntry>>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Whether a change is under way on a worker thread: the gallery is not there to switch.
pub fn is_busy() -> bool {
    BUSY.get()
}

fn with_open<R>(work: impl FnOnce(&mut Open) -> R) -> Option<R> {
    OPEN.with(|open| open.try_borrow_mut().ok()?.as_mut().map(work))
}

/// Opens the Settings of the gallery shown in `gallery`, or brings them forward.
pub fn open(gallery: &GalleryWindow) {
    if with_open(|open| open.window.show()).is_some() {
        return;
    }
    let Ok(window) = GallerySettingsWindow::new() else {
        return;
    };
    window
        .global::<Theme>()
        .set_choice(gallery.global::<Theme>().get_choice());
    connect(&window);
    let master_model = Rc::new(VecModel::default());
    window.set_master_entries(ModelRc::from(master_model.clone()));
    OPEN.with(|open| {
        *open.borrow_mut() = Some(Open {
            window: window.clone_strong(),
            gallery: gallery.as_weak(),
            fields: Default::default(),
            slots: Vec::new(),
            slot: None,
            master_current: PasswordBuffer::default(),
            master: Vec::new(),
            master_model,
        })
    });
    with_open(reset_master);
    show_texts(&window);
    refresh(&window);
    let _ = window.show();
    crate::app::center_soon(&window, Some(gallery.as_weak()));
}

/// Closes the window and wipes what was typed in it: the gallery was locked.
pub fn close() {
    let open = OPEN.with(|open| open.borrow_mut().take());
    if let Some(open) = open {
        let _ = open.window.hide();
    }
}

fn message(id: &str, args: Option<&FluentArgs>) -> String {
    with_state(|state| state.localizer.message(id, args)).unwrap_or_default()
}

fn show_texts(window: &GallerySettingsWindow) {
    let text = |id: &str| SharedString::from(message(id, None));
    let texts = window.global::<SettingsTexts>();
    texts.set_page_general(text("settings-page-general"));
    texts.set_page_passwords(text("settings-page-passwords"));
    texts.set_page_security(text("settings-page-security"));
    texts.set_close(text("settings-close"));
    texts.set_name(text("settings-name"));
    texts.set_rename(text("settings-rename"));
    texts.set_details(text("settings-details"));
    texts.set_passwords_intro(text("settings-passwords-intro"));
    texts.set_password_change(text("settings-password-change"));
    texts.set_password_remove(text("settings-password-remove"));
    texts.set_password_add(text("settings-password-add"));
    texts.set_label(text("settings-label"));
    texts.set_new_password(text("settings-new-password"));
    texts.set_repeat_password(text("settings-repeat-password"));
    texts.set_current_password(text("settings-current-password"));
    texts.set_change_note(text("settings-change-note"));
    texts.set_page_master(text("settings-page-master"));
    texts.set_master_intro(text("settings-master-intro"));
    texts.set_master_current(text("settings-master-current"));
    texts.set_master_new(text("settings-master-new"));
    texts.set_master_add(text("settings-master-add"));
    texts.set_master_remove(text("settings-master-remove"));
    texts.set_master_change(text("settings-master-change"));
    texts.set_save(text("settings-form-save"));
    texts.set_remove(text("settings-form-remove-confirm"));
    texts.set_cancel(text("gallery-cancel"));
    texts.set_working(text("settings-working"));
    texts.set_security_intro(text("settings-security-intro"));
    texts.set_security_current(text("settings-security-current"));
    texts.set_security_algorithm(text("settings-security-algorithm"));
    texts.set_security_advanced(text("algorithm-advanced"));
    texts.set_security_cipher(text("algorithm-cipher-label"));
    texts.set_security_hash(text("algorithm-hash-label"));
    texts.set_security_password(text("settings-security-password"));
    texts.set_security_change(text("settings-security-change"));
    if let Some([kems, kdfs, aeads]) =
        with_state(|state| algorithms::option_texts(&state.localizer))
    {
        let strings =
            |texts: Vec<String>| model(texts.into_iter().map(SharedString::from).collect());
        window.set_kems(strings(kems));
        window.set_kdfs(strings(kdfs));
        window.set_aeads(strings(aeads));
    }
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

/// Fills everything from the gallery as it is now: name, facts, passwords, algorithms.
fn refresh(window: &GallerySettingsWindow) {
    let facts = with_state(|state| {
        let root = state.root.clone()?;
        let vault = state.vault.as_ref()?;
        let name = state.main.as_ref().map(|main| main.name.clone())?;
        Some((
            name,
            about::about(&root, vault),
            vault.passwords().unwrap_or_default(),
        ))
    })
    .flatten();
    let Some((name, facts, slots)) = facts else {
        return;
    };
    let mut args = FluentArgs::new();
    args.set("name", name.clone());
    window
        .global::<SettingsTexts>()
        .set_window_title(message("settings-window-title", Some(&args)).into());
    window.set_gallery_name(name.into());
    let suite = facts.suite.map(suite_text).unwrap_or_default();
    let created = facts.created.map_or_else(
        || message("settings-unknown", None),
        |seconds| {
            with_state(|state| about::moment_text(&state.localizer, WindowsClock.local(seconds)))
                .unwrap_or_default()
        },
    );
    let size =
        with_state(|state| about::size_text(&state.localizer, facts.bytes)).unwrap_or_default();
    let row = |label: &str, value: String| InfoRow {
        label: message(label, None).into(),
        value: value.into(),
    };
    window.set_info(model(vec![
        row("settings-folder", facts.folder.display().to_string()),
        row("settings-created", created),
        row("settings-captures", facts.captures.to_string()),
        row("settings-size", size),
        row("settings-passwords-count", facts.passwords.to_string()),
        row("settings-algorithms", suite.clone()),
    ]));
    window.set_passwords(model(
        slots
            .iter()
            .enumerate()
            .map(|(index, slot)| SharedString::from(slot_label(index, slot)))
            .collect(),
    ));
    with_open(|open| open.slots = slots);
    window.set_current_suite(suite.into());
    let choices = Choices::of(facts.suite.unwrap_or(Suite::DEFAULT));
    window.set_kem(choices.kem as i32);
    window.set_kdf(choices.kdf as i32);
    window.set_aead(choices.aead as i32);
    show_notes(window);
}

/// A password's label, or "Password 2" for one that has none (galleries made before labels).
fn slot_label(index: usize, slot: &PasswordSlot) -> String {
    if !slot.label.is_empty() {
        return slot.label.clone();
    }
    let mut args = FluentArgs::new();
    args.set("number", index + 1);
    message("settings-password-unnamed", Some(&args))
}

fn suite_text(suite: Suite) -> String {
    security::suite_text(suite, |id| message(id, None))
}

fn chosen_suite(window: &GallerySettingsWindow) -> Suite {
    let position = |value: i32| usize::try_from(value).unwrap_or(usize::MAX);
    Choices {
        kem: position(window.get_kem()),
        kdf: position(window.get_kdf()),
        aead: position(window.get_aead()),
    }
    .suite()
}

fn show_notes(window: &GallerySettingsWindow) {
    let notes = algorithms::notes(chosen_suite(window));
    let join = |ids: Vec<&str>| {
        ids.into_iter()
            .map(|id| message(id, None))
            .collect::<Vec<_>>()
            .join(" ")
    };
    window.set_notes(join(notes.notes).into());
    window.set_warnings(join(notes.warnings).into());
}

fn show_lengths(window: &GallerySettingsWindow, fields: &[PasswordBuffer; 4]) {
    let count = |buffer: &PasswordBuffer| i32::try_from(buffer.chars()).unwrap_or(i32::MAX);
    window.set_new_length(count(&fields[0]));
    window.set_again_length(count(&fields[1]));
    window.set_current_length(count(&fields[2]));
    window.set_security_length(count(&fields[3]));
}

fn say(window: &GallerySettingsWindow, text: String, failed: bool) {
    window.set_status(text.into());
    window.set_failed(failed);
}

fn connect(window: &GallerySettingsWindow) {
    window.window().on_close_requested(|| {
        // A change under way finishes first: the window holds its result.
        if is_busy() {
            return slint::CloseRequestResponse::KeepWindowShown;
        }
        close();
        slint::CloseRequestResponse::HideWindow
    });
    window.on_close_requested(|| {
        if !is_busy() {
            close();
        }
    });
    let weak = window.as_weak();
    window.on_password_edited(move |field, text| {
        let Some(window) = weak.upgrade() else { return };
        with_open(|open| {
            if let Some(buffer) = usize::try_from(field)
                .ok()
                .and_then(|field| open.fields.get_mut(field))
            {
                buffer.clear();
                buffer.type_text(&text);
            }
            show_lengths(&window, &open.fields);
        });
    });

    let weak = window.as_weak();
    window.on_rename(move |name| {
        if let Some(window) = weak.upgrade() {
            rename(&window, &name);
        }
    });
    let weak = window.as_weak();
    window.on_add_password(move || {
        if let Some(window) = weak.upgrade() {
            start_form(&window, ADD, None);
        }
    });
    let weak = window.as_weak();
    window.on_change_password(move |index| {
        if let Some(window) = weak.upgrade() {
            start_form(&window, CHANGE, Some(index));
        }
    });
    let weak = window.as_weak();
    window.on_remove_password(move |index| {
        if let Some(window) = weak.upgrade() {
            start_form(&window, REMOVE, Some(index));
        }
    });
    let weak = window.as_weak();
    window.on_cancel_form(move || {
        if let Some(window) = weak.upgrade() {
            end_form(&window);
        }
    });
    let weak = window.as_weak();
    window.on_submit_form(move || {
        if let Some(window) = weak.upgrade() {
            submit_form(&window);
        }
    });
    let weak = window.as_weak();
    window.on_suite_changed(move || {
        if let Some(window) = weak.upgrade() {
            show_notes(&window);
        }
    });
    let weak = window.as_weak();
    window.on_change_keys(move || {
        if let Some(window) = weak.upgrade() {
            change_keys(&window);
        }
    });
    window.on_master_current_edited(|text| {
        with_open(|open| {
            open.master_current.clear();
            open.master_current.type_text(&text);
            show_master(open);
        });
    });
    window.on_master_edited(|index, which, text| {
        with_open(|open| {
            let Some(fields) = usize::try_from(index)
                .ok()
                .and_then(|index| open.master.get_mut(index))
            else {
                return;
            };
            let buffer = if which == 0 {
                &mut fields.new
            } else {
                &mut fields.again
            };
            buffer.clear();
            buffer.type_text(&text);
            show_master(open);
        });
    });
    window.on_master_label_edited(|index, text| {
        with_open(|open| {
            if let Some(fields) = usize::try_from(index)
                .ok()
                .and_then(|index| open.master.get_mut(index))
            {
                fields.label = text.to_string();
            }
        });
    });
    window.on_master_add(|| {
        with_open(|open| {
            if open.master.len() < MAX_PASSWORDS {
                open.master.push(MasterFields {
                    label: master_label(open.master.len()),
                    ..MasterFields::default()
                });
                show_master(open);
            }
        });
    });
    window.on_master_remove(|index| {
        with_open(|open| {
            if let Ok(index) = usize::try_from(index)
                && index < open.master.len()
                && open.master.len() > 1
            {
                // Its buffers are wiped as they are dropped.
                open.master.remove(index);
                open.master_model.remove(index);
                show_master(open);
            }
        });
    });
    let weak = window.as_weak();
    window.on_change_master(move || {
        if let Some(window) = weak.upgrade() {
            change_master(&window);
        }
    });
}

fn rename(window: &GallerySettingsWindow, name: &str) {
    let Some(root) = with_state(|state| state.root.clone()).flatten() else {
        return;
    };
    if !lockshot_vault::valid_name(name) {
        return say(window, message("gallery-error-name", None), true);
    }
    if let Err(error) = lockshot_vault::set_name(&root, name) {
        tracing::warn!(%error, "could not rename the gallery");
        return say(window, message("gallery-error-action", None), true);
    }
    let name = name.trim().to_owned();
    with_state(|state| {
        if let Some(main) = &mut state.main {
            main.name = name.clone();
        }
    });
    let gallery = with_open(|open| open.gallery.clone());
    if let Some(gallery) = gallery.and_then(|gallery| gallery.upgrade()) {
        let mut args = FluentArgs::new();
        args.set("name", name);
        gallery
            .global::<Texts>()
            .set_window_title(message("gallery-window-title-named", Some(&args)).into());
    }
    refresh(window);
    say(window, message("settings-renamed", None), false);
}

fn start_form(window: &GallerySettingsWindow, form: i32, index: Option<i32>) {
    let slot = index.and_then(|index| {
        with_open(|open| open.slots.get(usize::try_from(index).ok()?).cloned()).flatten()
    });
    with_open(|open| {
        open.fields
            .iter_mut()
            .take(3)
            .for_each(PasswordBuffer::clear);
        open.slot = slot.as_ref().map(|slot| slot.id);
        show_lengths(window, &open.fields);
    });
    let label = index
        .zip(slot)
        .map(|(index, slot)| slot_label(usize::try_from(index).unwrap_or(0), &slot))
        .unwrap_or_default();
    let mut args = FluentArgs::new();
    args.set("label", label.clone());
    let title = match form {
        ADD => message("settings-form-add", None),
        CHANGE => message("settings-form-change", Some(&args)),
        _ => message("settings-form-remove", Some(&args)),
    };
    window.set_form_title(title.into());
    window.set_form_label(label.into());
    window.set_form(form);
    say(window, String::new(), false);
}

fn end_form(window: &GallerySettingsWindow) {
    with_open(|open| {
        open.fields
            .iter_mut()
            .take(3)
            .for_each(PasswordBuffer::clear);
        open.slot = None;
        show_lengths(window, &open.fields);
    });
    window.set_form(NO_FORM);
}

/// What the password form asks for, on the worker thread.
enum PasswordWork {
    Add { label: String },
    Change { id: i64, label: String },
    Rename { id: i64, label: String },
    Remove { id: i64 },
}

fn submit_form(window: &GallerySettingsWindow) {
    if is_busy() {
        return;
    }
    let form = window.get_form();
    let label = window.get_form_label().to_string();
    let prepared = with_open(|open| {
        let slot = open.slot;
        let [new, again, current, _] = &mut open.fields;
        if current.is_empty() {
            return None;
        }
        let work = match (form, slot) {
            (ADD, _) if new.is_empty() => return None,
            (ADD, _) => PasswordWork::Add { label },
            (CHANGE, Some(id)) if new.is_empty() => PasswordWork::Rename { id, label },
            (CHANGE, Some(id)) => PasswordWork::Change { id, label },
            (REMOVE, Some(id)) => PasswordWork::Remove { id },
            _ => return None,
        };
        if !new.same_as(again) {
            again.clear();
            return Some(Err("gallery-error-passwords-differ"));
        }
        Some(Ok((work, new.take(), current.take())))
    })
    .flatten();
    let Some(prepared) = prepared else { return };
    with_open(|open| {
        open.fields[1].clear();
        show_lengths(window, &open.fields);
    });
    let (work, new, current) = match prepared {
        Ok(prepared) => prepared,
        Err(id) => return say(window, message(id, None), true),
    };
    on_worker(
        window,
        move |vault: &mut Unlocked| -> Result<&'static str, VaultError> {
            let cost = lockshot_gallery::password_cost();
            match work {
                PasswordWork::Add { label } => vault
                    .add_password(&current, &new, &label, cost)
                    .map(|_| "settings-password-added"),
                PasswordWork::Change { id, label } => vault
                    .change_password(id, &current, &new, &label, cost)
                    .map(|()| "settings-password-changed"),
                PasswordWork::Rename { id, label } => {
                    // A label is not secret, but the form asked for a password: check it.
                    if !vault.check_password(&current) {
                        return Err(VaultError::WrongPassword);
                    }
                    vault
                        .rename_password(id, &label)
                        .map(|()| "settings-password-renamed")
                }
                PasswordWork::Remove { id } => vault
                    .remove_password(id, &current)
                    .map(|()| "settings-password-removed"),
            }
        },
        |window, result| match result {
            Ok(done) => {
                end_form(window);
                refresh(window);
                say(window, message(done, None), false);
            }
            Err(error) => say_failure(window, &error),
        },
    );
}

/// Why a change of passwords or of the master key failed, on the page.
fn say_failure(window: &GallerySettingsWindow, error: &VaultError) {
    tracing::warn!(%error, "a password change failed");
    let mut args = FluentArgs::new();
    let id = match error {
        VaultError::WrongPassword => "gallery-error-wrong-password",
        VaultError::LastPassword => "settings-error-last",
        VaultError::TooManyPasswords => "settings-error-too-many",
        VaultError::InvalidLabel => "settings-error-label",
        VaultError::NotClean => "settings-security-not-clean",
        VaultError::Unreadable(count) => {
            args.set("count", *count);
            "settings-security-unreadable"
        }
        VaultError::SamePassword => "settings-error-same-password",
        VaultError::DamagedVersions(count) => {
            args.set("count", *count);
            "settings-master-damaged-versions"
        }
        _ => "settings-error-failed",
    };
    say(window, message(id, Some(&args)), true);
}

/// The label a new password of the master key change starts with: the first is the main one.
fn master_label(index: usize) -> String {
    if index == 0 {
        return message("settings-first-password", None);
    }
    let mut args = FluentArgs::new();
    args.set("number", index + 1);
    message("settings-password-unnamed", Some(&args))
}

/// The Master Key page as it starts: no password typed, one new password to fill in.
fn reset_master(open: &mut Open) {
    open.master_current.clear();
    open.master.clear();
    // New rows, so no field keeps a label typed before.
    while open.master_model.row_count() > 0 {
        open.master_model.remove(0);
    }
    open.master.push(MasterFields {
        label: master_label(0),
        ..MasterFields::default()
    });
    show_master(open);
}

/// The Master Key page's entries and lengths, from what Rust holds. The model's rows are
/// updated in place, so the fields already shown keep their text.
fn show_master(open: &Open) {
    let count = |buffer: &PasswordBuffer| i32::try_from(buffer.chars()).unwrap_or(i32::MAX);
    open.window
        .set_master_current_length(count(&open.master_current));
    let model = &open.master_model;
    while model.row_count() > open.master.len() {
        model.remove(model.row_count() - 1);
    }
    for (index, fields) in open.master.iter().enumerate() {
        let entry = MasterEntry {
            label: fields.label.clone().into(),
            new_length: count(&fields.new),
            again_length: count(&fields.again),
        };
        if index < model.row_count() {
            model.set_row_data(index, entry);
        } else {
            model.push(entry);
        }
    }
}

/// Changes the master key, with the passwords typed on the Master Key page.
fn change_master(window: &GallerySettingsWindow) {
    if is_busy() {
        return;
    }
    let Some(root) = with_state(|state| state.root.clone()).flatten() else {
        return;
    };
    let prepared = with_open(|open| {
        if open.master_current.is_empty() {
            return None;
        }
        let checked = check_master(&open.master);
        if checked.is_err() {
            // The repetitions are typed again, as on the other forms.
            for fields in &mut open.master {
                fields.again.clear();
            }
        }
        let prepared = checked.map(|()| {
            let new: Vec<_> = open
                .master
                .iter_mut()
                .map(|fields| (fields.new.take(), fields.label.trim().to_owned()))
                .collect();
            (open.master_current.take(), new)
        });
        if prepared.is_ok() {
            reset_master(open);
        } else {
            show_master(open);
        }
        Some(prepared)
    })
    .flatten();
    let Some(prepared) = prepared else { return };
    let (current, new) = match prepared {
        Ok(prepared) => prepared,
        Err(id) => return say(window, message(id, None), true),
    };
    let count = new.len();
    let progress_window = window.as_weak();
    on_worker(
        window,
        move |vault: &mut Unlocked| {
            let mut progress = |done: usize, total: usize| {
                let weak = progress_window.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(window) = weak.upgrade() else { return };
                    let mut args = FluentArgs::new();
                    args.set("done", done);
                    args.set("total", total);
                    say(
                        &window,
                        message("settings-master-progress", Some(&args)),
                        false,
                    );
                });
            };
            let cost = lockshot_gallery::password_cost();
            let changed = vault.change_master_key(&current, &new, cost, &mut progress);
            // Pinned right away, as after a key change: the tray program seals new captures
            // only to the pinned key.
            let pinned = changed.as_ref().map_or(true, |pin| pin_key(&root, pin));
            (changed.map(|_| count), pinned)
        },
        |window, (changed, pinned)| {
            refresh(window);
            match changed {
                Ok(count) => {
                    let mut args = FluentArgs::new();
                    args.set("count", count);
                    let id = if pinned {
                        "settings-master-changed"
                    } else {
                        "settings-master-pin-failed"
                    };
                    say(window, message(id, Some(&args)), !pinned);
                }
                Err(error) => say_failure(window, &error),
            }
        },
    );
}

/// Whether the new passwords of the Master Key page can be used: each typed, repeated the same
/// and labelled, and all different. The message id says what is wrong.
fn check_master(entries: &[MasterFields]) -> Result<(), &'static str> {
    for (index, fields) in entries.iter().enumerate() {
        if fields.new.is_empty() {
            return Err("settings-error-master-empty");
        }
        if !fields.new.same_as(&fields.again) {
            return Err("gallery-error-passwords-differ");
        }
        if !lockshot_vault::valid_label(&fields.label) {
            return Err("settings-error-label");
        }
        if entries[..index]
            .iter()
            .any(|other| other.new.same_as(&fields.new))
        {
            return Err("settings-error-master-repeated");
        }
    }
    Ok(())
}

fn change_keys(window: &GallerySettingsWindow) {
    if is_busy() {
        return;
    }
    let Some(root) = with_state(|state| state.root.clone()).flatten() else {
        return;
    };
    let Some(password) = with_open(|open| {
        let field = &mut open.fields[3];
        (!field.is_empty()).then(|| field.take())
    })
    .flatten() else {
        return;
    };
    window.set_security_length(0);
    let suite = chosen_suite(window);
    let progress_window = window.as_weak();
    on_worker(
        window,
        move |vault: &mut Unlocked| {
            let mut progress = |done: usize, total: usize| {
                let weak = progress_window.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(window) = weak.upgrade() else { return };
                    let mut args = FluentArgs::new();
                    args.set("done", done);
                    args.set("total", total);
                    say(
                        &window,
                        message("settings-security-progress", Some(&args)),
                        false,
                    );
                });
            };
            let changed = security::change_keys(vault, &password, suite, &mut progress);
            // Pinned here, right after the change, whatever happens to the window: the tray
            // program seals new captures only to the pinned key.
            let pinned = changed.as_ref().map(|pin| pin_key(&root, pin));
            (changed.map(drop), pinned.unwrap_or(true))
        },
        |window, (changed, pinned)| {
            refresh(window);
            match changed {
                Ok(()) if !pinned => {
                    say(window, message("settings-security-pin-failed", None), true);
                }
                Ok(()) => {
                    let mut args = FluentArgs::new();
                    args.set("algorithms", window.get_current_suite().to_string());
                    say(
                        window,
                        message("settings-security-done", Some(&args)),
                        false,
                    );
                }
                Err(failure) => {
                    let mut args = FluentArgs::new();
                    if let ChangeFailure::Unreadable(count) = failure {
                        args.set("count", count);
                    }
                    say(window, message(failure.message(), Some(&args)), true);
                }
            }
        },
    );
}

/// Pins the new key outside the gallery, as an unlock does; `false` when it could not.
fn pin_key(root: &std::path::Path, pin: &[u8; 32]) -> bool {
    let file = crate::app::settings_file();
    let saved = Catalog::load(&file).and_then(|mut catalog| {
        catalog.set_key(root, pin);
        catalog.save(&file)
    });
    if let Err(error) = &saved {
        tracing::warn!(%error, "could not pin the new key");
    }
    saved.is_ok()
}

/// Runs `work` on the open gallery on a worker thread, then `done` with its result on the
/// interface's thread, once the gallery is back where it lives.
fn on_worker<T: Send + 'static>(
    window: &GallerySettingsWindow,
    work: impl FnOnce(&mut Unlocked) -> T + Send + 'static,
    done: fn(&GallerySettingsWindow, T),
) {
    let Some(mut vault) = with_state(|state| state.vault.take()).flatten() else {
        return;
    };
    BUSY.set(true);
    // Working in the Settings is using the gallery: the idle time starts again, at the start
    // and at the end.
    crate::lock::used();
    window.set_busy(true);
    window.set_status(SharedString::new());
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let result = work(&mut vault);
        let _ = slint::invoke_from_event_loop(move || {
            with_state(|state| state.vault = Some(vault));
            BUSY.set(false);
            crate::lock::used();
            if let Some(window) = weak.upgrade() {
                window.set_busy(false);
                done(&window, result);
            }
            // A lock asked for meanwhile (idle time, suspend, the main window closed) waited
            // for the keys: it happens now, after the result was shown.
            crate::lock::settings_work_ended();
        });
    });
}
