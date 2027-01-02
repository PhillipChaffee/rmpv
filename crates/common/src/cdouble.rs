//! The operations of C on a `double`, in integer arithmetic, and the
//! conversions from and to a `float`.
//!
//! Aeneas has no float type, so the port carries a `double` as its bit
//! pattern, as `rmpv_misc::cfloat` does, and calls one function of this
//! module for each operation the C does. Each rounds as x86-64 does in the
//! default mode: to the nearest `double`, to the even one from halfway.
//!
//! A NaN result has the bits SSE2 gives it: the first argument that is a
//! NaN, made quiet, or the default NaN, whose sign bit is set. Only `printf`
//! shows that sign.

use rmpv_misc::cfloat::abs_u64;

const SIGN_BIT: u64 = 1 << 63;
const INF_BITS: u64 = 0x7ff0_0000_0000_0000;
const QUIET_BIT: u64 = 1 << 51;
const DEFAULT_NAN: u64 = 0xfff8_0000_0000_0000;
const IMPLICIT_BIT: u64 = 1 << 52;
/// The `double` 1.
pub const ONE: u64 = 0x3ff0_0000_0000_0000;
/// The `double` 1048576.
pub const MIB: u64 = 0x4130_0000_0000_0000;

/// Whether the `double` is a NaN.
#[must_use]
pub fn double_is_nan(a: u64) -> bool {
    a & !SIGN_BIT > INF_BITS
}

/// Whether the `double` is an infinity.
fn is_inf(a: u64) -> bool {
    a & !SIGN_BIT == INF_BITS
}

/// Whether the `double` is a zero.
fn is_zero(a: u64) -> bool {
    a & !SIGN_BIT == 0
}

/// A finite `double` is `mantissa(a) * 2^exponent(a)`, with its sign.
fn mantissa(a: u64) -> u64 {
    let fraction = a & (IMPLICIT_BIT - 1);
    if a & INF_BITS == 0 {
        fraction
    } else {
        fraction | IMPLICIT_BIT
    }
}

/// See [`mantissa`].
fn exponent(a: u64) -> i32 {
    let field = ((a & INF_BITS) >> 52) as i32;
    if field == 0 { -1074 } else { field - 1075 }
}

/// `m >> s`, rounded to the nearest integer, to the even one from halfway.
/// `s` is in `1..128`.
fn shift_round(m: u128, s: u32) -> u128 {
    let down = m >> s;
    let rest = m - (down << s);
    let half = 1_u128 << (s - 1);
    if rest > half || (rest == half && down & 1 == 1) {
        down + 1
    } else {
        down
    }
}

/// The `double` nearest to `m * 2^e`, with the sign bit `sign`.
///
/// `m` may stand for a value a little above it, by less than its last bit,
/// if that bit is set and `m` has 55 bits or more: the bit is then below
/// the place where the rounding decides.
fn pack(sign: u64, m: u128, e: i32) -> u64 {
    if m == 0 {
        return sign;
    }
    let len = 128 - m.leading_zeros() as i32;
    // The exponent of the last bit of the result: 53 bits, or fewer for a
    // subnormal result.
    let mut q = e + len - 53;
    if q < -1074 {
        q = -1074;
    }
    if q > 971 {
        return sign | INF_BITS;
    }
    if q - e > 127 {
        // `m * 2^(e - q)` is below one half.
        return sign;
    }
    let r = if q <= e {
        m << (e - q) as u32
    } else {
        shift_round(m, (q - e) as u32)
    };
    // The implicit bit of `r` adds 1 to the exponent field, and so does a
    // carry of the rounding, which ends at infinity.
    sign | ((((q + 1074) as u64) << 52) + r as u64)
}

/// `-a`.
#[must_use]
pub fn double_neg(a: u64) -> u64 {
    a ^ SIGN_BIT
}

/// `fabs(a)`.
#[must_use]
pub fn double_abs(a: u64) -> u64 {
    a & !SIGN_BIT
}

/// `a < b`, false with a NaN.
#[must_use]
pub fn double_lt(a: u64, b: u64) -> bool {
    if double_is_nan(a) || double_is_nan(b) {
        return false;
    }
    if is_zero(a) && is_zero(b) {
        return false;
    }
    let a_negative = a & SIGN_BIT != 0;
    let b_negative = b & SIGN_BIT != 0;
    if a_negative != b_negative {
        return a_negative;
    }
    if a_negative { b < a } else { a < b }
}

/// `a + b`.
#[must_use]
pub fn double_add(a: u64, b: u64) -> u64 {
    if double_is_nan(a) {
        return a | QUIET_BIT;
    }
    if double_is_nan(b) {
        return b | QUIET_BIT;
    }
    if is_inf(a) {
        if is_inf(b) && a != b {
            return DEFAULT_NAN;
        }
        return a;
    }
    if is_inf(b) {
        return b;
    }
    if exponent(a) >= exponent(b) {
        add_ordered(a, b)
    } else {
        add_ordered(b, a)
    }
}

/// The sum of two finite values, `a` the one with the larger exponent.
fn add_ordered(a: u64, b: u64) -> u64 {
    let sign_a = a & SIGN_BIT;
    let sign_b = b & SIGN_BIT;
    let d = exponent(a) - exponent(b);
    if d > 54 {
        // `b` is below a quarter of the last place of `a`.
        return a;
    }
    let ma = (mantissa(a) as u128) << d as u32;
    let mb = mantissa(b) as u128;
    let e = exponent(b);
    if sign_a == sign_b {
        return pack(sign_a, ma + mb, e);
    }
    if ma == mb {
        return 0;
    }
    if ma > mb {
        pack(sign_a, ma - mb, e)
    } else {
        pack(sign_b, mb - ma, e)
    }
}

