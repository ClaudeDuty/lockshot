//! The re-edit editor: the capture overlay of `lockshot-ui`, opened on a saved scene
//! inside this process, so the decrypted screen never leaves it. Its plain winit window shares
//! Slint's event loop through a custom application handler, installed before any Slint window.
//!
//! A Slint callback decrypts the capture and leaves a request; the handler opens the window at
//! the loop's next turn, where it has the event loop it needs to create one. A screen smaller
//! than the monitor it opens on is centered on black; one larger first asks the user how to
//! open it, in the main window.

use std::cell::RefCell;

use lockshot_core::geometry::{Point, Rect};
use lockshot_core::ports::capture::Screenshot;
use lockshot_core::ports::dialog::Dialogs;
use lockshot_gallery::CaptureMeta;
use lockshot_gallery::reedit::{self, Placement, Scene};
use lockshot_i18n::{FluentArgs, Localizer};
use lockshot_platform_windows::{
    WindowsClipboard, WindowsClock, WindowsDialogs, WindowsSaver, set_window_animation,
};
use lockshot_ui::backdrop::Backdrop;
use lockshot_ui::overlay::{Overlay, OverlayOutcome, SavedScene, Services, monitor_areas};
use lockshot_ui::text::TextRenderer;
use slint::ComponentHandle;
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::winit::event_loop::ActiveEventLoop;
use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::winit::window::{Window, WindowId};
use slint::winit_030::{CustomApplicationHandler, EventResult};

use crate::start::with_state;
use crate::ui::GalleryWindow;

/// A capture waiting for its editor window.
struct Request {
    id: [u8; 16],
    scene: Scene,
    /// Where the gallery's window is, in desktop pixels: the editor goes to its monitor when
    /// the screen's own monitors are gone.
    near: Point,
    /// How a screen larger than the monitor opens, once the user said.
    larger: Option<Larger>,
}

/// How a capture from a screen larger than the monitor opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Larger {
    /// At real size, around the selection; the screen's edges stay out of view.
    RealSize,
    /// The part around the selection, as large as the monitor, as a new capture.
    Cropped,
}

