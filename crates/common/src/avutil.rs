//! What `common/` calls in libavutil, in plain Rust: the arithmetic of
//! `AVRational`, the `AVDictionary` and the channel layout of a mask.
//!
//! The dictionary is a list of entries in the order libavutil keeps them.
//! The functions follow libavutil 58, which the pinned build links with;
//! the differential tests compare each with it.

use rmpv_misc::clib::{cstr_at as at, double_eq, strcasecmp};
use rmpv_misc::cprintf::{CArg, vsnprintf};
use rmpv_misc::ctype::mp_toupper;

use crate::cdouble::{
    double_abs, double_add, double_div, double_floor, double_from_i64, double_is_nan, double_lt,
    double_mul, double_to_i64,
};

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

/// `av_dict_set(&m, key, value, 0)` with a `value` that is not NULL.
///
/// Without flags a key matches whatever its case. libavutil 58 puts the
/// last entry in the place of the one it replaces and adds the new entry
/// at the end.
pub fn av_dict_set(m: &mut AvDictionary, key: &[u8], value: &[u8]) {
    let mut found = m.elems.len();
    let mut i = 0;
    while found == m.elems.len() && i < m.elems.len() {
        if strcasecmp(&m.elems[i].key, key) == 0 {
            found = i;
        }
        i += 1;
    }
    if found < m.elems.len() {
        m.elems = without_entry(&m.elems, found);
    }
    m.elems.push(AvDictionaryEntry {
        key: key.to_vec(),
        value: value.to_vec(),
    });
}

/// `*tag = m->elems[--m->count]` of `av_dict_set`: the entries without
/// entry `found`, with the last one in its place.
fn without_entry(elems: &[AvDictionaryEntry], found: usize) -> Vec<AvDictionaryEntry> {
    let last = elems.len() - 1;
    let mut out = Vec::new();
    let mut i = 0;
    while i < last {
        let from = if i == found { last } else { i };
        out.push(AvDictionaryEntry {
            key: elems[from].key.clone(),
            value: elems[from].value.clone(),
        });
        i += 1;
    }
    out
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

/// `AVRational`.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct AvRational {
    /// `num`, the numerator.
    pub num: i32,
    /// `den`, the denominator.
    pub den: i32,
}

/// `INT_MAX`.
const INT_MAX: i64 = 0x7fff_ffff;
/// `0.5`.
const HALF: u64 = 0x3fe0_0000_0000_0000;

/// `av_q2d(a)`.
#[must_use]
pub fn av_q2d(a: AvRational) -> u64 {
    double_div(double_from_i64(a.num as i64), double_from_i64(a.den as i64))
}

/// `av_inv_q(q)`.
#[must_use]
pub fn av_inv_q(q: AvRational) -> AvRational {
    AvRational {
        num: q.den,
        den: q.num,
    }
}

/// `x * a + b` on `uint64_t`, as `av_reduce` computes a convergent from the
/// two before it.
fn convergent(x: u64, a: i32, b: i32) -> u64 {
    x.wrapping_mul(a as u64).wrapping_add(b as u64)
}

/// The last step of `av_reduce`, where the next convergent after `a0` and
/// `a1` is past `max`: the best fraction between the two, or `a1`.
fn semiconvergent(num: i64, den: i64, max: i64, a0: AvRational, a1: AvRational) -> AvRational {
    let by_num = if a1.num != 0 {
        ((max - a0.num as i64) / a1.num as i64) as u64
    } else {
        (num / den) as u64
    };
    let by_den = if a1.den != 0 {
        ((max - a0.den as i64) / a1.den as i64) as u64
    } else {
        by_num
    };
    let x = if by_den < by_num { by_den } else { by_num };
    let twice = convergent(2_u64.wrapping_mul(x), a1.den, a0.den);
    if (den as u64).wrapping_mul(twice) > (num as u64).wrapping_mul(a1.den as u64) {
        AvRational {
            num: convergent(x, a1.num, a0.num) as i32,
            den: convergent(x, a1.den, a0.den) as i32,
        }
    } else {
        a1
    }
}

