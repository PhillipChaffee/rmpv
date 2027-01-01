//! The objects of libavcodec and libavformat that `common/` holds, and the
//! constants it passes.
//!
//! There are two kinds. An object that `FFmpeg` changes behind a call, as it
//! does a codec context, is a number: the pointer. Its fields are read and
//! written by methods of [`crate::host::Host`], and two equal numbers are
//! two equal pointers. A record that only its owner writes, as the
//! parameters of a codec or a packet, is plain data, and a call that fills
//! one in takes it as `&mut`.

use crate::avutil::{AvChannelLayout, AvRational, av_channel_layout_unspec};

/// `AVMEDIA_TYPE_UNKNOWN`.
pub const AVMEDIA_TYPE_UNKNOWN: i32 = -1;
/// `AVMEDIA_TYPE_VIDEO`.
pub const AVMEDIA_TYPE_VIDEO: i32 = 0;
/// `AVMEDIA_TYPE_AUDIO`.
pub const AVMEDIA_TYPE_AUDIO: i32 = 1;
/// `AVMEDIA_TYPE_SUBTITLE`.
pub const AVMEDIA_TYPE_SUBTITLE: i32 = 3;
/// `AV_CODEC_ID_NONE`.
pub const AV_CODEC_ID_NONE: i32 = 0;
/// `AV_CODEC_ID_FLAC`.
pub const AV_CODEC_ID_FLAC: i32 = 0x1500c;
/// `AV_CODEC_PROP_LOSSLESS`.
pub const AV_CODEC_PROP_LOSSLESS: i32 = 4;
/// `AV_INPUT_BUFFER_PADDING_SIZE`.
pub const AV_INPUT_BUFFER_PADDING_SIZE: i32 = 64;
/// `AV_NOPTS_VALUE`.
pub const AV_NOPTS_VALUE: i64 = i64::MIN;
/// `AV_PKT_FLAG_KEY`.
pub const AV_PKT_FLAG_KEY: i32 = 1;
/// `AV_TIME_BASE_Q`.
pub const AV_TIME_BASE_Q: AvRational = AvRational {
    num: 1,
    den: 1_000_000,
};
/// `AV_OPT_TYPE_CONST`.
pub const AV_OPT_TYPE_CONST: i32 = 10;
/// `AV_OPT_SEARCH_CHILDREN`.
pub const AV_OPT_SEARCH_CHILDREN: i32 = 1;
/// `AVERROR_OPTION_NOT_FOUND`.
pub const AVERROR_OPTION_NOT_FOUND: i32 = -0x5450_4ff8;

/// `AV_LOG_FATAL`.
pub const AV_LOG_FATAL: i32 = 8;
/// `AV_LOG_ERROR`.
pub const AV_LOG_ERROR: i32 = 16;
/// `AV_LOG_WARNING`.
pub const AV_LOG_WARNING: i32 = 24;
/// `AV_LOG_INFO`.
pub const AV_LOG_INFO: i32 = 32;
/// `AV_LOG_VERBOSE`.
pub const AV_LOG_VERBOSE: i32 = 40;

// The versions of the headers that mpv is compiled with. A test compares
// them with the headers.

/// `AV_VERSION_INT`.
const fn av_version_int(a: u32, b: u32, c: u32) -> u32 {
    (a << 16) | (b << 8) | c
}

/// `FFMPEG_VERSION`.
pub const FFMPEG_VERSION: &[u8] = b"6.1.1-3ubuntu5";
/// `LIBAVCODEC_VERSION_INT`.
pub const LIBAVCODEC_VERSION_INT: u32 = av_version_int(60, 31, 102);
/// `LIBAVFILTER_VERSION_INT`.
pub const LIBAVFILTER_VERSION_INT: u32 = av_version_int(9, 12, 100);
/// `LIBAVFORMAT_VERSION_INT`.
pub const LIBAVFORMAT_VERSION_INT: u32 = av_version_int(60, 16, 100);
/// `LIBAVUTIL_VERSION_INT`.
pub const LIBAVUTIL_VERSION_INT: u32 = av_version_int(58, 29, 100);
/// `LIBSWRESAMPLE_VERSION_INT`.
pub const LIBSWRESAMPLE_VERSION_INT: u32 = av_version_int(4, 12, 100);
/// `LIBSWSCALE_VERSION_INT`.
pub const LIBSWSCALE_VERSION_INT: u32 = av_version_int(7, 5, 100);

