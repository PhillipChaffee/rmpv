//! The host of the tests, which gives the answers that a test scripts.
//!
//! It notes each call among the messages of `rmpv_common::real::msg`, as the
//! C's side does in `shim/playlist_shim.c` and `shim/stats_shim.c`.

use prelude::*;
use rmpv_common::playlist::playlist_entry_count;
use rmpv_common::real::RealHost;
use rmpv_common::real::msg::mp_msg;

/// The types in the signatures of [`Host`].
pub(crate) mod prelude {
    pub(crate) use rmpv_common::av_log::AvLogState;
    pub(crate) use rmpv_common::avutil::{AvDictionary, AvRational};
    pub(crate) use rmpv_common::demux::{DemuxPacket, DemuxPacketPool};
    pub(crate) use rmpv_common::encode_lavc::{EncodeLock, EncodeOpts, EncodePriv, Stream};
    pub(crate) use rmpv_common::ffmpeg::{
        AvClass, AvCodec, AvCodecContext, AvCodecDescriptor, AvCodecParameters, AvFormatContext,
        AvFrame, AvIoContext, AvObject, AvOption, AvOutputFormat, AvPacket, AvStream,
    };
    pub(crate) use rmpv_common::global::MpvGlobal;
    pub(crate) use rmpv_common::host::Host;
    pub(crate) use rmpv_common::msg::MpLog;
    pub(crate) use rmpv_common::playlist::{Cancel, Demuxer, DemuxerParams, Playlists};
    pub(crate) use rmpv_common::stats::{MpMutex, MpThreadId};
    pub(crate) use rmpv_misc::cprintf::CArg;
}

