//! Sequences of calls on open streams: the buffering code of `stream.c`
//! over every ported backend, alone and nested.
//!
//! After every call the two streams are compared in full (fields, buffered
//! bytes, the backend's data, the same of every stream inside), and so are
//! the calls the `stream_cb` callbacks received and the lines logged.

use std::ffi::{c_int, c_void};
use std::ptr::null_mut;

use rmpv_misc_difftest::input::{Rng, bytes};
use rmpv_misc_difftest::{copy_out, take_malloced};
use rmpv_stream::backend::{self, ControlArg};
use rmpv_stream::real::RealHost;
use rmpv_stream::stream::{
    self, STREAM_ALLOW_PARTIAL_READ, STREAM_LESS_NOISE, STREAM_ORIGIN_DIRECT, STREAM_SILENT,
};
use rmpv_stream::stream_concat::stream_concat_open;
use rmpv_stream::stream_memory::stream_memory_open;
use rmpv_stream_difftest::c;
use rmpv_stream_difftest::ffi::StreamState;
use rmpv_stream_difftest::harness::{
    CancelPair, Cb, CbScript, Env, Pair, Special, assert_same, c_state, close, open, r_cancel,
    set_state,
};

use crate::files::sample;
use crate::run;

/// Both sides of one test case.
pub(crate) struct World {
    /// The core and the global.
    pub(crate) env: Env,
    /// The cancel object the streams may be opened with.
    pub(crate) cancel: CancelPair,
    /// The scripted streams opened so far.
    pub(crate) cbs: Vec<Cb>,
}

impl World {
    /// A world with the smallest stream buffer mpv allows.
    pub(crate) fn new() -> Self {
        Self {
            env: Env::new(4096, false, true, true),
            cancel: CancelPair::new(),
            cbs: Vec::new(),
        }
    }

    /// Fails unless the callbacks and the logs agree.
    pub(crate) fn assert_same(&self, what: &str) {
        for (n, cb) in self.cbs.iter().enumerate() {
            cb.assert_same(&format!("{what}: dtcb stream {n}"));
        }
        self.env.assert_same_logs(what);
    }
}

/// A size around the limits of the buffering code: the buffer is 4096
/// bytes, and reads above half of it bypass it.
pub(crate) const fn size(rng: &mut Rng) -> i32 {
    (match rng.below(12) {
        0 => 0,
        1 => 1,
        2 => rng.below(5),
        3 | 4 => rng.below(64),
        5 | 6 => rng.below(2048),
        7 => 2047 + rng.below(4),
        8 => 4095 + rng.below(3),
        9 => rng.below(10_000),
        10 => 8191 + rng.below(3),
        _ => rng.below(40_000),
    }) as i32
}

/// Data for a stream: sometimes with a byte order mark.
fn data(rng: &mut Rng, max_len: usize) -> Vec<u8> {
    let mut out: Vec<u8> = match rng.below(8) {
        0 => b"\xEF\xBB\xBF".to_vec(),
        1 => b"\xFF\xFE".to_vec(),
        2 => b"\xFE\xFF".to_vec(),
        3 => b"\xEF\xBB".to_vec(),
        _ => Vec::new(),
    };
    let len = match rng.below(4) {
        0 => rng.below(8),
        1 => rng.below(max_len / 8 + 1),
        _ => rng.below(max_len + 1),
    };
    let mut state = rng.next_u64();
    out.extend((0..len).map(|_| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 56) as u8
    }));
    out
}

/// Printable ASCII for a URL. mpv logs the URLs it opens, and its logging
/// (`common/msg.c`, not part of the port) rewrites control characters and
/// bytes that are not UTF-8; the port's stand-in for it does not. Bytes of
/// every value reach the streams through `hex://`, `stream_memory_open`
/// and the callbacks instead.
pub(crate) fn printable(rng: &mut Rng, max_len: usize) -> Vec<u8> {
    (0..rng.below(max_len + 1))
        .map(|_| b' ' + rng.below(95) as u8)
        .collect()
}

