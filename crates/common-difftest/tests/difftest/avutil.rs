//! What the port carries of libavutil, against the library that mpv's build
//! links with.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{null, null_mut};

use rmpv_common::avutil::{
    AV_DICT_IGNORE_SUFFIX, AV_DICT_MATCH_CASE, AvDictionary, AvDictionaryEntry, av_dict_get,
    av_dict_new,
};
use rmpv_common::real::avutil::av_strerror as port_av_strerror;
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
