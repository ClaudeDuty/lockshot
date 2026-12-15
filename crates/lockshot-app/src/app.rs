//! The event loop and the components it drives.
//!
//! States: idle in the tray, or capturing with the overlay open. Capturing starts from the Print
//! Screen hotkey or the tray's Capture item and ends when an action closes the overlay; a kept
//! capture is sealed to the active gallery's public key. The gallery is a program of
//! its own, `lockshot-gallery.exe`: the tray starts it or brings it forward, and closing
//! it is locking. This program never holds a gallery's keys.

use std::path::{Path, PathBuf};

use lockshot_core::ports::capture::ScreenCapturer;
use lockshot_core::ports::dialog::Dialogs;
use lockshot_core::ports::hotkey::HotkeyError;
use lockshot_core::ports::instance::SingleInstance;
use lockshot_core::ports::tray::{Tray, TrayCommand, TrayConfig, TrayItem};
use lockshot_gallery::PROGRAM as GALLERY_PROGRAM;
use lockshot_gallery::preferences::{DEFAULT_CAPTURE_SHORTCUT, shortcut_text};
use lockshot_i18n::Localizer;
use lockshot_platform_windows::{
    GdiCapturer, WindowsClipboard, WindowsClock, WindowsDialogs, WindowsHotkeys, WindowsInstance,
    WindowsSaver, WindowsTray, is_print_screen, preferred_languages,
    print_screen_opens_snipping_tool, set_window_animation, valid_shortcut,
};
use lockshot_ui::overlay::{FinishedCapture, Overlay, OverlayOutcome, Services, monitor_areas};
use lockshot_ui::text::TextRenderer;
use lockshot_vault::{PlainCapture, VaultError};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::platform::windows::WindowAttributesExtWindows;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

/// The gallery program, next to this one.
const GALLERY_EXECUTABLE: &str = "lockshot-gallery.exe";
/// The gallery program shows the Preferences window when started with this argument, as a
/// single instance of this name.
const PREFERENCES_ARGUMENT: &str = "--preferences";
const PREFERENCES_PROGRAM: &str = "Preferences";
/// Size, in pixels, of the icon handed to the tray; Windows scales it down as needed.
const TRAY_ICON_SIZE: u32 = 32;
/// This program's single-instance name.
const PROGRAM: &str = "Tray";
/// How many times a capture is sealed when the gallery's key changed meanwhile or its index was
/// busy, and the wait in between (the index itself waits up to 5 s for a writer).
const SEAL_ATTEMPTS: u32 = 4;
const SEAL_WAIT: std::time::Duration = std::time::Duration::from_millis(750);
/// How often `lockshot.toml` is checked for changes the Preferences window saved.
const SETTINGS_CHECK: std::time::Duration = std::time::Duration::from_secs(2);
/// Every message the components send to the event loop.
pub enum AppEvent {
    Tray(TrayCommand),
    CaptureRequested,
    /// The gallery shortcut was pressed.
    GalleryRequested,
    /// A copied or saved capture, compressed on a worker thread and ready to be sealed.
    CapturePrepared(Box<(PathBuf, PlainCapture)>),
    /// A capture was not stored: the gallery's public key is not the pinned one.
    KeyChanged,
    /// A capture could not be stored for another reason.
    NotStored,
}

pub fn run() -> anyhow::Result<()> {
    init_logging();
    tracing::debug!(sqlite = lockshot_store::sqlite_version(), "starting");
    // One tray per session: a second start leaves the running copy alone.
    let Some(_claim) = WindowsInstance.claim(PROGRAM) else {
        tracing::debug!("already running");
        return Ok(());
    };

    // A copy that was moved keeps starting with Windows from its new folder.
    if let Ok(program) = std::env::current_exe() {
        lockshot_platform_windows::WindowsAutostart::for_program(&program).follow_program();
    }
    let settings_seen = modified(&catalog_file());
    let settings =
        lockshot_gallery::catalog::Settings::load(&catalog_file()).unwrap_or_else(|error| {
            tracing::warn!(%error, "could not read the settings: using the defaults");
            Default::default()
        });
    let event_loop = EventLoop::<AppEvent>::with_user_event().build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        proxy: event_loop.create_proxy(),
        localizer: Localizer::new(settings.general.language.resolve(&preferred_languages()))?,
        text: TextRenderer::new(),
        dialogs: WindowsDialogs,
        capturer: GdiCapturer,
        clipboard: WindowsClipboard,
        saver: WindowsSaver,
        clock: WindowsClock,
        tray: None,
        hotkeys: None,
        overlay: None,
        settings,
        settings_seen,
        next_settings_check: std::time::Instant::now() + SETTINGS_CHECK,
        saving: Vec::new(),
        tray_galleries: Vec::new(),
        failure: None,
    };
    event_loop.run_app(&mut app)?;
    match app.failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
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

