//! What `common/av_log.c` calls outside `FFmpeg`: its lock and the standard
//! error stream.

use std::io::Write;
use std::sync::{Condvar, Mutex, PoisonError};

use rmpv_misc::cprintf::{CArg, vsnprintf};

use crate::av_log::{AvLogState, av_log_state_new};

/// `log_lock` and what it guards: `None` while a thread holds it.
static STATE: Mutex<Option<AvLogState>> = Mutex::new(Some(av_log_state_new()));
/// Signalled when the lock is free again.
static FREE: Condvar = Condvar::new();

/// See [`crate::host::Host::av_log_lock`]. A thread that holds the lock
/// must not call it.
pub fn lock() -> AvLogState {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        if let Some(state) = state.take() {
            return state;
        }
        state = FREE.wait(state).unwrap_or_else(PoisonError::into_inner);
    }
}

/// See [`crate::host::Host::av_log_unlock`].
pub fn unlock(state: AvLogState) {
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(state);
    FREE.notify_one();
}

/// Whether a thread holds the lock.
#[must_use]
pub fn is_locked() -> bool {
    STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_none()
}

/// See [`crate::host::Host::vfprintf_stderr`]. Where `printf` fails nothing
/// is written; glibc writes what comes before the failure. That the stream
/// does not take the text is ignored, as in C.
pub fn vfprintf_stderr(fmt: &[u8], vl: &[CArg<'_>]) {
    if let Ok(text) = vsnprintf(fmt, vl) {
        let _ = std::io::stderr().write_all(&text);
    }
}
