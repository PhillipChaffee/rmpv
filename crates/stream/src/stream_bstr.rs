//! Port of `stream/stream_bstr.c`.

use crate::backend::{self, FillBufferFn, GetSizeFn, SeekFn};
use crate::stream::{STREAM_OK, Stream, StreamOpenArgs};

/// `struct priv`.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct Priv {
    /// `data`.
    pub data: Vec<u8>,
}

/// `bs_fill_buffer`. `buffer` has room for `len` bytes.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn bs_fill_buffer(s: &mut Stream, buffer: &mut [u8], len: i32) -> i32 {
    match &s.priv_ {
        backend::Priv::Bstr(p) => {
            let data = &p.data;
            if s.pos < 0 || s.pos as u64 > data.len() as u64 {
                return 0;
            }
            let left = data.len() as u64 - s.pos as u64;
            let len = if len as u64 > left { left as i32 } else { len };
            let at = s.pos as usize;
            buffer[..len as usize].copy_from_slice(&data[at..at + len as usize]);
            len
        }
        _ => unreachable!("not a stream_bstr stream"),
    }
}

/// `bs_seek`.
pub fn bs_seek(_s: &mut Stream, _newpos: i64) -> i32 {
    1
}

/// `bs_get_size`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn bs_get_size(s: &mut Stream) -> i64 {
    match &s.priv_ {
        backend::Priv::Bstr(p) => p.data.len() as i64,
        _ => unreachable!("not a stream_bstr stream"),
    }
}

/// `stream_bstr_open2`. The stream takes `data`.
pub fn stream_bstr_open2(s: &mut Stream, _args: &StreamOpenArgs, data: Vec<u8>) -> i32 {
    s.fill_buffer = FillBufferFn::BsFillBuffer;
    s.seek = SeekFn::BsSeek;
    s.seekable = true;
    s.get_size = GetSizeFn::BsGetSize;
    s.priv_ = backend::Priv::Bstr(Priv { data });
    STREAM_OK
}
