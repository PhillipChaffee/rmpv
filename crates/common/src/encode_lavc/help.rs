//! The help texts of `encode_lavc.c`: the formats, codecs and options that
//! `FFmpeg` has for an output.

use rmpv_misc::clib::strcmp;
use rmpv_misc::cprintf::CArg;

use super::{EncodeOpts, opt_bytes};
use crate::clib::vsnprintf;
use crate::ffmpeg::{
    AV_OPT_FLAG_AUDIO_PARAM, AV_OPT_FLAG_ENCODING_PARAM, AV_OPT_FLAG_VIDEO_PARAM,
    AV_OPT_TYPE_BINARY, AV_OPT_TYPE_CONST, AV_OPT_TYPE_DOUBLE, AV_OPT_TYPE_FLAGS,
    AV_OPT_TYPE_FLOAT, AV_OPT_TYPE_INT, AV_OPT_TYPE_INT64, AV_OPT_TYPE_RATIONAL,
    AV_OPT_TYPE_STRING, AVMEDIA_TYPE_AUDIO, AVMEDIA_TYPE_VIDEO, AvCodec, AvObject, AvOption,
    AvOutputFormat,
};
use crate::host::{Host, mp_msg_str, mp_msg_text};
use crate::msg::{MSGL_INFO, MpLog};

/// The size of `optbuf`.
const OPTBUF_SIZE: usize = 32;

/// `mp_info(log, text)`.
fn info<H: Host>(h: &mut H, log: MpLog, text: &[u8]) {
    mp_msg_text(h, log, MSGL_INFO, text);
}

/// `mp_info(log, fmt, s)`.
fn info_str<H: Host>(h: &mut H, log: MpLog, fmt: &[u8], s: &[u8]) {
    mp_msg_str(h, log, MSGL_INFO, fmt, s);
}

/// The line of a format or a codec in the lists of [`encode_lavc_showhelp`].
fn info_entry<H: Host>(
    h: &mut H,
    log: MpLog,
    fmt: &[u8],
    name: &[u8],
    long_name: &Option<Vec<u8>>,
) {
    let long_name = or_empty(long_name);
    h.mp_msg(
        log,
        MSGL_INFO,
        fmt,
        &[CArg::Str(Some(name)), CArg::Str(Some(&long_name))],
    );
}

/// Whether the loop of [`encode_lavc_printoptions`] prints the option. Flags
/// of 0 mean that `FFmpeg` has not filled them in.
///
/// # Panics
///
/// If a constant has no `unit`, which the C reads without a test.
fn is_listed(opt: &AvOption, unit: Option<&[u8]>, filter_and: i32, filter_eq: i32) -> bool {
    if opt.flags != 0 && opt.flags & filter_and != filter_eq {
        return false;
    }
    let is_const = opt.r#type == AV_OPT_TYPE_CONST;
    let unit = match unit {
        Some(unit) => unit,
        None => return !is_const,
    };
    if !is_const {
        return false;
    }
    assert!(opt.unit.is_some());
    match &opt.unit {
        Some(opt_unit) => strcmp(unit, opt_unit) == 0,
        None => false,
    }
}

/// The name of an option as [`encode_lavc_printoptions`] shows it, in the 32
/// bytes of the C's buffer.
fn shown_name(opt: &AvOption) -> Vec<u8> {
    match opt.r#type {
        AV_OPT_TYPE_FLAGS => in_optbuf(b"%s=<flags>", &opt.name),
        AV_OPT_TYPE_INT => in_optbuf(b"%s=<int>", &opt.name),
        AV_OPT_TYPE_INT64 => in_optbuf(b"%s=<int64>", &opt.name),
        AV_OPT_TYPE_DOUBLE => in_optbuf(b"%s=<double>", &opt.name),
        AV_OPT_TYPE_FLOAT => in_optbuf(b"%s=<float>", &opt.name),
        AV_OPT_TYPE_STRING => in_optbuf(b"%s=<string>", &opt.name),
        AV_OPT_TYPE_RATIONAL => in_optbuf(b"%s=<rational>", &opt.name),
        AV_OPT_TYPE_BINARY => in_optbuf(b"%s=<binary>", &opt.name),
        AV_OPT_TYPE_CONST => in_optbuf(b"  [+-]%s", &opt.name),
        _ => in_optbuf(b"%s", &opt.name),
    }
}