thread_local! {
    /// The main window, to show what saving changed.
    static GALLERY: RefCell<Option<slint::Weak<GalleryWindow>>> = const { RefCell::new(None) };
    static REQUEST: RefCell<Option<Request>> = const { RefCell::new(None) };
    /// A capture from a larger screen, waiting for the user's choice.
    static PENDING: RefCell<Option<Request>> = const { RefCell::new(None) };
    static EDITING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a re-edit is open (or on its way).
pub fn is_open() -> bool {
    EDITING.get()
}

/// Lets the editor refresh the main window after saving.
pub fn set_gallery(window: &GalleryWindow) {
    GALLERY.set(Some(window.as_weak()));
}

/// Opens capture `id` for re-editing. Returns the sentence that tells why it could not, for
/// the window that asked to show; `None` when the editor is on its way (or already open).
pub fn open(id: &[u8; 16], near: Point) -> Option<String> {
    if EDITING.get() {
        return None;
    }
    let opened = with_state(|state| {
        let vault = state.vault.as_ref()?;
        Some(
            reedit::open(vault, id)
                .map_err(|error| crate::actions::failure(&state.localizer, &error)),
        )
    })
    .flatten()?;
    match opened {
        Ok(scene) => {
            REQUEST.set(Some(Request {
                id: *id,
                scene,
                near,
                larger: None,
            }));
            EDITING.set(true);
            None
        }
        Err(text) => Some(text),
    }
}

/// Answers the question about a larger screen: opens it as chosen, or not at all (`None`).
pub fn choose_larger(choice: Option<Larger>) {
    let Some(mut request) = PENDING.take() else {
        return;
    };
    match choice {
        Some(choice) => {
            request.larger = Some(choice);
            REQUEST.set(Some(request));
            // The handler opens it at the loop's next turn; this makes sure there is one.
            let _ = slint::invoke_from_event_loop(|| {});
        }
        None => EDITING.set(false),
    }
}

/// The editor being shown.
struct Editing {
    id: [u8; 16],
    /// The capture's meta as opened: a new capture of the same screen starts from it.
    meta: CaptureMeta,
    overlay: Overlay,
    /// Black behind the overlay where it does not cover its monitors.
    backdrops: Vec<Backdrop>,
}

/// Sees every winit event before Slint does: the editor's window is ours, the rest Slint's.
pub struct Handler {
    editing: Option<Editing>,
    /// Lays out text annotations; slow to create, so made when the editor first opens.
    text: Option<TextRenderer>,
    localizer: Localizer,
    clipboard: WindowsClipboard,
    saver: WindowsSaver,
    clock: WindowsClock,
}

impl Handler {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            editing: None,
            text: None,
            localizer: Localizer::new(crate::app::locale())?,
            clipboard: WindowsClipboard,
            saver: WindowsSaver,
            clock: WindowsClock,
        })
    }

    fn show(&mut self, event_loop: &ActiveEventLoop, request: Request) {
        let stored = Rect::new(
            request.scene.meta.origin[0],
            request.scene.meta.origin[1],
            request.scene.frozen.width(),
            request.scene.frozen.height(),
        );
        let meta = &request.scene.meta;
        let monitors: Vec<Rect> = event_loop
            .available_monitors()
            .map(|monitor| {
                let (position, size) = (monitor.position(), monitor.size());
                Rect::new(position.x, position.y, size.width, size.height)
            })
            .collect();
        // The monitors of the time, from the stored image's corner to the desktop.
        let then: Vec<Rect> = meta
            .monitors
            .iter()
            .filter_map(|&[x, y, width, height]| {
                Some(Rect::new(
                    i32::try_from(x).ok()? + stored.x,
                    i32::try_from(y).ok()? + stored.y,
                    u32::try_from(width).ok()?,
                    u32::try_from(height).ok()?,
                ))
            })
            .collect();
        let size = (stored.width, stored.height);
        let (scene, origin, backdrops, copy) =
            match reedit::placement(stored, &then, &monitors, request.near) {
                Placement::At { origin, backdrops } => (request.scene, origin, backdrops, false),
                Placement::Larger { monitor } => match request.larger {
                    None => return self.ask_larger(request, monitor),
                    Some(Larger::RealSize) => {
                        let selection = request.scene.selection;
                        match reedit::centered_on(selection, size, monitor, &monitors) {
                            Placement::At { origin, backdrops } => {
                                (request.scene, origin, backdrops, false)
                            }
                            Placement::Larger { .. } => {
                                return self.failed("gallery-reedit-failed");
                            }
                        }
                    }
                    Some(Larger::Cropped) => {
                        let crop = reedit::crop_around(
                            request.scene.selection,
                            size,
                            (monitor.width, monitor.height),
                        );
                        let Some(cropped) = reedit::crop_scene(&request.scene, crop) else {
                            return self.failed("gallery-reedit-damaged");
                        };
                        let cut = (cropped.frozen.width(), cropped.frozen.height());
                        match reedit::centered_on(cropped.selection, cut, monitor, &monitors) {
                            Placement::At { origin, backdrops } => {
                                (cropped, origin, backdrops, true)
                            }
                            Placement::Larger { .. } => {
                                return self.failed("gallery-reedit-failed");
                            }
                        }
                    }
                },
            };
        let id = request.id;
        let Scene {
            frozen,
            meta,
            selection,
            annotations,
        } = scene;
        let screenshot = Screenshot {
            origin,
            image: frozen,
        };
        // The black goes first, so the overlay stays in front of it.
        let backdrops: Vec<Backdrop> = backdrops
            .into_iter()
            .filter_map(|monitor| {
                let title = self.localizer.message("overlay-title", None);
                let attributes =
                    Backdrop::window_attributes(monitor, title).with_skip_taskbar(true);
                let window = event_loop.create_window(attributes).ok()?;
                disable_animation(&window);
                Backdrop::new(window).ok()
            })
            .collect();
        let title = self.localizer.message("overlay-title", None);
        let attributes = Overlay::window_attributes(&screenshot, title).with_skip_taskbar(true);
        let window = match event_loop.create_window(attributes) {
            Ok(window) => window,
            Err(error) => {
                tracing::warn!(%error, "could not create the editor window");
                return self.failed("gallery-reedit-failed");
            }
        };
        disable_animation(&window);
        self.text.get_or_insert_with(TextRenderer::new);
        let monitors = monitor_areas(event_loop, screenshot.origin);
        let reopened = Overlay::reopen(
            window,
            screenshot,
            monitors,
            if copy {
                lockshot_actions::reedit_copy_registry()
            } else {
                lockshot_actions::reedit_registry()
            },
            crate::actions::private_clipboard(),
            crate::app::settings().overlay.wheel_down_grows,
            &SavedScene {
                selection,
                annotations,
            },
        );
        match reopened {
            Ok(Some(overlay)) => {
                self.editing = Some(Editing {
                    id,
                    meta,
                    overlay,
                    backdrops,
                });
            }
            Ok(None) => self.failed("gallery-reedit-damaged"),
            Err(error) => {
                tracing::warn!(%error, "could not draw the editor");
                self.failed("gallery-reedit-failed");
            }
        }
    }

    /// Asks, in the main window, how to open a screen larger than `monitor`.
    fn ask_larger(&mut self, request: Request, monitor: Rect) {
        let mut args = FluentArgs::new();
        args.set("width", request.scene.frozen.width());
        args.set("height", request.scene.frozen.height());
        args.set("monitor-width", monitor.width);
        args.set("monitor-height", monitor.height);
        let text = self.localizer.message("gallery-larger-text", Some(&args));
        PENDING.set(Some(request));
        let shown = GALLERY.with_borrow(|gallery| {
            let window = gallery.as_ref()?.upgrade()?;
            window.set_larger_text(text.into());
            window.set_larger_open(true);
            Some(())
        });
        if shown.is_none() {
            choose_larger(None);
        }
    }

    /// Stores the edited scene over the capture or as a new one, then closes the editor and
    /// shows the change. A failure leaves the editor open, so nothing is lost.
    fn store(&mut self, as_new: bool) {
        let Some(editing) = &mut self.editing else {
            return;
        };
        // The thumbnail shows the capture as it is copied, annotations included.
        let text = self.text.get_or_insert_with(TextRenderer::new);
        let picture = editing.overlay.final_image(text);
        let editing = &*editing;
        // Without a selection there is nothing to cut from the screen.
        let Some(scene) = editing.overlay.scene() else {
            return;
        };
        let now = lockshot_gallery::now();
        let stored = with_state(|state| {
            let vault = state.vault.as_ref()?;
            let frozen = editing.overlay.frozen();
            Some(if as_new {
                reedit::save_as_new(
                    vault,
                    frozen,
                    &editing.meta,
                    scene.selection,
                    &scene.annotations,
                    picture.as_ref(),
                    now,
                )
                .map(drop)
            } else {
                reedit::save_over(
                    vault,
                    &editing.id,
                    frozen,
                    scene.selection,
                    &scene.annotations,
                    picture.as_ref(),
                    now,
                )
                .map(drop)
            })
        })
        .flatten();
        match stored {
            Some(Ok(())) => {
                self.close();
                refresh_gallery();
            }
            Some(Err(lockshot_gallery::GalleryError::Vault(error)))
                if crate::lock::changed_elsewhere(&error) =>
            {
                self.close();
                crate::lock::lock_changed_elsewhere();
            }
            Some(Err(error)) => {
                let text = crate::actions::failure(&self.localizer, &error);
                WindowsDialogs.warn(&self.localizer.message("gallery-window-title", None), &text);
            }
            // Locking, or a system dialog of the gallery is open: the editor stays.
            None => {}
        }
    }

    /// Closes the editor; dropping the overlay frees the screen.
    fn close(&mut self) {
        self.editing = None;
        EDITING.set(false);
    }

    fn failed(&mut self, message: &str) {
        self.close();
        WindowsDialogs.warn(
            &self.localizer.message("gallery-window-title", None),
            &self.localizer.message(message, None),
        );
    }
}

