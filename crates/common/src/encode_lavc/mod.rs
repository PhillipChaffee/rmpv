//! Port of mpv's `common/encode_lavc.c`: writes the output of a player to a
//! file (`--o`).
//!
//! This module has the context, which owns the muxer. [`encoder`] has the
//! encoder of one stream, and [`help`] the texts of `--ovcopts=help` and the
//! like.
//!
//! The thread of the player and those of the audio and the video output use
//! one context. [`EncodeLavcContext`] is the part of it that does not change
//! after [`encode_lavc_init`]. What its lock guards is [`EncodePriv`]:
//! [`Host::encode_lock`] hands it out and [`Host::encode_unlock`] takes it
//! back. Between the two another thread may have changed it.

pub mod encoder;
pub mod help;

pub use encoder::{
    EncoderContext, EncoderStreamInfo, encode_lavc_stream_type_ok, encoder_2pass_prepare,
    encoder_destroy, find_codec_for, mp_encoder_context_alloc, mp_encoder_encode,
    mp_encoder_get_mux_timebase_unlocked, mp_encoder_init_codec_and_muxer, mp_encoder_update_log,
};
pub use help::{encode_lavc_printoptions, encode_lavc_showhelp};

use rmpv_misc::clib::{double_eq, strcmp};
use rmpv_misc::cprintf::CArg;

use crate::av_common::{mp_avdict_print_unset, mp_set_avdict, mp_to_av_stream_type};
use crate::avutil::{AvDictionary, AvRational, av_dict_free, av_dict_new};
use crate::cdouble::{
    double_add, double_div, double_from_i64, double_lt, double_mul, double_sub, double_to_float,
    float_to_double,
};
use crate::clib::vsnprintf;
use crate::common::MP_NOPTS_VALUE;
use crate::demux::stream_type_name;
use crate::ffmpeg::{
    AVFMT_NOFILE, AVIO_FLAG_WRITE, AVMEDIA_TYPE_AUDIO, AVMEDIA_TYPE_VIDEO, AvFormatContext,
    AvOutputFormat, AvPacket, AvStream, av_packet_rescale_ts,
};
use crate::global::MpvGlobal;
use crate::host::{Host, mp_msg_str, mp_msg_text};
use crate::msg::{MSGL_ERR, MSGL_FATAL, MSGL_INFO, MSGL_V, MSGL_WARN, MpLog};
use crate::tags::{MpTags, mp_tags_dup, mp_tags_new, mp_tags_remove_str, mp_tags_set_str};

/// The `double` 1.
const ONE: u64 = 0x3ff0_0000_0000_0000;
/// The `double` 60.
const SIXTY: u64 = 0x404e_0000_0000_0000;
/// The `double` 1048576.
const MEGA: u64 = 0x4130_0000_0000_0000;
/// The `double` 0.0001.
const MIN_POSITION: u64 = 0x3f1a_36e2_eb1c_432d;

/// `struct encode_opts` of `encode.h`. A list is empty for NULL, and is
/// without the NULL at its end.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct EncodeOpts {
    /// `file`, `--o`.
    pub file: Option<Vec<u8>>,
    /// `format`, `--of`.
    pub format: Option<Vec<u8>>,
    /// `fopts`, `--ofopts`: pairs of a key and a value.
    pub fopts: Vec<Vec<u8>>,
    /// `vcodec`, `--ovc`.
    pub vcodec: Option<Vec<u8>>,
    /// `vopts`, `--ovcopts`: pairs of a key and a value.
    pub vopts: Vec<Vec<u8>>,
    /// `acodec`, `--oac`.
    pub acodec: Option<Vec<u8>>,
    /// `aopts`, `--oacopts`: pairs of a key and a value.
    pub aopts: Vec<Vec<u8>>,
    /// `rawts`, `--orawts`.
    pub rawts: bool,
    /// `copy_metadata`, `--ocopy-metadata`.
    pub copy_metadata: bool,
    /// `set_metadata`, `--oset-metadata`: pairs of a key and a value.
    pub set_metadata: Vec<Vec<u8>>,
    /// `remove_metadata`, `--oremove-metadata`.
    pub remove_metadata: Vec<Vec<u8>>,
}

