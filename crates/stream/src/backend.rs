//! What a C stream holds as pointers to code and to a backend's data.
//!
//! Aeneas translates no function pointer and no `dyn` object. A pointer to
//! one of mpv's own functions is therefore an enum that names the function,
//! and a call through the pointer is a `match` on the name: the `call_*`
//! functions below. `void *priv` is an enum of the backends' `struct priv`.
//! A backend added to the port adds its variants and its arms here.

use crate::stream::{Stream, StreamOpenArgs};
use crate::{stream_bstr, stream_cb, stream_concat, stream_memory, stream_null, stream_slice};

/// `int (*fill_buffer)(struct stream *s, void *buffer, int max_len)`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum FillBufferFn {
    /// The NULL pointer.
    Null,
    /// `bs_fill_buffer` of `stream_bstr.c`.
    BsFillBuffer,
    /// `fill_buffer` of `stream_cb.c`.
    CbFillBuffer,
    /// `fill_buffer` of `stream_concat.c`.
    ConcatFillBuffer,
    /// `fill_buffer` of `stream_slice.c`.
    SliceFillBuffer,
}

/// `int (*write_buffer)(struct stream *s, void *buffer, int len)`. No ported
/// backend writes yet.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum WriteBufferFn {
    /// The NULL pointer.
    Null,
}

/// `int (*seek)(struct stream *s, int64_t pos)`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum SeekFn {
    /// The NULL pointer.
    Null,
    /// `bs_seek` of `stream_bstr.c`.
    BsSeek,
    /// `seek` of `stream_cb.c`.
    CbSeek,
    /// `seek` of `stream_concat.c`.
    ConcatSeek,
    /// `seek` of `stream_slice.c`.
    SliceSeek,
}

/// `int64_t (*get_size)(struct stream *s)`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum GetSizeFn {
    /// The NULL pointer.
    Null,
    /// `bs_get_size` of `stream_bstr.c`.
    BsGetSize,
    /// `get_size` of `stream_cb.c`.
    CbGetSize,
    /// `get_size` of `stream_concat.c`.
    ConcatGetSize,
    /// `get_size` of `stream_slice.c`.
    SliceGetSize,
}

/// `int (*control)(struct stream *s, int cmd, void *arg)`. No ported
/// backend has one yet.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum ControlFn {
    /// The NULL pointer.
    Null,
}

/// `void (*close)(struct stream *s)`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum CloseFn {
    /// The NULL pointer.
    Null,
    /// `s_close` of `stream_cb.c`.
    CbClose,
    /// `s_close` of `stream_concat.c`.
    ConcatClose,
    /// `s_close` of `stream_slice.c`.
    SliceClose,
}

/// `int (*open)(struct stream *st)` of a `stream_info_t`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum OpenFn {
    /// The NULL pointer.
    Null,
    /// `open_s` of `stream_null.c`.
    NullOpenS,
    /// `open_cb` of `stream_cb.c`.
    CbOpenCb,
}

/// `int (*open2)(struct stream *st, const struct stream_open_args *args)`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum Open2Fn {
    /// The NULL pointer.
    Null,
    /// `open2` of `stream_memory.c`.
    MemoryOpen2,
    /// `open2` of `stream_concat.c`.
    ConcatOpen2,
    /// `open2` of `stream_slice.c`.
    SliceOpen2,
}

/// `char **(*get_protocols)(void)`. Only `stream_lavf.c` has one, and it is
/// not ported yet.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum GetProtocolsFn {
    /// The NULL pointer.
    Null,
}

/// `const stream_info_t *`: which of the `stream_info_*` tables.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum StreamInfoRef {
    /// `&stream_info_memory`.
    Memory,
    /// `&stream_info_null`.
    Null,
    /// `&stream_info_slice`.
    Slicing,
    /// `&stream_info_cb`.
    Cb,
    /// `&stream_info_concat`.
    Concat,
}

/// `stream_info_t`.
#[cfg_attr(not(aeneas), derive(Debug, Clone))]
pub struct StreamInfo {
    /// `name`.
    pub name: Vec<u8>,
    /// `open`.
    pub open: OpenFn,
    /// `open2`.
    pub open2: Open2Fn,
    /// `protocols`: `None` for NULL. The list has no NULL at its end.
    pub protocols: Option<Vec<Vec<u8>>>,
    /// `get_protocols`.
    pub get_protocols: GetProtocolsFn,
    /// `can_write`.
    pub can_write: bool,
    /// `local_fs`.
    pub local_fs: bool,
    /// `stream_origin`.
    pub stream_origin: i32,
}

