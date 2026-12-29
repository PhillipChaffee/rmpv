//! What a C stream holds as pointers to code and to a backend's data.
//!
//! Aeneas translates no function pointer and no `dyn` object. A pointer to
//! one of mpv's own functions is therefore an enum that names the function,
//! and a call through the pointer is a `match` on the name: the `call_*`
//! functions below. `void *priv` is an enum of the backends' `struct priv`.
//! A backend added to the port adds its variants and its arms here.

use crate::avio::AvioContext;
use crate::host::Host;
use crate::stream::{Stream, StreamAvseek, StreamOpenArgs};
use crate::tags::MpTags;
use crate::{
    stream_aes_ctr, stream_avdevice, stream_bstr, stream_cb, stream_concat, stream_edl, stream_env,
    stream_file, stream_lavf, stream_memory, stream_mf, stream_mpv, stream_null, stream_slice,
};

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
    /// `fill_buffer` of `stream_file.c`.
    FileFillBuffer,
    /// `fill_buffer` of `stream_aes_ctr.c`.
    AesCtrFillBuffer,
    /// `fill_buffer` of `stream_lavf.c`.
    LavfFillBuffer,
}

/// `int (*write_buffer)(struct stream *s, void *buffer, int len)`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum WriteBufferFn {
    /// The NULL pointer.
    Null,
    /// `write_buffer` of `stream_file.c`.
    FileWriteBuffer,
    /// `write_buffer` of `stream_lavf.c`.
    LavfWriteBuffer,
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
    /// `seek` of `stream_file.c`.
    FileSeek,
    /// `seek` of `stream_aes_ctr.c`.
    AesCtrSeek,
    /// `seek` of `stream_lavf.c`.
    LavfSeek,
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
    /// `get_size` of `stream_file.c`.
    FileGetSize,
    /// `get_size` of `stream_aes_ctr.c`.
    AesCtrGetSize,
    /// `get_size` of `stream_lavf.c`.
    LavfGetSize,
}

/// `int (*control)(struct stream *s, int cmd, void *arg)`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum ControlFn {
    /// The NULL pointer.
    Null,
    /// `control` of `stream_lavf.c`.
    LavfControl,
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
    /// `s_close` of `stream_file.c`.
    FileClose,
    /// `s_close` of `stream_aes_ctr.c`.
    AesCtrClose,
    /// `close_f` of `stream_lavf.c`.
    LavfCloseF,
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
    /// `open_mpv` of `stream_mpv.c`.
    MpvOpenMpv,
    /// `open_f` of `stream_avdevice.c`.
    AvdeviceOpenF,
    /// `mf_stream_open` of `stream_mf.c`.
    MfStreamOpen,
    /// `s_open` of `stream_edl.c`.
    EdlSOpen,
    /// `open_f` of `stream_lavf.c`.
    LavfOpenF,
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
    /// `open_f` of `stream_file.c`.
    FileOpenF,
    /// `open2` of `stream_aes_ctr.c`.
    AesCtrOpen2,
    /// `open2` of `stream_env.c`.
    EnvOpen2,
}

/// `char **(*get_protocols)(void)`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum GetProtocolsFn {
    /// The NULL pointer.
    Null,
    /// `get_safe_protocols` of `stream_lavf.c`.
    LavfGetSafeProtocols,
    /// `get_unsafe_protocols` of `stream_lavf.c`.
    LavfGetUnsafeProtocols,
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
    /// `&stream_info_mpv`.
    Mpv,
    /// `&stream_info_avdevice`.
    Avdevice,
    /// `&stream_info_mf`.
    Mf,
    /// `&stream_info_edl`.
    Edl,
    /// `&stream_info_file`.
    File,
    /// `&stream_info_aes_ctr`.
    AesCtr,
    /// `&stream_info_fd`.
    Fd,
    /// `&stream_info_ffmpeg`.
    Ffmpeg,
    /// `&stream_info_ffmpeg_unsafe`.
    FfmpegUnsafe,
    /// `&stream_info_env`.
    Env,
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
    /// `struct priv` of `stream_file.c`.
    File(stream_file::Priv),
    /// `struct priv` of `stream_aes_ctr.c`.
    AesCtr(stream_aes_ctr::Priv),
    /// The `AVIOContext *` that is the `priv` of `stream_lavf.c`.
    Lavf(AvioContext),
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

/// `void *arg` of `stream_control`, by command.
#[cfg_attr(not(aeneas), derive(Debug))]
pub enum ControlArg {
    /// The NULL pointer.
    Null,
    /// `struct stream_avseek *` for `STREAM_CTRL_AVSEEK`.
    Avseek(StreamAvseek),
    /// `struct mp_tags **` for `STREAM_CTRL_GET_METADATA`: the tags the call
    /// stored, `None` for NULL.
    Metadata(Option<MpTags>),
}

