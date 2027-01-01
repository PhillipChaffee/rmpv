//! The part of `encode_lavc.c` that encodes one stream, for the outputs
//! `ao_lavc.c` and `vo_lavc.c`.

use rmpv_misc::clib::strcmp;
use rmpv_misc::cprintf::{CArg, vsnprintf};

use super::{
    EncodeLavcContext, EncodeOpts, MuxStream, Stream, encode_lavc_add_packet,
    encode_lavc_add_stream, is_given, opt_bytes,
};
use crate::av_common::{mp_set_avopts, mp_to_av_stream_type};
use crate::avutil::{AvRational, av_ts_make_time_string};
use crate::demux::{STREAM_VIDEO, stream_type_name};
use crate::ffmpeg::{
    AV_CODEC_CAP_EXPERIMENTAL, AV_CODEC_FLAG_GLOBAL_HEADER, AV_CODEC_FLAG_PASS1,
    AV_CODEC_FLAG_PASS2, AVERROR_EAGAIN, AVERROR_EOF, AVFMT_GLOBALHEADER, AvCodec, AvCodecContext,
    AvCodecParameters, AvFrame, AvObject, AvPacket, FF_COMPLIANCE_EXPERIMENTAL,
    av_codec_parameters_new,
};
use crate::global::MpvGlobal;
use crate::host::{Host, mp_msg_str, mp_msg_text};
use crate::msg::{MSGL_ERR, MSGL_FATAL, MSGL_INFO, MSGL_WARN, MpLog};

/// `STREAM_ORIGIN_DIRECT | STREAM_READ` of `stream/stream.h`.
const STREAM_ORIGIN_DIRECT: i32 = 1 << 2;
/// The `max_size` of the log of the first pass.
const MAX_PASS_LOG: i32 = 1_000_000_000;

/// `struct encoder_stream_info`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct EncoderStreamInfo {
    /// `timebase`.
    pub timebase: AvRational,
    /// `codecpar`. NULL is [`av_codec_parameters_new`].
    pub codecpar: AvCodecParameters,
}

/// `struct encoder_context`. Its `encode_lavc_ctx` is an argument of the
/// functions that read it, and `global`, `options` and `oformat` are those
/// of that context.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct EncoderContext {
    /// `log`.
    pub log: MpLog,
    /// `type`, one of `STREAM_*`.
    pub r#type: i32,
    /// `info`.
    pub info: EncoderStreamInfo,
    /// `encoder`.
    pub encoder: AvCodecContext,
    /// `mux_stream`, `None` for NULL.
    pub mux_stream: Option<MuxStream>,
    /// `twopass_bytebuffer`.
    pub twopass_bytebuffer: Stream,
    /// `pkt`.
    pub pkt: Option<AvPacket>,
}

/// `mp_encoder_get_mux_timebase_unlocked`.
///
/// # Panics
///
/// If the encoder has no `mux_stream`, which the C reads without a test.
pub fn mp_encoder_get_mux_timebase_unlocked<H: Host>(h: &mut H, p: &EncoderContext) -> AvRational {
    assert!(p.mux_stream.is_some());
    match &p.mux_stream {
        Some(s) => h.av_stream_time_base(s.st),
        None => AvRational { num: 0, den: 0 },
    }
}

/// `encoder_destroy`, the destructor of an encoder: `talloc_free(ptr)`.
pub fn encoder_destroy<H: Host>(h: &mut H, ptr: EncoderContext) {
    let mut p = ptr;
    h.av_packet_free(&mut p.pkt);
    h.avcodec_free_context(p.encoder);
    h.free_stream(p.twopass_bytebuffer);
}

/// `find_codec_for`: the codec, `None` for NULL, and `*used_auto`.
///
/// # Panics
///
/// If the context has no format, or no file name for a format that needs one.
/// [`super::encode_lavc_init`] returns no such context.
pub fn find_codec_for<H: Host>(
    h: &mut H,
    ctx: &EncodeLavcContext,
    r#type: i32,
) -> (Option<AvCodec>, bool) {
    let codec_name = if r#type == STREAM_VIDEO {
        &ctx.options.vcodec
    } else {
        &ctx.options.acodec
    };
    let codec_type = mp_to_av_stream_type(r#type);
    let used_auto = !is_given(codec_name);
    let codec = if used_auto {
        guess_encoder(h, ctx, codec_type)
    } else {
        named_encoder(h, ctx.log, opt_bytes(codec_name))
    };
    if let Some(codec) = codec {
        if codec.r#type == codec_type {
            return (Some(codec), used_auto);
        }
        mp_msg_str(
            h,
            ctx.log,
            MSGL_FATAL,
            b"codec for %s has wrong media type\n",
            &stream_type_name(r#type),
        );
    }
    (None, used_auto)
}