/// `const AVClass *`: what the log needs of the class of an object.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvClass {
    /// `class_name`.
    pub class_name: Vec<u8>,
    /// Whether `item_name` is not NULL.
    pub has_item_name: bool,
}

/// `void *` to an object of `FFmpeg` that starts with an `AVClass *`, so that
/// it has `AVOption`s: the number of the object.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct AvObject {
    /// The number.
    pub id: u64,
}

/// `AVCodecContext *`, not NULL: the number of the context. The same number
/// is the [`AvObject`] of the context.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct AvCodecContext {
    /// The number.
    pub id: u64,
}

/// `const AVCodec *`: the entry of libavcodec's table.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvCodec {
    /// The pointer, which names the entry when it is passed back to
    /// libavcodec.
    pub ptr: u64,
    /// `name`.
    pub name: Vec<u8>,
    /// `long_name`, which may be NULL.
    pub long_name: Option<Vec<u8>>,
    /// `type`, one of `AVMEDIA_TYPE_*`.
    pub r#type: i32,
    /// `id`, an `AV_CODEC_ID_*`.
    pub id: i32,
    /// What `av_codec_is_decoder` says of it.
    pub is_decoder: bool,
}

/// `const AVCodecDescriptor *`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvCodecDescriptor {
    /// `id`, an `AV_CODEC_ID_*`.
    pub id: i32,
    /// `name`.
    pub name: Option<Vec<u8>>,
    /// `long_name`, which may be NULL.
    pub long_name: Option<Vec<u8>>,
    /// `props`, a set of `AV_CODEC_PROP_*`.
    pub props: i32,
}

/// `const AVOption *`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvOption {
    /// The pointer, from which `av_opt_next` goes on.
    pub ptr: u64,
    /// `name`.
    pub name: Vec<u8>,
    /// `offset`.
    pub offset: i32,
    /// `type`, one of `AV_OPT_TYPE_*`.
    pub r#type: i32,
}

/// `AVPacketSideData` with its bytes.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvPacketSideData {
    /// `data` and `size`.
    pub data: Vec<u8>,
    /// `type`.
    pub r#type: i32,
}

/// `AVCodecParameters` of libavcodec 60, with every field: mpv passes some
/// on that it never reads.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct AvCodecParameters {
    /// `codec_type`.
    pub codec_type: i32,
    /// `codec_id`.
    pub codec_id: i32,
    /// `codec_tag`.
    pub codec_tag: u32,
    /// `extradata`: the buffer with its padding, empty for NULL.
    pub extradata: Vec<u8>,
    /// `extradata_size`, without the padding.
    pub extradata_size: i32,
    /// `format`.
    pub format: i32,
    /// `bit_rate`.
    pub bit_rate: i64,
    /// `bits_per_coded_sample`.
    pub bits_per_coded_sample: i32,
    /// `bits_per_raw_sample`.
    pub bits_per_raw_sample: i32,
    /// `profile`.
    pub profile: i32,
    /// `level`.
    pub level: i32,
    /// `width`.
    pub width: i32,
    /// `height`.
    pub height: i32,
    /// `sample_aspect_ratio`.
    pub sample_aspect_ratio: AvRational,
    /// `field_order`.
    pub field_order: i32,
    /// `color_range`.
    pub color_range: i32,
    /// `color_primaries`.
    pub color_primaries: i32,
    /// `color_trc`.
    pub color_trc: i32,
    /// `color_space`.
    pub color_space: i32,
    /// `chroma_location`.
    pub chroma_location: i32,
    /// `video_delay`.
    pub video_delay: i32,
    /// `channel_layout`, deprecated.
    pub channel_layout: u64,
    /// `channels`, deprecated.
    pub channels: i32,
    /// `sample_rate`.
    pub sample_rate: i32,
    /// `block_align`.
    pub block_align: i32,
    /// `frame_size`.
    pub frame_size: i32,
    /// `initial_padding`.
    pub initial_padding: i32,
    /// `trailing_padding`.
    pub trailing_padding: i32,
    /// `seek_preroll`.
    pub seek_preroll: i32,
    /// `ch_layout`.
    pub ch_layout: AvChannelLayout,
    /// `framerate`.
    pub framerate: AvRational,
    /// `coded_side_data`, `nb_coded_side_data` entries.
    pub coded_side_data: Vec<AvPacketSideData>,
}