/// The `defaults` of `encode_config`.
#[must_use]
pub fn encode_opts_new() -> EncodeOpts {
    EncodeOpts {
        file: None,
        format: None,
        fopts: Vec::new(),
        vcodec: None,
        vopts: Vec::new(),
        acodec: None,
        aopts: Vec::new(),
        rawts: false,
        copy_metadata: true,
        set_metadata: Vec::new(),
        remove_metadata: Vec::new(),
    }
}

/// `mp_mutex` of the context, the number of the lock.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct EncodeLock {
    /// The number.
    pub id: u64,
}

/// `struct stream *` of `stream/stream.h`: the number of the stream, 0 for
/// NULL.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct Stream {
    /// The number.
    pub id: u64,
}

/// `struct encode_lavc_context`, the part that does not change after
/// [`encode_lavc_init`]. Its `filename` is missing, because nothing uses it.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct EncodeLavcContext {
    /// `global`.
    pub global: MpvGlobal,
    /// `options`.
    pub options: EncodeOpts,
    /// `log`, and the `log` of `struct encode_priv`.
    pub log: MpLog,
    /// `oformat`. It is NULL only inside [`encode_lavc_init`].
    pub oformat: Option<AvOutputFormat>,
    /// `lock`.
    pub lock: EncodeLock,
}

/// What `encode_lavc_context.lock` guards: `struct encode_priv`, and the last
/// two fields of `struct encode_lavc_context`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct EncodePriv {
    /// `failed`.
    pub failed: bool,
    /// `metadata`, `None` for NULL.
    pub metadata: Option<MpTags>,
    /// `muxer`.
    pub muxer: AvFormatContext,
    /// `header_written`.
    pub header_written: bool,
    /// `streams`.
    pub streams: Vec<MuxStream>,
    /// `t0`, the bits of a `double`.
    pub t0: u64,
    /// `abytes`.
    pub abytes: i64,
    /// `vbytes`.
    pub vbytes: i64,
    /// `frames`.
    pub frames: u32,
    /// `audioseconds`, the bits of a `double`.
    pub audioseconds: u64,
    /// `next_in_pts` of the context, the bits of a `double`.
    pub next_in_pts: u64,
    /// `discontinuity_pts_offset` of the context, the bits of a `double`.
    pub discontinuity_pts_offset: u64,
}

/// `struct mux_stream`. Its `ctx` is the context it is in.
///
/// A `struct mux_stream *` of an encoder is a copy: once the encoder has the
/// pointer, no field changes.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MuxStream {
    /// `index`.
    pub index: i32,
    /// `name`. Every name fits in the 80 bytes of the C.
    pub name: Vec<u8>,
    /// `codec_type`.
    pub codec_type: i32,
    /// `encoder_timebase`.
    pub encoder_timebase: AvRational,
    /// `st`.
    pub st: AvStream,
}

/// `talloc_zero(ctx, struct encode_priv)`.
#[must_use]
pub fn encode_priv_new() -> EncodePriv {
    EncodePriv {
        failed: false,
        metadata: None,
        muxer: AvFormatContext { id: 0 },
        header_written: false,
        streams: Vec::new(),
        t0: 0,
        abytes: 0,
        vbytes: 0,
        frames: 0,
        audioseconds: 0,
        next_in_pts: 0,
        discontinuity_pts_offset: 0,
    }
}

/// The string as a view.
fn opt_bytes(s: &Option<Vec<u8>>) -> Option<&[u8]> {
    match s {
        Some(s) => Some(&s[..]),
        None => None,
    }
}

/// `s && s[0]`.
fn is_given(s: &Option<Vec<u8>>) -> bool {
    match s {
        Some(s) => !s.is_empty(),
        None => false,
    }
}

