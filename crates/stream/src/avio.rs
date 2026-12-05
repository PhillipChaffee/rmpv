//! Stand-in for libavformat as `stream_lavf.c` calls it: `AVIOContext` and
//! the functions on it, and the lists of protocols and demuxers.
//!
//! The crate has no `unsafe`, so it cannot call a C library. What stands
//! for the library is what the embedding program installs with
//! [`crate::avlib::install`]: the differential tests install libavformat
//! itself. Without one there are no protocols and every open fails with
//! `AVERROR_PROTOCOL_NOT_FOUND`.
//!
//! Charon is told to keep the module opaque: each function is a declaration
//! without a body, as a call into libavformat is on the C side.

#[cfg(not(aeneas))]
use std::fmt;

use crate::av_common::AvDictionary;
use crate::avlib::library;
use crate::cancel::{Cancel, cancel_share, mp_cancel_test};

/// `AVERROR_PROTOCOL_NOT_FOUND`.
pub const AVERROR_PROTOCOL_NOT_FOUND: i32 = -0x4F52_50F8;
/// `AVIO_FLAG_READ`.
pub const AVIO_FLAG_READ: i32 = 1;
/// `AVIO_FLAG_WRITE`.
pub const AVIO_FLAG_WRITE: i32 = 2;
/// `AVIO_SEEKABLE_NORMAL`.
pub const AVIO_SEEKABLE_NORMAL: i32 = 1;
/// `SEEK_SET`.
pub const SEEK_SET: i32 = 0;

/// The table and what reaches it, which Charon leaves out: their signatures
/// name `dyn Avio`, which Aeneas does not translate.
mod table {
    use std::sync::{Arc, Mutex, PoisonError};

    use super::AvioContext;
    use crate::avlib::Avio;
    use crate::handle::Table;

    pub(super) static CONTEXTS: Table<Mutex<Option<Box<dyn Avio>>>> = Table::new();

    /// A context that holds `inner`.
    pub(super) fn new_context(inner: Box<dyn Avio>) -> AvioContext {
        AvioContext {
            id: CONTEXTS.insert(Arc::new(Mutex::new(Some(inner)))),
        }
    }

    /// Runs `f` on the context of `s`.
    pub(super) fn with<R>(s: &AvioContext, f: impl FnOnce(&mut dyn Avio) -> R) -> R {
        let entry = CONTEXTS.get(s.id);
        let mut inner = entry.lock().unwrap_or_else(PoisonError::into_inner);
        match inner.as_mut() {
            Some(inner) => f(inner.as_mut()),
            None => unreachable!("AVIOContext used after avio_close"),
        }
    }

    /// Takes the context out of `s`, for `avio_close`.
    pub(super) fn take(s: &AvioContext) -> Box<dyn Avio> {
        let inner = CONTEXTS
            .get(s.id)
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        match inner {
            Some(inner) => inner,
            None => unreachable!("AVIOContext closed twice"),
        }
    }
}

use table::{CONTEXTS, new_context, take, with};

/// `AVIOContext *`, not NULL: the number of the context in a table, so
/// that Aeneas translates the type. One value owns the entry; the entry is
/// empty once [`avio_close`] took the context out.
pub struct AvioContext {
    id: u64,
}

impl Drop for AvioContext {
    fn drop(&mut self) {
        CONTEXTS.release(self.id);
    }
}

#[cfg(not(aeneas))]
impl fmt::Debug for AvioContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AvioContext").finish_non_exhaustive()
    }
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
    let cancel = cancel_share(cancel);
    match library.open2(url, flags, Box::new(move || mp_cancel_test(&cancel)), dict) {
        Ok(inner) => (0, Some(new_context(inner))),
        Err(e) => (e, None),
    }
}

/// `avio_read_partial(s, buf, size)`. `buf` has room for `size` bytes.
pub fn avio_read_partial(s: &mut AvioContext, buf: &mut [u8], size: i32) -> i32 {
    with(s, |s| s.read_partial(&mut buf[..size as usize]))
}

/// `avio_write(s, buf, size)`.
pub fn avio_write(s: &mut AvioContext, buf: &[u8], size: i32) {
    with(s, |s| s.write(&buf[..size as usize]));
}

/// `avio_flush`.
pub fn avio_flush(s: &mut AvioContext) {
    with(s, |s| s.flush());
}

/// `s->error`.
#[must_use]
pub fn avio_error(s: &AvioContext) -> i32 {
    with(s, |s| s.error())
}

/// `avio_seek`.
pub fn avio_seek(s: &mut AvioContext, offset: i64, whence: i32) -> i64 {
    with(s, |s| s.seek(offset, whence))
}

/// `avio_size`.
pub fn avio_size(s: &mut AvioContext) -> i64 {
    with(s, |s| s.size())
}

/// `avio_close`.
#[must_use]
pub fn avio_close(s: AvioContext) -> i32 {
    let inner = take(&s);
    drop(s);
    inner.close()
}

/// `avio_seek_time`.
pub fn avio_seek_time(s: &mut AvioContext, stream_index: i32, timestamp: i64, flags: i32) -> i64 {
    with(s, |s| s.seek_time(stream_index, timestamp, flags))
}

/// `s->av_class != NULL`.
#[must_use]
pub fn avio_has_av_class(s: &AvioContext) -> bool {
    with(s, |s| s.has_av_class())
}

/// `av_opt_get(s, name, AV_OPT_SEARCH_CHILDREN, &out)` and `av_free(out)`:
/// the string, or `None` where the result is negative.
pub fn av_opt_get(s: &mut AvioContext, name: &[u8]) -> Option<Vec<u8>> {
    let (r, out) = with(s, |s| s.opt_get(name));
    (r >= 0).then_some(out)
}

/// `av_opt_set(s, name, val, AV_OPT_SEARCH_CHILDREN)`.
pub fn av_opt_set(s: &mut AvioContext, name: &[u8], val: &[u8]) -> i32 {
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
pub fn avio_protocol_name(s: &mut AvioContext) -> Option<Vec<u8>> {
    with(s, |s| s.protocol_name())
}
