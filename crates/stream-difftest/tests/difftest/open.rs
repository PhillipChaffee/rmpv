//! Opening streams: `stream_create_with_args` and what it calls, with the
//! open functions of the backends, and the functions that open a stream,
//! read it and close it.

use std::ffi::{c_char, c_int};
use std::ptr::null_mut;

use rmpv_misc_difftest::ffi::Bstr;
use rmpv_misc_difftest::input::{Rng, bytes, cstring, integer_text};
use rmpv_misc_difftest::{copy_cstr, copy_out, take_malloced};
use rmpv_stream::backend::StreamInfoRef;
use rmpv_stream::cancel::cancel_null;
use rmpv_stream::global::global_share;
use rmpv_stream::m_option::parse_byte_size;
use rmpv_stream::real::RealHost;
use rmpv_stream::real::global::global_log;
use rmpv_stream::stream::{
    self, STREAM_ALLOW_PARTIAL_READ, STREAM_LESS_NOISE, STREAM_LOCAL_FS_ONLY, STREAM_ORIGIN_DIRECT,
    STREAM_ORIGIN_UNSAFE, STREAM_SILENT, STREAM_WRITE, stream_zeroed,
};
use rmpv_stream::stream_slice::parse_slice_range;
use rmpv_stream_difftest::c;
use rmpv_stream_difftest::harness::{
    CancelPair, Cb, CbScript, Env, LogLine, Pair, Special, assert_same, c_state, close, open,
    r_cancel, set_state,
};

use crate::ops::{World, any_stream, concat_open, memory_open, printable, script, size};
use crate::run;

/// Cores with every combination of the options the stream code reads.
fn worlds() -> Vec<World> {
    let mut out = Vec::new();
    for (buffer_size, load_unsafe_playlists, access_references) in [
        (4096, false, true),
        (4096, true, false),
        (65_536, false, false),
        (131_072, true, true),
    ] {
        out.push(World {
            env: Env::new(buffer_size, load_unsafe_playlists, access_references, true),
            cancel: CancelPair::new(),
            cbs: Vec::new(),
        });
    }
    // A core where `dtcb://` is not a protocol of any client.
    out.push(World {
        env: Env::new(4096, false, true, false),
        cancel: CancelPair::new(),
        cbs: Vec::new(),
    });
    out
}

/// A script whose open may fail and which may lack callbacks.
fn open_script(rng: &mut Rng) -> CbScript {
    let mut s = script(rng);
    s.open_ret = rng.pick(&[0, 0, 0, 0, -1, -13, 7, -20]);
    if rng.chance(3) {
        s.fns = rng.below(32) as i32;
    }
    s
}

/// The text of a slice range that may be wrong in every way the parser
/// checks.
fn range_text(rng: &mut Rng) -> Vec<u8> {
    fn number(rng: &mut Rng) -> Vec<u8> {
        let mut out: Vec<u8> = match rng.below(8) {
            0 => Vec::new(),
            1 => integer_text(rng)
                .into_iter()
                .filter(|b| (0x20..0x7f).contains(b))
                .collect(),
            2 => rng
                .pick(&[
                    &b"9223372036854775807"[..],
                    b"9223372036854775808",
                    b"8388607T",
                    b"8388608TiB",
                    b"0x10",
                    b"-5",
                    b" 5",
                    b"010",
                ])
                .to_vec(),
            _ => rng.below(20).to_string().into_bytes(),
        };
        if rng.chance(3) {
            out.extend_from_slice(rng.pick(&[
                &b"b"[..],
                b"B",
                b"k",
                b"KiB",
                b"kib",
                b"m",
                b"MIB",
                b"g",
                b"gib",
                b"t",
                b"TiB",
                b"q",
                b"kb",
                b" ",
                b"ki",
            ]));
        }
        out
    }
    let mut out = number(rng);
    if rng.chance(2) {
        out.push(b'-');
        if rng.chance(3) {
            out.push(b'+');
        }
        out.extend_from_slice(&number(rng));
    }
    out
}

