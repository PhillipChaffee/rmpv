//! Differential tests: each test runs one mpv C function and its port on the
//! same generated inputs and compares every result and output.
//!
//! Each test prints `difftest <function>: <n> inputs agree`. A function is
//! named for the C function, so the lines can be matched with mpv's source.

#![cfg_attr(
    not(mpv_build),
    expect(
        unused_crate_dependencies,
        reason = "without mpv's build the tests are not compiled, and they are what use the crates"
    )
)]
#![cfg(mpv_build)]
#![expect(
    clippy::print_stdout,
    reason = "the report lines go through print!, the one output the test harness captures \
              and shows with --show-output"
)]

#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod bstr;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod cancel;
#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod clib;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod dispatch;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod fs;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod printf;
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod scanf;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod small;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod thread_pool;
#[expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod threads;
#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod tree;

use rmpv_misc_difftest::input::Rng;

/// Inputs per function, unless a test says why it runs fewer.
pub const N: usize = 100_000;

/// Runs `case` on `count` inputs drawn from a generator seeded with `seed`.
pub fn run(name: &str, seed: u64, count: usize, mut case: impl FnMut(&mut Rng)) {
    let mut rng = Rng(seed);
    for _ in 0..count {
        case(&mut rng);
    }
    println!("difftest {name}: {count} inputs agree");
}
