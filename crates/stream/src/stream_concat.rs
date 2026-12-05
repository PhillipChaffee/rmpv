//! Port of `stream/stream_concat.c`.

use rmpv_misc::cprintf::CArg;

use crate::backend::{
    self, CloseFn, FillBufferFn, GetProtocolsFn, GetSizeFn, Open2Fn, OpenFn, SeekFn, SpecialArg,
    StreamInfo, StreamInfoRef,
};
use crate::cancel::{Cancel, cancel_share};
use crate::global::{MpvGlobal, global_share};
use crate::host::Host;
use crate::msg::{MSGL_FATAL, MSGL_WARN};
use crate::stream::{
    STREAM_ERROR, STREAM_OK, STREAM_ORIGIN_DIRECT, STREAM_ORIGIN_FS, STREAM_ORIGIN_NET,
    STREAM_ORIGIN_UNSAFE, STREAM_READ, STREAM_SILENT, Stream, StreamOpenArgs, stream_close,
    stream_create_with_args, stream_get_size, stream_read_partial, stream_seek, stream_tell,
};

/// `struct priv`. `num_streams` is the length of `streams`.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct Priv {
    /// `streams`.
    pub streams: Vec<Stream>,
    /// `size`.
    pub size: i64,
    /// `cur`.
    pub cur: i32,
}

/// `fill_buffer`. `buffer` has room for `len` bytes.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn fill_buffer<H: Host>(h: &mut H, s: &mut Stream, buffer: &mut [u8], len: i32) -> i32 {
    let seekable = s.seekable;
    match &mut s.priv_ {
        backend::Priv::Concat(p) => {
            let mut res = 0;
            let mut done = false;
            while !done {
                res = stream_read_partial(h, &mut p.streams[p.cur as usize], buffer, len);
                if res != 0 || p.cur == p.streams.len() as i32 - 1 {
                    done = true;
                } else {
                    p.cur += 1;
                    if seekable {
                        stream_seek(h, &mut p.streams[p.cur as usize], 0);
                    }
                }
            }
            res
        }
        _ => unreachable!("not a stream_concat stream"),
    }
}

/// The loop of `seek`: sets `p->cur` to the last stream whose start is at
/// or before `newpos` and returns that start, `base_pos`.
///
/// `next_pos` and `base_pos` are the C's locals, which start at 0. They are
/// parameters because Aeneas finds no fixed point for this loop when the
/// two start as constants.
fn seek_find<H: Host>(h: &mut H, p: &mut Priv, newpos: i64, next_pos: i64, base_pos: i64) -> i64 {
    let mut next_pos = next_pos;
    let mut base_pos = base_pos;

    let mut n: i32 = 0;
    let mut done = false;
    while !done && n < p.streams.len() as i32 {
        if next_pos > newpos {
            done = true;
        } else {
            base_pos = next_pos;
            p.cur = n;

            let size = stream_get_size(h, &mut p.streams[n as usize]);
            if size < 0 {
                done = true;
            } else {
                next_pos = base_pos + size;
                n += 1;
            }
        }
    }
    base_pos
}

/// `seek`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn seek<H: Host>(h: &mut H, s: &mut Stream, newpos: i64) -> i32 {
    match &mut s.priv_ {
        backend::Priv::Concat(p) => {
            let base_pos = seek_find(h, p, newpos, 0, 0);

            let ok = stream_seek(h, &mut p.streams[p.cur as usize], newpos - base_pos);
            s.pos = base_pos + stream_tell(&p.streams[p.cur as usize]);
            if ok { 1 } else { 0 }
        }
        _ => unreachable!("not a stream_concat stream"),
    }
}

/// `get_size`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn get_size(s: &mut Stream) -> i64 {
    match &s.priv_ {
        backend::Priv::Concat(p) => p.size,
        _ => unreachable!("not a stream_concat stream"),
    }
}

/// `s_close`. Each sub-stream is closed here, where the C calls
/// `free_stream`, and freed with the list.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn s_close<H: Host>(h: &mut H, s: &mut Stream) {
    match &mut s.priv_ {
        backend::Priv::Concat(p) => {
            let mut n = 0;
            while n < p.streams.len() {
                stream_close(h, &mut p.streams[n]);
                n += 1;
            }
            p.streams = Vec::new();
        }
        _ => unreachable!("not a stream_concat stream"),
    }
}

/// `combine_origin`.
#[must_use]
pub fn combine_origin(cur: i32, new: i32) -> i32 {
    if cur == STREAM_ORIGIN_UNSAFE || new == STREAM_ORIGIN_UNSAFE {
        return STREAM_ORIGIN_UNSAFE;
    }
    if cur == STREAM_ORIGIN_NET || new == STREAM_ORIGIN_NET {
        return STREAM_ORIGIN_NET;
    }
    if cur == STREAM_ORIGIN_FS || new == STREAM_ORIGIN_FS {
        return STREAM_ORIGIN_FS;
    }
    new
}

