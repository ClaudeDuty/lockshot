//! Typing a password in a console without showing it (`lockshot-cli`).

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode,
};

/// Turns off the echo of standard input while it lives, and turns it back on when dropped.
pub struct HiddenInput {
    handle: HANDLE,
    mode: CONSOLE_MODE,
}

impl HiddenInput {
    /// `None` when standard input is not a console (a pipe or a file), which echoes nothing.
    pub fn start() -> Option<HiddenInput> {
        let mut mode = CONSOLE_MODE::default();
        // SAFETY: GetStdHandle returns this process's input handle, or an error; GetConsoleMode
        // only fills in `mode` and fails when the handle is not a console.
        let handle = unsafe {
            let handle = GetStdHandle(STD_INPUT_HANDLE).ok()?;
            GetConsoleMode(handle, &mut mode).ok()?;
            handle
        };
        // SAFETY: the handle is this process's console input, checked above.
        unsafe { SetConsoleMode(handle, mode & !ENABLE_ECHO_INPUT) }.ok()?;
        Some(HiddenInput { handle, mode })
    }
}

impl Drop for HiddenInput {
    fn drop(&mut self) {
        // SAFETY: restores the mode read from the same console handle in `start`.
        let _ = unsafe { SetConsoleMode(self.handle, self.mode) };
    }
}
