//! Composition root of the gallery program: one instance, settings, theme and the window.

use std::path::PathBuf;

use lockshot_core::ports::instance::SingleInstance;
use lockshot_gallery::catalog::{self, Settings};
use lockshot_i18n::{Locale, Localizer};
use lockshot_platform_windows::WindowsInstance;
use lockshot_platform_windows::preferred_languages;
use slint::ComponentHandle;

use crate::ui::{GalleryWindow, Theme, ThemeChoice};

pub fn run() -> anyhow::Result<()> {
    init_logging();
    // A second start only brings the running gallery forward: there is one set of keys.
    let instances = WindowsInstance;
    let Some(_claim) = instances.claim(lockshot_gallery::PROGRAM) else {
        if !instances.focus_running(lockshot_gallery::PROGRAM) {
            tracing::warn!("another copy of the gallery is running but its window was not found");
        }
        return Ok(());
    };
    let settings = settings();
    let localizer = Localizer::new(locale())?;
    // The re-edit editor's plain winit window shares Slint's event loop.
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_custom_application_handler(crate::editor::Handler::new()?)
        .select()?;

    let window = GalleryWindow::new()?;
    crate::editor::set_gallery(&window);
    let theme = window.global::<Theme>();
    theme.set_choice(to_ui(settings.view.theme));
    let weak = window.as_weak();
    theme.on_choose(move |choice| {
        save_view(|view| view.theme = from_ui(choice));
        if let Some(window) = weak.upgrade() {
            window.global::<Theme>().set_choice(choice);
        }
        crate::viewer::set_theme(choice);
    });
    // Closing the main window ends the process, viewers included: that is locking.
    window.window().on_close_requested(|| {
        crate::lock::lock_now();
        slint::CloseRequestResponse::HideWindow
    });
    // Locks before the machine suspends, for as long as the program runs.
    let _suspend = crate::lock::watch_suspend();
    crate::start::install(
        &window,
        localizer,
        settings.galleries.start(),
        settings.view.thumbnail_size,
    );

    window.show()?;
    center_soon(&window, None);
    slint::run_event_loop()?;
    let _ = window.hide();
    Ok(())
}

/// Centers a shown window on the monitor `near` is on (or on its own) and gives it Lockshot's
/// icon, as soon as the system window exists: Slint creates it once the event loop runs, so
/// right after `show` there is nothing to move yet. Tries again for a short while.
pub fn center_soon<T: ComponentHandle + 'static>(
    window: &T,
    near: Option<slint::Weak<crate::ui::GalleryWindow>>,
) {
    center_later(window.as_weak(), near, 20);
}

fn center_later<T: ComponentHandle + 'static>(
    window: slint::Weak<T>,
    near: Option<slint::Weak<crate::ui::GalleryWindow>>,
    tries: u32,
) {
    slint::Timer::single_shot(std::time::Duration::from_millis(10), move || {
        let Some(shown) = window.upgrade() else {
            return;
        };
        let near_window = near.as_ref().and_then(|near| near.upgrade());
        let centered = center(
            shown.window(),
            near_window.as_ref().map(|near| near.window()),
        );
        if centered {
            set_icon(shown.window());
        } else if tries > 0 {
            center_later(window, near, tries - 1);
        }
    });
}

/// Lockshot's icon in the window's title bar and on its taskbar button.
fn set_icon(window: &slint::Window) {
    use slint::winit_030::WinitWindowAccessor;
    use slint::winit_030::winit::platform::windows::WindowExtWindows;
    use slint::winit_030::winit::window::Icon;
    let icon = |size: u32| {
        let image = lockshot_ui::icon::app_icon(size);
        Icon::from_rgba(image.pixels().to_vec(), size, size).ok()
    };
    window.with_winit_window(|own| {
        own.set_window_icon(icon(32));
        own.set_taskbar_icon(icon(64));
    });
}

