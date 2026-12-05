//! The `struct mp_cancel *` a stream holds.
//!
//! `mp_cancel` is ported in `rmpv_misc::thread_tools` with a mutex and a
//! condition variable, which Aeneas does not translate. This module wraps
//! the nullable pointer in a type Aeneas keeps opaque, with the calls
//! `stream/` makes on it.

use std::sync::Arc;

use rmpv_misc::thread_tools::{self, MpCancel};

use crate::client::StreamCbInfo;

/// `struct mp_cancel *`, possibly NULL.
#[cfg_attr(not(aeneas), derive(Debug, Clone))]
pub struct Cancel {
    ptr: Option<Arc<MpCancel>>,
}

/// The NULL pointer.
#[must_use]
pub fn cancel_null() -> Cancel {
    Cancel { ptr: None }
}

/// A pointer to `c`.
#[cfg(not(aeneas))]
#[must_use]
pub fn cancel_from(c: &Arc<MpCancel>) -> Cancel {
    Cancel {
        ptr: Some(Arc::clone(c)),
    }
}

/// A second pointer to the same object.
#[must_use]
pub fn cancel_share(c: &Cancel) -> Cancel {
    Cancel { ptr: c.ptr.clone() }
}

/// Whether the pointer is NULL.
#[must_use]
pub fn cancel_is_null(c: &Cancel) -> bool {
    c.ptr.is_none()
}

/// The object, for a caller that triggers it.
#[cfg(not(aeneas))]
#[must_use]
pub fn cancel_get(c: &Cancel) -> Option<&Arc<MpCancel>> {
    c.ptr.as_ref()
}

/// `mp_cancel_test`.
#[must_use]
pub fn mp_cancel_test(c: &Cancel) -> bool {
    thread_tools::mp_cancel_test(c.ptr.as_deref())
}

/// `mp_cancel_new` followed by `mp_cancel_set_parent(new, parent)` and
/// `mp_cancel_set_cb(new, info.cancel_fn, info.cookie)`, as `stream_cb.c`
/// chains them. Without a `cancel_fn` no callback is set.
#[must_use]
pub fn mp_cancel_new_child(parent: &Cancel, info: &StreamCbInfo) -> Cancel {
    let c = thread_tools::mp_cancel_new();
    thread_tools::mp_cancel_set_parent(&c, parent.ptr.as_ref());
    if let Some(cb) = info.cancel_fn.as_ref() {
        let cb = Arc::clone(cb);
        thread_tools::mp_cancel_set_cb(&c, Some(Box::new(move || cb())));
    }
    Cancel { ptr: Some(c) }
}

/// `mp_cancel_new`. The talloc parent is dropped.
#[must_use]
pub fn mp_cancel_new() -> Cancel {
    Cancel {
        ptr: Some(thread_tools::mp_cancel_new()),
    }
}

/// `mp_cancel_set_parent(slave, parent)`.
///
/// # Panics
///
/// If `slave` is NULL, where the C dereferences it.
pub fn mp_cancel_set_parent(slave: &Cancel, parent: &Cancel) {
    match slave.ptr.as_ref() {
        Some(slave) => thread_tools::mp_cancel_set_parent(slave, parent.ptr.as_ref()),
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
    match c.ptr.as_deref() {
        Some(c) => thread_tools::mp_cancel_get_fd(c),
        None => unreachable!("mp_cancel_get_fd on NULL"),
    }
}

/// `mp_cancel_wait(c, timeout)`, with the timeout in milliseconds where
/// the C has a `double` of seconds: Aeneas takes no floating point.
///
/// # Panics
///
/// If `c` is NULL, where the C dereferences it.
#[must_use]
pub fn mp_cancel_wait(c: &Cancel, timeout_ms: i32) -> bool {
    match c.ptr.as_deref() {
        Some(c) => thread_tools::mp_cancel_wait(c, f64::from(timeout_ms) / 1000.0),
        None => unreachable!("mp_cancel_wait on NULL"),
    }
}