struct App {
    proxy: EventLoopProxy<AppEvent>,
    localizer: Localizer,
    text: TextRenderer,
    dialogs: WindowsDialogs,
    capturer: GdiCapturer,
    clipboard: WindowsClipboard,
    saver: WindowsSaver,
    clock: WindowsClock,
    tray: Option<Box<dyn Tray>>,
    hotkeys: Option<WindowsHotkeys>,
    overlay: Option<Overlay>,
    /// The preferences from `lockshot.toml`.
    settings: lockshot_gallery::catalog::Settings,
    /// When `lockshot.toml` was last read, to notice changes.
    settings_seen: Option<std::time::SystemTime>,
    next_settings_check: std::time::Instant,
    /// The galleries in the tray menu, in its order, for `SelectGallery`.
    tray_galleries: Vec<std::path::PathBuf>,
    /// Captures being encrypted and stored; waited for before exiting.
    saving: Vec<std::thread::JoinHandle<()>>,
    /// The error that stopped the event loop, returned from `run`.
    failure: Option<anyhow::Error>,
}

impl App {
    /// The tray menu, with the galleries known right now.
    fn tray_items(&mut self) -> Vec<TrayItem> {
        let entries = load_catalog().entries();
        self.tray_galleries = entries.iter().map(|entry| entry.path.clone()).collect();
        let galleries = if entries.is_empty() {
            vec![TrayItem::Note {
                label: self.localizer.message("tray-no-gallery", None),
            }]
        } else {
            entries
                .into_iter()
                .enumerate()
                .map(|(index, entry)| TrayItem::Toggle {
                    command: TrayCommand::SelectGallery(index),
                    label: entry.name,
                    checked: entry.active,
                })
                .collect()
        };
        let item = |command, message| TrayItem::Command {
            command,
            label: self.localizer.message(message, None),
        };
        vec![
            item(TrayCommand::Capture, "tray-capture"),
            item(TrayCommand::Gallery, "tray-gallery"),
            TrayItem::Submenu {
                label: self.localizer.message("tray-galleries", None),
                items: galleries,
            },
            item(TrayCommand::Preferences, "tray-preferences"),
            TrayItem::Separator,
            item(TrayCommand::Exit, "tray-exit"),
        ]
    }

    /// Rebuilds the tray menu, so it shows the galleries as they are now.
    fn refresh_tray(&mut self) {
        let items = self.tray_items();
        if let Some(tray) = &mut self.tray
            && let Err(error) = tray.set_items(items)
        {
            tracing::warn!(%error, "could not update the tray menu");
        }
    }

    fn create_tray(&mut self) -> anyhow::Result<Box<dyn Tray>> {
        let config = TrayConfig {
            tooltip: self.localizer.message("tray-tooltip", None),
            icon: lockshot_ui::icon::app_icon(TRAY_ICON_SIZE),
            items: self.tray_items(),
        };
        let proxy = self.proxy.clone();
        let tray = WindowsTray::new(config, move |command| {
            // Fails only when the event loop is already gone, so there is nobody left to tell.
            let _ = proxy.send_event(AppEvent::Tray(command));
        })?;
        Ok(Box::new(tray))
    }

