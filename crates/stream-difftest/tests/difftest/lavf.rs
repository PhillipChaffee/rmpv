//! `stream_lavf.c` and the dictionary functions of `common/av_common.c` it
//! calls. Both sides run the libavformat that `libmpv.a` is linked with:
//! the C calls it, and the port calls it through the stand-in the harness
//! installs.
//!
//! Nothing here leaves the machine. The URLs are files, `data:` URLs, the
//! URLs the C opens without a connection, and an HTTP server of the test on
//! the loopback address.

use std::io::{Read as _, Write as _};
use std::net::TcpListener;

use rmpv_misc_difftest::input::{Rng, bytes};
use rmpv_stream::av_common::{
    AvDictionary, av_dict_new, av_dict_set, mp_avdict_print_unset, mp_set_avdict,
};
use rmpv_stream::backend::ControlArg;
use rmpv_stream::real::RealHost;
use rmpv_stream::real::global::global_log;
use rmpv_stream::stream::{
    self, STREAM_CTRL_AVSEEK, STREAM_CTRL_GET_METADATA, STREAM_CTRL_HAS_AVSEEK,
    STREAM_ORIGIN_DIRECT, STREAM_WRITE, StreamAvseek,
};
use rmpv_stream::stream_lavf::{
    get_safe_protocols, get_unsafe_protocols, mp_setup_av_network_options, normalize_url,
};
use rmpv_stream_difftest::c;
use rmpv_stream_difftest::harness::{CancelPair, Env, Pair, Special, assert_same, close, open};
use rmpv_stream_difftest::lavf::{
    c_avdict_print_unset, c_get_safe_protocols, c_get_unsafe_protocols, c_lavf_control,
    c_normalize_url, c_setup_av_network_options, dict_of,
};

use crate::file::read_and_seek;
use crate::files::{TempDir, path_bytes, sample, samples};
use crate::open::texts;
use crate::ops::{World, printable};
use crate::run;

