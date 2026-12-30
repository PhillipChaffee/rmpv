//! The backends that only name a demuxer (`stream_mpv.c`,
//! `stream_avdevice.c`, `stream_mf.c`, `stream_edl.c`) and `stream_env.c`:
//! each open function by itself and through the protocol list.

use rmpv_misc_difftest::input::Rng;
use rmpv_stream_difftest::harness::{CancelPair, Env, Special, open};

use crate::open::{any_flags, exercise};
use crate::ops::{World, printable};
use crate::run;

/// A URL of one of the five backends, or near one.
fn small_url(rng: &mut Rng) -> Vec<u8> {
    let mut out = rng
        .pick(&[
            &b"mpv://"[..],
            b"MPV://",
            b"av://",
            b"avdevice://",
            b"AvDevice://",
            b"mf://",
            b"edl://",
            b"EDL://",
            b"env://",
            b"env://",
            b"env://",
            b"ENV://",
            b"env:/",
            b"mpv:",
            b"",
        ])
        .to_vec();
    match rng.below(6) {
        0 | 1 => out.extend_from_slice(rng.pick(&[
            &b"RMPV_DT_ENV_TEXT"[..],
            b"RMPV_DT_ENV_EMPTY",
            b"RMPV_DT_ENV_EQUALS",
            b"RMPV_DT_ENV_EQUALS=a",
            b"RMPV_DT_ENV_EQUALS=a=b",
            b"RMPV_DT_ENV_BOM",
            b"RMPV_DT_ENV",
            b"RMPV_DT_ENV_TEXT ",
            b"rmpv_dt_env_text",
            b"RMPV_DT_ENV_UNSET",
            b"PATH",
            b"HOME",
            b"",
            b"=",
        ])),
        2 => out.extend_from_slice(rng.pick(&[
            &b"v4l2:/dev/video0"[..],
            b"lavfi:mandelbrot",
            b"%d.png",
            b"*.jpg",
            b"!new_stream;a.mkv,0,10",
            b"0",
        ])),
        _ => out.extend_from_slice(&printable(rng, 10)),
    }
    out
}

/// `open_mpv`, `open_f` of `stream_avdevice.c`, `mf_stream_open`, `s_open`
/// and `open2` of `stream_env.c`.
#[test]
fn stream_small_backends_c() {
    assert_eq!(
        std::env::var_os("RMPV_DT_ENV_TEXT").as_deref(),
        Some(std::ffi::OsStr::new("some text, and more")),
        "the env:// cases read the variables .cargo/config.toml sets"
    );
    let w = World {
        env: Env::new(4096, false, true, false),
        cancel: CancelPair::new(),
        cbs: Vec::new(),
    };
    run(
        "open_mpv, open_f (stream_avdevice.c), mf_stream_open, s_open, open2 (stream_env.c)",
        0x5501,
        60_000,
        |rng| {
            let mut url = small_url(rng);
            let sinfo = rng.pick(&[5, 6, 7, 8, 14, -1, -1, -1]);
            let mut flags = any_flags(rng);
            if sinfo == -1 {
                // A URL that names no backend of these is a path. The file
                // backend would make the file if it were opened for
                // writing, and would read the test's input for `-`.
                flags &= !rmpv_stream::stream::STREAM_WRITE;
                if url == b"-" {
                    url = b"mpv://-".to_vec();
                }
            }
            let cancel = rng.chance(2).then_some(&w.cancel);
            let (ret, pair, script) = open(&w.env, cancel, &url, flags, sinfo, Special::None);
            let what = format!(
                "{:?} flags {flags:#x} sinfo {sinfo} -> {ret}",
                String::from_utf8_lossy(&url)
            );
            exercise(rng, &w, pair, script, &what);
        },
    );
}
