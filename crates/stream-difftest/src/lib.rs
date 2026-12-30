//! Support for the differential tests of `rmpv-stream` against mpv's C.
//!
//! `ffi`, the crate `rmpv-mpv-sys`, declares mpv's stream functions as
//! `libmpv.a` exports them, and the `dt_*` entry points of the C shims in `shim/`. `harness` builds the
//! two sides of a test: an mpv core next to the port's global, scripted
//! `stream_cb` callbacks, and pairs of streams with the comparison of their
//! state. (Plain names, not links: without the build the modules do not
//! exist.)
//!
//! The crate is empty unless the build script found mpv's static build.

#![cfg_attr(
    not(mpv_build),
    expect(
        unused_crate_dependencies,
        reason = "without mpv's build the crate is empty, and only the tests it then lacks use the port"
    )
)]
#![cfg(mpv_build)]

#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
pub mod cookies;
#[expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
pub mod harness;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
pub mod lavf;
pub mod network;

use rmpv_misc_difftest::input::Rng;
pub use rmpv_misc_difftest::{c, ffi};

/// Inputs per function, unless a test says why it runs fewer.
pub const N: usize = 100_000;

/// Runs `case` on `count` inputs drawn from a generator seeded with `seed`,
/// then prints `difftest <name>: <count> inputs agree`.
#[expect(
    clippy::print_stdout,
    reason = "the report lines go through print!, the one output the test harness captures \
              and shows with --show-output"
)]
pub fn run(name: &str, seed: u64, count: usize, mut case: impl FnMut(&mut Rng)) {
    let mut rng = Rng(seed);
    for _ in 0..count {
        case(&mut rng);
    }
    println!("difftest {name}: {count} inputs agree");
}