/// `void *priv` of a stream.
#[cfg_attr(not(aeneas), derive(Debug))]
pub enum Priv {
    /// The NULL pointer.
    Null,
    /// `struct priv` of `stream_bstr.c`.
    Bstr(stream_bstr::Priv),
    /// `struct priv` of `stream_cb.c`.
    Cb(stream_cb::Priv),
    /// `struct priv` of `stream_concat.c`.
    Concat(stream_concat::Priv),
    /// `struct priv` of `stream_slice.c`.
    Slicing(stream_slice::Priv),
}

/// `void *special_arg` of `struct stream_open_args`, by what the backend
/// that reads it expects.
#[cfg_attr(not(aeneas), derive(Debug))]
pub enum SpecialArg {
    /// The NULL pointer.
    Null,
    /// `bstr *` for `stream_memory.c`: the data.
    Bstr(Vec<u8>),
    /// The stream list for `stream_concat.c`. The backend takes the streams
    /// out when it opens and leaves them here when it fails.
    Concat(Vec<Stream>),
}

/// `void *arg` of `stream_control`, by command. No ported backend reads
/// one yet.
#[cfg_attr(not(aeneas), derive(Debug))]
pub enum ControlArg {
    /// The NULL pointer.
    Null,
}

/// `*sinfo`: the table a `const stream_info_t *` points to.
#[must_use]
pub fn stream_info(sinfo: &StreamInfoRef) -> StreamInfo {
    match sinfo {
        StreamInfoRef::Memory => stream_memory::stream_info_memory(),
        StreamInfoRef::Null => stream_null::stream_info_null(),
        StreamInfoRef::Slicing => stream_slice::stream_info_slice(),
        StreamInfoRef::Cb => stream_cb::stream_info_cb(),
        StreamInfoRef::Concat => stream_concat::stream_info_concat(),
    }
}

/// A copy of the pointer.
#[must_use]
pub fn stream_info_ref_copy(sinfo: &StreamInfoRef) -> StreamInfoRef {
    match sinfo {
        StreamInfoRef::Memory => StreamInfoRef::Memory,
        StreamInfoRef::Null => StreamInfoRef::Null,
        StreamInfoRef::Slicing => StreamInfoRef::Slicing,
        StreamInfoRef::Cb => StreamInfoRef::Cb,
        StreamInfoRef::Concat => StreamInfoRef::Concat,
    }
}

/// `sinfo->open(s)`.
///
/// # Panics
///
/// If `open` is NULL.
pub fn call_open(open: &OpenFn, s: &mut Stream) -> i32 {
    match open {
        OpenFn::Null => unreachable!("call through a NULL open"),
        OpenFn::NullOpenS => stream_null::open_s(s),
        OpenFn::CbOpenCb => stream_cb::open_cb(s),
    }
}

/// `sinfo->open2(s, args)`.
///
/// # Panics
///
/// If `open2` is NULL.
pub fn call_open2(open2: &Open2Fn, s: &mut Stream, args: &mut StreamOpenArgs) -> i32 {
    match open2 {
        Open2Fn::Null => unreachable!("call through a NULL open2"),
        Open2Fn::MemoryOpen2 => stream_memory::open2(s, args),
        Open2Fn::ConcatOpen2 => stream_concat::open2(s, args),
        Open2Fn::SliceOpen2 => stream_slice::open2(s, args),
    }
}

/// `sinfo->get_protocols()`.
///
/// # Panics
///
/// If `get_protocols` is NULL.
#[must_use]
pub fn call_get_protocols(get_protocols: &GetProtocolsFn) -> Option<Vec<Vec<u8>>> {
    match get_protocols {
        GetProtocolsFn::Null => unreachable!("call through a NULL get_protocols"),
    }
}

/// `s->fill_buffer(s, buffer, max_len)`.
///
/// # Panics
///
/// If `fill_buffer` is NULL.
pub fn call_fill_buffer(s: &mut Stream, buffer: &mut [u8], max_len: i32) -> i32 {
    match s.fill_buffer {
        FillBufferFn::Null => unreachable!("call through a NULL fill_buffer"),
        FillBufferFn::BsFillBuffer => stream_bstr::bs_fill_buffer(s, buffer, max_len),
        FillBufferFn::CbFillBuffer => stream_cb::fill_buffer(s, buffer, max_len),
        FillBufferFn::ConcatFillBuffer => stream_concat::fill_buffer(s, buffer, max_len),
        FillBufferFn::SliceFillBuffer => stream_slice::fill_buffer(s, buffer, max_len),
    }
}