    /// Registers the capture shortcut and the gallery's, and warns about any that
    /// cannot be used.
    fn register_hotkeys(&mut self) {
        let hotkeys = match self.hotkeys.take() {
            Some(mut hotkeys) => {
                hotkeys.clear();
                Ok(hotkeys)
            }
            None => WindowsHotkeys::new(),
        };
        let mut hotkeys = match hotkeys {
            Ok(hotkeys) => hotkeys,
            Err(error) => {
                tracing::warn!(%error, "no global shortcuts");
                return;
            }
        };
        let mut problems = Vec::new();
        let mut capture = self.settings.capture.shortcut.clone();
        if !valid_shortcut(&capture) {
            problems.push(("hotkey-shortcut-title", "hotkey-capture-invalid", capture));
            capture = DEFAULT_CAPTURE_SHORTCUT.to_owned();
        }
        let proxy = self.proxy.clone();
        let registered = hotkeys.register(&capture, move || {
            let _ = proxy.send_event(AppEvent::CaptureRequested);
        });
        let print_screen = is_print_screen(&capture);
        match registered {
            Ok(()) if print_screen && print_screen_opens_snipping_tool() => {
                problems.push(("hotkey-warning-title", "hotkey-snipping-tool", capture));
            }
            Ok(()) => {}
            Err(error) => {
                tracing::warn!(%error, "could not register the capture shortcut");
                problems.push(if print_screen {
                    ("hotkey-warning-title", "hotkey-taken", capture)
                } else {
                    ("hotkey-shortcut-title", "hotkey-capture-taken", capture)
                });
            }
        }
        if let Some(gallery) = self.settings.gallery.shortcut.clone() {
            let proxy = self.proxy.clone();
            match hotkeys.register(&gallery, move || {
                let _ = proxy.send_event(AppEvent::GalleryRequested);
            }) {
                Ok(()) => {}
                Err(HotkeyError::Invalid) => {
                    problems.push(("hotkey-shortcut-title", "hotkey-gallery-invalid", gallery));
                }
                Err(error) => {
                    tracing::warn!(%error, "could not register the gallery shortcut");
                    problems.push(("hotkey-shortcut-title", "hotkey-gallery-taken", gallery));
                }
            }
        }
        self.hotkeys = Some(hotkeys);
        for (title, message, shortcut) in problems {
            let mut args = lockshot_i18n::FluentArgs::new();
            args.set("shortcut", shortcut_text(&shortcut));
            self.dialogs.warn(
                &self.localizer.message(title, None),
                &self.localizer.message(message, Some(&args)),
            );
        }
    }

    /// Applies `lockshot.toml` again when it changed (the Preferences window saves it): the
    /// language, the shortcuts and the tray menu; the other preferences are read where used.
    fn reload_settings(&mut self) {
        let file = catalog_file();
        let modified = modified(&file);
        if modified == self.settings_seen {
            return;
        }
        self.settings_seen = modified;
        let settings = match lockshot_gallery::catalog::Settings::load(&file) {
            Ok(settings) => settings,
            Err(error) => {
                tracing::warn!(%error, "could not read the changed settings: keeping the last ones");
                return;
            }
        };
        let old = std::mem::replace(&mut self.settings, settings);
        if old.general.language != self.settings.general.language {
            let locale = self
                .settings
                .general
                .language
                .resolve(&preferred_languages());
            match Localizer::new(locale) {
                Ok(localizer) => self.localizer = localizer,
                Err(error) => tracing::warn!(%error, "could not load the new language"),
            }
            if let Some(tray) = &mut self.tray
                && let Err(error) = tray.set_tooltip(&self.localizer.message("tray-tooltip", None))
            {
                tracing::warn!(%error, "could not update the tray tooltip");
            }
        }
        if old.capture.shortcut != self.settings.capture.shortcut
            || old.gallery.shortcut != self.settings.gallery.shortcut
        {
            self.register_hotkeys();
        }
        self.refresh_tray();
    }

    /// Whether the action that closed the overlay keeps the capture in the gallery. Actions other than copy and save always do.
    fn stores(&self, action: &str) -> bool {
        match action {
            lockshot_actions::COPY => self.settings.capture.store_on_copy,
            lockshot_actions::SAVE => self.settings.capture.store_on_save,
            _ => true,
        }
    }

