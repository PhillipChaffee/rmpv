//! Port of mpv's `common/av_common.c`: what mpv asks of libavcodec,
//! libavformat and the options of their objects.

use rmpv_misc::clib::{Strtoll, cstr_at, double_eq, memcmp, strtoll};
use rmpv_misc::cprintf::CArg;

use crate::avutil::{
    AV_DICT_IGNORE_SUFFIX, AvDictionary, AvRational, av_d2q, av_dict_get, av_dict_set, av_inv_q,
    av_q2d, av_reduce,
};
use crate::cdouble::{
    double_div, double_from_i64, double_lrint, double_lt, double_mul, double_to_i64,
};
use crate::chmap::mp_chmap_to_av_layout;
use crate::codecs::{MpDecoderList, mp_add_decoder};
use crate::common::MP_NOPTS_VALUE;
use crate::demux::{DemuxPacket, MpCodecParams, STREAM_AUDIO, STREAM_SUB, STREAM_VIDEO};
use crate::ffmpeg::{
    AV_CODEC_ID_FLAC, AV_CODEC_ID_NONE, AV_CODEC_PROP_LOSSLESS, AV_INPUT_BUFFER_PADDING_SIZE,
    AV_NOPTS_VALUE, AV_OPT_SEARCH_CHILDREN, AV_OPT_TYPE_CONST, AV_PKT_FLAG_KEY, AV_TIME_BASE_Q,
    AVERROR_OPTION_NOT_FOUND, AVMEDIA_TYPE_AUDIO, AVMEDIA_TYPE_SUBTITLE, AVMEDIA_TYPE_UNKNOWN,
    AVMEDIA_TYPE_VIDEO, AvCodec, AvCodecContext, AvCodecParameters, AvObject, AvPacket,
};
use crate::host::Host;
use crate::msg::{MSGL_ERR, MSGL_V, MSGL_WARN, MpLog};

/// `FLAC_STREAMINFO_SIZE` of FFmpeg, as the C's comment calls its 34.
const FLAC_STREAMINFO_SIZE: i32 = 34;
/// `INT_MAX`.
const INT_MAX: i64 = 0x7fff_ffff;
/// The `double` 0.001.
const MILLI: u64 = 0x3f50_624d_d2f1_a9fc;

/// `mp_to_av_stream_type`.
#[must_use]
pub fn mp_to_av_stream_type(r#type: i32) -> i32 {
    match r#type {
        STREAM_VIDEO => AVMEDIA_TYPE_VIDEO,
        STREAM_AUDIO => AVMEDIA_TYPE_AUDIO,
        STREAM_SUB => AVMEDIA_TYPE_SUBTITLE,
        _ => AVMEDIA_TYPE_UNKNOWN,
    }
}

