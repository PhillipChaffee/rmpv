//! The functions of `stream.c` that take no stream: URL escaping, protocol
//! matching, origins, and the protocol list.

use std::ffi::{c_char, c_int};
use std::ptr::null;

use rmpv_misc_difftest::copy_cstr;
use rmpv_misc_difftest::input::{Rng, bytes, cstring, text};
use rmpv_stream::stream::{
    STREAM_ORIGIN_DIRECT, STREAM_ORIGIN_FS, STREAM_ORIGIN_NET, STREAM_ORIGIN_UNSAFE, check_origin,
    hex2dec, match_proto, mp_url_escape, mp_url_unescape, mp_url_unescape_inplace,
    stream_get_proto_list, stream_has_proto,
};
use rmpv_stream::stream_concat::combine_origin;
use rmpv_stream_difftest::c;

use crate::run;

const N: usize = 100_000;

fn take_cstr(p: *mut c_char) -> Vec<u8> {
    let out = copy_cstr(p);
    c!(free(p.cast()));
    out
}

/// A URL-like text: percent escapes, hex digits and protocol prefixes are
/// frequent.
fn url_text(rng: &mut Rng, max_len: usize) -> Vec<u8> {
    let len = rng.below(max_len + 1);
    let mut out = Vec::new();
    while out.len() < len {
        match rng.below(12) {
            0..=2 => out.push(b'%'),
            3..=5 => out.push(rng.pick(b"0123456789abcdefABCDEFgG")),
            6 => out.extend_from_slice(rng.pick(&[&b"://"[..], b":/", b"/", b":", b"%2", b"%%"])),
            7 => out.extend_from_slice(rng.pick(&[
                &b"memory"[..],
                b"hex",
                b"HEX",
                b"null",
                b"slice",
                b"file",
                b"a-b.c+d",
            ])),
            _ => out.extend_from_slice(&text(rng, 3)),
        }
    }
    out.retain(|&b| b != 0);
    out
}

#[test]
fn hex2dec_all() {
    for c in 0..=255_u8 {
        assert_eq!(c!(dt_hex2dec(c as c_char)), hex2dec(c), "hex2dec({c})");
    }
    println!("difftest hex2dec: 256 inputs agree");
}

#[test]
fn mp_url_unescape_inplace_c() {
    run("mp_url_unescape_inplace", 0x5101, N, |rng| {
        let url = url_text(rng, 24);
        // The C string, its terminator, and bytes after it that must stay.
        let mut c_buf = cstring(&url);
        c_buf.extend_from_slice(&bytes(rng, 4));
        let mut r_buf = c_buf.clone();
        c!(mp_url_unescape_inplace(c_buf.as_mut_ptr().cast()));
        mp_url_unescape_inplace(&mut r_buf);
        assert_eq!(c_buf, r_buf, "mp_url_unescape_inplace({url:?})");
    });
}

#[test]
fn mp_url_unescape_c() {
    run("mp_url_unescape", 0x5102, N, |rng| {
        let url = url_text(rng, 24);
        let c_url = cstring(&url);
        let c_out = take_cstr(c!(dt_mp_url_unescape(c_url.as_ptr().cast())));
        assert_eq!(c_out, mp_url_unescape(&url), "mp_url_unescape({url:?})");
        // The port also takes the string with its terminator.
        assert_eq!(
            c_out,
            mp_url_unescape(&c_url),
            "mp_url_unescape({url:?}) with NUL"
        );
    });
}

#[test]
fn mp_url_escape_c() {
    run("mp_url_escape", 0x5103, N, |rng| {
        let mut url = if rng.chance(2) {
            url_text(rng, 24)
        } else {
            bytes(rng, 24)
        };
        url.retain(|&b| b != 0);
        let ok = match rng.below(4) {
            0 => None,
            1 => Some({
                let mut ok = vec![b'~'];
                ok.extend_from_slice(&text(rng, 6));
                ok.retain(|&b| b != 0);
                ok
            }),
            _ => Some({
                let mut ok = bytes(rng, 6);
                ok.retain(|&b| b != 0);
                ok
            }),
        };
        let c_url = cstring(&url);
        let c_ok = ok.as_deref().map(cstring);
        let c_out = take_cstr(c!(dt_mp_url_escape(
            c_url.as_ptr().cast(),
            c_ok.as_ref().map_or(null(), |ok| ok.as_ptr().cast())
        )));
        assert_eq!(
            c_out,
            mp_url_escape(&url, ok.as_deref()),
            "mp_url_escape({url:?}, {ok:?})"
        );
    });
}