/// A script for a `dtcb://` stream that opens.
pub(crate) fn script(rng: &mut Rng) -> CbScript {
    let reads = (0..rng.below(5))
        .map(|_| match rng.below(10) {
            0 => 0,
            1 => -1,
            2 => -(rng.below(1000) as i64),
            3 => 1,
            _ => 1 + rng.below(6000) as i64,
        })
        .collect();
    let seeks = (0..rng.below(4))
        .map(|_| match rng.below(6) {
            0 => -1,
            1 => -(rng.below(1000) as i64),
            _ => rng.below(100_000) as i64,
        })
        .collect();
    let bytes = data(rng, 20_000);
    let size_ret = match rng.below(6) {
        0 => -1,
        1 => 0,
        2 => rng.below(40_000) as i64,
        _ => bytes.len() as i64,
    };
    CbScript {
        data: bytes,
        reads,
        seeks,
        open_ret: 0,
        // read_fn and close_fn, without which the open fails; the others
        // at random.
        fns: 3 | (rng.below(8) as i32) << 2,
        size_ret,
    }
}

/// A URL that opens, and that `slice://` may wrap if `seekable`.
fn url(rng: &mut Rng, w: &mut World, seekable: bool, depth: usize) -> Vec<u8> {
    let kind = rng.below(if depth == 0 { 5 } else { 9 });
    // Without the protocol, a `hex://` URL instead.
    match if kind == 2 && !w.env.dtcb { 1 } else { kind } {
        0 => {
            let mut out = b"memory://".to_vec();
            let len = if rng.chance(2) { 300 } else { 3000 };
            out.extend_from_slice(&printable(rng, len));
            out
        }
        1 => {
            let mut out = b"hex://".to_vec();
            for b in data(rng, 1500) {
                out.extend_from_slice(format!("{b:02x}").as_bytes());
            }
            out
        }
        2 => dtcb_url(rng, w, seekable),
        3 => {
            // A sample file through stream_file.c.
            let (path, _) = sample(rng);
            let mut out = rng.pick(&[&b"file://"[..], b""]).to_vec();
            out.extend_from_slice(&path);
            out
        }
        4 => {
            // A sample file through libavformat and stream_lavf.c.
            let (path, _) = sample(rng);
            let mut out = rng.pick(&[&b"ffmpeg://file:"[..], b"lavf://"]).to_vec();
            out.extend_from_slice(&path);
            out
        }
        5 | 6 => slice_url(rng, w, depth),
        _ => aes_url(rng, w, seekable, depth),
    }
}

/// An `aes-ctr://` URL around a URL that opens.
fn aes_url(rng: &mut Rng, w: &mut World, seekable: bool, depth: usize) -> Vec<u8> {
    let mut out = b"aes-ctr://".to_vec();
    for _ in 0..rng.pick(&[16, 24, 32]) {
        out.extend_from_slice(format!("{:02x}", rng.below(256)).as_bytes());
    }
    out.push(b':');
    // A counter that wraps, at times: in its low half and in all of it.
    let ones = rng.pick(&[0, 0, 8, 16]);
    for n in 0..16 {
        let byte = if n >= 16 - ones { 0xff } else { rng.below(256) };
        out.extend_from_slice(format!("{byte:02X}").as_bytes());
    }
    out.push(b'@');
    out.extend_from_slice(&url(rng, w, seekable, depth - 1));
    out
}

/// A `dtcb://` URL and its script, which `slice://` may wrap if `seekable`.
fn dtcb_url(rng: &mut Rng, w: &mut World, seekable: bool) -> Vec<u8> {
    let mut s = script(rng);
    if seekable {
        // stream_cb takes the stream as seekable if seek_fn is set and a
        // seek to 0 at open succeeds.
        s.fns |= 4;
        if let Some(first) = s.seeks.first_mut() {
            *first = (*first).max(0);
        }
    }
    let cb = Cb::new(&s);
    w.env.next_cb(&cb);
    w.cbs.push(cb);
    let mut out = b"dtcb://".to_vec();
    out.extend_from_slice(&printable(rng, 4));
    out
}

