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
        "av_log_shim",
        "av_shim",
        "cdouble_shim",
        "common_shim",
        "msg_files",
        "msg_shim",
        "static_av_common",
        "static_av_log",
        "static_codecs",
        "static_common",
        "static_msg",
    ]);
    // Every call of mp_msg goes to __wrap_mp_msg in shim/msg_shim.c.
    println!("cargo::rustc-link-arg-tests=-Wl,--wrap=mp_msg");
    // The calls into FFmpeg go to shim/av_shim.c.
    for name in [
        "av_codec_iterate",
        "av_cpu_count",
        "av_demuxer_iterate",
        "av_get_profile_name",
        "av_mallocz",
        "av_opt_next",
        "av_opt_set",
        "av_packet_free",
        "av_packet_unref",
        "avcodec_descriptor_get",
        "avcodec_descriptor_get_by_name",
        "avcodec_find_decoder",
        "avcodec_find_decoder_by_name",
        "avcodec_parameters_alloc",
        "avcodec_parameters_copy",
        "avcodec_parameters_to_context",
        "avcodec_profile_name",
        "avio_enum_protocols",
    ] {
        println!("cargo::rustc-link-arg-tests=-Wl,--wrap={name}");
    }
    // The calls of common/av_log.c go to shim/av_log_shim.c.
    for name in [
        "__vfprintf_chk",
        "av_log_set_callback",
        "av_version_info",
        "avcodec_version",
        "avfilter_version",
        "avformat_network_init",
        "avformat_version",
        "avutil_version",
        "exit",
        "mp_log_new",
        "mp_msg_level",
        "swresample_version",
        "swscale_version",
    ] {
        println!("cargo::rustc-link-arg-tests=-Wl,--wrap={name}");
    }
}