/// Methods of [`Host`] that go to the one of the program. The macros below are
/// those of one file each, for a host of a test that is not about that file.
macro_rules! real_host {
    ($(fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
        $(fn $name(&mut self, $($arg: $ty),*) $(-> $ret)? {
            rmpv_common::real::RealHost.$name($($arg),*)
        })*
    };
}
pub(crate) use real_host;

/// The calls of `common/av_common.c` into `FFmpeg`.
macro_rules! real_av_common {
    () => {
        $crate::host::real_host! {
            fn av_strerror(errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32;
            fn avcodec_parameters_alloc() -> Option<AvCodecParameters>;
            fn avcodec_parameters_copy(dst: &mut AvCodecParameters, src: &AvCodecParameters) -> i32;
            fn avcodec_parameters_to_context(codec: AvCodecContext, par: &AvCodecParameters) -> i32;
            fn av_mallocz(size: usize) -> Option<Vec<u8>>;
            fn avctx_codec_type(avctx: AvCodecContext) -> i32;
            fn avctx_set_codec_type(avctx: AvCodecContext, codec_type: i32);
            fn avctx_codec_id(avctx: AvCodecContext) -> i32;
            fn avctx_set_codec_id(avctx: AvCodecContext, codec_id: i32);
            fn avctx_set_thread_count(avctx: AvCodecContext, thread_count: i32);
            fn avctx_profile(avctx: AvCodecContext) -> i32;
            fn avctx_codec(avctx: AvCodecContext) -> Option<AvCodec>;
            fn avctx_codec_descriptor(avctx: AvCodecContext) -> Option<AvCodecDescriptor>;
            fn av_packet_unref(pkt: &mut AvPacket);
            fn av_packet_free(pkt: &mut Option<AvPacket>);
            fn av_cpu_count() -> i32;
            fn av_codec_iterate(opaque: &mut u64) -> Option<AvCodec>;
            fn av_demuxer_iterate(opaque: &mut u64) -> Option<Vec<u8>>;
            fn avio_enum_protocols(opaque: &mut u64, output: i32) -> Option<Vec<u8>>;
            fn avcodec_descriptor_get(id: i32) -> Option<AvCodecDescriptor>;
            fn avcodec_descriptor_get_by_name(name: &[u8]) -> Option<AvCodecDescriptor>;
            fn avcodec_find_decoder(id: i32) -> Option<AvCodec>;
            fn avcodec_find_decoder_by_name(name: &[u8]) -> Option<AvCodec>;
            fn av_get_profile_name(codec: &AvCodec, profile: i32) -> Option<Vec<u8>>;
            fn avcodec_profile_name(codec_id: i32, profile: i32) -> Option<Vec<u8>>;
            fn av_opt_next(obj: AvObject, prev: u64) -> Option<AvOption>;
            fn av_opt_set(obj: AvObject, name: &[u8], val: &[u8], search_flags: i32) -> i32;
        }
    };
}
pub(crate) use real_av_common;

/// The calls of `common/av_log.c`.
macro_rules! real_av_log {
    () => {
        $crate::host::real_host! {
            fn av_log_lock() -> AvLogState;
            fn av_log_unlock(state: AvLogState);
            fn av_log_set_callback(mpv: bool);
            fn avformat_network_init() -> i32;
            fn av_class(obj: AvObject) -> Option<AvClass>;
            fn av_class_item_name(obj: AvObject) -> Option<Vec<u8>>;
            fn avformat_has_iformat(s: AvObject) -> bool;
            fn avcodec_version() -> u32;
            fn avfilter_version() -> u32;
            fn avformat_version() -> u32;
            fn avutil_version() -> u32;
            fn swresample_version() -> u32;
            fn swscale_version() -> u32;
            fn av_version_info() -> Vec<u8>;
        }
    };
}
pub(crate) use real_av_log;

/// The calls of `common/av_log.c` that are not for `FFmpeg`.
macro_rules! real_av_log_outside {
    () => {
        $crate::host::real_host! {
            fn mp_msg_test(log: MpLog, lev: i32) -> bool;
            fn vfprintf_stderr(fmt: &[u8], vl: &[CArg<'_>]);
            fn exit(status: i32);
        }
    };
}
pub(crate) use real_av_log_outside;

/// The calls of `common/encode_lavc.c` and `common/recorder.c` into `FFmpeg`.
macro_rules! real_muxer {
    () => {
        $crate::host::real_host! {
            fn avformat_alloc_context() -> AvFormatContext;
            fn avformat_free_context(s: AvFormatContext);
            fn av_guess_format(short_name: Option<&[u8]>, filename: &[u8]) -> Option<AvOutputFormat>;
            fn avformat_oformat(s: AvFormatContext) -> Option<AvOutputFormat>;
            fn avformat_set_oformat(s: AvFormatContext, oformat: &AvOutputFormat);
            fn avformat_pb(s: AvFormatContext) -> AvIoContext;
            fn avformat_set_metadata(s: AvFormatContext, key: &[u8], value: &[u8]);
            fn avio_closep(s: AvFormatContext) -> i32;
            fn avformat_new_stream(s: AvFormatContext) -> AvStream;
            fn av_stream_index(st: AvStream) -> i32;
            fn av_stream_time_base(st: AvStream) -> AvRational;
            fn av_stream_set_time_base(st: AvStream, time_base: AvRational);
            fn av_stream_codecpar_copy(st: AvStream, src: &AvCodecParameters) -> i32;
            fn avformat_write_header(s: AvFormatContext, options: &mut Option<AvDictionary>) -> i32;
            fn av_write_trailer(s: AvFormatContext) -> i32;
            fn av_interleaved_write_frame(s: AvFormatContext, pkt: &mut AvPacket) -> i32;
            fn av_packet_alloc() -> Option<AvPacket>;
            fn av_strdup(s: &[u8]) -> Option<Vec<u8>>;
            fn avformat_url(s: AvFormatContext) -> Vec<u8>;
            fn avformat_set_url(s: AvFormatContext, url: Vec<u8>);
            fn avformat_stream(s: AvFormatContext, index: i32) -> AvStream;
            fn avio_open(s: AvFormatContext, url: &[u8], flags: i32) -> i32;
            fn avio_size(s: AvIoContext) -> i64;
            fn av_stream_codec_type(st: AvStream) -> i32;
            fn av_stream_set_sample_aspect_ratio(st: AvStream, sample_aspect_ratio: AvRational);
            fn av_muxer_iterate(opaque: &mut u64) -> Option<AvOutputFormat>;
            fn av_guess_codec(fmt: &AvOutputFormat, filename: &[u8], r#type: i32) -> i32;
            fn avcodec_find_encoder(id: i32) -> Option<AvCodec>;
            fn avcodec_find_encoder_by_name(name: &[u8]) -> Option<AvCodec>;
            fn avcodec_alloc_context3(codec: &Option<AvCodec>) -> AvCodecContext;
            fn avcodec_free_context(avctx: AvCodecContext);
            fn av_free_avctx(avctx: AvCodecContext);
            fn avcodec_is_open(avctx: AvCodecContext) -> bool;
            fn avcodec_open2(avctx: AvCodecContext, codec: &AvCodec) -> i32;
            fn avcodec_parameters_from_context(par: &mut AvCodecParameters, codec: AvCodecContext) -> i32;
            fn avcodec_send_frame(avctx: AvCodecContext, frame: Option<AvFrame>) -> i32;
            fn avcodec_receive_packet(avctx: AvCodecContext, avpkt: &mut AvPacket) -> i32;
            fn avctx_flags(avctx: AvCodecContext) -> i32;
            fn avctx_set_flags(avctx: AvCodecContext, flags: i32);
            fn avctx_set_stats_in(avctx: AvCodecContext, stats_in: Vec<u8>);
            fn avctx_stats_out(avctx: AvCodecContext) -> Option<Vec<u8>>;
            fn avctx_set_strict_std_compliance(avctx: AvCodecContext, strict_std_compliance: i32);
            fn avctx_time_base(avctx: AvCodecContext) -> AvRational;
            fn avio_open2(s: AvFormatContext, url: &[u8], flags: i32) -> i32;
            fn av_codec_get_id(tags: u64, tag: u32) -> i32;
            fn av_stream_set_codec_type(st: AvStream, codec_type: i32);
            fn av_stream_set_extradata(st: AvStream, extradata: Vec<u8>, size: i32);
            fn av_stream_set_metadata(st: AvStream, key: &[u8], value: Option<&[u8]>);
            fn av_packet_clone(src: &AvPacket) -> Option<AvPacket>;
        }
    };
}
pub(crate) use real_muxer;

/// The other calls of these two files.
macro_rules! real_muxer_outside {
    () => {
        $crate::host::real_host! {
            fn encode_lock_init(state: EncodePriv) -> EncodeLock;
            fn encode_lock(lock: EncodeLock) -> EncodePriv;
            fn encode_unlock(lock: EncodeLock, state: EncodePriv);
            fn encode_take(lock: EncodeLock) -> EncodePriv;
            fn encode_put(lock: EncodeLock, state: EncodePriv);
            fn encode_lock_destroy(lock: EncodeLock, state: EncodePriv);
            fn mp_get_encode_opts(global: MpvGlobal) -> EncodeOpts;
            fn mp_msg_force_stderr(global: MpvGlobal, force_stderr: bool);
            fn mp_time_sec() -> u64;
            fn stream_create(url: &[u8], flags: i32, global: MpvGlobal) -> Stream;
            fn stream_read_complete(s: Stream, max_size: i32) -> Option<Vec<u8>>;
            fn free_stream(s: Stream);
            fn open_output_stream(filename: &[u8], global: MpvGlobal) -> Stream;
            fn stream_write_buffer(s: Stream, buf: &[u8]) -> i32;
            fn demux_packet_pool_get(global: MpvGlobal) -> DemuxPacketPool;
            fn demux_copy_packet(pool: DemuxPacketPool, dp: &DemuxPacket) -> Option<DemuxPacket>;
            fn talloc_free_packet(dp: &DemuxPacket);
        }
    };
}
pub(crate) use real_muxer_outside;

/// The calls of `common/playlist.c` into `demux/`.
macro_rules! real_demuxer {
    () => {
        $crate::host::real_host! {
            fn demux_open_url(
                w: &mut Playlists,
                url: &[u8],
                params: &DemuxerParams,
                cancel: Cancel,
                global: MpvGlobal
            ) -> Option<Demuxer>;
            fn demux_free(w: &mut Playlists, demuxer: Demuxer);
        }
    };
}
pub(crate) use real_demuxer;

/// The calls of `common/stats.c`.
macro_rules! real_stats {
    () => {
        $crate::host::real_host! {
            fn mp_mutex_init() -> MpMutex;
            fn mp_mutex_destroy(mutex: MpMutex);
            fn mp_mutex_lock(mutex: MpMutex);
            fn mp_mutex_unlock(mutex: MpMutex);
            fn mp_time_ns() -> i64;
            fn mp_thread_current_id() -> MpThreadId;
            fn mp_thread_cpu_time_ns(thread: MpThreadId) -> i64;
        }
    };
}
pub(crate) use real_stats;

/// The scripted host.
#[derive(Debug, Default)]
pub struct ScriptHost {
    /// The number of the log that `mp_log_new` returns.
    pub log: u64,
    /// What `demux_open_url` finds.
    pub demuxer: Option<Demuxer>,
    /// The answers of the clocks and of `mp_thread_current_id`, last one
    /// first.
    pub answers: Vec<i64>,
}

/// Notes a call, as the macro `EVENT` of the shims does.
fn event(text: &str) {
    mp_msg(
        MpLog { id: 0 },
        -1,
        b"%s",
        &[CArg::Str(Some(text.as_bytes()))],
    );
}

/// `s` in an [`event`], whose text has no byte outside ASCII.
fn ascii(s: &[u8]) -> &str {
    std::str::from_utf8(s).unwrap()
}

impl Host for ScriptHost {
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        mp_msg(log, lev, format, args);
    }

    real_av_common!();
    real_av_log!();
    real_av_log_outside!();
    real_muxer!();
    real_muxer_outside!();

    // common/playlist.c
    fn global_log(&mut self, global: MpvGlobal) -> MpLog {
        MpLog { id: global.id }
    }

    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog {
        event(&format!("mp_log_new(1, {}, {})", parent.id, ascii(name)));
        MpLog { id: self.log }
    }

    fn talloc_free_log(&mut self, log: MpLog) {
        event(&format!("talloc_free({})", i32::from(log.id == self.log)));
    }

    fn mp_get_user_path(&mut self, global: MpvGlobal, path: &[u8]) -> Vec<u8> {
        let path = ascii(path);
        event(&format!("mp_get_user_path({}, {path})", global.id));
        format!("user:{path}").into_bytes()
    }

    fn demux_open_url(
        &mut self,
        _w: &mut Playlists,
        url: &[u8],
        params: &DemuxerParams,
        cancel: Cancel,
        global: MpvGlobal,
    ) -> Option<Demuxer> {
        event(&format!(
            "demux_open_url({}, {}, {}, 0, {}, {})",
            ascii(url),
            ascii(&params.force_format),
            params.stream_flags,
            cancel.ptr.unwrap_or_default(),
            global.id
        ));
        self.demuxer.take()
    }

    fn demux_free(&mut self, w: &mut Playlists, demuxer: Demuxer) {
        let count = demuxer
            .playlist
            .map_or(-1, |pl| playlist_entry_count(w, pl));
        event(&format!("demux_free({count})"));
        RealHost.demux_free(w, demuxer);
    }

    // common/stats.c
    fn mp_mutex_init(&mut self) -> MpMutex {
        event("mp_mutex_init");
        MpMutex { id: 1 }
    }

    fn mp_mutex_destroy(&mut self, mutex: MpMutex) {
        event(&format!("mp_mutex_destroy({})", mutex.id));
    }

    fn mp_mutex_lock(&mut self, mutex: MpMutex) {
        event(&format!("mp_mutex_lock({})", mutex.id));
    }

    fn mp_mutex_unlock(&mut self, mutex: MpMutex) {
        event(&format!("mp_mutex_unlock({})", mutex.id));
    }

    fn mp_time_ns(&mut self) -> i64 {
        event("mp_time_ns");
        self.answers.pop().unwrap()
    }

    fn mp_thread_current_id(&mut self) -> MpThreadId {
        event("mp_thread_current_id");
        MpThreadId {
            id: self.answers.pop().unwrap() as u64,
        }
    }

    fn mp_thread_cpu_time_ns(&mut self, thread: MpThreadId) -> i64 {
        event(&format!("mp_thread_cpu_time_ns({})", thread.id));
        self.answers.pop().unwrap().max(-1)
    }
}
