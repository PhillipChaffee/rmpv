//! Port of `stream/stream_aes_ctr.c`.

use rmpv_misc::bstr::{bstr_decode_hex, bstr_split_tok, bstr0, bstrto0};
use rmpv_misc::cprintf::CArg;

use crate::aes::{AvAes, av_aes_crypt, av_aes_init};
use crate::backend::{
    self, CloseFn, FillBufferFn, GetProtocolsFn, GetSizeFn, Open2Fn, OpenFn, SeekFn, StreamInfo,
};
use crate::host::Host;
use crate::msg::{MSGL_ERR, MSGL_FATAL};
use crate::stream::{
    STREAM_ERROR, STREAM_OK, Stream, StreamOpenArgs, free_stream, min_int, stream_close,
    stream_create_with_args, stream_get_size, stream_read_partial, stream_seek, stream_tell,
};

/// `BLOCKSIZE`.
pub const BLOCKSIZE: usize = 16;
/// `MAX_BLOCKS`: the number of key stream blocks generated at once.
pub const MAX_BLOCKS: usize = 256;

/// `sizeof(keystream)` in `apply_keystream`: `MAX_BLOCKS * BLOCKSIZE`.
const KEYSTREAM_SIZE: usize = 4096;

/// `struct priv`.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct Priv {
    /// `inner`: `None` for NULL.
    pub inner: Option<Box<Stream>>,
    /// `aes`: `None` for NULL.
    pub aes: Option<AvAes>,
    /// `iv`.
    pub iv: [u8; BLOCKSIZE],
}

/// `AV_RB64(p + at)`.
fn rb64(p: &[u8], at: usize) -> u64 {
    let mut v: u64 = 0;
    let mut i = 0;
    while i < 8 {
        v = (v << 8) | p[at + i] as u64;
        i += 1;
    }
    v
}

/// `AV_WB64(p + at, v)`.
fn wb64(p: &mut [u8], at: usize, v: u64) {
    let mut i = 0;
    while i < 8 {
        p[at + i] = (v >> (56 - 8 * i)) as u8;
        i += 1;
    }
}

/// The counter blocks of `apply_keystream`: block `i` is the IV plus
/// `index + i`, as a 128 bit big endian number.
fn counter_blocks(keystream: &mut [u8], iv_high: u64, iv_low: u64, index: u64, blocks: i32) {
    let mut i = 0;
    while i < blocks {
        let low = iv_low.wrapping_add(index).wrapping_add(i as u64);
        let carry = if low < iv_low { 1 } else { 0 };
        wb64(
            keystream,
            i as usize * BLOCKSIZE,
            iv_high.wrapping_add(carry),
        );
        wb64(keystream, i as usize * BLOCKSIZE + 8, low);
        i += 1;
    }
}

/// The XOR of `apply_keystream`: `n` bytes of `keystream` from `offset`
/// onto `data` from `at`.
fn xor_keystream(data: &mut [u8], at: usize, keystream: &[u8], offset: i32, n: i32) {
    let mut i = 0;
    while i < n {
        data[at + i as usize] ^= keystream[(offset + i) as usize];
        i += 1;
    }
}

/// `apply_keystream` with the cipher of `p`.
fn apply_keystream_with(cipher: &AvAes, iv: &[u8], pos: u64, data: &mut [u8], len: i32) {
    let mut keystream = vec![0_u8; KEYSTREAM_SIZE];
    let iv_high = rb64(iv, 0);
    let iv_low = rb64(iv, 8);
    let mut index = pos / 16;
    let mut offset = (pos % 16) as i32;
    let mut len = len;
    let mut at: usize = 0;

    while len > 0 {
        let n = min_int(len, 4096 - offset);
        let blocks = (offset + n + 15) / 16;

        counter_blocks(&mut keystream, iv_high, iv_low, index, blocks);
        av_aes_crypt(cipher, &mut keystream, blocks);

        xor_keystream(data, at, &keystream, offset, n);

        at += n as usize;
        len -= n;
        index = index.wrapping_add(blocks as u64);
        offset = 0;
    }
}

/// `apply_keystream`: XORs the key stream onto the `len` bytes of `data`,
/// which start at byte `pos` of the stream.
///
/// # Panics
///
/// If `p` has no key.
pub fn apply_keystream(p: &Priv, pos: u64, data: &mut [u8], len: i32) {
    match &p.aes {
        Some(cipher) => apply_keystream_with(cipher, &p.iv, pos, data, len),
        None => unreachable!("no key"),
    }
}

/// `fill_buffer`. `buffer` has room for `len` bytes.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's, or has no inner stream.
pub fn fill_buffer<H: Host>(h: &mut H, s: &mut Stream, buffer: &mut [u8], len: i32) -> i32 {
    match &mut s.priv_ {
        backend::Priv::AesCtr(p) => {
            let (pos, r) = match &mut p.inner {
                Some(inner) => {
                    let pos = stream_tell(inner);
                    (pos, stream_read_partial(h, inner, buffer, len))
                }
                None => unreachable!("no inner stream"),
            };
            if r > 0 {
                apply_keystream(p, pos as u64, buffer, r);
            }
            r
        }
        _ => unreachable!("not a stream_aes_ctr stream"),
    }
}

