//! Compiles the C shims against mpv's headers and links the tests with the
//! real static build of mpv in `formal/.mpv-build`. The work is the misc
//! crate's: see `../misc-difftest/build_common.rs`.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a build script reports a failure by panicking"
)]

include!("../misc-difftest/build_common.rs");

fn main() {
    println!("cargo::rerun-if-changed=../misc-difftest/build_common.rs");
    build_shims(&[
        "cdouble_shim",
        "common_shim",
        "msg_files",
        "msg_shim",
        "static_codecs",
        "static_common",
        "static_msg",
    ]);
    // Every call of mp_msg goes to __wrap_mp_msg in shim/msg_shim.c.
    println!("cargo::rustc-link-arg-tests=-Wl,--wrap=mp_msg");
}
