//! `common/av_common.c`.

use std::ffi::{c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use rmpv_common::av_common as port;
use rmpv_common::avutil::{AvChannelCustom, AvChannelLayout, AvRational, av_dict_new};
use rmpv_common::chmap::MpChmap;
use rmpv_common::codecs::{MpDecoderList, mp_decoder_list_new};
use rmpv_common::common::MP_NOPTS_VALUE;
use rmpv_common::demux::{DemuxPacket, MpCodecParams};
use rmpv_common::ffmpeg::{
    AV_CODEC_ID_FLAC, AvCodecContext, AvCodecParameters, AvObject, AvPacket, AvPacketSideData,
    av_codec_parameters_new,
};
use rmpv_common::msg::MSGL_MAX;
use rmpv_common::real::RealHost;
use rmpv_common_difftest::av::{
    CParameters, Script, from_c_packet, from_c_parameters, from_c_rational, recorded, take_text,
    to_c_packet, to_c_parameters, to_c_rational,
};
use rmpv_common_difftest::log::{c_messages, log_pair, port_messages};
use rmpv_common_difftest::{N, opt_cstr, run, show};
use rmpv_misc_difftest::ffi::{self, Shared, borrow};
use rmpv_misc_difftest::input::{self, Rng, cstring};
use rmpv_misc_difftest::{c, copy_cstr};

use crate::avutil::{dictionary, key, rational, seconds};
use crate::chmap::chmap;
use crate::codecs::{copy as copy_list, free as free_list};

/// A script that lets a call fail now and then, and early ones more often.
pub(crate) const fn script(rng: &mut Rng) -> Script {
    let fail = match rng.below(4) {
        0 => 1 << rng.below(6),
        1 => rng.next_u64() & rng.next_u64() & rng.next_u64(),
        _ => 0,
    };
    Script {
        fail,
        cpus: rng.pick(&[i32::MIN, -1, 0, 1, 2, 3, 14, 15, 16, 17, 64]),
    }
}

/// The codecs of libavcodec, in its order.
fn all_codecs() -> &'static [Shared] {
    static ALL: OnceLock<Vec<Shared>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut opaque = 0;
        std::iter::from_fn(|| {
            let codec = c!(av_codec_iterate(&raw mut opaque));
            (!codec.is_null()).then(|| Shared(codec.cast_mut().cast()))
        })
        .collect()
    })
}

/// A codec: one with profiles, or any.
fn codec(rng: &mut Rng) -> *const ffi::AvCodec {
    let name: &[u8] = match rng.below(6) {
        0 => b"h264\0",
        1 => b"aac\0",
        2 => b"flac\0",
        3 => b"dca\0",
        _ => {
            let n = rng.below(all_codecs().len());
            return all_codecs()[n].get().cast();
        }
    };
    c!(avcodec_find_decoder_by_name(name.as_ptr().cast()))
}

/// The id of a codec, or a number that is none.
fn codec_id(rng: &mut Rng) -> i32 {
    match rng.below(5) {
        0 => rng.int(),
        1 => 0,
        _ => borrow::<ffi::AvCodec>(codec(rng).cast()).id,
    }
}

/// The name of a codec, of a decoder, or neither.
fn codec_name(rng: &mut Rng) -> Vec<u8> {
    match rng.below(8) {
        0 => input::text(rng, 6),
        1 => Vec::new(),
        2 => b"mpeg2video".to_vec(),
        3 => b"none".to_vec(),
        4 => {
            let desc = c!(avcodec_descriptor_get(codec_id(rng)));
            if desc.is_null() {
                b"flac".to_vec()
            } else {
                copy_cstr(borrow::<ffi::AvCodecDescriptor>(desc.cast()).name)
            }
        }
        _ => copy_cstr(borrow::<ffi::AvCodec>(codec(rng).cast()).name),
    }
}

/// A profile that a codec may have.
const fn profile(rng: &mut Rng) -> i32 {
    rng.pick(&[-99, -1, 0, 1, 2, 4, 20, 30, 50, 66, 77, 100, 578])
}

/// An optional text.
fn opt_text(rng: &mut Rng) -> Option<Vec<u8>> {
    (!rng.chance(3)).then(|| input::text(rng, 5))
}