/// A `slice://` URL around a URL that opens and can seek.
fn slice_url(rng: &mut Rng, w: &mut World, depth: usize) -> Vec<u8> {
    let inner = url(rng, w, true, depth - 1);
    let start = match rng.below(4) {
        0 => 0,
        1 => rng.below(8),
        _ => rng.below(5000),
    };
    let mut out = format!("slice://{start}").into_bytes();
    match rng.below(4) {
        0 => {}
        1 => out.extend_from_slice(format!("-{}", start + rng.below(6000)).as_bytes()),
        2 => out.extend_from_slice(format!("-+{}", rng.below(6000)).as_bytes()),
        _ => out.extend_from_slice(format!("-{}", start + rng.below(30_000)).as_bytes()),
    }
    out.push(b'@');
    out.extend_from_slice(&inner);
    out
}

/// The flags of an open that reads.
const fn read_flags(rng: &mut Rng) -> i32 {
    let mut flags = STREAM_ORIGIN_DIRECT;
    if rng.chance(4) {
        flags |= STREAM_SILENT;
    }
    if rng.chance(4) {
        flags |= STREAM_LESS_NOISE;
    }
    if rng.chance(4) {
        flags |= STREAM_ALLOW_PARTIAL_READ;
    }
    flags
}

/// `stream_memory_open` on both sides.
pub(crate) fn memory_open(env: &Env, bytes: &[u8]) -> Pair {
    let c = c!(stream_memory_open(
        env.global(),
        bytes.as_ptr().cast_mut().cast(),
        bytes.len() as c_int
    ));
    let r = stream_memory_open(&mut RealHost, &env.r, bytes, bytes.len() as i32);
    Pair { c, r }
}

/// `stream_concat_open` on both sides: the stream if both made one, and
/// otherwise the sub-streams, which stay with the caller.
pub(crate) fn concat_open(
    env: &Env,
    cancel: Option<&CancelPair>,
    subs: Vec<Pair>,
) -> Result<Pair, Vec<Pair>> {
    let mut c_subs: Vec<*mut c_void> = subs.iter().map(|p| p.c).collect();
    let r_subs = subs.into_iter().map(|p| p.r).collect();
    let c = c!(stream_concat_open(
        env.global(),
        cancel.map_or(null_mut(), |c| c.c),
        c_subs.as_mut_ptr(),
        c_subs.len() as c_int
    ));
    let (r, rest) = stream_concat_open(&mut RealHost, &env.r, &r_cancel(cancel), r_subs);
    assert_eq!(c.is_null(), r.is_none(), "stream_concat_open");
    match r {
        Some(r) => {
            assert!(rest.is_empty(), "stream_concat_open keeps the sub-streams");
            Ok(Pair { c, r })
        }
        None => Err(c_subs
            .into_iter()
            .zip(rest)
            .map(|(c, r)| Pair { c, r })
            .collect()),
    }
}

/// A stream of a random backend that opened on both sides.
pub(crate) fn any_stream(rng: &mut Rng, w: &mut World, depth: usize) -> Pair {
    let cancel = rng.chance(2);
    match rng.below(if depth == 0 { 8 } else { 11 }) {
        0 => {
            let (_, pair, _) = open(&w.env, None, b"null://", read_flags(rng), -1, Special::None);
            pair.expect("null:// opens")
        }
        1 | 2 => {
            let bytes = if rng.chance(3) {
                bytes(rng, 16)
            } else {
                data(rng, 20_000)
            };
            memory_open(&w.env, &bytes)
        }
        8..=10 => {
            let subs: Vec<Pair> = (0..=rng.below(4))
                .map(|_| any_stream(rng, w, depth - 1))
                .collect();
            let cancel = cancel.then_some(&w.cancel);
            concat_open(&w.env, cancel, subs)
                .expect("a concatenation of streams that are not directories opens")
        }
        _ => {
            let url = url(rng, w, false, 2);
            let cancel = cancel.then_some(&w.cancel);
            let (ret, pair, _) = open(&w.env, cancel, &url, read_flags(rng), -1, Special::None);
            pair.unwrap_or_else(|| panic!("{:?} opens: {ret}", String::from_utf8_lossy(&url)))
        }
    }
}