/// What `avcodec_parameters_alloc` returns if it has memory: the values of
/// `codec_parameters_reset`.
#[must_use]
pub fn av_codec_parameters_new() -> AvCodecParameters {
    AvCodecParameters {
        codec_type: AVMEDIA_TYPE_UNKNOWN,
        codec_id: AV_CODEC_ID_NONE,
        codec_tag: 0,
        extradata: Vec::new(),
        extradata_size: 0,
        format: -1,
        bit_rate: 0,
        bits_per_coded_sample: 0,
        bits_per_raw_sample: 0,
        profile: -99,
        level: -99,
        width: 0,
        height: 0,
        sample_aspect_ratio: AvRational { num: 0, den: 1 },
        field_order: 0,
        color_range: 0,
        color_primaries: 2,
        color_trc: 2,
        color_space: 2,
        chroma_location: 0,
        video_delay: 0,
        channel_layout: 0,
        channels: 0,
        sample_rate: 0,
        block_align: 0,
        frame_size: 0,
        initial_padding: 0,
        trailing_padding: 0,
        seek_preroll: 0,
        ch_layout: av_channel_layout_unspec(0),
        framerate: AvRational { num: 0, den: 1 },
        coded_side_data: Vec::new(),
    }
}

/// `AVPacket`. What it points to belongs to buffers that several packets
/// share, and mpv compares and lends the pointers, so each is a number, 0
/// for NULL.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct AvPacket {
    /// `buf`, an `AVBufferRef *`.
    pub buf: u64,
    /// `pts`.
    pub pts: i64,
    /// `dts`.
    pub dts: i64,
    /// `data`, a `uint8_t *`.
    pub data: u64,
    /// `size`.
    pub size: i32,
    /// `stream_index`.
    pub stream_index: i32,
    /// `flags`, a set of `AV_PKT_FLAG_*`.
    pub flags: i32,
    /// `side_data`, an `AVPacketSideData *`.
    pub side_data: u64,
    /// `side_data_elems`.
    pub side_data_elems: i32,
    /// `duration`.
    pub duration: i64,
    /// `pos`.
    pub pos: i64,
    /// `opaque`, a pointer of the user.
    pub opaque: u64,
    /// `opaque_ref`, an `AVBufferRef *`.
    pub opaque_ref: u64,
    /// `time_base`.
    pub time_base: AvRational,
}

/// What `av_packet_alloc` returns if it has memory, and `av_packet_unref`
/// leaves: the values of `get_packet_defaults`.
#[must_use]
pub fn av_packet_new() -> AvPacket {
    AvPacket {
        buf: 0,
        pts: AV_NOPTS_VALUE,
        dts: AV_NOPTS_VALUE,
        data: 0,
        size: 0,
        stream_index: 0,
        flags: 0,
        side_data: 0,
        side_data_elems: 0,
        duration: 0,
        pos: -1,
        opaque: 0,
        opaque_ref: 0,
        time_base: AvRational { num: 0, den: 1 },
    }
}
