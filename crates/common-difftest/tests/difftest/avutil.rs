//! What the port carries of libavutil, against the library that mpv's build
//! links with.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{null, null_mut};

use rmpv_common::avutil::{
    self as port, AV_DICT_IGNORE_SUFFIX, AV_DICT_MATCH_CASE, AvDictionary, AvDictionaryEntry,
    AvRational, av_dict_get, av_dict_new,
};
use rmpv_common::ffmpeg::av_packet_new;
use rmpv_common::real::avutil::av_strerror as port_av_strerror;
use rmpv_common_difftest::av::{
    from_c_layout, from_c_packet, from_c_rational, to_c_packet, to_c_rational,
};
use rmpv_common_difftest::{N, run, show};
use rmpv_misc_difftest::ffi::{self, borrow};
use rmpv_misc_difftest::input::{self, Rng, cstring};
use rmpv_misc_difftest::{c, copy_cstr};

/// `AV_DICT_MULTIKEY`.
const AV_DICT_MULTIKEY: c_int = 64;

/// The same dictionary for both sides. Its keys may repeat.
pub(crate) fn dictionary(
    rng: &mut Rng,
    pairs: &[(Vec<u8>, Vec<u8>)],
) -> (*mut c_void, AvDictionary) {
    let mut c_dict = null_mut();
    let mut r_dict = av_dict_new();
    for (key, value) in pairs {
        let (k, v) = (cstring(key), cstring(value));
        let (k, v) = (k.as_ptr().cast::<c_char>(), v.as_ptr().cast::<c_char>());
        let flags = AV_DICT_MULTIKEY + rng.below(2) as c_int;
        let ret = c!(av_dict_set(&raw mut c_dict, k, v, flags));
        assert!(ret >= 0, "av_dict_set: {ret}");
        r_dict.elems.push(AvDictionaryEntry {
            key: key.clone(),
            value: value.clone(),
        });
    }
    (c_dict, r_dict)
}

/// A short key, so that equal ones, ones that differ in case and ones that
/// start with another are common.
pub(crate) fn key(rng: &mut Rng) -> Vec<u8> {
    match rng.below(12) {
        0 => Vec::new(),
        1 => input::text(rng, 6),
        _ => {
            let len = 1 + rng.below(3);
            (0..len).map(|_| rng.pick(b"abAB")).collect()
        }
    }
}

#[test]
fn av_dict_get_c() {
    run("av_dict_get", 10, N, |rng| {
        let count = rng.below(6);
        let pairs: Vec<_> = (0..count)
            .map(|_| (key(rng), input::text(rng, 4)))
            .collect();
        let (mut c_dict, r_dict) = dictionary(rng, &pairs);
        let wanted = key(rng);
        let c_wanted = cstring(&wanted);
        let flags = rng.pick(&[
            0,
            AV_DICT_MATCH_CASE,
            AV_DICT_IGNORE_SUFFIX,
            AV_DICT_MATCH_CASE | AV_DICT_IGNORE_SUFFIX,
        ]);
        let mut c_entry = null();
        let mut r_entry = None;
        loop {
            c_entry = c!(av_dict_get(
                c_dict,
                c_wanted.as_ptr().cast(),
                c_entry,
                flags
            ));
            r_entry = av_dict_get(&r_dict, &wanted, r_entry, flags);
            assert_eq!(
                !c_entry.is_null(),
                r_entry.is_some(),
                "{} in {pairs:?}",
                show(&wanted)
            );
            let Some(i) = r_entry else { break };
            let e = borrow::<ffi::AvDictionaryEntry>(c_entry.cast());
            assert_eq!(copy_cstr(e.key), r_dict.elems[i].key);
            assert_eq!(copy_cstr(e.value), r_dict.elems[i].value);
        }
        c!(av_dict_free(&raw mut c_dict));
    });
}

/// An error code: those of libavutil's own table, two tags it does not have,
/// `errno`s and unknown numbers.
pub(crate) fn errnum(rng: &mut Rng) -> i32 {
    const TAGS: [&[u8; 4]; 26] = [
        b"\xf8BSF", b"BUG!", b"BUG ", b"BUFS", b"\xf8DEC", b"\xf8DEM", b"\xf8ENC", b"EOF ",
        b"EXIT", b"EXT ", b"\xf8FIL", b"INDA", b"\xf8MUX", b"\xf8OPT", b"PAWE", b"\xf8PRO",
        b"\xf8STR", b"UNKN", b"\xf8400", b"\xf8401", b"\xf8403", b"\xf8404", b"\xf84XX",
        b"\xf85XX", b"\xf8402", b"NONE",
    ];
    match rng.below(6) {
        0 => -i32::from_le_bytes(*rng.pick(&TAGS)),
        1 => rng.pick(&[
            -0x636e_6701,
            -0x636e_6702,
            -0x636e_6701 | -0x636e_6702,
            -0x636e_6703,
            -0x2bb2_afa8,
        ]),
        2 => rng.int().max(-i32::MAX),
        _ => -(rng.below(150) as i32),
    }
}

