//! Port of mpv's `common/av_log.c`: the messages of `FFmpeg` go to the logger
//! of mpv, and the versions of its libraries are checked.
//!
//! The C keeps its state in static variables behind `log_lock`. Here they
//! are one [`AvLogState`], which the lock hands out and takes back. Between
//! the two calls any other thread may have changed the state.

use rmpv_misc::bstr::bstr_xappend_vasprintf;
use rmpv_misc::clib::strcmp;
use rmpv_misc::cprintf::CArg;

use crate::ffmpeg::{
    AV_LOG_ERROR, AV_LOG_FATAL, AV_LOG_INFO, AV_LOG_VERBOSE, AV_LOG_WARNING, AVMEDIA_TYPE_AUDIO,
    AVMEDIA_TYPE_VIDEO, AvClass, AvCodecContext, AvObject, FFMPEG_VERSION, LIBAVCODEC_VERSION_INT,
    LIBAVFILTER_VERSION_INT, LIBAVFORMAT_VERSION_INT, LIBAVUTIL_VERSION_INT,
    LIBSWRESAMPLE_VERSION_INT, LIBSWSCALE_VERSION_INT,
};
use crate::global::MpvGlobal;
use crate::host::Host;
use crate::msg::{MSGL_DEBUG, MSGL_ERR, MSGL_FATAL, MSGL_TRACE, MSGL_V, MSGL_WARN, MpLog};

/// The static variables of `common/av_log.c` that `log_lock` guards.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvLogState {
    /// `log_mpv_instance`, `None` for NULL.
    pub log_mpv_instance: Option<MpvGlobal>,
    /// `log_root`, which owns the other three logs and the buffer.
    pub log_root: MpLog,
    /// `log_decaudio`.
    pub log_decaudio: MpLog,
    /// `log_decvideo`.
    pub log_decvideo: MpLog,
    /// `log_demuxer`.
    pub log_demuxer: MpLog,
    /// `log_print_prefix`: whether the next message begins a line.
    pub log_print_prefix: bool,
    /// `log_buffer`.
    pub log_buffer: Vec<u8>,
}

/// The values with which the program starts.
#[must_use]
pub const fn av_log_state_new() -> AvLogState {
    AvLogState {
        log_mpv_instance: None,
        log_root: MpLog { id: 0 },
        log_decaudio: MpLog { id: 0 },
        log_decvideo: MpLog { id: 0 },
        log_demuxer: MpLog { id: 0 },
        log_print_prefix: true,
        log_buffer: Vec::new(),
    }
}

/// `av_log_level_to_mp_level`.
#[must_use]
pub fn av_log_level_to_mp_level(av_level: i32) -> i32 {
    if av_level > AV_LOG_VERBOSE {
        return MSGL_TRACE;
    }
    if av_level > AV_LOG_INFO {
        return MSGL_DEBUG;
    }
    if av_level > AV_LOG_WARNING {
        return MSGL_V;
    }
    if av_level > AV_LOG_ERROR {
        return MSGL_WARN;
    }
    if av_level > AV_LOG_FATAL {
        return MSGL_ERR;
    }
    MSGL_FATAL
}

/// The part of `get_av_log` for an `AVCodecContext`: the log of its decoder,
/// `None` if it has none.
fn get_decoder_log<H: Host>(h: &mut H, state: &AvLogState, s: AvCodecContext) -> Option<MpLog> {
    let codec = match h.avctx_codec(s) {
        Some(codec) => codec,
        None => return None,
    };
    if !codec.is_decoder {
        return None;
    }
    match codec.r#type {
        AVMEDIA_TYPE_AUDIO => Some(state.log_decaudio),
        AVMEDIA_TYPE_VIDEO => Some(state.log_decvideo),
        _ => None,
    }
}

