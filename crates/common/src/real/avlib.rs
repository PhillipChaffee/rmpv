//! What stands for the FFmpeg libraries behind [`super::RealHost`]: an
//! [`AvLib`] that the embedding program installs with [`install`]. The crate
//! has no `unsafe` code, so it cannot call the C libraries itself.
//!
//! Aeneas takes no `dyn` type; the module is part of [`super`], which the
//! translation leaves out.

use std::sync::{Arc, PoisonError, RwLock};

use crate::ffmpeg::{
    AV_CODEC_ID_NONE, AVERROR_OPTION_NOT_FOUND, AVMEDIA_TYPE_UNKNOWN, AvCodec, AvCodecContext,
    AvCodecDescriptor, AvCodecParameters, AvObject, AvOption, AvPacket, av_codec_parameters_new,
    av_packet_new,
};

/// The FFmpeg libraries. Each method is the call of the same name in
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