/// `snprintf(optbuf, sizeof(optbuf), fmt, name)`.
fn in_optbuf(fmt: &[u8], name: &[u8]) -> Vec<u8> {
    let mut optbuf = [0; OPTBUF_SIZE];
    let _ = vsnprintf(&mut optbuf, OPTBUF_SIZE, fmt, &[CArg::Str(Some(name))]);
    optbuf.to_vec()
}

/// The lines of [`encode_lavc_printoptions`] for one option.
fn print_option<H: Host>(h: &mut H, log: MpLog, opt: &AvOption, indent: &[u8]) {
    info_str(h, log, b"%s", indent);
    info_str(h, log, b"%-32s ", &shown_name(opt));
    if let Some(help) = &opt.help {
        info_str(h, log, b" %s", help);
    }
    info(h, log, b"\n");
}

/// `encode_lavc_printoptions`. `None` is NULL for `unit`.
///
/// # Panics
///
/// As [`is_listed`]. No option of the pinned `FFmpeg` is such a constant.
#[expect(
    clippy::too_many_arguments,
    reason = "the host and the seven parameters of the C"
)]
pub fn encode_lavc_printoptions<H: Host>(
    h: &mut H,
    log: MpLog,
    obj: AvObject,
    indent: &[u8],
    subindent: &[u8],
    unit: Option<&[u8]>,
    filter_and: i32,
    filter_eq: i32,
) {
    let mut prev = 0;
    while let Some(opt) = h.av_opt_next(obj, prev) {
        prev = opt.ptr;
        if is_listed(&opt, unit, filter_and, filter_eq) {
            print_option(
                h,
                log,
                &opt,
                if unit.is_some() { subindent } else { indent },
            );
            if opt.unit.is_some() && opt.r#type != AV_OPT_TYPE_CONST {
                let unit = opt_bytes(&opt.unit);
                encode_lavc_printoptions(
                    h, log, obj, indent, subindent, unit, filter_and, filter_eq,
                );
            }
        }
    }
}

/// `CHECKS(s)`.
fn asks_help(s: &Option<Vec<u8>>) -> bool {
    match s {
        Some(s) => strcmp(s, b"help") == 0,
        None => false,
    }
}

/// `CHECKV(strv)`.
fn list_asks_help(strv: &[Vec<u8>]) -> bool {
    !strv.is_empty() && strcmp(&strv[0], b"help") == 0
}

/// `encode_lavc_showhelp`.
pub fn encode_lavc_showhelp<H: Host>(h: &mut H, log: MpLog, opts: &EncodeOpts) -> bool {
    let mut help_output = false;
    if asks_help(&opts.format) {
        help_output = true;
        show_formats(h, log);
    }
    if list_asks_help(&opts.fopts) {
        help_output = true;
        show_format_options(h, log);
    }
    if list_asks_help(&opts.vopts) {
        help_output = true;
        show_codec_options(h, log, true, &opts.vcodec);
    }
    if list_asks_help(&opts.aopts) {
        help_output = true;
        show_codec_options(h, log, false, &opts.acodec);
    }
    if asks_help(&opts.vcodec) {
        help_output = true;
        show_codecs(h, log, true);
    }
    if asks_help(&opts.acodec) {
        help_output = true;
        show_codecs(h, log, false);
    }
    help_output
}

/// The string, or an empty one for NULL.
fn or_empty(s: &Option<Vec<u8>>) -> Vec<u8> {
    match s {
        Some(s) => s.to_vec(),
        None => Vec::new(),
    }
}

/// The block of [`encode_lavc_showhelp`] for `--of=help`.
fn show_formats<H: Host>(h: &mut H, log: MpLog) {
    info(h, log, b"Available output formats:\n");
    let mut iter = 0;
    while let Some(c) = h.av_muxer_iterate(&mut iter) {
        info_entry(h, log, b"  --of=%-13s %s\n", &c.name, &c.long_name);
    }
}

/// The block of [`encode_lavc_showhelp`] for `--ofopts=help`.
fn show_format_options<H: Host>(h: &mut H, log: MpLog) {
    let c = h.avformat_alloc_context();
    info(h, log, b"Available output format ctx->options:\n");
    print_format_options(h, log, AvObject { id: c.id });
    h.avformat_free_context(c);
    let mut iter = 0;
    while let Some(format) = h.av_muxer_iterate(&mut iter) {
        show_options_of_format(h, log, &format);
    }
}

/// The body of the loop in [`show_format_options`].
fn show_options_of_format<H: Host>(h: &mut H, log: MpLog, format: &AvOutputFormat) {
    if let Some(priv_class) = format.priv_class {
        info_str(h, log, b"Additionally, for --of=%s:\n", &format.name);
        print_format_options(h, log, priv_class);
    }
}

