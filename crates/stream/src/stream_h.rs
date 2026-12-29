//! The types and constants of `stream/stream.h`. `stream` exports them
//! again, next to the functions.

use crate::backend::{
    CloseFn, ControlFn, FillBufferFn, GetSizeFn, Priv, SeekFn, SpecialArg, StreamInfoRef,
    WriteBufferFn,
};
use crate::cancel::Cancel;
use crate::global::MpvGlobal;
use crate::msg::MpLog;

/// `STREAM_BUFFER_SIZE`.
pub const STREAM_BUFFER_SIZE: i32 = 2048;
/// `STREAM_MAX_READ_SIZE`.
pub const STREAM_MAX_READ_SIZE: i32 = i32::MAX - 1;

/// `STREAM_READ`.
pub const STREAM_READ: i32 = 0;
/// `STREAM_WRITE`.
pub const STREAM_WRITE: i32 = 1 << 0;
/// `STREAM_SILENT`.
pub const STREAM_SILENT: i32 = 1 << 1;
/// `STREAM_ORIGIN_DIRECT`.
pub const STREAM_ORIGIN_DIRECT: i32 = 1 << 2;
/// `STREAM_ORIGIN_FS`.
pub const STREAM_ORIGIN_FS: i32 = 2 << 2;
/// `STREAM_ORIGIN_NET`.
pub const STREAM_ORIGIN_NET: i32 = 3 << 2;
/// `STREAM_ORIGIN_UNSAFE`.
pub const STREAM_ORIGIN_UNSAFE: i32 = 4 << 2;
/// `STREAM_ORIGIN_MASK`.
pub const STREAM_ORIGIN_MASK: i32 = 7 << 2;
/// `STREAM_LOCAL_FS_ONLY`.
pub const STREAM_LOCAL_FS_ONLY: i32 = 1 << 5;
/// `STREAM_LESS_NOISE`.
pub const STREAM_LESS_NOISE: i32 = 1 << 6;
/// `STREAM_ALLOW_PARTIAL_READ`.
pub const STREAM_ALLOW_PARTIAL_READ: i32 = 1 << 7;
/// `STREAM_READ_FILE_FLAGS_DEFAULT`.
pub const STREAM_READ_FILE_FLAGS_DEFAULT: i32 =
    STREAM_ORIGIN_DIRECT | STREAM_READ | STREAM_LOCAL_FS_ONLY | STREAM_LESS_NOISE;

/// `STREAM_UNSAFE`.
pub const STREAM_UNSAFE: i32 = -3;
/// `STREAM_NO_MATCH`.
pub const STREAM_NO_MATCH: i32 = -2;
/// `STREAM_UNSUPPORTED`.
pub const STREAM_UNSUPPORTED: i32 = -1;
/// `STREAM_ERROR`.
pub const STREAM_ERROR: i32 = 0;
/// `STREAM_OK`.
pub const STREAM_OK: i32 = 1;
/// `STREAM_EOF`.
pub const STREAM_EOF: i32 = -256;

/// `STREAM_CTRL_AVSEEK`.
pub const STREAM_CTRL_AVSEEK: i32 = 0;
/// `STREAM_CTRL_HAS_AVSEEK`.
pub const STREAM_CTRL_HAS_AVSEEK: i32 = 1;
/// `STREAM_CTRL_GET_METADATA`.
pub const STREAM_CTRL_GET_METADATA: i32 = 2;

/// `struct stream_avseek`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub struct StreamAvseek {
    /// `stream_index`.
    pub stream_index: i32,
    /// `timestamp`.
    pub timestamp: i64,
    /// `flags`.
    pub flags: i32,
}

/// `STREAM_MIN_BUFFER_SIZE`.
pub const STREAM_MIN_BUFFER_SIZE: i32 = STREAM_BUFFER_SIZE * 2;
/// `STREAM_MAX_BUFFER_SIZE`.
pub const STREAM_MAX_BUFFER_SIZE: i32 = 512 * 1024 * 1024;

/// `struct stream_opts`, the option group `stream_conf`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub struct StreamOpts {
    /// `--stream-buffer-size`.
    pub buffer_size: i64,
    /// `--load-unsafe-playlists`.
    pub load_unsafe_playlists: bool,
}

/// The `defaults` of `stream_conf`.
#[must_use]
pub fn stream_opts_default() -> StreamOpts {
    StreamOpts {
        buffer_size: 128 * 1024,
        load_unsafe_playlists: false,
    }
}

