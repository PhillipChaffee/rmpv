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

pub mod ffi;
pub mod harness;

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