/// A position to seek to: around the current one, the ends, or far away.
fn position(rng: &mut Rng, p: &Pair) -> i64 {
    let tell = stream::stream_tell(&p.r);
    match rng.below(10) {
        0 => 0,
        1 => -1 - rng.below(3) as i64,
        2 | 3 => tell + rng.below(5000) as i64 - 2500,
        4 => tell + rng.below(64) as i64 - 32,
        5 => tell,
        6 => (1 << 33) + rng.below(100) as i64,
        _ => rng.below(30_000) as i64,
    }
}

/// Two buffers of `n` bytes with the same content.
fn buffers(rng: &mut Rng, n: i32) -> (Vec<u8>, Vec<u8>) {
    let fill = rng.below(256) as u8;
    (vec![fill; n as usize], vec![fill; n as usize])
}

fn op_read(rng: &mut Rng, p: &mut Pair) -> String {
    let n = size(rng);
    let (mut cb, mut rb) = buffers(rng, n);
    let (name, c_ret, r_ret) = match rng.below(5) {
        0 => (
            "stream_read_partial",
            c!(stream_read_partial(p.c, cb.as_mut_ptr().cast(), n)),
            stream::stream_read_partial(&mut RealHost, &mut p.r, &mut rb, n),
        ),
        1 => (
            "stream_read",
            c!(stream_read(p.c, cb.as_mut_ptr().cast(), n)),
            stream::stream_read(&mut RealHost, &mut p.r, &mut rb, n),
        ),
        2 => (
            "stream_read_peek",
            c!(stream_read_peek(p.c, cb.as_mut_ptr().cast(), n)),
            stream::stream_read_peek(&mut RealHost, &mut p.r, &mut rb, n),
        ),
        3 => (
            "stream_read_unbuffered",
            c!(dt_stream_read_unbuffered(p.c, cb.as_mut_ptr().cast(), n)),
            stream::stream_read_unbuffered(&mut RealHost, &mut p.r, &mut rb, n),
        ),
        _ => {
            // Any position: inside the buffered range, at its ends, outside.
            let st = c_state(p);
            let pos = match rng.below(4) {
                0 => rng.int(),
                1 => st.buf_cur as i32,
                _ => (st.buf_start as i32 - 2)
                    .wrapping_add(rng.below((st.buf_end - st.buf_start) as usize + 5) as i32),
            };
            (
                "ring_copy",
                c!(dt_ring_copy(p.c, cb.as_mut_ptr().cast(), n, pos)),
                stream::ring_copy(&p.r, &mut rb, n, pos),
            )
        }
    };
    let what = format!("{name}({n})");
    assert_eq!(c_ret, r_ret, "{what}");
    assert_eq!(cb, rb, "{what}: the bytes");
    what
}

fn op_seek(rng: &mut Rng, p: &mut Pair) -> String {
    let pos = position(rng, p);
    let (name, c_ret, r_ret) = match rng.below(8) {
        0..=2 => (
            "stream_seek",
            c!(stream_seek(p.c, pos)),
            stream::stream_seek(&mut RealHost, &mut p.r, pos),
        ),
        3 | 4 => (
            "stream_seek_skip",
            c!(stream_seek_skip(p.c, pos)),
            stream::stream_seek_skip(&mut RealHost, &mut p.r, pos),
        ),
        5 => (
            "stream_seek_unbuffered",
            c!(dt_stream_seek_unbuffered(p.c, pos)),
            stream::stream_seek_unbuffered(&mut RealHost, &mut p.r, pos),
        ),
        _ => {
            let len = if rng.chance(4) {
                pos
            } else {
                i64::from(size(rng))
            };
            let what = format!("stream_skip_read({len})");
            assert_eq!(
                c!(dt_stream_skip_read(p.c, len)),
                stream::stream_skip_read(&mut RealHost, &mut p.r, len),
                "{what}"
            );
            return what;
        }
    };
    let what = format!("{name}({pos})");
    assert_eq!(c_ret, r_ret, "{what}");
    what
}