    /// Freezes the screen and opens the overlay.
    fn start_capture(&mut self, event_loop: &ActiveEventLoop) {
        if self.overlay.is_some() {
            return;
        }
        let screenshot = match self.capturer.capture() {
            Ok(screenshot) => screenshot,
            Err(error) => {
                tracing::warn!(%error, "capture failed");
                self.warn_capture_failed();
                return;
            }
        };
        let attributes =
            Overlay::window_attributes(&screenshot, self.localizer.message("overlay-title", None))
                .with_skip_taskbar(true);
        let window = match event_loop.create_window(attributes) {
            Ok(window) => window,
            Err(error) => {
                tracing::warn!(%error, "could not create the overlay window");
                self.warn_capture_failed();
                return;
            }
        };
        // The overlay appears and goes at once.
        disable_animation(&window);
        let monitors = monitor_areas(event_loop, screenshot.origin);
        match Overlay::new(
            window,
            screenshot,
            monitors,
            lockshot_actions::registry(),
            self.settings.capture.private_clipboard,
            self.settings.overlay.wheel_down_grows,
        ) {
            Ok(overlay) => self.overlay = Some(overlay),
            Err(error) => {
                tracing::warn!(%error, "could not draw the overlay");
                self.warn_capture_failed();
            }
        }
    }

    /// Stores a copied or saved capture without the password: it is
    /// compressed on a worker thread, then sealed by [`App::seal_capture`]. Skipped while no
    /// gallery exists next to the executable.
    fn store_in_gallery(
        &mut self,
        capture: FinishedCapture,
        picture: Option<lockshot_core::image::RgbaImage>,
        asked: bool,
    ) {
        let catalog = load_catalog();
        let Some(root) = catalog.active().map(Path::to_path_buf) else {
            tracing::debug!("no active gallery: the capture is not stored");
            // Saving to the gallery was what the user asked for: say why nothing happened.
            if asked
                && self.dialogs.ask(
                    &self.localizer.message("tray-tooltip", None),
                    &self.localizer.message("gallery-none-to-store", None),
                )
            {
                self.open_gallery();
            }
            return;
        };
        if !lockshot_store::Store::exists(&root) {
            tracing::warn!("the active gallery cannot be found: the capture is not stored");
            let name = catalog
                .entries()
                .into_iter()
                .find(|entry| entry.active)
                .map(|entry| entry.name)
                .unwrap_or_default();
            self.offer_missing_gallery(&name);
            return;
        }
        let proxy = self.proxy.clone();
        let keep_full_screen = self.settings.capture.keep_full_screen;
        self.spawn(move || {
            let new = lockshot_gallery::NewCapture {
                frozen: &capture.frozen,
                origin: capture.origin,
                monitors: capture.monitors,
                selection: capture.selection,
                annotations: capture.annotations,
                keep_full_screen,
            };
            match lockshot_gallery::prepare_showing(&new, picture.as_ref(), lockshot_gallery::now())
            {
                Ok(plain) => {
                    let _ = proxy.send_event(AppEvent::CapturePrepared(Box::new((root, plain))));
                }
                Err(error) => tracing::warn!(%error, "the capture could not be prepared"),
            }
        });
    }

    /// Seals a prepared capture with the gallery's public key alone, on a worker thread. An open
    /// gallery program notices it in the index and takes it in.
    fn seal_capture(&mut self, root: PathBuf, plain: PlainCapture) {
        let proxy = self.proxy.clone();
        self.spawn(move || {
            // Sealed only to the key seen at the last unlock, when there was one. A key change
            // pins the new key right after it commits: a capture caught in between
            // waits for the new pin and is sealed again, as is one that found the index busy
            // with the change, or lockshot.toml being rewritten (an unreadable file is not
            // "no pin").
            let mut attempts = 0;
            let sealed = loop {
                attempts += 1;
                let retry = attempts < SEAL_ATTEMPTS;
                let Ok(catalog) = lockshot_gallery::catalog::Catalog::load(&catalog_file()) else {
                    if retry {
                        std::thread::sleep(SEAL_WAIT);
                        continue;
                    }
                    break Err(None);
                };
                let pin = catalog.key(&root);
                let sealed = lockshot_vault::Sealer::open_pinned(&root, pin.as_ref())
                    .and_then(|mut sealer| sealer.seal(&plain));
                match sealed {
                    Err(error)
                        if retry
                            && (matches!(error, VaultError::KeyChanged) || error.is_busy()) =>
                    {
                        std::thread::sleep(SEAL_WAIT);
                    }
                    sealed => break sealed.map_err(Some),
                }
            };
            match sealed {
                Ok(_) => tracing::debug!("capture stored in the gallery"),
                Err(Some(VaultError::KeyChanged)) => {
                    tracing::warn!("the gallery's key changed: the capture is not stored");
                    let _ = proxy.send_event(AppEvent::KeyChanged);
                }
                Err(error) => {
                    if let Some(error) = error {
                        tracing::warn!(%error, "the capture could not be stored");
                    }
                    let _ = proxy.send_event(AppEvent::NotStored);
                }
            }
        });
    }

