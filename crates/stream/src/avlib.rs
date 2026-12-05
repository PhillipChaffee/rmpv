//! What stands for the libavformat library behind [`crate::avio`]: an
//! [`AvFormat`] the embedding program installs with [`install`], as it
//! registers stream callbacks, and the [`Avio`] contexts it opens.
//!
//! Aeneas takes no `dyn` type, so Charon is told to leave the module out.
//! Only `avio`, which is opaque, names it.

use std::sync::{Arc, PoisonError, RwLock};

use crate::av_common::AvDictionary;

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
pub fn install(library: Option<Arc<dyn AvFormat>>) {
    *LIBRARY.write().unwrap_or_else(PoisonError::into_inner) = library;
}

/// The installed library.
pub(crate) fn library() -> Option<Arc<dyn AvFormat>> {
    LIBRARY
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}
