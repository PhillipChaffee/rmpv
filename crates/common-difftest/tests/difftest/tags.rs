//! `common/tags.c`.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{null, null_mut};

use rmpv_common::tags::{self as port, MpTags};
use rmpv_common_difftest::{N, opt_cstr, run};
use rmpv_misc_difftest::c;
use rmpv_misc_difftest::ffi::Bstr;
use rmpv_misc_difftest::input::{self, Rng, cstring};

use crate::avutil::{dictionary, key};

/// `s` as a `char *`: NULL for some empty strings, which both sides take as
/// the empty string.
fn ptr(rng: &mut Rng, s: &[u8]) -> *const c_char {
    if s == b"\0" && rng.chance(2) {
        null()
    } else {
        s.as_ptr().cast()
    }
}

/// The same tags for both sides, with keys that may repeat, which only the
/// field accesses of other mpv code can make.
fn pair(rng: &mut Rng) -> (*mut c_void, MpTags) {
    let c_tags = c!(dt_tags_new());
    let mut r_tags = port::mp_tags_new();
    for _ in 0..rng.below(7) {
        push(c_tags, &mut r_tags, key(rng), input::text(rng, 5));
    }
    (c_tags, r_tags)
}

fn push(c_tags: *mut c_void, r_tags: &mut MpTags, key: Vec<u8>, value: Vec<u8>) {
    c!(dt_tags_push(
        c_tags,
        cstring(&key).as_ptr().cast(),
        cstring(&value).as_ptr().cast()
    ));
    r_tags.keys.push(key);
    r_tags.values.push(value);
}

/// Compares the tags and frees the C's.
fn same(c_tags: *mut c_void, r_tags: &MpTags) {
    let strings = |get: &dyn Fn(c_int) -> *const c_char| -> Vec<Vec<u8>> {
        (0..c!(dt_tags_num(c_tags)))
            .map(|n| opt_cstr(get(n)).unwrap())
            .collect()
    };
    let want = MpTags {
        keys: strings(&|n| c!(dt_tags_key(c_tags, n))),
        values: strings(&|n| c!(dt_tags_value(c_tags, n))),
    };
    assert_eq!(want, *r_tags);
    c!(ta_free(c_tags));
}

#[test]
fn mp_tags_set() {
    run("mp_tags_set_str", 30, N, |rng| {
        let (c_tags, mut r_tags) = pair(rng);
        let (k, v) = (cstring(&key(rng)), cstring(&input::text(rng, 5)));
        c!(mp_tags_set_str(c_tags, ptr(rng, &k), ptr(rng, &v)));
        port::mp_tags_set_str(&mut r_tags, &k, &v);
        same(c_tags, &r_tags);
    });
    run("mp_tags_set_bstr", 31, N, |rng| {
        let (c_tags, mut r_tags) = pair(rng);
        let k = if rng.chance(3) {
            input::bytes(rng, 4)
        } else {
            key(rng)
        };
        let v = input::bytes(rng, 5);
        c!(mp_tags_set_bstr(c_tags, Bstr::of(&k), Bstr::of(&v)));
        port::mp_tags_set_bstr(&mut r_tags, &k, &v);
        same(c_tags, &r_tags);
    });
}

#[test]
fn mp_tags_remove() {
    run("mp_tags_remove_str", 32, N, |rng| {
        let (c_tags, mut r_tags) = pair(rng);
        let k = cstring(&key(rng));
        c!(mp_tags_remove_str(c_tags, ptr(rng, &k)));
        port::mp_tags_remove_str(&mut r_tags, &k);
        same(c_tags, &r_tags);
    });
    run("mp_tags_remove_bstr", 33, N, |rng| {
        let (c_tags, mut r_tags) = pair(rng);
        let k = key(rng);
        c!(mp_tags_remove_bstr(c_tags, Bstr::of(&k)));
        port::mp_tags_remove_bstr(&mut r_tags, &k);
        same(c_tags, &r_tags);
    });
}

#[test]
fn mp_tags_get() {
    run("mp_tags_get_str", 34, N, |rng| {
        let (c_tags, r_tags) = pair(rng);
        let k = cstring(&key(rng));
        let want = opt_cstr(c!(mp_tags_get_str(c_tags, ptr(rng, &k))));
        assert_eq!(want.as_deref(), port::mp_tags_get_str(&r_tags, &k));
        same(c_tags, &r_tags);
    });
    run("mp_tags_get_bstr", 35, N, |rng| {
        let (c_tags, r_tags) = pair(rng);
        let k = key(rng);
        let want = opt_cstr(c!(mp_tags_get_bstr(c_tags, Bstr::of(&k))));
        assert_eq!(want.as_deref(), port::mp_tags_get_bstr(&r_tags, &k));
        same(c_tags, &r_tags);
    });
}

