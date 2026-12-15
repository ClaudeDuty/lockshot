//! The Preferences window: `lockshot-gallery.exe --preferences`.
//!
//! It is a single instance of its own, apart from the gallery's, and never touches a gallery's
//! keys: it opens without the password. Every change is saved to `lockshot.toml` at once,
//! reading the file again first so nothing another program changed is lost; `lockshot.exe`
//! notices the file changed and applies it (language, shortcuts), and an open gallery reads it
//! where it uses it (lock time, clipboard). Starting with Windows lives in the registry.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use lockshot_core::ports::autostart::Autostart;
use lockshot_core::ports::clock::Clock;
use lockshot_core::ports::instance::SingleInstance;
use lockshot_gallery::catalog::Settings;
use lockshot_gallery::export;
use lockshot_gallery::preferences::{
    DEFAULT_CAPTURE_SHORTCUT, LOCK_MINUTES, LanguageChoice, Modifiers, Recorded, record_shortcut,
    shortcut_text,
};
use lockshot_i18n::{FluentArgs, Locale, Localizer};
use lockshot_platform_windows::{
    WindowsAutostart, WindowsClock, WindowsInstance, preferred_languages, valid_shortcut,
};
use slint::platform::Key;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::ui::{PreferencesWindow, PrefsShortcut, PrefsSwitch, PrefsTexts, Theme};

/// The command-line argument that opens the Preferences instead of the gallery.
pub const ARGUMENT: &str = "--preferences";
/// The Preferences' single-instance name.
const PROGRAM: &str = "Preferences";
/// The tray program, next to this one: the one that starts with Windows.
const TRAY_EXECUTABLE: &str = "lockshot.exe";

struct Prefs {
    localizer: Localizer,
    autostart: WindowsAutostart,
}

type Shared = Rc<RefCell<Prefs>>;

pub fn run() -> anyhow::Result<()> {
    let instances = WindowsInstance;
    let Some(_claim) = instances.claim(PROGRAM) else {
        if !instances.focus_running(PROGRAM) {
            tracing::warn!("the Preferences are open but their window was not found");
        }
        return Ok(());
    };
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;
    let window = PreferencesWindow::new()?;
    let settings = crate::app::settings();
    window
        .global::<Theme>()
        .set_choice(crate::app::to_ui(settings.view.theme));
    let program = std::env::current_exe()
        .map(|program| program.with_file_name(TRAY_EXECUTABLE))
        .unwrap_or_else(|_| PathBuf::from(TRAY_EXECUTABLE));
    let prefs: Shared = Rc::new(RefCell::new(Prefs {
        localizer: Localizer::new(locale(&settings))?,
        autostart: WindowsAutostart::for_program(&program),
    }));
    show(&window, &prefs.borrow(), &settings);
    connect(&window, &prefs);
    window.show()?;
    crate::app::center_soon(&window, None);
    slint::run_event_loop()?;
    let _ = window.hide();
    Ok(())
}

fn locale(settings: &Settings) -> Locale {
    settings.general.language.resolve(&preferred_languages())
}