/// `ctx->options->file`, and `pipe:1` for `-`.
fn output_name(options: &EncodeOpts) -> Vec<u8> {
    assert!(options.file.is_some());
    match &options.file {
        Some(file) => {
            if strcmp(file, b"-") == 0 {
                b"pipe:1".to_vec()
            } else {
                file.to_vec()
            }
        }
        None => Vec::new(),
    }
}

/// `encode_lavc_init`, `None` for NULL.
///
/// # Panics
///
/// If the option `o` is not set, on which the C crashes, and if `FFmpeg` has
/// no memory, where the C calls `abort`.
pub fn encode_lavc_init<H: Host>(h: &mut H, global: MpvGlobal) -> Option<EncodeLavcContext> {
    let options = h.mp_get_encode_opts(global);
    let parent = h.global_log(global);
    let log = h.mp_log_new(parent, b"encode");
    let lock = h.encode_lock_init(encode_priv_new());
    let mut ctx = EncodeLavcContext {
        global,
        options,
        log,
        oformat: None,
        lock,
    };
    let filename = output_name(&ctx.options);
    encode_lavc_discontinuity(h, Some(&ctx));

    let muxer = h.avformat_alloc_context();
    assert!(muxer.id != 0);
    let short_name = if is_given(&ctx.options.format) {
        opt_bytes(&ctx.options.format)
    } else {
        None
    };
    let oformat = h.av_guess_format(short_name, &filename);
    let found = set_up_muxer(h, global, log, muxer, &oformat, &filename);

    let mut p = h.encode_take(lock);
    p.muxer = muxer;
    p.failed = !found;
    h.encode_put(lock, p);
    ctx.oformat = oformat;
    if !found {
        encode_lavc_free(h, Some(ctx));
        return None;
    }
    Some(ctx)
}

/// The rest of [`encode_lavc_init`], once it has looked for the format: false
/// where the C jumps to `fail`.
fn set_up_muxer<H: Host>(
    h: &mut H,
    global: MpvGlobal,
    log: MpLog,
    muxer: AvFormatContext,
    oformat: &Option<AvOutputFormat>,
    filename: &[u8],
) -> bool {
    match oformat {
        Some(oformat) => h.avformat_set_oformat(muxer, oformat),
        None => {
            mp_msg_text(h, log, MSGL_FATAL, b"format not found\n");
            return false;
        }
    }
    let path = h.mp_get_user_path(global, filename);
    let url = h.av_strdup(&path);
    assert!(url.is_some());
    if let Some(url) = url {
        h.avformat_set_url(muxer, url);
    }
    true
}

/// `encode_lavc_set_metadata`.
pub fn encode_lavc_set_metadata<H: Host>(h: &mut H, ctx: &EncodeLavcContext, metadata: &MpTags) {
    let mut p = h.encode_lock(ctx.lock);
    let mut tags = if ctx.options.copy_metadata {
        mp_tags_dup(metadata)
    } else {
        mp_tags_new()
    };
    set_user_metadata(h, ctx, &mut tags);
    remove_user_metadata(h, ctx, &mut tags);
    p.metadata = Some(tags);
    h.encode_unlock(ctx.lock, p);
}

/// The block of [`encode_lavc_set_metadata`] for `set_metadata`.
fn set_user_metadata<H: Host>(h: &mut H, ctx: &EncodeLavcContext, t: &mut MpTags) {
    let kv = &ctx.options.set_metadata;
    let mut n = 0;
    while n * 2 + 1 < kv.len() {
        h.mp_msg(
            ctx.log,
            MSGL_V,
            b"setting metadata value '%s' for key '%s'\n",
            &[CArg::Str(Some(&kv[n * 2])), CArg::Str(Some(&kv[n * 2 + 1]))],
        );
        mp_tags_set_str(t, &kv[n * 2], &kv[n * 2 + 1]);
        n += 1;
    }
}

/// The block of [`encode_lavc_set_metadata`] for `remove_metadata`.
fn remove_user_metadata<H: Host>(h: &mut H, ctx: &EncodeLavcContext, t: &mut MpTags) {
    let k = &ctx.options.remove_metadata;
    let mut n = 0;
    while n < k.len() {
        mp_msg_str(h, ctx.log, MSGL_V, b"removing metadata key '%s'\n", &k[n]);
        mp_tags_remove_str(t, &k[n]);
        n += 1;
    }
}

