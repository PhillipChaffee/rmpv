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
pub mod logger;
pub mod msg;
pub mod playlist;
pub mod stats;

use rmpv_misc::cprintf::CArg;

use crate::av_log::AvLogState;
use crate::ffmpeg::{
    AvClass, AvCodec, AvCodecContext, AvCodecDescriptor, AvCodecParameters, AvObject, AvOption,
    AvPacket,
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