/// `mp_codec_params_to_av`, `None` for NULL.
///
/// `avcodec_parameters_free` is the end of the value.
pub fn mp_codec_params_to_av<H: Host>(h: &mut H, c: &MpCodecParams) -> Option<AvCodecParameters> {
    let mut avp = match h.avcodec_parameters_alloc() {
        Some(avp) => avp,
        None => return None,
    };
    if let Some(par) = &c.lav_codecpar {
        if h.avcodec_parameters_copy(&mut avp, par) < 0 {
            return None;
        }
        return Some(avp);
    }

    avp.codec_type = mp_to_av_stream_type(c.r#type);
    avp.codec_id = mp_codec_to_av_codec_id(h, opt_bytes(&c.codec));
    avp.codec_tag = c.codec_tag;
    if !c.extradata.is_empty() && !set_extradata(h, &mut avp, &c.extradata) {
        return None;
    }
    avp.bits_per_coded_sample = c.bits_per_coded_sample;
    avp.width = c.disp_w;
    avp.height = c.disp_h;
    avp.sample_rate = c.samplerate;
    avp.bit_rate = c.bitrate as i64;
    avp.block_align = c.block_align;
    avp.ch_layout = mp_chmap_to_av_layout(&c.channels);
    Some(avp)
}

/// The block of `mp_codec_params_to_av` for a codec with extradata: false
/// where the C jumps to `error`.
fn set_extradata<H: Host>(h: &mut H, avp: &mut AvCodecParameters, extradata: &[u8]) -> bool {
    let mut from = 0;
    let mut size = extradata.len() as i32;
    if avp.codec_id == AV_CODEC_ID_FLAC && is_flac_header(extradata) {
        from = 8;
        size -= 8;
        if size > FLAC_STREAMINFO_SIZE {
            size = FLAC_STREAMINFO_SIZE;
        }
    }
    let mut buf = match h.av_mallocz((size + AV_INPUT_BUFFER_PADDING_SIZE) as usize) {
        Some(buf) => buf,
        None => return false,
    };
    let mut n = 0;
    while n < size as usize {
        buf[n] = extradata[from + n];
        n += 1;
    }
    avp.extradata = buf;
    avp.extradata_size = size;
    true
}

/// Whether the extradata starts as a FLAC file does.
fn is_flac_header(extradata: &[u8]) -> bool {
    extradata.len() >= 8 && memcmp(extradata, b"fLaC", 4) == 0
}

/// The string as a view.
fn opt_bytes(s: &Option<Vec<u8>>) -> Option<&[u8]> {
    match s {
        Some(s) => Some(&s[..]),
        None => None,
    }
}

/// `mp_set_avctx_codec_headers`.
pub fn mp_set_avctx_codec_headers<H: Host>(
    h: &mut H,
    avctx: AvCodecContext,
    c: &MpCodecParams,
) -> i32 {
    let codec_type = h.avctx_codec_type(avctx);
    let codec_id = h.avctx_codec_id(avctx);
    let avp = match mp_codec_params_to_av(h, c) {
        Some(avp) => avp,
        None => return -1,
    };
    let r = if h.avcodec_parameters_to_context(avctx, &avp) < 0 {
        -1
    } else {
        0
    };
    if h.avctx_codec_type(avctx) != AVMEDIA_TYPE_UNKNOWN {
        h.avctx_set_codec_type(avctx, codec_type);
    }
    if h.avctx_codec_id(avctx) != AV_CODEC_ID_NONE {
        h.avctx_set_codec_id(avctx, codec_id);
    }
    r
}

/// `tb.num < 1 || tb.den < 1`.
fn below_one(tb: AvRational) -> bool {
    tb.num < 1 || tb.den < 1
}

/// `mp_get_codec_timebase`.
#[must_use]
pub fn mp_get_codec_timebase(c: &MpCodecParams) -> AvRational {
    let mut tb = AvRational {
        num: c.native_tb_num,
        den: c.native_tb_den,
    };
    if below_one(tb) {
        if c.reliable_fps {
            tb = av_inv_q(av_d2q(c.fps, 1_000_000));
        }
        if below_one(tb) {
            tb = AV_TIME_BASE_Q;
        }
    }

    let mut den = tb.den as i64;
    if double_lt(MILLI, av_q2d(tb)) {
        let scaling_num = tb.num as i64 * 1000;
        let scaling_den = tb.den as i64;
        den *= (scaling_num + scaling_den - 1) / scaling_den;
    }

    let (_, reduced) = av_reduce(tb.num as i64, den, INT_MAX);
    if below_one(reduced) {
        return AV_TIME_BASE_Q;
    }
    reduced
}

/// `get_def_tb`. `None` stands for NULL.
#[must_use]
pub fn get_def_tb(tb: Option<AvRational>) -> AvRational {
    match tb {
        Some(tb) => {
            if tb.num > 0 && tb.den > 0 {
                tb
            } else {
                AV_TIME_BASE_Q
            }
        }
        None => AV_TIME_BASE_Q,
    }
}

/// `mp_pts_to_av`. `mp_pts` holds the bits of the `double`.
///
/// Where the quotient does not fit in 64 bits, C leaves the result of
/// `llrint` open, and x86-64 gives `AV_NOPTS_VALUE`, as the port does.
#[must_use]
pub fn mp_pts_to_av(mp_pts: u64, tb: Option<AvRational>) -> i64 {
    let b = get_def_tb(tb);
    if double_eq(mp_pts, MP_NOPTS_VALUE) {
        AV_NOPTS_VALUE
    } else {
        double_lrint(double_div(mp_pts, av_q2d(b)))
    }
}

/// `mp_pts_from_av`: the bits of the `double`.
#[must_use]
pub fn mp_pts_from_av(av_pts: i64, tb: Option<AvRational>) -> u64 {
    let b = get_def_tb(tb);
    if av_pts == AV_NOPTS_VALUE {
        MP_NOPTS_VALUE
    } else {
        double_mul(double_from_i64(av_pts), av_q2d(b))
    }
}

/// `mp_set_av_packet`. The packet then borrows the buffers of `mpkt`, which
/// must live until [`mp_free_av_packet`] or the next call for the same
/// packet.
pub fn mp_set_av_packet<H: Host>(
    h: &mut H,
    dst: &mut AvPacket,
    mpkt: Option<&DemuxPacket>,
    tb: Option<AvRational>,
) {
    dst.side_data = 0;
    dst.side_data_elems = 0;
    dst.buf = 0;
    h.av_packet_unref(dst);
    match mpkt {
        Some(mpkt) => fill_av_packet(dst, mpkt, tb),
        None => {
            dst.data = 0;
            dst.size = 0;
            dst.pts = mp_pts_to_av(MP_NOPTS_VALUE, tb);
            dst.dts = mp_pts_to_av(MP_NOPTS_VALUE, tb);
        }
    }
}

/// The rest of `mp_set_av_packet` for an `mpkt` that is not NULL.
fn fill_av_packet(dst: &mut AvPacket, mpkt: &DemuxPacket, tb: Option<AvRational>) {
    dst.data = mpkt.buffer;
    dst.size = mpkt.len as i32;
    if mpkt.keyframe {
        dst.flags |= AV_PKT_FLAG_KEY;
    }
    if let Some(avpacket) = &mpkt.avpacket {
        dst.side_data = avpacket.side_data;
        dst.side_data_elems = avpacket.side_data_elems;
        if dst.data == avpacket.data {
            dst.buf = avpacket.buf;
        }
        dst.flags |= avpacket.flags;
    }
    if let Some(tb) = tb {
        if tb.num > 0 && tb.den > 0 {
            dst.duration = double_to_i64(double_div(mpkt.duration, av_q2d(tb)));
        }
    }
    dst.pts = mp_pts_to_av(mpkt.pts, tb);
    dst.dts = mp_pts_to_av(mpkt.dts, tb);
}

/// `mp_set_avcodec_threads`.
pub fn mp_set_avcodec_threads<H: Host>(h: &mut H, l: MpLog, avctx: AvCodecContext, threads: i32) {
    let mut threads = threads;
    if threads == 0 {
        threads = detect_threads(h, l);
    }
    h.mp_msg(
        l,
        MSGL_V,
        b"Requesting %d threads for decoding.\n",
        &[CArg::Int(threads)],
    );
    h.avctx_set_thread_count(avctx, threads);
}

/// The block of `mp_set_avcodec_threads` for `threads == 0`.
fn detect_threads<H: Host>(h: &mut H, l: MpLog) -> i32 {
    let detected = h.av_cpu_count();
    let threads = if detected < 1 {
        warn_no_cpu_count(h, l);
        1
    } else {
        detected_threads(h, l, detected)
    };
    if threads > 16 { 16 } else { threads }
}

/// The branch of [`detect_threads`] for a count below 1.
fn warn_no_cpu_count<H: Host>(h: &mut H, l: MpLog) {
    h.mp_msg(
        l,
        MSGL_WARN,
        b"Could not determine thread count to use, defaulting to 1.\n",
        &[],
    );
}

/// The other branch: the number of threads for `threads` cores.
fn detected_threads<H: Host>(h: &mut H, l: MpLog, threads: i32) -> i32 {
    h.mp_msg(
        l,
        MSGL_V,
        b"Detected %d logical cores.\n",
        &[CArg::Int(threads)],
    );
    if threads > 1 { threads + 1 } else { threads }
}

/// `add_codecs`.
///
/// # Panics
///
/// If libavcodec has neither a descriptor nor a decoder for the id of one of
/// its codecs. The C then adds an entry without a codec name, on which every
/// reader of the list crashes; the tests show that the pinned FFmpeg has no
/// such codec.
pub fn add_codecs<H: Host>(h: &mut H, list: &mut MpDecoderList, r#type: i32, decoders: bool) {
    let mut iter = 0;
    while let Some(cur) = h.av_codec_iterate(&mut iter) {
        if wanted(&cur, r#type, decoders) {
            add_codec(h, list, &cur);
        }
    }
}

/// The condition in the loop of [`add_codecs`].
fn wanted(cur: &AvCodec, r#type: i32, decoders: bool) -> bool {
    cur.is_decoder == decoders && (r#type == AVMEDIA_TYPE_UNKNOWN || cur.r#type == r#type)
}

/// The call in the loop of [`add_codecs`].
fn add_codec<H: Host>(h: &mut H, list: &mut MpDecoderList, cur: &AvCodec) {
    let name = mp_codec_from_av_codec_id(h, cur.id);
    assert!(name.is_some());
    if let Some(name) = name {
        mp_add_decoder(list, &name, &cur.name, opt_bytes(&cur.long_name));
    }
}

/// `mp_add_lavc_decoders`.
///
/// # Panics
///
/// As [`add_codecs`].
pub fn mp_add_lavc_decoders<H: Host>(h: &mut H, list: &mut MpDecoderList, r#type: i32) {
    add_codecs(h, list, r#type, true);
}

/// `mp_add_lavc_encoders`.
///
/// # Panics
///
/// As [`add_codecs`].
pub fn mp_add_lavc_encoders<H: Host>(h: &mut H, list: &mut MpDecoderList) {
    add_codecs(h, list, AVMEDIA_TYPE_UNKNOWN, false);
}

/// `mp_get_lavf_demuxers`, without the NULL at the end of the list.
pub fn mp_get_lavf_demuxers<H: Host>(h: &mut H) -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    let mut iter = 0;
    while let Some(name) = h.av_demuxer_iterate(&mut iter) {
        list.push(name);
    }
    list
}

/// `mp_get_lavf_protocols`, without the NULL at the end of the list.
pub fn mp_get_lavf_protocols<H: Host>(h: &mut H) -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    let mut opaque = 0;
    while let Some(name) = h.avio_enum_protocols(&mut opaque, 0) {
        list.push(name);
    }
    list
}

/// `mp_codec_to_av_codec_id`. `None` stands for NULL.
pub fn mp_codec_to_av_codec_id<H: Host>(h: &mut H, codec: Option<&[u8]>) -> i32 {
    let mut id = AV_CODEC_ID_NONE;
    if let Some(codec) = codec {
        if let Some(desc) = h.avcodec_descriptor_get_by_name(codec) {
            id = desc.id;
        }
        if id == AV_CODEC_ID_NONE {
            if let Some(avcodec) = h.avcodec_find_decoder_by_name(codec) {
                id = avcodec.id;
            }
        }
    }
    id
}

/// `mp_codec_from_av_codec_id`, `None` for NULL.
pub fn mp_codec_from_av_codec_id<H: Host>(h: &mut H, codec_id: i32) -> Option<Vec<u8>> {
    let mut name = None;
    if let Some(desc) = h.avcodec_descriptor_get(codec_id) {
        name = desc.name;
    }
    if name.is_none() {
        if let Some(avcodec) = h.avcodec_find_decoder(codec_id) {
            name = Some(avcodec.name);
        }
    }
    name
}

/// `mp_codec_is_lossless`. `None` stands for NULL.
pub fn mp_codec_is_lossless<H: Host>(h: &mut H, codec: Option<&[u8]>) -> bool {
    let id = mp_codec_to_av_codec_id(h, codec);
    match h.avcodec_descriptor_get(id) {
        Some(desc) => desc.props & AV_CODEC_PROP_LOSSLESS != 0,
        None => false,
    }
}

/// `mp_set_avdict`. `kv` is the C list without the NULL at its end: a key,
/// its value, the next key and so on.
pub fn mp_set_avdict(dict: &mut AvDictionary, kv: &[Vec<u8>]) {
    let mut n = 0;
    while n * 2 + 1 < kv.len() {
        av_dict_set(dict, &kv[n * 2], &kv[n * 2 + 1]);
        n += 1;
    }
}

/// `mp_avdict_print_unset`.
pub fn mp_avdict_print_unset<H: Host>(h: &mut H, log: MpLog, msgl: i32, dict: &AvDictionary) {
    let mut t = av_dict_get(dict, b"", None, AV_DICT_IGNORE_SUFFIX);
    while let Some(n) = t {
        h.mp_msg(
            log,
            msgl,
            b"Could not set AVOption %s='%s'\n",
            &[
                CArg::Str(Some(&dict.elems[n].key)),
                CArg::Str(Some(&dict.elems[n].value)),
            ],
        );
        t = av_dict_get(dict, b"", t, AV_DICT_IGNORE_SUFFIX);
    }
}

/// `resolve_positional_arg`: the value of `*name` after the call.
///
/// The C reads the number with `strtol` into an `int`, which drops the upper
/// bits, so `@4294967296` is `@0`. `@` alone is `@0` too.
pub fn resolve_positional_arg<H: Host>(h: &mut H, avobj: Option<AvObject>, name: &[u8]) -> Vec<u8> {
    let avobj = match avobj {
        Some(avobj) => avobj,
        None => return name.to_vec(),
    };
    if cstr_at(name, 0) != b'@' {
        return name.to_vec();
    }
    let Strtoll {
        value, consumed, ..
    } = strtoll(&name[1..], 10);
    let pos = value as i32;
    if cstr_at(name, 1 + consumed) != 0 || pos < 0 {
        return name.to_vec();
    }
    match nth_option(h, avobj, pos) {
        Some(found) => found,
        None => name.to_vec(),
    }
}

/// The loop of `resolve_positional_arg`: the name of option `pos`, not
/// counting aliases and constants, or `None` if there are fewer.
fn nth_option<H: Host>(h: &mut H, avobj: AvObject, pos: i32) -> Option<Vec<u8>> {
    let mut pos = pos;
    let mut offset = -1;
    let mut opt = h.av_opt_next(avobj, 0);
    while let Some(o) = opt {
        if o.offset != offset && o.r#type != AV_OPT_TYPE_CONST {
            pos -= 1;
        }
        if pos < 0 {
            return Some(o.name);
        }
        offset = o.offset;
        opt = h.av_opt_next(avobj, o.ptr);
    }
    None
}

