//! The `mp_cancel` objects that a [`Cancel`] names, and the calls `stream/`
//! makes on them, which `rmpv_misc::thread_tools` ports.
//!
//! An object lives in a table until its owner frees it: the program frees
//! the ones it made with [`cancel_from`], and [`super::RealHost`] frees the
//! one a backend made when the stream is freed.

use std::sync::Arc;

use rmpv_misc::thread_tools::{self, MpCancel};

use super::client::cancel_fn;
use crate::cancel::Cancel;
use crate::client::StreamCbInfo;
use crate::handle::Table;

static CANCELS: Table<MpCancel> = Table::new();

/// A pointer to a new entry for `c`.
fn new_cancel(c: Arc<MpCancel>) -> Cancel {
    Cancel {
        ptr: Some(CANCELS.insert(c)),
    }
}

/// The object `c` points to.
#[must_use]
pub fn cancel_get(c: &Cancel) -> Option<Arc<MpCancel>> {
    c.ptr.map(|id| CANCELS.get(id))
}

/// A pointer to `c`, valid until [`cancel_free`].
#[must_use]
pub fn cancel_from(c: &Arc<MpCancel>) -> Cancel {
    new_cancel(Arc::clone(c))
}

/// Frees the entry `c` points to, if it is not NULL. The object goes with
/// the last of its `Arc`s.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the caller gives the handle up, as it gives up the pointer after the C frees it"
)]
pub fn cancel_free(c: Cancel) {
    let Cancel { ptr } = c;
    if let Some(id) = ptr {
        CANCELS.release(id);
    }
}

/// `mp_cancel_test`.
#[must_use]
pub fn mp_cancel_test(c: &Cancel) -> bool {
    thread_tools::mp_cancel_test(cancel_get(c).as_deref())
}

/// `mp_cancel_new` followed by `mp_cancel_set_parent(new, parent)` and
/// `mp_cancel_set_cb(new, info.cancel_fn, info.cookie)`.
#[must_use]
pub fn mp_cancel_new_child(parent: &Cancel, info: &StreamCbInfo) -> Cancel {
    let c = thread_tools::mp_cancel_new();
    thread_tools::mp_cancel_set_parent(&c, cancel_get(parent).as_ref());
    if let Some(cb) = cancel_fn(info) {
        thread_tools::mp_cancel_set_cb(&c, Some(Box::new(move || cb())));
    }
    new_cancel(c)
}

/// `mp_cancel_new`. The talloc parent is dropped.
#[must_use]
pub fn mp_cancel_new() -> Cancel {
    new_cancel(thread_tools::mp_cancel_new())
}

/// `mp_cancel_set_parent(slave, parent)`.
///
/// # Panics
///
/// If `slave` is NULL, where the C dereferences it.
pub fn mp_cancel_set_parent(slave: &Cancel, parent: &Cancel) {
    match cancel_get(slave) {
        Some(slave) => thread_tools::mp_cancel_set_parent(&slave, cancel_get(parent).as_ref()),
        None => unreachable!("mp_cancel_set_parent on NULL"),
    }
}

/// `mp_cancel_get_fd`.
///
/// # Panics
///
/// If `c` is NULL, where the C dereferences it.
#[must_use]
pub fn mp_cancel_get_fd(c: &Cancel) -> i32 {
    match cancel_get(c) {
        Some(c) => thread_tools::mp_cancel_get_fd(&c),
        None => unreachable!("mp_cancel_get_fd on NULL"),
    }
}

/// `mp_cancel_wait(c, timeout)`, with the timeout in milliseconds.
///
/// # Panics
///
/// If `c` is NULL, where the C dereferences it.
#[must_use]
pub fn mp_cancel_wait(c: &Cancel, timeout_ms: i32) -> bool {
    match cancel_get(c) {
        Some(c) => thread_tools::mp_cancel_wait(&c, f64::from(timeout_ms) / 1000.0),
        None => unreachable!("mp_cancel_wait on NULL"),
    }
}
