//! `common/recorder.c` and `common/encode_lavc.c`, the functions of `FFmpeg`
//! they call, and the entry points of `mux_shim.c`, `static_recorder.c` and
//! `static_encode_lavc.c` of `../common-difftest/shim/`.

use std::ffi::{c_char, c_double, c_float, c_int, c_long, c_uint, c_void};

use crate::{AvCodec, AvCodecParameters, AvPacket, AvRational, DtCodecParams, DtDemuxPacket};

/// `AVOutputFormat` of libavformat, as far as it is public.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "each field is the C field of the same name")]
pub struct AvOutputFormat {
    pub name: *const c_char,
    pub long_name: *const c_char,
    pub mime_type: *const c_char,
    pub extensions: *const c_char,
    pub audio_codec: c_int,
    pub video_codec: c_int,
    pub subtitle_codec: c_int,
    pub flags: c_int,
    pub codec_tag: u64,
    pub priv_class: *const c_void,
}

/// `struct encode_opts`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "each field is the C field of the same name")]
pub struct EncodeOpts {
    pub file: *const c_char,
    pub format: *const c_char,
    pub fopts: *const *const c_char,
    pub vcodec: *const c_char,
    pub vopts: *const *const c_char,
    pub acodec: *const c_char,
    pub aopts: *const *const c_char,
    pub rawts: bool,
    pub copy_metadata: bool,
    pub set_metadata: *const *const c_char,
    pub remove_metadata: *const *const c_char,
}

/// `struct demux_attachment`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "each field is the C field of the same name")]
pub struct DemuxAttachment {
    pub name: *const c_char,
    pub r#type: *const c_char,
    pub data: *const u8,
    pub data_size: c_uint,
}

