//! What `common/` uses of mpv's `demux/stheader.h`, `demux/packet.h` and
//! `demux/demux.h`.
//!
//! The structs have the fields that a ported file reads or writes. Add the
//! next one when a file needs it.

use crate::chmap::MpChmap;
use crate::ffmpeg::{AvCodecParameters, AvPacket};

/// `STREAM_VIDEO` of `enum stream_type` in `common/common.h`.
pub const STREAM_VIDEO: i32 = 0;
/// `STREAM_AUDIO`.
pub const STREAM_AUDIO: i32 = 1;
/// `STREAM_SUB`.
pub const STREAM_SUB: i32 = 2;

/// `struct mp_codec_params`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpCodecParams {
    /// `type`, one of `STREAM_*`.
    pub r#type: i32,
    /// `codec`, the name of the codec.
    pub codec: Option<Vec<u8>>,
    /// `codec_desc`.
    pub codec_desc: Option<Vec<u8>>,
    /// `codec_profile`.
    pub codec_profile: Option<Vec<u8>>,
    /// `decoder`.
    pub decoder: Option<Vec<u8>>,
    /// `decoder_desc`.
    pub decoder_desc: Option<Vec<u8>>,
    /// `codec_tag`.
    pub codec_tag: u32,
    /// `extradata` and `extradata_size`.
    pub extradata: Vec<u8>,
    /// `lav_codecpar`.
    pub lav_codecpar: Option<AvCodecParameters>,
    /// `native_tb_num`.
    pub native_tb_num: i32,
    /// `native_tb_den`.
    pub native_tb_den: i32,
    /// `samplerate`.
    pub samplerate: i32,
    /// `channels`.
    pub channels: MpChmap,
    /// `block_align`.
    pub block_align: i32,
    /// `fps`, the bits of a `double`.
    pub fps: u64,
    /// `reliable_fps`.
    pub reliable_fps: bool,
    /// `disp_w`.
    pub disp_w: i32,
    /// `disp_h`.
    pub disp_h: i32,
    /// `bits_per_coded_sample`.
    pub bits_per_coded_sample: i32,
    /// `bitrate`.
    pub bitrate: i32,
}

/// `struct demux_packet`. Nothing in `common/` looks at the bytes of a
/// packet, so its buffer is a pointer here too: a number, 0 for NULL.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct DemuxPacket {
    /// `pts`, the bits of a `double`.
    pub pts: u64,
    /// `dts`, the bits of a `double`.
    pub dts: u64,
    /// `duration`, the bits of a `double`.
    pub duration: u64,
    /// `buffer`.
    pub buffer: u64,
    /// `len`.
    pub len: usize,
    /// `keyframe`.
    pub keyframe: bool,
    /// `avpacket`.
    pub avpacket: Option<AvPacket>,
}

/// `struct demux_packet_pool *`, the number of the pool.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct DemuxPacketPool {
    /// The number.
    pub id: u64,
}

/// `struct sh_stream *` with the fields that `recorder.c` reads, which do not
/// change once the stream exists.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct ShStream {
    /// The pointer. `mp_recorder_get_sink` compares it.
    pub ptr: u64,
    /// `type`, one of `STREAM_*`.
    pub r#type: i32,
    /// `codec`.
    pub codec: MpCodecParams,
}

/// `struct demux_attachment` of `demux/demux.h`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct DemuxAttachment {
    /// `name`.
    pub name: Option<Vec<u8>>,
    /// `type`.
    pub r#type: Option<Vec<u8>>,
    /// `data`, `data_size` bytes.
    pub data: Vec<u8>,
}

/// `stream_type_name` of `demux/demux.c`.
#[must_use]
pub fn stream_type_name(r#type: i32) -> Vec<u8> {
    match r#type {
        STREAM_VIDEO => b"video".to_vec(),
        STREAM_AUDIO => b"audio".to_vec(),
        STREAM_SUB => b"sub".to_vec(),
        _ => b"unknown".to_vec(),
    }
}
