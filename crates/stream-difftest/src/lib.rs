//! Support for the differential tests of `rmpv-stream` against mpv's C.
//!
//! `ffi` declares mpv's stream functions as `libmpv.a` exports them, and
//! the `dt_*` entry points of the C shims in `shim/`. `harness` builds the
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

/// Calls a C function declared in the module that uses the macro
/// (`network`, `cookies`).
macro_rules! lc {
    ($f:ident($($a:expr),* $(,)?)) => {{
        // SAFETY: as for `c!` below: the wrappers pass pointers that a
        // slice, a `cstring` or a local value produced, or that an earlier
        // C call returned and that is not freed yet, and the declarations
        // match the C prototypes.
        unsafe { $f($($a),*) }
    }};
}

pub mod cookies;
pub mod ffi;
pub mod harness;
pub mod lavf;
pub mod network;

use rmpv_misc_difftest::input::Rng;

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

/// Calls a C function declared in [`ffi`].
#[macro_export]
macro_rules! c {
    ($f:ident($($a:expr),* $(,)?)) => {{
        // SAFETY: the callers in this crate and its tests pass pointers that
        // a shim, `input::cstring` or a local buffer produced: each points
        // to memory that lives across the call and is as long as the length
        // passed with it, each C string ends in a NUL byte, and each stream
        // pointer came from a create call and has not been freed. The
        // declarations in `ffi` match the C prototypes.
        unsafe { $crate::ffi::$f($($a),*) }
    }};
}
