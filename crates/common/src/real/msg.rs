//! Stand-in for mpv's `common/msg.c`, until that file is ported.
//!
//! A message is formatted as `printf` would and handed to the calling
//! thread's capture list, if [`capture`] turned one on; otherwise it is
//! dropped.

use std::cell::RefCell;

use rmpv_misc::cprintf::{CArg, vsnprintf};

use crate::msg::MpLog;

/// One message, as [`take_captured`] returns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The number of the log it was sent to.
    pub log: u64,
    /// Its `MSGL_*` level.
    pub level: i32,
    /// The formatted text.
    pub text: Vec<u8>,
}

thread_local! {
    static CAPTURED: RefCell<Option<Vec<Message>>> = const { RefCell::new(None) };
}

/// Turns the calling thread's capture list on (emptying it) or off.
pub fn capture(on: bool) {
    CAPTURED.with(|c| *c.borrow_mut() = if on { Some(Vec::new()) } else { None });
}

/// Takes the messages captured on the calling thread since the last call.
#[must_use]
pub fn take_captured() -> Vec<Message> {
    CAPTURED.with(|c| {
        c.borrow_mut()
            .as_mut()
            .map(core::mem::take)
            .unwrap_or_default()
    })
}

/// `mp_msg`: `format` and `args` are the `printf` format and its variadic
/// arguments. A format the `printf` stand-in refuses is dropped.
pub fn mp_msg(log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
    CAPTURED.with(|c| {
        if let Some(list) = c.borrow_mut().as_mut()
            && let Ok(text) = vsnprintf(format, args)
        {
            list.push(Message {
                log: log.id,
                level: lev,
                text,
            });
        }
    });
}
