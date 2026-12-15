//! Starting with Windows: a value under the user's `Run` key, which Windows reads at
//! sign-in. The registry is the only record of the choice; Lockshot is portable, so an entry
//! that points to an older copy's folder is moved to this one at start.

use std::path::Path;

use lockshot_core::ports::autostart::{Autostart, AutostartError};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, w};

const RUN: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE: windows::core::PCWSTR = w!("Lockshot");

/// The start-up entry of one executable.
pub struct WindowsAutostart {
    /// The command Windows runs: the executable's path, quoted.
    command: String,
}

impl WindowsAutostart {
    /// For `program`, the tray program `lockshot.exe`.
    pub fn for_program(program: &Path) -> Self {
        Self {
            command: format!("\"{}\"", program.display()),
        }
    }

    /// Points an existing entry at this copy of the program, when it was moved or copied
    /// elsewhere; leaves the choice itself alone.
    pub fn follow_program(&self) {
        if let Some(current) = read()
            && current != self.command
            && let Err(error) = self.set_enabled(true)
        {
            tracing::warn!(%error, "could not update the start-up entry");
        }
    }
}

impl Autostart for WindowsAutostart {
    fn enabled(&self) -> bool {
        read().is_some()
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), AutostartError> {
        let status = if enabled {
            let command = HSTRING::from(self.command.as_str());
            let bytes = (command.len() + 1) * size_of::<u16>();
            // SAFETY: the key and value names are static wide strings; `command` is a
            // null-terminated wide string of `bytes` bytes (its terminator included) that
            // outlives the call.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    RUN,
                    VALUE,
                    REG_SZ.0,
                    Some(command.as_ptr().cast()),
                    u32::try_from(bytes).unwrap_or(u32::MAX),
                )
            }
        } else {
            // SAFETY: the key and value names are static wide strings.
            match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, VALUE) } {
                ERROR_FILE_NOT_FOUND => WIN32_ERROR(0),
                other => other,
            }
        };
        status
            .ok()
            .map_err(|error| AutostartError::Platform(error.to_string()))
    }
}

/// The command in the start-up entry, if there is one.
fn read() -> Option<String> {
    let mut size = 0u32;
    // SAFETY: with no buffer the call only reports the value's size in bytes.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            VALUE,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    let mut buffer = vec![0u16; (size as usize).div_ceil(2).max(1)];
    let mut size = u32::try_from(buffer.len() * 2).ok()?;
    // SAFETY: `buffer` holds `size` writable bytes, and RRF_RT_REG_SZ null-terminates the data.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            VALUE,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16(&buffer[..length]).ok()
}
