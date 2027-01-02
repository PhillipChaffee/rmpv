//! The host for a test of `common/av_log.c`: its logger and its process.
//!
//! Both sides call the functions of `shim/av_log_shim.c`, which
//! [`crate::av::recorded`] records. There a log is its name.

use std::cell::RefCell;
use std::ffi::c_int;
use std::ptr::null_mut;

use rmpv_common::real::msg::{self, Message};
use rmpv_common::real::{RealHost, av_log};
use rmpv_misc::cprintf::vsnprintf;
use rmpv_misc_difftest::input::cstring;
use rmpv_misc_difftest::{c, copy_cstr};

use crate::host::prelude::*;
use crate::host::{
    real_av_common, real_av_log, real_demuxer, real_muxer, real_muxer_outside, real_stats,
};
use crate::{number, pointer};

thread_local! {
    static AT_EXIT: RefCell<Option<Vec<Message>>> = const { RefCell::new(None) };
}

/// Says for the calling thread who knows whether the lock is held, and the
/// level of every log.
pub fn setup(locked: extern "C" fn() -> bool, level: c_int) {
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

/// The port's host.
#[derive(Debug, Clone, Copy)]
pub struct AvLogHost;

impl Host for AvLogHost {
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        msg::mp_msg(log, lev, format, args);
    }

    fn global_log(&mut self, global: MpvGlobal) -> MpLog {
        MpLog {
            id: number(c!(dt_global_log(pointer(global.id)))),
        }
    }

    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog {
        // The root log has no owner, the others belong to it.
        let parent = pointer(parent.id);
        let owner = if name == b"ffmpeg" {
            null_mut()
        } else {
            parent
        };
        let name = cstring(name);
        let log = c!(mp_log_new(owner, parent, name.as_ptr().cast()));
        MpLog { id: number(log) }
    }

    fn talloc_free_log(&mut self, log: MpLog) {
        c!(ta_free(pointer(log.id)));
    }

    fn mp_msg_test(&mut self, log: MpLog, lev: i32) -> bool {
        lev <= c!(mp_msg_level(pointer(log.id)))
    }

    fn vfprintf_stderr(&mut self, fmt: &[u8], vl: &[CArg<'_>]) {
        if let Ok(text) = vsnprintf(fmt, vl) {
            c!(dt_av_stderr(cstring(&text).as_ptr().cast()));
        }
    }

    fn exit(&mut self, status: i32) {
        c!(dt_av_exit(status));
        AT_EXIT.set(Some(msg::take_captured()));
    }

    fn mp_get_user_path(&mut self, global: MpvGlobal, path: &[u8]) -> Vec<u8> {
        RealHost.mp_get_user_path(global, path)
    }

    real_av_log!();
    real_av_common!();
    real_muxer!();
    real_muxer_outside!();
    real_demuxer!();
    real_stats!();
}
