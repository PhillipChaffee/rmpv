//! What a program sees that has installed neither `FFmpeg` nor a logger:
//! no codec, format or option, and no crash.

use std::sync::{Arc, Mutex, PoisonError};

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
use rmpv_common::ffmpeg::{
    AV_NOPTS_VALUE, AVMEDIA_TYPE_AUDIO, AvCodecContext, AvObject, av_codec_parameters_new,
    av_packet_new,
};
use rmpv_common::global::MpvGlobal;
use rmpv_common::host::Host;
use rmpv_common::msg::{MSGL_ERR, MSGL_INFO, MpLog};
use rmpv_common::real::av_log::{Outside, install, is_locked};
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

/// Remembers what reached the standard error stream.
#[derive(Debug, Default)]
struct Stderr(Mutex<Vec<u8>>);

impl Outside for Stderr {
    fn write_stderr(&self, text: &[u8]) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.extend_from_slice(text);
    }
}

#[test]
fn messages_go_to_stderr_until_init_libav() {
    let h = &mut RealHost;
    let global = MpvGlobal { id: 1 };
    // Nothing is installed yet, so this reaches the real stream.
    mp_msg_av_log_callback(h, Some(OBJECT), 16, b"%s", &[CArg::Str(Some(b""))]);

    let stderr = Arc::new(Stderr::default());
    install(Some(Arc::<Stderr>::clone(&stderr)));
    mp_msg_av_log_callback(h, None, 16, b"before %d\n", &[CArg::Int(1)]);
    init_libav(h, global);
    // The stand-in for the logger wants no message.
    mp_msg_av_log_callback(h, Some(OBJECT), 16, b"during\n", &[]);
    uninit_libav(h, Some(global));
    mp_msg_av_log_callback(h, None, 16, b"after\n", &[]);
    install(None);
    let text = stderr.0.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(*text, b"before 1\nafter\n");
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
