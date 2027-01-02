//! Support for the differential tests of `rmpv-common` against mpv's C.
//!
//! `av` is `FFmpeg` for both sides, with a record of the calls into it, and
//! `av_log` the host of the tests of `common/av_log.c`. `log` records what
//! both sides log. `mux` has the host of the tests of `common/recorder.c`
//! and `common/encode_lavc.c`, and their record. `host` has the host of the
//! other files, whose answers a test scripts. `slots` passes `printf`
//! arguments to a C variadic function. The declarations of the C are in the crate
//! `rmpv-mpv-sys`, and the input generator is that of `rmpv-misc-difftest`.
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
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the numbers fit: pointers, and lengths that the C keeps in an int"
)]
pub mod av;
pub mod av_log;
#[expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_sign_loss,
    reason = "the C's pthread_t has the bits of the scripted answer"
)]
pub mod host;
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the numbers fit: the C made them from an int and a length"
)]
pub mod log;
#[expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the numbers fit: pointers, and lengths that the C keeps in an int"
)]
pub mod mux;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_wrap,
    reason = "a slot holds the bits of an argument of any type"
)]
pub mod slots;

use std::ffi::{c_char, c_void};
use std::ptr::with_exposed_provenance_mut;

use rmpv_misc_difftest::copy_cstr;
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

/// A copy of a C string, or `None` for NULL.
#[must_use]
pub fn opt_cstr(s: *const c_char) -> Option<Vec<u8>> {
    (!s.is_null()).then(|| copy_cstr(s))
}

/// The pointer that the port has as the number `id`.
#[expect(clippy::cast_possible_truncation, reason = "the number is a pointer")]
pub(crate) const fn pointer(id: u64) -> *mut c_void {
    with_exposed_provenance_mut(id as usize)
}

/// The pointer as the number that the port has for it.
pub(crate) fn number<T>(ptr: *const T) -> u64 {
    ptr.expose_provenance() as u64
}

/// `bytes` as text, for the message of a failed assertion.
#[must_use]
pub fn show(bytes: &[u8]) -> String {
    bytes.escape_ascii().to_string()
}
