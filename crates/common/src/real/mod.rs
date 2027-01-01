//! The host the program runs: [`RealHost`], which implements
//! [`crate::host::Host`] with the modules below.
//!
//! What Aeneas cannot take lives here: closures, `dyn` objects, values
//! behind a lock, thread-locals, threads and system calls.
//! `pilot/common-lean/translate.sh` excludes the module; the translated port
//! reaches it only through the trait.

pub mod avlib;
pub mod avutil;
pub mod msg;

use rmpv_misc::cprintf::CArg;

use crate::ffmpeg::{
    AvCodec, AvCodecContext, AvCodecDescriptor, AvCodecParameters, AvObject, AvOption, AvPacket,
};
use crate::host::Host;
use crate::msg::MpLog;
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
}