/// `struct stream`.
///
/// A `char *` that may be NULL is an `Option`; `url` and `path` are set
/// when the stream is created. The bit-fields are `bool`s. `buffer` is
/// empty where the C pointer is NULL, and otherwise `buffer_mask + 1` bytes
/// long.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct Stream {
    /// `info`.
    pub info: StreamInfoRef,

    /// `fill_buffer`.
    pub fill_buffer: FillBufferFn,
    /// `write_buffer`.
    pub write_buffer: WriteBufferFn,
    /// `seek`.
    pub seek: SeekFn,
    /// `get_size`.
    pub get_size: GetSizeFn,
    /// `control`.
    pub control: ControlFn,
    /// `close`.
    pub close: CloseFn,

    /// `pos`.
    pub pos: i64,
    /// `eof`.
    pub eof: i32,
    /// `mode`.
    pub mode: i32,
    /// `stream_origin`.
    pub stream_origin: i32,
    /// `priv`.
    pub priv_: Priv,
    /// `url`.
    pub url: Vec<u8>,
    /// `path`.
    pub path: Vec<u8>,
    /// `effective_url`.
    pub effective_url: Option<Vec<u8>>,
    /// `mime_type`.
    pub mime_type: Option<Vec<u8>>,
    /// `server_filename`.
    pub server_filename: Option<Vec<u8>>,
    /// `demuxer`.
    pub demuxer: Option<Vec<u8>>,
    /// `lavf_type`.
    pub lavf_type: Option<Vec<u8>>,
    /// `streaming`.
    pub streaming: bool,
    /// `seekable`.
    pub seekable: bool,
    /// `fast_skip`.
    pub fast_skip: bool,
    /// `is_network`.
    pub is_network: bool,
    /// `is_local_fs`.
    pub is_local_fs: bool,
    /// `is_directory`.
    pub is_directory: bool,
    /// `is_regular`.
    pub is_regular: bool,
    /// `access_references`.
    pub access_references: bool,
    /// `allow_partial_read`.
    pub allow_partial_read: bool,
    /// `autoprobed`.
    pub autoprobed: bool,
    /// `log`.
    pub log: MpLog,
    /// `global`.
    pub global: MpvGlobal,

    /// `cancel`.
    pub cancel: Cancel,

    /// `total_unbuffered_read_bytes`.
    pub total_unbuffered_read_bytes: u64,
    /// `total_stream_seeks`.
    pub total_stream_seeks: u64,

    /// `requested_buffer_size`.
    pub requested_buffer_size: i32,

    /// `buf_start`.
    pub buf_start: u32,
    /// `buf_cur`.
    pub buf_cur: u32,
    /// `buf_end`.
    pub buf_end: u32,

    /// `buffer_mask`.
    pub buffer_mask: u32,
    /// `buffer`.
    pub buffer: Vec<u8>,
}

/// `struct stream_open_args`.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct StreamOpenArgs {
    /// `global`.
    pub global: MpvGlobal,
    /// `cancel`.
    pub cancel: Cancel,
    /// `url`: a C string.
    pub url: Vec<u8>,
    /// `flags`.
    pub flags: i32,
    /// `sinfo`: `None` for NULL.
    pub sinfo: Option<StreamInfoRef>,
    /// `special_arg`.
    pub special_arg: SpecialArg,
}

/// `talloc_zero(NULL, stream_t)` and the assignments that give the fields
/// without a zero value theirs: every other field is 0, false or NULL.
#[must_use]
pub fn stream_zeroed(
    info: StreamInfoRef,
    url: Vec<u8>,
    path: Vec<u8>,
    log: MpLog,
    g: MpvGlobal,
    cancel: Cancel,
) -> Stream {
    Stream {
        info,
        fill_buffer: FillBufferFn::Null,
        write_buffer: WriteBufferFn::Null,
        seek: SeekFn::Null,
        get_size: GetSizeFn::Null,
        control: ControlFn::Null,
        close: CloseFn::Null,
        pos: 0,
        eof: 0,
        mode: 0,
        stream_origin: 0,
        priv_: Priv::Null,
        url,
        path,
        effective_url: None,
        mime_type: None,
        server_filename: None,
        demuxer: None,
        lavf_type: None,
        streaming: false,
        seekable: false,
        fast_skip: false,
        is_network: false,
        is_local_fs: false,
        is_directory: false,
        is_regular: false,
        access_references: false,
        allow_partial_read: false,
        autoprobed: false,
        log,
        global: g,
        cancel,
        total_unbuffered_read_bytes: 0,
        total_stream_seeks: 0,
        requested_buffer_size: 0,
        buf_start: 0,
        buf_cur: 0,
        buf_end: 0,
        buffer_mask: 0,
        buffer: Vec::new(),
    }
}
