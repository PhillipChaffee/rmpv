//! `rmpv_common::cdouble` against the C's own operations on a `double`,
//! compiled with mpv's flags (`shim/cdouble_shim.c`).

use rmpv_common::cdouble as port;
use rmpv_common_difftest::{N, run};
use rmpv_misc_difftest::c;
use rmpv_misc_difftest::input::Rng;

/// The bits of a `double` biased towards what rounding branches on: zeros,
/// infinities and NaNs of both signs, subnormals, the extremes, short
/// integers, powers of two and their neighbours, and long runs of equal
/// bits.
pub(crate) fn double_bits(rng: &mut Rng) -> u64 {
    let sign = (rng.next_u64() & 1) << 63;
    sign | match rng.below(10) {
        0 => rng.pick(&[
            0,
            1,
            0x000f_ffff_ffff_ffff,
            0x0010_0000_0000_0000,
            0x0010_0000_0000_0001,
            0x3ff0_0000_0000_0000,
            0x3fe0_0000_0000_0000,
            0x7fef_ffff_ffff_ffff,
            0x7ff0_0000_0000_0000,
            0x7ff0_0000_0000_0001,
            0x7ff8_0000_0000_0000,
            0x43e0_0000_0000_0000,
            0x43df_ffff_ffff_ffff,
        ]),
        1 => (rng.below(4000) as f64).to_bits(),
        2 => (rng.below(4000) as f64 / 2.0_f64.powi(rng.below(12) as i32)).to_bits(),
        3 => rng.next_u64() & 0x000f_ffff_ffff_ffff,
        4 | 5 => {
            let exponent = 1023 - 70 + rng.below(140) as u64;
            exponent << 52 | mantissa(rng)
        }
        6 => (rng.next_u64() >> rng.below(64)) as f64 as u64 & !(1 << 63),
        7 => ((rng.next_u64() >> rng.below(64)) as f64).to_bits(),
        _ => rng.next_u64() & !(1 << 63),
    }
}

/// The low 52 bits: a run of equal bits at either end, and random ones.
const fn mantissa(rng: &mut Rng) -> u64 {
    const ALL: u64 = (1 << 52) - 1;
    let random = rng.next_u64() & ALL;
    let keep = rng.below(53);
    match rng.below(4) {
        0 => random >> keep,
        1 => random << keep & ALL,
        2 => ALL - (random >> keep),
        _ => random,
    }
}

/// A second argument near the first: the same with another sign, a
/// neighbour, or one that is a fixed number of binary places below, where
/// the sum is halfway between two values.
fn second(rng: &mut Rng, a: u64) -> u64 {
    match rng.below(6) {
        0 => a ^ 1 << 63,
        1 => (a ^ (rng.next_u64() & 1) << 63)
            .wrapping_add(rng.below(5) as u64)
            .wrapping_sub(2),
        2 | 3 => {
            let down = (50 + rng.below(28) as u64) << 52;
            let exponent = a & 0x7ff0_0000_0000_0000;
            let sign = (rng.next_u64() & 1) << 63;
            sign | exponent.saturating_sub(down) | if rng.chance(2) { 0 } else { mantissa(rng) }
        }
        _ => double_bits(rng),
    }
}

/// Runs an operation of two arguments on both sides. Which of two NaNs the
/// result takes is the compiler's choice, so then any NaN will do.
fn binary(name: &str, seed: u64, port: fn(u64, u64) -> u64, c_op: impl Fn(f64, f64) -> f64) {
    run(name, seed, 10 * N, |rng| {
        let a = double_bits(rng);
        let b = second(rng, a);
        let (x, y) = (f64::from_bits(a), f64::from_bits(b));
        let want = c_op(x, y).to_bits();
        let got = port(a, b);
        if x.is_nan() && y.is_nan() {
            assert!(f64::from_bits(got).is_nan(), "{a:#x} {b:#x}");
        } else {
            assert_eq!(want, got, "{a:#x} {b:#x}: {want:#x} {got:#x}");
        }
    });
}