/// `s->write_buffer(s, buffer, len)`.
///
/// # Panics
///
/// If `write_buffer` is NULL.
pub fn call_write_buffer(s: &mut Stream, _buffer: &[u8], _len: i32) -> i32 {
    match s.write_buffer {
        WriteBufferFn::Null => unreachable!("call through a NULL write_buffer"),
    }
}

/// `s->seek(s, pos)`.
///
/// # Panics
///
/// If `seek` is NULL.
pub fn call_seek(s: &mut Stream, pos: i64) -> i32 {
    match s.seek {
        SeekFn::Null => unreachable!("call through a NULL seek"),
        SeekFn::BsSeek => stream_bstr::bs_seek(s, pos),
        SeekFn::CbSeek => stream_cb::seek(s, pos),
        SeekFn::ConcatSeek => stream_concat::seek(s, pos),
        SeekFn::SliceSeek => stream_slice::seek(s, pos),
    }
}

/// `s->get_size(s)`.
///
/// # Panics
///
/// If `get_size` is NULL.
pub fn call_get_size(s: &mut Stream) -> i64 {
    match s.get_size {
        GetSizeFn::Null => unreachable!("call through a NULL get_size"),
        GetSizeFn::BsGetSize => stream_bstr::bs_get_size(s),
        GetSizeFn::CbGetSize => stream_cb::get_size(s),
        GetSizeFn::ConcatGetSize => stream_concat::get_size(s),
        GetSizeFn::SliceGetSize => stream_slice::get_size(s),
    }
}

/// `s->control(s, cmd, arg)`.
///
/// # Panics
///
/// If `control` is NULL.
pub fn call_control(s: &mut Stream, _cmd: i32, _arg: &mut ControlArg) -> i32 {
    match s.control {
        ControlFn::Null => unreachable!("call through a NULL control"),
    }
}

/// `s->close(s)`.
///
/// # Panics
///
/// If `close` is NULL.
pub fn call_close(s: &mut Stream) {
    match s.close {
        CloseFn::Null => unreachable!("call through a NULL close"),
        CloseFn::CbClose => stream_cb::s_close(s),
        CloseFn::ConcatClose => stream_concat::s_close(s),
        CloseFn::SliceClose => stream_slice::s_close(s),
    }
}

/// The protocol list `stream_create_instance` and the protocol functions
/// walk: what `get_protocols` returns if it is set and returns a list, and
/// `protocols` otherwise.
#[must_use]
pub fn info_protocols(sinfo: &StreamInfo) -> Option<Vec<Vec<u8>>> {
    let get_protocols = if has_get_protocols(sinfo) {
        call_get_protocols(&sinfo.get_protocols)
    } else {
        None
    };
    match get_protocols {
        Some(list) => Some(list),
        None => clone_protocols(&sinfo.protocols),
    }
}

/// `sinfo->get_protocols != NULL`.
#[must_use]
pub fn has_get_protocols(sinfo: &StreamInfo) -> bool {
    match sinfo.get_protocols {
        GetProtocolsFn::Null => false,
    }
}

/// `s->seek != NULL`.
#[must_use]
pub fn has_seek(s: &Stream) -> bool {
    match s.seek {
        SeekFn::Null => false,
        _ => true,
    }
}

/// `s->write_buffer != NULL`.
#[must_use]
pub fn has_write_buffer(s: &Stream) -> bool {
    match s.write_buffer {
        WriteBufferFn::Null => false,
    }
}

/// `s->control != NULL`.
#[must_use]
pub fn has_control(s: &Stream) -> bool {
    match s.control {
        ControlFn::Null => false,
    }
}

/// A copy of a protocol list.
fn clone_protocols(protocols: &Option<Vec<Vec<u8>>>) -> Option<Vec<Vec<u8>>> {
    match protocols {
        Some(list) => {
            let mut copy = Vec::new();
            let mut n = 0;
            while n < list.len() {
                copy.push(list[n].clone());
                n += 1;
            }
            Some(copy)
        }
        None => None,
    }
}
