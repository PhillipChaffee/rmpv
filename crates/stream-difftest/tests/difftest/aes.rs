//! `stream_aes_ctr.c` and the AES of libavutil it calls: the cipher
//! against the library's, the file-local `apply_keystream` and `parse_url`,
//! and `open2` with the callbacks it sets.

use std::ffi::{c_char, c_int};
use std::ptr::null_mut;

use rmpv_misc_difftest::copy_cstr;
use rmpv_misc_difftest::input::{Rng, bytes, cstring};
use rmpv_stream::aes::{av_aes_crypt, av_aes_init};
use rmpv_stream::backend::{self, StreamInfoRef};
use rmpv_stream::cancel::cancel_null;
use rmpv_stream::global::global_share;
use rmpv_stream::real::RealHost;
use rmpv_stream::real::global::global_log;
use rmpv_stream::stream::stream_zeroed;
use rmpv_stream::stream_aes_ctr::{self, apply_keystream, parse_url};
use rmpv_stream_difftest::c;
use rmpv_stream_difftest::harness::{Env, Special, assert_same, close, open};

use crate::file::read_and_seek;
use crate::files::{path_bytes, sample, samples};
use crate::open::{any_flags, texts};
use crate::ops::{World, printable};
use crate::run;

/// The cipher in the mode the stream uses it: every key size, every
/// `key_bits` the library refuses, any number of blocks.
#[test]
fn av_aes_c() {
    run(
        "av_aes_init, av_aes_crypt (libavutil)",
        0x5601,
        100_000,
        |rng| {
            let key_bits = rng.pick(&[128, 128, 192, 256, 256, 0, 64, 129, 255, 512, -128]);
            let mut key = bytes(rng, 32);
            key.resize(32, rng.below(256) as u8);
            let count = rng.below(5) as i32;
            let data: Vec<u8> = (0..16 * count).map(|_| rng.below(256) as u8).collect();
            let mut c_buf = data.clone();
            let c_ret = c!(dt_av_aes(key.as_ptr(), key_bits, c_buf.as_mut_ptr(), count));
            let mut r_buf = data;
            let aes = av_aes_init(&key, key_bits);
            assert_eq!(
                c_ret >= 0,
                aes.is_some(),
                "av_aes_init with {key_bits} bits"
            );
            if let Some(aes) = aes {
                av_aes_crypt(&aes, &mut r_buf, count);
            }
            assert_eq!(
                c_buf, r_buf,
                "av_aes_crypt, {key_bits} bits, {count} blocks"
            );
        },
    );
}

/// An IV whose counter wraps at times: in its low half, or in all of it.
fn any_iv(rng: &mut Rng) -> [u8; 16] {
    let mut iv = [0_u8; 16];
    let ones = rng.pick(&[0, 0, 0, 7, 8, 9, 16]);
    for (n, b) in iv.iter_mut().enumerate() {
        *b = if n >= 16 - ones {
            0xff
        } else {
            rng.below(256) as u8
        };
    }
    iv
}

/// `apply_keystream` at any position: inside a block, across the 256
/// blocks the C makes at a time, and where the counter wraps.
#[test]
fn apply_keystream_c() {
    run("apply_keystream", 0x5602, 30_000, |rng| {
        let key_len = rng.pick(&[16, 24, 32]);
        let key: Vec<u8> = (0..key_len).map(|_| rng.below(256) as u8).collect();
        let iv = any_iv(rng);
        let pos = match rng.below(6) {
            0 => rng.below(40) as u64,
            1 => 4096 * (1 + rng.below(4)) as u64 + rng.below(40) as u64 - 20,
            2 => rng.next_u64(),
            3 => u64::MAX - rng.below(9000) as u64,
            _ => rng.below(100_000) as u64,
        };
        let len = match rng.below(6) {
            0 => 0,
            1 => rng.below(20),
            2 => 4090 + rng.below(12),
            _ => rng.below(10_000),
        };
        let data: Vec<u8> = (0..len).map(|_| rng.below(256) as u8).collect();
        let mut c_data = data.clone();
        c!(dt_apply_keystream(
            key.as_ptr(),
            key_len,
            iv.as_ptr(),
            pos,
            c_data.as_mut_ptr(),
            len as c_int
        ));
        let p = stream_aes_ctr::Priv {
            inner: None,
            aes: av_aes_init(&key, key_len * 8),
            iv,
        };
        let mut r_data = data;
        apply_keystream(&p, pos, &mut r_data, len as i32);
        assert_eq!(
            c_data, r_data,
            "apply_keystream at {pos}, {len} bytes, iv {iv:?}"
        );
    });
}

/// Hex digits, or nearly: `len` characters.
fn hexish(rng: &mut Rng, len: usize) -> Vec<u8> {
    let bad = rng.chance(12);
    (0..len)
        .map(|_| {
            if bad && rng.chance(8) {
                rng.pick(b"gG xX-:@")
            } else {
                rng.pick(b"0123456789abcdefABCDEF")
            }
        })
        .collect()
}

/// The part of an `aes-ctr://` URL before the inner URL, right or wrong in
/// every way `parse_url` checks.
fn aes_params(rng: &mut Rng) -> Vec<u8> {
    let key_len = rng.pick(&[32, 32, 32, 48, 64, 64, 0, 16, 31, 33, 47, 63, 65, 128]);
    let mut out = hexish(rng, key_len);
    if !rng.chance(12) {
        out.push(b':');
    }
    let iv_len = rng.pick(&[32, 32, 32, 32, 32, 32, 0, 16, 31, 33, 64]);
    out.extend_from_slice(&hexish(rng, iv_len));
    if !rng.chance(12) {
        out.push(b'@');
    }
    out
}