/// `encode_lavc_free`. `None` stands for NULL.
pub fn encode_lavc_free<H: Host>(h: &mut H, ctx: Option<EncodeLavcContext>) -> bool {
    let ctx = match ctx {
        Some(ctx) => ctx,
        None => return true,
    };
    let mut p = h.encode_take(ctx.lock);
    if !p.failed && !p.header_written {
        mp_msg_text(h, ctx.log, MSGL_FATAL, b"no data written to target file\n");
        p.failed = true;
    }
    if !p.failed && p.header_written {
        finish_file(h, ctx.log, &p);
    }
    let closed = h.avio_closep(p.muxer) >= 0;
    if !closed && !p.failed {
        mp_msg_text(h, ctx.log, MSGL_ERR, b"Closing file failed\n");
        p.failed = true;
    }
    h.avformat_free_context(p.muxer);

    let res = !p.failed;
    h.encode_lock_destroy(ctx.lock, p);
    h.talloc_free_log(ctx.log);
    res
}

/// The block of [`encode_lavc_free`] for a file with a header.
fn finish_file<H: Host>(h: &mut H, log: MpLog, p: &EncodePriv) {
    if h.av_write_trailer(p.muxer) < 0 {
        mp_msg_text(h, log, MSGL_ERR, b"error writing trailer\n");
    }
    h.mp_msg(
        log,
        MSGL_INFO,
        b"video: encoded %lld bytes\n",
        &[CArg::Long(p.vbytes)],
    );
    h.mp_msg(
        log,
        MSGL_INFO,
        b"audio: encoded %lld bytes\n",
        &[CArg::Long(p.abytes)],
    );
    let pb = h.avformat_pb(p.muxer);
    let size = h.avio_size(pb);
    h.mp_msg(
        log,
        MSGL_INFO,
        b"muxing overhead %lld bytes\n",
        &[CArg::Long(size - p.vbytes - p.abytes)],
    );
}

/// `maybe_init_muxer`, which the C calls with the lock held.
///
/// # Panics
///
/// If the muxer has no format. [`encode_lavc_init`] sets it.
pub fn maybe_init_muxer<H: Host>(h: &mut H, ctx: &EncodeLavcContext, p: &mut EncodePriv) {
    if p.header_written || p.failed {
        return;
    }
    let mut n = 0;
    while n < p.streams.len() {
        if p.streams[n].st.id == 0 {
            return;
        }
        n += 1;
    }
    let oformat = h.avformat_oformat(p.muxer);
    assert!(oformat.is_some());
    if let Some(oformat) = oformat {
        if open_muxer(h, ctx, p, &oformat) {
            p.header_written = true;
        } else {
            p.failed = true;
        }
    }
}

/// The part of [`maybe_init_muxer`] that opens the file and writes its
/// header: false where the C jumps to `failed`.
fn open_muxer<H: Host>(
    h: &mut H,
    ctx: &EncodeLavcContext,
    p: &mut EncodePriv,
    oformat: &AvOutputFormat,
) -> bool {
    if oformat.flags & AVFMT_NOFILE == 0 && !open_file(h, ctx.log, p.muxer) {
        return false;
    }
    p.t0 = h.mp_time_sec();
    h.mp_msg(
        ctx.log,
        MSGL_INFO,
        b"Opening muxer: %s [%s]\n",
        &[
            CArg::Str(opt_bytes(&oformat.long_name)),
            CArg::Str(Some(&oformat.name)),
        ],
    );
    if let Some(t) = &p.metadata {
        copy_metadata(h, p.muxer, t);
    }
    let mut opts = av_dict_new();
    mp_set_avdict(&mut opts, &ctx.options.fopts);
    write_header(h, ctx.log, p.muxer, opts)
}

