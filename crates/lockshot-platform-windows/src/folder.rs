//! The system's folder dialog, for choosing where a new gallery goes.

use std::os::windows::ffi::OsStringExt;

use lockshot_core::ports::folder::{FolderError, FolderPicker};
use windows::Win32::Foundation::ERROR_CANCELLED;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::core::HSTRING;

#[derive(Debug, Default)]
pub struct WindowsFolderPicker;

impl FolderPicker for WindowsFolderPicker {
    fn pick_folder(&mut self, title: &str) -> Result<Option<std::path::PathBuf>, FolderError> {
        pick(title).map_err(|error| FolderError(error.to_string()))
    }
}

fn pick(title: &str) -> windows::core::Result<Option<std::path::PathBuf>> {
    // SAFETY: initializing COM for this thread has no preconditions; when it is already
    // initialized the call only reports that.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // SAFETY: FileOpenDialog is the system's class for IFileOpenDialog.
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)? };
    let title = HSTRING::from(title);
    // SAFETY: the title outlives the calls that read it; the dialog copies it.
    unsafe {
        let options = dialog.GetOptions()?;
        dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        dialog.SetTitle(&title)?;
    }
    // SAFETY: the dialog is modal to this thread; it returns once the user closes it.
    if let Err(error) = unsafe { dialog.Show(None) } {
        if error.code() == ERROR_CANCELLED.to_hresult() {
            return Ok(None);
        }
        return Err(error);
    }
    // SAFETY: after a successful Show the dialog has a result; the returned string is ours and
    // freed right after it is copied.
    let path = unsafe {
        let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = std::ffi::OsString::from_wide(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as *const _));
        path
    };
    Ok(Some(path.into()))
}