fn op_buffer(rng: &mut Rng, p: &mut Pair) -> String {
    match rng.below(6) {
        0 => {
            let n = size(rng);
            let what = format!("stream_peek({n})");
            assert_eq!(
                c!(stream_peek(p.c, n)),
                stream::stream_peek(&mut RealHost, &mut p.r, n),
                "{what}"
            );
            what
        }
        1 => {
            let n = size(rng);
            let what = format!("stream_read_more({n})");
            assert_eq!(
                c!(dt_stream_read_more(p.c, n)),
                stream::stream_read_more(&mut RealHost, &mut p.r, n),
                "{what}"
            );
            what
        }
        2 => {
            c!(stream_drop_buffers(p.c));
            stream::stream_drop_buffers(&mut RealHost, &mut p.r);
            "stream_drop_buffers".to_owned()
        }
        3 if rng.chance(4) => {
            c!(stream_rebase_position(p.c));
            stream::stream_rebase_position(&mut RealHost, &mut p.r);
            "stream_rebase_position".to_owned()
        }
        4 => {
            // The C asserts that `keep` covers the bytes ahead, and that it
            // is at most `new`; a `keep` up to all buffered bytes is safe.
            let st = c_state(p);
            let ahead = (st.buf_end - st.buf_cur) as usize;
            let back = (st.buf_cur - st.buf_start) as usize;
            let keep = (ahead + rng.below(back + 1)) as i32;
            let new = keep + if rng.chance(2) { 0 } else { size(rng) };
            let what = format!("stream_resize_buffer({keep}, {new})");
            assert_eq!(
                c!(dt_stream_resize_buffer(p.c, keep, new)),
                stream::stream_resize_buffer(&mut RealHost, &mut p.r, keep, new),
                "{what}"
            );
            what
        }
        _ => {
            let n = 1 + rng.below(40);
            for _ in 0..n {
                assert_eq!(
                    c!(dt_stream_read_char(p.c)),
                    stream::stream_read_char(&mut RealHost, &mut p.r),
                    "stream_read_char"
                );
            }
            assert_eq!(
                c!(stream_read_char_fallback(p.c)),
                stream::stream_read_char_fallback(&mut RealHost, &mut p.r),
                "stream_read_char_fallback"
            );
            format!("stream_read_char x{n}, stream_read_char_fallback")
        }
    }
}

/// Calls that go straight to the backend, as code outside `stream.c` may.
fn op_backend(rng: &mut Rng, p: &mut Pair) -> String {
    let has = c_state(p).has;
    match rng.below(3) {
        0 if has & 1 != 0 => {
            let n = 1 + size(rng);
            let (mut cb, mut rb) = buffers(rng, n);
            let what = format!("s->fill_buffer({n})");
            assert_eq!(
                c!(dt_call_fill_buffer(p.c, cb.as_mut_ptr().cast(), n)),
                backend::call_fill_buffer(&mut RealHost, &mut p.r, &mut rb, n),
                "{what}"
            );
            assert_eq!(cb, rb, "{what}: the bytes");
            what
        }
        1 if has & 4 != 0 => {
            let pos = position(rng, p).max(0);
            let what = format!("s->seek({pos})");
            assert_eq!(
                c!(dt_call_seek(p.c, pos)),
                backend::call_seek(&mut RealHost, &mut p.r, pos),
                "{what}"
            );
            what
        }
        _ if has & 8 != 0 => {
            assert_eq!(
                c!(dt_call_get_size(p.c)),
                backend::call_get_size(&mut RealHost, &mut p.r),
                "s->get_size()"
            );
            "s->get_size()".to_owned()
        }
        _ => "nothing".to_owned(),
    }
}