/// `mp_set_avopts`.
pub fn mp_set_avopts<H: Host>(h: &mut H, log: MpLog, avobj: AvObject, kv: &[Vec<u8>]) -> i32 {
    mp_set_avopts_pos(h, log, avobj, Some(avobj), kv)
}

/// `mp_set_avopts_pos`. `kv` is as for [`mp_set_avdict`], and `posargs` is
/// `None` for NULL.
pub fn mp_set_avopts_pos<H: Host>(
    h: &mut H,
    log: MpLog,
    avobj: AvObject,
    posargs: Option<AvObject>,
    kv: &[Vec<u8>],
) -> i32 {
    let mut success = 0;
    let mut n = 0;
    while n * 2 + 1 < kv.len() {
        let k = resolve_positional_arg(h, posargs, &kv[n * 2]);
        if !set_avopt(h, log, avobj, &k, &kv[n * 2 + 1]) {
            success = -1;
        }
        n += 1;
    }
    success
}

/// The rest of the loop of [`mp_set_avopts_pos`]: false where the C sets
/// `success` to -1.
fn set_avopt<H: Host>(h: &mut H, log: MpLog, avobj: AvObject, k: &[u8], v: &[u8]) -> bool {
    let r = h.av_opt_set(avobj, k, v, AV_OPT_SEARCH_CHILDREN);
    if r == AVERROR_OPTION_NOT_FOUND {
        h.mp_msg(
            log,
            MSGL_ERR,
            b"AVOption '%s' not found.\n",
            &[CArg::Str(Some(k))],
        );
        return false;
    }
    if r < 0 {
        let mut errstr = [0; 80];
        h.av_strerror(r, &mut errstr, 80);
        h.mp_msg(
            log,
            MSGL_ERR,
            b"Could not set AVOption %s='%s' (%s)\n",
            &[
                CArg::Str(Some(k)),
                CArg::Str(Some(v)),
                CArg::Str(Some(&errstr)),
            ],
        );
        return false;
    }
    true
}

