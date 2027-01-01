//! The logger and the process behind a test of `common/av_log.c`.
//!
//! Both sides call the functions of `shim/av_log_shim.c`, which
//! [`crate::av::recorded`] records. There a log is its name.

use std::cell::RefCell;
use std::ffi::{c_int, c_void};
use std::ptr::{null_mut, with_exposed_provenance_mut};
use std::sync::{Arc, Once};

use rmpv_common::global::MpvGlobal;
use rmpv_common::msg::MpLog;
use rmpv_common::real::av_log::{self, NoLogger, Outside};
use rmpv_common::real::msg::{self, Message};
use rmpv_misc_difftest::input::cstring;
use rmpv_misc_difftest::{c, copy_cstr};

thread_local! {
    static AT_EXIT: RefCell<Option<Vec<Message>>> = const { RefCell::new(None) };
}

/// Installs the logger for the process, and says for the calling thread who
/// knows whether the lock is held and the level of every log.
pub fn setup(locked: extern "C" fn() -> bool, level: c_int) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| av_log::install(Some(Arc::new(Recorded))));
    c!(dt_av_log_setup(locked, level));
}

/// Whether the lock of the C is held.
#[must_use]
pub extern "C" fn c_locked() -> bool {
    c!(dt_av_log_locked())
}

/// Whether the lock of the port is held.
#[must_use]
pub extern "C" fn port_locked() -> bool {
    av_log::is_locked()
}

/// The messages that the port had sent on this thread when it called
/// `exit`, `None` if it did not.
#[must_use]
pub fn take_at_exit() -> Option<Vec<Message>> {
    AT_EXIT.take()
}

/// The name of a log.
#[must_use]
pub fn log_name(log: u64) -> Vec<u8> {
    copy_cstr(c!(dt_log_name(pointer(log))))
}

const fn pointer(id: u64) -> *mut c_void {
    with_exposed_provenance_mut(id as usize)
}

/// See the module documentation.
struct Recorded;

impl Outside for Recorded {
    fn global_log(&self, global: MpvGlobal) -> MpLog {
        // Another test, whose global is only a number.
        if !c!(dt_av_recording()) {
            return NoLogger.global_log(global);
        }
        MpLog {
            id: c!(dt_global_log(pointer(global.id))).expose_provenance() as u64,
        }
    }

    fn mp_log_new(&self, parent: MpLog, name: &[u8]) -> MpLog {
        if !c!(dt_av_recording()) {
            return NoLogger.mp_log_new(parent, name);
        }
        // The root log has no owner, the others belong to it.
        let parent = pointer(parent.id);
        let owner = if name == b"ffmpeg" {
            null_mut()
        } else {
            parent
        };
        let name = cstring(name);
        let log = c!(mp_log_new(owner, parent, name.as_ptr().cast()));
        MpLog {
            id: log.expose_provenance() as u64,
        }
    }

    fn mp_msg_test(&self, log: MpLog, lev: i32) -> bool {
        lev <= c!(mp_msg_level(pointer(log.id)))
    }

    fn talloc_free_log(&self, log: MpLog) {
        c!(ta_free(pointer(log.id)));
    }

    fn write_stderr(&self, text: &[u8]) {
        c!(dt_av_stderr(cstring(text).as_ptr().cast()));
    }

    fn exit(&self, status: i32) {
        c!(dt_av_exit(status));
        AT_EXIT.set(Some(msg::take_captured()));
    }
}
