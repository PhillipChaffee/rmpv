//! `mp_msg` for the files that send messages.
//!
//! A message goes to the logger whose [`LogHost::handle`] the log is. If
//! [`capture`] turned on the calling thread's capture list, it is formatted
//! as `printf` would and put there instead, for the tests.

use std::cell::RefCell;

use rmpv_misc::cprintf::{CArg, vsnprintf};

use crate::msg::{self, MpLog};
use crate::real::logger::LogHost;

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
/// arguments. A format the `printf` stand-in refuses is not captured.
pub fn mp_msg(log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
    if !captured(log, lev, format, args)
        && let Some((mut host, log)) = LogHost::of_handle(log)
    {
        msg::mp_msg(&mut host, log, lev, format, args);
    }
}

/// Puts the message in the capture list, if there is one: whether there is.
fn captured(log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) -> bool {
    CAPTURED.with(|c| {
        let mut list = c.borrow_mut();
        let Some(list) = list.as_mut() else {
            return false;
        };
        if let Ok(text) = vsnprintf(format, args) {
            list.push(Message {
                log: log.id,
                level: lev,
                text,
            });
        }
        true
    })
}