/// `mp_free_av_packet`.
pub fn mp_free_av_packet<H: Host>(h: &mut H, pkt: &mut Option<AvPacket>) {
    if let Some(p) = pkt {
        p.side_data = 0;
        p.side_data_elems = 0;
        p.buf = 0;
    }
    h.av_packet_free(pkt);
}

/// `mp_codec_info_from_av`.
///
/// # Panics
///
/// If the context has no codec or no codec descriptor, where the C reads
/// through NULL.
pub fn mp_codec_info_from_av<H: Host>(h: &mut H, avctx: AvCodecContext, c: &mut MpCodecParams) {
    let codec = h.avctx_codec(avctx);
    assert!(codec.is_some());
    let profile = h.avctx_profile(avctx);
    if let Some(codec) = codec {
        c.codec_profile = h.av_get_profile_name(&codec, profile);
        c.decoder = Some(codec.name);
        c.decoder_desc = codec.long_name;
    }
    if c.codec_profile.is_none() {
        let id = h.avctx_codec_id(avctx);
        c.codec_profile = h.avcodec_profile_name(id, profile);
    }
    let desc = h.avctx_codec_descriptor(avctx);
    assert!(desc.is_some());
    if let Some(desc) = desc {
        c.codec = desc.name;
        c.codec_desc = desc.long_name;
    }
}

/// `mp_codec_info_from_avcodecpar`. A string of `c` stays as it was where
/// FFmpeg does not know the codec.
pub fn mp_codec_info_from_avcodecpar<H: Host>(
    h: &mut H,
    avcodecpar: &AvCodecParameters,
    c: &mut MpCodecParams,
) {
    let codec = h.avcodec_find_decoder(avcodecpar.codec_id);
    let desc = h.avcodec_descriptor_get(avcodecpar.codec_id);
    c.codec = mp_codec_from_av_codec_id(h, avcodecpar.codec_id);
    if let Some(desc) = desc {
        c.codec_desc = desc.long_name;
    }
    if let Some(codec) = codec {
        c.codec_profile = h.av_get_profile_name(&codec, avcodecpar.profile);
        c.decoder = Some(codec.name);
        c.decoder_desc = codec.long_name;
    }
    if c.codec_profile.is_none() {
        c.codec_profile = h.avcodec_profile_name(avcodecpar.codec_id, avcodecpar.profile);
    }
}
