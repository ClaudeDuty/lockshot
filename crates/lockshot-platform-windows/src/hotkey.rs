//! Global shortcuts, backed by `global-hotkey`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use global_hotkey::hotkey::{Code, HotKey};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use lockshot_core::ports::hotkey::HotkeyError;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::{PCWSTR, w};

/// First Windows 11 build; from there on Print Screen opens the Snipping Tool by default.
const WINDOWS_11_BUILD: u32 = 22000;

type Handlers = Arc<Mutex<HashMap<u32, Box<dyn Fn() + Send + Sync>>>>;

/// The program's global shortcuts. Dropping it unregisters them all.
pub struct WindowsHotkeys {
    manager: GlobalHotKeyManager,
    registered: Vec<HotKey>,
    handlers: Handlers,
}

impl WindowsHotkeys {
    /// Takes over the system's shortcut events for this process; register shortcuts next.
    pub fn new() -> Result<Self, HotkeyError> {
        let manager =
            GlobalHotKeyManager::new().map_err(|error| HotkeyError::Platform(error.to_string()))?;
        let handlers: Handlers = Arc::default();
        let dispatch = handlers.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state != HotKeyState::Pressed {
                return;
            }
            if let Ok(handlers) = dispatch.lock()
                && let Some(handler) = handlers.get(&event.id)
            {
                handler();
            }
        }));
        Ok(Self {
            manager,
            registered: Vec::new(),
            handlers,
        })
    }

    /// Registers `shortcut`, an accelerator such as `PrintScreen` or `Ctrl+Shift+KeyS`.
    /// `on_pressed` runs on the event loop's thread and must only forward the request.
    pub fn register(
        &mut self,
        shortcut: &str,
        on_pressed: impl Fn() + Send + Sync + 'static,
    ) -> Result<(), HotkeyError> {
        let hotkey = parse(shortcut)?;
        self.manager.register(hotkey).map_err(|error| match error {
            global_hotkey::Error::AlreadyRegistered(_) => HotkeyError::Taken,
            other => HotkeyError::Platform(other.to_string()),
        })?;
        self.registered.push(hotkey);
        if let Ok(mut handlers) = self.handlers.lock() {
            handlers.insert(hotkey.id(), Box::new(on_pressed));
        }
        Ok(())
    }

    /// Unregisters every shortcut, to register them again after a change.
    pub fn clear(&mut self) {
        for hotkey in self.registered.drain(..) {
            if let Err(error) = self.manager.unregister(hotkey) {
                tracing::warn!(%error, "could not unregister a shortcut");
            }
        }
        if let Ok(mut handlers) = self.handlers.lock() {
            handlers.clear();
        }
    }
}

impl Drop for WindowsHotkeys {
    fn drop(&mut self) {
        self.clear();
        GlobalHotKeyEvent::set_event_handler(None::<fn(GlobalHotKeyEvent)>);
    }
}

fn parse(shortcut: &str) -> Result<HotKey, HotkeyError> {
    shortcut.parse().map_err(|_| HotkeyError::Invalid)
}

/// Whether `shortcut` is a valid accelerator for [`WindowsHotkeys::register`].
pub fn valid_shortcut(shortcut: &str) -> bool {
    parse(shortcut).is_ok()
}

/// Whether `shortcut` is Print Screen alone, the key the Snipping Tool may take.
pub fn is_print_screen(shortcut: &str) -> bool {
    parse(shortcut).is_ok_and(|hotkey| hotkey == HotKey::new(None, Code::PrintScreen))
}

/// Whether Windows itself uses Print Screen to open the Snipping Tool (Settings → Accessibility →
/// Keyboard). When the setting was never touched, Windows 11 has it on and Windows 10 off.
pub fn print_screen_opens_snipping_tool() -> bool {
    match read_dword(
        HKEY_CURRENT_USER,
        w!(r"Control Panel\Keyboard"),
        w!("PrintScreenKeyForSnippingEnabled"),
    ) {
        Some(value) => value != 0,
        None => windows_build().is_some_and(|build| build >= WINDOWS_11_BUILD),
    }
}

fn windows_build() -> Option<u32> {
    let mut buffer = [0u16; 32];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the key and value names are static wide strings; `buffer` and `size` describe a
    // writable buffer of `size` bytes, and RegGetValueW null-terminates REG_SZ data.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16(&buffer[..length])
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn read_dword(key: HKEY, subkey: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `subkey` and `value` are static wide strings; `data` and `size` describe a
    // writable 4-byte buffer, and RRF_RT_REG_DWORD guarantees at most 4 bytes are written.
    let status = unsafe {
        RegGetValueW(
            key,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then_some(data)
}