/// The call of [`encode_lavc_printoptions`] for a format.
fn print_format_options<H: Host>(h: &mut H, log: MpLog, obj: AvObject) {
    encode_lavc_printoptions(
        h,
        log,
        obj,
        b"  --ofopts=",
        &[b' '; 11],
        None,
        AV_OPT_FLAG_ENCODING_PARAM,
        AV_OPT_FLAG_ENCODING_PARAM,
    );
}

/// The block of [`encode_lavc_showhelp`] for `--ovcopts=help`, and that for
/// `--oacopts=help` if `video` is false. `wanted` is the option `ovc` or
/// `oac`.
fn show_codec_options<H: Host>(h: &mut H, log: MpLog, video: bool, wanted: &Option<Vec<u8>>) {
    let c = h.avcodec_alloc_context3(&None);
    if video {
        info(h, log, b"Available output video codec ctx->options:\n");
    } else {
        info(h, log, b"Available output audio codec ctx->options:\n");
    }
    print_codec_options(h, log, video, AvObject { id: c.id }, &[b' '; 12]);
    h.av_free_avctx(c);
    let mut iter = 0;
    while let Some(codec) = h.av_codec_iterate(&mut iter) {
        if is_encoder_of(&codec, video) && is_wanted(&codec, wanted) {
            show_options_of_codec(h, log, video, &codec);
        }
    }
}

/// Whether the codec is an encoder, and for video or audio as `video` says.
fn is_encoder_of(codec: &AvCodec, video: bool) -> bool {
    if video {
        codec.is_encoder && codec.r#type == AVMEDIA_TYPE_VIDEO
    } else {
        codec.is_encoder && codec.r#type == AVMEDIA_TYPE_AUDIO
    }
}

/// Whether the user asked for this codec, or for all.
fn is_wanted(codec: &AvCodec, wanted: &Option<Vec<u8>>) -> bool {
    match wanted {
        Some(wanted) => wanted.is_empty() || strcmp(wanted, &codec.name) == 0,
        None => true,
    }
}

/// The options of one codec in [`show_codec_options`]. Those of a codec for
/// audio have an indent that is one shorter, as in C.
fn show_options_of_codec<H: Host>(h: &mut H, log: MpLog, video: bool, codec: &AvCodec) {
    if let Some(priv_class) = codec.priv_class {
        if video {
            info_str(h, log, b"Additionally, for --ovc=%s:\n", &codec.name);
            print_codec_options(h, log, video, priv_class, &[b' '; 12]);
        } else {
            info_str(h, log, b"Additionally, for --oac=%s:\n", &codec.name);
            print_codec_options(h, log, video, priv_class, &[b' '; 11]);
        }
    }
}

/// The call of [`encode_lavc_printoptions`] for a codec.
fn print_codec_options<H: Host>(
    h: &mut H,
    log: MpLog,
    video: bool,
    obj: AvObject,
    subindent: &[u8],
) {
    if video {
        let flags = AV_OPT_FLAG_ENCODING_PARAM | AV_OPT_FLAG_VIDEO_PARAM;
        encode_lavc_printoptions(h, log, obj, b"  --ovcopts=", subindent, None, flags, flags);
    } else {
        let flags = AV_OPT_FLAG_ENCODING_PARAM | AV_OPT_FLAG_AUDIO_PARAM;
        encode_lavc_printoptions(h, log, obj, b"  --oacopts=", subindent, None, flags, flags);
    }
}

/// The blocks of [`encode_lavc_showhelp`] for `--ovc=help` and `--oac=help`.
fn show_codecs<H: Host>(h: &mut H, log: MpLog, video: bool) {
    if video {
        info(h, log, b"Available output video codecs:\n");
    } else {
        info(h, log, b"Available output audio codecs:\n");
    }
    let mut iter = 0;
    while let Some(c) = h.av_codec_iterate(&mut iter) {
        if is_encoder_of(&c, video) {
            show_codec(h, log, video, &c);
        }
    }
}

/// The line of one codec in [`show_codecs`].
fn show_codec<H: Host>(h: &mut H, log: MpLog, video: bool, c: &AvCodec) {
    if video {
        info_entry(h, log, b"  --ovc=%-12s %s\n", &c.name, &c.long_name);
    } else {
        info_entry(h, log, b"  --oac=%-12s %s\n", &c.name, &c.long_name);
    }
}
