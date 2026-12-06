//! Stand-ins for the C library routines `strtod` and `strtof`, the two
//! `printf` conversions `misc/` uses, and the decimal digits of a double
//! that the `printf` engine prints.
//!
//! They have no floating point: a `double` crosses as its bit pattern, and
//! every conversion is exact or correctly rounded in integer arithmetic on
//! arrays of 32-bit limbs. So Aeneas translates them with their bodies.

use crate::clib::{Strtod, cstr_at, digit_value, isspace, scan_integer, tolower};

const SIGN_BIT: u64 = 1 << 63;
const INF_BITS: u64 = 0x7ff0_0000_0000_0000;

const QNAN_BITS: u64 = 0x7ff8_0000_0000_0000;

/// The significant digits of a decimal mantissa that decide its rounding:
/// a halfway point between two doubles, the largest double plus half its
/// step, and the bound below which a value is tiny each have at most 767.
/// Digits beyond these are replaced by one nonzero digit or none.
const MAX_DIGITS: usize = 800;

fn is_xdigit(c: u8) -> bool {
    digit_value(c) < 16
}

fn is_digit(c: u8) -> bool {
    c >= b'0' && c <= b'9'
}

fn starts_with_ci(s: &[u8], at: usize, word: &[u8]) -> bool {
    let mut same = true;
    let mut i = 0;
    while same && i < word.len() {
        same = tolower(cstr_at(s, at + i)) == word[i];
        i += 1;
    }
    same
}

/// `v = v * mul + add` on an unsigned integer of any size, held as 32-bit
/// limbs, least significant first.
fn big_mul_add(v: &mut Vec<u32>, mul: u32, add: u32) {
    let mut carry = add as u64;
    let mut i = 0;
    while i < v.len() {
        let x = v[i] as u64 * mul as u64 + carry;
        v[i] = x as u32;
        carry = x >> 32;
        i += 1;
    }
    if carry != 0 {
        v.push(carry as u32);
    }
}

/// `v = v * base^exp` for `base` 2, 5 or 10.
fn big_mul_pow(v: &mut Vec<u32>, base: u32, exp: u64) {
    // The largest power of the base that fits a limb.
    let (chunk, chunk_exp) = if base == 2 {
        (1 << 31, 31)
    } else if base == 5 {
        (1_220_703_125, 13)
    } else {
        (1_000_000_000, 9)
    };
    let mut exp = exp;
    while exp >= chunk_exp {
        big_mul_add(v, chunk, 0);
        exp -= chunk_exp;
    }
    while exp > 0 {
        big_mul_add(v, base, 0);
        exp -= 1;
    }
}

/// `v = v / div` for a nonzero `div`; returns the remainder.
fn big_div(v: &mut [u32], div: u32) -> u32 {
    let mut rem: u64 = 0;
    let mut i = v.len();
    while i > 0 {
        i -= 1;
        let x = (rem << 32) | v[i] as u64;
        v[i] = (x / div as u64) as u32;
        rem = x % div as u64;
    }
    rem as u32
}

/// Whether `v` is 0.
fn big_is_zero(v: &[u32]) -> bool {
    let mut zero = true;
    let mut i = 0;
    while zero && i < v.len() {
        zero = v[i] == 0;
        i += 1;
    }
    zero
}

/// Bit `i` of `v`.
fn big_bit(v: &[u32], i: u64) -> bool {
    let limb = (i / 32) as usize;
    limb < v.len() && (v[limb] >> (i % 32)) & 1 == 1
}

/// The number of bits of `v`, 0 for 0.
fn big_bits(v: &[u32]) -> u64 {
    let mut n = v.len() as u64 * 32;
    while n > 0 && !big_bit(v, n - 1) {
        n -= 1;
    }
    n
}

