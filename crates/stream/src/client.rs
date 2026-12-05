//! Stand-in for the part of mpv's client API that `stream_cb.c` uses:
//! `mpv_stream_cb_info` (`libmpv/stream_cb.h`) and the callbacks a client
//! registers with `mpv_stream_cb_add_ro`.
//!
//! The callbacks are code of the embedding program. Here they are boxed
//! closures, which Aeneas does not translate, so the module is opaque to it:
//! each call of a callback is a declaration without a body, as a call
//! through a client's function pointer is on the C side. A stream keeps
//! the callbacks as a [`StreamCbInfo`], the number of an entry in a
//! [`crate::handle::Table`], which Aeneas translates.

#[cfg(not(aeneas))]
use std::fmt;
use std::sync::Arc;

/// `MPV_ERROR_LOADING_FAILED`.
pub const MPV_ERROR_LOADING_FAILED: i32 = -13;

/// `mpv_stream_cb_read_fn` with its cookie: fills the buffer, returns the
/// number of bytes, 0 at the end, or a negative value on an error.
pub type ReadFn = Box<dyn FnMut(&mut [u8]) -> i64 + Send>;
/// `mpv_stream_cb_seek_fn` with its cookie.
pub type SeekFn = Box<dyn FnMut(i64) -> i64 + Send>;
/// `mpv_stream_cb_size_fn` with its cookie.
pub type SizeFn = Box<dyn FnMut() -> i64 + Send>;
/// `mpv_stream_cb_close_fn` with its cookie.
pub type CloseFn = Box<dyn FnMut() + Send>;
/// `mpv_stream_cb_cancel_fn` with its cookie. Another thread may call it.
pub type CancelFn = Arc<dyn Fn() + Send + Sync>;
/// `mpv_stream_cb_open_ro_fn` with its user data: gets the URL, returns
/// the C function's result and what it stored in `*info`.
pub type OpenRoFn = Arc<dyn Fn(&[u8]) -> (i32, Callbacks) + Send + Sync>;

/// `mpv_stream_cb_info` as the client fills it. A callback that is `None`
/// is a NULL pointer; the `cookie` is whatever the closures captured.
pub struct Callbacks {
    /// `read_fn`.
    pub read_fn: Option<ReadFn>,
    /// `seek_fn`.
    pub seek_fn: Option<SeekFn>,
    /// `size_fn`.
    pub size_fn: Option<SizeFn>,
    /// `close_fn`.
    pub close_fn: Option<CloseFn>,
    /// `cancel_fn`.
    pub cancel_fn: Option<CancelFn>,
}

#[cfg(not(aeneas))]
impl fmt::Debug for Callbacks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Callbacks")
            .field("read_fn", &self.read_fn.is_some())
            .field("seek_fn", &self.seek_fn.is_some())
            .field("size_fn", &self.size_fn.is_some())
            .field("close_fn", &self.close_fn.is_some())
            .field("cancel_fn", &self.cancel_fn.is_some())
            .finish()
    }
}

/// The table and what reaches it, which Charon leaves out: their signatures
/// name closures.
pub(crate) mod table {
    use std::sync::{Arc, Mutex, PoisonError};

    use super::{Callbacks, CancelFn, StreamCbInfo};
    use crate::handle::Table;

    pub(super) static INFOS: Table<Mutex<Callbacks>> = Table::new();

    /// The info that holds `callbacks`.
    pub(super) fn new_info(callbacks: Callbacks) -> StreamCbInfo {
        StreamCbInfo {
            id: INFOS.insert(Arc::new(Mutex::new(callbacks))),
        }
    }

    /// Runs `f` on the callbacks of `info`.
    pub(super) fn with<R>(info: &StreamCbInfo, f: impl FnOnce(&mut Callbacks) -> R) -> R {
        let entry = INFOS.get(info.id);
        let mut callbacks = entry.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut callbacks)
    }

    /// `info.cancel_fn` with its cookie, if set.
    pub(crate) fn cancel_fn(info: &StreamCbInfo) -> Option<CancelFn> {
        with(info, |c| c.cancel_fn.clone())
    }
}