/// The branch of [`find_codec_for`] for no name.
fn guess_encoder<H: Host>(h: &mut H, ctx: &EncodeLavcContext, codec_type: i32) -> Option<AvCodec> {
    assert!(ctx.oformat.is_some() && ctx.options.file.is_some());
    match (&ctx.oformat, &ctx.options.file) {
        (Some(oformat), Some(file)) => {
            let id = h.av_guess_codec(oformat, file, codec_type);
            h.avcodec_find_encoder(id)
        }
        _ => None,
    }
}

/// The other branch of [`find_codec_for`].
fn named_encoder<H: Host>(h: &mut H, log: MpLog, name: Option<&[u8]>) -> Option<AvCodec> {
    let name = match name {
        Some(name) => name,
        None => return None,
    };
    let codec = h.avcodec_find_encoder_by_name(name);
    if codec.is_none() {
        mp_msg_str(h, log, MSGL_FATAL, b"codec '%s' not found.\n", name);
    }
    codec
}

/// `encode_lavc_stream_type_ok`.
///
/// # Panics
///
/// As [`find_codec_for`].
pub fn encode_lavc_stream_type_ok<H: Host>(
    h: &mut H,
    ctx: &EncodeLavcContext,
    r#type: i32,
) -> bool {
    let (codec, auto_codec) = find_codec_for(h, ctx, r#type);
    codec.is_some() || !auto_codec
}

/// `mp_encoder_context_alloc`. `None` stands for NULL, also as the result.
///
/// # Panics
///
/// As [`find_codec_for`], and if `FFmpeg` has no memory, where the C calls
/// `abort`.
pub fn mp_encoder_context_alloc<H: Host>(
    h: &mut H,
    ctx: Option<&EncodeLavcContext>,
    r#type: i32,
    log: MpLog,
) -> Option<EncoderContext> {
    let ctx = match ctx {
        Some(ctx) => ctx,
        None => {
            mp_msg_text(
                h,
                log,
                MSGL_ERR,
                b"the option --o (output file) must be specified\n",
            );
            return None;
        }
    };
    let mut p = EncoderContext {
        log,
        r#type,
        info: EncoderStreamInfo {
            timebase: AvRational { num: 0, den: 0 },
            codecpar: av_codec_parameters_new(),
        },
        encoder: AvCodecContext { id: 0 },
        mux_stream: None,
        twopass_bytebuffer: Stream { id: 0 },
        pkt: None,
    };
    let (codec, auto_codec) = find_codec_for(h, ctx, r#type);
    if codec.is_none() {
        if auto_codec {
            mp_msg_str(
                h,
                log,
                MSGL_FATAL,
                b"codec for %s not found\n",
                &stream_type_name(r#type),
            );
        }
        encoder_destroy(h, p);
        return None;
    }
    p.encoder = h.avcodec_alloc_context3(&codec);
    assert!(p.encoder.id != 0);
    Some(p)
}

/// `"%s-%s-pass1.log"` with `p->options->file` and the name of the type.
fn pass_log_name(file: Option<&[u8]>, r#type: i32) -> Vec<u8> {
    let args = [CArg::Str(file), CArg::Str(Some(&stream_type_name(r#type)))];
    match vsnprintf(b"%s-%s-pass1.log", &args) {
        Ok(name) => name,
        Err(_) => Vec::new(),
    }
}

/// `encoder_2pass_prepare`. The texts of the warnings name the wrong pass in
/// two of the three cases, as in C.
pub fn encoder_2pass_prepare<H: Host>(h: &mut H, p: &mut EncoderContext, ctx: &EncodeLavcContext) {
    let filename = pass_log_name(opt_bytes(&ctx.options.file), p.r#type);
    if h.avctx_flags(p.encoder) & AV_CODEC_FLAG_PASS2 != 0 {
        read_pass_log(h, p, ctx.global, &filename);
    }
    if h.avctx_flags(p.encoder) & AV_CODEC_FLAG_PASS1 != 0 {
        open_pass_log(h, p, ctx.global, &filename);
    }
}

/// The block of [`encoder_2pass_prepare`] for the second pass.
fn read_pass_log<H: Host>(h: &mut H, p: &EncoderContext, global: MpvGlobal, filename: &[u8]) {
    mp_msg_str(h, p.log, MSGL_INFO, b"Reading 2-pass log: %s\n", filename);
    let s = h.stream_create(filename, STREAM_ORIGIN_DIRECT, global);
    if s.id == 0 {
        mp_msg_str(
            h,
            p.log,
            MSGL_WARN,
            b"could not open '%s', disabling 2-pass encoding at pass 2\n",
            filename,
        );
        clear_flag(h, p.encoder, AV_CODEC_FLAG_PASS2);
        return;
    }
    match h.stream_read_complete(s, MAX_PASS_LOG) {
        Some(content) => h.avctx_set_stats_in(p.encoder, content),
        None => mp_msg_str(
            h,
            p.log,
            MSGL_WARN,
            b"could not read '%s', disabling 2-pass encoding at pass 1\n",
            filename,
        ),
    }
    h.free_stream(s);
}

/// The block of [`encoder_2pass_prepare`] for the first pass.
fn open_pass_log<H: Host>(h: &mut H, p: &mut EncoderContext, global: MpvGlobal, filename: &[u8]) {
    mp_msg_str(
        h,
        p.log,
        MSGL_INFO,
        b"Writing to 2-pass log: %s\n",
        filename,
    );
    p.twopass_bytebuffer = h.open_output_stream(filename, global);
    if p.twopass_bytebuffer.id == 0 {
        mp_msg_str(
            h,
            p.log,
            MSGL_WARN,
            b"could not open '%s', disabling 2-pass encoding at pass 1\n",
            filename,
        );
        clear_flag(h, p.encoder, AV_CODEC_FLAG_PASS1);
    }
}

/// `encoder->flags &= ~(unsigned)flag`.
fn clear_flag<H: Host>(h: &mut H, encoder: AvCodecContext, flag: i32) {
    let flags = h.avctx_flags(encoder);
    h.avctx_set_flags(encoder, flags & !flag);
}

/// `mp_encoder_init_codec_and_muxer`.
///
/// # Panics
///
/// If the encoder is open or has no codec, if the context has no format, and
/// if `FFmpeg` has no memory. The C fails an `mp_assert`, crashes or calls
/// `abort` there.
pub fn mp_encoder_init_codec_and_muxer<H: Host>(
    h: &mut H,
    p: &mut EncoderContext,
    ctx: &EncodeLavcContext,
) -> bool {
    let open = h.avcodec_is_open(p.encoder);
    assert!(!open);
    let copts = if p.r#type == STREAM_VIDEO {
        &ctx.options.vopts
    } else {
        &ctx.options.aopts
    };
    let avobj = AvObject { id: p.encoder.id };
    mp_set_avopts(h, p.log, avobj, copts);
    encoder_2pass_prepare(h, p, ctx);

    if global_header(ctx) {
        let flags = h.avctx_flags(p.encoder);
        h.avctx_set_flags(p.encoder, flags | AV_CODEC_FLAG_GLOBAL_HEADER);
    }
    if !open_encoder(h, p) || !start_stream(h, p, ctx) {
        h.avcodec_free_context(p.encoder);
        p.encoder = AvCodecContext { id: 0 };
        return false;
    }
    true
}

/// `p->oformat->flags & AVFMT_GLOBALHEADER`.
fn global_header(ctx: &EncodeLavcContext) -> bool {
    assert!(ctx.oformat.is_some());
    match &ctx.oformat {
        Some(oformat) => oformat.flags & AVFMT_GLOBALHEADER != 0,
        None => false,
    }
}

/// The part of [`mp_encoder_init_codec_and_muxer`] up to `avcodec_open2`.
fn open_encoder<H: Host>(h: &mut H, p: &EncoderContext) -> bool {
    let codec = h.avctx_codec(p.encoder);
    assert!(codec.is_some());
    let codec = match codec {
        Some(codec) => codec,
        None => return false,
    };
    h.mp_msg(
        p.log,
        MSGL_INFO,
        b"Opening encoder: %s [%s]\n",
        &[
            CArg::Str(opt_bytes(&codec.long_name)),
            CArg::Str(Some(&codec.name)),
        ],
    );
    if codec.capabilities & AV_CODEC_CAP_EXPERIMENTAL != 0 {
        h.avctx_set_strict_std_compliance(p.encoder, FF_COMPLIANCE_EXPERIMENTAL);
        warn_experimental(h, p.log, &codec.name);
    }
    if h.avcodec_open2(p.encoder, &codec) < 0 {
        mp_msg_text(h, p.log, MSGL_FATAL, b"Could not initialize encoder.\n");
        return false;
    }
    true
}

/// The warning of [`open_encoder`].
fn warn_experimental<H: Host>(h: &mut H, log: MpLog, name: &[u8]) {
    mp_msg_str(
        h,
        log,
        MSGL_WARN,
        b"\n\n           ********************************************\n           \
          ****    Experimental codec selected!     ****\n           \
          ********************************************\n\n\
          This means the output file may be broken or bad.\n\
          Possible reasons, problems, workarounds:\n\
          - Codec implementation in ffmpeg is not finished yet.\n     \
          Try updating ffmpeg.\n\
          - Bad picture quality, blocks, blurriness.\n     \
          Experiment with codec settings to maybe still get the\n     \
          desired quality output at the expense of bitrate.\n\
          - Broken files.\n     \
          May not work at all, or break with other software.\n\
          - Slow compression.\n     \
          Bear with it.\n\
          - Crashes.\n     \
          Happens. Try varying options to work around.\n\
          If none of this helps you, try another codec in place of %s.\n\n",
        name,
    );
}

/// The part of [`mp_encoder_init_codec_and_muxer`] after `avcodec_open2`.
fn start_stream<H: Host>(h: &mut H, p: &mut EncoderContext, ctx: &EncodeLavcContext) -> bool {
    p.info.timebase = h.avctx_time_base(p.encoder);
    let codecpar = h.avcodec_parameters_alloc();
    assert!(codecpar.is_some());
    if let Some(codecpar) = codecpar {
        p.info.codecpar = codecpar;
    }
    if h.avcodec_parameters_from_context(&mut p.info.codecpar, p.encoder) < 0 {
        return false;
    }
    p.pkt = h.av_packet_alloc();
    assert!(p.pkt.is_some());
    if let Some(dst) = encode_lavc_add_stream(h, ctx, &p.info) {
        p.mux_stream = Some(dst);
    }
    p.mux_stream.is_some()
}

/// `mp_encoder_encode`. `None` is NULL for `frame`, the end of the stream.
///
/// # Panics
///
/// If [`mp_encoder_init_codec_and_muxer`] has not returned true before: the C
/// then reads NULL pointers.
pub fn mp_encoder_encode<H: Host>(
    h: &mut H,
    p: &mut EncoderContext,
    ctx: &EncodeLavcContext,
    frame: Option<AvFrame>,
) -> bool {
    let status = h.avcodec_send_frame(p.encoder, frame);
    if status < 0 {
        if frame.is_some() && status == AVERROR_EOF {
            mp_msg_text(
                h,
                p.log,
                MSGL_ERR,
                b"new data after sending EOF to encoder\n",
            );
        }
        report_failure(h, p, frame);
        return false;
    }
    let mut status = receive_packet(h, p);
    while status >= 0 {
        write_stats(h, p);
        add_received_packet(h, p, ctx);
        status = receive_packet(h, p);
    }
    if status == AVERROR_EAGAIN {
        return true;
    }
    if status == AVERROR_EOF {
        write_stats(h, p);
        return true;
    }
    report_failure(h, p, frame);
    false
}

/// `avcodec_receive_packet` in the loop of [`mp_encoder_encode`].
fn receive_packet<H: Host>(h: &mut H, p: &mut EncoderContext) -> i32 {
    assert!(p.pkt.is_some());
    match &mut p.pkt {
        Some(packet) => h.avcodec_receive_packet(p.encoder, packet),
        None => AVERROR_EAGAIN,
    }
}

/// The block of [`mp_encoder_encode`] for the log of the first pass.
fn write_stats<H: Host>(h: &mut H, p: &EncoderContext) {
    if p.twopass_bytebuffer.id == 0 {
        return;
    }
    if let Some(stats_out) = h.avctx_stats_out(p.encoder) {
        h.stream_write_buffer(p.twopass_bytebuffer, &stats_out);
    }
}

/// `encode_lavc_add_packet(p->mux_stream, packet)`.
fn add_received_packet<H: Host>(h: &mut H, p: &mut EncoderContext, ctx: &EncodeLavcContext) {
    assert!(p.mux_stream.is_some());
    if let Some(dst) = &p.mux_stream {
        if let Some(packet) = &mut p.pkt {
            encode_lavc_add_packet(h, ctx, dst, packet);
        }
    }
}

/// The end of [`mp_encoder_encode`] at `fail`.
fn report_failure<H: Host>(h: &mut H, p: &EncoderContext, frame: Option<AvFrame>) {
    let at = match frame {
        Some(frame) => {
            let time_base = h.avctx_time_base(p.encoder);
            av_ts_make_time_string(frame.pts, time_base)
        }
        None => b"EOF".to_vec(),
    };
    mp_msg_str(h, p.log, MSGL_ERR, b"error encoding at %s\n", &at);
}

/// Whether the file of `options` is the standard output.
fn writes_to_stdout(options: &EncodeOpts) -> bool {
    match &options.file {
        Some(file) => {
            strcmp(file, b"-") == 0
                || strcmp(file, b"/dev/stdout") == 0
                || strcmp(file, b"pipe:") == 0
                || strcmp(file, b"pipe:1") == 0
        }
        None => false,
    }
}

/// `mp_encoder_update_log`.
pub fn mp_encoder_update_log<H: Host>(h: &mut H, global: MpvGlobal) {
    let options = h.mp_get_encode_opts(global);
    if writes_to_stdout(&options) {
        h.mp_msg_force_stderr(global, true);
    }
}