/// Any parameters, for `lav_codecpar`.
fn parameters(rng: &mut Rng) -> AvCodecParameters {
    let mut p = av_codec_parameters_new();
    p.codec_type = rng.below(5) as i32 - 1;
    p.codec_id = codec_id(rng);
    p.codec_tag = rng.next_u64() as u32;
    let size = rng.pick(&[0, 0, 1, 7, 34, 40]);
    if size > 0 {
        p.extradata = (0..size).map(|_| input::byte(rng)).chain([0; 64]).collect();
        p.extradata_size = size;
    }
    p.format = rng.int();
    p.bit_rate = rng.next_u64() as i64;
    p.bits_per_coded_sample = rng.int();
    p.bits_per_raw_sample = rng.int();
    p.profile = profile(rng);
    p.level = rng.int();
    p.width = rng.int();
    p.height = rng.int();
    p.sample_aspect_ratio = rational(rng);
    p.field_order = rng.below(6) as i32;
    p.color_range = rng.below(3) as i32;
    p.color_primaries = rng.below(12) as i32;
    p.color_trc = rng.below(12) as i32;
    p.color_space = rng.below(12) as i32;
    p.chroma_location = rng.below(6) as i32;
    p.video_delay = rng.int();
    p.channel_layout = rng.next_u64();
    p.channels = rng.int();
    p.sample_rate = rng.int();
    p.block_align = rng.int();
    p.frame_size = rng.int();
    p.initial_padding = rng.int();
    p.trailing_padding = rng.int();
    p.seek_preroll = rng.int();
    p.ch_layout = layout(rng);
    p.framerate = rational(rng);
    p.coded_side_data = (0..rng.below(3))
        .map(|_| AvPacketSideData {
            data: vec![input::byte(rng); 1 + rng.below(9)],
            r#type: rng.below(20) as i32,
        })
        .collect();
    p
}

/// A layout of each order.
fn layout(rng: &mut Rng) -> AvChannelLayout {
    let order = rng.below(3) as i32;
    let count = 1 + rng.below(4);
    let map: Vec<_> = (0..if order == 2 { count } else { 0 })
        .map(|_| AvChannelCustom {
            id: rng.below(40) as i32,
            name: [input::byte(rng); 16],
            opaque: rng.next_u64(),
        })
        .collect();
    AvChannelLayout {
        order,
        nb_channels: count as i32,
        mask: if order == 1 { (1 << count) - 1 } else { 0 },
        map,
        opaque: rng.next_u64(),
    }
}

/// Extradata, often with the header of a FLAC file.
fn extradata(rng: &mut Rng) -> Vec<u8> {
    let len = rng.pick(&[0, 0, 1, 7, 8, 9, 41, 42, 43, 60]);
    let mut data: Vec<u8> = (0..len).map(|_| input::byte(rng)).collect();
    if !rng.chance(3) {
        for (to, from) in data.iter_mut().zip(*b"fLaC") {
            *to = from;
        }
    }
    data
}

/// Codec parameters of mpv.
fn codec_params(rng: &mut Rng) -> MpCodecParams {
    MpCodecParams {
        r#type: rng.below(5) as i32 - 1,
        codec: match rng.below(5) {
            0 => None,
            1 | 2 => Some(b"flac".to_vec()),
            _ => Some(codec_name(rng)),
        },
        codec_desc: opt_text(rng),
        codec_profile: opt_text(rng),
        decoder: opt_text(rng),
        decoder_desc: opt_text(rng),
        codec_tag: rng.next_u64() as u32,
        extradata: extradata(rng),
        lav_codecpar: rng.chance(4).then(|| parameters(rng)),
        native_tb_num: rng.int(),
        native_tb_den: rng.int(),
        samplerate: rng.int(),
        channels: chmap(rng),
        block_align: rng.int(),
        fps: fps(rng),
        reliable_fps: !rng.chance(4),
        disp_w: rng.int(),
        disp_h: rng.int(),
        bits_per_coded_sample: rng.int(),
        bitrate: rng.int(),
    }
}