fn op_misc(rng: &mut Rng, p: &mut Pair) -> String {
    match rng.below(6) {
        0 => {
            assert_eq!(
                c!(dt_stream_tell(p.c)),
                stream::stream_tell(&p.r),
                "stream_tell"
            );
            assert_eq!(
                c!(stream_get_size(p.c)),
                stream::stream_get_size(&mut RealHost, &mut p.r),
                "stream_get_size"
            );
            "stream_tell, stream_get_size".to_owned()
        }
        1 => {
            assert_eq!(
                c!(stream_skip_bom(p.c)),
                stream::stream_skip_bom(&mut RealHost, &mut p.r),
                "stream_skip_bom"
            );
            "stream_skip_bom".to_owned()
        }
        2 => {
            let n = size(rng);
            let (mut cb, rb) = buffers(rng, n);
            let lavf = p.r.control == backend::ControlFn::LavfControl;
            // libavformat's avio_write loops without end on a context opened
            // for reading, on either side; `stream_lavf_write_c` writes.
            if !lavf {
                assert_eq!(
                    c!(stream_write_buffer(p.c, cb.as_mut_ptr().cast(), n)),
                    stream::stream_write_buffer(&mut RealHost, &mut p.r, &rb, n),
                    "stream_write_buffer"
                );
            }
            let control = if lavf {
                // Its commands take arguments.
                crate::lavf::control(rng, p)
            } else {
                let cmd = rng.below(8) as i32;
                assert_eq!(
                    c!(stream_control(p.c, cmd, null_mut())),
                    stream::stream_control(&mut RealHost, &mut p.r, cmd, &mut ControlArg::Null),
                    "stream_control"
                );
                format!("stream_control({cmd})")
            };
            format!("stream_write_buffer({n}), {control}")
        }
        3 => {
            let max_size = match rng.below(4) {
                0 => rng.below(8) as i32,
                1 => size(rng),
                2 => stream::STREAM_MAX_READ_SIZE,
                _ => 1 << 20,
            };
            let what = format!("stream_read_complete({max_size})");
            let mut out: *mut u8 = null_mut();
            let len = c!(dt_stream_read_complete(p.c, max_size, &raw mut out));
            let c_out = (len >= 0).then(|| {
                let bytes = copy_out(out, len as usize);
                // The C pads the data with a NUL byte.
                assert_eq!(
                    take_malloced(out, len as usize + 1)[len as usize],
                    0,
                    "{what}"
                );
                bytes
            });
            assert_eq!(
                c_out,
                stream::stream_read_complete(&mut RealHost, &mut p.r, max_size),
                "{what}"
            );
            what
        }
        _ => poke(rng, p),
    }
}

/// Changes fields the code outside `stream.c` changes, to values that keep
/// the stream valid: `seekable` only to false or back to what the backend
/// set, and a buffer size of at least one byte.
fn poke(rng: &mut Rng, p: &mut Pair) -> String {
    let mut st: StreamState = c_state(p);
    let what = match rng.below(6) {
        0 => {
            st.flags ^= 1 << 2;
            "fast_skip"
        }
        1 => {
            st.flags ^= 1 << 8;
            "allow_partial_read"
        }
        2 if rng.chance(3) => {
            st.flags ^= 1 << 5;
            "is_directory"
        }
        3 => {
            st.eof ^= 1;
            "eof"
        }
        4 => {
            st.requested_buffer_size = rng.pick(&[1, 100, 4096, 4096, 8192, 65_536]);
            "requested_buffer_size"
        }
        _ => {
            if st.flags & 2 != 0 {
                st.flags &= !2;
            } else if st.has & 4 != 0 {
                st.flags |= 2;
            }
            "seekable"
        }
    };
    set_state(p, &st);
    format!("set {what}")
}