fn show(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A key or a value: few different ones, so that keys meet again, in
/// either case.
fn word(rng: &mut Rng) -> Vec<u8> {
    match rng.below(6) {
        0 => rng
            .pick(&[
                &b"icy"[..],
                b"ICY",
                b"Icy",
                b"timeout",
                b"TimeOut",
                b"headers",
                b"",
            ])
            .to_vec(),
        1 => printable(rng, 6),
        _ => vec![rng.pick(b"abAB"); 1 + rng.below(2)],
    }
}

fn pairs(rng: &mut Rng, max: usize) -> Vec<(Vec<u8>, Vec<u8>)> {
    (0..rng.below(max + 1))
        .map(|_| (word(rng), word(rng)))
        .collect()
}

fn r_dict(pairs: &[(Vec<u8>, Vec<u8>)]) -> AvDictionary {
    let mut dict = av_dict_new();
    for (key, value) in pairs {
        av_dict_set(&mut dict, key, value);
    }
    dict
}

fn entries(dict: &AvDictionary) -> Vec<(Vec<u8>, Vec<u8>)> {
    dict.elems
        .iter()
        .map(|e| (e.key.clone(), e.value.clone()))
        .collect()
}

/// The port's model of `AVDictionary` against libavutil's: `av_dict_set`
/// with no flags, as `stream_lavf.c` and `mp_set_avdict` call it, and
/// `mp_set_avdict` and `mp_avdict_print_unset` on the result.
#[test]
fn av_dict_set_c() {
    let w = World::new();
    run(
        "av_dict_set, mp_set_avdict, mp_avdict_print_unset",
        0x5701,
        100_000,
        |rng| {
            let first = pairs(rng, 8);
            let more = pairs(rng, 4);
            let mut dict = r_dict(&first);
            let kv: Vec<Vec<u8>> = more
                .iter()
                .flat_map(|(k, v)| [k.clone(), v.clone()])
                .collect();
            mp_set_avdict(&mut dict, &kv);
            let mut all = first;
            all.extend(more);
            let c_entries = dict_of(&all);
            assert_eq!(c_entries, entries(&dict), "av_dict_set of {all:?}");
            if rng.chance(8) {
                // Not MSGL_STATUS (4): mpv keeps it out of the log buffer the
                // test reads the C's messages from.
                let msgl = rng.pick(&[0, 1, 2, 3, 5, 6]);
                c_avdict_print_unset(c!(dt_env_log_ptr(w.env.c)), msgl, &all);
                mp_avdict_print_unset(&mut RealHost, &global_log(&w.env.r), msgl, &dict);
                assert_eq!(
                    texts(&w.env.c_logs()),
                    texts(&Env::r_logs()),
                    "mp_avdict_print_unset of {all:?}"
                );
            }
        },
    );
}

/// The two protocol lists: one result each, of the libavformat at hand.
#[test]
fn get_safe_protocols_c() {
    rmpv_stream_difftest::lavf::install();
    run(
        "get_safe_protocols, get_unsafe_protocols",
        0x5702,
        1,
        |_| {
            let safe = c_get_safe_protocols();
            assert!(safe.iter().any(|p| p == b"http"), "libavformat has no http");
            assert_eq!(
                safe,
                get_safe_protocols(&mut RealHost,),
                "get_safe_protocols"
            );
            let unsafe_protocols = c_get_unsafe_protocols();
            assert!(unsafe_protocols.iter().any(|p| p == b"file"));
            assert_eq!(
                unsafe_protocols,
                get_unsafe_protocols(&mut RealHost,),
                "get_unsafe_protocols"
            );
        },
    );
}

#[test]
fn normalize_url_c() {
    run("normalize_url", 0x5703, 100_000, |rng| {
        let mut url = rng
            .pick(&[
                &b"http://"[..],
                b"https://",
                b"mmsh://",
                b"mmshttp://",
                b"httproxy://",
                b"httpproxy://",
                b"HTTP://",
                b"http:/",
                b"http",
                b"ftp://",
                b"file://",
                b"",
            ])
            .to_vec();
        for _ in 0..rng.below(16) {
            match rng.below(4) {
                0 => url.push(1 + rng.below(255) as u8),
                1 => url.push(rng.pick(b":/?#[]@!$&'()*+,;=% \"<>\\^`{|}~-._")),
                _ => url.push(b' ' + rng.below(95) as u8),
            }
        }
        assert_eq!(
            c_normalize_url(&url),
            normalize_url(&url),
            "normalize_url({:?})",
            show(&url)
        );
    });
}

/// Option values for a core: any mix of the options
/// `mp_setup_av_network_options` reads.
fn network_options(rng: &mut Rng, dir: &TempDir) -> Vec<(&'static str, Vec<u8>)> {
    let mut out: Vec<(&'static str, Vec<u8>)> = Vec::new();
    let file = |rng: &mut Rng| match rng.below(6) {
        0 => Vec::new(),
        1 => b"relative/name".to_vec(),
        2 => b"~/in home".to_vec(),
        3 => b"~".to_vec(),
        4 => dir.path("cookies.txt"),
        _ => dir.path(rng.pick(&["missing", "empty", "garbage"])),
    };
    if rng.chance(2) {
        out.push(("user-agent", text(rng)));
    }
    if rng.chance(2) {
        out.push(("cookies", rng.pick(&[&b"yes"[..], b"yes", b"no"]).to_vec()));
    }
    if rng.chance(2) {
        out.push(("cookies-file", file(rng)));
    }
    if rng.chance(3) {
        out.push(("referrer", text(rng)));
    }
    for _ in 0..rng.pick(&[0, 0, 1, 3]) {
        out.push(("http-header-fields-append", text(rng)));
    }
    if rng.chance(2) {
        out.push(("tls-verify", rng.pick(&[&b"yes"[..], b"no"]).to_vec()));
    }
    for name in ["tls-ca-file", "tls-cert-file", "tls-key-file"] {
        if rng.chance(3) {
            out.push((name, file(rng)));
        }
    }
    timeout_and_proxy(rng, &mut out);
    out
}

/// A text option value: empty or printable.
fn text(rng: &mut Rng) -> Vec<u8> {
    match rng.below(4) {
        0 => Vec::new(),
        _ => printable(rng, 10),
    }
}

/// The rest of [`network_options`]: the timeout, the proxy and the
/// `libavformat` options.
fn timeout_and_proxy(rng: &mut Rng, out: &mut Vec<(&'static str, Vec<u8>)>) {
    if rng.chance(2) {
        let seconds = rng.pick(&[
            &b"0"[..],
            b"5",
            b"0.5",
            b"0.0000001",
            b"0.0000009",
            b"123456.789",
            b"1.9999999",
            b"9000000000",
        ]);
        out.push(("network-timeout", seconds.to_vec()));
    }
    if rng.chance(3) {
        out.push(("http-proxy", text(rng)));
    }
    for _ in 0..rng.pick(&[0, 0, 1, 3]) {
        let mut kv = rng
            .pick(&[
                &b"icy"[..],
                b"ICY",
                b"Timeout",
                b"tls_verify",
                b"cookies",
                b"x",
                b"reconnect",
            ])
            .to_vec();
        kv.push(b'=');
        kv.extend_from_slice(&printable(rng, 5));
        out.push(("stream-lavf-o-append", kv));
    }
}

/// `mp_setup_av_network_options` with every option set and not, on an
/// empty dictionary and on one that has entries, for every kind of target
/// format. The cookie file is read through the stream layer on both sides.
#[test]
fn mp_setup_av_network_options_c() {
    let dir = TempDir::new("netopts");
    std::fs::write(
        dir.0.join("cookies.txt"),
        "# Netscape HTTP Cookie File\n\
         .example.com\tTRUE\t/\tFALSE\t0\tname\tvalue\n\
         example.org\tFALSE\t/a path\tTRUE\t2147483647\tother\twith space\n",
    )
    .unwrap();
    std::fs::write(dir.0.join("empty"), "").unwrap();
    std::fs::write(dir.0.join("garbage"), b"\x00\xff no cookies here\n\t\t\t\n").unwrap();
    // A core for each case: creating one costs far more than the call.
    run("mp_setup_av_network_options", 0x5704, 400, |rng| {
        let options = network_options(rng, &dir);
        let env = Env::with(4096, false, true, false, &options);
        for _ in 0..4 {
            let before = pairs(rng, 3);
            let target_fmt = rng.pick(&[None, None, Some(&b"rtsp"[..]), Some(b"rtp"), Some(b"")]);
            let what = format!("{options:?} on {before:?} for {target_fmt:?}");
            let c_entries = c_setup_av_network_options(
                &before,
                target_fmt,
                env.global(),
                c!(dt_env_log_ptr(env.c)),
            );
            let mut dict = r_dict(&before);
            mp_setup_av_network_options(
                &mut RealHost,
                &mut dict,
                target_fmt,
                &env.r,
                &global_log(&env.r),
            );
            assert_eq!(c_entries, entries(&dict), "{what}");
            assert_eq!(
                texts(&env.c_logs()),
                texts(&Env::r_logs()),
                "{what}: messages"
            );
        }
    });
}

/// `stream_control` on a `stream_lavf` stream, with the argument each
/// command takes.
pub(crate) fn control(rng: &mut Rng, p: &mut Pair) -> String {
    let cmd = rng.pick(&[
        STREAM_CTRL_AVSEEK,
        STREAM_CTRL_HAS_AVSEEK,
        STREAM_CTRL_GET_METADATA,
        STREAM_CTRL_GET_METADATA,
        3,
        7,
    ]);
    let avseek = StreamAvseek {
        stream_index: rng.below(3) as i32 - 1,
        timestamp: rng.below(100_000) as i64 - 10,
        flags: rng.below(4) as i32,
    };
    let what = format!(
        "stream_control({cmd}, {}, {}, {})",
        avseek.stream_index, avseek.timestamp, avseek.flags
    );
    let (c_ret, c_tags) = c_lavf_control(
        p.c,
        cmd,
        avseek.stream_index,
        avseek.timestamp,
        avseek.flags,
    );
    let mut arg = match cmd {
        STREAM_CTRL_AVSEEK => ControlArg::Avseek(avseek),
        STREAM_CTRL_GET_METADATA => ControlArg::Metadata(None),
        _ => ControlArg::Null,
    };
    assert_eq!(
        c_ret,
        stream::stream_control(&mut RealHost, &mut p.r, cmd, &mut arg),
        "{what}"
    );
    let r_tags = match arg {
        ControlArg::Metadata(Some(tags)) => Some((tags.keys, tags.values)),
        _ => None,
    };
    assert_eq!(c_tags, r_tags, "{what}: the tags");
    what
}

/// A URL for `open_f`: one the C answers without libavformat, one that
/// libavformat opens from this machine alone, or one it refuses.
fn lavf_url(rng: &mut Rng) -> Vec<u8> {
    let (file, _) = sample(rng);
    let mut out = rng
        .pick(&[
            &b"ffmpeg://"[..],
            b"ffmpeg://",
            b"lavf://",
            b"lavf://ffmpeg://",
            b"ffmpeg://lavf://",
        ])
        .to_vec();
    match rng.below(16) {
        0..=3 => {
            out.extend_from_slice(rng.pick(&[
                &b"file:"[..],
                b"file:",
                b"",
                b"cache:",
                b"cache:file:",
            ]));
            out.extend_from_slice(&file);
        }
        4 => {
            out.extend_from_slice(b"concat:");
            out.extend_from_slice(&file);
            out.push(b'|');
            out.extend_from_slice(&sample(rng).0);
        }
        5 => {
            out.extend_from_slice(
                format!(
                    "subfile,,start,{},end,{},,:",
                    rng.below(6000),
                    rng.below(30_000)
                )
                .as_bytes(),
            );
            out.extend_from_slice(&file);
        }
        6 => {
            out.extend_from_slice(rng.pick(&[
                &b"data:text/plain;base64,SGVsbG8sIHdvcmxkIQ=="[..],
                b"data:,plain%20text",
                b"data:application/octet-stream,",
                b"data:no comma",
            ]));
        }
        7 => {
            out.extend_from_slice(rng.pick(&[
                &b"file:"[..],
                b"",
                b"crypto:",
                b"md5:",
                b"nosuchproto:",
            ]));
            out.extend_from_slice(&path_bytes(samples()));
            out.extend_from_slice(b"/no such file");
        }
        8 | 9 => {
            // The demuxer opens these, so the C makes no connection.
            let scheme = rng.pick(&[&b"rtsp:"[..], b"rtsps:", b"rtp:", b"rtsp://", b"rtp://"]);
            if rng.chance(2) {
                out = scheme.to_vec();
            } else {
                out.extend_from_slice(scheme);
            }
            out.extend_from_slice(&printable(rng, 8));
        }
        10 => {
            // A scheme the C rewrites, to a host name that is not one: the
            // name is refused before any connection.
            out = rng
                .pick(&[
                    &b"mms://"[..],
                    b"mmshttp://",
                    b"dav://",
                    b"webdav://",
                    b"davs://",
                    b"webdavs://",
                    b"http://",
                    b"rtmp://",
                ])
                .to_vec();
            out.extend_from_slice(b"[not a host/");
            out.extend_from_slice(&printable(rng, 6));
        }
        11 => out.extend_from_slice(&path_bytes(samples())),
        _ => out.extend_from_slice(&printable(rng, 10)),
    }
    out
}

/// `open_f` of `stream_lavf.c`, by itself and through the protocol list,
/// with `fill_buffer`, `seek`, `get_size`, `control` and `close_f`.
#[test]
fn stream_lavf_open_c() {
    let mut w = World::new();
    w.env = Env::with(
        4096,
        false,
        true,
        false,
        &[("stream-lavf-o-append", b"no_such_option=1".to_vec())],
    );
    run("open_f (stream_lavf.c)", 0x5705, 20_000, |rng| {
        let url = lavf_url(rng);
        let mut flags = rng.pick(&[1, 1, 1, 2, 3, 4]) << 2;
        if rng.chance(5) {
            flags |= stream::STREAM_SILENT;
        }
        let sinfo = rng.pick(&[12, 13, -1, -1]);
        match rng.below(8) {
            0 => w.cancel.trigger(),
            1 | 2 => w.cancel.reset(),
            _ => {}
        }
        let cancel = rng.chance(2).then_some(&w.cancel);
        let (ret, pair, _) = open(&w.env, cancel, &url, flags, sinfo, Special::None);
        let what = format!("{:?} flags {flags:#x} sinfo {sinfo} -> {ret}", show(&url));
        w.assert_same(&what);
        if let Some(mut p) = pair {
            assert_same(&p, &what);
            for _ in 0..rng.below(3) {
                read_and_seek(rng, &mut p, &what);
                let done = control(rng, &mut p);
                assert_same(&p, &format!("{what}, {done}"));
            }
            close(p);
        }
        w.assert_same(&format!("{what}, closed"));
    });
}

/// Writing through libavformat: `write_buffer` on `ffmpeg://file:`. Each
/// side writes a file of its own name through its own stream.
#[test]
fn stream_lavf_write_c() {
    let w = World::new();
    let dir = TempDir::new("lavfwrite");
    run("write_buffer (stream_lavf.c)", 0x5706, 3000, |rng| {
        let mut url = b"ffmpeg://file:".to_vec();
        let name = rng.pick(&["out", "out", "no such dir/out"]);
        url.extend_from_slice(&dir.path(name));
        let flags = STREAM_ORIGIN_DIRECT | STREAM_WRITE;
        let (ret, pair, _) = open(
            &w.env,
            None,
            &url,
            flags,
            rng.pick(&[13, -1]),
            Special::None,
        );
        let what = format!("{:?} for writing -> {ret}", show(&url));
        w.assert_same(&what);
        let mut written = Vec::new();
        if let Some(mut p) = pair {
            assert_same(&p, &what);
            for _ in 0..rng.below(5) {
                let len = rng.pick(&[0, 10, 5000, 40_000]);
                let data = bytes(rng, len);
                let n = data.len() as i32;
                assert_eq!(
                    c!(stream_write_buffer(p.c, data.as_ptr().cast_mut().cast(), n)),
                    stream::stream_write_buffer(&mut RealHost, &mut p.r, &data, n),
                    "{what}: stream_write_buffer({n})"
                );
                written.extend_from_slice(&data);
                assert_same(&p, &format!("{what}, wrote {n}"));
            }
            close(p);
            // Both streams wrote the same bytes at the same places.
            assert_eq!(
                std::fs::read(dir.0.join("out")).unwrap(),
                written,
                "{what}: the file"
            );
            std::fs::remove_file(dir.0.join("out")).unwrap();
        }
        w.assert_same(&format!("{what}, closed"));
    });
}

/// What the test's HTTP server sends for one request: a stream with ICY
/// metadata every 32 bytes, as an internet radio sends it.
fn icy_response(path: &str) -> Vec<u8> {
    if path == "/moved" {
        return b"HTTP/1.1 302 Found\r\nLocation: /radio\r\nContent-Length: 0\r\n\
                 Connection: close\r\n\r\n"
            .to_vec();
    }
    if path != "/radio" && path != "/plain" {
        return b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            .to_vec();
    }
    let mut out = b"HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\n".to_vec();
    if path == "/plain" {
        out.extend_from_slice(b"Connection: close\r\n\r\nno metadata in this one");
        return out;
    }
    out.extend_from_slice(
        b"icy-name: Test Radio\r\nicy-genre: noise\r\nicy-br: 128\r\nicy-metaint: 32\r\n\
          Connection: close\r\n\r\n",
    );
    for (n, title) in [
        &b"StreamTitle='First';"[..],
        b"",
        b"StreamTitle='Second - \xe9';StreamUrl='';",
    ]
    .iter()
    .enumerate()
    {
        out.extend((0..32).map(|i| b'a' + ((n * 32 + i) % 26) as u8));
        let blocks = title.len().div_ceil(16);
        out.push(blocks as u8);
        out.extend_from_slice(title);
        out.resize(out.len() + blocks * 16 - title.len(), 0);
    }
    out.extend_from_slice(b"the end");
    out
}

/// Serves `icy_response` on the loopback address until the process ends.
/// Returns the port.
fn icy_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for connection in listener.incoming() {
            let Ok(mut connection) = connection else {
                continue;
            };
            let mut request = Vec::new();
            let mut byte = [0_u8; 1];
            while !request.ends_with(b"\r\n\r\n") && connection.read(&mut byte).unwrap_or(0) == 1 {
                request.push(byte[0]);
            }
            let line = String::from_utf8_lossy(&request).into_owned();
            let path = line.split(' ').nth(1).unwrap_or("");
            // One write, so that all of it is there when the reader looks.
            let _ = connection.write_all(&icy_response(path));
        }
    });
    port
}