impl CustomApplicationHandler for Handler {
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) -> EventResult {
        if let Some(request) = REQUEST.take() {
            self.show(event_loop, request);
        }
        EventResult::Propagate
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        window_id: WindowId,
        _winit_window: Option<&Window>,
        slint_window: Option<&slint::Window>,
        event: &WindowEvent,
    ) -> EventResult {
        if slint_window.is_some() {
            return EventResult::Propagate;
        }
        if let Some(editing) = &mut self.editing
            && let Some(backdrop) = editing
                .backdrops
                .iter_mut()
                .find(|backdrop| backdrop.window_id() == window_id)
        {
            match event {
                WindowEvent::RedrawRequested => backdrop.draw(),
                // A click on the black must not bring it over the editor.
                WindowEvent::Focused(true) => editing.overlay.bring_to_front(),
                _ => {}
            }
            return EventResult::PreventDefault;
        }
        let Some(editing) = self
            .editing
            .as_mut()
            .filter(|editing| editing.overlay.window_id() == window_id)
        else {
            return EventResult::Propagate;
        };
        let text = self.text.get_or_insert_with(TextRenderer::new);
        if *event == WindowEvent::RedrawRequested {
            editing.overlay.draw(text, &self.localizer);
            return EventResult::PreventDefault;
        }
        if is_input(event) {
            crate::lock::used();
        }
        // An export is named with the edited capture's number, as the gallery's Export names it.
        let id = editing.id;
        let number = with_state(|state| state.main.as_ref()?.item(&id)?.number)
            .flatten()
            .and_then(|number| u64::try_from(number).ok());
        let pattern = crate::app::settings().capture.file_name;
        let file_name = |taken| lockshot_gallery::export::file_name(&pattern, taken, number);
        let services = Services {
            clipboard: &mut self.clipboard,
            text,
            localizer: &self.localizer,
            saver: &mut self.saver,
            clock: &self.clock,
            file_name: &file_name,
        };
        match editing.overlay.handle_event(event.clone(), services) {
            OverlayOutcome::Continue => {}
            OverlayOutcome::Close { .. } => self.close(),
            OverlayOutcome::Store { as_new } => self.store(as_new),
            OverlayOutcome::Failed(error) => {
                tracing::warn!(%error, "action failed");
                WindowsDialogs.warn(
                    &self.localizer.message("gallery-window-title", None),
                    &self.localizer.message("action-failed", None),
                );
            }
        }
        EventResult::PreventDefault
    }
}

/// Shows the gallery's captures and viewers again after a scene was stored.
fn refresh_gallery() {
    let Some(window) =
        GALLERY.with_borrow(|gallery| gallery.as_ref().and_then(slint::Weak::upgrade))
    else {
        return;
    };
    with_state(|state| crate::gallery::refresh(&window, state));
    crate::viewer::sync_all();
}

/// Whether an event is the user at work, which keeps the gallery from locking itself.
fn is_input(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::KeyboardInput { .. }
            | WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::CursorMoved { .. }
    )
}

/// The editor appears and goes at once, as the capture overlay does.
fn disable_animation(window: &Window) {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => set_window_animation(handle.hwnd, false),
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "no window handle to change the animation"),
    }
}
