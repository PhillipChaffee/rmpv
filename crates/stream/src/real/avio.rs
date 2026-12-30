//! Stand-in for libavformat as `stream_lavf.c` calls it: `AVIOContext` and
//! the functions on it, and the lists of protocols and demuxers.
//!
//! The crate has no `unsafe`, so it cannot call a C library. What stands
//! for the library is what the embedding program installs with
//! [`crate::real::avlib::install`]: the differential tests install libavformat
//! itself. Without one there are no protocols and every open fails with
//! `AVERROR_PROTOCOL_NOT_FOUND`.

use std::sync::{Arc, Mutex, PoisonError};

use super::avlib::{Avio, library};
use super::cancel::cancel_get;
use super::table::Table;
use crate::av_common::AvDictionary;
use crate::avio::{AVERROR_PROTOCOL_NOT_FOUND, AvioContext};
use crate::cancel::Cancel;

static CONTEXTS: Table<Mutex<Option<Box<dyn Avio>>>> = Table::new();

/// A context that holds `inner`.
fn new_context(inner: Box<dyn Avio>) -> AvioContext {
    AvioContext {
        id: CONTEXTS.insert(Arc::new(Mutex::new(Some(inner)))),
    }
}

/// Runs `f` on the context of `s`.
fn with<R>(s: &AvioContext, f: impl FnOnce(&mut dyn Avio) -> R) -> R {
    let entry = CONTEXTS.get(s.id);
    let mut inner = entry.lock().unwrap_or_else(PoisonError::into_inner);
    inner.as_mut().map_or_else(
        || unreachable!("AVIOContext used after avio_close"),
        |inner| f(inner.as_mut()),
    )
}

/// Frees the entry of `s` without closing the context, as freeing the
/// memory of a stream that holds it does.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the caller gives the handle up, as it gives up the pointer after the C frees it"
)]
pub fn context_free(s: AvioContext) {
    let AvioContext { id } = s;
    CONTEXTS.remove(id);
}

/// `mp_get_lavf_protocols` of `common/av_common.c`, without the NULL at
/// the end of the list.
#[must_use]
pub fn mp_get_lavf_protocols() -> Vec<Vec<u8>> {
    library().map_or_else(Vec::new, |l| l.protocols())
}

/// `mp_get_lavf_demuxers` of `common/av_common.c`, without the NULL at the
/// end of the list.
#[must_use]
pub fn mp_get_lavf_demuxers() -> Vec<Vec<u8>> {
    library().map_or_else(Vec::new, |l| l.demuxers())
}

/// `avio_open2(&s, url, flags, &cb, &dict)` with a `cb` that calls
/// `mp_cancel_test(cancel)`, as `interrupt_cb` of `stream_lavf.c` does:
/// the result and `s`.
pub fn avio_open2(
    url: &[u8],
    flags: i32,
    cancel: &Cancel,
    dict: &mut AvDictionary,
) -> (i32, Option<AvioContext>) {
    let Some(library) = library() else {
        return (AVERROR_PROTOCOL_NOT_FOUND, None);
    };
    let cancel = cancel_get(cancel);
    let interrupt = move || rmpv_misc::thread_tools::mp_cancel_test(cancel.as_deref());
    match library.open2(url, flags, Box::new(interrupt), dict) {
        Ok(inner) => (0, Some(new_context(inner))),
        Err(e) => (e, None),
    }
}

/// `avio_read_partial(s, buf, size)`. `buf` has room for `size` bytes.
#[expect(
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    reason = "a size that is negative or past the buffer is a bug of the caller, and must panic"
)]
pub fn avio_read_partial(s: &AvioContext, buf: &mut [u8], size: i32) -> i32 {
    with(s, |s| s.read_partial(&mut buf[..size as usize]))
}

/// `avio_write(s, buf, size)`.
#[expect(
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    reason = "a size that is negative or past the buffer is a bug of the caller, and must panic"
)]
pub fn avio_write(s: &AvioContext, buf: &[u8], size: i32) {
    with(s, |s| s.write(&buf[..size as usize]));
}

/// `avio_flush`.
pub fn avio_flush(s: &AvioContext) {
    with(s, |s| s.flush());
}

/// `s->error`.
#[must_use]
pub fn avio_error(s: &AvioContext) -> i32 {
    with(s, |s| s.error())
}

/// `avio_seek`.
#[must_use]
pub fn avio_seek(s: &AvioContext, offset: i64, whence: i32) -> i64 {
    with(s, |s| s.seek(offset, whence))
}

/// `avio_size`.
#[must_use]
pub fn avio_size(s: &AvioContext) -> i64 {
    with(s, |s| s.size())
}

/// `avio_close`.
#[must_use]
pub fn avio_close(s: AvioContext) -> i32 {
    let inner = CONTEXTS
        .get(s.id)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    context_free(s);
    let Some(inner) = inner else {
        unreachable!("AVIOContext closed twice")
    };
    inner.close()
}

/// `avio_seek_time`.
#[must_use]
pub fn avio_seek_time(s: &AvioContext, stream_index: i32, timestamp: i64, flags: i32) -> i64 {
    with(s, |s| s.seek_time(stream_index, timestamp, flags))
}

/// `s->av_class != NULL`.
#[must_use]
pub fn avio_has_av_class(s: &AvioContext) -> bool {
    with(s, |s| s.has_av_class())
}

/// `av_opt_get(s, name, AV_OPT_SEARCH_CHILDREN, &out)` and `av_free(out)`:
/// the string, or `None` where the result is negative.
#[must_use]
pub fn av_opt_get(s: &AvioContext, name: &[u8]) -> Option<Vec<u8>> {
    let (r, out) = with(s, |s| s.opt_get(name));
    (r >= 0).then_some(out)
}

/// `av_opt_set(s, name, val, AV_OPT_SEARCH_CHILDREN)`.
#[must_use]
pub fn av_opt_set(s: &AvioContext, name: &[u8], val: &[u8]) -> i32 {
    with(s, |s| s.opt_set(name, val))
}

/// `s->seekable`.
#[must_use]
pub fn avio_seekable(s: &AvioContext) -> i32 {
    with(s, |s| s.seekable())
}

/// `s->read_seek != NULL`.
#[must_use]
pub fn avio_has_read_seek(s: &AvioContext) -> bool {
    with(s, |s| s.has_read_seek())
}

/// What `control` of `stream_lavf.c` computes as `proto` for
/// `STREAM_CTRL_HAS_AVSEEK`: the name of the protocol implementation, from
/// the first child of the context's class. `None` for NULL.
#[must_use]
pub fn avio_protocol_name(s: &AvioContext) -> Option<Vec<u8>> {
    with(s, |s| s.protocol_name())
}
