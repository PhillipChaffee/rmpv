//! What a program sees that has not installed `FFmpeg`: no codec, format or
//! option, and no crash.

use std::process::Command;

use nix as _;
use rmpv_common::av_common::{
    mp_add_lavc_decoders, mp_add_lavc_encoders, mp_codec_from_av_codec_id,
    mp_codec_info_from_avcodecpar, mp_codec_is_lossless, mp_codec_params_to_av,
    mp_codec_to_av_codec_id, mp_free_av_packet, mp_get_lavf_demuxers, mp_get_lavf_protocols,
    mp_set_av_packet, mp_set_avcodec_threads, mp_set_avctx_codec_headers, mp_set_avopts,
};
use rmpv_common::av_log::{
    check_library_versions, init_libav, mp_msg_av_log_callback, uninit_libav,
};
use rmpv_common::chmap::MpChmap;
use rmpv_common::codecs::mp_decoder_list_new;
use rmpv_common::demux::{MpCodecParams, STREAM_AUDIO};
use rmpv_common::encode_lavc::{encode_opts_new, encode_priv_new};
use rmpv_common::ffmpeg::{
    AV_NOPTS_VALUE, AVMEDIA_TYPE_AUDIO, AvCodecContext, AvObject, av_codec_parameters_new,
    av_packet_new,
};
use rmpv_common::host::Host;
use rmpv_common::msg::{
    MP_GLOBAL_LOG, MSGL_ERR, MSGL_INFO, MpLog, WakeupCb, mp_msg_init, mp_msg_log_buffer_destroy,
    mp_msg_log_buffer_new, mp_msg_log_buffer_read, mp_msg_uninit, new_owner,
};
use rmpv_common::real::av_log::is_locked;
use rmpv_common::real::global::{Global, mpv_global_free, mpv_global_new};
use rmpv_common::real::logger::{LogHost, Outside};
use rmpv_common::real::{RealHost, msg};
use rmpv_misc::cprintf::CArg;

const LOG: MpLog = MpLog { id: 1 };
const CONTEXT: AvCodecContext = AvCodecContext { id: 8 };
const OBJECT: AvObject = AvObject { id: 8 };

/// The levels and texts logged while `f` runs.
fn logged(f: impl FnOnce()) -> Vec<(i32, String)> {
    msg::capture(true);
    f();
    let messages = msg::take_captured();
    msg::capture(false);
    messages
        .into_iter()
        .map(|m| (m.level, String::from_utf8_lossy(&m.text).into_owned()))
        .collect()
}

/// A FLAC stream.
fn flac() -> MpCodecParams {
    MpCodecParams {
        r#type: STREAM_AUDIO,
        codec: Some(b"flac".to_vec()),
        codec_desc: None,
        codec_profile: None,
        decoder: None,
        decoder_desc: None,
        codec_tag: 7,
        extradata: b"abc".to_vec(),
        lav_codecpar: None,
        native_tb_num: 1,
        native_tb_den: 1000,
        samplerate: 44100,
        channels: MpChmap {
            num: 0,
            speaker: [0; 64],
        },
        block_align: 0,
        fps: 0,
        reliable_fps: false,
        disp_w: 0,
        disp_h: 0,
        bits_per_coded_sample: 0,
        bitrate: 0,
    }
}

#[test]
fn there_are_no_codecs_and_formats() {
    let h = &mut RealHost;
    let mut list = mp_decoder_list_new();
    mp_add_lavc_decoders(h, &mut list, STREAM_AUDIO);
    mp_add_lavc_encoders(h, &mut list);
    assert!(list.entries.is_empty());
    assert!(mp_get_lavf_demuxers(h).is_empty());
    assert!(mp_get_lavf_protocols(h).is_empty());
    assert_eq!(mp_codec_to_av_codec_id(h, Some(b"flac")), 0);
    assert_eq!(mp_codec_from_av_codec_id(h, 27), None);
    assert!(!mp_codec_is_lossless(h, Some(b"flac")));
}

#[test]
#[expect(clippy::expect_used, reason = "the test fails without memory")]
fn parameters_are_filled_in() {
    let h = &mut RealHost;
    let mut c = flac();
    let par = mp_codec_params_to_av(h, &c).expect("there is memory");
    assert_eq!(par.codec_type, AVMEDIA_TYPE_AUDIO);
    assert_eq!(par.codec_tag, 7);
    assert_eq!(par.sample_rate, 44100);
    assert_eq!(par.extradata_size, 3);
    assert!(par.extradata.starts_with(b"abc\0"));
    c.lav_codecpar = Some(par.clone());
    assert_eq!(mp_codec_params_to_av(h, &c), Some(par));
    assert_eq!(mp_set_avctx_codec_headers(h, CONTEXT, &c), 0);
    mp_codec_info_from_avcodecpar(h, &av_codec_parameters_new(), &mut c);
    assert_eq!(c.codec, None);
}