/// A URL that may match any ported backend or none, and may be malformed.
fn any_url(rng: &mut Rng) -> Vec<u8> {
    let mut out = rng
        .pick(&[
            &b"memory"[..],
            b"hex",
            b"null",
            b"slice",
            b"dtcb",
            b"MEMORY",
            b"Hex",
            b"Slice",
            b"DTCB",
            b"concat",
            b"file",
            b"",
        ])
        .to_vec();
    out.extend_from_slice(rng.pick(&[&b"://"[..], b"://", b"://", b":/", b"", b"//"]));
    match rng.below(5) {
        0 => out.extend_from_slice(&printable(rng, 12)),
        1 => {
            for _ in 0..rng.below(12) {
                out.push(rng.pick(b"0123456789abcdefABCDEFg "));
            }
        }
        2 | 3 => {
            out.extend_from_slice(&range_text(rng));
            if !rng.chance(8) {
                out.push(b'@');
            }
            if !rng.chance(8) {
                out.extend_from_slice(&any_url(rng));
            }
        }
        _ => {}
    }
    out
}

pub(crate) fn any_flags(rng: &mut Rng) -> i32 {
    let mut flags = (rng.pick(&[1, 1, 1, 2, 3, 4, 4, 0, 5, 7])) << 2;
    for (one_in, flag) in [
        (6, STREAM_WRITE),
        (5, STREAM_SILENT),
        (10, STREAM_LOCAL_FS_ONLY),
        (5, STREAM_LESS_NOISE),
        (5, STREAM_ALLOW_PARTIAL_READ),
    ] {
        if rng.chance(one_in) {
            flags |= flag;
        }
    }
    flags
}

/// Sub-streams for a concatenation: any mix, a directory among them at
/// times.
fn sub_streams(rng: &mut Rng, w: &mut World) -> Vec<Pair> {
    let n = if rng.chance(6) { 0 } else { 1 + rng.below(4) };
    (0..n)
        .map(|_| {
            let mut p = if rng.chance(3) {
                any_stream(rng, w, 0)
            } else {
                memory_open(&w.env, &bytes(rng, 40))
            };
            if rng.chance(12) {
                let mut st = c_state(&p);
                st.flags |= 1 << 5;
                set_state(&mut p, &st);
            }
            if rng.chance(3) {
                let mut st = c_state(&p);
                st.stream_origin = rng.pick(&[0, 1, 2, 3, 4]) << 2;
                set_state(&mut p, &st);
            }
            p
        })
        .collect()
}

/// Uses a stream that opened a little, and closes it.
pub(crate) fn exercise(rng: &mut Rng, w: &World, p: Option<Pair>, rest: Vec<Pair>, what: &str) {
    w.assert_same(what);
    if let Some(mut p) = p {
        assert_same(&p, what);
        if c_state(&p).mode == 0 {
            let n = size(rng);
            let (mut cb, mut rb) = (vec![0_u8; n as usize], vec![0_u8; n as usize]);
            assert_eq!(
                c!(stream_read(p.c, cb.as_mut_ptr().cast(), n)),
                stream::stream_read(&mut RealHost, &mut p.r, &mut rb, n),
                "{what}: stream_read({n})"
            );
            assert_eq!(cb, rb, "{what}: stream_read({n}), the bytes");
            assert_eq!(
                c!(stream_get_size(p.c)),
                stream::stream_get_size(&mut RealHost, &mut p.r),
                "{what}: stream_get_size"
            );
            assert_same(&p, &format!("{what}, read {n}"));
        }
        close(p);
    }
    rest.into_iter().for_each(close);
    w.assert_same(&format!("{what}, closed"));
}

