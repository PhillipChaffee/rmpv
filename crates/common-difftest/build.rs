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
        "msg_shim",
        "playlist_shim",
        "qsort_shim",
        "static_codecs",
        "static_common",
        "static_playlist",
        "static_stats",
        "stats_shim",
    ]);
    // Every call of mp_msg goes to __wrap_mp_msg in shim/msg_shim.c.
    println!("cargo::rustc-link-arg-tests=-Wl,--wrap=mp_msg");
    // What playlist.c calls outside common/, and mp_rand_seed: the same, in
    // shim/playlist_shim.c.
    for name in [
        "demux_free",
        "demux_open_url",
        "mp_get_user_path",
        "mp_log_new",
        "mp_rand_seed",
    ] {
        println!("cargo::rustc-link-arg-tests=-Wl,--wrap={name}");
    }
    // What stats.c calls: the same, in shim/stats_shim.c.
    for name in [
        "clock_gettime",
        "mp_time_ns",
        "pthread_getcpuclockid",
        "pthread_mutex_destroy",
        "pthread_mutex_init",
        "pthread_mutex_lock",
        "pthread_mutex_unlock",
        "pthread_self",
    ] {
        println!("cargo::rustc-link-arg-tests=-Wl,--wrap={name}");
    }
}