/// Fills every text and value from the settings, in the Preferences' language.
fn show(window: &PreferencesWindow, prefs: &Prefs, settings: &Settings) {
    let l = &prefs.localizer;
    let text = |id: &str| SharedString::from(l.message(id, None));
    let texts = window.global::<PrefsTexts>();
    texts.set_window_title(text("prefs-window-title"));
    texts.set_page_general(text("prefs-page-general"));
    texts.set_page_capture(text("prefs-page-capture"));
    texts.set_page_gallery(text("prefs-page-gallery"));
    texts.set_language(text("prefs-language"));
    texts.set_language_note(text("prefs-language-note"));
    texts.set_autostart(text("prefs-autostart"));
    texts.set_wheel(text("prefs-wheel"));
    texts.set_capture_shortcut(text("prefs-capture-shortcut"));
    texts.set_gallery_shortcut(text("prefs-gallery-shortcut"));
    texts.set_shortcut_hint(text("prefs-shortcut-hint"));
    texts.set_shortcut_recording(text("prefs-shortcut-recording"));
    texts.set_shortcut_print_screen(text("prefs-shortcut-print-screen"));
    texts.set_shortcut_off(text("prefs-shortcut-off"));
    texts.set_store_on_copy(text("prefs-store-on-copy"));
    texts.set_store_on_save(text("prefs-store-on-save"));
    texts.set_full_screen(text("prefs-full-screen"));
    texts.set_full_screen_note(text("prefs-full-screen-note"));
    texts.set_private_clipboard(text("prefs-private-clipboard"));
    texts.set_file_name(text("prefs-file-name"));
    texts.set_file_name_note(text("prefs-file-name-note"));
    texts.set_lock(text("prefs-lock"));
    texts.set_lock_note(text("prefs-lock-note"));
    texts.set_close(text("prefs-close"));

    let mut languages = vec![text("prefs-language-system")];
    languages.extend(
        Locale::ALL
            .iter()
            .map(|locale| text(&format!("prefs-language-{}", locale.tag()))),
    );
    window.set_languages(model(languages));
    window.set_language_index(match settings.general.language {
        LanguageChoice::System => 0,
        LanguageChoice::Fixed(locale) => Locale::ALL
            .iter()
            .position(|known| *known == locale)
            .map_or(0, |index| index as i32 + 1),
    });
    window.set_autostart(prefs.autostart.enabled());
    window.set_wheel_down_grows(settings.overlay.wheel_down_grows);

    let capture = &settings.capture;
    window.set_capture_shortcut(shortcut_text(&capture.shortcut).into());
    window.set_gallery_shortcut(gallery_shortcut(l, settings));
    window.set_store_on_copy(capture.store_on_copy);
    window.set_store_on_save(capture.store_on_save);
    window.set_keep_full_screen(capture.keep_full_screen);
    window.set_private_clipboard(capture.private_clipboard);
    window.set_file_name(capture.file_name.clone().into());
    window.set_file_name_example(example(l, &capture.file_name));

    let lock_options = LOCK_MINUTES
        .iter()
        .map(|&minutes| {
            let mut args = FluentArgs::new();
            args.set("minutes", minutes);
            SharedString::from(l.message("prefs-lock-minutes", Some(&args)))
        })
        .collect();
    window.set_lock_options(model(lock_options));
    let minutes = settings.gallery.lock_minutes();
    window.set_lock_index(
        LOCK_MINUTES
            .iter()
            .position(|&choice| choice == minutes)
            .unwrap_or(0) as i32,
    );
}

fn model(items: Vec<SharedString>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(items))
}

fn gallery_shortcut(localizer: &Localizer, settings: &Settings) -> SharedString {
    match &settings.gallery.shortcut {
        Some(shortcut) => shortcut_text(shortcut).into(),
        None => localizer.message("prefs-shortcut-none", None).into(),
    }
}

/// The file name the pattern gives a capture taken now.
fn example(localizer: &Localizer, pattern: &str) -> SharedString {
    let name = export::file_name(pattern, WindowsClock.now(), Some(1));
    let mut args = FluentArgs::new();
    args.set("name", name);
    localizer
        .message("prefs-file-name-example", Some(&args))
        .into()
}

/// Changes the settings in `lockshot.toml`, read again first. Returns them as saved, or shows
/// that saving failed.
fn save(
    window: &PreferencesWindow,
    prefs: &Prefs,
    change: impl FnOnce(&mut Settings),
) -> Option<Settings> {
    let file = crate::app::settings_file();
    let saved = Settings::load(&file).and_then(|mut settings| {
        change(&mut settings);
        settings.save(&file).map(|()| settings)
    });
    match saved {
        Ok(settings) => {
            window.set_error(SharedString::new());
            Some(settings)
        }
        Err(error) => {
            tracing::warn!(%error, "could not save the preferences");
            window.set_error(prefs.localizer.message("prefs-error-save", None).into());
            None
        }
    }
}

