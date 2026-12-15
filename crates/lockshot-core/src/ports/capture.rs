//! Freezing the screen.

use crate::geometry::Point;
use crate::image::RgbaImage;

/// The whole virtual desktop, every monitor, at the moment of the capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screenshot {
    /// Top-left corner of the image in desktop coordinates (physical pixels). Negative when a
    /// monitor sits left of or above the primary one.
    pub origin: Point,
    pub image: RgbaImage,
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("the screen could not be captured: {0}")]
    Platform(String),
}

pub trait ScreenCapturer {
    /// Captures every monitor in physical pixels.
    fn capture(&mut self) -> Result<Screenshot, CaptureError>;
}
