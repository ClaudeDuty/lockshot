//! One running copy per user session, through a named shared memory section.
//!
//! Creating the section is atomic, so it is also the lock: the first copy creates it and the
//! system reports that it already exists to every later one. The section holds the running
//! copy's process id, which a later start uses to find that copy's window and bring it forward.
//! The section belongs to the user's session (`Local\`) and disappears when its last handle
//! closes, which a crash also does.

use lockshot_core::ports::instance::SingleInstance;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM,
    WPARAM,
};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    PostMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow, WM_CLOSE,
};
use windows::core::{BOOL, HSTRING};

/// The section holds one process id.
const SIZE: usize = size_of::<u32>();

pub struct WindowsInstance;

/// The running copy's hold on its section; the place frees when the process ends.
pub struct WindowsClaim {
    _section: Option<Section>,
}

struct Section {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

impl Drop for Section {
    fn drop(&mut self) {
        // SAFETY: the view and the handle came from successful calls in `claim` and are released
        // once, view first.
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.handle);
        }
    }
}

fn section_name(program: &str) -> HSTRING {
    HSTRING::from(format!("Local\\Lockshot.{program}"))
}

impl SingleInstance for WindowsInstance {
    type Claim = WindowsClaim;

    fn claim(&self, program: &str) -> Option<WindowsClaim> {
        let name = section_name(program);
        // SAFETY: a section backed by the paging file (no file handle), with default security
        // and a name that outlives the call.
        let created = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                SIZE as u32,
                &name,
            )
        };
        // Read right after the call, before anything else can change the thread's last error.
        // SAFETY: no preconditions.
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let handle = match created {
            Ok(handle) => handle,
            Err(error) => {
                tracing::warn!(%error, "could not claim the single instance: running anyway");
                return Some(WindowsClaim { _section: None });
            }
        };
        if already {
            // SAFETY: the handle is ours and closed once.
            let _ = unsafe { CloseHandle(handle) };
            return None;
        }
        // SAFETY: `handle` is a live section of SIZE bytes opened for writing.
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, SIZE) };
        if view.Value.is_null() {
            tracing::warn!("could not record this copy's process id");
        } else {
            // SAFETY: the view is SIZE bytes, page aligned and writable; only this process writes.
            unsafe {
                view.Value
                    .cast::<u32>()
                    .write_volatile(GetCurrentProcessId())
            };
        }
        Some(WindowsClaim {
            _section: Some(Section { handle, view }),
        })
    }

    fn focus_running(&self, program: &str) -> bool {
        let Some(process) = running_process(program) else {
            return false;
        };
        let Some(&window) = windows_of(process, true).first() else {
            return false;
        };
        // SAFETY: `window` is a top-level window handle just listed by the system; a window that
        // closed meanwhile only makes these calls fail.
        unsafe {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            SetForegroundWindow(window).as_bool()
        }
    }

    fn close_running(&self, program: &str) -> bool {
        running_process(program).is_some_and(Self::close_windows)
    }
}

impl WindowsInstance {
    /// Closes the running copy's windows with WM_CLOSE, as their close buttons do.
    fn close_windows(process: u32) -> bool {
        let windows = windows_of(process, false);
        for window in &windows {
            // SAFETY: a top-level window handle just listed by the system; posting to a window
            // that closed meanwhile only fails.
            let _ = unsafe { PostMessageW(Some(*window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        !windows.is_empty()
    }
}

/// The visible, unowned top-level windows of `process`, in z-order (the one the user saw
/// last first); only that one when `first_only`.
fn windows_of(process: u32, first_only: bool) -> Vec<HWND> {
    let mut search = Search {
        process,
        first_only,
        found: Vec::new(),
    };
    // SAFETY: the callback only reads windows and writes into `search`, which outlives the
    // call; the pointer travels as the LPARAM.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM((&mut search as *mut Search) as isize)) };
    search.found
}

/// The process id the running copy recorded, if there is a running copy.
fn running_process(program: &str) -> Option<u32> {
    let name = section_name(program);
    // SAFETY: opens an existing section by a name that outlives the call.
    let handle = unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, &name) }.ok()?;
    // SAFETY: `handle` is a live section of SIZE bytes opened for reading.
    let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, SIZE) };
    let process = (!view.Value.is_null()).then(|| {
        // SAFETY: the view is SIZE bytes and page aligned; the owner writes it once, atomically
        // for an aligned u32.
        unsafe { view.Value.cast::<u32>().read_volatile() }
    });
    // SAFETY: view and handle are released once, view first.
    unsafe {
        if !view.Value.is_null() {
            let _ = UnmapViewOfFile(view);
        }
        let _ = CloseHandle(handle);
    }
    process.filter(|&process| process != 0)
}

struct Search {
    process: u32,
    first_only: bool,
    found: Vec<HWND>,
}

/// Collects the visible, unowned top-level windows of the process.
unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `Search` that `focus_running` lent for the length of EnumWindows.
    let search = unsafe { &mut *(data.0 as *mut Search) };
    let mut process = 0u32;
    // SAFETY: `window` comes from EnumWindows; `process` is a valid out pointer.
    let matches = unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        process == search.process
            && IsWindowVisible(window).as_bool()
            && GetWindow(window, GW_OWNER).is_err()
    };
    if matches {
        search.found.push(window);
        return BOOL::from(!search.first_only);
    }
    BOOL::from(true)
}
