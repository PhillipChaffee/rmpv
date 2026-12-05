//! The `AVIOContext *` of libavformat that `stream_lavf.c` keeps, and the
//! constants it passes.
//!
//! The calls into libavformat are methods of [`crate::host::Host`];
//! [`crate::real`] makes them on what the embedding program installed with
//! [`crate::real::avlib::install`].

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

/// `AVIOContext *`, not NULL: the number of the context. One value owns
/// the context; `avio_close` takes it.
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct AvioContext {
    /// The number of the context.
    pub id: u64,
}