/// The block of [`maybe_init_muxer`] for a format that writes a file.
fn open_file<H: Host>(h: &mut H, log: MpLog, muxer: AvFormatContext) -> bool {
    let url = h.avformat_url(muxer);
    mp_msg_str(h, log, MSGL_INFO, b"Opening output file: %s\n", &url);
    if h.avio_open(muxer, &url, AVIO_FLAG_WRITE) < 0 {
        mp_msg_str(h, log, MSGL_FATAL, b"could not open '%s'\n", &url);
        return false;
    }
    true
}

/// The loop of [`maybe_init_muxer`] over `metadata`.
fn copy_metadata<H: Host>(h: &mut H, muxer: AvFormatContext, t: &MpTags) {
    let mut i = 0;
    while i < t.keys.len() {
        h.avformat_set_metadata(muxer, &t.keys[i], &t.values[i]);
        i += 1;
    }
}

/// The end of [`maybe_init_muxer`], whose dictionary is `opts`.
fn write_header<H: Host>(
    h: &mut H,
    log: MpLog,
    muxer: AvFormatContext,
    opts: AvDictionary,
) -> bool {
    let mut options = Some(opts);
    if h.avformat_write_header(muxer, &mut options) < 0 {
        mp_msg_text(h, log, MSGL_FATAL, b"Failed to initialize muxer.\n");
        return false;
    }
    if let Some(opts) = &mut options {
        mp_avdict_print_unset(h, log, MSGL_WARN, opts);
        av_dict_free(opts);
    }
    true
}

/// `find_mux_stream`, which the C calls with the lock held: the index of the
/// stream, `None` for NULL.
#[must_use]
pub fn find_mux_stream(p: &EncodePriv, codec_type: i32) -> Option<usize> {
    let mut n = 0;
    while n < p.streams.len() {
        if p.streams[n].codec_type == codec_type {
            return Some(n);
        }
        n += 1;
    }
    None
}

