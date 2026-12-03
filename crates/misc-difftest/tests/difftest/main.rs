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

mod bstr;
mod cancel;
mod clib;
mod dispatch;
mod fs;
mod printf;
mod scanf;
mod small;
mod thread_pool;
mod threads;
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
