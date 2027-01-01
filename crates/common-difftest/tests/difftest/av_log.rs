//! `common/av_log.c`.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use rmpv_common::av_log::{self as port, AvLogState};
use rmpv_common::ffmpeg::AvObject;
use rmpv_common::global::MpvGlobal;
use rmpv_common::host::Host;
use rmpv_common::real::RealHost;
use rmpv_common::real::avlib::library;
use rmpv_common::real::msg::Message;
use rmpv_common_difftest::av::{Script, recorded};
use rmpv_common_difftest::av_log::{c_locked, log_name, port_locked, setup, take_at_exit};
use rmpv_common_difftest::log::{c_messages, log_pair, port_messages};
use rmpv_common_difftest::slots::Slots;
use rmpv_common_difftest::{N, opt_cstr, run, show};
use rmpv_misc::cprintf::CArg;
use rmpv_misc_difftest::ffi;
use rmpv_misc_difftest::input::{self, Rng, cstring};
use rmpv_misc_difftest::{c, copy_out};

#[test]
fn av_log_level_to_mp_level() {
    run("av_log_level_to_mp_level", 400, N, |rng| {
        let level = match rng.below(3) {
            0 => rng.int(),
            1 => rng.next_u64() as i32,
            _ => rng.below(80) as i32 - 16,
        };
        assert_eq!(
            c!(dt_av_log_level_to_mp_level(level)),
            port::av_log_level_to_mp_level(level),
            "{level}"
        );
    });
}

/// Objects that `FFmpeg` may log for. Both sides only read them.
struct Objects {
    codecs: Vec<*mut c_void>,
    formats: Vec<*mut c_void>,
}

impl Objects {
    fn new() -> Self {
        let codec = |name: &[u8], encoder: bool| {
            let name = cstring(name);
            let name = name.as_ptr().cast();
            let codec = if encoder {
                c!(avcodec_find_encoder_by_name(name))
            } else {
                c!(avcodec_find_decoder_by_name(name))
            };
            assert!(!codec.is_null());
            c!(dt_avctx_new(codec, 0, 0, 0))
        };
        Self {
            codecs: vec![
                codec(b"flac", false),
                codec(b"flac", true),
                codec(b"h264", false),
                codec(b"mpeg4", true),
                codec(b"ass", false),
                c!(dt_avctx_new(null(), 0, 0, 0)),
            ],
            formats: vec![
                c!(dt_avformat_new(c"matroska".as_ptr())),
                c!(dt_avformat_new(null())),
            ],
        }
    }

    /// One of them, NULL, or an object of a class that mpv does not know.
    fn pick(&self, rng: &mut Rng) -> *mut c_void {
        match rng.below(4) {
            0 => null_mut(),
            1 => c!(dt_av_object(rng.below(4) as i32)),
            2 => rng.pick(&self.formats),
            _ => rng.pick(&self.codecs),
        }
    }

    fn free(self) {
        for codec in self.codecs {
            c!(dt_avctx_free(codec));
        }
        for format in self.formats {
            c!(dt_avformat_free(format));
        }
    }
}

fn object(ptr: *mut c_void) -> Option<AvObject> {
    (!ptr.is_null()).then(|| AvObject {
        id: ptr.expose_provenance() as u64,
    })
}

fn global(ptr: *mut c_void) -> Option<MpvGlobal> {
    (!ptr.is_null()).then(|| MpvGlobal {
        id: ptr.expose_provenance() as u64,
    })
}

