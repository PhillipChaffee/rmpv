//! Stand-in for mpv's `common/msg.c`, which `stream/` logs through.
//!
//! mpv's logger is not ported. A message is formatted as `printf` would and
//! handed to the calling thread's capture list, if [`capture`] turned one
//! on; otherwise it is dropped.

use std::cell::RefCell;

use rmpv_misc::cprintf::{CArg, vsnprintf};

use crate::msg::{MSGL_MAX, MpLog};

/// One message, as [`take_captured`] returns it.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct Message {
    /// The name of the log it was sent to.
    pub prefix: Vec<u8>,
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

/// `mp_null_log`.
#[must_use]
pub fn mp_null_log() -> MpLog {
    MpLog {
        null: true,
        prefix: Vec::new(),
        verbose_prefix: b"global".to_vec(),
        max_level: MSGL_MAX,
    }
}

/// The root log of an `mpv_global`.
#[must_use]
pub fn mp_log_root() -> MpLog {
    MpLog {
        null: false,
        prefix: Vec::new(),
        verbose_prefix: b"global".to_vec(),
        max_level: MSGL_MAX,
    }
}

/// `mp_log_new`: a log named `name` that sends where `parent` sends. The
/// talloc parent is dropped.
///
/// A name that starts with `!` gives a log with
/// no prefix, one that starts with `/` does not inherit the parent's
/// prefix; the verbose prefix inherits it in every case.
#[must_use]
pub fn mp_log_new(parent: &MpLog, name: &[u8]) -> MpLog {
    let (prefix, name) = match name {
        [b'!', name @ ..] => (Vec::new(), name),
        [b'/', name @ ..] => (name.to_vec(), name),
        _ => (join_prefix(&parent.prefix, name), name),
    };
    let mut verbose_prefix = join_prefix(&parent.prefix, name);
    if verbose_prefix.is_empty() {
        verbose_prefix = b"global".to_vec();
    }
    MpLog {
        null: parent.null,
        prefix,
        verbose_prefix,
        max_level: MSGL_MAX,
    }
}

/// `parent/name`, or `name` if the parent has no prefix.
fn join_prefix(parent: &[u8], name: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if !parent.is_empty() {
        out.extend_from_slice(parent);
        out.push(b'/');
    }
    out.extend_from_slice(name);
    out
}

/// `mp_msg_set_max_level`.
pub const fn mp_msg_set_max_level(log: &mut MpLog, lev: i32) {
    log.max_level = lev;
}

/// `mp_msg`: `format` and `args` are the `printf` format and its variadic
/// arguments. A format the `printf` stand-in refuses is dropped.
pub fn mp_msg(log: &MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
    if log.null || lev > log.max_level {
        return;
    }
    CAPTURED.with(|c| {
        if let Some(list) = c.borrow_mut().as_mut()
            && let Ok(text) = vsnprintf(format, args)
        {
            list.push(Message {
                prefix: log.verbose_prefix.clone(),
                level: lev,
                text,
            });
        }
    });
}

/// A copy of the pointer: a log that sends to the same place.
#[must_use]
pub fn mp_log_share(log: &MpLog) -> MpLog {
    MpLog {
        null: log.null,
        prefix: log.prefix.clone(),
        verbose_prefix: log.verbose_prefix.clone(),
        max_level: log.max_level,
    }
}