/// `seek`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's, or has no inner stream.
pub fn seek<H: Host>(h: &mut H, s: &mut Stream, newpos: i64) -> i32 {
    match &mut s.priv_ {
        backend::Priv::AesCtr(p) => match &mut p.inner {
            Some(inner) => {
                if stream_seek(h, inner, newpos) {
                    1
                } else {
                    0
                }
            }
            None => unreachable!("no inner stream"),
        },
        _ => unreachable!("not a stream_aes_ctr stream"),
    }
}

/// `get_size`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's, or has no inner stream.
pub fn get_size<H: Host>(h: &mut H, s: &mut Stream) -> i64 {
    match &mut s.priv_ {
        backend::Priv::AesCtr(p) => match &mut p.inner {
            Some(inner) => stream_get_size(h, inner),
            None => unreachable!("no inner stream"),
        },
        _ => unreachable!("not a stream_aes_ctr stream"),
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
        backend::Priv::AesCtr(p) => {
            match &mut p.inner {
                Some(inner) => stream_close(h, inner),
                None => {}
            }
            p.inner = None;
        }
        _ => unreachable!("not a stream_aes_ctr stream"),
    }
}

/// `MP_ERR(stream, format, stream->url)` followed by `return STREAM_ERROR`.
fn url_error<H: Host>(h: &mut H, st: &Stream, format: &[u8]) -> i32 {
    h.mp_msg(&st.log, MSGL_ERR, format, &[CArg::Str(Some(&st.url))]);
    STREAM_ERROR
}

/// The key and the IV of `parse_url` from the text before the `@`:
/// `STREAM_OK` with both, or `STREAM_ERROR` after the C's message.
fn parse_params<H: Host>(h: &mut H, st: &Stream, params: &[u8]) -> (i32, Vec<u8>, Vec<u8>) {
    let (_, key, iv) = bstr_split_tok(params, b":");
    let key = if key.len() != 32 && key.len() != 48 && key.len() != 64 {
        None
    } else {
        bstr_decode_hex(key)
    };
    let key = match key {
        Some(key) => key,
        None => {
            let r = url_error(h, st, b"The key must have 32, 48 or 64 hex digits: '%s'\n");
            return (r, Vec::new(), Vec::new());
        }
    };
    let iv = if iv.len() == 2 * BLOCKSIZE {
        bstr_decode_hex(iv)
    } else {
        None
    };
    match iv {
        Some(iv) => (STREAM_OK, key, iv),
        None => {
            let r = url_error(h, st, b"The IV must have 32 hex digits: '%s'\n");
            (r, Vec::new(), Vec::new())
        }
    }
}

/// `parse_url`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn parse_url<H: Host>(h: &mut H, st: &mut Stream) -> i32 {
    let path = st.path.clone();
    let (found, params, inner_url) = bstr_split_tok(bstr0(&path), b"@");
    if !found || inner_url.is_empty() {
        return url_error(h, st, b"Expected aes-ctr://key:iv@URL: '%s'\n");
    }

    let (r, key, iv) = parse_params(h, st, params);
    if r != STREAM_OK {
        return r;
    }

    let cipher = av_aes_init(&key, (key.len() * 8) as i32);
    match &mut st.priv_ {
        backend::Priv::AesCtr(p) => {
            if cipher.is_none() {
                return STREAM_ERROR;
            }
            p.aes = cipher;
            let mut i = 0;
            while i < BLOCKSIZE {
                p.iv[i] = iv[i];
                i += 1;
            }
        }
        _ => unreachable!("not a stream_aes_ctr stream"),
    }

    st.path = bstrto0(inner_url);

    STREAM_OK
}

/// `open2`. The C opens the inner stream with a copy of `args` whose URL is
/// replaced; here the URL of `args` is replaced for that call and put back.
pub fn open2<H: Host>(h: &mut H, st: &mut Stream, args: &mut StreamOpenArgs) -> i32 {
    st.priv_ = backend::Priv::AesCtr(Priv {
        inner: None,
        aes: None,
        iv: [0; BLOCKSIZE],
    });

    st.fill_buffer = FillBufferFn::AesCtrFillBuffer;
    st.get_size = GetSizeFn::AesCtrGetSize;
    st.close = CloseFn::AesCtrClose;

    let parse_ret = parse_url(h, st);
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

    if inner.is_directory {
        h.mp_msg(
            &st.log,
            MSGL_FATAL,
            b"Inner stream '%s' is a directory\n",
            &[CArg::Str(Some(&inner.url))],
        );
        free_stream(h, Some(inner));
        return STREAM_ERROR;
    }

    if inner.seekable {
        st.seek = SeekFn::AesCtrSeek;
        st.seekable = true;
    }
    st.fast_skip = inner.fast_skip;
    st.streaming = inner.streaming;
    st.is_network = inner.is_network;
    st.stream_origin = inner.stream_origin;
    match &mut st.priv_ {
        backend::Priv::AesCtr(p) => p.inner = Some(Box::new(inner)),
        _ => {}
    }

    STREAM_OK
}

/// `stream_info_aes_ctr`.
#[must_use]
pub fn stream_info_aes_ctr() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"aes-ctr".to_vec());
    StreamInfo {
        name: b"aes-ctr".to_vec(),
        open: OpenFn::Null,
        open2: Open2Fn::AesCtrOpen2,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: false,
        local_fs: false,
        stream_origin: 0,
    }
}