/// `stream_create_instance` with each backend named by the caller, so that
/// every result is the result of that one backend: any URL, any flags, any
/// special argument the backend takes.
#[test]
fn stream_create_instance_c() {
    let mut worlds = worlds();
    run("stream_create_instance", 0x5301, 60_000, |rng| {
        let at = rng.below(worlds.len());
        let w = &mut worlds[at];
        let url = any_url(rng);
        let flags = any_flags(rng);
        let sinfo = rng.below(5) as i32;
        let special = match sinfo {
            0 if rng.chance(2) => Special::Bstr(if rng.chance(2) {
                bytes(rng, 40)
            } else {
                (0..rng.below(20))
                    .map(|_| rng.pick(b"0123456789abcdefABCDEFg "))
                    .collect()
            }),
            4 if !rng.chance(8) => Special::Concat(sub_streams(rng, w)),
            _ => Special::None,
        };
        let cb = Cb::new(&open_script(rng));
        w.env.next_cb(&cb);
        w.cbs.push(cb);
        match rng.below(6) {
            0 => w.cancel.trigger(),
            1 => w.cancel.reset(),
            _ => {}
        }
        let cancel = rng.chance(2).then_some(&w.cancel);
        w.env.drain_logs();
        let (ret, pair, script) = open(&w.env, cancel, &url, flags, sinfo, special);
        let what = format!(
            "{:?} flags {flags:#x} sinfo {sinfo} -> {ret}",
            String::from_utf8_lossy(&url)
        );
        exercise(rng, w, pair, script, &what);
        w.cbs.clear();
    });
}

/// A URL whose open either succeeds or fails for good in the C, that is,
/// with `STREAM_ERROR`, after which no other backend is tried.
fn hard_url(rng: &mut Rng, w: &mut World) -> Vec<u8> {
    let mut s = script(rng);
    // A `dtcb://` URL fails for good if its open function fails or if it
    // lacks a callback. What follows the protocol is not used.
    if rng.chance(4) {
        s.open_ret = rng.pick(&[-1, -13, -20]);
    }
    if rng.chance(4) {
        s.fns &= rng.pick(&[!1, !2, !3]);
    }
    let cb = Cb::new(&s);
    w.env.next_cb(&cb);
    w.cbs.push(cb);
    let leaf = hard_leaf(rng);
    let mut out = slice_prefix(rng);
    out.extend_from_slice(&leaf);
    out
}

/// The inner URL of [`hard_url`].
fn hard_leaf(rng: &mut Rng) -> Vec<u8> {
    match rng.below(9) {
        0 => {
            let mut out = b"memory://".to_vec();
            out.extend_from_slice(&printable(rng, 40));
            out
        }
        6 => {
            // The backends at the end of the list: a file by its path, a
            // variable, a demuxer, or no protocol handler at all.
            let mut out = rng
                .pick(&[&b"file://"[..], b"", b"env://", b"mpv://", b"nosuch://"])
                .to_vec();
            if out == b"file://" || out.is_empty() {
                out.extend_from_slice(&crate::files::sample(rng).0);
            } else {
                out.extend_from_slice(rng.pick(&[&b"RMPV_DT_ENV_TEXT"[..], b"x"]));
            }
            out
        }
        1 => {
            let mut out = rng.pick(&[&b"hex://"[..], b"HEX://", b"Hex://"]).to_vec();
            for _ in 0..rng.below(24) {
                out.push(rng.pick(b"0123456789abcdefABCDEF00112233g "));
            }
            out
        }
        2 => b"null://".to_vec(),
        _ => {
            // The protocol of a client is matched with its case.
            let mut out = rng.pick(&[&b"dtcb://"[..], b"dtcb://x"]).to_vec();
            out.extend_from_slice(&printable(rng, 3));
            out
        }
    }
}