/// `v` as `m * 2^e2` with `m` its top 64 bits, and whether a bit below
/// them is set.
fn big_top64(v: &[u32]) -> (u64, i64, bool) {
    let bits = big_bits(v);
    let drop = bits.saturating_sub(64);
    let mut m: u64 = 0;
    let mut i = bits;
    while i > drop {
        i -= 1;
        m = (m << 1) | big_bit(v, i) as u64;
    }
    let mut sticky = false;
    while i > 0 {
        i -= 1;
        sticky = sticky || big_bit(v, i);
    }
    (m, drop as i64, sticky)
}

/// The decimal digits of `v`, most significant first, without leading
/// zeros: "0" for 0.
fn big_to_decimal(mut v: Vec<u32>) -> Vec<u8> {
    let mut rev = Vec::new();
    while !big_is_zero(&v) {
        let mut chunk = big_div(&mut v, 1_000_000_000);
        let mut k = 0;
        while k < 9 {
            rev.push(b'0' + (chunk % 10) as u8);
            chunk /= 10;
            k += 1;
        }
    }
    while rev.len() > 1 && rev[rev.len() - 1] == b'0' {
        rev.resize(rev.len() - 1, 0);
    }
    if rev.is_empty() {
        rev.push(b'0');
    }
    let mut out = Vec::with_capacity(rev.len());
    let mut i = rev.len();
    while i > 0 {
        i -= 1;
        out.push(rev[i]);
    }
    out
}

/// The decimal digits `digits` (at least one, the first not `0`) as an
/// integer, with at most [`MAX_DIGITS`] of them: a longer run keeps its
/// first ones and stands for the rest with one `1` if any of them is not
/// `0`. Returns the integer, its number of digits, and the power of ten
/// the dropped digits add.
fn decimal_mantissa(digits: &[u8]) -> (Vec<u32>, i64, i64) {
    let mut n = digits.len();
    let mut tail = false;
    if n > MAX_DIGITS {
        n = MAX_DIGITS;
        let mut i = n;
        while i < digits.len() {
            tail = tail || digits[i] != b'0';
            i += 1;
        }
    }
    let mut v = Vec::new();
    v.push(0);
    let mut i = 0;
    while i < n {
        big_mul_add(&mut v, 10, (digits[i] - b'0') as u32);
        i += 1;
    }
    let mut dropped = (digits.len() - n) as i64;
    let mut count = n as i64;
    if tail {
        big_mul_add(&mut v, 10, 1);
        dropped -= 1;
        count += 1;
    }
    (v, count, dropped)
}

/// `digits * 10^e10` (at least one digit, the first not `0`) as
/// `m * 2^e2` with `m` of 64 bits, and whether the exact value is above
/// that: what rounding to a `double` or a `float` needs. A value far
/// beyond either's range comes back as one that rounds the same way.
fn decimal_to_binary(digits: &[u8], e10: i64) -> (u64, i64, bool) {
    let (mut v, n, dropped) = decimal_mantissa(digits);
    let e10 = e10.saturating_add(dropped);
    // The value is in [10^(n - 1 + e10), 10^(n + e10)).
    if n + e10 > 311 {
        return (1 << 63, 2000, false);
    }
    if n + e10 < -330 {
        return (1 << 63, -3000, false);
    }
    if e10 >= 0 {
        big_mul_pow(&mut v, 10, e10 as u64);
        return big_top64(&v);
    }
    // v / 10^k, scaled by 2^s so that the quotient has more than 66 bits:
    // 10^k has fewer than 4k bits.
    let k = (-e10) as u64;
    let s = 4 * k + 68;
    big_mul_pow(&mut v, 2, s);
    let mut inexact = false;
    let mut left = k;
    while left > 0 {
        let (div, step) = if left >= 9 {
            (1_000_000_000, 9)
        } else {
            (10, 1)
        };
        inexact = big_div(&mut v, div) != 0 || inexact;
        left -= step;
    }
    let (m, e2, sticky) = big_top64(&v);
    (m, e2 - s as i64, sticky || inexact)
}

