//! `common/`: mpv's functions as `libmpv.a` exports them, the functions of
//! libavutil it calls, and the entry points of the shims in
//! `../common-difftest/shim/`. What `misc/` or `stream/` needed first is
//! declared in their modules.

use std::ffi::{c_char, c_double, c_float, c_int, c_long, c_void};

use crate::misc::Bstr;

/// `struct mp_rect`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MpRect {
    /// `x0`.
    pub x0: c_int,
    /// `y0`.
    pub y0: c_int,
    /// `x1`.
    pub x1: c_int,
    /// `y1`.
    pub y1: c_int,
}

/// `struct mp_decoder_entry`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MpDecoderEntry {
    /// `codec`.
    pub codec: *const c_char,
    /// `decoder`.
    pub decoder: *const c_char,
    /// `desc`.
    pub desc: *const c_char,
}

/// `struct mp_decoder_list`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MpDecoderList {
    /// `entries`.
    pub entries: *mut MpDecoderEntry,
    /// `num_entries`.
    pub num_entries: c_int,
}

/// `AVDictionaryEntry` of libavutil.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AvDictionaryEntry {
    /// `key`.
    pub key: *const c_char,
    /// `value`.
    pub value: *const c_char,
}

/// `AVRational` of libavutil.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AvRational {
    /// `num`.
    pub num: c_int,
    /// `den`.
    pub den: c_int,
}

/// `AVChannelCustom` of libavutil.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AvChannelCustom {
    /// `id`.
    pub id: c_int,
    /// `name`.
    pub name: [u8; 16],
    /// `opaque`.
    pub opaque: u64,
}

/// `AVChannelLayout` of libavutil.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AvChannelLayout {
    /// `order`.
    pub order: c_int,
    /// `nb_channels`.
    pub nb_channels: c_int,
    /// The bits of the union `u`.
    pub u: u64,
    /// `opaque`.
    pub opaque: u64,
}

/// `AVPacketSideData` of libavcodec.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AvPacketSideData {
    /// `data`.
    pub data: *const u8,
    /// `size`.
    pub size: usize,
    /// `type`.
    pub r#type: c_int,
}

/// `AVCodecParameters` of libavcodec 60.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "each field is the C field of the same name")]
pub struct AvCodecParameters {
    pub codec_type: c_int,
    pub codec_id: c_int,
    pub codec_tag: u32,
    pub extradata: *const u8,
    pub extradata_size: c_int,
    pub format: c_int,
    pub bit_rate: i64,
    pub bits_per_coded_sample: c_int,
    pub bits_per_raw_sample: c_int,
    pub profile: c_int,
    pub level: c_int,
    pub width: c_int,
    pub height: c_int,
    pub sample_aspect_ratio: AvRational,
    pub field_order: c_int,
    pub color_range: c_int,
    pub color_primaries: c_int,
    pub color_trc: c_int,
    pub color_space: c_int,
    pub chroma_location: c_int,
    pub video_delay: c_int,
    pub channel_layout: u64,
    pub channels: c_int,
    pub sample_rate: c_int,
    pub block_align: c_int,
    pub frame_size: c_int,
    pub initial_padding: c_int,
    pub trailing_padding: c_int,
    pub seek_preroll: c_int,
    pub ch_layout: AvChannelLayout,
    pub framerate: AvRational,
    pub coded_side_data: *const AvPacketSideData,
    pub nb_coded_side_data: c_int,
}

/// `AVPacket` of libavcodec 60, with its pointers as numbers.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "each field is the C field of the same name")]
pub struct AvPacket {
    pub buf: u64,
    pub pts: i64,
    pub dts: i64,
    pub data: u64,
    pub size: c_int,
    pub stream_index: c_int,
    pub flags: c_int,
    pub side_data: u64,
    pub side_data_elems: c_int,
    pub duration: i64,
    pub pos: i64,
    pub opaque: u64,
    pub opaque_ref: u64,
    pub time_base: AvRational,
}

/// The first fields of `AVCodec` of libavcodec.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AvCodec {
    /// `name`.
    pub name: *const c_char,
    /// `long_name`.
    pub long_name: *const c_char,
    /// `type`.
    pub r#type: c_int,
    /// `id`.
    pub id: c_int,
    /// `capabilities`.
    pub capabilities: c_int,
    /// `max_lowres`.
    pub max_lowres: u8,
    /// `supported_framerates`, `pix_fmts`, `supported_samplerates`,
    /// `sample_fmts` and `channel_layouts`.
    pub lists: [*const c_void; 5],
    /// `priv_class`.
    pub priv_class: *const c_void,
}