#[test]
fn packets_lose_their_buffers() {
    let h = &mut RealHost;
    let mut pkt = av_packet_new();
    pkt.side_data = 24;
    pkt.pts = 5;
    mp_set_av_packet(h, &mut pkt, None, None);
    assert_eq!((pkt.side_data, pkt.pts), (0, AV_NOPTS_VALUE));
    let mut pkt = Some(pkt);
    mp_free_av_packet(h, &mut pkt);
    assert_eq!(pkt, None);
}

#[test]
fn options_are_not_found() {
    let kv = [b"crf".to_vec(), b"20".to_vec()];
    let mut result = 0;
    let log = logged(|| result = mp_set_avopts(&mut RealHost, LOG, OBJECT, &kv));
    assert_eq!(result, -1);
    assert_eq!(log, [(MSGL_ERR, "AVOption 'crf' not found.\n".to_owned())]);
}

#[test]
fn cores_are_counted() {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let log = logged(|| mp_set_avcodec_threads(&mut RealHost, LOG, CONTEXT, 0));
    let first = log.first().map(|(_, text)| text.clone());
    assert_eq!(first, Some(format!("Detected {cores} logical cores.\n")));
}

#[test]
fn versions_are_those_of_the_build() {
    let log = logged(|| check_library_versions(&mut RealHost, LOG, MSGL_INFO));
    let text: String = log.into_iter().map(|(_, text)| text).collect();
    assert!(
        text.starts_with("FFmpeg version: 6.1.1-3ubuntu5\n"),
        "{text}"
    );
    assert!(text.contains("   libavcodec      60.31.102\n"), "{text}");
    assert!(!text.contains("runtime"), "{text}");
}

/// The name of the variable that is set in the process where
/// [`messages_go_to_stderr_until_init_libav`] runs again.
const CHILD: &str = "RMPV_COMMON_TEST_CHILD";

/// Before `init_libav` the messages go to the standard error stream, then to
/// the logger of the global, and after `uninit_libav` to the stream again.
#[test]
#[expect(clippy::unwrap_used, reason = "the test fails without a process")]
fn messages_go_to_stderr_until_init_libav() {
    if std::env::var_os(CHILD).is_some() {
        send_messages();
        return;
    }
    let program = std::env::current_exe().unwrap();
    let run = Command::new(program)
        .args(["--exact", "messages_go_to_stderr_until_init_libav"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(run.stderr, b"before 1\nafter\n");
}

fn send_messages() {
    let mut host = LogHost::new(Outside::default());
    let mut owner = new_owner();
    mp_msg_init(&mut host, &mut owner);
    let buffer = mp_msg_log_buffer_new(&mut host, 10, MSGL_INFO, WakeupCb::Unset);
    let global = mpv_global_new(Global {
        log: host.handle(MP_GLOBAL_LOG),
        encode_opts: encode_opts_new(),
    });

    let h = &mut RealHost;
    mp_msg_av_log_callback(h, None, 16, b"before %d\n", &[CArg::Int(1)]);
    init_libav(h, global);
    mp_msg_av_log_callback(h, None, 16, b"during\n", &[]);
    // 48 is `AV_LOG_DEBUG`, which the client did not ask for.
    mp_msg_av_log_callback(h, None, 48, b"too much\n", &[]);
    uninit_libav(h, Some(global));
    mp_msg_av_log_callback(h, None, 16, b"after\n", &[]);
    mpv_global_free(global);

    let entry = mp_msg_log_buffer_read(&mut host, buffer);
    let entry = entry.map(|entry| (entry.prefix, entry.text));
    assert_eq!(entry, Some((b"ffmpeg".to_vec(), b"during\n".to_vec())));
    assert!(mp_msg_log_buffer_read(&mut host, buffer).is_none());
    mp_msg_log_buffer_destroy(&mut host, Some(buffer));
    mp_msg_uninit(&mut host, &mut owner);
}

/// While one thread holds the lock another waits for it.
#[test]
fn the_lock_is_exclusive() {
    let state = RealHost.av_log_lock();
    assert!(is_locked());
    let other = std::thread::spawn(|| {
        let state = RealHost.av_log_lock();
        RealHost.av_log_unlock(state);
    });
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(!other.is_finished());
    RealHost.av_log_unlock(state);
    assert!(other.join().is_ok());
}

/// Two threads that count under the lock of the encoder lose no step.
#[test]
fn the_lock_of_the_encoder_is_exclusive() {
    let lock = RealHost.encode_lock_init(encode_priv_new());
    let count = move || {
        for _ in 0..1000 {
            let mut state = RealHost.encode_lock(lock);
            let frames = state.frames;
            std::thread::yield_now();
            state.frames = frames + 1;
            RealHost.encode_unlock(lock, state);
        }
    };
    let (done, finished) = std::sync::mpsc::channel();
    for _ in 0..2 {
        let done = done.clone();
        std::thread::spawn(move || {
            count();
            let _ = done.send(());
        });
    }
    for _ in 0..2 {
        let limit = std::time::Duration::from_secs(10);
        assert!(finished.recv_timeout(limit).is_ok());
    }
    let state = RealHost.encode_take(lock);
    assert_eq!(state.frames, 2000);
    RealHost.encode_lock_destroy(lock, state);
}