/// Zero to two `slice://` prefixes, each with its range and '@'.
fn slice_prefix(rng: &mut Rng) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..rng.below(3) {
        out.extend_from_slice(rng.pick(&[&b"slice://"[..], b"slice://", b"SLICE://"]));
        if rng.chance(3) {
            // Without '@', which would end the range and make the rest of
            // it the inner URL.
            out.extend(range_text(rng).into_iter().filter(|&b| b != b'@'));
        } else {
            out.extend_from_slice(rng.below(30).to_string().as_bytes());
            if rng.chance(2) {
                out.extend_from_slice(format!("-+{}", rng.below(30)).as_bytes());
            }
        }
        out.push(b'@');
    }
    out
}

/// `stream_create_with_args` and `stream_create` without a backend named,
/// on URLs that any entry of `stream_list` takes, or none.
#[test]
fn stream_create_with_args_c() {
    let mut worlds = worlds();
    worlds.truncate(4);
    run("stream_create_with_args", 0x5302, 40_000, |rng| {
        let at = rng.below(worlds.len());
        let w = &mut worlds[at];
        let url = hard_url(rng, w);
        // stream_cb streams are unsafe: an origin other than "direct" or
        // "unsafe" makes the C skip the backend and go on.
        let mut flags = rng.pick(&[STREAM_ORIGIN_DIRECT, STREAM_ORIGIN_UNSAFE]);
        for (one_in, flag) in [
            (5, STREAM_SILENT),
            (5, STREAM_LESS_NOISE),
            (5, STREAM_ALLOW_PARTIAL_READ),
        ] {
            if rng.chance(one_in) {
                flags |= flag;
            }
        }
        match rng.below(6) {
            0 => w.cancel.trigger(),
            1 => w.cancel.reset(),
            _ => {}
        }
        let cancel = rng.chance(2).then_some(&w.cancel);
        let what = format!("{:?} flags {flags:#x}", String::from_utf8_lossy(&url));
        let pair = if rng.chance(2) {
            let (_, pair, _) = open(&w.env, cancel, &url, flags, -1, Special::None);
            pair
        } else {
            let c_url = cstring(&url);
            let c = c!(stream_create(
                c_url.as_ptr().cast(),
                flags,
                cancel.map_or(null_mut(), |c| c.c),
                w.env.global()
            ));
            let r = stream::stream_create(&mut RealHost, &url, flags, &r_cancel(cancel), &w.env.r);
            assert_eq!(c.is_null(), r.is_none(), "stream_create({what})");
            r.map(|r| Pair { c, r })
        };
        exercise(rng, w, pair, Vec::new(), &what);
        w.cbs.clear();
    });
}

/// `stream_concat_open` and `stream_memory_open`, the two functions that
/// open a stream from data in memory.
#[test]
fn stream_concat_open_c() {
    let mut worlds = worlds();
    run("stream_concat_open", 0x5303, 20_000, |rng| {
        let at = rng.below(worlds.len());
        let w = &mut worlds[at];
        let subs = sub_streams(rng, w);
        w.env.drain_logs();
        let cancel = rng.chance(2).then_some(&w.cancel);
        let (pair, rest) = match concat_open(&w.env, cancel, subs) {
            Ok(pair) => (Some(pair), Vec::new()),
            Err(rest) => (None, rest),
        };
        exercise(rng, w, pair, rest, "stream_concat_open");
        w.cbs.clear();
    });
}

#[test]
fn stream_memory_open_c() {
    let worlds = worlds();
    run("stream_memory_open", 0x5304, 20_000, |rng| {
        let w = &worlds[rng.below(worlds.len())];
        let max_len = if rng.chance(4) { 10_000 } else { 40 };
        let data = bytes(rng, max_len);
        let pair = memory_open(&w.env, &data);
        exercise(rng, w, Some(pair), Vec::new(), "stream_memory_open");
    });
}

fn read_result(len: i64, out: *mut u8) -> Option<Vec<u8>> {
    (len >= 0).then(|| {
        let bytes = copy_out(out, len as usize);
        drop(take_malloced(out, len as usize + 1));
        bytes
    })
}