#[test]
fn parse_url_c() {
    let w = World::new();
    run("parse_url (stream_aes_ctr.c)", 0x5603, 100_000, |rng| {
        let mut path = aes_params(rng);
        if !rng.chance(8) {
            path.extend_from_slice(&printable(rng, 12));
        }
        let mut url = b"aes-ctr://".to_vec();
        url.extend_from_slice(&path);
        let (c_url, c_path) = (cstring(&url), cstring(&path));
        let (mut c_iv, mut c_block) = ([0_u8; 16], [0_u8; 16]);
        let mut has_aes = 0;
        let mut path_out: *mut c_char = null_mut();
        let c_ret = c!(dt_aes_parse_url(
            c!(dt_env_log_ptr(w.env.c)),
            c_url.as_ptr().cast(),
            c_path.as_ptr().cast(),
            c_iv.as_mut_ptr(),
            &raw mut has_aes,
            c_block.as_mut_ptr(),
            &raw mut path_out
        ));
        let c_path_out = copy_cstr(path_out);
        c!(free(path_out.cast()));

        let mut st = stream_zeroed(
            StreamInfoRef::AesCtr,
            url.clone(),
            path,
            global_log(&w.env.r),
            global_share(&w.env.r),
            cancel_null(),
        );
        st.priv_ = backend::Priv::AesCtr(stream_aes_ctr::Priv {
            inner: None,
            aes: None,
            iv: [0; 16],
        });
        let r_ret = parse_url(&mut RealHost, &mut st);
        let backend::Priv::AesCtr(p) = &st.priv_ else {
            panic!("parse_url changed the kind of priv")
        };
        // The key shows in what the cipher makes of sixteen zero bytes.
        let mut r_block = [0_u8; 16];
        if let Some(aes) = &p.aes {
            av_aes_crypt(aes, &mut r_block, 1);
        }
        let what = format!(
            "parse_url(&mut RealHost, {:?})",
            String::from_utf8_lossy(&url)
        );
        assert_eq!(c_ret, r_ret, "{what}");
        assert_eq!(c_path_out, st.path, "{what}: stream->path");
        assert_eq!(
            (c_iv, has_aes != 0, c_block),
            (p.iv, p.aes.is_some(), r_block),
            "{what}: the IV and the cipher"
        );
        assert_eq!(
            texts(&w.env.c_logs()),
            texts(&Env::r_logs()),
            "{what}: messages"
        );
    });
}

/// An inner URL for `aes-ctr://`: one that opens, a directory, or one that
/// does not open.
fn inner_url(rng: &mut Rng, depth: usize) -> Vec<u8> {
    match rng.below(10) {
        0 | 1 => {
            let mut out = b"memory://".to_vec();
            out.extend_from_slice(&printable(rng, 5000));
            out
        }
        2 => {
            let mut out = b"hex://".to_vec();
            for _ in 0..rng.below(600) {
                out.extend_from_slice(format!("{:02x}", rng.below(256)).as_bytes());
            }
            if rng.chance(6) {
                out.push(b'g');
            }
            out
        }
        3..=5 => {
            let mut out = rng.pick(&[&b"file://"[..], b""]).to_vec();
            out.extend_from_slice(&sample(rng).0);
            out
        }
        6 => {
            let mut out = b"ffmpeg://file:".to_vec();
            out.extend_from_slice(&sample(rng).0);
            out
        }
        7 => path_bytes(samples()),
        8 if depth > 0 => {
            let mut out = b"aes-ctr://".to_vec();
            out.extend_from_slice(&aes_params(rng));
            out.extend_from_slice(&inner_url(rng, depth - 1));
            out
        }
        _ => {
            let mut out = rng
                .pick(&[&b"null://"[..], b"nosuch://", b"/no such dir/"])
                .to_vec();
            out.extend_from_slice(&printable(rng, 4));
            out
        }
    }
}

/// `open2` of `stream_aes_ctr.c`, by itself and through the protocol
/// list, with `fill_buffer`, `seek`, `get_size` and `s_close`: every inner
/// stream, any flags.
#[test]
fn stream_aes_ctr_open_c() {
    let mut w = World::new();
    w.env = Env::new(4096, false, true, false);
    run("open2 (stream_aes_ctr.c)", 0x5604, 30_000, |rng| {
        let mut url = rng
            .pick(&[
                &b"aes-ctr://"[..],
                b"aes-ctr://",
                b"aes-ctr://",
                b"AES-CTR://",
                b"aes-ctr:/",
            ])
            .to_vec();
        url.extend_from_slice(&aes_params(rng));
        url.extend_from_slice(&inner_url(rng, 2));
        // The inner URL may be a path, and a path is not opened for
        // writing: the file backend would cut the file.
        let flags = any_flags(rng) & !rmpv_stream::stream::STREAM_WRITE;
        let sinfo = rng.pick(&[10, -1]);
        let cancel = rng.chance(2).then_some(&w.cancel);
        let (ret, pair, _) = open(&w.env, cancel, &url, flags, sinfo, Special::None);
        let what = format!(
            "{:?} flags {flags:#x} sinfo {sinfo} -> {ret}",
            String::from_utf8_lossy(&url)
        );
        w.assert_same(&what);
        if let Some(mut p) = pair {
            assert_same(&p, &what);
            read_and_seek(rng, &mut p, &what);
            close(p);
        }
        w.assert_same(&format!("{what}, closed"));
    });
}