/// Rounds `m * 2^e2`, plus a little more if `sticky`, to the nearest
/// `double`, ties to even. Returns the bits without sign and whether glibc
/// sets `ERANGE`: on overflow, and on a result that is both inexact and tiny
/// after rounding.
fn round_binary(m: u64, e2: i64, sticky: bool) -> (u64, bool) {
    if m == 0 {
        return (0, false);
    }
    let lz = m.leading_zeros();
    let m = m << lz;
    let e2 = e2.saturating_sub(lz as i64);
    let top = e2.saturating_add(63);
    if top > 1023 {
        return (INF_BITS, true);
    }
    // 53 bits with an unbounded exponent: the result for a normal number, and
    // the test for tininess after rounding otherwise.
    let mant = round_to_53_bits(m, sticky);
    let carried = mant == 1 << 53;
    if top >= -1022 {
        let top = if carried { top + 1 } else { top };
        if top > 1023 {
            return (INF_BITS, true);
        }
        let frac = if carried { 0 } else { mant & ((1 << 52) - 1) };
        return ((((top + 1023) as u64) << 52) | frac, false);
    }
    let tiny = !(carried && top == -1023);
    round_subnormal(m, e2, sticky, tiny)
}

/// The top 53 bits of `m`, rounded to nearest, ties to even; `sticky`
/// stands for nonzero bits below `m`. Can be `1 << 53` after a carry.
fn round_to_53_bits(m: u64, sticky: bool) -> u64 {
    let rem = m & 0x7ff;
    let mant = m >> 11;
    if rem > 0x400 || (rem == 0x400 && (sticky || mant & 1 == 1)) {
        mant + 1
    } else {
        mant
    }
}

/// [`round_binary`] for a result below the smallest normal number: `m`
/// has its top bit set, and `tiny` says whether the value is tiny after
/// rounding with an unbounded exponent.
fn round_subnormal(m: u64, e2: i64, sticky: bool, tiny: bool) -> (u64, bool) {
    let shift = (-1074_i64).saturating_sub(e2);
    let (mut sub, rem, half) = if shift >= 65 {
        (0, 1, 2)
    } else if shift == 64 {
        (0, m, 1 << 63)
    } else {
        (m >> shift, m & ((1 << shift) - 1), 1 << (shift - 1))
    };
    let inexact = rem != 0 || sticky;
    if rem > half || (rem == half && (sticky || sub & 1 == 1)) {
        sub += 1;
    }
    (sub, tiny && inexact)
}

/// A hexadecimal mantissa: up to 64 significant bits, the power of two that
/// scales them, whether nonzero bits were dropped, the index after the last
/// digit, and how many digits there were.
fn scan_hex_mantissa(s: &[u8], start: usize) -> (u64, i64, bool, usize, usize) {
    let mut i = start;
    let mut m: u64 = 0;
    let mut e2: i64 = 0;
    let mut sticky = false;
    let mut digits = 0;
    let mut in_fraction = false;
    loop {
        let c = cstr_at(s, i);
        if c == b'.' && !in_fraction {
            in_fraction = true;
            i += 1;
            continue;
        }
        if !is_xdigit(c) {
            break;
        }
        digits += 1;
        push_hex_digit(
            &mut m,
            &mut e2,
            &mut sticky,
            digit_value(c) as u64,
            in_fraction,
        );
        i += 1;
    }
    // A lone '.' after the digits belongs to the number, as in "0x1.".
    (m, e2, sticky, i, digits)
}

/// Appends the hex digit `d` to the mantissa `m` scaled by `2^e2`, or, once
/// `m` holds 64 bits, folds it into `sticky` and the exponent.
fn push_hex_digit(m: &mut u64, e2: &mut i64, sticky: &mut bool, d: u64, in_fraction: bool) {
    if *m >> 60 == 0 {
        *m = (*m << 4) | d;
        if in_fraction {
            *e2 -= 4;
        }
        return;
    }
    if d != 0 {
        *sticky = true;
    }
    if !in_fraction {
        *e2 = e2.saturating_add(4);
    }
}