#[expect(
    missing_docs,
    reason = "each declaration is the C function of the same name; the C source documents it"
)]
unsafe extern "C" {
    // common/recorder.c
    pub fn mp_recorder_create(
        global: *mut c_void,
        target_file: *const c_char,
        streams: *const *mut c_void,
        num_streams: c_int,
        attachments: *const *const DemuxAttachment,
        num_attachments: c_int,
    ) -> *mut c_void;
    pub fn mp_recorder_destroy(r: *mut c_void);
    pub fn mp_recorder_mark_discontinuity(r: *mut c_void);
    pub fn mp_recorder_get_sink(r: *mut c_void, stream: *mut c_void) -> *mut c_void;
    pub fn mp_recorder_feed_packet(s: *mut c_void, pkt: *mut c_void);

    // common/encode_lavc.c
    pub fn encode_lavc_init(global: *mut c_void) -> *mut c_void;
    pub fn encode_lavc_free(ctx: *mut c_void) -> bool;
    pub fn encode_lavc_discontinuity(ctx: *mut c_void);
    pub fn encode_lavc_showhelp(log: *mut c_void, options: *const EncodeOpts) -> bool;
    pub fn encode_lavc_getstatus(
        ctx: *mut c_void,
        buf: *mut c_char,
        bufsize: c_int,
        relative_position: c_float,
    ) -> c_int;
    pub fn encode_lavc_stream_type_ok(ctx: *mut c_void, r#type: c_int) -> bool;
    pub fn encode_lavc_expect_stream(ctx: *mut c_void, r#type: c_int);
    pub fn encode_lavc_set_metadata(ctx: *mut c_void, metadata: *mut c_void);
    pub fn encode_lavc_didfail(ctx: *mut c_void) -> bool;
    pub fn mp_encoder_context_alloc(
        ctx: *mut c_void,
        r#type: c_int,
        log: *mut c_void,
    ) -> *mut c_void;
    pub fn mp_encoder_init_codec_and_muxer(p: *mut c_void) -> bool;
    pub fn mp_encoder_encode(p: *mut c_void, frame: *mut c_void) -> bool;
    pub fn mp_encoder_get_mux_timebase_unlocked(p: *mut c_void) -> AvRational;
    pub fn mp_encoder_update_log(global: *mut c_void);

    // FFmpeg, as both files call it
    pub fn av_codec_is_encoder(codec: *const AvCodec) -> c_int;
    pub fn avformat_alloc_context() -> *mut c_void;
    pub fn avformat_free_context(s: *mut c_void);
    pub fn av_guess_format(
        short_name: *const c_char,
        filename: *const c_char,
        mime_type: *const c_char,
    ) -> *const AvOutputFormat;
    pub fn avio_open(s: *mut *mut c_void, url: *const c_char, flags: c_int) -> c_int;
    pub fn avio_open2(
        s: *mut *mut c_void,
        url: *const c_char,
        flags: c_int,
        int_cb: *const c_void,
        options: *mut *mut c_void,
    ) -> c_int;
    pub fn avio_closep(s: *mut *mut c_void) -> c_int;
    pub fn avio_size(s: *mut c_void) -> i64;
    pub fn avformat_new_stream(s: *mut c_void, c: *const AvCodec) -> *mut c_void;
    pub fn avformat_write_header(s: *mut c_void, options: *mut *mut c_void) -> c_int;
    pub fn av_write_trailer(s: *mut c_void) -> c_int;
    pub fn av_interleaved_write_frame(s: *mut c_void, pkt: *mut AvPacket) -> c_int;
    pub fn av_muxer_iterate(opaque: *mut u64) -> *const AvOutputFormat;
    pub fn av_guess_codec(
        fmt: *const AvOutputFormat,
        short_name: *const c_char,
        filename: *const c_char,
        mime_type: *const c_char,
        r#type: c_int,
    ) -> c_int;
    pub fn av_codec_get_id(tags: *const c_void, tag: c_uint) -> c_int;
    pub fn av_strdup(s: *const c_char) -> *mut c_char;
    pub fn av_packet_alloc() -> *mut AvPacket;
    pub fn av_packet_clone(src: *const AvPacket) -> *mut AvPacket;
    pub fn avcodec_find_encoder(id: c_int) -> *const AvCodec;
    pub fn avcodec_alloc_context3(codec: *const AvCodec) -> *mut c_void;
    pub fn avcodec_free_context(avctx: *mut *mut c_void);
    pub fn av_free(ptr: *mut c_void);
    pub fn avcodec_is_open(s: *mut c_void) -> c_int;
    pub fn avcodec_open2(
        avctx: *mut c_void,
        codec: *const AvCodec,
        options: *mut *mut c_void,
    ) -> c_int;
    pub fn avcodec_parameters_from_context(
        par: *mut AvCodecParameters,
        codec: *const c_void,
    ) -> c_int;
    pub fn avcodec_send_frame(avctx: *mut c_void, frame: *const c_void) -> c_int;
    pub fn avcodec_receive_packet(avctx: *mut c_void, avpkt: *mut AvPacket) -> c_int;
    pub fn dt_av_ts_make_time_string(buf: *mut c_char, ts: i64, tb: AvRational);
    pub fn dt_mp_pts_min(a: c_double, b: c_double) -> c_double;
    pub fn dt_mp_pts_max(a: c_double, b: c_double) -> c_double;
    pub fn dt_mp_add_pts(a: c_double, b: c_double) -> c_double;
    pub fn stream_type_name(r#type: c_int) -> *const c_char;
    pub fn av_rescale_rnd(a: i64, b: i64, c: i64, rnd: c_int) -> i64;
    pub fn av_rescale_q(a: i64, bq: AvRational, cq: AvRational) -> i64;
    pub fn av_packet_rescale_ts(pkt: *mut AvPacket, tb_src: AvRational, tb_dst: AvRational);

    // options/, osdep/, stream/ and demux/, as both files call them
    pub fn mp_get_user_path(
        talloc_ctx: *mut c_void,
        global: *mut c_void,
        path: *const c_char,
    ) -> *mut c_char;
    pub fn mp_msg_force_stderr(global: *mut c_void, force_stderr: bool);
    pub fn mp_time_sec() -> c_double;
    pub fn stream_read_complete(
        s: *mut c_void,
        talloc_ctx: *mut c_void,
        max_size: c_int,
    ) -> crate::Bstr;
    pub fn demux_packet_pool_get(global: *mut c_void) -> *mut c_void;

    // common-difftest/shim/mux_shim.c
    pub fn dt_mux_start(
        fail: u64,
        no_memory: bool,
        global: *mut c_void,
        opts: *const EncodeOpts,
        now: c_double,
        home: *const c_char,
    );
    pub fn dt_mux_stop();
    pub fn dt_mux_set_now(now: c_double);
    pub fn dt_mux_port_log(parent: *const c_char, name: *const c_char) -> *mut c_void;
    pub fn dt_mux_msg(log: *const c_char, lev: c_int, text: *const c_char);
    pub fn dt_mux_global_new(name: *const c_char) -> *mut c_void;
    pub fn dt_mux_note(text: *const c_char);
    pub fn dt_mpv_version() -> *const c_char;
    pub fn dt_mux_get_opts(global: *mut c_void) -> *mut EncodeOpts;
    pub fn dt_muxer_oformat(s: *mut c_void) -> *const AvOutputFormat;
    pub fn dt_muxer_set_oformat(s: *mut c_void, f: *const AvOutputFormat);
    pub fn dt_muxer_pb(s: *mut c_void) -> *mut *mut c_void;
    pub fn dt_muxer_metadata(s: *mut c_void) -> *mut *mut c_void;
    pub fn dt_muxer_url(s: *mut c_void) -> *const c_char;
    pub fn dt_muxer_set_url(s: *mut c_void, url: *const c_char);
    pub fn dt_muxer_stream(s: *mut c_void, index: c_int) -> *mut c_void;
    pub fn dt_stream_index(st: *mut c_void) -> c_int;
    pub fn dt_stream_codecpar(st: *mut c_void) -> *mut AvCodecParameters;
    pub fn dt_stream_codec_type(st: *mut c_void) -> c_int;
    pub fn dt_stream_set_codec_type(st: *mut c_void, r#type: c_int);
    pub fn dt_stream_time_base(st: *mut c_void) -> AvRational;
    pub fn dt_stream_set_time_base(st: *mut c_void, tb: AvRational);
    pub fn dt_stream_set_sar(st: *mut c_void, sar: AvRational);
    pub fn dt_stream_metadata(st: *mut c_void) -> *mut *mut c_void;
    pub fn dt_stream_set_extradata(st: *mut c_void, data: *const u8, len: usize, size: c_int);
    pub fn dt_avctx_flags(c: *mut c_void) -> c_int;
    pub fn dt_avctx_set_flags(c: *mut c_void, flags: c_int);
    pub fn dt_avctx_set_stats_in(c: *mut c_void, text: *const c_char);
    pub fn dt_avctx_stats_out(c: *mut c_void) -> *const c_char;
    pub fn dt_avctx_set_strict(c: *mut c_void, v: c_int);
    pub fn dt_avctx_time_base(c: *mut c_void) -> AvRational;

    // common-difftest/shim/av_shim.c
    pub fn dt_demux_packet_from(data: *const u8, len: usize, side_data: bool) -> *mut c_void;
    pub fn dt_demux_packet_get(dp: *const c_void, out: *mut DtDemuxPacket);
    pub fn dt_demux_packet_set(dp: *mut c_void, from: *const DtDemuxPacket);
    pub fn dt_demux_copy_packet(pool: *mut c_void, dp: *const DtDemuxPacket) -> *mut c_void;
    pub fn dt_sh_stream_new(r#type: c_int, codec: *const DtCodecParams) -> *mut c_void;

    // common-difftest/shim/static_recorder.c
    pub fn dt_rec_flush_packets(r: *mut c_void);
    pub fn dt_rec_mux_packet(r: *mut c_void, n: c_int, pkt: *mut c_void);
    pub fn dt_rec_mux_packets(r: *mut c_void, n: c_int);
    pub fn dt_rec_check_restart(r: *mut c_void);
    pub fn dt_rec_add_stream(r: *mut c_void, sh: *mut c_void) -> c_int;
    pub fn dt_rec_sink(r: *mut c_void, n: c_int) -> *mut c_void;
    pub fn dt_rec_sink_index(r: *mut c_void, s: *mut c_void) -> c_int;
    pub fn dt_rec_show(r: *mut c_void) -> *mut c_char;

    // common-difftest/shim/static_encode_lavc.c
    pub fn dt_enc_maybe_init_muxer(ctx: *mut c_void);
    pub fn dt_enc_find_mux_stream(ctx: *mut c_void, codec_type: c_int) -> c_int;
    pub fn dt_enc_add_stream(
        ctx: *mut c_void,
        timebase: AvRational,
        codecpar: *const AvCodecParameters,
    ) -> bool;
    pub fn dt_enc_add_packet(p: *mut c_void, pkt: *mut AvPacket);
    pub fn dt_enc_printoptions(
        log: *mut c_void,
        obj: *const c_void,
        indent: *const c_char,
        subindent: *const c_char,
        unit: *const c_char,
        filter_and: c_int,
        filter_eq: c_int,
    );
    pub fn dt_enc_find_codec_for(
        ctx: *mut c_void,
        r#type: c_int,
        used_auto: *mut bool,
    ) -> *const AvCodec;
    pub fn dt_enc_2pass_prepare(p: *mut c_void);
    pub fn dt_enc_defaults(others_zero: *mut bool) -> bool;
    pub fn dt_enc_set_state(ctx: *mut c_void, ints: *const c_long, dbls: *const c_double);
    pub fn dt_enc_muxer(ctx: *mut c_void) -> *mut c_void;
    pub fn dt_enc_encoder(p: *mut c_void) -> *mut c_void;
    pub fn dt_enc_stream_name(ctx: *mut c_void, n: c_int) -> *const c_char;
    pub fn dt_enc_show(ctx: *mut c_void) -> *mut c_char;
    pub fn dt_enc_show_encoder(p: *mut c_void) -> *mut c_char;
    pub fn dt_enc_setup(c: *mut c_void, width: c_int, rate: c_int, flags: c_int);
    pub fn dt_frame_new(c: *mut c_void, n: c_int, pts: i64) -> *mut c_void;
    pub fn dt_frame_pts(frame: *mut c_void) -> i64;
    pub fn dt_frame_free(frame: *mut c_void);
}