/// A stream over HTTP, from a server of the test on the loopback address:
/// `open_f` with the options of the core, the MIME type, the URL after a
/// redirect, and `read_icy` through `STREAM_CTRL_GET_METADATA` before and
/// after the stream passes a metadata packet. The bytes arrive in pieces
/// the test does not choose, so the calls read all there is, and the
/// buffers are compared only before the first read.
#[test]
fn stream_lavf_http_c() {
    let port = icy_server();
    let env = Env::with(
        4096,
        false,
        true,
        false,
        &[
            ("user-agent", b"rmpv difftest".to_vec()),
            ("http-header-fields-append", b"X-Test: 1".to_vec()),
            ("network-timeout", b"20".to_vec()),
        ],
    );
    let cancel = CancelPair::new();
    run(
        "open_f, read_icy (stream_lavf.c) over HTTP",
        0x5707,
        300,
        |rng| {
            let path = rng.pick(&["radio", "radio", "radio", "moved", "plain", "missing"]);
            let scheme = rng.pick(&[
                "http",
                "http",
                "dav",
                "webdav",
                "ffmpeg://http",
                "lavf://http",
            ]);
            let url = format!("{scheme}://127.0.0.1:{port}/{path}").into_bytes();
            let flags = rng.pick(&[1, 3]) << 2;
            let (ret, pair, _) = open(&env, Some(&cancel), &url, flags, -1, Special::None);
            let what = format!("{:?} flags {flags:#x} -> {ret}", show(&url));
            env.assert_same_logs(&what);
            let Some(mut p) = pair else { return };
            assert_same(&p, &what);
            let mut trail = Vec::new();
            for _ in 0..rng.below(6) {
                if rng.chance(2) {
                    let n = rng.pick(&[1, 10, 31, 32, 33, 64, 200]);
                    let (mut cb, mut rb) = (vec![0_u8; n as usize], vec![0_u8; n as usize]);
                    assert_eq!(
                        c!(stream_read(p.c, cb.as_mut_ptr().cast(), n)),
                        stream::stream_read(&mut RealHost, &mut p.r, &mut rb, n),
                        "{what}: stream_read({n}) after {trail:?}"
                    );
                    assert_eq!(
                        cb, rb,
                        "{what}: stream_read({n}) after {trail:?}, the bytes"
                    );
                    trail.push(format!("read {n}"));
                } else {
                    // The packet libavformat has is the last one it read, and
                    // it reads ahead: so only after all was read is it known.
                    let all = 1 << 16;
                    let (mut cb, mut rb) = (vec![0_u8; all as usize], vec![0_u8; all as usize]);
                    let c_n = c!(stream_read(p.c, cb.as_mut_ptr().cast(), all));
                    assert_eq!(
                        c_n,
                        stream::stream_read(&mut RealHost, &mut p.r, &mut rb, all),
                        "{what}: the rest"
                    );
                    assert_eq!(cb, rb, "{what}: the rest, the bytes");
                    trail.push(control(rng, &mut p));
                }
            }
            close(p);
            env.assert_same_logs(&format!("{what}, closed"));
        },
    );
}