/// An exponent: `marker`, an optional sign and at least one decimal digit.
/// Returns the saturated value and the index after it, or 0 and `at` if the
/// text at `at` is not an exponent.
fn scan_exponent(s: &[u8], at: usize, marker: u8) -> (i64, usize) {
    if tolower(cstr_at(s, at)) != marker {
        return (0, at);
    }
    let mut i = at + 1;
    let mut negative = false;
    if cstr_at(s, i) == b'-' {
        negative = true;
        i += 1;
    } else if cstr_at(s, i) == b'+' {
        i += 1;
    }
    if !is_digit(cstr_at(s, i)) {
        return (0, at);
    }
    // Far outside any exponent a double can have, but safe to add to.
    let limit: i64 = 1 << 40;
    let mut value: i64 = 0;
    while is_digit(cstr_at(s, i)) {
        if value <= limit {
            value = value * 10 + (cstr_at(s, i) - b'0') as i64;
        }
        i += 1;
    }
    let value = value.min(1 << 40);
    (if negative { -value } else { value }, i)
}

/// The decimal digits of a mantissa with leading zeros dropped, the power of
/// ten that scales them, and the index after the last digit.
fn scan_decimal_mantissa(s: &[u8], start: usize) -> (Vec<u8>, i64, usize) {
    let mut i = start;
    while cstr_at(s, i) == b'0' {
        i += 1;
    }
    let mut digits = Vec::new();
    while is_digit(cstr_at(s, i)) {
        digits.push(cstr_at(s, i));
        i += 1;
    }
    let mut e10: i64 = 0;
    if cstr_at(s, i) == b'.' {
        i += 1;
        while is_digit(cstr_at(s, i)) {
            let c = cstr_at(s, i);
            if c != b'0' || !digits.is_empty() {
                digits.push(c);
            }
            e10 -= 1;
            i += 1;
        }
    }
    (digits, e10, i)
}

/// Correctly rounded value of `digits * 10^e10` and glibc's `ERANGE` verdict.
fn round_decimal(digits: &[u8], e10: i64) -> (u64, bool) {
    if digits.is_empty() {
        return (0, false);
    }
    let (m, e2, sticky) = decimal_to_binary(digits, e10);
    round_binary(m, e2, sticky)
}

/// The payload of `nan(...)`, as glibc reads it with `strtoull` in base 0,
/// and whether that call overflowed. glibc does not clear `errno` after
/// it, so an overflowing payload makes the whole `strtod` report `ERANGE`.
fn nan_payload(s: &[u8], start: usize, end: usize) -> (Option<u64>, bool) {
    let seq = &s[start..end];
    let (negative, acc, consumed, overflow) = scan_integer(seq, 0, false);
    if consumed != seq.len() {
        return (None, overflow);
    }
    let value = if overflow {
        u64::MAX
    } else if negative {
        0_u64.wrapping_sub(acc)
    } else {
        acc
    };
    (Some(value), overflow)
}

/// `strtod` as glibc behaves on the C string `s` in the "C" locale with the
/// default rounding mode.
#[must_use]
pub fn strtod(s: &[u8]) -> Strtod {
    let mut i = 0;
    while isspace(cstr_at(s, i)) {
        i += 1;
    }
    let mut sign = 0;
    if cstr_at(s, i) == b'-' {
        sign = SIGN_BIT;
        i += 1;
    } else if cstr_at(s, i) == b'+' {
        i += 1;
    }
    let c = cstr_at(s, i);
    let starts_number = is_digit(c) || (c == b'.' && is_digit(cstr_at(s, i + 1)));
    if !starts_number {
        return strtod_word(s, i, sign);
    }
    if c == b'0' && tolower(cstr_at(s, i + 1)) == b'x' {
        return strtod_hex(s, i, sign);
    }
    let (digits, e10, end) = scan_decimal_mantissa(s, i);
    let (exp, end) = scan_exponent(s, end, b'e');
    let (bits, erange) = round_decimal(&digits, e10.saturating_add(exp));
    Strtod {
        bits: sign | bits,
        consumed: end,
        erange,
    }
}