/// A message as `FFmpeg` sends it: `fmt` and its arguments.
fn with_message(rng: &mut Rng, check: impl FnOnce(&[u8], &[CArg<'_>])) {
    let text = input::text(rng, 9);
    let int = CArg::Int(rng.int());
    match rng.below(9) {
        0 => check(b"", &[]),
        1 => check(b"%s", &[CArg::Str(Some(b""))]),
        2 => check(b"%s", &[CArg::Str(Some(&text))]),
        3 => check(b"%s\n", &[CArg::Str(Some(&text))]),
        4 => check(b"\n", &[]),
        5 => check(b"a %d of\n%s", &[int, CArg::Str(Some(&text))]),
        6 => check(b"%c%5d\n", &[CArg::Int(0), int]),
        7 => check(b"%d%c", &[int, CArg::Int(0)]),
        _ => check(b"frame %d\n", &[int]),
    }
}

/// The messages with the names of their logs, which differ in their number.
fn named(messages: Vec<Message>) -> Vec<(Vec<u8>, i32, String)> {
    messages
        .into_iter()
        .map(|m| (log_name(m.log), m.level, show(&m.text)))
        .collect()
}

/// Runs one step on both sides and compares the calls and the messages.
fn step(level: i32, c_side: impl FnOnce(), port_side: impl FnOnce()) {
    setup(c_locked, level);
    let (want, want_calls) = recorded(Script::default(), || named(c_messages(c_side)));
    setup(port_locked, level);
    let (got, got_calls) = recorded(Script::default(), || named(port_messages(port_side)));
    assert_eq!(want_calls, got_calls);
    assert_eq!(want, got);
}

fn port_state() -> AvLogState {
    let state = RealHost.av_log_lock();
    RealHost.av_log_unlock(state.clone());
    state
}

/// Compares the static variables. After `uninit_libav` the logs and the
/// buffer of the C point to memory that is free.
fn compare_states() -> AvLogState {
    let want = ffi::filled::<ffi::DtAvLogState>(|out| c!(dt_av_log_state(out)));
    let got = port_state();
    assert!(!port_locked());
    assert_eq!(global(want.log_mpv_instance), got.log_mpv_instance);
    assert_eq!(want.log_print_prefix, got.log_print_prefix);
    if got.log_mpv_instance.is_some() {
        for (want, got) in [
            (want.log_root, got.log_root),
            (want.log_decaudio, got.log_decaudio),
            (want.log_decvideo, got.log_decvideo),
            (want.log_demuxer, got.log_demuxer),
        ] {
            let want = want.expose_provenance() as u64;
            assert_eq!(log_name(want), log_name(got.id));
        }
        assert_eq!(copy_out(want.buffer, want.buffer_len), got.log_buffer);
    }
    got
}

/// Every function but the level and the versions, in random order on the
/// same state. Nothing else in this program uses the state.
#[test]
fn callbacks() {
    let objects = Objects::new();
    let globals = [c"first", c"second"].map(|name| c!(dt_global_new(name.as_ptr())));
    // Before the first init_libav, NULL is the current global and there is
    // no log to free.
    step(
        0,
        || c!(dt_uninit_libav(null_mut())),
        || port::uninit_libav(&mut RealHost, None),
    );
    compare_states();
    run(
        "get_av_log, avclass_item_name, mp_msg_av_log_callback, init_libav, uninit_libav",
        401,
        N,
        |rng| {
            let level = rng.below(10) as i32 - 1;
            match rng.below(12) {
                0 | 1 => {
                    let g = rng.pick(&globals);
                    let number = global(g).expect("not NULL");
                    step(
                        level,
                        || c!(dt_init_libav(g)),
                        || port::init_libav(&mut RealHost, number),
                    );
                }
                2 => {
                    let g = rng.pick(&globals);
                    step(
                        level,
                        || c!(dt_uninit_libav(g)),
                        || port::uninit_libav(&mut RealHost, global(g)),
                    );
                }
                _ => {
                    let ptr = objects.pick(rng);
                    let av_level = rng.pick(&[-8, 0, 8, 16, 24, 32, 40, 48, 56]);
                    with_message(rng, |fmt, args| {
                        let slots = Slots::of(args);
                        let c_fmt = cstring(fmt);
                        step(
                            level,
                            || {
                                c!(dt_mp_msg_av_log_callback(
                                    ptr,
                                    av_level,
                                    c_fmt.as_ptr().cast(),
                                    slots.ints.as_ptr(),
                                    slots.dbls.as_ptr()
                                ));
                            },
                            || {
                                port::mp_msg_av_log_callback(
                                    &mut RealHost,
                                    object(ptr),
                                    av_level,
                                    fmt,
                                    args,
                                );
                            },
                        );
                    });
                }
            }
            let state = compare_states();
            compare_parts(&objects, rng, &state);
        },
    );
    for g in globals {
        step(
            0,
            || c!(dt_uninit_libav(g)),
            || port::uninit_libav(&mut RealHost, global(g)),
        );
        c!(ta_free(g));
    }
    objects.free();
}

/// `get_av_log` and `avclass_item_name` on their own.
fn compare_parts(objects: &Objects, rng: &mut Rng, state: &AvLogState) {
    let ptr = objects.pick(rng);
    if state.log_mpv_instance.is_some() {
        let mut want = Vec::new();
        let c_side = c_messages(|| {
            let log = c!(dt_get_av_log(ptr));
            want = log_name(log.expose_provenance() as u64);
        });
        let mut got = Vec::new();
        let port_side = port_messages(|| {
            got = log_name(port::get_av_log(&mut RealHost, state, object(ptr)).id);
        });
        assert_eq!(want, got);
        assert_eq!(named(c_side), named(port_side));
    }
    if let Some(obj) = object(ptr)
        && let Some(avc) = library().av_class(obj)
    {
        assert_eq!(
            opt_cstr(c!(dt_avclass_item_name(ptr))),
            port::avclass_item_name(&mut RealHost, obj, avc)
        );
    }
}

/// The version of a library when the program runs.
const fn runtime_version(rng: &mut Rng, build: u32) -> u32 {
    match rng.below(40) {
        0 => build.wrapping_add(1 << 16),
        1 => build.wrapping_sub(1 << 16),
        2 => build - (1 << 8),
        3 => build - 1,
        4 => rng.next_u64() as u32,
        5 => build | 0xffff,
        6..12 => build + 1,
        12..18 => build + (1 << 8),
        _ => build,
    }
}

#[test]
fn check_library_versions() {
    let mut build = [0; 6];
    c!(dt_av_real_versions(build.as_mut_ptr()));
    run("check_library_versions", 402, N, |rng| {
        let versions = build.map(|v| runtime_version(rng, v));
        let info = rng.pick(&[c"6.1.1-3ubuntu5", c"6.1.2", c"", c"6.1.1-3ubuntu5x"]);
        c!(dt_av_versions(versions.as_ptr(), info.as_ptr()));
        let (c_log, r_log) = log_pair(rng.below(100) as u64);
        let v = rng.below(9) as i32;
        setup(port_locked, 0);
        let (want, want_calls) = recorded(Script::default(), || {
            c_messages(|| c!(dt_check_library_versions(c_log, v)))
        });
        let (got, got_calls) = recorded(Script::default(), || {
            port_messages(|| port::check_library_versions(&mut RealHost, r_log, v))
        });
        // Where the program ends, the port sends nothing more.
        let got = match take_at_exit() {
            Some(before) => [before, got].concat(),
            None => got,
        };
        assert_eq!(want_calls, got_calls);
        assert_eq!(want, got, "{versions:x?}");
    });
}