    /// Says that the active gallery was not found, and opens the gallery program, where it can
    /// be found again or created anew, if the user wants.
    fn offer_missing_gallery(&mut self, name: &str) {
        let mut args = lockshot_i18n::FluentArgs::new();
        args.set("name", name);
        let open = self.dialogs.ask(
            &self.localizer.message("tray-tooltip", None),
            &self
                .localizer
                .message("gallery-missing-capture", Some(&args)),
        );
        if open {
            self.open_gallery();
        }
    }

    /// Runs `work` on a thread that exiting waits for, so nothing is left half-written.
    fn spawn(&mut self, work: impl FnOnce() + Send + 'static) {
        self.saving.retain(|worker| !worker.is_finished());
        self.saving.push(std::thread::spawn(work));
    }

    /// Brings the gallery program forward, or starts it from this program's folder. It
    /// opens on the active gallery, locked, or on the creation of a first gallery.
    fn open_gallery(&mut self) {
        if WindowsInstance.focus_running(GALLERY_PROGRAM) {
            return;
        }
        let started = std::env::current_exe()
            .map(|program| program.with_file_name(GALLERY_EXECUTABLE))
            .and_then(|gallery| std::process::Command::new(gallery).spawn());
        if let Err(error) = started {
            tracing::warn!(%error, "the gallery program could not be started");
            self.warn("gallery-open-failed");
        }
    }

    /// Brings the Preferences window forward, or opens it: the gallery program, started
    /// with the argument that shows it instead of a gallery.
    fn open_preferences(&mut self) {
        if WindowsInstance.focus_running(PREFERENCES_PROGRAM) {
            return;
        }
        let started = std::env::current_exe()
            .map(|program| program.with_file_name(GALLERY_EXECUTABLE))
            .and_then(|gallery| {
                std::process::Command::new(gallery)
                    .arg(PREFERENCES_ARGUMENT)
                    .spawn()
            });
        if let Err(error) = started {
            tracing::warn!(%error, "the Preferences could not be opened");
            self.warn("prefs-open-failed");
        }
    }

    fn warn(&self, message: &str) {
        self.dialogs.warn(
            &self.localizer.message("tray-tooltip", None),
            &self.localizer.message(message, None),
        );
    }

    fn warn_capture_failed(&self) {
        self.warn("capture-failed");
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if cause != StartCause::Init {
            return;
        }
        match self.create_tray() {
            Ok(tray) => self.tray = Some(tray),
            Err(error) => {
                self.failure = Some(error);
                event_loop.exit();
                return;
            }
        }
        self.register_hotkeys();
    }

    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