#[test]
fn match_proto_c() {
    run("match_proto", 0x5104, N, |rng| {
        let url = url_text(rng, 16);
        let proto: Vec<u8> = match rng.below(4) {
            0 => Vec::new(),
            1 => rng
                .pick(&[
                    &b"memory"[..],
                    b"hex",
                    b"null",
                    b"slice",
                    b"file",
                    b"a-b.c+d",
                ])
                .to_vec(),
            _ => {
                // A prefix of the URL, sometimes in the other case.
                let mut p = url[..rng.below(url.len() + 1)].to_vec();
                if rng.chance(2) {
                    p.make_ascii_uppercase();
                }
                p
            }
        };
        let c_url = cstring(&url);
        let c_proto = cstring(&proto);
        let c_out = c!(dt_match_proto(
            c_url.as_ptr().cast(),
            c_proto.as_ptr().cast()
        ));
        let r_out = match_proto(&url, &proto).map_or(-1, |at| at as i64);
        assert_eq!(c_out, r_out, "match_proto({url:?}, {proto:?})");
    });
}

const fn origin(rng: &mut Rng) -> c_int {
    match rng.below(6) {
        0 => STREAM_ORIGIN_DIRECT,
        1 => STREAM_ORIGIN_FS,
        2 => STREAM_ORIGIN_NET,
        3 => STREAM_ORIGIN_UNSAFE,
        4 => 0,
        _ => rng.int(),
    }
}

#[test]
fn check_origin_c() {
    run("check_origin", 0x5105, N, |rng| {
        let (src, new) = (origin(rng), origin(rng));
        assert_eq!(
            c!(dt_check_origin(src, new)),
            check_origin(src, new),
            "check_origin({src}, {new})"
        );
    });
}

#[test]
fn combine_origin_c() {
    run("combine_origin", 0x5106, N, |rng| {
        let (cur, new) = (origin(rng), origin(rng));
        assert_eq!(
            c!(dt_combine_origin(cur, new)),
            combine_origin(cur, new),
            "combine_origin({cur}, {new})"
        );
    });
}

/// The protocols of the backends that are ported, which is all the port's
/// list can hold: `stream_list` in the port has only their entries.
const PORTED: [&[u8]; 4] = [b"memory", b"hex", b"null", b"slice"];

#[test]
fn stream_get_proto_list_c() {
    for safe_only in [false, true] {
        let c_all = take_cstr(c!(dt_stream_get_proto_list(safe_only)));
        let c_ported: Vec<Vec<u8>> = c_all
            .split(|&b| b == b'\n')
            .filter(|name| PORTED.contains(name))
            .map(<[u8]>::to_vec)
            .collect();
        assert_eq!(
            c_ported,
            stream_get_proto_list(safe_only),
            "stream_get_proto_list({safe_only}), the ported backends' part"
        );
    }
    println!("difftest stream_get_proto_list: 2 inputs agree");
}

#[test]
fn stream_has_proto_c() {
    let c_all = take_cstr(c!(dt_stream_get_proto_list(false)));
    let unported: Vec<&[u8]> = c_all
        .split(|&b| b == b'\n')
        .filter(|name| !name.is_empty() && !PORTED.contains(name))
        .collect();
    run("stream_has_proto", 0x5107, N, |rng| {
        let proto: Vec<u8> = match rng.below(3) {
            0 => rng.pick(&PORTED).to_vec(),
            1 => {
                let mut p = rng.pick(&PORTED).to_vec();
                p.extend_from_slice(&text(rng, 1));
                p.retain(|&b| b != 0);
                p
            }
            _ => url_text(rng, 8),
        };
        // A protocol of a backend that is not ported yet is in the C's list
        // only, and so is the empty protocol, which is stream_file's. They
        // are left out until those backends are ported.
        if proto.is_empty() || unported.contains(&&proto[..]) {
            return;
        }
        let c_proto = cstring(&proto);
        assert_eq!(
            c!(stream_has_proto(c_proto.as_ptr().cast())),
            stream_has_proto(&proto),
            "stream_has_proto({proto:?})"
        );
    });
}
