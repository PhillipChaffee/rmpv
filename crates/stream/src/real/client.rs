//! The callbacks of a libmpv client (`libmpv/stream_cb.h`) as the
//! embedding program gives them: boxed closures, kept in a table under the
//! number a [`StreamCbInfo`] holds.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use super::global::open_fn;
use super::table::Table;
use crate::client::{OpenRo, StreamCbInfo};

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

static INFOS: Table<Mutex<Callbacks>> = Table::new();

/// Runs `f` on the callbacks of `info`.
fn with<R>(info: &StreamCbInfo, f: impl FnOnce(&mut Callbacks) -> R) -> R {
    let entry = INFOS.get(info.id);
    let mut callbacks = entry.lock().unwrap_or_else(PoisonError::into_inner);
    f(&mut callbacks)
}

/// `info.cancel_fn` with its cookie, if set.
pub(super) fn cancel_fn(info: &StreamCbInfo) -> Option<CancelFn> {
    with(info, |c| c.cancel_fn.clone())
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

/// `info.read_fn(info.cookie, buf, nbytes)`.
///
/// # Panics
///
/// If `read_fn` is NULL, where the C calls through a null pointer.
pub fn read_fn(info: &StreamCbInfo, buf: &mut [u8]) -> i64 {
    with(info, |c| {
        let Some(f) = c.read_fn.as_mut() else {
            unreachable!("read_fn is NULL")
        };
        f(buf)
    })
}

/// `info.seek_fn(info.cookie, offset)`.
///
/// # Panics
///
/// If `seek_fn` is NULL.
#[must_use]
pub fn seek_fn(info: &StreamCbInfo, offset: i64) -> i64 {
    with(info, |c| {
        let Some(f) = c.seek_fn.as_mut() else {
            unreachable!("seek_fn is NULL")
        };
        f(offset)
    })
}

/// `info.size_fn(info.cookie)`.
///
/// # Panics
///
/// If `size_fn` is NULL.
#[must_use]
pub fn size_fn(info: &StreamCbInfo) -> i64 {
    with(info, |c| {
        let Some(f) = c.size_fn.as_mut() else {
            unreachable!("size_fn is NULL")
        };
        f()
    })
}

/// `info.close_fn(info.cookie)`.
///
/// # Panics
///
/// If `close_fn` is NULL.
pub fn close_fn(info: &StreamCbInfo) {
    with(info, |c| match c.close_fn.as_mut() {
        Some(f) => f(),
        None => unreachable!("close_fn is NULL"),
    });
}

/// `open_fn(user_data, uri, &info)`: the result and `info`.
///
/// Where the result is negative `open_cb` reads nothing of `info`, so the
/// callbacks are dropped and the info names none.
#[must_use]
pub fn open_ro_fn(open: &OpenRo, uri: &[u8]) -> (i32, StreamCbInfo) {
    let (r, callbacks) = open_fn(open)(uri);
    if r < 0 {
        return (r, info_of(0, &info_zero()));
    }
    let info = info_of(0, &callbacks);
    let id = INFOS.insert(Arc::new(Mutex::new(callbacks)));
    (r, StreamCbInfo { id, ..info })
}

/// What a [`StreamCbInfo`] numbered `id` records of `callbacks`.
fn info_of(id: u64, callbacks: &Callbacks) -> StreamCbInfo {
    StreamCbInfo {
        id,
        read_fn: callbacks.read_fn.is_some(),
        seek_fn: callbacks.seek_fn.is_some(),
        size_fn: callbacks.size_fn.is_some(),
        close_fn: callbacks.close_fn.is_some(),
        cancel_fn: callbacks.cancel_fn.is_some(),
    }
}

/// Drops the callbacks of `info`, if it names any.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the caller gives the handle up, as it gives up the pointer after the C frees it"
)]
pub fn info_free(info: StreamCbInfo) {
    let StreamCbInfo { id, .. } = info;
    if id != 0 {
        INFOS.remove(id);
    }
}