/// The first fields of `AVCodecDescriptor` of libavcodec.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AvCodecDescriptor {
    /// `id`.
    pub id: c_int,
    /// `type`.
    pub r#type: c_int,
    /// `name`.
    pub name: *const c_char,
    /// `long_name`.
    pub long_name: *const c_char,
    /// `props`.
    pub props: c_int,
}

/// `AVOption` of libavutil.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AvOption {
    /// `name`.
    pub name: *const c_char,
    /// `help`.
    pub help: *const c_char,
    /// `offset`.
    pub offset: c_int,
    /// `type`.
    pub r#type: c_int,
    /// `default_val`.
    pub default_val: u64,
    /// `min`.
    pub min: c_double,
    /// `max`.
    pub max: c_double,
    /// `flags`.
    pub flags: c_int,
    /// `unit`.
    pub unit: *const c_char,
}

/// `struct mp_chmap` of `audio/chmap.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MpChmap {
    /// `num`.
    pub num: u8,
    /// `speaker`.
    pub speaker: [u8; 64],
}

/// `struct dt_codec_params` of `common-difftest/shim/av_shim.c`: the fields
/// of `struct mp_codec_params` that `av_common.c` uses.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "each field is the C field of the same name")]
pub struct DtCodecParams {
    pub codec: *const c_char,
    pub codec_desc: *const c_char,
    pub codec_profile: *const c_char,
    pub decoder: *const c_char,
    pub decoder_desc: *const c_char,
    pub extradata: *const u8,
    pub lav_codecpar: *const AvCodecParameters,
    pub fps: c_double,
    pub r#type: c_int,
    pub codec_tag: u32,
    pub extradata_size: c_int,
    pub native_tb_num: c_int,
    pub native_tb_den: c_int,
    pub samplerate: c_int,
    pub block_align: c_int,
    pub disp_w: c_int,
    pub disp_h: c_int,
    pub bits_per_coded_sample: c_int,
    pub bitrate: c_int,
    pub reliable_fps: bool,
    pub channels: MpChmap,
}

/// `struct dt_demux_packet` of `common-difftest/shim/av_shim.c`: the fields
/// of `struct demux_packet` that `av_common.c` uses.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "each field is the C field of the same name")]
pub struct DtDemuxPacket {
    pub pts: c_double,
    pub dts: c_double,
    pub duration: c_double,
    pub buffer: u64,
    pub len: usize,
    pub avpacket: *const AvPacket,
    pub keyframe: bool,
}

/// `struct dt_av_log_state` of `common-difftest/shim/static_av_log.c`: the
/// static variables of `av_log.c`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "each field is the C variable of the same name")]
pub struct DtAvLogState {
    pub log_mpv_instance: *mut c_void,
    pub log_root: *const c_void,
    pub log_decaudio: *const c_void,
    pub log_decvideo: *const c_void,
    pub log_demuxer: *const c_void,
    pub buffer: *const u8,
    pub buffer_len: usize,
    pub log_print_prefix: bool,
}

