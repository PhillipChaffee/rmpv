//! Port of `stream/stream_slice.c`.

use rmpv_misc::bstr::{bstr_split_tok, bstr_startswith0, bstr0, bstrto0};
use rmpv_misc::cprintf::CArg;
use rmpv_misc::path_utils::mp_split_proto;

use crate::backend::{
    self, CloseFn, FillBufferFn, GetProtocolsFn, GetSizeFn, Open2Fn, OpenFn, SeekFn, StreamInfo,
};
use crate::host::Host;
use crate::m_option::parse_byte_size;
use crate::msg::{MSGL_ERR, MSGL_FATAL};
use crate::stream::{
    STREAM_ERROR, STREAM_OK, Stream, StreamOpenArgs, free_stream, stream_close,
    stream_create_with_args, stream_get_size, stream_read_partial, stream_seek,
};

/// `struct priv`.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct Priv {
    /// `slice_start`.
    pub slice_start: i64,
    /// `slice_max_end`: 0 for no limit.
    pub slice_max_end: i64,
    /// `inner`: `None` for NULL.
    pub inner: Option<Box<Stream>>,
}

/// `fill_buffer`. `buffer` has room for `len` bytes.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's, or has no inner stream.
pub fn fill_buffer<H: Host>(h: &mut H, s: &mut Stream, buffer: &mut [u8], len: i32) -> i32 {
    let pos = s.pos;
    match &mut s.priv_ {
        backend::Priv::Slicing(p) => {
            let mut len = len;
            if p.slice_max_end != 0 {
                if pos + p.slice_start >= p.slice_max_end {
                    return -1;
                }
                let left = p.slice_max_end - p.slice_start - pos;
                if len as i64 > left {
                    len = left as i32;
                }
            }
            match &mut p.inner {
                Some(inner) => stream_read_partial(h, inner, buffer, len),
                None => unreachable!("no inner stream"),
            }
        }
        _ => unreachable!("not a stream_slice stream"),
    }
}

/// `seek`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's, or has no inner stream.
pub fn seek<H: Host>(h: &mut H, s: &mut Stream, newpos: i64) -> i32 {
    match &mut s.priv_ {
        backend::Priv::Slicing(p) => {
            if newpos > i64::MAX - p.slice_start {
                return 0;
            }
            match &mut p.inner {
                Some(inner) => {
                    if stream_seek(h, inner, newpos + p.slice_start) {
                        1
                    } else {
                        0
                    }
                }
                None => unreachable!("no inner stream"),
            }
        }
        _ => unreachable!("not a stream_slice stream"),
    }
}

/// `get_size`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's, or has no inner stream.
pub fn get_size<H: Host>(h: &mut H, s: &mut Stream) -> i64 {
    match &mut s.priv_ {
        backend::Priv::Slicing(p) => {
            let mut size = match &mut p.inner {
                Some(inner) => stream_get_size(h, inner),
                None => unreachable!("no inner stream"),
            };
            if size <= 0 {
                return size;
            }
            if size <= p.slice_start {
                return 0;
            }
            if p.slice_max_end != 0 && size > p.slice_max_end {
                size = p.slice_max_end;
            }
            size - p.slice_start
        }
        _ => unreachable!("not a stream_slice stream"),
    }
}

/// `s_close`. The inner stream is closed here, where the C calls
/// `free_stream`, and freed with its owner.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn s_close<H: Host>(h: &mut H, s: &mut Stream) {
    match &mut s.priv_ {
        backend::Priv::Slicing(p) => {
            match &mut p.inner {
                Some(inner) => stream_close(h, inner),
                None => {}
            }
            p.inner = None;
        }
        _ => unreachable!("not a stream_slice stream"),
    }
}

/// `MP_ERR(stream, format, stream->url)` followed by `return STREAM_ERROR`.
fn range_error<H: Host>(h: &mut H, st: &Stream, format: &[u8]) -> i32 {
    h.mp_msg(&st.log, MSGL_ERR, format, &[CArg::Str(Some(&st.url))]);
    STREAM_ERROR
}

/// The first half of `parse_slice_range`: splits the URL, sets
/// `stream->path`, and returns the texts of the start and the end and
/// whether there is an end; or the C's error result.
fn split_slice_range<H: Host>(h: &mut H, st: &mut Stream) -> Result<(Vec<u8>, Vec<u8>, bool), i32> {
    let b_url = bstr0(&st.url);

    let (has_at, proto_with_range, inner_url) = bstr_split_tok(b_url, b"@");

    if !has_at {
        return Err(range_error(
            h,
            st,
            b"Expected slice://start[-end]@URL: '%s'\n",
        ));
    }

    if inner_url.is_empty() {
        return Err(range_error(
            h,
            st,
            b"URL expected to follow 'slice://start[-end]@': '%s'.\n",
        ));
    }
    let path = bstrto0(inner_url);

    let (_, range) = mp_split_proto(proto_with_range, proto_with_range);

    let (has_end, start, end) = bstr_split_tok(range, b"-");

    let start = start.to_vec();
    let end = end.to_vec();
    st.path = path;

    if start.is_empty() {
        return Err(range_error(
            h,
            st,
            b"The byte range must have a start, and it can't be negative: '%s'\n",
        ));
    }

    if has_end && end.is_empty() {
        return Err(range_error(
            h,
            st,
            b"The byte range end can be omitted, but it can't be empty: '%s'\n",
        ));
    }
    Ok((start, end, has_end))
}

