//! What the C and the port log while a test runs them.
//!
//! The C's side is every call of `mp_msg` that `shim/msg_shim.c` recorded,
//! the port's every call of `Host::mp_msg` that `rmpv_common::real::msg`
//! captured. A log is only a number on both sides: the recorder follows no
//! log pointer, so a test may pass any.

use std::ffi::c_void;

use rmpv_common::msg::MpLog;
use rmpv_common::real::msg::{self, Message};
use rmpv_misc_difftest::{c, take_malloced};

/// The same log for both sides.
#[must_use]
pub const fn log_pair(id: u64) -> (*mut c_void, MpLog) {
    (std::ptr::without_provenance_mut(id as usize), MpLog { id })
}

/// Runs `f`, which calls the C, and returns the messages it logged on this
/// thread.
///
/// # Panics
///
/// If the C's `printf` failed on a message.
pub fn c_messages(f: impl FnOnce()) -> Vec<Message> {
    c!(dt_msg_record());
    f();
    let mut len = 0;
    let data = c!(dt_msg_recorded(&raw mut len));
    let record = if data.is_null() {
        Vec::new()
    } else {
        take_malloced(data, len)
    };
    let mut messages = Vec::new();
    let mut rest = &record[..];
    while let Some((head, tail)) = rest.split_at_checked(24) {
        let word = |n: usize| i64::from_ne_bytes(head[8 * n..8 * n + 8].try_into().unwrap());
        let len = usize::try_from(word(2)).unwrap_or_else(|_| panic!("vasprintf failed"));
        messages.push(Message {
            log: word(0) as u64,
            level: word(1) as i32,
            text: tail[..len].to_vec(),
        });
        rest = &tail[len..];
    }
    messages
}

/// Runs `f`, which calls the port, and returns the messages it logged on
/// this thread.
pub fn port_messages(f: impl FnOnce()) -> Vec<Message> {
    msg::capture(true);
    f();
    let messages = msg::take_captured();
    msg::capture(false);
    messages
}