#[expect(
    missing_docs,
    reason = "each declaration is the C function of the same name; the C source documents it"
)]
unsafe extern "C" {
    // common/av_common.c
    pub fn mp_to_av_stream_type(r#type: c_int) -> c_int;
    pub fn mp_pts_to_av(mp_pts: c_double, tb: *const AvRational) -> i64;
    pub fn mp_pts_from_av(av_pts: i64, tb: *const AvRational) -> c_double;
    pub fn mp_set_avcodec_threads(l: *mut c_void, avctx: *mut c_void, threads: c_int);
    pub fn mp_add_lavc_decoders(list: *mut MpDecoderList, r#type: c_int);
    pub fn mp_add_lavc_encoders(list: *mut MpDecoderList);
    pub fn mp_get_lavf_demuxers() -> *mut *mut c_char;
    pub fn mp_get_lavf_protocols() -> *mut *mut c_char;
    pub fn mp_codec_to_av_codec_id(codec: *const c_char) -> c_int;
    pub fn mp_codec_from_av_codec_id(codec_id: c_int) -> *const c_char;
    pub fn mp_codec_is_lossless(codec: *const c_char) -> bool;
    pub fn mp_set_avdict(dict: *mut *mut c_void, kv: *const *const c_char);
    pub fn mp_set_avopts(log: *mut c_void, avobj: *mut c_void, kv: *const *const c_char) -> c_int;
    pub fn mp_set_avopts_pos(
        log: *mut c_void,
        avobj: *mut c_void,
        posargs: *mut c_void,
        kv: *const *const c_char,
    ) -> c_int;
    pub fn mp_free_av_packet(pkt: *mut *mut AvPacket);

    // audio/chmap.c and audio/chmap_avchannel.c
    pub fn mp_chmap_is_valid(src: *const MpChmap) -> bool;
    pub fn mp_chmap_is_unknown(src: *const MpChmap) -> bool;
    pub fn mp_chmap_is_lavc(src: *const MpChmap) -> bool;
    pub fn mp_chmap_to_lavc_unchecked(src: *const MpChmap) -> u64;
    pub fn mp_chmap_to_lavc(src: *const MpChmap) -> u64;
    pub fn mp_chmap_to_av_layout(dst: *mut AvChannelLayout, src: *const MpChmap);

    // libavutil, libavcodec and libavformat
    pub fn av_reduce(
        dst_num: *mut c_int,
        dst_den: *mut c_int,
        num: i64,
        den: i64,
        max: i64,
    ) -> c_int;
    pub fn av_d2q(d: c_double, max: c_int) -> AvRational;
    pub fn av_channel_layout_from_mask(channel_layout: *mut AvChannelLayout, mask: u64) -> c_int;
    pub fn avcodec_parameters_alloc() -> *mut AvCodecParameters;
    pub fn avcodec_parameters_copy(
        dst: *mut AvCodecParameters,
        src: *const AvCodecParameters,
    ) -> c_int;
    pub fn avcodec_parameters_to_context(
        codec: *mut c_void,
        par: *const AvCodecParameters,
    ) -> c_int;
    pub fn av_mallocz(size: usize) -> *mut c_void;
    pub fn av_packet_unref(pkt: *mut AvPacket);
    pub fn av_packet_free(pkt: *mut *mut AvPacket);
    pub fn av_cpu_count() -> c_int;
    pub fn av_codec_iterate(opaque: *mut u64) -> *const AvCodec;
    pub fn av_codec_is_decoder(codec: *const AvCodec) -> c_int;
    pub fn av_demuxer_iterate(opaque: *mut u64) -> *const *const c_char;
    pub fn avio_enum_protocols(opaque: *mut u64, output: c_int) -> *const c_char;
    pub fn avcodec_descriptor_get(id: c_int) -> *const AvCodecDescriptor;
    pub fn avcodec_descriptor_get_by_name(name: *const c_char) -> *const AvCodecDescriptor;
    pub fn avcodec_find_decoder(id: c_int) -> *const AvCodec;
    pub fn avcodec_find_encoder_by_name(name: *const c_char) -> *const AvCodec;
    pub fn avcodec_find_decoder_by_name(name: *const c_char) -> *const AvCodec;
    pub fn av_get_profile_name(codec: *const AvCodec, profile: c_int) -> *const c_char;
    pub fn avcodec_profile_name(codec_id: c_int, profile: c_int) -> *const c_char;
    pub fn av_opt_next(obj: *const c_void, prev: *const AvOption) -> *const AvOption;
    pub fn av_opt_set(
        obj: *mut c_void,
        name: *const c_char,
        val: *const c_char,
        search_flags: c_int,
    ) -> c_int;

    // common-difftest/shim/av_shim.c
    pub fn dt_av_record(fail: u64, cpus: c_int);
    pub fn dt_av_recorded() -> *mut c_char;
    pub fn dt_av_recording() -> bool;
    pub fn dt_av_free(ptr: *mut c_void);
    pub fn dt_av_parameters_free(par: *mut AvCodecParameters);
    pub fn dt_av_parameters_clear(par: *mut AvCodecParameters);
    pub fn dt_avctx_new(
        codec: *const AvCodec,
        profile: c_int,
        codec_type: c_int,
        codec_id: c_int,
    ) -> *mut c_void;
    pub fn dt_avctx_free(c: *mut c_void);
    pub fn dt_avctx_codec_type(c: *mut c_void) -> c_int;
    pub fn dt_avctx_set_codec_type(c: *mut c_void, v: c_int);
    pub fn dt_avctx_codec_id(c: *mut c_void) -> c_int;
    pub fn dt_avctx_set_codec_id(c: *mut c_void, v: c_int);
    pub fn dt_avctx_thread_count(c: *mut c_void) -> c_int;
    pub fn dt_avctx_set_thread_count(c: *mut c_void, v: c_int);
    pub fn dt_avctx_profile(c: *mut c_void) -> c_int;
    pub fn dt_avctx_codec(c: *mut c_void) -> *const AvCodec;
    pub fn dt_avctx_codec_descriptor(c: *mut c_void) -> *const AvCodecDescriptor;
    pub fn dt_avctx_show(c: *mut c_void) -> *mut c_char;
    pub fn dt_mp_codec_params_to_av(c: *const DtCodecParams) -> *mut AvCodecParameters;
    pub fn dt_mp_set_avctx_codec_headers(avctx: *mut c_void, c: *const DtCodecParams) -> c_int;
    pub fn dt_mp_get_codec_timebase(c: *const DtCodecParams) -> AvRational;
    pub fn dt_mp_codec_info_from_av(avctx: *const c_void, c: *mut DtCodecParams);
    pub fn dt_mp_codec_info_from_avcodecpar(par: *const AvCodecParameters, c: *mut DtCodecParams);
    pub fn dt_mp_set_av_packet(
        dst: *mut AvPacket,
        mpkt: *const DtDemuxPacket,
        tb: *const AvRational,
    );
    pub fn dt_av_packet_new(pkt: *const AvPacket) -> *mut AvPacket;
    pub fn dt_av_q2d(a: AvRational) -> c_double;
    pub fn dt_av_inv_q(a: AvRational) -> AvRational;

    // common-difftest/shim/static_av_common.c
    pub fn dt_get_def_tb(tb: *const AvRational) -> AvRational;
    pub fn dt_add_codecs(list: *mut MpDecoderList, r#type: c_int, decoders: bool);
    pub fn dt_resolve_positional_arg(avobj: *mut c_void, name: *const c_char) -> *const c_char;

    // FFmpeg and the logger, as common/av_log.c calls them
    pub fn avcodec_version() -> u32;
    pub fn avfilter_version() -> u32;
    pub fn avformat_network_init() -> c_int;
    pub fn avformat_version() -> u32;
    pub fn avutil_version() -> u32;
    pub fn av_version_info() -> *const c_char;
    pub fn swresample_version() -> u32;
    pub fn swscale_version() -> u32;
    pub fn mp_log_new(
        talloc_ctx: *mut c_void,
        parent: *mut c_void,
        name: *const c_char,
    ) -> *mut c_void;
    pub fn mp_msg_level(log: *mut c_void) -> c_int;

    // common-difftest/shim/av_log_shim.c
    pub fn dt_av_log_setup(locked: extern "C" fn() -> bool, level: c_int);
    pub fn dt_log_name(log: *const c_void) -> *const c_char;
    pub fn dt_log_new(ctx: *mut c_void, name: *const c_char) -> *mut c_void;
    pub fn dt_global_new(log_name: *const c_char) -> *mut c_void;
    pub fn dt_global_log(global: *mut c_void) -> *mut c_void;
    pub fn dt_av_log_set_callback(mpv: bool);
    pub fn dt_av_versions(version: *const u32, version_info: *const c_char);
    pub fn dt_av_real_versions(version: *mut u32);
    pub fn dt_av_stderr(text: *const c_char);
    pub fn dt_av_exit(status: c_int);
    pub fn dt_check_library_versions(log: *mut c_void, v: c_int);
    pub fn dt_av_object(n: c_int) -> *mut c_void;
    pub fn dt_avformat_new(demuxer: *const c_char) -> *mut c_void;
    pub fn dt_avformat_free(s: *mut c_void);
    pub fn dt_avformat_has_iformat(s: *mut c_void) -> bool;
    pub fn dt_av_class(obj: *mut c_void, has_item_name: *mut bool) -> *const c_char;
    pub fn dt_av_class_item_name(obj: *mut c_void) -> *const c_char;

    // common-difftest/shim/static_av_log.c
    pub fn dt_av_log_level_to_mp_level(av_level: c_int) -> c_int;
    pub fn dt_get_av_log(ptr: *mut c_void) -> *const c_void;
    pub fn dt_avclass_item_name(obj: *mut c_void) -> *const c_char;
    pub fn dt_mp_msg_av_log_callback(
        ptr: *mut c_void,
        level: c_int,
        fmt: *const c_char,
        ints: *const c_long,
        dbls: *const c_double,
    );
    pub fn dt_init_libav(global: *mut c_void);
    pub fn dt_uninit_libav(global: *mut c_void);
    pub fn dt_av_log_locked() -> bool;
    pub fn dt_av_log_state(out: *mut DtAvLogState);
}

#[expect(
    missing_docs,
    reason = "each declaration is the C function of the same name; the C source documents it"
)]
unsafe extern "C" {
    // common/common.c
    pub fn mp_format_time_fmt(fmt: *const c_char, time: c_double) -> *mut c_char;
    pub fn mp_format_time(time: c_double, fractions: bool) -> *mut c_char;
    pub fn mp_format_double(
        talloc_ctx: *mut c_void,
        val: c_double,
        precision: c_int,
        plus_sign: bool,
        percent_sign: bool,
        trim: bool,
    ) -> *mut c_char;
    pub fn mp_rect_union(rc: *mut MpRect, rc2: *const MpRect);
    pub fn mp_rect_contains(rc: *mut MpRect, x: c_int, y: c_int) -> bool;
    pub fn mp_rect_intersection(rc: *mut MpRect, rc2: *const MpRect) -> bool;
    pub fn mp_rect_equals(rc1: *const MpRect, rc2: *const MpRect) -> bool;
    pub fn mp_rect_rotate(rc: *mut MpRect, w: c_int, h: c_int, rotation: c_int);
    pub fn mp_rect_subtract(rc1: *const MpRect, rc2: *const MpRect, res: *mut MpRect) -> c_int;
    pub fn mp_append_escaped_string_noalloc(
        talloc_ctx: *mut c_void,
        dst: *mut Bstr,
        src: *mut Bstr,
    ) -> bool;
    pub fn mp_strerror_buf(buf: *mut c_char, buf_size: usize, errnum: c_int) -> *mut c_char;
    pub fn mp_tag_str_buf(buf: *mut c_char, buf_size: usize, tag: u32) -> *mut c_char;
    pub fn mp_dup_str_array(tctx: *mut c_void, s: *const *const c_char) -> *mut *mut c_char;
    pub fn mp_lcm(x: c_int, y: c_int) -> c_int;
    pub fn mp_gcd(x: i64, y: i64) -> i64;

    // common/codecs.c
    pub fn mp_add_decoder(
        list: *mut MpDecoderList,
        codec: *const c_char,
        decoder: *const c_char,
        desc: *const c_char,
    );
    pub fn mp_select_decoders(
        log: *mut c_void,
        all: *mut MpDecoderList,
        codec: *const c_char,
        selection: *const c_char,
    ) -> *mut MpDecoderList;
    pub fn mp_append_decoders(list: *mut MpDecoderList, a: *mut MpDecoderList);
    pub fn mp_print_decoders(
        log: *mut c_void,
        msgl: c_int,
        header: *const c_char,
        list: *mut MpDecoderList,
    );

    // common/playlist.c. A playlist, an entry and a list of parameters are
    // opaque to the tests.
    pub fn mp_file_url_to_filename(talloc_ctx: *mut c_void, url: Bstr) -> *mut c_char;
    pub fn playlist_entry_new(filename: *const c_char) -> *mut c_void;
    pub fn playlist_entry_add_param(e: *mut c_void, name: Bstr, value: Bstr);
    pub fn playlist_entry_add_params(e: *mut c_void, params: *const [Bstr; 2], num_params: c_int);
    pub fn playlist_set_params(pl: *mut c_void, params: *const [Bstr; 2], num_params: c_int);
    pub fn playlist_insert_at(pl: *mut c_void, add: *mut c_void, at: *mut c_void);
    pub fn playlist_entry_unref(e: *mut c_void);
    pub fn playlist_remove(pl: *mut c_void, entry: *mut c_void);
    pub fn playlist_clear(pl: *mut c_void);
    pub fn playlist_clear_except_current(pl: *mut c_void);
    pub fn playlist_move(pl: *mut c_void, entry: *mut c_void, at: *mut c_void);
    pub fn playlist_append_file(pl: *mut c_void, filename: *const c_char);
    pub fn playlist_populate_playlist_path(pl: *mut c_void, path: *const c_char);
    pub fn playlist_shuffle(pl: *mut c_void);
    pub fn playlist_unshuffle(pl: *mut c_void);
    pub fn playlist_get_first(pl: *mut c_void) -> *mut c_void;
    pub fn playlist_get_last(pl: *mut c_void) -> *mut c_void;
    pub fn playlist_get_next(pl: *mut c_void, direction: c_int) -> *mut c_void;
    pub fn playlist_entry_get_rel(e: *mut c_void, direction: c_int) -> *mut c_void;
    pub fn playlist_get_first_in_next_playlist(pl: *mut c_void, direction: c_int) -> *mut c_void;
    pub fn playlist_get_first_in_same_playlist(
        entry: *mut c_void,
        current_playlist_path: *const c_char,
    ) -> *mut c_void;
    pub fn playlist_set_stream_flags(pl: *mut c_void, flags: c_int);
    pub fn playlist_transfer_entries_to(
        pl: *mut c_void,
        dst_index: c_int,
        source_pl: *mut c_void,
    ) -> i64;
    pub fn playlist_transfer_entries(pl: *mut c_void, source_pl: *mut c_void) -> i64;
    pub fn playlist_append_entries(pl: *mut c_void, source_pl: *mut c_void) -> i64;
    pub fn playlist_entry_to_index(pl: *mut c_void, e: *mut c_void) -> c_int;
    pub fn playlist_entry_count(pl: *mut c_void) -> c_int;
    pub fn playlist_entry_from_index(pl: *mut c_void, index: c_int) -> *mut c_void;
    pub fn playlist_set_current(pl: *mut c_void);

    // common/stats.c, and what it calls of options/m_option.c. A base is in
    // its `struct mpv_global`, and a context is opaque.
    pub fn stats_global_init(global: *mut c_void);
    pub fn stats_ctx_create(
        ta_parent: *mut c_void,
        global: *mut c_void,
        prefix: *const c_char,
    ) -> *mut c_void;
    pub fn stats_value(ctx: *mut c_void, name: *const c_char, val: f64);
    pub fn stats_size_value(ctx: *mut c_void, name: *const c_char, val: f64);
    pub fn stats_time_start(ctx: *mut c_void, name: *const c_char);
    pub fn stats_time_end(ctx: *mut c_void, name: *const c_char);
    pub fn stats_event(ctx: *mut c_void, name: *const c_char);
    pub fn stats_register_thread_cputime(ctx: *mut c_void, name: *const c_char);
    pub fn stats_unregister_thread(ctx: *mut c_void, name: *const c_char);
    pub fn format_file_size(size: i64) -> *mut c_char;

    // common/tags.c
    pub fn mp_tags_set_str(tags: *mut c_void, key: *const c_char, value: *const c_char);
    pub fn mp_tags_set_bstr(tags: *mut c_void, key: Bstr, value: Bstr);
    pub fn mp_tags_remove_str(tags: *mut c_void, key: *const c_char);
    pub fn mp_tags_remove_bstr(tags: *mut c_void, key: Bstr);
    pub fn mp_tags_get_str(tags: *mut c_void, key: *const c_char) -> *mut c_char;
    pub fn mp_tags_get_bstr(tags: *mut c_void, key: Bstr) -> *mut c_char;
    pub fn mp_tags_clear(tags: *mut c_void);
    pub fn mp_tags_dup(tparent: *mut c_void, tags: *mut c_void) -> *mut c_void;
    pub fn mp_tags_replace(dst: *mut c_void, src: *mut c_void);
    pub fn mp_tags_filtered(
        tparent: *mut c_void,
        tags: *mut c_void,
        list: *const *const c_char,
    ) -> *mut c_void;
    pub fn mp_tags_merge(tags: *mut c_void, src: *mut c_void);
    pub fn mp_tags_copy_from_av_dictionary(tags: *mut c_void, av_dict: *mut c_void);
    pub fn mp_tags_move_from_av_dictionary(tags: *mut c_void, av_dict_ptr: *mut *mut c_void);

    // libavutil
    pub fn av_gcd(a: i64, b: i64) -> i64;
    pub fn av_strerror(errnum: c_int, errbuf: *mut c_char, errbuf_size: usize) -> c_int;
    pub fn av_dict_set(
        pm: *mut *mut c_void,
        key: *const c_char,
        value: *const c_char,
        flags: c_int,
    ) -> c_int;
    pub fn av_dict_get(
        m: *const c_void,
        key: *const c_char,
        prev: *const AvDictionaryEntry,
        flags: c_int,
    ) -> *const AvDictionaryEntry;
    pub fn av_dict_free(m: *mut *mut c_void);

    // common-difftest/shim/common_shim.c
    pub fn dt_mp_snprintf_cat(
        str: *mut c_char,
        size: usize,
        format: *const c_char,
        ints: *const c_long,
        dbls: *const c_double,
    ) -> c_int;
    pub fn dt_mp_tprintf_buf(
        buf: *mut c_char,
        buf_size: usize,
        format: *const c_char,
        ints: *const c_long,
        dbls: *const c_double,
    ) -> *mut c_char;
    pub fn dt_tags_new() -> *mut c_void;
    pub fn dt_tags_push(tags: *mut c_void, key: *const c_char, value: *const c_char);

    // common-difftest/shim/static_codecs.c
    pub fn dt_add_new(to: *mut MpDecoderList, entry: *mut MpDecoderEntry, codec: *const c_char);
    pub fn dt_decoder_list_new() -> *mut MpDecoderList;

    // common-difftest/shim/static_common.c
    pub fn dt_mp_parse_escape(talloc_ctx: *mut c_void, dst: *mut Bstr, code: *mut Bstr) -> bool;

    // common-difftest/shim/msg_files.c, for common/msg.c
    pub fn dt_msg_files(log_file: *const c_char, dump_stats: *const c_char, count: c_int);

    // common-difftest/shim/static_msg.c, for common/msg.c
    pub fn dt_msg_trace(len: *mut usize) -> *mut u8;
    pub fn dt_msg_world(v: *const c_int);
    pub fn dt_msg_script(script: *const c_char);
    pub fn dt_msg_state();
    pub fn dt_msg_set_root(v: *const c_int);
    pub fn dt_mp_msg_init();
    pub fn dt_mp_msg_uninit();
    pub fn dt_mp_log_new(parent: c_int, name: *const c_char) -> c_int;
    pub fn dt_mp_msg_update_msglevels(
        v: *const c_int,
        levels: *const *const c_char,
        log_file: *const c_char,
        dump_stats: *const c_char,
    );
    pub fn dt_mp_msg(
        log: c_int,
        lev: c_int,
        format: *const c_char,
        ints: *const c_long,
        dbls: *const c_double,
    );
    pub fn dt_mp_msg_level(log: c_int) -> c_int;
    pub fn dt_mp_msg_test(log: c_int, lev: c_int) -> bool;
    pub fn dt_mp_msg_set_max_level(log: c_int, lev: c_int);
    pub fn dt_mp_msg_flush_status_line(log: c_int, clear: bool);
    pub fn dt_mp_msg_set_term_title(log: c_int, title: *const c_char);
    pub fn dt_mp_msg_has_status_line() -> bool;
    pub fn dt_mp_msg_has_log_file() -> bool;
    pub fn dt_mp_msg_force_stderr(v: bool);
    pub fn dt_mp_msg_set_early_logging(v: bool);
    pub fn dt_mp_msg_log_buffer_new(size: c_int, level: c_int, cb: c_int) -> c_int;
    pub fn dt_mp_msg_log_buffer_destroy(n: c_int);
    pub fn dt_mp_msg_log_buffer_resize(n: c_int, size: c_int);
    pub fn dt_mp_msg_log_buffer_set_silent(n: c_int, v: bool);
    pub fn dt_mp_msg_log_buffer_read(n: c_int);
    pub fn dt_match_mod(name: *const c_char, module: *const c_char) -> bool;
    pub fn dt_term_msg_fileno(lev: c_int) -> c_int;
    pub fn dt_term_msg_fp(lev: c_int) -> c_int;
    pub fn dt_is_status_output(lev: c_int) -> bool;
    pub fn dt_test_terminal_level(lev: c_int) -> bool;
    pub fn dt_mp_msg_sanitize(text: *mut Bstr, allow_sgr: bool);
    pub fn dt_utf8_tail_start(s: Bstr) -> usize;
    pub fn dt_mp_msg_find_level(s: *const c_char) -> c_int;
    pub fn dt_prepare_prefix(lev: c_int, term_lines: c_int);
    pub fn dt_set_term_color(c: c_int);
    pub fn dt_set_msg_color(lev: c_int);
    pub fn dt_pretty_print_module(prefix: *const c_char, lev: c_int);
    pub fn dt_append_terminal_line(
        log: c_int,
        lev: c_int,
        text: Bstr,
        before: Bstr,
        term_w: c_int,
    ) -> c_int;
    pub fn dt_write_term_msg(log: c_int, lev: c_int, text: Bstr);
    pub fn dt_update_loglevel(log: c_int, log_file: c_int);
    pub fn dt_dump_stats(lev: c_int, text: Bstr);
    pub fn dt_log_file_thread();
    pub fn dt_log_buffer_full(n: c_int) -> bool;
    pub fn dt_log_buffer_read(n: c_int);
    pub fn dt_check_new_path(
        opt: *const c_char,
        current: *const c_char,
        path: *mut *mut c_char,
    ) -> bool;
    pub fn dt_destroy_log(levels: c_int) -> c_int;
    pub fn dt_log_level_name(n: c_int) -> *const c_char;
    pub fn dt_mpv_log_level(n: c_int) -> c_int;
    // common-difftest/shim/static_playlist.c
    pub fn dt_playlist_update_indexes(pl: *mut c_void, start: c_int, end: c_int);
    pub fn dt_cmp_unshuffle(a: *mut c_void, b: *mut c_void) -> c_int;

    // common-difftest/shim/playlist_shim.c
    pub fn dt_world_new() -> *mut c_void;
    pub fn dt_world_free(w: *mut c_void);
    pub fn dt_world_add_entry(w: *mut c_void, e: *mut c_void);
    pub fn dt_world_add_list(w: *mut c_void, pl: *mut c_void);
    pub fn dt_world_entry(w: *mut c_void, n: c_int) -> *mut c_void;
    pub fn dt_world_list(w: *mut c_void, n: c_int) -> *mut c_void;
    pub fn dt_world_entry_number(w: *mut c_void, e: *const c_void) -> c_int;
    pub fn dt_world_raw_entry(
        w: *mut c_void,
        pl: *mut c_void,
        pl_index: c_int,
        id: u64,
        filename: *const c_char,
        playlist_path: *const c_char,
        title: *const c_char,
        original_index: c_int,
        reserved: c_int,
        stream_flags: c_int,
        bits: c_int,
    );
    pub fn dt_world_set_list(
        pl: *mut c_void,
        current: *mut c_void,
        bits: c_int,
        playlist_dir: *const c_char,
        id_alloc: u64,
    );
    pub fn dt_world_set_entries(w: *mut c_void, pl: *mut c_void, numbers: *const c_int);
    pub fn dt_playlist_new() -> *mut c_void;
    pub fn dt_world_dump(w: *mut c_void, len: *mut usize) -> *mut u8;
    pub fn dt_script_demuxer(kind: c_int, playlist: *mut c_void, filetype: *const c_char);
    pub fn dt_script_end() -> *mut c_void;
    pub fn dt_playlist_parse_file(
        file: *const c_char,
        cancel: *mut c_void,
        log: *mut c_void,
    ) -> *mut c_void;
    pub fn dt_fix_rand_seed(words: *const u64);
    pub fn dt_world_set_current(pl: *mut c_void, current: *mut c_void);
    pub fn dt_playlist_dies(
        op: c_int,
        pl: *mut c_void,
        source: *mut c_void,
        a: *mut c_void,
        b: *mut c_void,
        n: c_int,
    ) -> bool;

    // common-difftest/shim/qsort_shim.c
    pub fn dt_qsort(
        base: *mut usize,
        n: usize,
        table: *const c_int,
        kinds: usize,
        calls: *mut i64,
    ) -> usize;

    // common-difftest/shim/static_stats.c
    pub fn dt_stats_global_new(log: *mut c_void) -> *mut c_void;
    pub fn dt_stats_lock_expected(global: *mut c_void);
    pub fn dt_stats_set_base(global: *mut c_void, active: bool, last_time: i64);
    pub fn dt_stats_raw_entry(
        ctx: *mut c_void,
        name: *const c_char,
        val_type: c_int,
        val_d: f64,
        v: *const i64,
    );
    pub fn dt_stats_find_entry(ctx: *mut c_void, name: *const c_char) -> c_int;
    pub fn dt_stats_cmp_entry(a: *mut c_void, i: c_int, b: *mut c_void, j: c_int) -> c_int;
    pub fn dt_stats_static_value(ctx: *mut c_void, name: *const c_char, val: f64, val_type: c_int);
    pub fn dt_stats_register_thread(ctx: *mut c_void, name: *const c_char, val_type: c_int);
    pub fn dt_stats_add_stat(
        ctx: *mut c_void,
        index: c_int,
        count: c_int,
        suffix: *const c_char,
        num_val: f64,
        text: *mut c_char,
        len: *mut usize,
    ) -> *mut u8;
    pub fn dt_stats_query(global: *mut c_void, len: *mut usize) -> *mut u8;
    pub fn dt_stats_dump(
        global: *mut c_void,
        ctxs: *const *mut c_void,
        num: c_int,
        len: *mut usize,
    ) -> *mut u8;
    pub fn dt_thread_cpu_time_ns() -> i64;
    pub fn dt_stats_dies(
        op: c_int,
        global: *mut c_void,
        ctx: *mut c_void,
        name: *const c_char,
    ) -> bool;

    // common-difftest/shim/stats_shim.c
    pub fn dt_stats_script(answers: *const i64, num: usize);
    pub fn dt_stats_script_end() -> usize;

    // common-difftest/shim/msg_shim.c
    pub fn dt_msg_record();
    pub fn dt_msg_recorded(len: *mut usize) -> *mut u8;

    // common-difftest/shim/cdouble_shim.c
    pub fn dt_double_neg(a: c_double) -> c_double;
    pub fn dt_double_abs(a: c_double) -> c_double;
    pub fn dt_double_add(a: c_double, b: c_double) -> c_double;
    pub fn dt_double_sub(a: c_double, b: c_double) -> c_double;
    pub fn dt_double_mul(a: c_double, b: c_double) -> c_double;
    pub fn dt_double_div(a: c_double, b: c_double) -> c_double;
    pub fn dt_double_lt(a: c_double, b: c_double) -> bool;
    pub fn dt_double_from_i64(v: i64) -> c_double;
    pub fn dt_double_to_i64(a: c_double) -> i64;
    pub fn dt_double_lrint(a: c_double) -> i64;
    pub fn dt_double_floor(a: c_double) -> c_double;
    pub fn dt_float_to_double(a: c_float) -> c_double;
    pub fn dt_double_to_float(a: c_double) -> c_float;
}
