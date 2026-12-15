//! Locking and watching the index.
//!
//! The gallery locks after 5 minutes without use in any of its windows, before the machine
//! suspends, with the Lock button and when its main window is closed: the keys are wiped and
//! the program ends. While it is open, the index is watched for captures saved meanwhile, which
//! are accepted as unlocking accepts them. While the gallery's Settings change its keys on a
//! worker thread, which holds them, a lock waits for that work to end, so the keys are wiped
//! and the user learns how it went.

use std::cell::{Cell, RefCell};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::{Duration, SystemTime};

use lockshot_core::ports::dialog::Dialogs;
use lockshot_gallery::{idle, status};
use lockshot_platform_windows::{WindowsDialogs, WindowsSessionEvents};
use lockshot_store::INDEX_FILE;
use lockshot_vault::VaultError;

use crate::gallery::{refresh, show_status};
use crate::start::with_state;
use crate::ui::GalleryWindow;

/// How often the idle time and the index are checked.
pub const TICK: Duration = Duration::from_secs(2);
/// How long the system is kept waiting for the keys to be wiped before it suspends.
const SUSPEND_WAIT: Duration = Duration::from_millis(1500);

thread_local! {
    /// Locks asked for while the Settings window's work holds the keys, each with whom to tell
    /// once it happened; `None` when none waits.
    static WAITING: RefCell<Option<Vec<Option<SyncSender<()>>>>> = const { RefCell::new(None) };
    /// The warning that another copy changed the keys is on screen.
    static WARNED: Cell<bool> = const { Cell::new(false) };
}

/// Wipes the keys (dropping the unlocked vault zeroes them), then ends the event loop, which ends
/// the program. The main window's data stays until then: its timer may be what called this.
/// While the Settings window's work holds the keys, it happens when that work ends.
pub fn lock_now() {
    lock_and_tell(None);
}

fn lock_and_tell(done: Option<SyncSender<()>>) {
    if crate::settings::is_busy() {
        WAITING.with(|waiting| waiting.borrow_mut().get_or_insert_with(Vec::new).push(done));
        return;
    }
    wipe_and_quit();
    if let Some(done) = done {
        let _ = done.send(());
    }
}

fn wipe_and_quit() {
    with_state(|state| {
        state.vault = None;
        state.password.clear();
        state.again.clear();
    });
    let _ = slint::quit_event_loop();
}

/// The Settings window's work ended and gave the keys back: a lock asked for meanwhile
/// happens now.
pub fn settings_work_ended() {
    let Some(waiting) = WAITING.with(|waiting| waiting.borrow_mut().take()) else {
        return;
    };
    wipe_and_quit();
    for done in waiting.into_iter().flatten() {
        let _ = done.send(());
    }
}

/// Whether `error` says another copy of Lockshot changed the gallery's keys (its master key,
/// say) since this one unlocked it: nothing was written, and nothing can be.
pub fn changed_elsewhere(error: &VaultError) -> bool {
    matches!(error, VaultError::KeyChanged)
}

/// Says that another copy changed the gallery's keys, then locks: what this copy holds can
/// no longer write to it. Call it outside [`with_state`]: the warning runs its own loop.
pub fn lock_changed_elsewhere() {
    if WARNED.replace(true) {
        return;
    }
    let texts = with_state(|state| {
        (
            state.localizer.message("gallery-window-title", None),
            state.localizer.message("gallery-changed-elsewhere", None),
        )
    });
    if let Some((title, text)) = texts {
        WindowsDialogs.warn(&title, &text);
    }
    lock_now();
}

/// Counts as use of the gallery: the idle time starts again.
pub fn used() {
    with_state(|state| {
        if let Some(main) = &mut state.main {
            main.touch();
        }
    });
}

/// Locks before the machine suspends; `None` where the system does not tell. Keep it alive.
pub fn watch_suspend() -> Option<WindowsSessionEvents> {
    WindowsSessionEvents::new(|| {
        let (done, wait) = sync_channel(1);
        let asked = slint::invoke_from_event_loop(move || lock_and_tell(Some(done)));
        if asked.is_ok() {
            let _ = wait.recv_timeout(SUSPEND_WAIT);
        }
    })
}

/// When the index was last changed, to notice captures saved by `lockshot.exe`.
pub fn index_changed() -> Option<SystemTime> {
    with_state(|state| {
        let root = state.root.as_ref()?;
        std::fs::metadata(root.join(INDEX_FILE))
            .and_then(|metadata| metadata.modified())
            .ok()
    })
    .flatten()
}

/// Every [`TICK`] while unlocked: locks once the idle time is over, takes in new captures and
/// keeps the status bar's lock time current.
pub fn tick(window: &GalleryWindow) {
    let now = lockshot_gallery::now();
    let lock_after = crate::app::settings().gallery.lock_after();
    let expired = with_state(|state| {
        state
            .main
            .as_ref()
            .is_some_and(|main| idle::expired(main.last_use(), now, lock_after))
    });
    if expired == Some(true) {
        lock_now();
        return;
    }
    let changed = index_changed();
    let mut keys_changed = false;
    let arrived = with_state(|state| {
        let main = state.main.as_mut()?;
        if changed == main.index_seen {
            return None;
        }
        main.index_seen = changed;
        let fresh = match state.vault.as_ref()?.accept_new() {
            Ok(fresh) => fresh,
            Err(error) => {
                tracing::warn!(%error, "new captures could not be accepted");
                keys_changed = changed_elsewhere(&error);
                return None;
            }
        };
        if fresh.is_empty() {
            return None;
        }
        let count = fresh.len();
        if let Some(main) = &mut state.main {
            main.new.extend(fresh);
        }
        refresh(window, state);
        window.set_notice(status::arrived(&state.localizer, count).into());
        Some(())
    })
    .flatten();
    if keys_changed {
        lock_changed_elsewhere();
        return;
    }
    if arrived.is_some() {
        crate::viewer::sync_all();
    }
    with_state(|state| show_status(window, state));
}
