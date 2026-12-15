//! The Windows save dialog and the local clock.

use lockshot_core::ports::clock::{Clock, LocalTime};
use lockshot_core::ports::save::{Encode, ImageSaver, SaveError, SaveOutcome, SaveRequest};
use std::os::windows::ffi::OsStringExt;
use windows::Win32::Foundation::ERROR_CANCELLED;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FileSaveDialog, IFileSaveDialog, IShellItem, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN_FILESYSPATH,
};

use windows::core::{HSTRING, w};

/// Saves through the system's save dialog, starting on the desktop the first time; afterwards
/// Windows itself reopens the last folder used, so Lockshot keeps no path.
#[derive(Debug, Default)]
pub struct WindowsSaver;

impl ImageSaver for WindowsSaver {
    fn save(
        &mut self,
        request: &SaveRequest,
        encode: Encode<'_>,
    ) -> Result<SaveOutcome, SaveError> {
        let dialog_error = |error: windows::core::Error| SaveError::Dialog(error.to_string());
        let Some(path) = ask_path(request).map_err(dialog_error)? else {
            return Ok(SaveOutcome::Cancelled);
        };
        let png = encode()?;
        std::fs::write(path, png).map_err(SaveError::Write)?;
        Ok(SaveOutcome::Saved)
    }
}

/// Shows the dialog; `None` when the user cancels.
fn ask_path(request: &SaveRequest) -> windows::core::Result<Option<std::path::PathBuf>> {
    // SAFETY: initializing COM for this thread has no preconditions; when it is already
    // initialized (winit does it for drag and drop) the call only reports that.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

    // SAFETY: FileSaveDialog is the system's class for IFileSaveDialog.
    let dialog: IFileSaveDialog =
        unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)? };
    let (file_type, file_name) = (
        HSTRING::from(request.file_type.as_str()),
        HSTRING::from(request.file_name.as_str()),
    );
    let types = [COMDLG_FILTERSPEC {
        pszName: windows::core::PCWSTR(file_type.as_ptr()),
        pszSpec: w!("*.png"),
    }];
    // SAFETY: the strings above outlive every call that reads them; the dialog copies them.
    unsafe {
        dialog.SetFileTypes(&types)?;
        dialog.SetDefaultExtension(w!("png"))?;
        dialog.SetFileName(&file_name)?;
        let desktop: IShellItem = SHGetKnownFolderItem(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
        dialog.SetDefaultFolder(&desktop)?;
    }

    // SAFETY: the dialog is modal to this thread; it returns once the user closes it.
    if let Err(error) = unsafe { dialog.Show(None) } {
        if error.code() == ERROR_CANCELLED.to_hresult() {
            return Ok(None);
        }
        return Err(error);
    }
    // SAFETY: after a successful Show the dialog has a result; the returned string is owned by
    // us and freed right after it is copied.
    let path = unsafe {
        let item = dialog.GetResult()?;
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        // Kept as UTF-16, so any path Windows accepts is written exactly.
        let path = std::ffi::OsString::from_wide(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as *const _));
        path
    };
    Ok(Some(path.into()))
}

/// The wall clock of this machine.
#[derive(Debug, Default)]
pub struct WindowsClock;

impl Clock for WindowsClock {
    fn now(&self) -> LocalTime {
        // SAFETY: GetLocalTime only fills in and returns a SYSTEMTIME.
        local_time(unsafe { GetLocalTime() })
    }

    fn local(&self, seconds_since_1970: u64) -> LocalTime {
        // FILETIME counts 100 ns intervals since 1601.
        const SECONDS_1601_TO_1970: u64 = 11_644_473_600;
        let ticks = seconds_since_1970
            .saturating_add(SECONDS_1601_TO_1970)
            .saturating_mul(10_000_000);
        let file_time = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let (mut universal, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        // SAFETY: both calls only read and fill in the structures passed by reference; `None`
        // asks for the machine's current time zone.
        let converted = unsafe {
            FileTimeToSystemTime(&file_time, &mut universal)
                .and_then(|()| SystemTimeToTzSpecificLocalTime(None, &universal, &mut local))
        };
        match converted {
            Ok(()) => local_time(local),
            Err(_) => LocalTime::default(),
        }
    }
}

fn local_time(time: SYSTEMTIME) -> LocalTime {
    LocalTime {
        year: time.wYear,
        month: time.wMonth as u8,
        day: time.wDay as u8,
        hour: time.wHour as u8,
        minute: time.wMinute as u8,
        second: time.wSecond as u8,
    }
}