/// A frame rate, as its bits.
fn fps(rng: &mut Rng) -> u64 {
    match rng.below(4) {
        0 => rng.next_u64(),
        1 => (rng.below(240_000) as f64 / 1001.0).to_bits(),
        2 => (rng.below(1_000_000) as f64 / rng.pick(&[1.0, 1e3, 1e9, 1e-3, -7.0])).to_bits(),
        _ => rng
            .pick(&[
                0.0,
                -0.0,
                25.0,
                23.976,
                24000.0 / 1001.0,
                0.5,
                1e-7,
                5e-7,
                1e6,
                999.999,
                1000.0,
                1000.1,
                2_147_483_647.0,
                2_147_483_650.0,
                2_147_483_651.0,
                f64::NAN,
                f64::INFINITY,
            ])
            .to_bits(),
    }
}

/// `struct mp_codec_params` as the shim takes it, with what it points to.
pub(crate) struct CCodecParams {
    /// The struct.
    pub(crate) flat: ffi::DtCodecParams,
    _strings: [Option<Vec<u8>>; 5],
    _extradata: Vec<u8>,
    _par: Option<CParameters>,
}

fn opt_ptr(s: Option<&Vec<u8>>) -> *const c_char {
    s.map_or(null(), |s| s.as_ptr().cast())
}

/// The parameters as the shims take them.
pub(crate) fn to_c_codec_params(p: &MpCodecParams) -> CCodecParams {
    let strings = [
        &p.codec,
        &p.codec_desc,
        &p.codec_profile,
        &p.decoder,
        &p.decoder_desc,
    ]
    .map(|s| s.as_deref().map(cstring));
    let extradata = p.extradata.clone();
    let par = p.lav_codecpar.as_ref().map(to_c_parameters);
    CCodecParams {
        flat: ffi::DtCodecParams {
            codec: opt_ptr(strings[0].as_ref()),
            codec_desc: opt_ptr(strings[1].as_ref()),
            codec_profile: opt_ptr(strings[2].as_ref()),
            decoder: opt_ptr(strings[3].as_ref()),
            decoder_desc: opt_ptr(strings[4].as_ref()),
            extradata: extradata.as_ptr(),
            lav_codecpar: par.as_ref().map_or(null(), |p| &raw const *p.par),
            fps: f64::from_bits(p.fps),
            r#type: p.r#type,
            codec_tag: p.codec_tag,
            extradata_size: extradata.len() as i32,
            native_tb_num: p.native_tb_num,
            native_tb_den: p.native_tb_den,
            samplerate: p.samplerate,
            block_align: p.block_align,
            disp_w: p.disp_w,
            disp_h: p.disp_h,
            bits_per_coded_sample: p.bits_per_coded_sample,
            bitrate: p.bitrate,
            reliable_fps: p.reliable_fps,
            channels: ffi::MpChmap {
                num: p.channels.num,
                speaker: p.channels.speaker,
            },
        },
        _strings: strings,
        _extradata: extradata,
        _par: par,
    }
}

/// The five strings of the C's struct, in the order of [`port_strings`].
fn c_strings(p: &ffi::DtCodecParams) -> [Option<Vec<u8>>; 5] {
    [
        p.codec,
        p.codec_desc,
        p.codec_profile,
        p.decoder,
        p.decoder_desc,
    ]
    .map(opt_cstr)
}

/// The same of the port's.
fn port_strings(p: &MpCodecParams) -> [Option<Vec<u8>>; 5] {
    [
        p.codec.clone(),
        p.codec_desc.clone(),
        p.codec_profile.clone(),
        p.decoder.clone(),
        p.decoder_desc.clone(),
    ]
}

/// Two equal contexts of `FFmpeg`, one for each side.
struct Contexts {
    c: *mut c_void,
    r: *mut c_void,
}

impl Contexts {
    fn new(rng: &mut Rng, codec: *const ffi::AvCodec) -> Self {
        let (profile, codec_type) = (profile(rng), rng.below(5) as i32 - 1);
        let id = codec_id(rng);
        let make = || c!(dt_avctx_new(codec, profile, codec_type, id));
        Self {
            c: make(),
            r: make(),
        }
    }

    fn port(&self) -> AvCodecContext {
        AvCodecContext {
            id: self.r.expose_provenance() as u64,
        }
    }

    fn port_object(&self) -> AvObject {
        AvObject { id: self.port().id }
    }

    /// Asserts that both are still equal, and frees them.
    fn finish(self) {
        let text = |ctx| show(&take_text(c!(dt_avctx_show(ctx))));
        assert_eq!(text(self.c), text(self.r));
        c!(dt_avctx_free(self.c));
        c!(dt_avctx_free(self.r));
    }
}