/// `stream_list` of `stream.c`, as the pinned build compiles it.
#[must_use]
pub fn stream_list() -> Vec<StreamInfoRef> {
    let mut list = Vec::new();
    list.push(StreamInfoRef::Mpv);
    list.push(StreamInfoRef::Avdevice);
    list.push(StreamInfoRef::Memory);
    list.push(StreamInfoRef::Null);
    list.push(StreamInfoRef::Mf);
    list.push(StreamInfoRef::Edl);
    list.push(StreamInfoRef::File);
    list.push(StreamInfoRef::Slicing);
    list.push(StreamInfoRef::AesCtr);
    list.push(StreamInfoRef::Fd);
    list.push(StreamInfoRef::Cb);
    list.push(StreamInfoRef::Ffmpeg);
    list.push(StreamInfoRef::FfmpegUnsafe);
    list.push(StreamInfoRef::Env);
    list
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
        StreamInfoRef::Mpv => stream_mpv::stream_info_mpv(),
        StreamInfoRef::Avdevice => stream_avdevice::stream_info_avdevice(),
        StreamInfoRef::Mf => stream_mf::stream_info_mf(),
        StreamInfoRef::Edl => stream_edl::stream_info_edl(),
        StreamInfoRef::File => stream_file::stream_info_file(),
        StreamInfoRef::AesCtr => stream_aes_ctr::stream_info_aes_ctr(),
        StreamInfoRef::Fd => stream_file::stream_info_fd(),
        StreamInfoRef::Ffmpeg => stream_lavf::stream_info_ffmpeg(),
        StreamInfoRef::FfmpegUnsafe => stream_lavf::stream_info_ffmpeg_unsafe(),
        StreamInfoRef::Env => stream_env::stream_info_env(),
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
        StreamInfoRef::Mpv => StreamInfoRef::Mpv,
        StreamInfoRef::Avdevice => StreamInfoRef::Avdevice,
        StreamInfoRef::Mf => StreamInfoRef::Mf,
        StreamInfoRef::Edl => StreamInfoRef::Edl,
        StreamInfoRef::File => StreamInfoRef::File,
        StreamInfoRef::AesCtr => StreamInfoRef::AesCtr,
        StreamInfoRef::Fd => StreamInfoRef::Fd,
        StreamInfoRef::Ffmpeg => StreamInfoRef::Ffmpeg,
        StreamInfoRef::FfmpegUnsafe => StreamInfoRef::FfmpegUnsafe,
        StreamInfoRef::Env => StreamInfoRef::Env,
    }
}

/// `sinfo->open(s)`.
///
/// # Panics
///
/// If `open` is NULL.
pub fn call_open<H: Host>(h: &mut H, open: &OpenFn, s: &mut Stream) -> i32 {
    match open {
        OpenFn::Null => unreachable!("call through a NULL open"),
        OpenFn::NullOpenS => stream_null::open_s(s),
        OpenFn::CbOpenCb => stream_cb::open_cb(h, s),
        OpenFn::MpvOpenMpv => stream_mpv::open_mpv(s),
        OpenFn::AvdeviceOpenF => stream_avdevice::open_f(s),
        OpenFn::MfStreamOpen => stream_mf::mf_stream_open(s),
        OpenFn::EdlSOpen => stream_edl::s_open(s),
        OpenFn::LavfOpenF => stream_lavf::open_f(h, s),
    }
}

/// `sinfo->open2(s, args)`.
///
/// # Panics
///
/// If `open2` is NULL.
pub fn call_open2<H: Host>(
    h: &mut H,
    open2: &Open2Fn,
    s: &mut Stream,
    args: &mut StreamOpenArgs,
) -> i32 {
    match open2 {
        Open2Fn::Null => unreachable!("call through a NULL open2"),
        Open2Fn::MemoryOpen2 => stream_memory::open2(h, s, args),
        Open2Fn::ConcatOpen2 => stream_concat::open2(h, s, args),
        Open2Fn::SliceOpen2 => stream_slice::open2(h, s, args),
        Open2Fn::FileOpenF => stream_file::open_f(h, s, args),
        Open2Fn::AesCtrOpen2 => stream_aes_ctr::open2(h, s, args),
        Open2Fn::EnvOpen2 => stream_env::open2(h, s, args),
    }
}

/// `sinfo->get_protocols()`.
///
/// # Panics
///
/// If `get_protocols` is NULL.
#[must_use]
pub fn call_get_protocols<H: Host>(
    h: &mut H,
    get_protocols: &GetProtocolsFn,
) -> Option<Vec<Vec<u8>>> {
    match get_protocols {
        GetProtocolsFn::Null => unreachable!("call through a NULL get_protocols"),
        GetProtocolsFn::LavfGetSafeProtocols => Some(stream_lavf::get_safe_protocols(h)),
        GetProtocolsFn::LavfGetUnsafeProtocols => Some(stream_lavf::get_unsafe_protocols(h)),
    }
}

