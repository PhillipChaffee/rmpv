//! Compiles the C shims against mpv's headers and links the tests with the
//! real static build of mpv in `formal/.mpv-build`; see `build_common.rs`.

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a build script reports a failure by panicking"
)]

include!("build_common.rs");

fn main() {
    build_shims(&[
        "variadic_shim",
        "inline_shim",
        "thread_shim",
        "interpose",
        "static_bstr",
        "static_charset_conv",
        "static_codepoint_width",
        "static_json",
        "static_language",
        "static_path_utils",
        "static_random",
    ]);
}