use table::{INFOS, with};

/// The `mpv_stream_cb_info` a stream keeps: the number of its
/// [`Callbacks`] in a table. One value owns the entry.
pub struct StreamCbInfo {
    id: u64,
}

impl Drop for StreamCbInfo {
    fn drop(&mut self) {
        INFOS.release(self.id);
    }
}

#[cfg(not(aeneas))]
impl fmt::Debug for StreamCbInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        with(self, |c| fmt::Debug::fmt(c, f))
    }
}

/// `(mpv_stream_cb_info){0}`.
#[must_use]
pub fn info_zero() -> Callbacks {
    Callbacks {
        read_fn: None,
        seek_fn: None,
        size_fn: None,
        close_fn: None,
        cancel_fn: None,
    }
}

/// Whether `info.read_fn` is set.
#[must_use]
pub fn has_read_fn(info: &StreamCbInfo) -> bool {
    with(info, |c| c.read_fn.is_some())
}

/// Whether `info.seek_fn` is set.
#[must_use]
pub fn has_seek_fn(info: &StreamCbInfo) -> bool {
    with(info, |c| c.seek_fn.is_some())
}

/// Whether `info.size_fn` is set.
#[must_use]
pub fn has_size_fn(info: &StreamCbInfo) -> bool {
    with(info, |c| c.size_fn.is_some())
}

/// Whether `info.close_fn` is set.
#[must_use]
pub fn has_close_fn(info: &StreamCbInfo) -> bool {
    with(info, |c| c.close_fn.is_some())
}

/// Whether `info.cancel_fn` is set.
#[must_use]
pub fn has_cancel_fn(info: &StreamCbInfo) -> bool {
    with(info, |c| c.cancel_fn.is_some())
}

/// `info.read_fn(info.cookie, buf, nbytes)`. `buf` is the `nbytes` bytes
/// the callback may write.
///
/// # Panics
///
/// If `read_fn` is NULL, where the C calls through a null pointer.
pub fn read_fn(info: &mut StreamCbInfo, buf: &mut [u8]) -> i64 {
    with(info, |c| match c.read_fn.as_mut() {
        Some(f) => f(buf),
        None => unreachable!("read_fn is NULL"),
    })
}

/// `info.seek_fn(info.cookie, offset)`.
///
/// # Panics
///
/// If `seek_fn` is NULL.
pub fn seek_fn(info: &mut StreamCbInfo, offset: i64) -> i64 {
    with(info, |c| match c.seek_fn.as_mut() {
        Some(f) => f(offset),
        None => unreachable!("seek_fn is NULL"),
    })
}

/// `info.size_fn(info.cookie)`.
///
/// # Panics
///
/// If `size_fn` is NULL.
pub fn size_fn(info: &mut StreamCbInfo) -> i64 {
    with(info, |c| match c.size_fn.as_mut() {
        Some(f) => f(),
        None => unreachable!("size_fn is NULL"),
    })
}

/// `info.close_fn(info.cookie)`.
///
/// # Panics
///
/// If `close_fn` is NULL.
pub fn close_fn(info: &mut StreamCbInfo) {
    with(info, |c| match c.close_fn.as_mut() {
        Some(f) => f(),
        None => unreachable!("close_fn is NULL"),
    });
}

/// A registered `mpv_stream_cb_open_ro_fn` with its user data, as
/// `mp_streamcb_lookup` returns the two.
pub struct OpenRo {
    /// The function and what it captured.
    pub open_fn: OpenRoFn,
}

#[cfg(not(aeneas))]
impl fmt::Debug for OpenRo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenRo").finish_non_exhaustive()
    }
}

/// `open_fn(user_data, uri, &info)`: the result and `info`.
#[must_use]
pub fn open_ro_fn(open: &OpenRo, uri: &[u8]) -> (i32, StreamCbInfo) {
    let (r, callbacks) = (open.open_fn)(uri);
    (r, table::new_info(callbacks))
}