fn connect(window: &PreferencesWindow, prefs: &Shared) {
    let (weak, shared) = (window.as_weak(), prefs.clone());
    window.on_language_chosen(move |index| {
        let Some(window) = weak.upgrade() else { return };
        let choice = usize::try_from(index - 1)
            .ok()
            .and_then(|index| Locale::ALL.get(index).copied())
            .map_or(LanguageChoice::System, LanguageChoice::Fixed);
        let saved = save(&window, &shared.borrow(), |settings| {
            settings.general.language = choice;
        });
        if let Some(settings) = saved {
            // The Preferences change language at once; the gallery at its next start.
            match Localizer::new(locale(&settings)) {
                Ok(localizer) => shared.borrow_mut().localizer = localizer,
                Err(error) => tracing::warn!(%error, "could not load the new language"),
            }
            show(&window, &shared.borrow(), &settings);
        }
    });

    let (weak, shared) = (window.as_weak(), prefs.clone());
    window.on_switched(move |switch, on| {
        let Some(window) = weak.upgrade() else { return };
        let prefs = shared.borrow();
        if switch == PrefsSwitch::Autostart {
            if let Err(error) = prefs.autostart.set_enabled(on) {
                tracing::warn!(%error, "could not change the start-up entry");
                window.set_error(
                    prefs
                        .localizer
                        .message("prefs-error-autostart", None)
                        .into(),
                );
            }
            window.set_autostart(prefs.autostart.enabled());
            return;
        }
        let saved = save(&window, &prefs, |settings| {
            let capture = &mut settings.capture;
            match switch {
                PrefsSwitch::Autostart => {}
                PrefsSwitch::Wheel => settings.overlay.wheel_down_grows = on,
                PrefsSwitch::StoreOnCopy => capture.store_on_copy = on,
                PrefsSwitch::StoreOnSave => capture.store_on_save = on,
                PrefsSwitch::FullScreen => capture.keep_full_screen = on,
                PrefsSwitch::PrivateClipboard => capture.private_clipboard = on,
            }
        });
        if let Some(settings) = saved {
            show(&window, &prefs, &settings);
        }
    });

    let (weak, shared) = (window.as_weak(), prefs.clone());
    window.on_shortcut_pressed(move |which, text, ctrl, alt, shift, win| {
        let Some(window) = weak.upgrade() else { return };
        let modifiers = Modifiers {
            ctrl,
            alt,
            shift,
            win,
        };
        let prefs = shared.borrow();
        let refuse = |id: &str| window.set_shortcut_error(prefs.localizer.message(id, None).into());
        let shortcut = match record_shortcut(&key_name(&text), modifiers) {
            Recorded::Waiting => return,
            Recorded::NeedsModifier => return refuse("prefs-shortcut-needs-modifier"),
            Recorded::Unsupported => return refuse("prefs-shortcut-invalid"),
            Recorded::Shortcut(shortcut) if !valid_shortcut(&shortcut) => {
                return refuse("prefs-shortcut-invalid");
            }
            Recorded::Shortcut(shortcut) => shortcut,
        };
        set_shortcut(&window, &prefs, which, Some(shortcut));
    });

    let (weak, shared) = (window.as_weak(), prefs.clone());
    window.on_shortcut_reset(move |which| {
        let Some(window) = weak.upgrade() else { return };
        let shortcut = match which {
            PrefsShortcut::Capture => Some(DEFAULT_CAPTURE_SHORTCUT.to_owned()),
            PrefsShortcut::Gallery => None,
        };
        set_shortcut(&window, &shared.borrow(), which, shortcut);
    });

    let (weak, shared) = (window.as_weak(), prefs.clone());
    window.on_file_name_edited(move |pattern| {
        let Some(window) = weak.upgrade() else { return };
        let prefs = shared.borrow();
        let pattern = pattern.to_string();
        window.set_file_name_example(example(&prefs.localizer, &pattern));
        save(&window, &prefs, |settings| {
            settings.capture.file_name = pattern
        });
    });

    let (weak, shared) = (window.as_weak(), prefs.clone());
    window.on_lock_chosen(move |index| {
        let Some(window) = weak.upgrade() else { return };
        let Some(&minutes) = usize::try_from(index)
            .ok()
            .and_then(|index| LOCK_MINUTES.get(index))
        else {
            return;
        };
        let prefs = shared.borrow();
        if let Some(settings) = save(&window, &prefs, |settings| {
            settings.gallery.lock_minutes = minutes;
        }) {
            show(&window, &prefs, &settings);
        }
    });

    window.on_close_requested(|| {
        let _ = slint::quit_event_loop();
    });
}

