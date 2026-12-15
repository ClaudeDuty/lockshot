//! Native message boxes.

use lockshot_core::ports::dialog::Dialogs;
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_YESNO, MessageBoxW,
};
use windows::core::HSTRING;

#[derive(Debug, Default)]
pub struct WindowsDialogs;

impl Dialogs for WindowsDialogs {
    fn warn(&self, title: &str, message: &str) {
        let (title, message) = (HSTRING::from(title), HSTRING::from(message));
        // SAFETY: both strings are valid, null-terminated and outlive the modal call.
        unsafe {
            MessageBoxW(
                None,
                &message,
                &title,
                MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
            );
        }
    }

    fn ask(&self, title: &str, message: &str) -> bool {
        let (title, message) = (HSTRING::from(title), HSTRING::from(message));
        // SAFETY: both strings are valid, null-terminated and outlive the modal call.
        let answer = unsafe {
            MessageBoxW(
                None,
                &message,
                &title,
                MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND,
            )
        };
        answer == IDYES
    }
}
