//! The two operations on a C `double` that `stream_lavf.c` does on
//! `--network-timeout`.
//!
//! A `double` is its bit pattern, as in
//! `rmpv_misc::cfloat`. Aeneas takes no floating point, so Charon is told
//! to keep the module opaque.

/// `x > 0`.
#[must_use]
pub fn double_gt_zero(bits: u64) -> bool {
    f64::from_bits(bits) > 0.0
}

/// `(long long)(x * 1e6)`. Where the product does not fit, the C is
/// undefined; the port gives the nearest value that fits.
#[must_use]
pub fn double_micros(bits: u64) -> i64 {
    (f64::from_bits(bits) * 1e6) as i64
}
