//! Suspend and hibernation notifications, through `PowerRegisterSuspendResumeNotification`.

use std::ffi::c_void;

use lockshot_core::ports::session::SessionEvents;
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY, PowerRegisterSuspendResumeNotification,
    PowerUnregisterSuspendResumeNotification,
};
use windows::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMSUSPEND};

type Callback = Box<dyn Fn() + Send + Sync>;

/// Calls back right before the machine suspends or hibernates; the system waits for the
/// callback to return (for about two seconds at most), so the callback may block until the
/// gallery is locked.
pub struct WindowsSessionEvents {
    registration: HPOWERNOTIFY,
    // Read by the system's thread through raw pointers; freed only after unregistering.
    _parameters: Box<DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS>,
    _callback: Box<Callback>,
}

impl WindowsSessionEvents {
    /// `None` when the system refuses the registration; the gallery then still locks after
    /// its idle time.
    pub fn new(on_suspend: impl Fn() + Send + Sync + 'static) -> Option<WindowsSessionEvents> {
        let callback: Box<Callback> = Box::new(Box::new(on_suspend));
        let mut parameters = Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(notify),
            Context: (&*callback as *const Callback).cast_mut().cast(),
        });
        let mut registration: *mut c_void = std::ptr::null_mut();
        // SAFETY: with DEVICE_NOTIFY_CALLBACK the recipient is a pointer to the parameters,
        // which stay boxed (at a fixed address) in the returned struct, as does the callback
        // their context points to, until Drop unregisters them.
        let status = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&mut *parameters as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast()),
                &mut registration,
            )
        };
        if status != ERROR_SUCCESS {
            tracing::warn!(?status, "suspend notifications are not available");
            return None;
        }
        Some(WindowsSessionEvents {
            registration: HPOWERNOTIFY(registration as isize),
            _parameters: parameters,
            _callback: callback,
        })
    }
}

impl SessionEvents for WindowsSessionEvents {}

impl Drop for WindowsSessionEvents {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful registration and is released once.
        let _ = unsafe { PowerUnregisterSuspendResumeNotification(self.registration) };
    }
}

/// Runs on a system thread for every power event; only a suspend reaches the callback.
unsafe extern "system" fn notify(
    context: *const c_void,
    event: u32,
    _setting: *const c_void,
) -> u32 {
    if event == PBT_APMSUSPEND && !context.is_null() {
        // SAFETY: `context` is the boxed callback registered above, alive until unregistering.
        let callback = unsafe { &*context.cast::<Callback>() };
        callback();
    }
    ERROR_SUCCESS.0
}