/// `av_reduce(&dst_num, &dst_den, num, den, max)`: the result, which is 1 if
/// the fraction is exact, and the fraction written to `dst_num` and
/// `dst_den`.
#[must_use]
pub fn av_reduce(num: i64, den: i64, max: i64) -> (i32, AvRational) {
    let negative = (num < 0) ^ (den < 0);
    let mut num = llabs(num);
    let mut den = llabs(den);
    let gcd = av_gcd(num, den);
    if gcd != 0 {
        num /= gcd;
        den /= gcd;
    }
    let mut a0 = AvRational { num: 0, den: 1 };
    let mut a1 = AvRational { num: 1, den: 0 };
    if num <= max && den <= max {
        a1 = AvRational {
            num: num as i32,
            den: den as i32,
        };
        den = 0;
    }
    let mut stop = false;
    while !stop && den != 0 {
        let x = (num / den) as u64;
        let next_den = num - den * (num / den);
        let a2n = convergent(x, a1.num, a0.num) as i64;
        let a2d = convergent(x, a1.den, a0.den) as i64;
        if a2n > max || a2d > max {
            a1 = semiconvergent(num, den, max, a0, a1);
            stop = true;
        } else {
            a0 = a1;
            a1 = AvRational {
                num: a2n as i32,
                den: a2d as i32,
            };
            num = den;
            den = next_den;
        }
    }
    let ret = if stop { 0 } else { 1 };
    let num = if negative { -a1.num } else { a1.num };
    (ret, AvRational { num, den: a1.den })
}

/// `FFMAX(exponent - 1, 0)` after `frexp(d, &exponent)`, for a finite `d`.
fn exponent_or_zero(d: u64) -> u32 {
    let field = ((d >> 52) & 0x7ff) as u32;
    field.saturating_sub(1023)
}

/// `av_d2q(d, max)`.
#[must_use]
pub fn av_d2q(d: u64, max: i32) -> AvRational {
    if double_is_nan(d) {
        return AvRational { num: 0, den: 0 };
    }
    if double_lt(double_from_i64(INT_MAX + 3), double_abs(d)) {
        let num = if double_lt(d, 0) { -1 } else { 1 };
        return AvRational { num, den: 0 };
    }
    let den = 1_i64 << (61 - exponent_or_zero(d));
    let scaled = double_add(double_mul(d, double_from_i64(den)), HALF);
    let num = double_to_i64(double_floor(scaled));
    let (_, a) = av_reduce(num, den, max as i64);
    let rounded_away = (a.num == 0 || a.den == 0) && !double_eq(d, 0);
    if rounded_away && max > 0 && (max as i64) < INT_MAX {
        let (_, exact) = av_reduce(num, den, INT_MAX);
        return exact;
    }
    a
}

/// `av_rescale_rnd(a, b, c, AV_ROUND_NEAR_INF)` for an `a` that is not
/// negative.
fn rescale_near(a: i64, b: i64, c: i64) -> i64 {
    let r = c / 2;
    if b > INT_MAX || c > INT_MAX {
        return rescale_wide(a as u64, b as u64, c as u64, r as u64);
    }
    if a <= INT_MAX {
        return (a * b + r) / c;
    }
    let ad = a / c;
    let a2 = (a % c * b + r) / c;
    if ad >= INT_MAX && b != 0 && ad > (i64::MAX - a2) / b {
        return i64::MIN;
    }
    ad * b + a2
}

/// The 128-bit division of `av_rescale_rnd`. Where the quotient needs more
/// than 64 bits it is not a quotient, as in libavutil.
fn rescale_wide(a: u64, b: u64, c: u64, r: u64) -> i64 {
    let sum = (a as u128 * b as u128).wrapping_add(r as u128);
    let a0 = sum as u64;
    let mut a1 = (sum >> 64) as u64;
    let mut t1 = 0_u64;
    let mut i = 64;
    while i > 0 {
        i -= 1;
        a1 = a1.wrapping_add(a1).wrapping_add((a0 >> i) & 1);
        t1 = t1.wrapping_add(t1);
        if c <= a1 {
            a1 -= c;
            t1 = t1.wrapping_add(1);
        }
    }
    if t1 > i64::MAX as u64 {
        return i64::MIN;
    }
    t1 as i64
}

