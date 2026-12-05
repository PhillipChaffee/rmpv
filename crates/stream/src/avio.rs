//! Stand-in for libavformat as `stream_lavf.c` calls it: `AVIOContext` and
//! the functions on it, and the lists of protocols and demuxers.
//!
//! The crate has no `unsafe`, so it cannot call a C library. What stands
//! for the library is an [`AvFormat`] the embedding program installs with
//! [`install`], as it registers stream callbacks: the differential tests
//! install libavformat itself. Without one there are no protocols and
//! every open fails with `AVERROR_PROTOCOL_NOT_FOUND`.
//!
//! Charon is told to keep the module opaque: each function is a declaration
//! without a body, as a call into libavformat is on the C side.

#[cfg(not(aeneas))]
use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

use crate::av_common::AvDictionary;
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

/// `AVIOInterruptCB`: libavformat calls it while it blocks, and gives up
/// when it returns true.
pub type InterruptCb = Box<dyn Fn() -> bool + Send + Sync>;

/// One open `AVIOContext`.
pub trait Avio: Send {
    /// `avio_read_partial(s, buf, buf.len())`.
    fn read_partial(&mut self, buf: &mut [u8]) -> i32;
    /// `avio_write(s, buf, buf.len())`.
    fn write(&mut self, buf: &[u8]);
    /// `avio_flush`.
    fn flush(&mut self);
    /// `s->error`.
    fn error(&self) -> i32;
    /// `avio_seek`.
    fn seek(&mut self, offset: i64, whence: i32) -> i64;
    /// `avio_size`.
    fn size(&mut self) -> i64;
    /// `avio_close`.
    fn close(self: Box<Self>) -> i32;
    /// `avio_seek_time`.
    fn seek_time(&mut self, stream_index: i32, timestamp: i64, flags: i32) -> i64;
    /// `s->av_class != NULL`.
    fn has_av_class(&self) -> bool;
    /// `av_opt_get(s, name, AV_OPT_SEARCH_CHILDREN, &out)`: the result and
    /// the string.
    fn opt_get(&mut self, name: &[u8]) -> (i32, Vec<u8>);
    /// `av_opt_set(s, name, val, AV_OPT_SEARCH_CHILDREN)`.
    fn opt_set(&mut self, name: &[u8], val: &[u8]) -> i32;
    /// `s->seekable`.
    fn seekable(&self) -> i32;
    /// `s->read_seek != NULL`.
    fn has_read_seek(&self) -> bool;
    /// The name of the protocol implementation, which `control` of
    /// `stream_lavf.c` gets from the first child of the context's class;
    /// `None` where the C ends with NULL.
    fn protocol_name(&mut self) -> Option<Vec<u8>>;
}

/// What stands for the libavformat library.
pub trait AvFormat: Send + Sync {
    /// The names `avio_enum_protocols(.., 0)` gives, in its order.
    fn protocols(&self) -> Vec<Vec<u8>>;
    /// The names of the demuxers `av_demuxer_iterate` gives, in its order.
    fn demuxers(&self) -> Vec<Vec<u8>>;
    /// `avio_open2(&s, url, flags, &int_cb, &dict)`: the context, or the
    /// negative error. Options the library takes leave `dict`.
    ///
    /// # Errors
    ///
    /// The `AVERROR` of the failed call.
    fn open2(
        &self,
        url: &[u8],
        flags: i32,
        int_cb: InterruptCb,
        dict: &mut AvDictionary,
    ) -> Result<Box<dyn Avio>, i32>;
}

static LIBRARY: RwLock<Option<Arc<dyn AvFormat>>> = RwLock::new(None);

/// Makes `library` what the functions of this module call, for the whole
/// process. `None` removes it.
#[cfg(not(aeneas))]
pub fn install(library: Option<Arc<dyn AvFormat>>) {
    *LIBRARY.write().unwrap_or_else(PoisonError::into_inner) = library;
}

fn library() -> Option<Arc<dyn AvFormat>> {
    LIBRARY
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// `AVIOContext *`, not NULL.
pub struct AvioContext {
    inner: Box<dyn Avio>,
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
        Ok(inner) => (0, Some(AvioContext { inner })),
        Err(e) => (e, None),
    }
}

/// `avio_read_partial(s, buf, size)`. `buf` has room for `size` bytes.
pub fn avio_read_partial(s: &mut AvioContext, buf: &mut [u8], size: i32) -> i32 {
    s.inner.read_partial(&mut buf[..size as usize])
}

/// `avio_write(s, buf, size)`.
pub fn avio_write(s: &mut AvioContext, buf: &[u8], size: i32) {
    s.inner.write(&buf[..size as usize]);
}

/// `avio_flush`.
pub fn avio_flush(s: &mut AvioContext) {
    s.inner.flush();
}

/// `s->error`.
#[must_use]
pub fn avio_error(s: &AvioContext) -> i32 {
    s.inner.error()
}

/// `avio_seek`.
pub fn avio_seek(s: &mut AvioContext, offset: i64, whence: i32) -> i64 {
    s.inner.seek(offset, whence)
}

/// `avio_size`.
pub fn avio_size(s: &mut AvioContext) -> i64 {
    s.inner.size()
}

/// `avio_close`.
pub fn avio_close(s: AvioContext) -> i32 {
    s.inner.close()
}

/// `avio_seek_time`.
pub fn avio_seek_time(s: &mut AvioContext, stream_index: i32, timestamp: i64, flags: i32) -> i64 {
    s.inner.seek_time(stream_index, timestamp, flags)
}

/// `s->av_class != NULL`.
#[must_use]
pub fn avio_has_av_class(s: &AvioContext) -> bool {
    s.inner.has_av_class()
}

/// `av_opt_get(s, name, AV_OPT_SEARCH_CHILDREN, &out)` and `av_free(out)`:
/// the string, or `None` where the result is negative.
pub fn av_opt_get(s: &mut AvioContext, name: &[u8]) -> Option<Vec<u8>> {
    let (r, out) = s.inner.opt_get(name);
    (r >= 0).then_some(out)
}

/// `av_opt_set(s, name, val, AV_OPT_SEARCH_CHILDREN)`.
pub fn av_opt_set(s: &mut AvioContext, name: &[u8], val: &[u8]) -> i32 {
    s.inner.opt_set(name, val)
}

/// `s->seekable`.
#[must_use]
pub fn avio_seekable(s: &AvioContext) -> i32 {
    s.inner.seekable()
}

/// `s->read_seek != NULL`.
#[must_use]
pub fn avio_has_read_seek(s: &AvioContext) -> bool {
    s.inner.has_read_seek()
}

/// What `control` of `stream_lavf.c` computes as `proto` for
/// `STREAM_CTRL_HAS_AVSEEK`: the name of the protocol implementation, from
/// the first child of the context's class. `None` for NULL.
pub fn avio_protocol_name(s: &mut AvioContext) -> Option<Vec<u8>> {
    s.inner.protocol_name()
}
