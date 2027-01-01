//! The libraries of `FFmpeg` behind [`super::RealHost`].
//!
//! They are an [`AvLib`] that the embedding program installs with
//! [`install`]. The crate has no `unsafe` code, so it cannot call the C
//! libraries itself.
//!
//! Aeneas takes no `dyn` type; the module is part of [`super`], which the
//! translation leaves out.

use std::sync::{Arc, PoisonError, RwLock};

use crate::avutil::{AvDictionary, AvRational};
use crate::ffmpeg::{
    AV_CODEC_ID_NONE, AVERROR_ENCODER_NOT_FOUND, AVERROR_MUXER_NOT_FOUND, AVERROR_OPTION_NOT_FOUND,
    AVERROR_PROTOCOL_NOT_FOUND, AVMEDIA_TYPE_UNKNOWN, AvClass, AvCodec, AvCodecContext,
    AvCodecDescriptor, AvCodecParameters, AvFormatContext, AvFrame, AvIoContext, AvObject,
    AvOption, AvOutputFormat, AvPacket, AvStream, FFMPEG_VERSION, LIBAVCODEC_VERSION_INT,
    LIBAVFILTER_VERSION_INT, LIBAVFORMAT_VERSION_INT, LIBAVUTIL_VERSION_INT,
    LIBSWRESAMPLE_VERSION_INT, LIBSWSCALE_VERSION_INT, av_codec_parameters_new, av_packet_new,
};