/// `get_av_log`.
pub fn get_av_log<H: Host>(h: &mut H, state: &AvLogState, ptr: Option<AvObject>) -> MpLog {
    let ptr = match ptr {
        Some(ptr) => ptr,
        None => return state.log_root,
    };
    let avc = match h.av_class(ptr) {
        Some(avc) => avc,
        None => {
            h.mp_msg(
                state.log_root,
                MSGL_WARN,
                b"av_log callback called with bad parameters (NULL AVClass).\n\
                This is a bug in one of FFmpeg libraries used.\n",
                &[],
            );
            return state.log_root;
        }
    };
    if strcmp(&avc.class_name, b"AVCodecContext") == 0 {
        let log = get_decoder_log(h, state, AvCodecContext { id: ptr.id });
        if let Some(log) = log {
            return log;
        }
    }
    if strcmp(&avc.class_name, b"AVFormatContext") == 0 && h.avformat_has_iformat(ptr) {
        return state.log_demuxer;
    }
    state.log_root
}

/// `avclass_item_name`, `None` for NULL. `av_default_item_name` is the name
/// of the class.
pub fn avclass_item_name<H: Host>(h: &mut H, obj: AvObject, avc: AvClass) -> Option<Vec<u8>> {
    if avc.has_item_name {
        h.av_class_item_name(obj)
    } else {
        Some(avc.class_name)
    }
}

/// The `avc` of `mp_msg_av_log_callback`: the class of `ptr`, `None` for
/// NULL.
fn object_class<H: Host>(h: &mut H, ptr: Option<AvObject>) -> Option<AvClass> {
    match ptr {
        Some(ptr) => h.av_class(ptr),
        None => None,
    }
}

/// The `prefix` of `mp_msg_av_log_callback`.
fn object_prefix<H: Host>(
    h: &mut H,
    ptr: Option<AvObject>,
    avc: Option<AvClass>,
) -> Option<Vec<u8>> {
    let avc = match avc {
        Some(avc) => avc,
        None => return None,
    };
    match ptr {
        Some(ptr) => avclass_item_name(h, ptr, avc),
        None => None,
    }
}

/// `mp_msg` with the name of the object before the text in `log_buffer`.
fn send_with_prefix<H: Host>(h: &mut H, log: MpLog, lev: i32, prefix: &[u8], log_buffer: &[u8]) {
    h.mp_msg(
        log,
        lev,
        b"%s: %.*s",
        &[
            CArg::Str(Some(prefix)),
            CArg::Int(log_buffer.len() as i32),
            CArg::Str(Some(log_buffer)),
        ],
    );
}

/// `mp_msg` with the text in `log_buffer`.
fn send<H: Host>(h: &mut H, log: MpLog, lev: i32, log_buffer: &[u8]) {
    h.mp_msg(
        log,
        lev,
        b"%.*s",
        &[
            CArg::Int(log_buffer.len() as i32),
            CArg::Str(Some(log_buffer)),
        ],
    );
}

/// The two calls of `mp_msg` in `mp_msg_av_log_callback`.
fn send_line<H: Host>(
    h: &mut H,
    log: MpLog,
    lev: i32,
    prefix: Option<Vec<u8>>,
    log_print_prefix: bool,
    log_buffer: &[u8],
) {
    match prefix {
        Some(prefix) => {
            if log_print_prefix {
                send_with_prefix(h, log, lev, &prefix, log_buffer);
            } else {
                send(h, log, lev, log_buffer);
            }
        }
        None => send(h, log, lev, log_buffer),
    }
}