/// The loop of `open2` over the sub-streams: false where the C returns
/// `STREAM_ERROR` from inside it. Sets `seekable` and `stream_origin` of
/// `stream` and returns the size for `p->size`.
fn open2_scan<H: Host>(h: &mut H, st: &mut Stream, list: &mut [Stream]) -> (bool, i64) {
    let mut size_sum: i64 = 0;
    let mut ok = true;
    let num_streams = list.len() as i32;
    let mut n: i32 = 0;
    while ok && n < num_streams {
        let sub = &mut list[n as usize];
        if sub.is_directory {
            h.mp_msg(
                &st.log,
                MSGL_FATAL,
                b"Sub stream %d is a directory.\n",
                &[CArg::Int(n)],
            );
            ok = false;
        } else {
            size_sum = open2_sub(h, st, sub, n, n != num_streams - 1, size_sum);
            n += 1;
        }
    }
    (ok, size_sum)
}

/// The body of the loop of `open2` for a sub-stream that is not a
/// directory. `p_size` is `p->size` before; returns it after.
fn open2_sub<H: Host>(
    h: &mut H,
    st: &mut Stream,
    sub: &mut Stream,
    n: i32,
    not_last: bool,
    p_size: i64,
) -> i64 {
    let mut size_sum = p_size;
    let size = stream_get_size(h, sub);
    if not_last && size < 0 {
        h.mp_msg(
            &st.log,
            MSGL_WARN,
            b"Sub stream %d has unknown size.\n",
            &[CArg::Int(n)],
        );
        st.seekable = false;
        size_sum = -1;
    } else if size >= 0 && size_sum >= 0 {
        size_sum += size;
    }

    if !sub.seekable {
        st.seekable = false;
    }

    st.stream_origin = combine_origin(st.stream_origin, sub.stream_origin);
    size_sum
}

/// The error of `open2` for a NULL or empty list.
fn no_sub_streams<H: Host>(h: &mut H, st: &Stream) -> i32 {
    h.mp_msg(&st.log, MSGL_FATAL, b"No sub-streams.\n", &[]);
    STREAM_ERROR
}

/// `open2`. The sub-streams move from `args.special_arg` into the stream
/// when the result is `STREAM_OK`, and stay there otherwise.
///
/// # Panics
///
/// If `args.special_arg` is set and is not a stream list, which the C
/// would read as one.
pub fn open2<H: Host>(h: &mut H, st: &mut Stream, args: &mut StreamOpenArgs) -> i32 {
    st.fill_buffer = FillBufferFn::ConcatFillBuffer;
    st.get_size = GetSizeFn::ConcatGetSize;
    st.close = CloseFn::ConcatClose;

    st.seekable = true;

    let mut list = match core::mem::replace(&mut args.special_arg, SpecialArg::Null) {
        SpecialArg::Concat(list) => list,
        SpecialArg::Null => return no_sub_streams(h, st),
        SpecialArg::Bstr(_) => unreachable!("special_arg is not a stream list"),
    };
    if list.is_empty() {
        args.special_arg = SpecialArg::Concat(list);
        return no_sub_streams(h, st);
    }

    st.stream_origin = 0;

    let (ok, size) = open2_scan(h, st, &mut list);
    if !ok {
        args.special_arg = SpecialArg::Concat(list);
        return STREAM_ERROR;
    }

    st.priv_ = backend::Priv::Concat(Priv {
        streams: list,
        size,
        cur: 0,
    });

    if st.seekable {
        st.seek = SeekFn::ConcatSeek;
    }

    STREAM_OK
}

/// `stream_info_concat`.
#[must_use]
pub fn stream_info_concat() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"concat".to_vec());
    StreamInfo {
        name: b"concat".to_vec(),
        open: OpenFn::Null,
        open2: Open2Fn::ConcatOpen2,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: 0,
    }
}

/// `stream_concat_open`: the stream, or `None` for NULL together with the
/// streams, which the caller still owns then. On success the second value
/// is empty. `num_streams` is the length of `streams`.
#[must_use]
pub fn stream_concat_open<H: Host>(
    h: &mut H,
    g: &MpvGlobal,
    c: &Cancel,
    streams: Vec<Stream>,
) -> (Option<Stream>, Vec<Stream>) {
    let mut sargs = StreamOpenArgs {
        global: global_share(g),
        cancel: cancel_share(c),
        url: b"concat://".to_vec(),
        flags: STREAM_READ | STREAM_SILENT | STREAM_ORIGIN_DIRECT,
        sinfo: Some(StreamInfoRef::Concat),
        special_arg: SpecialArg::Concat(streams),
    };

    let (_, s) = stream_create_with_args(h, &mut sargs);
    let rest = match sargs.special_arg {
        SpecialArg::Concat(list) => list,
        _ => Vec::new(),
    };
    (s, rest)
}
