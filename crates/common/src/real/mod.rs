//! The host the program runs: [`RealHost`], which implements
//! [`crate::host::Host`] with the modules below.
//!
//! What Aeneas cannot take lives here: closures, `dyn` objects, values
//! behind a lock, thread-locals, threads and system calls.
//! `pilot/common-lean/translate.sh` excludes the module; the translated port
//! reaches it only through the trait.

pub mod av_log;
pub mod avlib;
pub mod avutil;
pub mod encode;
pub mod logger;
pub mod msg;
pub mod playlist;
pub mod recorder;
pub mod stats;

use rmpv_misc::cprintf::CArg;

use crate::av_log::AvLogState;
use crate::avutil::{AvDictionary, AvRational};
use crate::demux::{DemuxPacket, DemuxPacketPool};
use crate::encode_lavc::{EncodeLock, EncodeOpts, EncodePriv, Stream};
use crate::ffmpeg::{
    AvClass, AvCodec, AvCodecContext, AvCodecDescriptor, AvCodecParameters, AvFormatContext,
    AvFrame, AvIoContext, AvObject, AvOption, AvOutputFormat, AvPacket, AvStream,
};
use crate::global::MpvGlobal;
use crate::host::Host;
use crate::msg::MpLog;
use crate::playlist::{Cancel, Demuxer, DemuxerParams, Playlists};
use crate::stats::{MpMutex, MpThreadId};
use avlib::library;

/// The host of the program: each method calls the function of the same name
/// in a module of [`crate::real`].
#[derive(Debug, Default, Clone, Copy)]
pub struct RealHost;