/// [`strtod`] at `s[i]`, after the sign, where no digit starts a number:
/// `inf`, `infinity`, `nan`, `nan(...)`, or no conversion.
fn strtod_word(s: &[u8], i: usize, sign: u64) -> Strtod {
    if starts_with_ci(s, i, b"inf") {
        let end = if starts_with_ci(s, i + 3, b"inity") {
            i + 8
        } else {
            i + 3
        };
        return Strtod {
            bits: sign | INF_BITS,
            consumed: end,
            erange: false,
        };
    }
    if starts_with_ci(s, i, b"nan") {
        return strtod_nan(s, i + 3, sign);
    }
    Strtod {
        bits: 0,
        consumed: 0,
        erange: false,
    }
}

/// [`strtod`] of a NaN whose `nan` ends at `s[end]`, with an optional
/// `(n-char-sequence)` after it.
fn strtod_nan(s: &[u8], mut end: usize, sign: u64) -> Strtod {
    let mut bits = QNAN_BITS;
    let mut erange = false;
    if cstr_at(s, end) == b'(' {
        let mut j = end + 1;
        while digit_value(cstr_at(s, j)) < 36 || cstr_at(s, j) == b'_' {
            j += 1;
        }
        if cstr_at(s, j) == b')' {
            let (payload, overflow) = nan_payload(s, end + 1, j);
            if let Some(payload) = payload {
                bits |= payload & ((1 << 51) - 1);
            }
            erange = overflow;
            end = j + 1;
        }
    }
    Strtod {
        bits: sign | bits,
        consumed: end,
        erange,
    }
}

/// [`strtod`] of a hexadecimal number whose `0x` starts at `s[i]`.
fn strtod_hex(s: &[u8], i: usize, sign: u64) -> Strtod {
    let (m, e2, sticky, end, digits) = scan_hex_mantissa(s, i + 2);
    if digits == 0 {
        // "0x" with no hexadecimal digit is the number 0, ending before
        // the 'x'.
        return Strtod {
            bits: sign,
            consumed: i + 1,
            erange: false,
        };
    }
    let (exp, end) = scan_exponent(s, end, b'p');
    let (bits, erange) = round_binary(m, e2.saturating_add(exp), sticky);
    Strtod {
        bits: sign | bits,
        consumed: end,
        erange,
    }
}

/// Rounds `m * 2^e2`, plus a little more if `sticky`, to the nearest
/// `float`, ties to even, and returns its bits without sign.
fn round_binary_f32(m: u64, e2: i64, sticky: bool) -> u32 {
    if m == 0 {
        return 0;
    }
    let lz = m.leading_zeros();
    let m = m << lz;
    let top = e2.saturating_sub(lz as i64).saturating_add(63);
    if top > 127 {
        return 0x7f80_0000;
    }
    // Bits of `m` the result keeps: 24 for a normal number, fewer below
    // 2^-126, none at all below 2^-150.
    let keep: i64 = if top >= -126 { 24 } else { 24 - (-126 - top) };
    if keep < 0 {
        return 0;
    }
    let shift = 64 - keep;
    let (mant, rem, half) = if shift == 64 {
        (0, m, 1 << 63)
    } else {
        (m >> shift, m & ((1 << shift) - 1), 1 << (shift - 1))
    };
    let mut mant = mant;
    if rem > half || (rem == half && (sticky || mant & 1 == 1)) {
        mant += 1;
    }
    if top < -126 {
        // Subnormal; a carry into bit 23 gives the smallest normal number,
        // whose bits are the same.
        return mant as u32;
    }
    let mut top = top;
    if mant == 1 << 24 {
        mant >>= 1;
        top += 1;
        if top > 127 {
            return 0x7f80_0000;
        }
    }
    (((top + 127) as u32) << 23) | (mant as u32 & 0x007f_ffff)
}