/// `parse_slice_range`. The C stores the range in `stream->priv`; here the
/// start and the end are returned after the result, 0 each if it is not
/// `STREAM_OK`.
pub fn parse_slice_range<H: Host>(h: &mut H, st: &mut Stream) -> (i32, i64, i64) {
    let (start, end, has_end) = match split_slice_range(h, st) {
        Ok(parts) => parts,
        Err(r) => return (r, 0, 0),
    };

    let (r, slice_start) = parse_byte_size(h, &st.log, b"slice_start", &start, 0);
    if r < 0 {
        return (STREAM_ERROR, 0, 0);
    }

    let max_end_is_offset = bstr_startswith0(&end, b"+");
    let mut slice_max_end: i64 = 0;
    if has_end {
        let (r, parsed) = parse_byte_size(h, &st.log, b"slice_max_end", &end, 0);
        if r < 0 {
            return (STREAM_ERROR, 0, 0);
        }
        slice_max_end = parsed;
    }

    if max_end_is_offset {
        if slice_max_end > i64::MAX - slice_start {
            return (
                range_error(h, st, b"The byte range end overflows: '%s'\n"),
                0,
                0,
            );
        }

        slice_max_end += slice_start;
    }

    if slice_max_end != 0 && slice_max_end < slice_start {
        h.mp_msg(
            &st.log,
            MSGL_ERR,
            b"The byte range end (%ld) can't be smaller than the start (%ld): '%s'\n",
            &[
                CArg::Long(slice_max_end),
                CArg::Long(slice_start),
                CArg::Str(Some(&st.url)),
            ],
        );
        return (STREAM_ERROR, 0, 0);
    }

    (STREAM_OK, slice_start, slice_max_end)
}

/// The checks of `open2` on the inner stream: `STREAM_OK`, or
/// `STREAM_ERROR` after the C's message.
fn check_inner<H: Host>(h: &mut H, st: &Stream, inner: &Stream) -> i32 {
    if inner.is_directory {
        h.mp_msg(
            &st.log,
            MSGL_FATAL,
            b"Inner stream '%s' is a directory\n",
            &[CArg::Str(Some(&inner.url))],
        );
        return STREAM_ERROR;
    } else if !inner.seekable {
        h.mp_msg(
            &st.log,
            MSGL_FATAL,
            b"Non-seekable stream '%s' can't be used with 'slice://'\n",
            &[CArg::Str(Some(&inner.url))],
        );
        return STREAM_ERROR;
    }
    STREAM_OK
}

/// `open2`. The C opens the inner stream with a copy of `args` whose URL is
/// replaced; here the URL of `args` is replaced for that call and put back.
pub fn open2<H: Host>(h: &mut H, st: &mut Stream, args: &mut StreamOpenArgs) -> i32 {
    st.fill_buffer = FillBufferFn::SliceFillBuffer;
    st.seek = SeekFn::SliceSeek;
    st.get_size = GetSizeFn::SliceGetSize;
    st.close = CloseFn::SliceClose;

    let (parse_ret, slice_start, slice_max_end) = parse_slice_range(h, st);
    if parse_ret != STREAM_OK {
        return parse_ret;
    }

    let url = core::mem::replace(&mut args.url, st.path.clone());
    let (inner_ret, inner) = stream_create_with_args(h, args);
    args.url = url;
    let inner = match inner {
        Some(inner) => inner,
        None => return inner_ret,
    };
    if check_inner(h, st, &inner) != STREAM_OK {
        free_stream(h, Some(inner));
        return STREAM_ERROR;
    }
    st.seekable = true;
    st.stream_origin = inner.stream_origin;
    st.priv_ = backend::Priv::Slicing(Priv {
        slice_start,
        slice_max_end,
        inner: Some(Box::new(inner)),
    });

    if slice_start != 0 {
        seek(h, st, 0);
    }

    STREAM_OK
}

/// `stream_info_slice`.
#[must_use]
pub fn stream_info_slice() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"slice".to_vec());
    StreamInfo {
        name: b"slice".to_vec(),
        open: OpenFn::Null,
        open2: Open2Fn::SliceOpen2,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: 0,
    }
}