/// What `mp_msg_av_log_callback` does with the lock held, once there is a
/// log.
fn log_message<H: Host>(
    h: &mut H,
    state: &mut AvLogState,
    ptr: Option<AvObject>,
    avc: Option<AvClass>,
    mp_level: i32,
    fmt: &[u8],
    vl: &[CArg<'_>],
) {
    let log = get_av_log(h, state, ptr);
    if !h.mp_msg_test(log, mp_level) {
        return;
    }
    state.log_buffer = Vec::new();
    // A failure leaves the buffer empty, as in C, where nothing looks at the
    // result either.
    let _ = bstr_xappend_vasprintf(&mut state.log_buffer, fmt, vl);
    let len = state.log_buffer.len();
    if len == 0 {
        return;
    }
    let prefix = object_prefix(h, ptr, avc);
    let first = state.log_print_prefix;
    send_line(h, log, mp_level, prefix, first, &state.log_buffer);
    state.log_print_prefix = state.log_buffer[len - 1] == b'\n';
}

/// `mp_msg_av_log_callback`, which `FFmpeg` calls for every message on any of
/// its threads. `vl` is the `va_list`.
pub fn mp_msg_av_log_callback<H: Host>(
    h: &mut H,
    ptr: Option<AvObject>,
    level: i32,
    fmt: &[u8],
    vl: &[CArg<'_>],
) {
    let avc = object_class(h, ptr);
    let mp_level = av_log_level_to_mp_level(level);

    let mut state = h.av_log_lock();
    if state.log_mpv_instance.is_none() {
        h.av_log_unlock(state);
        h.vfprintf_stderr(fmt, vl);
        return;
    }
    log_message(h, &mut state, ptr, avc, mp_level, fmt, vl);
    h.av_log_unlock(state);
}

/// `init_libav`.
pub fn init_libav<H: Host>(h: &mut H, global: MpvGlobal) {
    let mut state = h.av_log_lock();
    if state.log_mpv_instance.is_none() {
        state.log_mpv_instance = Some(global);
        let parent = h.global_log(global);
        state.log_root = h.mp_log_new(parent, b"ffmpeg");
        state.log_decaudio = h.mp_log_new(state.log_root, b"audio");
        state.log_decvideo = h.mp_log_new(state.log_root, b"video");
        state.log_demuxer = h.mp_log_new(state.log_root, b"demuxer");
        state.log_buffer = Vec::new();
        h.av_log_set_callback(true);
    }
    h.av_log_unlock(state);
    h.avformat_network_init();
}

/// Whether two `struct mpv_global *`, `None` for NULL, are equal.
fn same_global(a: Option<MpvGlobal>, b: Option<MpvGlobal>) -> bool {
    match a {
        Some(a) => match b {
            Some(b) => a.id == b.id,
            None => false,
        },
        None => b.is_none(),
    }
}

/// `uninit_libav`.
///
/// `log_root` keeps its value, as in C. So a `global` of `None` after a
/// first `uninit_libav` would free that log twice. mpv passes its global.
pub fn uninit_libav<H: Host>(h: &mut H, global: Option<MpvGlobal>) {
    let mut state = h.av_log_lock();
    if same_global(state.log_mpv_instance, global) {
        h.av_log_set_callback(false);
        state.log_mpv_instance = None;
        h.talloc_free_log(state.log_root);
    }
    h.av_log_unlock(state);
}

/// `struct lib`.
struct Lib {
    name: Vec<u8>,
    buildv: u32,
    runv: u32,
}

/// `AV_VERSION_MAJOR`, an `unsigned` that the C passes to `%d`.
fn av_version_major(x: u32) -> i32 {
    (x >> 16) as i32
}

/// `AV_VERSION_MINOR`.
fn av_version_minor(x: u32) -> i32 {
    ((x & 0xff00) >> 8) as i32
}

/// `AV_VERSION_MICRO`.
fn av_version_micro(x: u32) -> i32 {
    (x & 0xff) as i32
}

/// The `mp_msg` for a library that is not the one of the build.
fn print_runtime_version<H: Host>(h: &mut H, log: MpLog, v: i32, runv: u32) {
    h.mp_msg(
        log,
        v,
        b" (runtime %d.%d.%d)",
        &[
            CArg::Int(av_version_major(runv)),
            CArg::Int(av_version_minor(runv)),
            CArg::Int(av_version_micro(runv)),
        ],
    );
}

/// The `mp_fatal` for a library that mpv cannot use.
fn print_incompatible<H: Host>(h: &mut H, log: MpLog, l: &Lib) {
    h.mp_msg(
        log,
        MSGL_FATAL,
        b"%s: build version %d.%d.%d incompatible with runtime version %d.%d.%d\n",
        &[
            CArg::Str(Some(&l.name)),
            CArg::Int(av_version_major(l.buildv)),
            CArg::Int(av_version_minor(l.buildv)),
            CArg::Int(av_version_micro(l.buildv)),
            CArg::Int(av_version_major(l.runv)),
            CArg::Int(av_version_minor(l.runv)),
            CArg::Int(av_version_micro(l.runv)),
        ],
    );
}

/// The body of the loop of `check_library_versions`: false if the program
/// cannot go on.
fn check_library_version<H: Host>(h: &mut H, log: MpLog, v: i32, l: &Lib) -> bool {
    h.mp_msg(
        log,
        v,
        b"   %-15s %d.%d.%d",
        &[
            CArg::Str(Some(&l.name)),
            CArg::Int(av_version_major(l.buildv)),
            CArg::Int(av_version_minor(l.buildv)),
            CArg::Int(av_version_micro(l.buildv)),
        ],
    );
    if l.buildv != l.runv {
        print_runtime_version(h, log, v, l.runv);
    }
    h.mp_msg(log, v, b"\n", &[]);
    if l.buildv > l.runv || av_version_major(l.buildv) != av_version_major(l.runv) {
        print_incompatible(h, log, l);
        return false;
    }
    true
}

/// The `mp_msg` for an `FFmpeg` that is not the one of the build.
fn print_runtime_ffmpeg<H: Host>(h: &mut H, log: MpLog, v: i32, runtime_version: &[u8]) {
    h.mp_msg(
        log,
        v,
        b" (runtime %s)",
        &[CArg::Str(Some(runtime_version))],
    );
}

/// The lines of `check_library_versions` before its loop.
fn print_ffmpeg_version<H: Host>(h: &mut H, log: MpLog, v: i32, runtime_version: &[u8]) {
    h.mp_msg(
        log,
        v,
        b"FFmpeg version: %s",
        &[CArg::Str(Some(FFMPEG_VERSION))],
    );
    if strcmp(runtime_version, FFMPEG_VERSION) != 0 {
        print_runtime_ffmpeg(h, log, v, runtime_version);
    }
    h.mp_msg(log, v, b"\n", &[]);
    h.mp_msg(log, v, b"FFmpeg library versions:\n", &[]);
}

/// The loop of `check_library_versions`: false at the library with which the
/// program cannot go on.
fn check_libs<H: Host>(h: &mut H, log: MpLog, v: i32, libs: &[Lib]) -> bool {
    let mut n = 0;
    while n < libs.len() {
        if !check_library_version(h, log, v, &libs[n]) {
            return false;
        }
        n += 1;
    }
    true
}

/// `check_library_versions`. It ends the program with the status 1 if a
/// library is older than the one of the build or has another major version.
///
/// C leaves open in which order the initializers of `libs` run. The
/// compiled code runs them as they are written, and so does the port.
pub fn check_library_versions<H: Host>(h: &mut H, log: MpLog, v: i32) {
    let libs = [
        Lib {
            name: b"libavcodec".to_vec(),
            buildv: LIBAVCODEC_VERSION_INT,
            runv: h.avcodec_version(),
        },
        Lib {
            name: b"libavfilter".to_vec(),
            buildv: LIBAVFILTER_VERSION_INT,
            runv: h.avfilter_version(),
        },
        Lib {
            name: b"libavformat".to_vec(),
            buildv: LIBAVFORMAT_VERSION_INT,
            runv: h.avformat_version(),
        },
        Lib {
            name: b"libavutil".to_vec(),
            buildv: LIBAVUTIL_VERSION_INT,
            runv: h.avutil_version(),
        },
        Lib {
            name: b"libswresample".to_vec(),
            buildv: LIBSWRESAMPLE_VERSION_INT,
            runv: h.swresample_version(),
        },
        Lib {
            name: b"libswscale".to_vec(),
            buildv: LIBSWSCALE_VERSION_INT,
            runv: h.swscale_version(),
        },
    ];

    let runtime_version = h.av_version_info();
    print_ffmpeg_version(h, log, v, &runtime_version);

    if !check_libs(h, log, v, &libs) {
        h.exit(1);
    }
}