#[test]
fn av_strerror() {
    run("av_strerror", 11, N, |rng| {
        let e = errnum(rng);
        let size = rng.pick(&[0, 1, 2, 16, 20, 64, 80, 100]);
        let mut c_buf = [0xaa_u8; 100];
        let mut r_buf = [0xaa_u8; 100];
        let want = c!(av_strerror(e, c_buf.as_mut_ptr().cast(), size));
        let got = port_av_strerror(e, &mut r_buf, size);
        assert_eq!(want, got, "{e} in {size}");
        assert_eq!(show(&c_buf), show(&r_buf), "{e} in {size}");
    });
}

/// An `AVRational`: a usual time base, or any two numbers near an edge.
pub(crate) const fn rational(rng: &mut Rng) -> AvRational {
    let usual = [
        (1, 1_000_000),
        (1, 1000),
        (1, 90_000),
        (1, 999),
        (1, 1001),
        (1001, 24_000),
        (1, 25),
        (1, 1),
        (i32::MAX, 1),
        (1, i32::MAX),
        (i32::MAX, i32::MAX - 1),
        (0, 1),
    ];
    let (num, den) = match rng.below(4) {
        0 => (rng.int(), rng.int()),
        1 => (rng.next_u64() as i32, rng.next_u64() as i32),
        2 => (1 + rng.below(4000) as i32, 1 + rng.below(100_000) as i32),
        _ => rng.pick(&usual),
    };
    AvRational { num, den }
}

/// The bits of a time in seconds: usual ones, those halfway between two
/// ticks of a time base, and any `double`.
pub(crate) fn seconds(rng: &mut Rng) -> u64 {
    match rng.below(5) {
        0 => rng.next_u64(),
        1 => rng
            .pick(&[
                0.0,
                -0.0,
                -9_223_372_036_854_775_808.0,
                9_223_372_036_854_775_807.0,
                -9_223_372_036_854_774_784.0,
                9_223_372_036_854.775,
                1e300,
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::MIN_POSITIVE,
            ])
            .to_bits(),
        2 => (f64::from(rng.int()) + 0.5).to_bits(),
        3 => ((rng.below(2_000_001) as f64 - 1e6) / rng.pick(&[1e6, 9e4, 25.0, 1e3])).to_bits(),
        _ => (rng.below(1 << 40) as f64 / 1e6).to_bits(),
    }
}

#[test]
fn rationals() {
    run("av_q2d, av_inv_q", 12, N, |rng| {
        let a = rational(rng);
        let want = c!(dt_av_q2d(to_c_rational(a)));
        let got = f64::from_bits(port::av_q2d(a));
        assert!(
            want.to_bits() == got.to_bits() || (want.is_nan() && got.is_nan()),
            "{a:?}"
        );
        let want = from_c_rational(c!(dt_av_inv_q(to_c_rational(a))));
        assert_eq!(want, port::av_inv_q(a));
    });
}

/// A numerator or a denominator of `av_reduce`, above `INT64_MIN`.
fn wide(rng: &mut Rng) -> i64 {
    match rng.below(5) {
        0 => i64::from(rng.int()),
        1 => rng.pick(&[
            1 << 61,
            1 << 62,
            i64::MAX,
            -i64::MAX,
            1 << 31,
            (1 << 31) - 1,
        ]),
        2 => rng.next_u64() as i64 >> rng.below(63),
        _ => 1 + rng.below(1_000_000) as i64,
    }
    .max(-i64::MAX)
}

#[test]
fn av_reduce() {
    run("av_reduce", 13, 10 * N, |rng| {
        let (num, den) = (wide(rng), wide(rng));
        let max = rng.pick(&[1, 2, 255, 1000, 1_000_000, 2_147_483_647]);
        let (mut c_num, mut c_den) = (0, 0);
        let want = c!(av_reduce(&raw mut c_num, &raw mut c_den, num, den, max));
        let (got, r) = port::av_reduce(num, den, max);
        assert_eq!(
            (want, c_num, c_den),
            (got, r.num, r.den),
            "{num}/{den} in {max}"
        );
    });
}

#[test]
fn av_d2q() {
    run("av_d2q", 14, 10 * N, |rng| {
        let d = if rng.chance(3) {
            let den = (1 + rng.below(100_000)) as f64;
            (f64::from(rng.int()) / den).to_bits()
        } else {
            seconds(rng)
        };
        let max = rng.pick(&[1, 2, 255, 1000, 1_000_000, i32::MAX]);
        let want = from_c_rational(c!(av_d2q(f64::from_bits(d), max)));
        assert_eq!(want, port::av_d2q(d, max), "{d:#x} in {max}");
    });
}

