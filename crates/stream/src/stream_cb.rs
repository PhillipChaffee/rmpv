//! Port of `stream/stream_cb.c`.
//!
//! The client's callbacks and their cookie are a [`StreamCbInfo`]; see
//! `client`.

use rmpv_misc::bstr::{bstr0, bstrto0};
use rmpv_misc::path_utils::mp_split_proto;

use crate::backend::{
    self, CloseFn, FillBufferFn, GetProtocolsFn, GetSizeFn, Open2Fn, OpenFn, SeekFn, StreamInfo,
};
use crate::cancel::{Cancel, cancel_is_null, cancel_null, mp_cancel_new_child};
use crate::client::{
    self, MPV_ERROR_LOADING_FAILED, StreamCbInfo, has_cancel_fn, has_close_fn, has_read_fn,
    has_seek_fn, has_size_fn, open_ro_fn,
};
use crate::global::mp_streamcb_lookup;
use crate::msg::{MSGL_FATAL, MSGL_WARN, mp_msg};
use crate::stream::{STREAM_ERROR, STREAM_OK, STREAM_ORIGIN_UNSAFE, STREAM_UNSUPPORTED, Stream};

/// `struct priv`.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct Priv {
    /// `info`.
    pub info: StreamCbInfo,
    /// `cancel`.
    pub cancel: Cancel,
}

/// `fill_buffer`. `buffer` has room for `max_len` bytes.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn fill_buffer(s: &mut Stream, buffer: &mut [u8], max_len: i32) -> i32 {
    match &mut s.priv_ {
        backend::Priv::Cb(p) => {
            client::read_fn(&mut p.info, &mut buffer[..max_len as usize]) as i32
        }
        _ => unreachable!("not a stream_cb stream"),
    }
}

/// `seek`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn seek(s: &mut Stream, newpos: i64) -> i32 {
    match &mut s.priv_ {
        backend::Priv::Cb(p) => {
            if client::seek_fn(&mut p.info, newpos) >= 0 {
                1
            } else {
                0
            }
        }
        _ => unreachable!("not a stream_cb stream"),
    }
}

/// `get_size`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn get_size(s: &mut Stream) -> i64 {
    match &mut s.priv_ {
        backend::Priv::Cb(p) => {
            if has_size_fn(&p.info) {
                let size = client::size_fn(&mut p.info);
                if size >= 0 {
                    return size;
                }
            }
            -1
        }
        _ => unreachable!("not a stream_cb stream"),
    }
}

/// `s_close`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn s_close(s: &mut Stream) {
    match &mut s.priv_ {
        backend::Priv::Cb(p) => client::close_fn(&mut p.info),
        _ => unreachable!("not a stream_cb stream"),
    }
}

/// `p->info.seek_fn && p->info.seek_fn(p->info.cookie, 0) >= 0` of
/// `open_cb`.
fn probe_seek(info: &mut StreamCbInfo) -> bool {
    if has_seek_fn(info) {
        client::seek_fn(info, 0) >= 0
    } else {
        false
    }
}

/// `bstrto0(stream, mp_split_proto(bstr0(stream->url), NULL))` of `open_cb`.
fn url_proto(url: &[u8]) -> Vec<u8> {
    let url = bstr0(url);
    let (bproto, _) = mp_split_proto(url, url);
    bstrto0(bproto)
}

/// `open_cb`.
pub fn open_cb(st: &mut Stream) -> i32 {
    let proto = url_proto(&st.url);

    let open_fn = match mp_streamcb_lookup(&st.global, &proto) {
        Some(open_fn) => open_fn,
        None => return STREAM_UNSUPPORTED,
    };

    let (r, info) = open_ro_fn(&open_fn, &st.url);
    if r < 0 {
        if r != MPV_ERROR_LOADING_FAILED {
            mp_msg(
                &st.log,
                MSGL_WARN,
                b"unknown error from user callback\n",
                &[],
            );
        }
        return STREAM_ERROR;
    }

    if !has_read_fn(&info) || !has_close_fn(&info) {
        mp_msg(
            &st.log,
            MSGL_FATAL,
            b"required read_fn or close_fn callbacks not set.\n",
            &[],
        );
        return STREAM_ERROR;
    }

    let mut info = info;
    let can_seek = probe_seek(&mut info);
    let mut p = Priv {
        info,
        cancel: cancel_null(),
    };

    if can_seek {
        st.seek = SeekFn::CbSeek;
        st.seekable = true;
    }

    st.fast_skip = true;
    st.fill_buffer = FillBufferFn::CbFillBuffer;
    st.get_size = GetSizeFn::CbGetSize;
    st.close = CloseFn::CbClose;

    if has_cancel_fn(&p.info) && !cancel_is_null(&st.cancel) {
        p.cancel = mp_cancel_new_child(&st.cancel, &p.info);
    }

    st.priv_ = backend::Priv::Cb(p);
    STREAM_OK
}

/// `stream_info_cb`.
#[must_use]
pub fn stream_info_cb() -> StreamInfo {
    StreamInfo {
        name: b"stream_callback".to_vec(),
        open: OpenFn::CbOpenCb,
        open2: Open2Fn::Null,
        protocols: None,
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: STREAM_ORIGIN_UNSAFE,
    }
}