/// Centers `window` on the monitor `near` is on (or its own); `false` while it has no system
/// window yet.
fn center(window: &slint::Window, near: Option<&slint::Window>) -> bool {
    use slint::winit_030::WinitWindowAccessor;
    use slint::winit_030::winit::dpi::PhysicalPosition;
    let monitor = near
        .and_then(|near| {
            near.with_winit_window(|near| near.current_monitor())
                .flatten()
        })
        .or_else(|| {
            window
                .with_winit_window(|own| own.current_monitor().or_else(|| own.primary_monitor()))
                .flatten()
        });
    let Some(monitor) = monitor else {
        return false;
    };
    window
        .with_winit_window(|own| {
            let (area, size) = (monitor.size(), own.outer_size());
            let position = monitor.position();
            let offset = |area: u32, size: u32| {
                i32::try_from((i64::from(area) - i64::from(size)).max(0) / 2).unwrap_or(0)
            };
            own.set_outer_position(PhysicalPosition::new(
                position.x.saturating_add(offset(area.width, size.width)),
                position.y.saturating_add(offset(area.height, size.height)),
            ));
        })
        .is_some()
}

// Release builds install no subscriber, so the crate is linked but never called.
#[cfg(not(debug_assertions))]
use tracing_subscriber as _;

/// Logs go to the console of debug builds only; release builds never write them anywhere.
fn init_logging() {
    #[cfg(debug_assertions)]
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .init();
}

/// `lockshot.toml` next to the executable, shared with `lockshot.exe` (portable use).
pub fn settings_file() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|executable| executable.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_default()
        .join(catalog::FILE)
}

/// The interface language: the one chosen in the Preferences, or the system's. Read at
/// start: a change shows from the next start.
pub fn locale() -> Locale {
    thread_local! {
        static LOCALE: Locale = settings().general.language.resolve(&preferred_languages());
    }
    LOCALE.with(|locale| *locale)
}

thread_local! {
    /// The settings as last read, with the file's modification time then.
    static SETTINGS: std::cell::RefCell<Option<(Option<std::time::SystemTime>, Settings)>> =
        const { std::cell::RefCell::new(None) };
}

/// The settings as they are in lockshot.toml now, read again only when the file changed, so
/// what the Preferences window saves applies to an open gallery. A file that cannot be read
/// keeps the last settings read (the defaults at first).
pub fn settings() -> Settings {
    let file = settings_file();
    let modified = std::fs::metadata(&file)
        .and_then(|metadata| metadata.modified())
        .ok();
    SETTINGS.with_borrow_mut(|cached| {
        if let Some((seen, settings)) = cached.as_ref()
            && *seen == modified
        {
            return settings.clone();
        }
        let settings = Settings::load(&file).unwrap_or_else(|error| {
            tracing::warn!(%error, "could not read the settings: keeping the last ones");
            cached
                .as_ref()
                .map(|(_, settings)| settings.clone())
                .unwrap_or_default()
        });
        *cached = Some((modified, settings.clone()));
        settings
    })
}

/// Changes the view settings in lockshot.toml, reading the file again so what `lockshot.exe`
/// changed meanwhile stays.
pub fn save_view(change: impl FnOnce(&mut catalog::ViewSettings)) {
    let file = settings_file();
    let saved = Settings::load(&file).and_then(|mut settings| {
        change(&mut settings.view);
        settings.save(&file)
    });
    if let Err(error) = saved {
        tracing::warn!(%error, "could not save the view settings");
    }
}

pub(crate) fn to_ui(choice: catalog::ThemeChoice) -> ThemeChoice {
    match choice {
        catalog::ThemeChoice::System => ThemeChoice::System,
        catalog::ThemeChoice::Light => ThemeChoice::Light,
        catalog::ThemeChoice::Dark => ThemeChoice::Dark,
    }
}

fn from_ui(choice: ThemeChoice) -> catalog::ThemeChoice {
    match choice {
        ThemeChoice::System => catalog::ThemeChoice::System,
        ThemeChoice::Light => catalog::ThemeChoice::Light,
        ThemeChoice::Dark => catalog::ThemeChoice::Dark,
    }
}