    /// Checks `lockshot.toml` every [`SETTINGS_CHECK`] while idle.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = std::time::Instant::now();
        if self.next_settings_check <= now {
            self.reload_settings();
            self.next_settings_check = now + SETTINGS_CHECK;
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_settings_check));
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(overlay) = self
            .overlay
            .as_mut()
            .filter(|overlay| overlay.window_id() == id)
        else {
            return;
        };
        if event == WindowEvent::RedrawRequested {
            overlay.draw(&mut self.text, &self.localizer);
            return;
        }
        let pattern = &self.settings.capture.file_name;
        let store_on_save = self.settings.capture.store_on_save;
        // Called only when Save asks for a name; counting opens the gallery's index.
        let file_name = |taken| {
            let number = pattern
                .contains("{number}")
                .then(|| next_number(store_on_save))
                .flatten();
            lockshot_gallery::export::file_name(pattern, taken, number)
        };
        let services = Services {
            clipboard: &mut self.clipboard,
            text: &mut self.text,
            localizer: &self.localizer,
            saver: &mut self.saver,
            clock: &self.clock,
            file_name: &file_name,
        };
        match overlay.handle_event(event, services) {
            OverlayOutcome::Continue => {}
            // Dropping the overlay frees the frozen screen; a kept capture goes to the gallery.
            OverlayOutcome::Close { kept_by } => {
                let overlay = self.overlay.take();
                let keep = kept_by.is_some_and(|action| self.stores(action));
                if keep && let Some(mut overlay) = overlay {
                    // The gallery's thumbnail shows the capture as it was copied; drawing it
                    // must not hold the overlay on screen.
                    overlay.hide();
                    let picture = overlay.final_image(&mut self.text);
                    if let Some(capture) = overlay.into_capture() {
                        let asked = kept_by == Some(lockshot_actions::STORE);
                        self.store_in_gallery(capture, picture, asked);
                    }
                }
            }
            // Only re-editing stores a scene; the capture overlay has no such action.
            OverlayOutcome::Store { .. } => {}
            OverlayOutcome::Failed(error) => {
                tracing::warn!(%error, "action failed");
                self.dialogs.warn(
                    &self.localizer.message("tray-tooltip", None),
                    &self.localizer.message("action-failed", None),
                );
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::Tray(TrayCommand::Preferences) => self.open_preferences(),
            AppEvent::Tray(TrayCommand::Gallery) | AppEvent::GalleryRequested => {
                self.open_gallery()
            }
            AppEvent::KeyChanged => self.warn("gallery-key-changed"),
            AppEvent::NotStored => self.warn("gallery-not-stored"),
            AppEvent::CapturePrepared(prepared) => {
                let (root, plain) = *prepared;
                self.seal_capture(root, plain);
            }
            AppEvent::CaptureRequested | AppEvent::Tray(TrayCommand::Capture) => {
                self.start_capture(event_loop);
                // The gallery list may have changed meanwhile (lockshot-cli, another window).
                self.refresh_tray();
            }
            AppEvent::Tray(TrayCommand::SelectGallery(index)) => {
                if let Some(path) = self.tray_galleries.get(index).cloned() {
                    let mut catalog = load_catalog();
                    catalog.set_active(&path);
                    if let Err(error) = catalog.save(&catalog_file()) {
                        tracing::warn!(%error, "could not save the active gallery");
                    }
                }
                self.refresh_tray();
            }
            AppEvent::Tray(TrayCommand::Exit) => {
                // Let captures being stored finish, so none is left half-written.
                for worker in self.saving.drain(..) {
                    let _ = worker.join();
                }
                self.overlay = None;
                self.hotkeys = None;
                self.tray = None;
                event_loop.exit();
            }
        }
    }
}

/// Turns off the system's show and hide animation for a window that is not visible yet, so the
/// overlay appears and goes at once.
fn disable_animation(window: &Window) {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => set_window_animation(handle.hwnd, false),
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "no window handle to change the animation"),
    }
}

/// The `{number}` of Save's file name: the one the capture will get in the active
/// gallery, when saving stores it there.
fn next_number(store_on_save: bool) -> Option<u64> {
    if !store_on_save {
        return None;
    }
    let root = load_catalog().active()?.to_path_buf();
    match lockshot_vault::capture_count(&root) {
        Ok(count) => Some(count + 1),
        Err(error) => {
            tracing::debug!(%error, "no capture count for the file name");
            None
        }
    }
}

/// When a file was last changed; `None` when it cannot be read.
fn modified(file: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(file)
        .and_then(|metadata| metadata.modified())
        .ok()
}

/// `lockshot.toml` next to the executable: the galleries and the active one (portable use).
fn catalog_file() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|executable| executable.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_default()
        .join(lockshot_gallery::catalog::FILE)
}

/// The gallery catalog; an unreadable one counts as empty, so capturing never fails for it.
fn load_catalog() -> lockshot_gallery::catalog::Catalog {
    lockshot_gallery::catalog::Catalog::load(&catalog_file()).unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read the gallery list");
        Default::default()
    })
}