/// `strtof` as glibc behaves on the C string `s` in the "C" locale with the
/// default rounding mode.
///
/// Returns the bits of the `float` and how many bytes the number took.
/// `errno` is not modelled: `scanf`, the one user, ignores it.
#[must_use]
pub fn strtof(s: &[u8]) -> (u32, usize) {
    let d = strtod(s);
    let sign = ((d.bits >> 32) as u32) & 0x8000_0000;
    let magnitude = d.bits & !SIGN_BIT;
    if d.consumed == 0 {
        return (0, 0);
    }
    if magnitude >= INF_BITS {
        // inf, or nan with its payload in the float's mantissa.
        let nan = if magnitude > INF_BITS {
            0x7fc0_0000 | ((magnitude & ((1 << 51) - 1)) as u32 & 0x003f_ffff)
        } else {
            0x7f80_0000
        };
        return (sign | nan, d.consumed);
    }
    let mut i = 0;
    while isspace(cstr_at(s, i)) {
        i += 1;
    }
    if cstr_at(s, i) == b'-' || cstr_at(s, i) == b'+' {
        i += 1;
    }
    if cstr_at(s, i) == b'0' && tolower(cstr_at(s, i + 1)) == b'x' {
        let (m, e2, sticky, end, digits) = scan_hex_mantissa(s, i + 2);
        if digits == 0 {
            return (sign, d.consumed);
        }
        let (exp, _) = scan_exponent(s, end, b'p');
        return (
            sign | round_binary_f32(m, e2.saturating_add(exp), sticky),
            d.consumed,
        );
    }
    let (digits, e10, end) = scan_decimal_mantissa(s, i);
    let (exp, _) = scan_exponent(s, end, b'e');
    if digits.is_empty() {
        return (sign, d.consumed);
    }
    let (m, e2, sticky) = decimal_to_binary(&digits, e10.saturating_add(exp));
    (sign | round_binary_f32(m, e2, sticky), d.consumed)
}

/// The exact decimal value of the finite double `|x|` with the bits
/// `magnitude`.
///
/// Returns its digits without leading zeros ("0" for zero) and the decimal
/// exponent of the first, so that `|x| = 0.d1d2.. * 10^(exp + 1)`.
#[must_use]
pub fn decimal_expansion(magnitude: u64) -> (Vec<u8>, i64) {
    let biased = (magnitude >> 52) as i64;
    let frac = magnitude & ((1 << 52) - 1);
    let (m, e2) = if biased == 0 {
        (frac, -1074)
    } else {
        (frac | (1 << 52), biased - 1075)
    };
    let mut v = Vec::new();
    v.push(m as u32);
    v.push((m >> 32) as u32);
    let mut places = 0;
    if e2 >= 0 {
        big_mul_pow(&mut v, 2, e2 as u64);
    } else {
        // m / 2^k = m * 5^k / 10^k.
        big_mul_pow(&mut v, 5, (-e2) as u64);
        places = -e2;
    }
    let digits = big_to_decimal(v);
    if digits[0] == b'0' {
        return (digits, 0);
    }
    let exp = digits.len() as i64 - 1 - places;
    (digits, exp)
}

/// The first `keep` of the decimal digits `digits`, rounded to nearest,
/// ties to even, at the digit after them: the digits of the rounded
/// integer, with zeros after `digits` where `keep` is beyond them. A carry
/// out of the first digit adds a `1` in front. `keep` may be 0 or less, for
/// a value below the last kept place.
fn round_digits(digits: &[u8], keep: i64) -> Vec<u8> {
    let len = digits.len() as i64;
    let mut out = Vec::new();
    if keep >= len {
        out.extend_from_slice(digits);
        out.resize(keep as usize, b'0');
        return out;
    }
    if keep < 0 {
        return out;
    }
    let k = keep as usize;
    out.extend_from_slice(&digits[..k]);
    let next = digits[k];
    let mut rest = false;
    let mut i = k + 1;
    while i < digits.len() {
        rest = rest || digits[i] != b'0';
        i += 1;
    }
    let odd = k > 0 && (digits[k - 1] - b'0') % 2 == 1;
    if next > b'5' || (next == b'5' && (rest || odd)) {
        increment_digits(&mut out);
    }
    out
}