/// `av_rescale_rnd(a, b, c, AV_ROUND_NEAR_INF)`, which is `a * b / c` to the
/// nearest integer, away from zero from halfway.
#[must_use]
pub fn av_rescale(a: i64, b: i64, c: i64) -> i64 {
    if c <= 0 || b < 0 {
        return i64::MIN;
    }
    if a < 0 {
        let size = if a == i64::MIN { i64::MAX } else { -a };
        let near = rescale_near(size, b, c);
        return 0_u64.wrapping_sub(near as u64) as i64;
    }
    rescale_near(a, b, c)
}

/// `av_rescale_q(a, bq, cq)`: `a` units of `bq` in units of `cq`.
#[must_use]
pub fn av_rescale_q(a: i64, bq: AvRational, cq: AvRational) -> i64 {
    let b = bq.num as i64 * cq.den as i64;
    let c = cq.num as i64 * bq.den as i64;
    av_rescale(a, b, c)
}

/// `av_ts_make_time_string(buf, ts, tb)`: the text in `buf`, which is never
/// longer than its 32 bytes.
#[must_use]
pub fn av_ts_make_time_string(ts: i64, tb: AvRational) -> Vec<u8> {
    if ts == i64::MIN {
        return b"NOPTS".to_vec();
    }
    let time = double_mul(av_q2d(tb), double_from_i64(ts));
    match vsnprintf(b"%.6g", &[CArg::Double(time)]) {
        Ok(text) => text,
        Err(_) => Vec::new(),
    }
}

/// `AV_CHANNEL_ORDER_UNSPEC`.
pub const AV_CHANNEL_ORDER_UNSPEC: i32 = 0;
/// `AV_CHANNEL_ORDER_NATIVE`.
pub const AV_CHANNEL_ORDER_NATIVE: i32 = 1;
/// `AV_CHANNEL_ORDER_CUSTOM`.
pub const AV_CHANNEL_ORDER_CUSTOM: i32 = 2;

/// `AVChannelCustom`.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct AvChannelCustom {
    /// `id`.
    pub id: i32,
    /// `name`.
    pub name: [u8; 16],
    /// `opaque`, a pointer of the user.
    pub opaque: u64,
}

/// `AVChannelLayout`. The union `u` is two fields here: `order` says which
/// one the C has.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvChannelLayout {
    /// `order`, one of `AV_CHANNEL_ORDER_*`.
    pub order: i32,
    /// `nb_channels`.
    pub nb_channels: i32,
    /// `u.mask`, and 0 for a custom order.
    pub mask: u64,
    /// `u.map` of a custom order, `nb_channels` entries.
    pub map: Vec<AvChannelCustom>,
    /// `opaque`, a pointer of the user.
    pub opaque: u64,
}

/// `(AVChannelLayout){ .order = AV_CHANNEL_ORDER_UNSPEC, .nb_channels = n }`.
#[must_use]
pub fn av_channel_layout_unspec(nb_channels: i32) -> AvChannelLayout {
    AvChannelLayout {
        order: AV_CHANNEL_ORDER_UNSPEC,
        nb_channels,
        mask: 0,
        map: Vec::new(),
        opaque: 0,
    }
}

/// `av_popcount64(x)`.
fn av_popcount64(x: u64) -> i32 {
    let mut count = 0;
    let mut n = 0;
    while n < 64 {
        if x & (1_u64 << n) != 0 {
            count += 1;
        }
        n += 1;
    }
    count
}

/// `av_channel_layout_from_mask(channel_layout, mask)`: 0, or
/// `AVERROR(EINVAL)` and no change if no bit is set.
pub fn av_channel_layout_from_mask(channel_layout: &mut AvChannelLayout, mask: u64) -> i32 {
    if mask == 0 {
        return -22;
    }
    channel_layout.order = AV_CHANNEL_ORDER_NATIVE;
    channel_layout.nb_channels = av_popcount64(mask);
    channel_layout.mask = mask;
    0
}
