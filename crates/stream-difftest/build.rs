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
        "stream_shim",
        "static_stream",
        "static_stream_concat",
        "static_stream_slice",
        "static_stream_file",
        "static_stream_aes_ctr",
        "static_stream_lavf",
        "network_shim",
        "static_network",
        "static_cookies",
        "lavf_shim",
    ]);
}
