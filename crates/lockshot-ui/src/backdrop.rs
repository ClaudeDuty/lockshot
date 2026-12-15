//! A plain black window covering a monitor, behind a re-edit's overlay that does not fill it:
//! the stored screen is smaller than the monitor, or was cut from a larger one.

use std::num::NonZeroU32;
use std::rc::Rc;

use lockshot_core::geometry::Rect;
use softbuffer::{Context, Surface};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::{Window, WindowAttributes, WindowId, WindowLevel};

pub struct Backdrop {
    window: Rc<Window>,
    surface: Surface<Rc<Window>, Rc<Window>>,
}

impl Backdrop {
    /// Attributes of a backdrop over `monitor`; the caller may add platform-specific ones. It
    /// is created before the overlay, which then stays in front of it.
    pub fn window_attributes(monitor: Rect, title: String) -> WindowAttributes {
        Window::default_attributes()
            .with_title(title)
            .with_decorations(false)
            .with_resizable(false)
            .with_visible(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(monitor.x, monitor.y))
            .with_inner_size(PhysicalSize::new(monitor.width, monitor.height))
    }

    /// Takes over a window built from [`Backdrop::window_attributes`] and shows it.
    pub fn new(window: Window) -> Result<Self, softbuffer::SoftBufferError> {
        let window = Rc::new(window);
        let context = Context::new(window.clone())?;
        let surface = Surface::new(&context, window.clone())?;
        window.set_visible(true);
        window.request_redraw();
        Ok(Self { window, surface })
    }

    pub fn window_id(&self) -> WindowId {
        self.window.id()
    }

    /// Paints the whole window black.
    pub fn draw(&mut self) {
        let size = self.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };
        if let Err(error) = self.surface.resize(width, height) {
            tracing::warn!(%error, "could not resize the backdrop");
            return;
        }
        match self.surface.buffer_mut() {
            Ok(mut buffer) => {
                buffer.fill(0);
                if let Err(error) = buffer.present() {
                    tracing::warn!(%error, "could not show the backdrop");
                }
            }
            Err(error) => tracing::warn!(%error, "could not get the backdrop buffer"),
        }
    }
}