/// `stream_read_file2`, which opens with the caller's flags.
#[test]
fn stream_read_file2_c() {
    let mut worlds = worlds();
    worlds.truncate(4);
    run("stream_read_file2", 0x5305, 20_000, |rng| {
        let at = rng.below(worlds.len());
        let w = &mut worlds[at];
        let url = hard_url(rng, w);
        let mut flags = STREAM_ORIGIN_DIRECT;
        if rng.chance(3) {
            flags |= STREAM_ALLOW_PARTIAL_READ;
        }
        if rng.chance(5) {
            flags |= STREAM_LESS_NOISE;
        }
        let max_size = match rng.below(4) {
            0 => rng.below(8) as i32,
            1 => size(rng),
            _ => 1 << 20,
        };
        let c_url = cstring(&url);
        let mut out: *mut u8 = null_mut();
        let len = c!(dt_stream_read_file2(
            c_url.as_ptr().cast(),
            flags,
            w.env.global(),
            max_size,
            &raw mut out
        ));
        let what = format!(
            "stream_read_file2({:?}, {flags:#x}, {max_size})",
            String::from_utf8_lossy(&url)
        );
        assert_eq!(
            read_result(len, out),
            stream::stream_read_file2(&mut RealHost, &url, flags, &w.env.r, max_size),
            "{what}"
        );
        w.assert_same(&what);
        w.cbs.clear();
    });
}

/// `stream_read_file` and `open_output_stream` on URLs that are not files.
/// The first asks for a local file, which only `stream_file` gives, so both
/// sides fail; the second opens `null://` and fails on the rest.
#[test]
fn stream_read_file_c() {
    let w = World::new();
    run("stream_read_file", 0x5306, 2000, |rng| {
        let mut url = rng
            .pick(&[
                &b"memory://"[..],
                b"hex://",
                b"null://",
                b"slice://0@memory://",
            ])
            .to_vec();
        url.extend_from_slice(&printable(rng, 8));
        let c_url = cstring(&url);
        let mut out: *mut u8 = null_mut();
        let len = c!(dt_stream_read_file(
            c_url.as_ptr().cast(),
            w.env.global(),
            1000,
            &raw mut out
        ));
        assert_eq!(
            read_result(len, out),
            stream::stream_read_file(&mut RealHost, &url, &w.env.r, 1000),
            "stream_read_file({:?})",
            String::from_utf8_lossy(&url)
        );
        let c_out = c!(open_output_stream(c_url.as_ptr().cast(), w.env.global()));
        let r_out = stream::open_output_stream(&mut RealHost, &url, &w.env.r);
        assert_eq!(c_out.is_null(), r_out.is_none(), "open_output_stream");
        w.assert_same(&format!(
            "stream_read_file, open_output_stream({:?})",
            String::from_utf8_lossy(&url)
        ));
        // null:// can be written to.
        if let Some(r) = r_out {
            let mut p = Pair { c: c_out, r };
            assert_same(&p, "open_output_stream");
            let n = size(rng);
            let (mut cb, rb) = (vec![1_u8; n as usize], vec![1_u8; n as usize]);
            assert_eq!(
                c!(stream_write_buffer(p.c, cb.as_mut_ptr().cast(), n)),
                stream::stream_write_buffer(&mut RealHost, &mut p.r, &rb, n),
                "stream_write_buffer({n})"
            );
            let pos = i64::from(size(rng)) - 5;
            assert_eq!(
                c!(stream_seek(p.c, pos)),
                stream::stream_seek(&mut RealHost, &mut p.r, pos),
                "stream_seek({pos}) on a stream to write to"
            );
            assert_same(&p, "open_output_stream, written");
            close(p);
            w.assert_same("open_output_stream, closed");
        }
    });
}

