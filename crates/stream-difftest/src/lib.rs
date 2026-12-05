//! Support for the differential tests of `rmpv-stream` against mpv's C.
//!
//! `network` and `cookies` declare what `libmpv.a` exports from
//! `stream/network.c` and `stream/cookies.c`, and the `dt_*` entry points of
//! the C shims in `shim/`, behind safe wrappers. (Plain names, not links:
//! without the build the modules do not exist and a link would not resolve.)
//!
//! The crate is empty unless the build script found mpv's static build. It is
//! built like `rmpv-misc-difftest`; see that crate's `README.md`.

#![cfg_attr(
    not(mpv_build),
    expect(
        unused_crate_dependencies,
        reason = "without mpv's build the crate is empty, and only the tests it then lacks use the port"
    )
)]
#![cfg(mpv_build)]

/// Calls a C function declared in the module that uses the macro.
macro_rules! c {
    ($f:ident($($a:expr),* $(,)?)) => {{
        // SAFETY: the wrappers in this crate pass pointers that a slice, a
        // `cstring` or a local value produced, or that an earlier C call
        // returned and that is not freed yet: each points to memory that
        // lives across the call and is as long as the length passed with
        // it, and each C string ends in a NUL byte. The declarations match
        // the C prototypes.
        unsafe { $f($($a),*) }
    }};
}

pub mod cookies;
pub mod network;

// Only the integration tests call the ports.
use rmpv_misc as _;
use rmpv_stream as _;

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
