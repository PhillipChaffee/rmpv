//! What `common/av_log.c` calls outside `FFmpeg`: its lock, the logger, the
//! standard error stream and the end of the program.
//!
//! [`Outside`] stands for the logger and the process. The embedding program
//! installs one with [`install`].

use std::io::Write;
use std::process;
use std::sync::{Arc, Condvar, Mutex, PoisonError, RwLock};

use rmpv_misc::cprintf::{CArg, vsnprintf};

use crate::av_log::{AvLogState, av_log_state_new};
use crate::global::MpvGlobal;
use crate::msg::MpLog;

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
/// is written; glibc writes what comes before the failure.
pub fn vfprintf_stderr(fmt: &[u8], vl: &[CArg<'_>]) {
    if let Ok(text) = vsnprintf(fmt, vl) {
        outside().write_stderr(&text);
    }
}

/// The logger and the process. The bodies here are those of a program
/// without a logger.
pub trait Outside: Send + Sync {
    /// See [`crate::host::Host::global_log`].
    fn global_log(&self, _global: MpvGlobal) -> MpLog {
        MpLog { id: 0 }
    }
    /// See [`crate::host::Host::mp_log_new`].
    fn mp_log_new(&self, _parent: MpLog, _name: &[u8]) -> MpLog {
        MpLog { id: 0 }
    }
    /// See [`crate::host::Host::mp_msg_test`].
    fn mp_msg_test(&self, _log: MpLog, _lev: i32) -> bool {
        false
    }
    /// See [`crate::host::Host::talloc_free_log`].
    fn talloc_free_log(&self, _log: MpLog) {}
    /// Writes `text` to the standard error stream. C ignores a failure too.
    fn write_stderr(&self, text: &[u8]) {
        let _ = std::io::stderr().write_all(text);
    }
    /// See [`crate::host::Host::exit`].
    fn exit(&self, status: i32) {
        process::exit(status);
    }
}

/// What [`outside`] returns while nothing is installed.
#[derive(Debug, Clone, Copy)]
pub struct NoLogger;

impl Outside for NoLogger {}

static OUTSIDE: RwLock<Option<Arc<dyn Outside>>> = RwLock::new(None);

/// Makes `outside` what [`super::RealHost`] calls, for the whole process.
/// `None` removes it.
pub fn install(outside: Option<Arc<dyn Outside>>) {
    *OUTSIDE.write().unwrap_or_else(PoisonError::into_inner) = outside;
}

/// The installed logger and process.
#[must_use]
pub fn outside() -> Arc<dyn Outside> {
    let installed = OUTSIDE.read().unwrap_or_else(PoisonError::into_inner);
    installed.clone().unwrap_or_else(|| Arc::new(NoLogger))
}