/// Adds one to the decimal digits `out`, growing it by a `1` in front
/// when every digit is a `9` (or there is none).
fn increment_digits(out: &mut Vec<u8>) {
    let mut i = out.len();
    let mut carry = true;
    while carry && i > 0 {
        i -= 1;
        if out[i] == b'9' {
            out[i] = b'0';
        } else {
            out[i] += 1;
            carry = false;
        }
    }
    if carry {
        let mut grown = Vec::with_capacity(out.len() + 1);
        grown.push(b'1');
        grown.extend_from_slice(out);
        *out = grown;
    }
}

/// What `printf("%.*f", places, x)` writes for the finite `|x|` with the
/// bits `magnitude`: the integer part, then a point and `places` digits if
/// `places` is above 0.
#[must_use]
pub fn fixed_text(magnitude: u64, places: i64) -> Vec<u8> {
    let (digits, exp) = decimal_expansion(magnitude);
    let mut r = round_digits(&digits, exp + places + 1);
    if digits[0] == b'0' {
        r = Vec::new();
    }
    // r holds |x| * 10^places, rounded; it needs a digit before the point.
    let width = places as usize + 1;
    let mut text = Vec::with_capacity(width + 1);
    let mut pad = r.len();
    while pad < width {
        text.push(b'0');
        pad += 1;
    }
    text.extend_from_slice(&r);
    if places > 0 {
        let point = text.len() - places as usize;
        let mut out = Vec::with_capacity(text.len() + 1);
        out.extend_from_slice(&text[..point]);
        out.push(b'.');
        out.extend_from_slice(&text[point..]);
        text = out;
    }
    text
}

/// The first `count` significant decimal digits of the finite `|x|` with
/// the bits `magnitude`, rounded to nearest, ties to even.
///
/// Returns them and the decimal exponent of the first: `|x| ~ d.ddd *
/// 10^exp`. Zero is `count` zeros with exponent 0.
#[must_use]
pub fn sig_digits(magnitude: u64, count: i64) -> (Vec<u8>, i64) {
    let (digits, exp) = decimal_expansion(magnitude);
    if digits[0] == b'0' {
        let mut zeros = Vec::new();
        zeros.resize(count as usize, b'0');
        return (zeros, 0);
    }
    let mut r = round_digits(&digits, count);
    let mut exp = exp;
    if r.len() as i64 > count {
        // A carry made 10..0: one digit more, and the exponent goes up.
        r.resize(count as usize, b'0');
        exp += 1;
    }
    (r, exp)
}

/// What `printf("%f")` writes for the `double` with these bits.
#[must_use]
pub fn format_f(bits: u64) -> Vec<u8> {
    let negative = bits & SIGN_BIT != 0;
    let magnitude = bits & !SIGN_BIT;
    let mut out = Vec::new();
    if negative {
        out.push(b'-');
    }
    if magnitude == INF_BITS {
        out.extend_from_slice(b"inf");
    } else if magnitude > INF_BITS {
        out.extend_from_slice(b"nan");
    } else {
        out.extend_from_slice(&fixed_text(magnitude, 6));
    }
    out
}

/// `|v|` as an unsigned number; `i64::MIN` has one.
#[must_use]
pub fn abs_u64(v: i64) -> u64 {
    if v < 0 {
        0_u64.wrapping_sub(v as u64)
    } else {
        v as u64
    }
}

/// What `printf("%" PRId64)` writes.
#[must_use]
pub fn format_d(v: i64) -> Vec<u8> {
    let mut rest = abs_u64(v);
    let mut rev = Vec::new();
    let mut done = false;
    while !done {
        rev.push(b'0' + (rest % 10) as u8);
        rest /= 10;
        done = rest == 0;
    }
    let mut out = Vec::with_capacity(rev.len() + 1);
    if v < 0 {
        out.push(b'-');
    }
    let mut n = rev.len();
    while n > 0 {
        n -= 1;
        out.push(rev[n]);
    }
    out
}