/// Saves a new capture or gallery shortcut (`None` turns the gallery's off), unless the other
/// one already uses it.
fn set_shortcut(
    window: &PreferencesWindow,
    prefs: &Prefs,
    which: PrefsShortcut,
    shortcut: Option<String>,
) {
    let current = crate::app::settings();
    let other = match which {
        PrefsShortcut::Capture => current.gallery.shortcut.clone(),
        PrefsShortcut::Gallery => Some(current.capture.shortcut.clone()),
    };
    if shortcut.is_some()
        && shortcut.as_deref().map(str::to_lowercase) == other.map(|o| o.to_lowercase())
    {
        window.set_shortcut_error(prefs.localizer.message("prefs-shortcut-same", None).into());
        return;
    }
    let saved = save(window, prefs, |settings| match which {
        PrefsShortcut::Capture => {
            settings.capture.shortcut =
                shortcut.unwrap_or_else(|| DEFAULT_CAPTURE_SHORTCUT.to_owned());
        }
        PrefsShortcut::Gallery => settings.gallery.shortcut = shortcut,
    });
    if let Some(settings) = saved {
        window.set_shortcut_error(SharedString::new());
        window.set_recording_capture(false);
        window.set_recording_gallery(false);
        show(window, prefs, &settings);
    }
}

/// The name of a key Slint reports as a private-use character (`F5`, `Home`…), the character a
/// key typed otherwise, and nothing for a modifier pressed alone.
fn key_name(text: &str) -> String {
    const MODIFIERS: [Key; 8] = [
        Key::Shift,
        Key::ShiftR,
        Key::Control,
        Key::ControlR,
        Key::Alt,
        Key::AltGr,
        Key::Meta,
        Key::MetaR,
    ];
    const NAMED: [(Key, &str); 38] = [
        (Key::F1, "F1"),
        (Key::F2, "F2"),
        (Key::F3, "F3"),
        (Key::F4, "F4"),
        (Key::F5, "F5"),
        (Key::F6, "F6"),
        (Key::F7, "F7"),
        (Key::F8, "F8"),
        (Key::F9, "F9"),
        (Key::F10, "F10"),
        (Key::F11, "F11"),
        (Key::F12, "F12"),
        (Key::F13, "F13"),
        (Key::F14, "F14"),
        (Key::F15, "F15"),
        (Key::F16, "F16"),
        (Key::F17, "F17"),
        (Key::F18, "F18"),
        (Key::F19, "F19"),
        (Key::F20, "F20"),
        (Key::F21, "F21"),
        (Key::F22, "F22"),
        (Key::F23, "F23"),
        (Key::F24, "F24"),
        (Key::Insert, "Insert"),
        (Key::Delete, "Delete"),
        (Key::Home, "Home"),
        (Key::End, "End"),
        (Key::PageUp, "PageUp"),
        (Key::PageDown, "PageDown"),
        (Key::UpArrow, "ArrowUp"),
        (Key::DownArrow, "ArrowDown"),
        (Key::LeftArrow, "ArrowLeft"),
        (Key::RightArrow, "ArrowRight"),
        (Key::Backspace, "Backspace"),
        (Key::Pause, "Pause"),
        (Key::ScrollLock, "ScrollLock"),
        (Key::SysReq, "PrintScreen"),
    ];
    let is = |key: Key| SharedString::from(key).as_str() == text;
    if MODIFIERS.into_iter().any(is) {
        return String::new();
    }
    NAMED
        .into_iter()
        .find(|(key, _)| is(*key))
        .map_or_else(|| text.to_owned(), |(_, name)| name.to_owned())
}