/// The `FFmpeg` libraries. Each method is the call of the same name in
/// [`crate::host::Host`], which documents it.
///
/// The bodies given here are those of a library that has no codec, format,
/// protocol or option: [`NoLibrary`].
pub trait AvLib: Send + Sync {
    /// See [`crate::host::Host::avcodec_parameters_alloc`].
    fn avcodec_parameters_alloc(&self) -> Option<AvCodecParameters> {
        Some(av_codec_parameters_new())
    }
    /// See [`crate::host::Host::avcodec_parameters_copy`].
    fn avcodec_parameters_copy(&self, dst: &mut AvCodecParameters, src: &AvCodecParameters) -> i32 {
        *dst = src.clone();
        0
    }
    /// See [`crate::host::Host::avcodec_parameters_to_context`].
    fn avcodec_parameters_to_context(
        &self,
        _codec: AvCodecContext,
        _par: &AvCodecParameters,
    ) -> i32 {
        0
    }
    /// See [`crate::host::Host::av_mallocz`].
    fn av_mallocz(&self, size: usize) -> Option<Vec<u8>> {
        Some(vec![0; size])
    }
    /// See [`crate::host::Host::avctx_codec_type`].
    fn avctx_codec_type(&self, _avctx: AvCodecContext) -> i32 {
        AVMEDIA_TYPE_UNKNOWN
    }
    /// See [`crate::host::Host::avctx_set_codec_type`].
    fn avctx_set_codec_type(&self, _avctx: AvCodecContext, _codec_type: i32) {}
    /// See [`crate::host::Host::avctx_codec_id`].
    fn avctx_codec_id(&self, _avctx: AvCodecContext) -> i32 {
        AV_CODEC_ID_NONE
    }
    /// See [`crate::host::Host::avctx_set_codec_id`].
    fn avctx_set_codec_id(&self, _avctx: AvCodecContext, _codec_id: i32) {}
    /// See [`crate::host::Host::avctx_set_thread_count`].
    fn avctx_set_thread_count(&self, _avctx: AvCodecContext, _thread_count: i32) {}
    /// See [`crate::host::Host::avctx_profile`].
    fn avctx_profile(&self, _avctx: AvCodecContext) -> i32 {
        -99
    }
    /// See [`crate::host::Host::avctx_codec`].
    fn avctx_codec(&self, _avctx: AvCodecContext) -> Option<AvCodec> {
        None
    }
    /// See [`crate::host::Host::avctx_codec_descriptor`].
    fn avctx_codec_descriptor(&self, _avctx: AvCodecContext) -> Option<AvCodecDescriptor> {
        None
    }
    /// See [`crate::host::Host::av_packet_unref`].
    fn av_packet_unref(&self, pkt: &mut AvPacket) {
        *pkt = av_packet_new();
    }
    /// See [`crate::host::Host::av_packet_free`].
    fn av_packet_free(&self, pkt: &mut Option<AvPacket>) {
        *pkt = None;
    }
    /// See [`crate::host::Host::av_cpu_count`].
    fn av_cpu_count(&self) -> i32 {
        std::thread::available_parallelism()
            .map_or(1, |n| i32::try_from(n.get()).unwrap_or(i32::MAX))
    }
    /// See [`crate::host::Host::av_codec_iterate`].
    fn av_codec_iterate(&self, _opaque: &mut u64) -> Option<AvCodec> {
        None
    }
    /// See [`crate::host::Host::av_demuxer_iterate`].
    fn av_demuxer_iterate(&self, _opaque: &mut u64) -> Option<Vec<u8>> {
        None
    }
    /// See [`crate::host::Host::avio_enum_protocols`].
    fn avio_enum_protocols(&self, _opaque: &mut u64, _output: i32) -> Option<Vec<u8>> {
        None
    }
    /// See [`crate::host::Host::avcodec_descriptor_get`].
    fn avcodec_descriptor_get(&self, _id: i32) -> Option<AvCodecDescriptor> {
        None
    }
    /// See [`crate::host::Host::avcodec_descriptor_get_by_name`].
    fn avcodec_descriptor_get_by_name(&self, _name: &[u8]) -> Option<AvCodecDescriptor> {
        None
    }
    /// See [`crate::host::Host::avcodec_find_decoder`].
    fn avcodec_find_decoder(&self, _id: i32) -> Option<AvCodec> {
        None
    }
    /// See [`crate::host::Host::avcodec_find_decoder_by_name`].
    fn avcodec_find_decoder_by_name(&self, _name: &[u8]) -> Option<AvCodec> {
        None
    }
    /// See [`crate::host::Host::av_get_profile_name`].
    fn av_get_profile_name(&self, _codec: &AvCodec, _profile: i32) -> Option<Vec<u8>> {
        None
    }
    /// See [`crate::host::Host::avcodec_profile_name`].
    fn avcodec_profile_name(&self, _codec_id: i32, _profile: i32) -> Option<Vec<u8>> {
        None
    }
    /// See [`crate::host::Host::av_opt_next`].
    fn av_opt_next(&self, _obj: AvObject, _prev: u64) -> Option<AvOption> {
        None
    }
    /// See [`crate::host::Host::av_opt_set`].
    fn av_opt_set(&self, _obj: AvObject, _name: &[u8], _val: &[u8], _search_flags: i32) -> i32 {
        AVERROR_OPTION_NOT_FOUND
    }
    /// See [`crate::host::Host::avformat_alloc_context`].
    fn avformat_alloc_context(&self) -> AvFormatContext {
        AvFormatContext { id: 1 }
    }
    /// See [`crate::host::Host::avformat_free_context`].
    fn avformat_free_context(&self, _s: AvFormatContext) {}
    /// See [`crate::host::Host::av_guess_format`].
    fn av_guess_format(
        &self,
        _short_name: Option<&[u8]>,
        _filename: &[u8],
    ) -> Option<AvOutputFormat> {
        None
    }
    /// See [`crate::host::Host::avformat_oformat`].
    fn avformat_oformat(&self, _s: AvFormatContext) -> Option<AvOutputFormat> {
        None
    }
    /// See [`crate::host::Host::avformat_set_oformat`].
    fn avformat_set_oformat(&self, _s: AvFormatContext, _oformat: &AvOutputFormat) {}
    /// See [`crate::host::Host::avformat_pb`].
    fn avformat_pb(&self, _s: AvFormatContext) -> AvIoContext {
        AvIoContext { id: 0 }
    }
    /// See [`crate::host::Host::avformat_set_metadata`].
    fn avformat_set_metadata(&self, _s: AvFormatContext, _key: &[u8], _value: &[u8]) {}
    /// See [`crate::host::Host::avio_closep`].
    fn avio_closep(&self, _s: AvFormatContext) -> i32 {
        0
    }
    /// See [`crate::host::Host::avformat_new_stream`].
    fn avformat_new_stream(&self, _s: AvFormatContext) -> AvStream {
        AvStream { id: 1 }
    }
    /// See [`crate::host::Host::av_stream_index`].
    fn av_stream_index(&self, _st: AvStream) -> i32 {
        0
    }
    /// See [`crate::host::Host::av_stream_time_base`].
    fn av_stream_time_base(&self, _st: AvStream) -> AvRational {
        AvRational { num: 0, den: 1 }
    }
    /// See [`crate::host::Host::av_stream_set_time_base`].
    fn av_stream_set_time_base(&self, _st: AvStream, _time_base: AvRational) {}
    /// See [`crate::host::Host::av_stream_codecpar_copy`].
    fn av_stream_codecpar_copy(&self, _st: AvStream, _src: &AvCodecParameters) -> i32 {
        0
    }
    /// See [`crate::host::Host::avformat_write_header`].
    fn avformat_write_header(
        &self,
        _s: AvFormatContext,
        _options: &mut Option<AvDictionary>,
    ) -> i32 {
        AVERROR_MUXER_NOT_FOUND
    }
    /// See [`crate::host::Host::av_write_trailer`].
    fn av_write_trailer(&self, _s: AvFormatContext) -> i32 {
        AVERROR_MUXER_NOT_FOUND
    }
    /// See [`crate::host::Host::av_interleaved_write_frame`].
    fn av_interleaved_write_frame(&self, _s: AvFormatContext, _pkt: &mut AvPacket) -> i32 {
        AVERROR_MUXER_NOT_FOUND
    }
    /// See [`crate::host::Host::av_packet_alloc`].
    fn av_packet_alloc(&self) -> Option<AvPacket> {
        Some(av_packet_new())
    }
    /// See [`crate::host::Host::av_strdup`].
    fn av_strdup(&self, s: &[u8]) -> Option<Vec<u8>> {
        Some(s.to_vec())
    }
    /// See [`crate::host::Host::avformat_url`].
    fn avformat_url(&self, _s: AvFormatContext) -> Vec<u8> {
        Vec::new()
    }
    /// See [`crate::host::Host::avformat_set_url`].
    fn avformat_set_url(&self, _s: AvFormatContext, _url: Vec<u8>) {}
    /// See [`crate::host::Host::avformat_stream`].
    fn avformat_stream(&self, _s: AvFormatContext, _index: i32) -> AvStream {
        AvStream { id: 1 }
    }
    /// See [`crate::host::Host::avio_open`].
    fn avio_open(&self, _s: AvFormatContext, _url: &[u8], _flags: i32) -> i32 {
        AVERROR_PROTOCOL_NOT_FOUND
    }
    /// See [`crate::host::Host::avio_size`].
    fn avio_size(&self, _s: AvIoContext) -> i64 {
        0
    }
    /// See [`crate::host::Host::av_stream_codec_type`].
    fn av_stream_codec_type(&self, _st: AvStream) -> i32 {
        AVMEDIA_TYPE_UNKNOWN
    }
    /// See [`crate::host::Host::av_stream_set_sample_aspect_ratio`].
    fn av_stream_set_sample_aspect_ratio(&self, _st: AvStream, _sample_aspect_ratio: AvRational) {}
    /// See [`crate::host::Host::av_muxer_iterate`].
    fn av_muxer_iterate(&self, _opaque: &mut u64) -> Option<AvOutputFormat> {
        None
    }
    /// See [`crate::host::Host::av_guess_codec`].
    fn av_guess_codec(&self, _fmt: &AvOutputFormat, _filename: &[u8], _type: i32) -> i32 {
        AV_CODEC_ID_NONE
    }
    /// See [`crate::host::Host::avcodec_find_encoder`].
    fn avcodec_find_encoder(&self, _id: i32) -> Option<AvCodec> {
        None
    }
    /// See [`crate::host::Host::avcodec_find_encoder_by_name`].
    fn avcodec_find_encoder_by_name(&self, _name: &[u8]) -> Option<AvCodec> {
        None
    }
    /// See [`crate::host::Host::avcodec_alloc_context3`].
    fn avcodec_alloc_context3(&self, _codec: &Option<AvCodec>) -> AvCodecContext {
        AvCodecContext { id: 1 }
    }
    /// See [`crate::host::Host::avcodec_free_context`].
    fn avcodec_free_context(&self, _avctx: AvCodecContext) {}
    /// See [`crate::host::Host::av_free_avctx`].
    fn av_free_avctx(&self, _avctx: AvCodecContext) {}
    /// See [`crate::host::Host::avcodec_is_open`].
    fn avcodec_is_open(&self, _avctx: AvCodecContext) -> bool {
        false
    }
    /// See [`crate::host::Host::avcodec_open2`].
    fn avcodec_open2(&self, _avctx: AvCodecContext, _codec: &AvCodec) -> i32 {
        AVERROR_ENCODER_NOT_FOUND
    }
    /// See [`crate::host::Host::avcodec_parameters_from_context`].
    fn avcodec_parameters_from_context(
        &self,
        _par: &mut AvCodecParameters,
        _codec: AvCodecContext,
    ) -> i32 {
        0
    }
    /// See [`crate::host::Host::avcodec_send_frame`].
    fn avcodec_send_frame(&self, _avctx: AvCodecContext, _frame: Option<AvFrame>) -> i32 {
        AVERROR_ENCODER_NOT_FOUND
    }
    /// See [`crate::host::Host::avcodec_receive_packet`].
    fn avcodec_receive_packet(&self, _avctx: AvCodecContext, _avpkt: &mut AvPacket) -> i32 {
        AVERROR_ENCODER_NOT_FOUND
    }
    /// See [`crate::host::Host::avctx_flags`].
    fn avctx_flags(&self, _avctx: AvCodecContext) -> i32 {
        0
    }
    /// See [`crate::host::Host::avctx_set_flags`].
    fn avctx_set_flags(&self, _avctx: AvCodecContext, _flags: i32) {}
    /// See [`crate::host::Host::avctx_set_stats_in`].
    fn avctx_set_stats_in(&self, _avctx: AvCodecContext, _stats_in: Vec<u8>) {}
    /// See [`crate::host::Host::avctx_stats_out`].
    fn avctx_stats_out(&self, _avctx: AvCodecContext) -> Option<Vec<u8>> {
        None
    }
    /// See [`crate::host::Host::avctx_set_strict_std_compliance`].
    fn avctx_set_strict_std_compliance(&self, _avctx: AvCodecContext, _strict_std_compliance: i32) {
    }
    /// See [`crate::host::Host::avctx_time_base`].
    fn avctx_time_base(&self, _avctx: AvCodecContext) -> AvRational {
        AvRational { num: 0, den: 1 }
    }
    /// See [`crate::host::Host::avio_open2`].
    fn avio_open2(&self, _s: AvFormatContext, _url: &[u8], _flags: i32) -> i32 {
        AVERROR_PROTOCOL_NOT_FOUND
    }
    /// See [`crate::host::Host::av_codec_get_id`].
    fn av_codec_get_id(&self, _tags: u64, _tag: u32) -> i32 {
        AV_CODEC_ID_NONE
    }
    /// See [`crate::host::Host::av_stream_set_codec_type`].
    fn av_stream_set_codec_type(&self, _st: AvStream, _codec_type: i32) {}
    /// See [`crate::host::Host::av_stream_set_extradata`].
    fn av_stream_set_extradata(&self, _st: AvStream, _extradata: Vec<u8>, _size: i32) {}
    /// See [`crate::host::Host::av_stream_set_metadata`].
    fn av_stream_set_metadata(&self, _st: AvStream, _key: &[u8], _value: Option<&[u8]>) {}
    /// See [`crate::host::Host::av_packet_clone`].
    fn av_packet_clone(&self, src: &AvPacket) -> Option<AvPacket> {
        Some(*src)
    }
    /// See [`crate::host::Host::av_log_set_callback`].
    fn av_log_set_callback(&self, _mpv: bool) {}
    /// See [`crate::host::Host::avformat_network_init`].
    fn avformat_network_init(&self) -> i32 {
        0
    }
    /// See [`crate::host::Host::av_class`].
    fn av_class(&self, _obj: AvObject) -> Option<AvClass> {
        None
    }
    /// See [`crate::host::Host::av_class_item_name`].
    fn av_class_item_name(&self, _obj: AvObject) -> Option<Vec<u8>> {
        None
    }
    /// See [`crate::host::Host::avformat_has_iformat`].
    fn avformat_has_iformat(&self, _s: AvObject) -> bool {
        false
    }
    /// See [`crate::host::Host::avcodec_version`]. Without a library, that of the
    /// build.
    fn avcodec_version(&self) -> u32 {
        LIBAVCODEC_VERSION_INT
    }
    /// See [`crate::host::Host::avfilter_version`]. Without a library, that of the
    /// build.
    fn avfilter_version(&self) -> u32 {
        LIBAVFILTER_VERSION_INT
    }
    /// See [`crate::host::Host::avformat_version`]. Without a library, that of the
    /// build.
    fn avformat_version(&self) -> u32 {
        LIBAVFORMAT_VERSION_INT
    }
    /// See [`crate::host::Host::avutil_version`]. Without a library, that of the
    /// build.
    fn avutil_version(&self) -> u32 {
        LIBAVUTIL_VERSION_INT
    }
    /// See [`crate::host::Host::swresample_version`]. Without a library, that of the
    /// build.
    fn swresample_version(&self) -> u32 {
        LIBSWRESAMPLE_VERSION_INT
    }
    /// See [`crate::host::Host::swscale_version`]. Without a library, that of the
    /// build.
    fn swscale_version(&self) -> u32 {
        LIBSWSCALE_VERSION_INT
    }
    /// See [`crate::host::Host::av_version_info`]. Without a library, that of the
    /// build.
    fn av_version_info(&self) -> Vec<u8> {
        FFMPEG_VERSION.to_vec()
    }
}

/// What [`library`] returns while nothing is installed.
#[derive(Debug, Clone, Copy)]
pub struct NoLibrary;

impl AvLib for NoLibrary {}

static LIBRARY: RwLock<Option<Arc<dyn AvLib>>> = RwLock::new(None);

/// Makes `library` what [`super::RealHost`] calls, for the whole process.
/// `None` removes it.
pub fn install(library: Option<Arc<dyn AvLib>>) {
    *LIBRARY.write().unwrap_or_else(PoisonError::into_inner) = library;
}

/// The installed library.
#[must_use]
pub fn library() -> Arc<dyn AvLib> {
    let installed = LIBRARY.read().unwrap_or_else(PoisonError::into_inner);
    installed.clone().unwrap_or_else(|| Arc::new(NoLibrary))
}