/// The byte size option type the slice range is parsed with.
#[test]
fn parse_byte_size_c() {
    let w = World::new();
    let log = global_log(&w.env.r);
    run("parse_byte_size", 0x5307, 100_000, |rng| {
        let param = range_text(rng);
        let before = i64::from(rng.int());
        let mut c_dst = before;
        let c_ret = c!(dt_parse_byte_size(
            w.env.c,
            c"size".as_ptr(),
            Bstr {
                start: param.as_ptr().cast_mut(),
                len: param.len(),
            },
            &raw mut c_dst
        ));
        let what = format!(
            "parse_byte_size(&mut RealHost, {:?})",
            String::from_utf8_lossy(&param)
        );
        assert_eq!(
            (c_ret, c_dst),
            parse_byte_size(&mut RealHost, &log, b"size", &param, before),
            "{what}"
        );
        assert_eq!(
            texts(&w.env.c_logs()),
            texts(&Env::r_logs()),
            "{what}: messages"
        );
    });
}

/// `parse_slice_range` on a stream that has only its URL and its log, as
/// `open2` of `stream_slice.c` calls it.
#[test]
fn parse_slice_range_c() {
    let w = World::new();
    run("parse_slice_range", 0x5308, 100_000, |rng| {
        let mut url = rng
            .pick(&[&b"slice://"[..], b"slice://", b"SLICE://", b"slice:/", b""])
            .to_vec();
        url.extend_from_slice(&range_text(rng));
        if !rng.chance(6) {
            url.push(b'@');
        }
        url.extend_from_slice(&printable(rng, 6));
        let c_url = cstring(&url);
        let (mut c_start, mut c_end) = (0_i64, 0_i64);
        let mut c_path: *mut c_char = null_mut();
        let c_ret = c!(dt_parse_slice_range(
            c!(dt_env_log_ptr(w.env.c)),
            c_url.as_ptr().cast(),
            &raw mut c_start,
            &raw mut c_end,
            &raw mut c_path
        ));
        // The path stays NULL if the URL has no inner URL.
        let c_path_bytes = if c_path.is_null() {
            Vec::new()
        } else {
            copy_cstr(c_path)
        };
        c!(free(c_path.cast()));
        let mut st = stream_zeroed(
            StreamInfoRef::Slicing,
            url.clone(),
            Vec::new(),
            global_log(&w.env.r),
            global_share(&w.env.r),
            cancel_null(),
        );
        let (r_ret, r_start, r_end) = parse_slice_range(&mut RealHost, &mut st);
        let what = format!(
            "parse_slice_range(&mut RealHost, {:?})",
            String::from_utf8_lossy(&url)
        );
        assert_eq!(c_ret, r_ret, "{what}");
        assert_eq!(c_path_bytes, st.path, "{what}: stream->path");
        // The port returns the range only with STREAM_OK.
        if r_ret == stream::STREAM_OK {
            assert_eq!((c_start, c_end), (r_start, r_end), "{what}: the range");
        }
        assert_eq!(
            texts(&w.env.c_logs()),
            texts(&Env::r_logs()),
            "{what}: messages"
        );
    });
}

/// Level and text of each line; the name of the log is left out where the
/// two sides log to logs with different names.
pub(crate) fn texts(lines: &[LogLine]) -> Vec<(c_int, String)> {
    lines
        .iter()
        .map(|(level, _, text)| (*level, String::from_utf8_lossy(text).into_owned()))
        .collect()
}

/// `stream_print_proto_list`.
#[test]
fn stream_print_proto_list_c() {
    let w = World::new();
    w.env.drain_logs();
    c!(dt_stream_print_proto_list(w.env.c));
    stream::stream_print_proto_list(&mut RealHost, &global_log(&w.env.r));
    let c_lines = texts(&w.env.c_logs());
    assert!(c_lines.len() > 20, "{c_lines:?}");
    assert_eq!(c_lines, texts(&Env::r_logs()));
    println!("difftest stream_print_proto_list: 1 input agrees");
}
