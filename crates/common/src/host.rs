//! What `common/` calls outside itself: mpv's logger and the calls into
//! libavutil that reach the C library.
//!
//! Each is a method of [`Host`], named after the C function it stands for.
//! A function of the port that reaches one takes the host as its first
//! parameter, `h: &mut H`, before the parameters of the C function. Aeneas
//! translates the trait to a structure with one field per method and such a
//! function to one that takes an instance of it, so the translation names
//! no code outside the port and has no axiom for it.
//! [`crate::real::RealHost`] is the implementation the program runs.

use rmpv_misc::cprintf::CArg;

use crate::av_log::AvLogState;
use crate::ffmpeg::{
    AvClass, AvCodec, AvCodecContext, AvCodecDescriptor, AvCodecParameters, AvObject, AvOption,
    AvPacket,
};
use crate::global::MpvGlobal;
use crate::msg::MpLog;

/// The world outside the ported files. Every method may change it.
pub trait Host {
    /// `mp_msg(log, lev, format, ...)` of `common/msg.c`, with the variadic
    /// arguments in `args`.
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]);
    /// `av_strerror(errnum, errbuf, errbuf_size)` of libavutil, which asks
    /// the C library for the text of an `errno`. `errbuf` has room for
    /// `errbuf_size` bytes.
    fn av_strerror(&mut self, errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32;

    // common/av_common.c

    /// `avcodec_parameters_alloc()`, `None` for NULL.
    fn avcodec_parameters_alloc(&mut self) -> Option<AvCodecParameters>;
    /// `avcodec_parameters_copy(dst, src)`.
    fn avcodec_parameters_copy(
        &mut self,
        dst: &mut AvCodecParameters,
        src: &AvCodecParameters,
    ) -> i32;
    /// `avcodec_parameters_to_context(codec, par)`.
    fn avcodec_parameters_to_context(
        &mut self,
        codec: AvCodecContext,
        par: &AvCodecParameters,
    ) -> i32;
    /// `av_mallocz(size)`: `size` zeros, or `None` for NULL.
    fn av_mallocz(&mut self, size: usize) -> Option<Vec<u8>>;
    /// `avctx->codec_type`.
    fn avctx_codec_type(&mut self, avctx: AvCodecContext) -> i32;
    /// `avctx->codec_type = codec_type`.
    fn avctx_set_codec_type(&mut self, avctx: AvCodecContext, codec_type: i32);
    /// `avctx->codec_id`.
    fn avctx_codec_id(&mut self, avctx: AvCodecContext) -> i32;
    /// `avctx->codec_id = codec_id`.
    fn avctx_set_codec_id(&mut self, avctx: AvCodecContext, codec_id: i32);
    /// `avctx->thread_count = thread_count`.
    fn avctx_set_thread_count(&mut self, avctx: AvCodecContext, thread_count: i32);
    /// `avctx->profile`.
    fn avctx_profile(&mut self, avctx: AvCodecContext) -> i32;
    /// `avctx->codec`, `None` for NULL.
    fn avctx_codec(&mut self, avctx: AvCodecContext) -> Option<AvCodec>;
    /// `avctx->codec_descriptor`, `None` for NULL.
    fn avctx_codec_descriptor(&mut self, avctx: AvCodecContext) -> Option<AvCodecDescriptor>;
    /// `av_packet_unref(pkt)`.
    fn av_packet_unref(&mut self, pkt: &mut AvPacket);
    /// `av_packet_free(&pkt)`, after which `pkt` is `None`.
    fn av_packet_free(&mut self, pkt: &mut Option<AvPacket>);
    /// `av_cpu_count()`.
    fn av_cpu_count(&mut self) -> i32;
    /// `av_codec_iterate(&opaque)`, where an `opaque` of 0 is NULL.
    fn av_codec_iterate(&mut self, opaque: &mut u64) -> Option<AvCodec>;
    /// `av_demuxer_iterate(&opaque)->name`, where an `opaque` of 0 is NULL,
    /// and `None` where the call returns NULL.
    fn av_demuxer_iterate(&mut self, opaque: &mut u64) -> Option<Vec<u8>>;
    /// `avio_enum_protocols(&opaque, output)`, where an `opaque` of 0 is
    /// NULL.
    fn avio_enum_protocols(&mut self, opaque: &mut u64, output: i32) -> Option<Vec<u8>>;
    /// `avcodec_descriptor_get(id)`.
    fn avcodec_descriptor_get(&mut self, id: i32) -> Option<AvCodecDescriptor>;
    /// `avcodec_descriptor_get_by_name(name)`.
    fn avcodec_descriptor_get_by_name(&mut self, name: &[u8]) -> Option<AvCodecDescriptor>;
    /// `avcodec_find_decoder(id)`.
    fn avcodec_find_decoder(&mut self, id: i32) -> Option<AvCodec>;
    /// `avcodec_find_decoder_by_name(name)`.
    fn avcodec_find_decoder_by_name(&mut self, name: &[u8]) -> Option<AvCodec>;
    /// `av_get_profile_name(codec, profile)`, `None` for NULL.
    fn av_get_profile_name(&mut self, codec: &AvCodec, profile: i32) -> Option<Vec<u8>>;
    /// `avcodec_profile_name(codec_id, profile)`, `None` for NULL.
    fn avcodec_profile_name(&mut self, codec_id: i32, profile: i32) -> Option<Vec<u8>>;
    /// `av_opt_next(obj, prev)`, where `prev` is the `ptr` of an option of
    /// `obj`, or 0 for NULL.
    fn av_opt_next(&mut self, obj: AvObject, prev: u64) -> Option<AvOption>;
    /// `av_opt_set(obj, name, val, search_flags)`.
    fn av_opt_set(&mut self, obj: AvObject, name: &[u8], val: &[u8], search_flags: i32) -> i32;

    // common/av_log.c

    /// `mp_mutex_lock(&log_lock)`: the variables it guards.
    fn av_log_lock(&mut self) -> AvLogState;
    /// `mp_mutex_unlock(&log_lock)`, with the variables as they are now.
    fn av_log_unlock(&mut self, state: AvLogState);
    /// `global->log`.
    fn global_log(&mut self, global: MpvGlobal) -> MpLog;
    /// `mp_log_new(parent, parent, name)` of `common/msg.c`. For the root
    /// log of `FFmpeg` the C passes a NULL `talloc_ctx`; only
    /// [`Host::talloc_free_log`] frees it.
    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog;
    /// `mp_msg_test(log, lev)` of `common/msg.h`.
    fn mp_msg_test(&mut self, log: MpLog, lev: i32) -> bool;
    /// `talloc_free(log)`, with the logs below it.
    fn talloc_free_log(&mut self, log: MpLog);
    /// `av_log_set_callback`: with `mp_msg_av_log_callback` if `mpv`, else
    /// with `av_log_default_callback`.
    fn av_log_set_callback(&mut self, mpv: bool);
    /// `avformat_network_init()`. It may log, so the caller must not hold
    /// the lock.
    fn avformat_network_init(&mut self) -> i32;
    /// `*(AVClass **)obj`, `None` for NULL.
    fn av_class(&mut self, obj: AvObject) -> Option<AvClass>;
    /// `(*(AVClass **)obj)->item_name(obj)`.
    fn av_class_item_name(&mut self, obj: AvObject) -> Option<Vec<u8>>;
    /// Whether `((AVFormatContext *)s)->iformat` is not NULL.
    fn avformat_has_iformat(&mut self, s: AvObject) -> bool;
    /// `vfprintf(stderr, fmt, vl)`.
    fn vfprintf_stderr(&mut self, fmt: &[u8], vl: &[CArg<'_>]);
    /// `exit(status)`. In the program it does not return; the port returns
    /// at once after it.
    fn exit(&mut self, status: i32);
    /// `avcodec_version()`.
    fn avcodec_version(&mut self) -> u32;
    /// `avfilter_version()`.
    fn avfilter_version(&mut self) -> u32;
    /// `avformat_version()`.
    fn avformat_version(&mut self) -> u32;
    /// `avutil_version()`.
    fn avutil_version(&mut self) -> u32;
    /// `swresample_version()`.
    fn swresample_version(&mut self) -> u32;
    /// `swscale_version()`.
    fn swscale_version(&mut self) -> u32;
    /// `av_version_info()`.
    fn av_version_info(&mut self) -> Vec<u8>;
}