#[test]
fn mp_to_av_stream_type() {
    run("mp_to_av_stream_type", 200, N, |rng| {
        let t = rng.int();
        assert_eq!(
            c!(mp_to_av_stream_type(t)),
            port::mp_to_av_stream_type(t),
            "{t}"
        );
    });
}

#[test]
fn mp_codec_params_to_av() {
    run("mp_codec_params_to_av", 201, N, |rng| {
        let p = codec_params(rng);
        let c_p = to_c_codec_params(&p);
        let script = script(rng);
        let (want, want_calls) =
            recorded(script, || c!(dt_mp_codec_params_to_av(&raw const c_p.flat)));
        let (got, got_calls) = recorded(script, || port::mp_codec_params_to_av(&mut RealHost, &p));
        assert_eq!(want_calls, got_calls);
        assert_eq!(
            (!want.is_null()).then(|| from_c_parameters(want)),
            got,
            "{p:?}"
        );
        c!(dt_av_parameters_free(want));
    });
}

#[test]
fn mp_set_avctx_codec_headers() {
    run("mp_set_avctx_codec_headers", 202, N / 10, |rng| {
        let codec = if rng.chance(3) { null() } else { codec(rng) };
        let contexts = Contexts::new(rng, codec);
        let p = codec_params(rng);
        let c_p = to_c_codec_params(&p);
        let script = script(rng);
        let (want, want_calls) = recorded(script, || {
            c!(dt_mp_set_avctx_codec_headers(
                contexts.c,
                &raw const c_p.flat
            ))
        });
        let (got, got_calls) = recorded(script, || {
            port::mp_set_avctx_codec_headers(&mut RealHost, contexts.port(), &p)
        });
        assert_eq!(want_calls, got_calls);
        assert_eq!(want, got, "{p:?}");
        contexts.finish();
    });
}

#[test]
fn mp_get_codec_timebase() {
    run("mp_get_codec_timebase", 203, 10 * N, |rng| {
        let mut p = codec_params_zero();
        let tb = rational(rng);
        (p.native_tb_num, p.native_tb_den) = (tb.num, tb.den);
        p.fps = fps(rng);
        p.reliable_fps = !rng.chance(4);
        let c_p = to_c_codec_params(&p);
        let want = from_c_rational(c!(dt_mp_get_codec_timebase(&raw const c_p.flat)));
        assert_eq!(want, port::mp_get_codec_timebase(&p), "{p:?}");
    });
}

