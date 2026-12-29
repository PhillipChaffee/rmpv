//! The `struct mp_cancel *` a stream holds.
//!
//! `mp_cancel` is ported in `rmpv_misc::thread_tools` with a mutex and a
//! condition variable, which Aeneas does not translate. [`Cancel`] holds the
//! number of the object in a table of [`crate::real`]; the calls `stream/`
//! makes on it are methods of [`crate::host::Host`]. Copying the number is
//! copying the C pointer.

/// `struct mp_cancel *`, possibly NULL: `None`, or the number of the
/// object.
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct Cancel {
    /// The number of the object, `None` for NULL.
    pub ptr: Option<u64>,
}

/// The NULL pointer.
#[must_use]
pub fn cancel_null() -> Cancel {
    Cancel { ptr: None }
}

/// A copy of the pointer.
#[must_use]
pub fn cancel_share(c: &Cancel) -> Cancel {
    Cancel { ptr: c.ptr }
}

/// Whether the pointer is NULL.
#[must_use]
pub fn cancel_is_null(c: &Cancel) -> bool {
    c.ptr.is_none()
}