#[test]
fn av_dict_set() {
    run("av_dict_set", 15, N, |rng| {
        let count = rng.below(5);
        let pairs: Vec<_> = (0..count)
            .map(|_| (key(rng), input::text(rng, 4)))
            .collect();
        let (mut c_dict, mut r_dict) = dictionary(rng, &pairs);
        let (k, v) = (key(rng), input::text(rng, 4));
        let (c_k, c_v) = (cstring(&k), cstring(&v));
        let ret = c!(av_dict_set(
            &raw mut c_dict,
            c_k.as_ptr().cast(),
            c_v.as_ptr().cast(),
            0
        ));
        assert!(ret >= 0, "av_dict_set: {ret}");
        port::av_dict_set(&mut r_dict, &k, &v);
        let mut c_entry = null();
        for e in &r_dict.elems {
            c_entry = c!(av_dict_get(
                c_dict,
                c"".as_ptr(),
                c_entry,
                AV_DICT_IGNORE_SUFFIX
            ));
            assert!(!c_entry.is_null(), "{k:?} in {pairs:?}");
            let c_e = borrow::<ffi::AvDictionaryEntry>(c_entry.cast());
            assert_eq!(copy_cstr(c_e.key), e.key, "{k:?} in {pairs:?}");
            assert_eq!(copy_cstr(c_e.value), e.value, "{k:?} in {pairs:?}");
        }
        let end = c!(av_dict_get(
            c_dict,
            c"".as_ptr(),
            c_entry,
            AV_DICT_IGNORE_SUFFIX
        ));
        assert!(end.is_null(), "{k:?} in {pairs:?}");
        c!(av_dict_free(&raw mut c_dict));
    });
}

#[test]
fn av_channel_layout_from_mask() {
    run("av_channel_layout_from_mask", 16, N, |rng| {
        let mask = match rng.below(3) {
            0 => rng.pick(&[0, 1, 3, 1 << 63, u64::MAX]),
            1 => rng.next_u64(),
            _ => 1 << rng.below(64),
        };
        let mut c_layout = ffi::AvChannelLayout {
            order: 0,
            nb_channels: 7,
            u: 0,
            opaque: 0,
        };
        let mut r_layout = port::av_channel_layout_unspec(7);
        let want = c!(av_channel_layout_from_mask(&raw mut c_layout, mask));
        let got = port::av_channel_layout_from_mask(&mut r_layout, mask);
        assert_eq!(want, got, "{mask:#x}");
        assert_eq!(from_c_layout(&c_layout), r_layout, "{mask:#x}");
    });
}

/// A timestamp: of any size, or the one that means none.
fn timestamp(rng: &mut Rng) -> i64 {
    match rng.below(4) {
        0 => rng.pick(&[i64::MIN, i64::MIN + 1, -1, 0, 1, i64::MAX]),
        1 => i64::from(rng.int()),
        _ => rng.next_u64() as i64 >> rng.below(64),
    }
}

#[test]
fn av_rescale() {
    // `AV_ROUND_NEAR_INF`, as `av_rescale` has it.
    let near_inf = 5;
    run("av_rescale, av_rescale_q", 122, 10 * N, |rng| {
        let (a, b, c) = (timestamp(rng), wide(rng), wide(rng));
        assert_eq!(
            c!(av_rescale_rnd(a, b, c, near_inf)),
            port::av_rescale(a, b, c),
            "{a} * {b} / {c}"
        );
        let (bq, cq) = (rational(rng), rational(rng));
        assert_eq!(
            c!(av_rescale_q(a, to_c_rational(bq), to_c_rational(cq))),
            port::av_rescale_q(a, bq, cq),
            "{a} {bq:?} {cq:?}"
        );
    });
}

#[test]
fn av_packet_rescale_ts() {
    run("av_packet_rescale_ts", 123, N, |rng| {
        let mut r_pkt = av_packet_new();
        r_pkt.pts = timestamp(rng);
        r_pkt.dts = timestamp(rng);
        r_pkt.duration = timestamp(rng);
        let (src, dst) = (rational(rng), rational(rng));
        let mut c_pkt = to_c_packet(&r_pkt);
        c!(av_packet_rescale_ts(
            &raw mut c_pkt,
            to_c_rational(src),
            to_c_rational(dst)
        ));
        rmpv_common::ffmpeg::av_packet_rescale_ts(&mut r_pkt, src, dst);
        assert_eq!(from_c_packet(&c_pkt), r_pkt);
    });
}

#[test]
fn av_ts_make_time_string() {
    run("av_ts_make_time_string", 124, N, |rng| {
        let (ts, tb) = (timestamp(rng), rational(rng));
        let mut buf = [0_u8; 32];
        c!(dt_av_ts_make_time_string(
            buf.as_mut_ptr().cast(),
            ts,
            to_c_rational(tb)
        ));
        let want = copy_cstr(buf.as_ptr().cast());
        assert_eq!(show(&want), show(&port::av_ts_make_time_string(ts, tb)));
    });
}
