//! The part of mpv's client API that `stream_cb.c` uses:
//! `mpv_stream_cb_info` (`libmpv/stream_cb.h`) and the open functions a
//! client registers with `mpv_stream_cb_add_ro`.
//!
//! The callbacks are code of the embedding program; calling one is a
//! method of [`crate::host::Host`], as a call through a client's function
//! pointer is a call to unknown code on the C side. A stream keeps the
//! callbacks as a [`StreamCbInfo`]: which of them are set, and the number
//! under which [`crate::real`] keeps them.

/// `MPV_ERROR_LOADING_FAILED`.
pub const MPV_ERROR_LOADING_FAILED: i32 = -13;

/// The `mpv_stream_cb_info` a stream keeps. A field named after a callback
/// is whether its pointer is set. One value owns the callbacks.
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct StreamCbInfo {
    /// The number of the callbacks and their cookie.
    pub id: u64,
    /// `read_fn != NULL`.
    pub read_fn: bool,
    /// `seek_fn != NULL`.
    pub seek_fn: bool,
    /// `size_fn != NULL`.
    pub size_fn: bool,
    /// `close_fn != NULL`.
    pub close_fn: bool,
    /// `cancel_fn != NULL`.
    pub cancel_fn: bool,
}

/// A registered `mpv_stream_cb_open_ro_fn` with its user data, as
/// `mp_streamcb_lookup` returns the two: the global it is registered with,
/// and its place in the global's list.
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct OpenRo {
    /// The number of the global.
    pub global: u64,
    /// The place in the list of registered protocols.
    pub index: usize,
}

/// Whether `info.read_fn` is set.
#[must_use]
pub fn has_read_fn(info: &StreamCbInfo) -> bool {
    info.read_fn
}

/// Whether `info.seek_fn` is set.
#[must_use]
pub fn has_seek_fn(info: &StreamCbInfo) -> bool {
    info.seek_fn
}

/// Whether `info.size_fn` is set.
#[must_use]
pub fn has_size_fn(info: &StreamCbInfo) -> bool {
    info.size_fn
}

/// Whether `info.close_fn` is set.
#[must_use]
pub fn has_close_fn(info: &StreamCbInfo) -> bool {
    info.close_fn
}

/// Whether `info.cancel_fn` is set.
#[must_use]
pub fn has_cancel_fn(info: &StreamCbInfo) -> bool {
    info.cancel_fn
}
