//! What `common/` calls in libavutil, in plain Rust: `av_gcd` and the
//! `AVDictionary`.
//!
//! The dictionary is a list of entries in the order libavutil keeps them.
//! The functions follow libavutil 58, which the pinned build links with;
//! the differential tests compare each with it.

use rmpv_misc::clib::cstr_at as at;
use rmpv_misc::ctype::mp_toupper;

/// `AVDictionaryEntry`: a key and its value, both C strings.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvDictionaryEntry {
    /// `key`.
    pub key: Vec<u8>,
    /// `value`.
    pub value: Vec<u8>,
}

/// `AVDictionary *`: empty for NULL.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvDictionary {
    /// `elems`, `count` entries.
    pub elems: Vec<AvDictionaryEntry>,
}

/// `AV_DICT_MATCH_CASE`.
pub const AV_DICT_MATCH_CASE: i32 = 1;
/// `AV_DICT_IGNORE_SUFFIX`.
pub const AV_DICT_IGNORE_SUFFIX: i32 = 2;

/// The NULL dictionary.
#[must_use]
pub fn av_dict_new() -> AvDictionary {
    AvDictionary { elems: Vec::new() }
}

/// `s[j] == key[j]`, without regard to case if `match_case` is false.
fn same_byte(s: u8, key: u8, match_case: bool) -> bool {
    if match_case {
        return s == key;
    }
    mp_toupper(s) == mp_toupper(key)
}

/// Whether `av_dict_get` with these flags takes an entry with the key `s`
/// for `key`.
fn key_matches(s: &[u8], key: &[u8], flags: i32) -> bool {
    let match_case = flags & AV_DICT_MATCH_CASE != 0;
    let mut j = 0;
    while at(key, j) != 0 && same_byte(at(s, j), at(key, j), match_case) {
        j += 1;
    }
    at(key, j) == 0 && (at(s, j) == 0 || flags & AV_DICT_IGNORE_SUFFIX != 0)
}

/// `av_dict_get(m, key, prev, flags)`: the index of the entry where the C
/// returns a pointer to it. `prev` is the index of the previous entry, or
/// `None` for NULL.
#[must_use]
pub fn av_dict_get(m: &AvDictionary, key: &[u8], prev: Option<usize>, flags: i32) -> Option<usize> {
    let mut i = match prev {
        Some(p) => p + 1,
        None => 0,
    };
    while i < m.elems.len() {
        if key_matches(&m.elems[i].key, key, flags) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// `av_dict_free(&m)`.
pub fn av_dict_free(m: &mut AvDictionary) {
    m.elems = Vec::new();
}

/// `ff_ctzll(v)` for a `v` that is not 0.
fn ctz(v: u64) -> u32 {
    63 - (v & 0_u64.wrapping_sub(v)).leading_zeros()
}

/// `llabs(v)` for a `v` that is not `INT64_MIN`.
fn llabs(v: i64) -> i64 {
    if v < 0 { -v } else { v }
}

/// `av_gcd(a, b)` of libavutil's `mathematics.c`. With one argument 0 it is
/// the other, sign and all.
#[must_use]
pub fn av_gcd(a: i64, b: i64) -> i64 {
    if a == 0 {
        return b;
    }
    if b == 0 {
        return a;
    }
    let za = ctz(a as u64);
    let zb = ctz(b as u64);
    let k = if za > zb { zb } else { za };
    let mut u = llabs(a >> za);
    let mut v = llabs(b >> zb);
    while u != v {
        if u > v {
            core::mem::swap(&mut u, &mut v);
        }
        v -= u;
        v >>= ctz(v as u64);
    }
    ((u as u64) << k) as i64
}