fn op(rng: &mut Rng, w: &World, p: &mut Pair) -> String {
    match rng.below(16) {
        0..=4 => op_read(rng, p),
        5..=7 => op_seek(rng, p),
        8..=10 => op_buffer(rng, p),
        11 => op_backend(rng, p),
        12 if rng.chance(3) => {
            if rng.chance(2) {
                w.cancel.trigger();
                "mp_cancel_trigger".to_owned()
            } else {
                w.cancel.reset();
                "mp_cancel_reset".to_owned()
            }
        }
        _ => op_misc(rng, p),
    }
}

/// One stream, a sequence of calls on it, and its close.
fn sequence(rng: &mut Rng, w: &mut World, depth: usize, calls: usize) {
    w.cancel.reset();
    let mut p = any_stream(rng, w, depth);
    let mut trail = Vec::new();
    w.assert_same("open");
    assert_same(&p, "open");
    for _ in 0..calls {
        let what = op(rng, w, &mut p);
        trail.push(what);
        let shown = || format!("after {:?}", &trail[trail.len().saturating_sub(12)..]);
        assert_same(&p, &shown());
        w.assert_same(&shown());
    }
    close(p);
    w.assert_same("free_stream");
    w.cbs.clear();
}

#[test]
fn stream_ops_c() {
    let mut w = World::new();
    run("stream.c on one backend", 0x5201, 4000, |rng| {
        sequence(rng, &mut w, 0, 60);
    });
}

#[test]
fn stream_ops_nested_c() {
    let mut w = World::new();
    run("stream.c on nested backends", 0x5202, 2500, |rng| {
        sequence(rng, &mut w, 2, 60);
    });
}

/// `free_stream` of a stream that wraps others: slice, AES and concatenation
/// free the streams they hold, and with each `dtcb://` stream the
/// `mp_cancel` that its open made under the caller's. So a cancel after the
/// close reaches no client.
#[test]
fn free_stream_of_wrapped_streams() {
    let mut w = World::new();
    run("free_stream (wrapped streams)", 0x5609, 2_000, |rng| {
        w.cbs.clear();
        let cancel = Some(&w.cancel);
        let inner = |rng: &mut Rng, cbs: &mut Vec<Cb>| {
            let mut s = script(rng);
            // Every callback, and a seek at the open that succeeds.
            s.fns = 0x1f;
            s.seeks = vec![0];
            let cb = Cb::new(&s);
            w.env.next_cb(&cb);
            cbs.push(cb);
        };
        let open_url = |rng: &mut Rng, cbs: &mut Vec<Cb>, url: &[u8]| {
            inner(rng, cbs);
            let (ret, pair, _) = open(&w.env, cancel, url, STREAM_ORIGIN_DIRECT, -1, Special::None);
            pair.unwrap_or_else(|| panic!("{:?} opens: {ret}", String::from_utf8_lossy(url)))
        };
        let zeros = "0".repeat(32);
        let aes = format!("aes-ctr://{zeros}:{zeros}@dtcb://");
        let pair = match rng.below(3) {
            0 => open_url(rng, &mut w.cbs, b"slice://1@dtcb://"),
            1 => open_url(rng, &mut w.cbs, aes.as_bytes()),
            _ => {
                let subs = (0..=rng.below(3))
                    .map(|_| open_url(rng, &mut w.cbs, b"dtcb://"))
                    .collect();
                concat_open(&w.env, cancel, subs).expect("a concatenation opens")
            }
        };
        if rng.chance(2) {
            w.cancel.trigger();
            w.assert_same("a cancel of the open stream");
            w.cancel.reset();
        }
        close(pair);
        w.cancel.trigger();
        w.assert_same("a cancel after the close");
        w.cancel.reset();
    });
}