impl Host for RealHost {
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        msg::mp_msg(log, lev, format, args);
    }

    fn av_strerror(&mut self, errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32 {
        avutil::av_strerror(errnum, errbuf, errbuf_size)
    }

    fn global_log(&mut self, global: MpvGlobal) -> MpLog {
        av_log::outside().global_log(global)
    }

    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog {
        av_log::outside().mp_log_new(parent, name)
    }

    fn talloc_free_log(&mut self, log: MpLog) {
        av_log::outside().talloc_free_log(log);
    }

    // The muxer of libavformat.

    fn avformat_alloc_context(&mut self) -> AvFormatContext {
        library().avformat_alloc_context()
    }

    fn avformat_free_context(&mut self, s: AvFormatContext) {
        library().avformat_free_context(s);
    }

    fn av_guess_format(
        &mut self,
        short_name: Option<&[u8]>,
        filename: &[u8],
    ) -> Option<AvOutputFormat> {
        library().av_guess_format(short_name, filename)
    }

    fn avformat_oformat(&mut self, s: AvFormatContext) -> Option<AvOutputFormat> {
        library().avformat_oformat(s)
    }

    fn avformat_set_oformat(&mut self, s: AvFormatContext, oformat: &AvOutputFormat) {
        library().avformat_set_oformat(s, oformat);
    }

    fn avformat_pb(&mut self, s: AvFormatContext) -> AvIoContext {
        library().avformat_pb(s)
    }

    fn avformat_set_metadata(&mut self, s: AvFormatContext, key: &[u8], value: &[u8]) {
        library().avformat_set_metadata(s, key, value);
    }

    fn avio_closep(&mut self, s: AvFormatContext) -> i32 {
        library().avio_closep(s)
    }

    fn avformat_new_stream(&mut self, s: AvFormatContext) -> AvStream {
        library().avformat_new_stream(s)
    }

    fn av_stream_index(&mut self, st: AvStream) -> i32 {
        library().av_stream_index(st)
    }

    fn av_stream_time_base(&mut self, st: AvStream) -> AvRational {
        library().av_stream_time_base(st)
    }

    fn av_stream_set_time_base(&mut self, st: AvStream, time_base: AvRational) {
        library().av_stream_set_time_base(st, time_base);
    }

    fn av_stream_codecpar_copy(&mut self, st: AvStream, src: &AvCodecParameters) -> i32 {
        library().av_stream_codecpar_copy(st, src)
    }

    fn avformat_write_header(
        &mut self,
        s: AvFormatContext,
        options: &mut Option<AvDictionary>,
    ) -> i32 {
        library().avformat_write_header(s, options)
    }

    fn av_write_trailer(&mut self, s: AvFormatContext) -> i32 {
        library().av_write_trailer(s)
    }

    fn av_interleaved_write_frame(&mut self, s: AvFormatContext, pkt: &mut AvPacket) -> i32 {
        library().av_interleaved_write_frame(s, pkt)
    }

    fn av_packet_alloc(&mut self) -> Option<AvPacket> {
        library().av_packet_alloc()
    }

    // common/encode_lavc.c

    fn encode_lock_init(&mut self, state: EncodePriv) -> EncodeLock {
        encode::encode_lock_init(state)
    }

    fn encode_lock(&mut self, lock: EncodeLock) -> EncodePriv {
        encode::encode_lock(lock)
    }

    fn encode_unlock(&mut self, lock: EncodeLock, state: EncodePriv) {
        encode::encode_unlock(lock, state);
    }

    fn encode_take(&mut self, lock: EncodeLock) -> EncodePriv {
        encode::encode_take(lock)
    }

    fn encode_put(&mut self, lock: EncodeLock, state: EncodePriv) {
        encode::encode_put(lock, state);
    }

    fn encode_lock_destroy(&mut self, lock: EncodeLock, state: EncodePriv) {
        encode::encode_lock_destroy(lock, state);
    }

    fn mp_get_encode_opts(&mut self, global: MpvGlobal) -> EncodeOpts {
        encode::mp_get_encode_opts(global)
    }

    fn mp_msg_force_stderr(&mut self, global: MpvGlobal, force_stderr: bool) {
        encode::mp_msg_force_stderr(global, force_stderr);
    }

    fn mp_time_sec(&mut self) -> u64 {
        encode::mp_time_sec()
    }

    fn stream_create(&mut self, url: &[u8], flags: i32, global: MpvGlobal) -> Stream {
        encode::stream_create(url, flags, global)
    }

    fn stream_read_complete(&mut self, s: Stream, max_size: i32) -> Option<Vec<u8>> {
        encode::stream_read_complete(s, max_size)
    }

    fn free_stream(&mut self, s: Stream) {
        encode::free_stream(s);
    }

    fn open_output_stream(&mut self, filename: &[u8], global: MpvGlobal) -> Stream {
        encode::open_output_stream(filename, global)
    }

    fn stream_write_buffer(&mut self, s: Stream, buf: &[u8]) -> i32 {
        encode::stream_write_buffer(s, buf)
    }

    fn av_strdup(&mut self, s: &[u8]) -> Option<Vec<u8>> {
        library().av_strdup(s)
    }

    fn avformat_url(&mut self, s: AvFormatContext) -> Vec<u8> {
        library().avformat_url(s)
    }

    fn avformat_set_url(&mut self, s: AvFormatContext, url: Vec<u8>) {
        library().avformat_set_url(s, url);
    }

    fn avformat_stream(&mut self, s: AvFormatContext, index: i32) -> AvStream {
        library().avformat_stream(s, index)
    }

    fn avio_open(&mut self, s: AvFormatContext, url: &[u8], flags: i32) -> i32 {
        library().avio_open(s, url, flags)
    }

    fn avio_size(&mut self, s: AvIoContext) -> i64 {
        library().avio_size(s)
    }

    fn av_stream_codec_type(&mut self, st: AvStream) -> i32 {
        library().av_stream_codec_type(st)
    }

    fn av_stream_set_sample_aspect_ratio(&mut self, st: AvStream, sample_aspect_ratio: AvRational) {
        library().av_stream_set_sample_aspect_ratio(st, sample_aspect_ratio);
    }

    fn av_muxer_iterate(&mut self, opaque: &mut u64) -> Option<AvOutputFormat> {
        library().av_muxer_iterate(opaque)
    }

    fn av_guess_codec(&mut self, fmt: &AvOutputFormat, filename: &[u8], r#type: i32) -> i32 {
        library().av_guess_codec(fmt, filename, r#type)
    }

    fn avcodec_find_encoder(&mut self, id: i32) -> Option<AvCodec> {
        library().avcodec_find_encoder(id)
    }

    fn avcodec_find_encoder_by_name(&mut self, name: &[u8]) -> Option<AvCodec> {
        library().avcodec_find_encoder_by_name(name)
    }

    fn avcodec_alloc_context3(&mut self, codec: &Option<AvCodec>) -> AvCodecContext {
        library().avcodec_alloc_context3(codec)
    }

    fn avcodec_free_context(&mut self, avctx: AvCodecContext) {
        library().avcodec_free_context(avctx);
    }

    fn av_free_avctx(&mut self, avctx: AvCodecContext) {
        library().av_free_avctx(avctx);
    }

    fn avcodec_is_open(&mut self, avctx: AvCodecContext) -> bool {
        library().avcodec_is_open(avctx)
    }

    fn avcodec_open2(&mut self, avctx: AvCodecContext, codec: &AvCodec) -> i32 {
        library().avcodec_open2(avctx, codec)
    }

    fn avcodec_parameters_from_context(
        &mut self,
        par: &mut AvCodecParameters,
        codec: AvCodecContext,
    ) -> i32 {
        library().avcodec_parameters_from_context(par, codec)
    }

    fn avcodec_send_frame(&mut self, avctx: AvCodecContext, frame: Option<AvFrame>) -> i32 {
        library().avcodec_send_frame(avctx, frame)
    }

    fn avcodec_receive_packet(&mut self, avctx: AvCodecContext, avpkt: &mut AvPacket) -> i32 {
        library().avcodec_receive_packet(avctx, avpkt)
    }

    fn avctx_flags(&mut self, avctx: AvCodecContext) -> i32 {
        library().avctx_flags(avctx)
    }

    fn avctx_set_flags(&mut self, avctx: AvCodecContext, flags: i32) {
        library().avctx_set_flags(avctx, flags);
    }

    fn avctx_set_stats_in(&mut self, avctx: AvCodecContext, stats_in: Vec<u8>) {
        library().avctx_set_stats_in(avctx, stats_in);
    }

    fn avctx_stats_out(&mut self, avctx: AvCodecContext) -> Option<Vec<u8>> {
        library().avctx_stats_out(avctx)
    }

    fn avctx_set_strict_std_compliance(
        &mut self,
        avctx: AvCodecContext,
        strict_std_compliance: i32,
    ) {
        library().avctx_set_strict_std_compliance(avctx, strict_std_compliance);
    }

    fn avctx_time_base(&mut self, avctx: AvCodecContext) -> AvRational {
        library().avctx_time_base(avctx)
    }

    // common/recorder.c

    fn demux_packet_pool_get(&mut self, global: MpvGlobal) -> DemuxPacketPool {
        recorder::demux_packet_pool_get(global)
    }

    fn demux_copy_packet(
        &mut self,
        pool: DemuxPacketPool,
        dp: &DemuxPacket,
    ) -> Option<DemuxPacket> {
        recorder::demux_copy_packet(pool, dp)
    }

    fn talloc_free_packet(&mut self, dp: &DemuxPacket) {
        recorder::talloc_free_packet(dp);
    }

    fn avio_open2(&mut self, s: AvFormatContext, url: &[u8], flags: i32) -> i32 {
        library().avio_open2(s, url, flags)
    }

    fn av_codec_get_id(&mut self, tags: u64, tag: u32) -> i32 {
        library().av_codec_get_id(tags, tag)
    }

    fn av_stream_set_codec_type(&mut self, st: AvStream, codec_type: i32) {
        library().av_stream_set_codec_type(st, codec_type);
    }

    fn av_stream_set_extradata(&mut self, st: AvStream, extradata: Vec<u8>, size: i32) {
        library().av_stream_set_extradata(st, extradata, size);
    }

    fn av_stream_set_metadata(&mut self, st: AvStream, key: &[u8], value: Option<&[u8]>) {
        library().av_stream_set_metadata(st, key, value);
    }

    fn av_packet_clone(&mut self, src: &AvPacket) -> Option<AvPacket> {
        library().av_packet_clone(src)
    }

    // common/av_common.c

    fn avcodec_parameters_alloc(&mut self) -> Option<AvCodecParameters> {
        library().avcodec_parameters_alloc()
    }

    fn avcodec_parameters_copy(
        &mut self,
        dst: &mut AvCodecParameters,
        src: &AvCodecParameters,
    ) -> i32 {
        library().avcodec_parameters_copy(dst, src)
    }

    fn avcodec_parameters_to_context(
        &mut self,
        codec: AvCodecContext,
        par: &AvCodecParameters,
    ) -> i32 {
        library().avcodec_parameters_to_context(codec, par)
    }

    fn av_mallocz(&mut self, size: usize) -> Option<Vec<u8>> {
        library().av_mallocz(size)
    }

    fn avctx_codec_type(&mut self, avctx: AvCodecContext) -> i32 {
        library().avctx_codec_type(avctx)
    }

    fn avctx_set_codec_type(&mut self, avctx: AvCodecContext, codec_type: i32) {
        library().avctx_set_codec_type(avctx, codec_type);
    }

    fn avctx_codec_id(&mut self, avctx: AvCodecContext) -> i32 {
        library().avctx_codec_id(avctx)
    }

    fn avctx_set_codec_id(&mut self, avctx: AvCodecContext, codec_id: i32) {
        library().avctx_set_codec_id(avctx, codec_id);
    }

    fn avctx_set_thread_count(&mut self, avctx: AvCodecContext, thread_count: i32) {
        library().avctx_set_thread_count(avctx, thread_count);
    }

    fn avctx_profile(&mut self, avctx: AvCodecContext) -> i32 {
        library().avctx_profile(avctx)
    }

    fn avctx_codec(&mut self, avctx: AvCodecContext) -> Option<AvCodec> {
        library().avctx_codec(avctx)
    }

    fn avctx_codec_descriptor(&mut self, avctx: AvCodecContext) -> Option<AvCodecDescriptor> {
        library().avctx_codec_descriptor(avctx)
    }

    fn av_packet_unref(&mut self, pkt: &mut AvPacket) {
        library().av_packet_unref(pkt);
    }

    fn av_packet_free(&mut self, pkt: &mut Option<AvPacket>) {
        library().av_packet_free(pkt);
    }

    fn av_cpu_count(&mut self) -> i32 {
        library().av_cpu_count()
    }

    fn av_codec_iterate(&mut self, opaque: &mut u64) -> Option<AvCodec> {
        library().av_codec_iterate(opaque)
    }

    fn av_demuxer_iterate(&mut self, opaque: &mut u64) -> Option<Vec<u8>> {
        library().av_demuxer_iterate(opaque)
    }

    fn avio_enum_protocols(&mut self, opaque: &mut u64, output: i32) -> Option<Vec<u8>> {
        library().avio_enum_protocols(opaque, output)
    }

    fn avcodec_descriptor_get(&mut self, id: i32) -> Option<AvCodecDescriptor> {
        library().avcodec_descriptor_get(id)
    }

    fn avcodec_descriptor_get_by_name(&mut self, name: &[u8]) -> Option<AvCodecDescriptor> {
        library().avcodec_descriptor_get_by_name(name)
    }

    fn avcodec_find_decoder(&mut self, id: i32) -> Option<AvCodec> {
        library().avcodec_find_decoder(id)
    }

    fn avcodec_find_decoder_by_name(&mut self, name: &[u8]) -> Option<AvCodec> {
        library().avcodec_find_decoder_by_name(name)
    }

    fn av_get_profile_name(&mut self, codec: &AvCodec, profile: i32) -> Option<Vec<u8>> {
        library().av_get_profile_name(codec, profile)
    }

    fn avcodec_profile_name(&mut self, codec_id: i32, profile: i32) -> Option<Vec<u8>> {
        library().avcodec_profile_name(codec_id, profile)
    }

    fn av_opt_next(&mut self, obj: AvObject, prev: u64) -> Option<AvOption> {
        library().av_opt_next(obj, prev)
    }

    fn av_opt_set(&mut self, obj: AvObject, name: &[u8], val: &[u8], search_flags: i32) -> i32 {
        library().av_opt_set(obj, name, val, search_flags)
    }

    // common/av_log.c

    fn av_log_lock(&mut self) -> AvLogState {
        av_log::lock()
    }

    fn av_log_unlock(&mut self, state: AvLogState) {
        av_log::unlock(state);
    }

    fn mp_msg_test(&mut self, log: MpLog, lev: i32) -> bool {
        av_log::outside().mp_msg_test(log, lev)
    }

    fn av_log_set_callback(&mut self, mpv: bool) {
        library().av_log_set_callback(mpv);
    }

    fn avformat_network_init(&mut self) -> i32 {
        library().avformat_network_init()
    }

    fn av_class(&mut self, obj: AvObject) -> Option<AvClass> {
        library().av_class(obj)
    }

    fn av_class_item_name(&mut self, obj: AvObject) -> Option<Vec<u8>> {
        library().av_class_item_name(obj)
    }

    fn avformat_has_iformat(&mut self, s: AvObject) -> bool {
        library().avformat_has_iformat(s)
    }

    fn vfprintf_stderr(&mut self, fmt: &[u8], vl: &[CArg<'_>]) {
        av_log::vfprintf_stderr(fmt, vl);
    }

    fn exit(&mut self, status: i32) {
        av_log::outside().exit(status);
    }

    fn avcodec_version(&mut self) -> u32 {
        library().avcodec_version()
    }

    fn avfilter_version(&mut self) -> u32 {
        library().avfilter_version()
    }

    fn avformat_version(&mut self) -> u32 {
        library().avformat_version()
    }

    fn avutil_version(&mut self) -> u32 {
        library().avutil_version()
    }

    fn swresample_version(&mut self) -> u32 {
        library().swresample_version()
    }

    fn swscale_version(&mut self) -> u32 {
        library().swscale_version()
    }

    fn av_version_info(&mut self) -> Vec<u8> {
        library().av_version_info()
    }

    // common/playlist.c

    fn mp_get_user_path(&mut self, global: MpvGlobal, path: &[u8]) -> Vec<u8> {
        playlist::mp_get_user_path(global, path)
    }

    fn demux_open_url(
        &mut self,
        w: &mut Playlists,
        url: &[u8],
        params: &DemuxerParams,
        cancel: Cancel,
        global: MpvGlobal,
    ) -> Option<Demuxer> {
        playlist::demux_open_url(w, url, params, cancel, global)
    }

    fn demux_free(&mut self, w: &mut Playlists, demuxer: Demuxer) {
        playlist::demux_free(w, &demuxer);
    }

    // common/stats.c

    fn mp_mutex_init(&mut self) -> MpMutex {
        stats::mp_mutex_init()
    }

    fn mp_mutex_destroy(&mut self, mutex: MpMutex) {
        stats::mp_mutex_destroy(mutex);
    }

    fn mp_mutex_lock(&mut self, mutex: MpMutex) {
        stats::mp_mutex_lock(mutex);
    }

    fn mp_mutex_unlock(&mut self, mutex: MpMutex) {
        stats::mp_mutex_unlock(mutex);
    }

    fn mp_time_ns(&mut self) -> i64 {
        rmpv_misc::threads::mp_time_ns()
    }

    fn mp_thread_current_id(&mut self) -> MpThreadId {
        stats::mp_thread_current_id()
    }

    fn mp_thread_cpu_time_ns(&mut self, thread: MpThreadId) -> i64 {
        stats::mp_thread_cpu_time_ns(thread)
    }
}