/// `encode_lavc_expect_stream`.
pub fn encode_lavc_expect_stream<H: Host>(h: &mut H, ctx: &EncodeLavcContext, r#type: i32) {
    let mut p = h.encode_lock(ctx.lock);
    let codec_type = mp_to_av_stream_type(r#type);
    if find_mux_stream(&p, codec_type).is_none() {
        if p.header_written {
            mp_msg_text(
                h,
                ctx.log,
                MSGL_ERR,
                b"Cannot add a stream during encoding.\n",
            );
            p.failed = true;
        } else {
            let index = p.streams.len() as i32;
            p.streams.push(MuxStream {
                index,
                name: stream_type_name(r#type),
                codec_type,
                encoder_timebase: AvRational { num: 0, den: 0 },
                st: AvStream { id: 0 },
            });
        }
    }
    h.encode_unlock(ctx.lock, p);
}

/// `encode_lavc_add_stream`. The C writes the stream to `enc->mux_stream`;
/// where it fails it leaves that field as it was, and returns `None` here.
///
/// # Panics
///
/// If `FFmpeg` has no memory, where the C calls `abort`.
pub fn encode_lavc_add_stream<H: Host>(
    h: &mut H,
    ctx: &EncodeLavcContext,
    info: &EncoderStreamInfo,
) -> Option<MuxStream> {
    let mut p = h.encode_lock(ctx.lock);
    let added = match find_mux_stream(&p, info.codecpar.codec_type) {
        Some(n) => add_mux_stream(h, ctx, &mut p, n, info),
        None => {
            mp_msg_text(h, ctx.log, MSGL_ERR, b"Cannot add a stream at runtime.\n");
            p.failed = true;
            None
        }
    };
    h.encode_unlock(ctx.lock, p);
    added
}

/// The part of [`encode_lavc_add_stream`] for the stream `n`.
fn add_mux_stream<H: Host>(
    h: &mut H,
    ctx: &EncodeLavcContext,
    p: &mut EncodePriv,
    n: usize,
    info: &EncoderStreamInfo,
) -> Option<MuxStream> {
    if p.streams[n].st.id != 0 {
        mp_msg_text(
            h,
            ctx.log,
            MSGL_ERR,
            b"Encoder was reinitialized; this is not allowed.\n",
        );
        p.failed = true;
        return None;
    }
    let st = h.avformat_new_stream(p.muxer);
    assert!(st.id != 0);
    p.streams[n].st = st;
    p.streams[n].encoder_timebase = info.timebase;
    h.av_stream_set_time_base(st, info.timebase);
    if info.codecpar.codec_type == AVMEDIA_TYPE_VIDEO {
        h.av_stream_set_sample_aspect_ratio(st, info.codecpar.sample_aspect_ratio);
    }
    let copied = h.av_stream_codecpar_copy(st, &info.codecpar) >= 0;
    assert!(copied);
    let dst = MuxStream {
        index: p.streams[n].index,
        name: p.streams[n].name.to_vec(),
        codec_type: p.streams[n].codec_type,
        encoder_timebase: info.timebase,
        st,
    };
    maybe_init_muxer(h, ctx, p);
    Some(dst)
}

/// `encode_lavc_add_packet`.
///
/// # Panics
///
/// If the stream is not in the muxer, where an `mp_assert` of the C fails.
pub fn encode_lavc_add_packet<H: Host>(
    h: &mut H,
    ctx: &EncodeLavcContext,
    dst: &MuxStream,
    pkt: &mut AvPacket,
) {
    assert!(dst.st.id != 0);
    let mut p = h.encode_lock(ctx.lock);
    let written = write_packet(h, ctx, &mut p, dst, pkt);
    h.encode_unlock(ctx.lock, p);
    if !written {
        h.av_packet_unref(pkt);
    }
}

/// The part of [`encode_lavc_add_packet`] under the lock: false where the C
/// jumps to `done`.
fn write_packet<H: Host>(
    h: &mut H,
    ctx: &EncodeLavcContext,
    p: &mut EncodePriv,
    dst: &MuxStream,
    pkt: &mut AvPacket,
) -> bool {
    if p.failed {
        return false;
    }
    if !p.header_written {
        mp_msg_text(
            h,
            ctx.log,
            MSGL_ERR,
            b"Encoder trying to write packet before muxer was initialized.\n",
        );
        p.failed = true;
        return false;
    }
    pkt.stream_index = h.av_stream_index(dst.st);
    let st = h.avformat_stream(p.muxer, pkt.stream_index);
    assert!(st.id == dst.st.id);

    let time_base = h.av_stream_time_base(dst.st);
    av_packet_rescale_ts(pkt, dst.encoder_timebase, time_base);
    let codec_type = h.av_stream_codec_type(dst.st);
    count_packet(p, codec_type, pkt, time_base);

    if h.av_interleaved_write_frame(p.muxer, pkt) < 0 {
        mp_msg_text(h, ctx.log, MSGL_ERR, b"Writing packet failed.\n");
        p.failed = true;
    }
    true
}

/// The `switch` of [`encode_lavc_add_packet`].
fn count_packet(p: &mut EncodePriv, codec_type: i32, pkt: &AvPacket, time_base: AvRational) {
    match codec_type {
        AVMEDIA_TYPE_VIDEO => {
            p.vbytes += pkt.size as i64;
            p.frames = p.frames.wrapping_add(1);
        }
        AVMEDIA_TYPE_AUDIO => {
            p.abytes += pkt.size as i64;
            let num = double_from_i64(time_base.num as i64);
            let den = double_from_i64(time_base.den as i64);
            let units = double_mul(double_from_i64(pkt.duration), num);
            p.audioseconds = double_add(p.audioseconds, double_div(units, den));
        }
        _ => {}
    }
}

/// `encode_lavc_discontinuity`. `None` stands for NULL.
pub fn encode_lavc_discontinuity<H: Host>(h: &mut H, ctx: Option<&EncodeLavcContext>) {
    if let Some(ctx) = ctx {
        let mut p = h.encode_lock(ctx.lock);
        p.discontinuity_pts_offset = MP_NOPTS_VALUE;
        h.encode_unlock(ctx.lock, p);
    }
}

/// `encode_lavc_getstatus`. `None` stands for NULL. `relative_position` is
/// the bits of a `float`, and `buf` has room for `bufsize` bytes.
///
/// # Panics
///
/// If `bufsize` is not positive. The C then writes before `buf`.
pub fn encode_lavc_getstatus<H: Host>(
    h: &mut H,
    ctx: Option<&EncodeLavcContext>,
    buf: &mut [u8],
    bufsize: i32,
    relative_position: u32,
) -> i32 {
    let ctx = match ctx {
        Some(ctx) => ctx,
        None => return -1,
    };
    let now = h.mp_time_sec();
    let position = float_to_double(relative_position);
    let position = if double_lt(position, MIN_POSITION) {
        MIN_POSITION
    } else {
        position
    };
    let f = float_to_double(double_to_float(position));
    let p = h.encode_lock(ctx.lock);
    if p.failed {
        print_failed(buf, bufsize);
    } else {
        print_status(h, &p, buf, bufsize, double_sub(now, p.t0), f);
        buf[bufsize as usize - 1] = 0;
    }
    h.encode_unlock(ctx.lock, p);
    0
}

/// `snprintf(buf, bufsize, fmt, ...)`, whose result nobody reads.
fn print_into(buf: &mut [u8], bufsize: i32, fmt: &[u8], args: &[CArg<'_>]) {
    let _ = vsnprintf(buf, bufsize as usize, fmt, args);
}

/// What [`encode_lavc_getstatus`] says of an encoding that failed.
fn print_failed(buf: &mut [u8], bufsize: i32) {
    print_into(buf, bufsize, b"(failed)\n", &[]);
}

/// `(float)v`, as the `double` that `printf` gets.
fn as_float(v: u64) -> CArg<'static> {
    CArg::Double(float_to_double(double_to_float(v)))
}

/// The part of [`encode_lavc_getstatus`] for an encoding that has not failed.
/// `elapsed` is `now - p->t0`, and `f` the `float` as a `double`.
fn print_status<H: Host>(
    h: &mut H,
    p: &EncodePriv,
    buf: &mut [u8],
    bufsize: i32,
    elapsed: u64,
    f: u64,
) {
    let rest = float_to_double(double_to_float(double_sub(ONE, f)));
    let minutes = as_float(double_div(double_mul(double_div(elapsed, SIXTY), rest), f));
    let megabytes = as_float(file_megabytes(h, p.muxer, f));
    let fps = as_float(double_div(double_from_i64(p.frames as i64), elapsed));
    let x = as_float(double_div(p.audioseconds, elapsed));
    if p.frames != 0 {
        print_into(
            buf,
            bufsize,
            b"{%.1fmin %.1ffps %.1fMB}",
            &[minutes, fps, megabytes],
        );
    } else if !double_eq(p.audioseconds, 0) {
        print_into(
            buf,
            bufsize,
            b"{%.1fmin %.2fx %.1fMB}",
            &[minutes, x, megabytes],
        );
    } else {
        print_into(buf, bufsize, b"{%.1fmin %.1fMB}", &[minutes, megabytes]);
    }
}

/// `megabytes` of [`encode_lavc_getstatus`], before it becomes a `float`.
fn file_megabytes<H: Host>(h: &mut H, muxer: AvFormatContext, f: u64) -> u64 {
    let pb = h.avformat_pb(muxer);
    if pb.id == 0 {
        return 0;
    }
    let size = h.avio_size(pb);
    double_div(double_div(double_from_i64(size), MEGA), f)
}

/// `encode_lavc_didfail`. `None` stands for NULL.
pub fn encode_lavc_didfail<H: Host>(h: &mut H, ctx: Option<&EncodeLavcContext>) -> bool {
    let ctx = match ctx {
        Some(ctx) => ctx,
        None => return false,
    };
    let p = h.encode_lock(ctx.lock);
    let fail = p.failed;
    h.encode_unlock(ctx.lock, p);
    fail
}