/// `(struct mp_codec_params){0}`.
const fn codec_params_zero() -> MpCodecParams {
    MpCodecParams {
        r#type: 0,
        codec: None,
        codec_desc: None,
        codec_profile: None,
        decoder: None,
        decoder_desc: None,
        codec_tag: 0,
        extradata: Vec::new(),
        lav_codecpar: None,
        native_tb_num: 0,
        native_tb_den: 0,
        samplerate: 0,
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

/// A time base that may be NULL, for the port and for the C.
fn timebase(rng: &mut Rng) -> (Option<AvRational>, Option<ffi::AvRational>) {
    let tb = (!rng.chance(6)).then(|| rational(rng));
    (tb, tb.map(to_c_rational))
}

fn rational_ptr(tb: Option<&ffi::AvRational>) -> *const ffi::AvRational {
    tb.map_or(null(), |tb| &raw const *tb)
}

#[test]
fn timestamps() {
    run(
        "get_def_tb, mp_pts_to_av, mp_pts_from_av",
        204,
        10 * N,
        |rng| {
            let (tb, c_tb) = timebase(rng);
            let c_tb = rational_ptr(c_tb.as_ref());
            assert_eq!(
                from_c_rational(c!(dt_get_def_tb(c_tb))),
                port::get_def_tb(tb)
            );
            let pts = seconds(rng);
            assert_eq!(
                c!(mp_pts_to_av(f64::from_bits(pts), c_tb)),
                port::mp_pts_to_av(pts, tb),
                "{pts:#x} in {tb:?}"
            );
            let pts = match rng.below(3) {
                0 => rng.next_u64() as i64,
                1 => i64::from(rng.int()),
                _ => rng.pick(&[i64::MIN, i64::MIN + 1, i64::MAX, 1 << 53, (1 << 53) + 1]),
            };
            assert_eq!(
                c!(mp_pts_from_av(pts, c_tb)).to_bits(),
                port::mp_pts_from_av(pts, tb),
                "{pts} in {tb:?}"
            );
        },
    );
}

/// A packet with any fields. Nothing follows its pointers.
const fn packet(rng: &mut Rng) -> AvPacket {
    AvPacket {
        buf: rng.below(3) as u64 * 8,
        pts: rng.next_u64() as i64,
        dts: rng.next_u64() as i64,
        data: rng.below(3) as u64 * 16,
        size: rng.int(),
        stream_index: rng.int(),
        flags: rng.below(64) as i32,
        side_data: rng.below(3) as u64 * 24,
        side_data_elems: rng.below(4) as i32,
        duration: rng.next_u64() as i64,
        pos: rng.next_u64() as i64,
        opaque: rng.next_u64(),
        opaque_ref: 0,
        time_base: rational(rng),
    }
}

#[test]
fn mp_set_av_packet() {
    run("mp_set_av_packet", 205, 5 * N, |rng| {
        let dst = packet(rng);
        let mpkt = (!rng.chance(6)).then(|| DemuxPacket {
            pts: seconds(rng),
            dts: if rng.chance(3) {
                MP_NOPTS_VALUE
            } else {
                seconds(rng)
            },
            duration: seconds(rng),
            buffer: rng.below(3) as u64 * 16,
            len: if rng.chance(8) {
                rng.next_u64() as usize
            } else {
                rng.below(9)
            },
            keyframe: rng.chance(2),
            avpacket: (!rng.chance(4)).then(|| packet(rng)),
        });
        let (tb, c_tb) = timebase(rng);

        let c_av = mpkt
            .as_ref()
            .and_then(|m| m.avpacket.as_ref())
            .map(to_c_packet);
        let c_mpkt = mpkt.as_ref().map(|m| ffi::DtDemuxPacket {
            pts: f64::from_bits(m.pts),
            dts: f64::from_bits(m.dts),
            duration: f64::from_bits(m.duration),
            buffer: m.buffer,
            len: m.len,
            avpacket: c_av.as_ref().map_or(null(), |p| &raw const *p),
            keyframe: m.keyframe,
        });
        let mut c_dst = to_c_packet(&dst);
        let ((), want_calls) = recorded(Script::default(), || {
            c!(dt_mp_set_av_packet(
                &raw mut c_dst,
                c_mpkt.as_ref().map_or(null(), |p| &raw const *p),
                rational_ptr(c_tb.as_ref())
            ));
        });
        let mut r_dst = dst;
        let ((), got_calls) = recorded(Script::default(), || {
            port::mp_set_av_packet(&mut RealHost, &mut r_dst, mpkt.as_ref(), tb);
        });
        assert_eq!(want_calls, got_calls);
        assert_eq!(from_c_packet(&c_dst), r_dst, "{mpkt:?} in {tb:?}");
    });
}

#[test]
fn mp_free_av_packet() {
    run("mp_free_av_packet", 206, N, |rng| {
        let mut r_pkt = (!rng.chance(4)).then(|| packet(rng));
        let mut c_pkt = r_pkt.as_ref().map_or(null_mut(), |p| {
            let p = to_c_packet(p);
            c!(dt_av_packet_new(&raw const p))
        });
        let ((), want_calls) = recorded(Script::default(), || {
            c!(mp_free_av_packet(&raw mut c_pkt));
        });
        let ((), got_calls) = recorded(Script::default(), || {
            port::mp_free_av_packet(&mut RealHost, &mut r_pkt);
        });
        assert_eq!(want_calls, got_calls);
        assert_eq!(c_pkt.is_null(), r_pkt.is_none());
    });
}

#[test]
fn mp_set_avcodec_threads() {
    run("mp_set_avcodec_threads", 207, N / 10, |rng| {
        let contexts = Contexts::new(rng, null());
        let (c_log, r_log) = log_pair(rng.below(100) as u64);
        let threads = if rng.chance(2) { 0 } else { rng.int() };
        let script = script(rng);
        let (want, want_calls) = recorded(script, || {
            c_messages(|| c!(mp_set_avcodec_threads(c_log, contexts.c, threads)))
        });
        let (got, got_calls) = recorded(script, || {
            port_messages(|| {
                port::mp_set_avcodec_threads(&mut RealHost, r_log, contexts.port(), threads);
            })
        });
        assert_eq!(want_calls, got_calls);
        assert_eq!(want, got);
        assert_eq!(
            c!(dt_avctx_thread_count(contexts.c)),
            c!(dt_avctx_thread_count(contexts.r))
        );
        contexts.finish();
    });
}

/// Runs a function that adds codecs to a list on both sides.
fn compare_lists(
    script: Script,
    c_call: impl FnOnce(*mut ffi::MpDecoderList),
    port_call: impl FnOnce(&mut MpDecoderList),
) {
    let c_list = c!(dt_decoder_list_new());
    let ((), want_calls) = recorded(script, || c_call(c_list));
    let mut r_list = mp_decoder_list_new();
    let ((), got_calls) = recorded(script, || port_call(&mut r_list));
    assert_eq!(want_calls, got_calls);
    assert_eq!(copy_list(c_list), r_list.entries);
    free_list(c_list);
}

/// Without a failed call, the lists hold the whole table of libavcodec. A
/// codec without a name would make the port panic, so this also shows that
/// every codec of the library has one. See `add_codecs`.
#[test]
fn codec_lists() {
    run(
        "add_codecs, mp_add_lavc_decoders, mp_add_lavc_encoders",
        208,
        200,
        |rng| {
            let t = rng.pick(&[-2, -1, 0, 1, 2, 3, 4, 5]);
            let decoders = rng.chance(2);
            // The first call is av_codec_iterate; the codec it returns has a
            // descriptor, and the next calls find it.
            let script = Script {
                fail: rng.pick(&[0, 1]),
                cpus: 0,
            };
            compare_lists(
                script,
                |list| c!(dt_add_codecs(list, t, decoders)),
                |list| port::add_codecs(&mut RealHost, list, t, decoders),
            );
            compare_lists(
                script,
                |list| c!(mp_add_lavc_decoders(list, t)),
                |list| port::mp_add_lavc_decoders(&mut RealHost, list, t),
            );
            compare_lists(
                script,
                |list| c!(mp_add_lavc_encoders(list)),
                |list| port::mp_add_lavc_encoders(&mut RealHost, list),
            );
        },
    );
}

/// The strings of a list that ends with NULL, which the C allocated.
fn take_strings(list: *mut *mut c_char) -> Vec<Vec<u8>> {
    let copy = (0..)
        .map_while(|n| opt_cstr(*borrow::<*const c_char>(list.wrapping_add(n).cast())))
        .collect();
    c!(ta_free(list.cast()));
    copy
}

#[test]
fn format_lists() {
    run(
        "mp_get_lavf_demuxers, mp_get_lavf_protocols",
        209,
        500,
        |rng| {
            let script = Script {
                fail: if rng.chance(4) { 0 } else { 1 << rng.below(64) },
                cpus: 0,
            };
            let (want, want_calls) = recorded(script, || c!(mp_get_lavf_demuxers()));
            let (got, got_calls) = recorded(script, || port::mp_get_lavf_demuxers(&mut RealHost));
            assert_eq!(want_calls, got_calls);
            assert_eq!(take_strings(want), got);

            let (want, want_calls) = recorded(script, || c!(mp_get_lavf_protocols()));
            let (got, got_calls) = recorded(script, || port::mp_get_lavf_protocols(&mut RealHost));
            assert_eq!(want_calls, got_calls);
            assert_eq!(take_strings(want), got);
        },
    );
}

#[test]
fn codec_names() {
    run(
        "mp_codec_to_av_codec_id, mp_codec_from_av_codec_id, mp_codec_is_lossless",
        210,
        N,
        |rng| {
            let name = (!rng.chance(8)).then(|| codec_name(rng));
            let c_name = name.as_deref().map(cstring);
            let c_name = opt_ptr(c_name.as_ref());
            let id = codec_id(rng);
            let script = script(rng);

            let (want, want_calls) = recorded(script, || c!(mp_codec_to_av_codec_id(c_name)));
            let (got, got_calls) = recorded(script, || {
                port::mp_codec_to_av_codec_id(&mut RealHost, name.as_deref())
            });
            assert_eq!((want, want_calls), (got, got_calls), "{name:?}");

            let (want, want_calls) =
                recorded(script, || opt_cstr(c!(mp_codec_from_av_codec_id(id))));
            let (got, got_calls) = recorded(script, || {
                port::mp_codec_from_av_codec_id(&mut RealHost, id)
            });
            assert_eq!((want, want_calls), (got, got_calls), "{id}");

            let (want, want_calls) = recorded(script, || c!(mp_codec_is_lossless(c_name)));
            let (got, got_calls) = recorded(script, || {
                port::mp_codec_is_lossless(&mut RealHost, name.as_deref())
            });
            assert_eq!((want, want_calls), (got, got_calls), "{name:?}");
        },
    );
}

/// A list of strings as the C takes it: with a NULL at the end, or NULL
/// itself for an empty one.
struct CList {
    _strings: Vec<Vec<u8>>,
    ptrs: Vec<*const c_char>,
}

impl CList {
    fn new(rng: &mut Rng, list: &[Vec<u8>]) -> Self {
        let strings: Vec<_> = list.iter().map(|s| cstring(s)).collect();
        let mut ptrs: Vec<_> = strings.iter().map(|s| s.as_ptr().cast()).collect();
        if !list.is_empty() || rng.chance(2) {
            ptrs.push(null());
        }
        Self {
            _strings: strings,
            ptrs,
        }
    }

    const fn ptr(&self) -> *const *const c_char {
        if self.ptrs.is_empty() {
            null()
        } else {
            self.ptrs.as_ptr()
        }
    }
}

#[test]
fn dictionaries() {
    run("mp_set_avdict, mp_avdict_print_unset", 211, N, |rng| {
        let mut kv = Vec::new();
        for _ in 0..rng.below(5) {
            kv.push(key(rng));
            kv.push(input::text(rng, 4));
        }
        let pairs: Vec<_> = (0..rng.below(4))
            .map(|_| (key(rng), input::text(rng, 4)))
            .collect();
        let (mut c_dict, mut r_dict) = if pairs.is_empty() {
            (null_mut(), av_dict_new())
        } else {
            dictionary(rng, &pairs)
        };
        let c_kv = CList::new(rng, &kv);
        c!(mp_set_avdict(&raw mut c_dict, c_kv.ptr()));
        port::mp_set_avdict(&mut r_dict, &kv);

        // What is printed is the whole dictionary in its order.
        let (c_log, r_log) = log_pair(rng.below(100) as u64);
        let level = rng.below(MSGL_MAX as usize + 1) as i32;
        let want = c_messages(|| c!(mp_avdict_print_unset(c_log, level, c_dict)));
        let got = port_messages(|| {
            port::mp_avdict_print_unset(&mut RealHost, r_log, level, &r_dict);
        });
        assert_eq!(want, got, "{kv:?} in {pairs:?}");
        c!(av_dict_free(&raw mut c_dict));
    });
}

/// The name of an option, or a position.
fn option_name(rng: &mut Rng) -> Vec<u8> {
    match rng.below(4) {
        0 => rng
            .pick(&[
                &b"b"[..],
                b"threads",
                b"flags",
                b"refs",
                b"nosuch",
                b"",
                b"crf",
                b"ab",
                b"strict",
            ])
            .to_vec(),
        1 => rng
            .pick(&[
                &b"@"[..],
                b"@0",
                b"@1",
                b"@-1",
                b"@-0",
                b"@ 2",
                b"@+3",
                b"@03",
                b"@0x2",
                b"@1b",
                b"@x",
                b"@2 ",
                b"@4294967296",
                b"@2147483648",
                b"@99999999999999999999",
                b"@@1",
            ])
            .to_vec(),
        _ => format!("@{}", rng.below(140)).into_bytes(),
    }
}

/// An object with options that may be NULL, for both sides.
fn maybe(rng: &mut Rng, contexts: &Contexts) -> (*mut c_void, Option<AvObject>) {
    if rng.chance(5) {
        (null_mut(), None)
    } else {
        (contexts.c, Some(contexts.port_object()))
    }
}

#[test]
fn resolve_positional_arg() {
    run("resolve_positional_arg", 212, N / 20, |rng| {
        let codec = codec(rng);
        let contexts = Contexts::new(rng, codec);
        let (c_obj, r_obj) = maybe(rng, &contexts);
        let name = option_name(rng);
        let c_name = cstring(&name);
        let script = script(rng);
        let (want, want_calls) = recorded(script, || {
            copy_cstr(c!(dt_resolve_positional_arg(c_obj, c_name.as_ptr().cast())))
        });
        let (got, got_calls) = recorded(script, || {
            port::resolve_positional_arg(&mut RealHost, r_obj, &name)
        });
        assert_eq!(want_calls, got_calls, "{}", show(&name));
        assert_eq!(show(&want), show(&got), "{}", show(&name));
        contexts.finish();
    });
}

#[test]
fn mp_set_avopts() {
    run("mp_set_avopts, mp_set_avopts_pos", 213, N / 20, |rng| {
        let codec = codec(rng);
        let contexts = Contexts::new(rng, codec);
        let mut kv = Vec::new();
        for _ in 0..rng.below(4) {
            kv.push(option_name(rng));
            kv.push(match rng.below(4) {
                0 => input::text(rng, 5),
                1 => b"1".to_vec(),
                2 => rng.int().to_string().into_bytes(),
                _ => rng
                    .pick(&[&b"normal"[..], b"+global_header", b"", b"1M"])
                    .to_vec(),
            });
        }
        let c_kv = CList::new(rng, &kv);
        let (c_log, r_log) = log_pair(rng.below(100) as u64);
        let script = script(rng);
        let (c_pos, r_pos) = maybe(rng, &contexts);
        let whole = rng.chance(2);
        let mut want = 0;
        let (want_log, want_calls) = recorded(script, || {
            c_messages(|| {
                want = if whole {
                    c!(mp_set_avopts(c_log, contexts.c, c_kv.ptr()))
                } else {
                    c!(mp_set_avopts_pos(c_log, contexts.c, c_pos, c_kv.ptr()))
                };
            })
        });
        let mut got = 0;
        let obj = contexts.port_object();
        let (got_log, got_calls) = recorded(script, || {
            port_messages(|| {
                got = if whole {
                    port::mp_set_avopts(&mut RealHost, r_log, obj, &kv)
                } else {
                    port::mp_set_avopts_pos(&mut RealHost, r_log, obj, r_pos, &kv)
                };
            })
        });
        assert_eq!(want_calls, got_calls);
        assert_eq!((want, want_log), (got, got_log), "{kv:?}");
        contexts.finish();
    });
}

#[test]
fn codec_info() {
    run(
        "mp_codec_info_from_av, mp_codec_info_from_avcodecpar",
        214,
        N / 2,
        |rng| {
            let codec = codec(rng);
            let contexts = Contexts::new(rng, codec);
            let mut p = codec_params(rng);
            let mut c_p = to_c_codec_params(&p);
            let script = script(rng);
            let ((), want_calls) = recorded(script, || {
                c!(dt_mp_codec_info_from_av(contexts.c, &raw mut c_p.flat));
            });
            let ((), got_calls) = recorded(script, || {
                port::mp_codec_info_from_av(&mut RealHost, contexts.port(), &mut p);
            });
            assert_eq!(want_calls, got_calls);
            assert_eq!(c_strings(&c_p.flat), port_strings(&p));
            contexts.finish();

            let par = parameters(rng);
            let c_par = to_c_parameters(&par);
            let mut p = codec_params(rng);
            let mut c_p = to_c_codec_params(&p);
            let ((), want_calls) = recorded(script, || {
                c!(dt_mp_codec_info_from_avcodecpar(
                    &raw const *c_par.par,
                    &raw mut c_p.flat
                ));
            });
            let ((), got_calls) = recorded(script, || {
                port::mp_codec_info_from_avcodecpar(&mut RealHost, &par, &mut p);
            });
            assert_eq!(want_calls, got_calls);
            assert_eq!(c_strings(&c_p.flat), port_strings(&p), "{par:?}");
        },
    );
}

/// The id that `set_extradata` of the port tests for.
#[test]
fn flac_id() {
    let codec = c!(avcodec_find_decoder_by_name(c"flac".as_ptr()));
    assert_eq!(borrow::<ffi::AvCodec>(codec.cast()).id, AV_CODEC_ID_FLAC);
}