#[test]
fn double_arithmetic() {
    binary("double_add", 1, port::double_add, |a, b| {
        c!(dt_double_add(a, b))
    });
    binary("double_sub", 2, port::double_sub, |a, b| {
        c!(dt_double_sub(a, b))
    });
    binary("double_mul", 3, port::double_mul, |a, b| {
        c!(dt_double_mul(a, b))
    });
    binary("double_div", 4, port::double_div, |a, b| {
        c!(dt_double_div(a, b))
    });
}

#[test]
fn double_signs_and_order() {
    run("double_neg, double_abs, double_lt", 5, N, |rng| {
        let a = double_bits(rng);
        let b = second(rng, a);
        let (x, y) = (f64::from_bits(a), f64::from_bits(b));
        assert_eq!(
            c!(dt_double_neg(x)).to_bits(),
            port::double_neg(a),
            "{a:#x}"
        );
        assert_eq!(
            c!(dt_double_abs(x)).to_bits(),
            port::double_abs(a),
            "{a:#x}"
        );
        assert_eq!(
            c!(dt_double_lt(x, y)),
            port::double_lt(a, b),
            "{a:#x} {b:#x}"
        );
        assert_eq!(x.is_nan(), port::double_is_nan(a), "{a:#x}");
    });
}

#[test]
fn double_and_integer() {
    run(
        "double_to_i64, double_lrint, double_floor, double_from_i64",
        6,
        10 * N,
        |rng| {
            let a = double_bits(rng);
            let x = f64::from_bits(a);
            assert_eq!(c!(dt_double_to_i64(x)), port::double_to_i64(a), "{a:#x}");
            assert_eq!(c!(dt_double_lrint(x)), port::double_lrint(a), "{a:#x}");
            if !x.is_nan() {
                // By value: with mpv's -fno-signed-zeros, GCC's own code for
                // floor makes 0.0 of -0.0.
                let want = c!(dt_double_floor(x));
                let got = f64::from_bits(port::double_floor(a));
                let zeros = want == 0.0 && got == 0.0;
                assert!(zeros || want.to_bits() == got.to_bits(), "{a:#x}");
            }
            let v = match rng.below(4) {
                0 => rng.pick(&[
                    i64::MIN,
                    i64::MIN + 1,
                    -1,
                    0,
                    1,
                    i64::MAX,
                    1 << 53,
                    (1 << 53) + 1,
                ]),
                1 => a as i64,
                _ => rng.next_u64() as i64 >> rng.below(64),
            };
            assert_eq!(
                c!(dt_double_from_i64(v)).to_bits(),
                port::double_from_i64(v),
                "{v}"
            );
        },
    );
}

/// The bits of a `float` biased as those of [`double_bits`].
fn float_bits(rng: &mut Rng) -> u32 {
    match rng.below(4) {
        0 => (double_bits(rng) >> 32) as u32,
        1 => (f64::from_bits(double_bits(rng)) as f32).to_bits(),
        2 => rng.next_u64() as u32 & 0x807f_ffff,
        _ => rng.next_u64() as u32,
    }
}

#[test]
fn float_and_double() {
    run("float_to_double, double_to_float", 7, 10 * N, |rng| {
        let a = float_bits(rng);
        assert_eq!(
            c!(dt_float_to_double(f32::from_bits(a))).to_bits(),
            port::float_to_double(a),
            "{a:#x}"
        );
        let b = match rng.below(3) {
            0 => double_bits(rng),
            // Near a `float`, or halfway between two.
            1 => port::float_to_double(a) ^ 1 << 28,
            _ => port::float_to_double(a).wrapping_add(rng.below(3) as u64),
        };
        assert_eq!(
            c!(dt_double_to_float(f64::from_bits(b))).to_bits(),
            port::double_to_float(b),
            "{b:#x}"
        );
    });
}