#[test]
fn mp_tags_whole() {
    run("mp_tags_clear", 36, N, |rng| {
        let (c_tags, mut r_tags) = pair(rng);
        c!(mp_tags_clear(c_tags));
        port::mp_tags_clear(&mut r_tags);
        same(c_tags, &r_tags);
    });
    run("mp_tags_dup", 37, N, |rng| {
        let (c_tags, r_tags) = pair(rng);
        same(
            c!(mp_tags_dup(null_mut(), c_tags)),
            &port::mp_tags_dup(&r_tags),
        );
        same(c_tags, &r_tags);
    });
    run("mp_tags_replace", 38, N, |rng| {
        let (c_dst, mut r_dst) = pair(rng);
        let (c_src, r_src) = pair(rng);
        c!(mp_tags_replace(c_dst, c_src));
        port::mp_tags_replace(&mut r_dst, &r_src);
        same(c_dst, &r_dst);
        same(c_src, &r_src);
    });
    run("mp_tags_merge", 39, N, |rng| {
        let (c_dst, mut r_dst) = pair(rng);
        let (c_src, r_src) = pair(rng);
        c!(mp_tags_merge(c_dst, c_src));
        port::mp_tags_merge(&mut r_dst, &r_src);
        same(c_dst, &r_dst);
        same(c_src, &r_src);
    });
}

/// A key around the 320 bytes of the C's buffer.
fn long_key(rng: &mut Rng, tail: &[u8]) -> Vec<u8> {
    let mut k = vec![b'a'; 310 + rng.below(14)];
    k.extend_from_slice(tail);
    k
}

/// An entry of the list of `mp_tags_filtered`, as a C string.
fn filter(rng: &mut Rng, long: bool) -> Vec<u8> {
    let mut k = if long && rng.chance(2) {
        long_key(rng, b"")
    } else {
        key(rng)
    };
    if rng.chance(2) {
        k.push(b'*');
    }
    cstring(&k)
}

#[test]
fn mp_tags_filtered() {
    run("mp_tags_filtered", 40, N, |rng| {
        let (c_tags, mut r_tags) = pair(rng);
        let long = rng.chance(4);
        if long {
            let k = long_key(rng, b"bB");
            push(c_tags, &mut r_tags, k, b"long".to_vec());
        }
        let list: Vec<_> = (0..rng.below(4)).map(|_| filter(rng, long)).collect();
        let mut ends_null: Vec<*const c_char> = list.iter().map(|k| k.as_ptr().cast()).collect();
        ends_null.push(null());
        let c_list = if list.is_empty() && rng.chance(2) {
            null()
        } else {
            ends_null.as_ptr()
        };
        let c_new = c!(mp_tags_filtered(null_mut(), c_tags, c_list));
        same(c_new, &port::mp_tags_filtered(&r_tags, &list));
        same(c_tags, &r_tags);
    });
}

#[test]
fn mp_tags_from_av_dictionary() {
    run("mp_tags_copy_from_av_dictionary", 41, N, |rng| {
        let (c_tags, mut r_tags) = pair(rng);
        let pairs: Vec<_> = (0..rng.below(5))
            .map(|_| (key(rng), input::text(rng, 4)))
            .collect();
        let (mut c_dict, r_dict) = dictionary(rng, &pairs);
        c!(mp_tags_copy_from_av_dictionary(c_tags, c_dict));
        port::mp_tags_copy_from_av_dictionary(&mut r_tags, &r_dict);
        same(c_tags, &r_tags);
        c!(av_dict_free(&raw mut c_dict));
    });
    run("mp_tags_move_from_av_dictionary", 42, N, |rng| {
        let (c_tags, mut r_tags) = pair(rng);
        let pairs: Vec<_> = (0..rng.below(5))
            .map(|_| (key(rng), input::text(rng, 4)))
            .collect();
        let (mut c_dict, mut r_dict) = dictionary(rng, &pairs);
        c!(mp_tags_move_from_av_dictionary(c_tags, &raw mut c_dict));
        port::mp_tags_move_from_av_dictionary(&mut r_tags, &mut r_dict);
        same(c_tags, &r_tags);
        assert!(c_dict.is_null() && r_dict.elems.is_empty());
    });
}