/// `s->fill_buffer(s, buffer, max_len)`.
///
/// # Panics
///
/// If `fill_buffer` is NULL.
pub fn call_fill_buffer<H: Host>(
    h: &mut H,
    s: &mut Stream,
    buffer: &mut [u8],
    max_len: i32,
) -> i32 {
    match s.fill_buffer {
        FillBufferFn::Null => unreachable!("call through a NULL fill_buffer"),
        FillBufferFn::BsFillBuffer => stream_bstr::bs_fill_buffer(s, buffer, max_len),
        FillBufferFn::CbFillBuffer => stream_cb::fill_buffer(h, s, buffer, max_len),
        FillBufferFn::ConcatFillBuffer => stream_concat::fill_buffer(h, s, buffer, max_len),
        FillBufferFn::SliceFillBuffer => stream_slice::fill_buffer(h, s, buffer, max_len),
        FillBufferFn::FileFillBuffer => stream_file::fill_buffer(h, s, buffer, max_len),
        FillBufferFn::AesCtrFillBuffer => stream_aes_ctr::fill_buffer(h, s, buffer, max_len),
        FillBufferFn::LavfFillBuffer => stream_lavf::fill_buffer(h, s, buffer, max_len),
    }
}

/// `s->write_buffer(s, buffer, len)`.
///
/// # Panics
///
/// If `write_buffer` is NULL.
pub fn call_write_buffer<H: Host>(h: &mut H, s: &mut Stream, buffer: &[u8], len: i32) -> i32 {
    match s.write_buffer {
        WriteBufferFn::Null => unreachable!("call through a NULL write_buffer"),
        WriteBufferFn::FileWriteBuffer => stream_file::write_buffer(h, s, buffer, len),
        WriteBufferFn::LavfWriteBuffer => stream_lavf::write_buffer(h, s, buffer, len),
    }
}

/// `s->seek(s, pos)`.
///
/// # Panics
///
/// If `seek` is NULL.
pub fn call_seek<H: Host>(h: &mut H, s: &mut Stream, pos: i64) -> i32 {
    match s.seek {
        SeekFn::Null => unreachable!("call through a NULL seek"),
        SeekFn::BsSeek => stream_bstr::bs_seek(s, pos),
        SeekFn::CbSeek => stream_cb::seek(h, s, pos),
        SeekFn::ConcatSeek => stream_concat::seek(h, s, pos),
        SeekFn::SliceSeek => stream_slice::seek(h, s, pos),
        SeekFn::FileSeek => stream_file::seek(h, s, pos),
        SeekFn::AesCtrSeek => stream_aes_ctr::seek(h, s, pos),
        SeekFn::LavfSeek => stream_lavf::seek(h, s, pos),
    }
}

/// `s->get_size(s)`.
///
/// # Panics
///
/// If `get_size` is NULL.
pub fn call_get_size<H: Host>(h: &mut H, s: &mut Stream) -> i64 {
    match s.get_size {
        GetSizeFn::Null => unreachable!("call through a NULL get_size"),
        GetSizeFn::BsGetSize => stream_bstr::bs_get_size(s),
        GetSizeFn::CbGetSize => stream_cb::get_size(h, s),
        GetSizeFn::ConcatGetSize => stream_concat::get_size(s),
        GetSizeFn::SliceGetSize => stream_slice::get_size(h, s),
        GetSizeFn::FileGetSize => stream_file::get_size(h, s),
        GetSizeFn::AesCtrGetSize => stream_aes_ctr::get_size(h, s),
        GetSizeFn::LavfGetSize => stream_lavf::get_size(h, s),
    }
}

/// `s->control(s, cmd, arg)`.
///
/// # Panics
///
/// If `control` is NULL.
pub fn call_control<H: Host>(h: &mut H, s: &mut Stream, cmd: i32, arg: &mut ControlArg) -> i32 {
    match s.control {
        ControlFn::Null => unreachable!("call through a NULL control"),
        ControlFn::LavfControl => stream_lavf::control(h, s, cmd, arg),
    }
}

/// `s->close(s)`.
///
/// # Panics
///
/// If `close` is NULL.
pub fn call_close<H: Host>(h: &mut H, s: &mut Stream) {
    match s.close {
        CloseFn::Null => unreachable!("call through a NULL close"),
        CloseFn::CbClose => stream_cb::s_close(h, s),
        CloseFn::ConcatClose => stream_concat::s_close(h, s),
        CloseFn::SliceClose => stream_slice::s_close(h, s),
        CloseFn::FileClose => stream_file::s_close(h, s),
        CloseFn::AesCtrClose => stream_aes_ctr::s_close(h, s),
        CloseFn::LavfCloseF => stream_lavf::close_f(h, s),
    }
}

/// The protocol list `stream_create_instance` and the protocol functions
/// walk: what `get_protocols` returns if it is set and returns a list, and
/// `protocols` otherwise.
#[must_use]
pub fn info_protocols<H: Host>(h: &mut H, sinfo: &StreamInfo) -> Option<Vec<Vec<u8>>> {
    let get_protocols = if has_get_protocols(sinfo) {
        call_get_protocols(h, &sinfo.get_protocols)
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
        _ => true,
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
        _ => true,
    }
}

/// `s->control != NULL`.
#[must_use]
pub fn has_control(s: &Stream) -> bool {
    match s.control {
        ControlFn::Null => false,
        ControlFn::LavfControl => true,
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