/// `a - b`.
#[must_use]
pub fn double_sub(a: u64, b: u64) -> u64 {
    if double_is_nan(b) {
        return double_add(a, b);
    }
    double_add(a, double_neg(b))
}

/// `a * b`.
#[must_use]
pub fn double_mul(a: u64, b: u64) -> u64 {
    if double_is_nan(a) {
        return a | QUIET_BIT;
    }
    if double_is_nan(b) {
        return b | QUIET_BIT;
    }
    let sign = (a ^ b) & SIGN_BIT;
    if is_inf(a) || is_inf(b) {
        if is_zero(a) || is_zero(b) {
            return DEFAULT_NAN;
        }
        return sign | INF_BITS;
    }
    let m = mantissa(a) as u128 * mantissa(b) as u128;
    pack(sign, m, exponent(a) + exponent(b))
}

/// `a / b`.
#[must_use]
pub fn double_div(a: u64, b: u64) -> u64 {
    if double_is_nan(a) {
        return a | QUIET_BIT;
    }
    if double_is_nan(b) {
        return b | QUIET_BIT;
    }
    let sign = (a ^ b) & SIGN_BIT;
    if (is_inf(a) && is_inf(b)) || (is_zero(a) && is_zero(b)) {
        return DEFAULT_NAN;
    }
    if is_inf(a) || is_zero(b) {
        return sign | INF_BITS;
    }
    if is_zero(a) || is_inf(b) {
        return sign;
    }
    // With the top bit of both mantissas set, the quotient has at least 63
    // bits, so its last bit can stand for the remainder.
    let shift_a = mantissa(a).leading_zeros();
    let shift_b = mantissa(b).leading_zeros();
    let ma = ((mantissa(a) << shift_a) as u128) << 63;
    let mb = (mantissa(b) << shift_b) as u128;
    let mut quotient = ma / mb;
    if ma % mb != 0 {
        quotient |= 1;
    }
    let e = (exponent(a) - shift_a as i32) - 63 - (exponent(b) - shift_b as i32);
    pack(sign, quotient, e)
}

/// `(double)v`.
#[must_use]
pub fn double_from_i64(v: i64) -> u64 {
    let sign = if v < 0 { SIGN_BIT } else { 0 };
    pack(sign, abs_u64(v) as u128, 0)
}

/// `v` or `-v`, for a `v` below 2^63.
fn with_sign(a: u64, v: u64) -> i64 {
    if a & SIGN_BIT != 0 {
        -(v as i64)
    } else {
        v as i64
    }
}

/// `(long long)a`. Where the value does not fit, C leaves the result
/// undefined, and x86-64 gives `LLONG_MIN`, as the port does.
#[must_use]
pub fn double_to_i64(a: u64) -> i64 {
    let e = exponent(a);
    if e > 10 {
        return i64::MIN;
    }
    if e >= 0 {
        return with_sign(a, mantissa(a) << e as u32);
    }
    if e < -63 {
        return 0;
    }
    with_sign(a, mantissa(a) >> (-e) as u32)
}

/// `lrint(a)` and `llrint(a)` in the default rounding mode. Where the value
/// does not fit: as [`double_to_i64`].
#[must_use]
pub fn double_lrint(a: u64) -> i64 {
    let e = exponent(a);
    if e >= 0 {
        return double_to_i64(a);
    }
    if e < -63 {
        return 0;
    }
    with_sign(a, shift_round(mantissa(a) as u128, (-e) as u32) as u64)
}

/// `floor(a)`.
#[must_use]
pub fn double_floor(a: u64) -> u64 {
    let e = exponent(a);
    if e >= 0 || is_zero(a) {
        return a;
    }
    let sign = a & SIGN_BIT;
    let m = mantissa(a);
    // Below 2^-10 in size, so the floor is 0 or -1.
    let down = if e < -63 { 0 } else { m >> (-e) as u32 };
    let fraction = e < -63 || down << (-e) as u32 != m;
    let up = if sign != 0 && fraction { 1 } else { 0 };
    pack(sign, (down + up) as u128, 0)
}

/// `(double)a` of a `float`, which is its bits.
#[must_use]
pub fn float_to_double(a: u32) -> u64 {
    let sign = ((a >> 31) as u64) << 63;
    let field = (a >> 23) & 0xff;
    let fraction = (a & 0x7f_ffff) as u64;
    if field == 0xff {
        let quiet = if fraction != 0 { QUIET_BIT } else { 0 };
        return sign | INF_BITS | quiet | (fraction << 29);
    }
    if field == 0 {
        return pack(sign, fraction as u128, -149);
    }
    pack(sign, (fraction | 0x80_0000) as u128, field as i32 - 150)
}

/// `(float)a`, as the bits of the `float`.
#[must_use]
pub fn double_to_float(a: u64) -> u32 {
    let sign = ((a >> 63) as u32) << 31;
    if double_is_nan(a) {
        return sign | 0x7fc0_0000 | ((a >> 29) as u32 & 0x3f_ffff);
    }
    if is_inf(a) {
        return sign | 0x7f80_0000;
    }
    // The exponent of the last bit of the result: 24 bits, or fewer for a
    // subnormal result. A subnormal `double` is far below the smallest one.
    let mut q = exponent(a) + 29;
    if q < -149 {
        q = -149;
    }
    let s = q - exponent(a);
    if q > 104 {
        return sign | 0x7f80_0000;
    }
    if s > 127 {
        return sign;
    }
    let r = shift_round(mantissa(a) as u128, s as u32) as u32;
    // As in `pack`, the implicit bit of `r` and a carry add 1 to the field.
    sign | ((((q + 149) as u32) << 23) + r)
}
