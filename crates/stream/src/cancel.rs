//! The `struct mp_cancel *` a stream holds.
//!
//! `mp_cancel` is ported in `rmpv_misc::thread_tools` with a mutex and a
//! condition variable, which Aeneas does not translate. [`Cancel`] holds the
//! number of an `Arc<MpCancel>` in a [`crate::handle::Table`], so that Aeneas
//! translates the type; the functions here, which Aeneas keeps opaque, are the
//! calls `stream/` makes on it.

#[cfg(not(aeneas))]
use std::fmt;
use std::sync::Arc;

use rmpv_misc::thread_tools::{self, MpCancel};

use crate::client::StreamCbInfo;
use crate::client::table::cancel_fn;

/// The table and what reaches it, which Charon leaves out: their signatures
/// name `MpCancel`, which it does not translate.
mod table {
    use std::sync::Arc;

    use rmpv_misc::thread_tools::MpCancel;

    use super::Cancel;
    use crate::handle::Table;

    pub(super) static CANCELS: Table<MpCancel> = Table::new();

    /// The object `c` points to.
    pub(super) fn get(c: &Cancel) -> Option<Arc<MpCancel>> {
        c.ptr.map(|id| CANCELS.get(id))
    }

    /// A pointer to `c`.
    pub(super) fn new_cancel(c: Arc<MpCancel>) -> Cancel {
        Cancel {
            ptr: Some(CANCELS.insert(c)),
        }
    }
}

use table::{CANCELS, get, new_cancel};

/// `struct mp_cancel *`, possibly NULL: `None`, or the number of the
/// object in the table.
pub struct Cancel {
    ptr: Option<u64>,
}

impl Drop for Cancel {
    fn drop(&mut self) {
        if let Some(id) = self.ptr {
            CANCELS.release(id);
        }
    }
}

#[cfg(not(aeneas))]
impl fmt::Debug for Cancel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cancel").field("ptr", &self.ptr).finish()
    }
}

#[cfg(not(aeneas))]
impl Clone for Cancel {
    fn clone(&self) -> Self {
        cancel_share(self)
    }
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
    new_cancel(Arc::clone(c))
}

/// A second pointer to the same object.
#[must_use]
pub fn cancel_share(c: &Cancel) -> Cancel {
    Cancel {
        ptr: c.ptr.map(|id| CANCELS.share(id)),
    }
}

/// Whether the pointer is NULL.
#[must_use]
pub fn cancel_is_null(c: &Cancel) -> bool {
    c.ptr.is_none()
}

/// The object, for a caller that triggers it.
#[cfg(not(aeneas))]
#[must_use]
pub fn cancel_get(c: &Cancel) -> Option<Arc<MpCancel>> {
    get(c)
}

/// `mp_cancel_test`.
#[must_use]
pub fn mp_cancel_test(c: &Cancel) -> bool {
    thread_tools::mp_cancel_test(get(c).as_deref())
}

/// `mp_cancel_new` followed by `mp_cancel_set_parent(new, parent)` and
/// `mp_cancel_set_cb(new, info.cancel_fn, info.cookie)`, as `stream_cb.c`
/// chains them. Without a `cancel_fn` no callback is set.
#[must_use]
pub fn mp_cancel_new_child(parent: &Cancel, info: &StreamCbInfo) -> Cancel {
    let c = thread_tools::mp_cancel_new();
    thread_tools::mp_cancel_set_parent(&c, get(parent).as_ref());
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
    match get(slave) {
        Some(slave) => thread_tools::mp_cancel_set_parent(&slave, get(parent).as_ref()),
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
    match get(c) {
        Some(c) => thread_tools::mp_cancel_get_fd(&c),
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
    match get(c) {
        Some(c) => thread_tools::mp_cancel_wait(&c, f64::from(timeout_ms) / 1000.0),
        None => unreachable!("mp_cancel_wait on NULL"),
    }
}
