//! Screen capture with GDI: one `BitBlt` of the whole virtual desktop.
//!
//! The process must be per-monitor DPI aware (winit sets this when the event loop starts), so
//! that the virtual desktop is measured and copied in physical pixels.

use std::ffi::c_void;

use lockshot_core::geometry::Point;
use lockshot_core::image::RgbaImage;
use lockshot_core::ports::capture::{CaptureError, ScreenCapturer, Screenshot};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, ROP_CODE,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// Captures every monitor at once through GDI.
#[derive(Debug, Default)]
pub struct GdiCapturer;

impl ScreenCapturer for GdiCapturer {
    fn capture(&mut self) -> Result<Screenshot, CaptureError> {
        let fail = |what: &str| CaptureError::Platform(what.to_owned());

        // SAFETY: GetSystemMetrics has no preconditions and only reads system state.
        let (x, y, width, height) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        if width <= 0 || height <= 0 {
            return Err(fail("the virtual desktop has no size"));
        }

        let screen = ScreenDc::get().ok_or_else(|| fail("GetDC failed"))?;
        let memory = MemoryDc::new(screen.0).ok_or_else(|| fail("CreateCompatibleDC failed"))?;

        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative height: rows top to bottom, like RgbaImage.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: `info` is a valid 32-bit top-down BITMAPINFO and `bits` receives the pointer to
        // the section's pixels, which live until the bitmap is deleted by `Bitmap::drop`.
        let bitmap =
            unsafe { CreateDIBSection(Some(screen.0), &info, DIB_RGB_COLORS, &mut bits, None, 0) }
                .map(Bitmap)
                .map_err(|error| CaptureError::Platform(error.to_string()))?;
        if bits.is_null() {
            return Err(fail("CreateDIBSection returned no pixels"));
        }

        // SAFETY: both device contexts and the bitmap are valid until the end of this function;
        // the previous object is selected back before the bitmap is read or deleted.
        let copied = unsafe {
            let previous = SelectObject(memory.0, HGDIOBJ(bitmap.0.0));
            let copied = BitBlt(
                memory.0,
                0,
                0,
                width,
                height,
                Some(screen.0),
                x,
                y,
                ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0),
            );
            SelectObject(memory.0, previous);
            let _ = GdiFlush();
            copied
        };
        copied.map_err(|error| CaptureError::Platform(error.to_string()))?;

        let length = width as usize * height as usize * 4;
        // SAFETY: the section holds `width * height` 32-bit pixels (see `info`), GDI finished
        // writing them (GdiFlush above), and the bitmap outlives this borrow.
        let bgra = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), length) };
        let mut rgba = Vec::with_capacity(length);
        for [blue, green, red, _] in bgra.as_chunks::<4>().0 {
            rgba.extend_from_slice(&[*red, *green, *blue, 255]);
        }
        drop(bitmap);

        let image = RgbaImage::new(width as u32, height as u32, rgba)
            .map_err(|error| CaptureError::Platform(error.to_string()))?;
        Ok(Screenshot {
            origin: Point::new(x, y),
            image,
        })
    }
}

/// The screen's device context, released on drop.
struct ScreenDc(HDC);

impl ScreenDc {
    fn get() -> Option<Self> {
        // SAFETY: GetDC(None) returns the screen DC or a null handle, checked below.
        let dc = unsafe { GetDC(None) };
        (!dc.is_invalid()).then_some(Self(dc))
    }
}

impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: the DC came from GetDC(None) and is released exactly once.
        unsafe { ReleaseDC(None, self.0) };
    }
}

/// A memory device context, deleted on drop.
struct MemoryDc(HDC);

impl MemoryDc {
    fn new(screen: HDC) -> Option<Self> {
        // SAFETY: `screen` is a valid DC; a null result is checked below.
        let dc = unsafe { CreateCompatibleDC(Some(screen)) };
        (!dc.is_invalid()).then_some(Self(dc))
    }
}

impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: the DC came from CreateCompatibleDC and is deleted exactly once.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

/// A GDI bitmap, deleted on drop.
struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: the bitmap came from CreateDIBSection, is not selected into any DC, and is
        // deleted exactly once.
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}
