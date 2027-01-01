//! What `common/` calls outside itself: mpv's logger, its demuxers and its
//! paths, and the calls into libavutil that reach the C library.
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
use crate::avutil::{AvDictionary, AvRational};
use crate::demux::{DemuxPacket, DemuxPacketPool};
use crate::encode_lavc::{EncodeLock, EncodeOpts, EncodePriv, Stream};
use crate::ffmpeg::{
    AvClass, AvCodec, AvCodecContext, AvCodecDescriptor, AvCodecParameters, AvFormatContext,
    AvFrame, AvIoContext, AvObject, AvOption, AvOutputFormat, AvPacket, AvStream,
};
use crate::global::MpvGlobal;
use crate::msg::{MpFile, MpLog, MpLogBuffer, MpLogBufferState, MpLogRoot};
use crate::playlist::{Cancel, Demuxer, DemuxerParams, Playlists};
use crate::stats::{MpMutex, MpThreadId};

/// The world outside the ported files. Every method may change it.
pub trait Host {
    /// `mp_msg(log, lev, format, ...)` of `common/msg.c`, with the variadic
    /// arguments in `args`.
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]);
    /// `av_strerror(errnum, errbuf, errbuf_size)` of libavutil, which asks
    /// the C library for the text of an `errno`. `errbuf` has room for
    /// `errbuf_size` bytes.
    fn av_strerror(&mut self, errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32;
    /// `global->log`.
    fn global_log(&mut self, global: MpvGlobal) -> MpLog;
    /// `mp_log_new(talloc_ctx, parent, name)` of `common/msg.c`. The
    /// `talloc_ctx` is NULL for the log of `playlist_parse_file` and for the
    /// root log of `FFmpeg`, which [`Host::talloc_free_log`] frees. For the
    /// logs below the latter it is the parent.
    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog;
    /// `talloc_free(log)`, with the logs it owns.
    fn talloc_free_log(&mut self, log: MpLog);

    // The muxer of libavformat, for common/encode_lavc.c and
    // common/recorder.c.

    /// `avformat_alloc_context()`.
    fn avformat_alloc_context(&mut self) -> AvFormatContext;
    /// `avformat_free_context(s)`, which takes NULL too.
    fn avformat_free_context(&mut self, s: AvFormatContext);
    /// `av_guess_format(short_name, filename, NULL)`.
    fn av_guess_format(
        &mut self,
        short_name: Option<&[u8]>,
        filename: &[u8],
    ) -> Option<AvOutputFormat>;
    /// `s->oformat`.
    fn avformat_oformat(&mut self, s: AvFormatContext) -> Option<AvOutputFormat>;
    /// `s->oformat = oformat`.
    fn avformat_set_oformat(&mut self, s: AvFormatContext, oformat: &AvOutputFormat);
    /// `s->pb`.
    fn avformat_pb(&mut self, s: AvFormatContext) -> AvIoContext;
    /// `av_dict_set(&s->metadata, key, value, 0)`.
    fn avformat_set_metadata(&mut self, s: AvFormatContext, key: &[u8], value: &[u8]);
    /// `avio_closep(&s->pb)`.
    fn avio_closep(&mut self, s: AvFormatContext) -> i32;
    /// `avformat_new_stream(s, NULL)`.
    fn avformat_new_stream(&mut self, s: AvFormatContext) -> AvStream;
    /// `st->index`.
    fn av_stream_index(&mut self, st: AvStream) -> i32;
    /// `st->time_base`.
    fn av_stream_time_base(&mut self, st: AvStream) -> AvRational;
    /// `st->time_base = time_base`.
    fn av_stream_set_time_base(&mut self, st: AvStream, time_base: AvRational);
    /// `avcodec_parameters_copy(st->codecpar, src)`.
    fn av_stream_codecpar_copy(&mut self, st: AvStream, src: &AvCodecParameters) -> i32;
    /// `avformat_write_header(s, options)`. `None` is NULL for `options`.
    /// The call leaves in it the options that it did not know.
    fn avformat_write_header(
        &mut self,
        s: AvFormatContext,
        options: &mut Option<AvDictionary>,
    ) -> i32;
    /// `av_write_trailer(s)`.
    fn av_write_trailer(&mut self, s: AvFormatContext) -> i32;
    /// `av_interleaved_write_frame(s, pkt)`, which takes the contents of the
    /// packet and leaves it blank.
    fn av_interleaved_write_frame(&mut self, s: AvFormatContext, pkt: &mut AvPacket) -> i32;
    /// `av_packet_alloc()`.
    fn av_packet_alloc(&mut self) -> Option<AvPacket>;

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
    /// `mp_msg_test(log, lev)` of `common/msg.h`.
    fn mp_msg_test(&mut self, log: MpLog, lev: i32) -> bool;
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

    // common/encode_lavc.c

    /// `mp_mutex_init(&ctx->lock)`, with the first state.
    fn encode_lock_init(&mut self, state: EncodePriv) -> EncodeLock;
    /// `mp_mutex_lock(&ctx->lock)`: what it guards.
    fn encode_lock(&mut self, lock: EncodeLock) -> EncodePriv;
    /// `mp_mutex_unlock(&ctx->lock)`, with the state as it is now.
    fn encode_unlock(&mut self, lock: EncodeLock, state: EncodePriv);
    /// Nothing in C: where it uses the state without the lock, because no
    /// other thread may use the context yet or any more.
    fn encode_take(&mut self, lock: EncodeLock) -> EncodePriv;
    /// The end of what [`Host::encode_take`] began.
    fn encode_put(&mut self, lock: EncodeLock, state: EncodePriv);
    /// `mp_mutex_destroy(&ctx->lock)`, with the last state.
    fn encode_lock_destroy(&mut self, lock: EncodeLock, state: EncodePriv);
    /// `mp_get_config_group(ta_parent, global, &encode_config)` of
    /// `options/m_config_frontend.c`.
    fn mp_get_encode_opts(&mut self, global: MpvGlobal) -> EncodeOpts;
    /// `mp_msg_force_stderr(global, force_stderr)` of `common/msg.c`.
    fn mp_msg_force_stderr(&mut self, global: MpvGlobal, force_stderr: bool);
    /// `mp_time_sec()` of `osdep/timer.h`, as the bits of the `double`.
    fn mp_time_sec(&mut self) -> u64;
    /// `stream_create(url, flags, NULL, global)` of `stream/stream.c`.
    fn stream_create(&mut self, url: &[u8], flags: i32, global: MpvGlobal) -> Stream;
    /// `stream_read_complete(s, talloc_ctx, max_size)`, `None` for a `start`
    /// of NULL.
    fn stream_read_complete(&mut self, s: Stream, max_size: i32) -> Option<Vec<u8>>;
    /// `free_stream(s)`, which takes NULL too.
    fn free_stream(&mut self, s: Stream);
    /// `open_output_stream(filename, global)`.
    fn open_output_stream(&mut self, filename: &[u8], global: MpvGlobal) -> Stream;
    /// `stream_write_buffer(s, buf, len)`.
    fn stream_write_buffer(&mut self, s: Stream, buf: &[u8]) -> i32;
    /// `av_strdup(s)`, `None` for NULL.
    fn av_strdup(&mut self, s: &[u8]) -> Option<Vec<u8>>;
    /// `s->url`.
    fn avformat_url(&mut self, s: AvFormatContext) -> Vec<u8>;
    /// `s->url = url`.
    fn avformat_set_url(&mut self, s: AvFormatContext, url: Vec<u8>);
    /// `s->streams[index]`.
    fn avformat_stream(&mut self, s: AvFormatContext, index: i32) -> AvStream;
    /// `avio_open(&s->pb, url, flags)`.
    fn avio_open(&mut self, s: AvFormatContext, url: &[u8], flags: i32) -> i32;
    /// `avio_size(s)`.
    fn avio_size(&mut self, s: AvIoContext) -> i64;
    /// `st->codecpar->codec_type`.
    fn av_stream_codec_type(&mut self, st: AvStream) -> i32;
    /// `st->sample_aspect_ratio = sample_aspect_ratio`.
    fn av_stream_set_sample_aspect_ratio(&mut self, st: AvStream, sample_aspect_ratio: AvRational);
    /// `av_muxer_iterate(&opaque)`, where an `opaque` of 0 is NULL.
    fn av_muxer_iterate(&mut self, opaque: &mut u64) -> Option<AvOutputFormat>;
    /// `av_guess_codec(fmt, NULL, filename, NULL, type)`.
    fn av_guess_codec(&mut self, fmt: &AvOutputFormat, filename: &[u8], r#type: i32) -> i32;
    /// `avcodec_find_encoder(id)`.
    fn avcodec_find_encoder(&mut self, id: i32) -> Option<AvCodec>;
    /// `avcodec_find_encoder_by_name(name)`.
    fn avcodec_find_encoder_by_name(&mut self, name: &[u8]) -> Option<AvCodec>;
    /// `avcodec_alloc_context3(codec)`. `None` is NULL for `codec`.
    fn avcodec_alloc_context3(&mut self, codec: &Option<AvCodec>) -> AvCodecContext;
    /// `avcodec_free_context(&avctx)`, which takes NULL too.
    fn avcodec_free_context(&mut self, avctx: AvCodecContext);
    /// `av_free(avctx)`: the memory of the struct alone.
    fn av_free_avctx(&mut self, avctx: AvCodecContext);
    /// `avcodec_is_open(avctx)`.
    fn avcodec_is_open(&mut self, avctx: AvCodecContext) -> bool;
    /// `avcodec_open2(avctx, codec, NULL)`.
    fn avcodec_open2(&mut self, avctx: AvCodecContext, codec: &AvCodec) -> i32;
    /// `avcodec_parameters_from_context(par, codec)`.
    fn avcodec_parameters_from_context(
        &mut self,
        par: &mut AvCodecParameters,
        codec: AvCodecContext,
    ) -> i32;
    /// `avcodec_send_frame(avctx, frame)`. `None` is NULL for `frame`.
    fn avcodec_send_frame(&mut self, avctx: AvCodecContext, frame: Option<AvFrame>) -> i32;
    /// `avcodec_receive_packet(avctx, avpkt)`.
    fn avcodec_receive_packet(&mut self, avctx: AvCodecContext, avpkt: &mut AvPacket) -> i32;
    /// `avctx->flags`.
    fn avctx_flags(&mut self, avctx: AvCodecContext) -> i32;
    /// `avctx->flags = flags`.
    fn avctx_set_flags(&mut self, avctx: AvCodecContext, flags: i32);
    /// `avctx->stats_in = stats_in`. The text lives as long as the encoder.
    fn avctx_set_stats_in(&mut self, avctx: AvCodecContext, stats_in: Vec<u8>);
    /// `avctx->stats_out`, `None` for NULL.
    fn avctx_stats_out(&mut self, avctx: AvCodecContext) -> Option<Vec<u8>>;
    /// `avctx->strict_std_compliance = strict_std_compliance`.
    fn avctx_set_strict_std_compliance(
        &mut self,
        avctx: AvCodecContext,
        strict_std_compliance: i32,
    );
    /// `avctx->time_base`.
    fn avctx_time_base(&mut self, avctx: AvCodecContext) -> AvRational;

    // common/playlist.c

    /// `mp_get_user_path(NULL, global, path)` of `options/path.c`. Not NULL
    /// for a `path` that is not.
    fn mp_get_user_path(&mut self, global: MpvGlobal, path: &[u8]) -> Vec<u8>;
    /// `demux_open_url(url, params, cancel, global)` of `demux/demux.c`. The
    /// playlist of a demuxer that has one, and its entries, are made in
    /// `w`.
    fn demux_open_url(
        &mut self,
        w: &mut Playlists,
        url: &[u8],
        params: &DemuxerParams,
        cancel: Cancel,
        global: MpvGlobal,
    ) -> Option<Demuxer>;
    /// `demux_free(demuxer)` of `demux/demux.c`, which also frees the
    /// demuxer's playlist.
    fn demux_free(&mut self, w: &mut Playlists, demuxer: Demuxer);

    // common/recorder.c

    /// `demux_packet_pool_get(global)` of `demux/packet_pool.c`.
    fn demux_packet_pool_get(&mut self, global: MpvGlobal) -> DemuxPacketPool;
    /// `demux_copy_packet(pool, dp)` of `demux/packet.c`, `None` for NULL.
    fn demux_copy_packet(&mut self, pool: DemuxPacketPool, dp: &DemuxPacket)
    -> Option<DemuxPacket>;
    /// `talloc_free(dp)` on what [`Host::demux_copy_packet`] returned.
    fn talloc_free_packet(&mut self, dp: &DemuxPacket);
    /// `avio_open2(&s->pb, url, flags, NULL, NULL)`.
    fn avio_open2(&mut self, s: AvFormatContext, url: &[u8], flags: i32) -> i32;
    /// `av_codec_get_id(tags, tag)`.
    fn av_codec_get_id(&mut self, tags: u64, tag: u32) -> i32;
    /// `st->codecpar->codec_type = codec_type`.
    fn av_stream_set_codec_type(&mut self, st: AvStream, codec_type: i32);
    /// `st->codecpar->extradata = extradata` and
    /// `st->codecpar->extradata_size = size`.
    fn av_stream_set_extradata(&mut self, st: AvStream, extradata: Vec<u8>, size: i32);
    /// `av_dict_set(&st->metadata, key, value, 0)`. `None` is NULL for
    /// `value`.
    fn av_stream_set_metadata(&mut self, st: AvStream, key: &[u8], value: Option<&[u8]>);
    /// `av_packet_clone(src)`, `None` for NULL.
    fn av_packet_clone(&mut self, src: &AvPacket) -> Option<AvPacket>;

    // common/stats.c

    /// `mp_mutex_init(&lock)` of `osdep/threads.h`: a new lock. mpv drops
    /// the errors of all four functions of a lock.
    fn mp_mutex_init(&mut self) -> MpMutex;
    /// `mp_mutex_destroy(&lock)`.
    fn mp_mutex_destroy(&mut self, mutex: MpMutex);
    /// `mp_mutex_lock(&lock)`.
    fn mp_mutex_lock(&mut self, mutex: MpMutex);
    /// `mp_mutex_unlock(&lock)`.
    fn mp_mutex_unlock(&mut self, mutex: MpMutex);
    /// `mp_time_ns()` of `osdep/timer.h`.
    fn mp_time_ns(&mut self) -> i64;
    /// `mp_thread_current_id()` of `osdep/threads.h`.
    fn mp_thread_current_id(&mut self) -> MpThreadId;
    /// `mp_thread_cpu_time_ns(thread)` of `osdep/threads.h`, or -1.
    fn mp_thread_cpu_time_ns(&mut self, thread: MpThreadId) -> i64;
}

// common/msg.c

/// Sends a message without arguments. It is a function of its own because
/// Aeneas does not take the empty list inside an `if`.
pub fn mp_msg_text<H: Host>(h: &mut H, log: MpLog, lev: i32, text: &[u8]) {
    h.mp_msg(log, lev, text, &[]);
}

/// Sends a message with one argument, a string.
pub fn mp_msg_str<H: Host>(h: &mut H, log: MpLog, lev: i32, format: &[u8], s: &[u8]) {
    h.mp_msg(log, lev, format, &[CArg::Str(Some(s))]);
}

/// What the logger itself calls outside `common/msg.c`, and the memory it
/// shares between threads.
///
/// It is a trait of its own, because its state belongs to one
/// `struct mp_log_root`: an instance *is* such a root, as one thread sees it.
/// [`Host`] stands for the world of the files that only send messages.
///
/// A lock hands out the state it guards and takes it back on unlock.
/// Between the two calls any other thread may have changed that state.
pub trait MsgHost {
    // The locks and the condition variable.

    /// `mp_mutex_init(&root->lock)`, with the first state.
    fn root_lock_init(&mut self, root: MpLogRoot);
    /// `mp_mutex_lock(&root->lock)`.
    fn root_lock(&mut self) -> MpLogRoot;
    /// `mp_mutex_unlock(&root->lock)`.
    fn root_unlock(&mut self, root: MpLogRoot);
    /// Nothing in C: where it uses the fields under `root->lock` without the
    /// lock, because no other thread may use the log any more.
    fn root_take(&mut self) -> MpLogRoot;
    /// The end of what [`MsgHost::root_take`] began.
    fn root_put(&mut self, root: MpLogRoot);
    /// `mp_mutex_destroy(&root->lock)`, with the last state.
    fn root_lock_destroy(&mut self, root: MpLogRoot);
    /// `mp_mutex_init(&root->log_file_lock)`, with the first
    /// `log_file_thread_active`.
    fn log_file_lock_init(&mut self, active: bool);
    /// `mp_mutex_lock(&root->log_file_lock)`: `log_file_thread_active`.
    fn log_file_lock(&mut self) -> bool;
    /// `mp_mutex_unlock(&root->log_file_lock)`.
    fn log_file_unlock(&mut self, active: bool);
    /// `root->log_file_thread_active = active` without the lock, as
    /// `mp_msg_update_msglevels` does around the start of the thread.
    fn set_log_file_thread_active(&mut self, active: bool);
    /// `mp_mutex_destroy(&root->log_file_lock)`.
    fn log_file_lock_destroy(&mut self);
    /// `mp_cond_init(&root->log_file_wakeup)`.
    fn log_file_wakeup_init(&mut self);
    /// `mp_cond_wait(&root->log_file_wakeup, &root->log_file_lock)`.
    fn log_file_wakeup_wait(&mut self, active: bool) -> bool;
    /// `mp_cond_broadcast(&root->log_file_wakeup)`.
    fn log_file_wakeup_broadcast(&mut self);
    /// `mp_cond_destroy(&root->log_file_wakeup)`.
    fn log_file_wakeup_destroy(&mut self);
    /// The memory of a new `struct mp_log_buffer` with this state, and
    /// `mp_mutex_init(&buffer->lock)`.
    fn buffer_new(&mut self, state: MpLogBufferState) -> MpLogBuffer;
    /// `mp_mutex_lock(&buffer->lock)`.
    fn buffer_lock(&mut self, buffer: MpLogBuffer) -> MpLogBufferState;
    /// `mp_mutex_unlock(&buffer->lock)`.
    fn buffer_unlock(&mut self, buffer: MpLogBuffer, state: MpLogBufferState);
    /// Nothing in C: the state of a buffer that is destroyed, which the C
    /// reads without the lock.
    fn buffer_take(&mut self, buffer: MpLogBuffer) -> MpLogBufferState;
    /// `mp_mutex_destroy(&buffer->lock)`, and the end of the buffer's memory.
    fn buffer_free(&mut self, buffer: MpLogBuffer);

    // The fields that are read and written without a lock.

    /// The first value of `root->reload_counter`.
    fn root_reload_counter_init(&mut self, value: u64);
    /// `atomic_load_explicit(&root->reload_counter, memory_order_relaxed)`.
    fn root_reload_counter_relaxed(&mut self) -> u64;
    /// `atomic_load(&root->reload_counter)`.
    fn root_reload_counter(&mut self) -> u64;
    /// `atomic_fetch_add(&root->reload_counter, value)`.
    fn root_reload_counter_add(&mut self, value: u64);
    /// `atomic_load_explicit(&log->reload_counter, memory_order_relaxed)`.
    fn log_reload_counter_relaxed(&mut self, log: MpLog) -> u64;
    /// `atomic_store(&log->reload_counter, value)`.
    fn log_reload_counter_store(&mut self, log: MpLog, value: u64);
    /// `atomic_load_explicit(&log->level, memory_order_relaxed)`.
    fn log_level_relaxed(&mut self, log: MpLog) -> i32;
    /// `atomic_store_explicit(&log->level, level, memory_order_relaxed)`.
    fn log_level_store_relaxed(&mut self, log: MpLog, level: i32);
    /// `root->log_file`. It is no atomic field in C, although
    /// `update_loglevel` reads it on any thread while the owner's thread may
    /// change it.
    fn log_file(&mut self) -> MpFile;
    /// `root->log_file = file`.
    fn set_log_file(&mut self, file: MpFile);

    // The thread of the log file, and the callbacks.

    /// `mp_thread_create(&root->log_file_thread, log_file_thread, root)`: 0
    /// if a thread now runs [`crate::msg::log_file_thread`] with these two.
    fn log_file_thread_create(&mut self, log_file_buffer: MpLogBuffer, log_file: MpFile) -> i32;
    /// `mp_thread_join(root->log_file_thread)`.
    fn log_file_thread_join(&mut self);
    /// `mp_thread_set_name(name)`.
    fn mp_thread_set_name(&mut self, name: &[u8]);
    /// `buffer->wakeup_cb(buffer->wakeup_cb_ctx)` for the client's callback
    /// with this number.
    fn wakeup_cb(&mut self, id: u64);

    // Files, the terminal, the clock and the options.

    /// `fopen(path, mode)`.
    fn fopen(&mut self, path: &[u8], mode: &[u8]) -> MpFile;
    /// `fclose(file)`.
    fn fclose(&mut self, file: MpFile);
    /// `fprintf(file, format, ...)`, with the variadic arguments in `args`.
    fn fprintf(&mut self, file: MpFile, format: &[u8], args: &[CArg<'_>]);
    /// `fwrite(data, data.len(), 1, file)`.
    fn fwrite(&mut self, data: &[u8], file: MpFile);
    /// `fflush(file)`.
    fn fflush(&mut self, file: MpFile);
    /// `isatty(fd)`.
    fn isatty(&mut self, fd: i32) -> bool;
    /// `terminal_in_background()`.
    fn terminal_in_background(&mut self) -> bool;
    /// `terminal_get_size(&w, &h)` with 0 in both before the call.
    fn terminal_get_size(&mut self) -> (i32, i32);
    /// `terminal_lock_output()`.
    fn terminal_lock_output(&mut self);
    /// `terminal_unlock_output()`.
    fn terminal_unlock_output(&mut self);
    /// `mp_time_sec()`, as the bits of the `double`.
    fn mp_time_sec(&mut self) -> u64;
    /// `mp_time_ns()`.
    fn mp_time_ns(&mut self) -> i64;
    /// `mp_get_user_path(tmp, root->global, path)`. `None` is NULL.
    fn mp_get_user_path(&mut self, path: Option<&[u8]>) -> Option<Vec<u8>>;
}
