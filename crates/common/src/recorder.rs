//! Port of mpv's `common/recorder.c`: writes the packets of a playing file
//! to another file (`--stream-record` and `dump-cache`).
//!
//! [`MpRecorder`] owns its streams, and a `struct mp_recorder_sink *` is the
//! index of one in it. So a function that takes a sink in C takes the
//! recorder and the index.

use rmpv_misc::clib::{double_eq, strcmp};
use rmpv_misc::cprintf::CArg;

use crate::av_common::{
    mp_codec_params_to_av, mp_free_av_packet, mp_get_codec_timebase, mp_set_av_packet,
    mp_to_av_stream_type,
};
use crate::cdouble::double_sub;
use crate::common::{MP_NOPTS_VALUE, MPV_VERSION, mp_add_pts, mp_pts_max, mp_pts_min};
use crate::demux::{
    DemuxAttachment, DemuxPacket, DemuxPacketPool, STREAM_SUB, STREAM_VIDEO, ShStream,
};
use crate::ffmpeg::{
    AV_CODEC_ID_NONE, AV_INPUT_BUFFER_PADDING_SIZE, AVIO_FLAG_WRITE, AVMEDIA_TYPE_ATTACHMENT,
    AVMEDIA_TYPE_UNKNOWN, AvFormatContext, AvPacket, AvStream,
};
use crate::global::MpvGlobal;
use crate::host::{Host, mp_msg_text};
use crate::msg::{MSGL_ERR, MSGL_WARN, MpLog};

/// `QUEUE_MAX_PACKETS`.
pub const QUEUE_MAX_PACKETS: usize = 256;
/// `QUEUE_MIN_PACKETS`.
pub const QUEUE_MIN_PACKETS: usize = 16;

/// `struct mp_recorder`. Its `global` is missing, because nothing reads it.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the fields are those of the C struct"
)]
pub struct MpRecorder {
    /// `log`.
    pub log: MpLog,
    /// `packet_pool`.
    pub packet_pool: DemuxPacketPool,
    /// `streams`.
    pub streams: Vec<MpRecorderSink>,
    /// `opened`: the header of the file is written.
    pub opened: bool,
    /// `muxing`: packets go to the file, and do not wait.
    pub muxing: bool,
    /// `muxing_from_start`: there was no discontinuity yet.
    pub muxing_from_start: bool,
    /// `dts_warning`: the warning was given.
    pub dts_warning: bool,
    /// `base_ts`, the bits of a `double`.
    pub base_ts: u64,
    /// `rebase_ts`, the bits of a `double`.
    pub rebase_ts: u64,
    /// `mux`.
    pub mux: AvFormatContext,
}

/// `struct mp_recorder_sink`. Its `owner` is the [`MpRecorder`] it is in.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpRecorderSink {
    /// `sh`, the pointer.
    pub sh: u64,
    /// `sh->type`, which does not change.
    pub sh_type: i32,
    /// `av_stream`.
    pub av_stream: AvStream,
    /// `avpkt`.
    pub avpkt: Option<AvPacket>,
    /// `max_out_pts`, the bits of a `double`.
    pub max_out_pts: u64,
    /// `discont`.
    pub discont: bool,
    /// `proper_eof`.
    pub proper_eof: bool,
    /// `packets`.
    pub packets: Vec<DemuxPacket>,
}

/// `add_stream`.
///
/// Where the C fails after the allocation of `avpkt`, it loses that packet.
/// It calls `avformat_new_stream` and `av_packet_alloc` in an initializer,
/// whose order C leaves open. GCC keeps the order of the source.
///
/// # Panics
///
/// If the muxer has no format. [`mp_recorder_create`] sets it before.
pub fn add_stream<H: Host>(h: &mut H, rec: &mut MpRecorder, sh: &ShStream) -> i32 {
    if mp_to_av_stream_type(sh.r#type) == AVMEDIA_TYPE_UNKNOWN {
        return -1;
    }
    let av_stream = h.avformat_new_stream(rec.mux);
    let avpkt = h.av_packet_alloc();
    if av_stream.id == 0 || avpkt.is_none() {
        return -1;
    }
    if !set_up_stream(h, rec.mux, av_stream, sh) {
        return -1;
    }
    h.av_stream_set_time_base(av_stream, mp_get_codec_timebase(&sh.codec));
    rec.streams.push(MpRecorderSink {
        sh: sh.ptr,
        sh_type: sh.r#type,
        av_stream,
        avpkt,
        max_out_pts: MP_NOPTS_VALUE,
        discont: false,
        proper_eof: false,
        packets: Vec::new(),
    });
    0
}

/// The part of [`add_stream`] that gives the parameters of the codec to the
/// stream: false where the C jumps to `done`.
fn set_up_stream<H: Host>(h: &mut H, mux: AvFormatContext, st: AvStream, sh: &ShStream) -> bool {
    let mut avp = match mp_codec_params_to_av(h, &sh.codec) {
        Some(avp) => avp,
        None => return false,
    };
    let oformat = h.avformat_oformat(mux);
    assert!(oformat.is_some());
    let codec_tag = match oformat {
        Some(oformat) => oformat.codec_tag,
        None => 0,
    };
    if h.av_codec_get_id(codec_tag, avp.codec_tag) != avp.codec_id {
        avp.codec_tag = 0;
    }
    if sh.codec.lav_codecpar.is_none() {
        avp.video_delay = 16;
    }
    if avp.codec_id == AV_CODEC_ID_NONE {
        return false;
    }
    h.av_stream_codecpar_copy(st, &avp) >= 0
}

/// `mp_recorder_create`, `None` for NULL.
///
/// # Panics
///
/// As [`add_stream`].
pub fn mp_recorder_create<H: Host>(
    h: &mut H,
    global: MpvGlobal,
    target_file: &[u8],
    streams: &[ShStream],
    attachments: &[DemuxAttachment],
) -> Option<MpRecorder> {
    let parent = h.global_log(global);
    let log = h.mp_log_new(parent, b"recorder");
    let packet_pool = h.demux_packet_pool_get(global);
    let mut rec = MpRecorder {
        log,
        packet_pool,
        streams: Vec::new(),
        opened: false,
        muxing: false,
        muxing_from_start: false,
        dts_warning: false,
        base_ts: 0,
        rebase_ts: 0,
        mux: AvFormatContext { id: 0 },
    };
    if !open_muxer(h, &mut rec, target_file, streams, attachments) {
        mp_recorder_destroy(h, rec);
        return None;
    }

    rec.opened = true;
    rec.muxing_from_start = true;
    rec.base_ts = MP_NOPTS_VALUE;
    rec.rebase_ts = 0;
    mp_msg_text(
        h,
        rec.log,
        MSGL_WARN,
        b"This is an experimental feature. Output files might be \
          broken or not play correctly with various players \
          (including mpv itself).\n",
    );
    Some(rec)
}

/// The part of [`mp_recorder_create`] up to the header of the file: false
/// where the C jumps to `error`.
fn open_muxer<H: Host>(
    h: &mut H,
    rec: &mut MpRecorder,
    target_file: &[u8],
    streams: &[ShStream],
    attachments: &[DemuxAttachment],
) -> bool {
    if streams.is_empty() {
        mp_msg_text(h, rec.log, MSGL_ERR, b"No streams.\n");
        return false;
    }
    rec.mux = h.avformat_alloc_context();
    if rec.mux.id == 0 {
        return false;
    }
    let oformat = match h.av_guess_format(None, target_file) {
        Some(oformat) => oformat,
        None => {
            mp_msg_text(h, rec.log, MSGL_ERR, b"Output format not found.\n");
            return false;
        }
    };
    h.avformat_set_oformat(rec.mux, &oformat);
    if h.avio_open2(rec.mux, target_file, AVIO_FLAG_WRITE) < 0 {
        mp_msg_text(h, rec.log, MSGL_ERR, b"Failed opening output file.\n");
        return false;
    }
    if !add_streams(h, rec, streams) {
        return false;
    }
    if strcmp(&oformat.name, b"matroska") == 0 && !add_attachments(h, rec, attachments) {
        return false;
    }
    write_header(h, rec)
}

/// The loop over `streams` in [`mp_recorder_create`].
fn add_streams<H: Host>(h: &mut H, rec: &mut MpRecorder, streams: &[ShStream]) -> bool {
    let mut n = 0;
    while n < streams.len() {
        if add_stream(h, rec, &streams[n]) < 0 {
            mp_msg_text(
                h,
                rec.log,
                MSGL_ERR,
                b"Can't mux one of the input streams.\n",
            );
            return false;
        }
        n += 1;
    }
    true
}

/// The loop over `attachments` in [`mp_recorder_create`].
fn add_attachments<H: Host>(h: &mut H, rec: &MpRecorder, attachments: &[DemuxAttachment]) -> bool {
    let mut i = 0;
    while i < attachments.len() {
        if !add_attachment(h, rec, &attachments[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// The body of the loop in [`add_attachments`].
fn add_attachment<H: Host>(h: &mut H, rec: &MpRecorder, attachment: &DemuxAttachment) -> bool {
    let a_stream = h.avformat_new_stream(rec.mux);
    if a_stream.id == 0 {
        mp_msg_text(h, rec.log, MSGL_ERR, b"Can't mux one of the attachments.\n");
        return false;
    }
    h.av_stream_set_codec_type(a_stream, AVMEDIA_TYPE_ATTACHMENT);
    let size = attachment.data.len();
    let mut extradata = match h.av_mallocz(size + AV_INPUT_BUFFER_PADDING_SIZE as usize) {
        Some(extradata) => extradata,
        None => return false,
    };
    let mut n = 0;
    while n < size {
        extradata[n] = attachment.data[n];
        n += 1;
    }
    h.av_stream_set_extradata(a_stream, extradata, size as i32);
    h.av_stream_set_metadata(a_stream, b"filename", opt_bytes(&attachment.name));
    h.av_stream_set_metadata(a_stream, b"mimetype", opt_bytes(&attachment.r#type));
    true
}

/// The string as a view.
fn opt_bytes(s: &Option<Vec<u8>>) -> Option<&[u8]> {
    match s {
        Some(s) => Some(&s[..]),
        None => None,
    }
}

/// The part of [`mp_recorder_create`] that writes the header. The text fits
/// in the C's buffer of 200 bytes.
fn write_header<H: Host>(h: &mut H, rec: &MpRecorder) -> bool {
    let mut version = MPV_VERSION.to_vec();
    version.extend_from_slice(
        b" experimental stream recording \
          feature (can generate broken files - please report bugs)",
    );
    h.avformat_set_metadata(rec.mux, b"encoding_tool", &version);
    if h.avformat_write_header(rec.mux, &mut None) < 0 {
        mp_msg_text(h, rec.log, MSGL_ERR, b"Writing header failed.\n");
        return false;
    }
    true
}

/// `flush_packets`.
pub fn flush_packets<H: Host>(h: &mut H, rec: &mut MpRecorder) {
    let mut n = 0;
    while n < rec.streams.len() {
        let packets = take_packets(rec, n);
        free_packets(h, &packets);
        n += 1;
    }
}

/// The packets of stream `rst`, which has none after it.
fn take_packets(rec: &mut MpRecorder, rst: usize) -> Vec<DemuxPacket> {
    core::mem::replace(&mut rec.streams[rst].packets, Vec::new())
}

/// The inner loop of [`flush_packets`].
fn free_packets<H: Host>(h: &mut H, packets: &[DemuxPacket]) {
    let mut i = 0;
    while i < packets.len() {
        h.talloc_free_packet(&packets[i]);
        i += 1;
    }
}

/// The copy of `pkt` in [`mux_packet`], with the timestamps of the output.
fn shifted_packet(pkt: &DemuxPacket, diff: u64) -> DemuxPacket {
    DemuxPacket {
        pts: mp_add_pts(pkt.pts, diff),
        dts: mp_add_pts(pkt.dts, diff),
        duration: pkt.duration,
        buffer: pkt.buffer,
        len: pkt.len,
        keyframe: pkt.keyframe,
        avpacket: pkt.avpacket,
    }
}

/// `mux_packet`.
///
/// # Panics
///
/// If the stream has no `avpkt`, which the C reads without a test.
/// [`add_stream`] adds no such stream.
pub fn mux_packet<H: Host>(h: &mut H, rec: &mut MpRecorder, rst: usize, pkt: &DemuxPacket) {
    let diff = double_sub(rec.rebase_ts, rec.base_ts);
    let mpkt = shifted_packet(pkt, diff);
    let sink = &mut rec.streams[rst];
    sink.max_out_pts = mp_pts_max(sink.max_out_pts, pkt.pts);

    let time_base = h.av_stream_time_base(sink.av_stream);
    assert!(sink.avpkt.is_some());
    if let Some(avpkt) = &mut sink.avpkt {
        mp_set_av_packet(h, avpkt, Some(&mpkt), Some(time_base));
        avpkt.stream_index = h.av_stream_index(sink.av_stream);
        if avpkt.duration < 0 && sink.sh_type != STREAM_SUB {
            avpkt.duration = 0;
        }
        write_packet(h, rec.log, rec.mux, avpkt);
    }
}

/// The end of [`mux_packet`].
fn write_packet<H: Host>(h: &mut H, log: MpLog, mux: AvFormatContext, avpkt: &AvPacket) {
    let mut new_packet = match h.av_packet_clone(avpkt) {
        Some(new_packet) => new_packet,
        None => {
            mp_msg_text(h, log, MSGL_ERR, b"Failed to allocate packet.\n");
            return;
        }
    };
    if h.av_interleaved_write_frame(mux, &mut new_packet) < 0 {
        mp_msg_text(h, log, MSGL_ERR, b"Failed writing packet.\n");
    }
    h.av_packet_free(&mut Some(new_packet));
}

/// `mux_packets`.
///
/// # Panics
///
/// As [`mux_packet`].
pub fn mux_packets<H: Host>(h: &mut H, rec: &mut MpRecorder, rst: usize) {
    if !rec.muxing || rec.streams[rst].packets.is_empty() {
        return;
    }
    let packets = take_packets(rec, rst);
    let mut n = 0;
    while n < packets.len() {
        mux_packet(h, rec, rst, &packets[n]);
        h.talloc_free_packet(&packets[n]);
        n += 1;
    }
}

/// The loops of [`check_restart`] over the streams: `min_ts` and
/// `rebase_ts`, or `None` where the C returns.
fn restart_times(rec: &MpRecorder) -> Option<(u64, u64)> {
    let mut min_ts = MP_NOPTS_VALUE;
    let mut rebase_ts = 0;
    let mut n = 0;
    while n < rec.streams.len() {
        let rst = &rec.streams[n];
        let min_packets = if rst.sh_type == STREAM_VIDEO {
            QUEUE_MIN_PACKETS
        } else {
            1
        };
        rebase_ts = mp_pts_max(rebase_ts, rst.max_out_pts);
        if rst.packets.len() >= min_packets {
            min_ts = first_pts(&rst.packets, min_packets, min_ts);
        } else if !rst.proper_eof && rst.sh_type != STREAM_SUB {
            return None;
        }
        n += 1;
    }
    Some((min_ts, rebase_ts))
}

/// The inner loop: the smallest `pts` of `min_ts` and the first packets.
fn first_pts(packets: &[DemuxPacket], min_packets: usize, min_ts: u64) -> u64 {
    let mut min_ts = min_ts;
    let mut i = 0;
    while i < min_packets {
        min_ts = mp_pts_min(min_ts, packets[i].pts);
        i += 1;
    }
    min_ts
}

/// `check_restart`.
pub fn check_restart<H: Host>(h: &mut H, rec: &mut MpRecorder) {
    if rec.muxing {
        return;
    }
    let (min_ts, rebase_ts) = match restart_times(rec) {
        Some(times) => times,
        None => return,
    };
    if double_eq(min_ts, MP_NOPTS_VALUE) {
        return;
    }
    rec.rebase_ts = rebase_ts;
    rec.base_ts = min_ts;
    let mut n = 0;
    while n < rec.streams.len() {
        rec.streams[n].max_out_pts = min_ts;
        n += 1;
    }
    rec.muxing = true;
    if !rec.muxing_from_start {
        h.mp_msg(
            rec.log,
            MSGL_WARN,
            b"Discontinuity at timestamp %f.\n",
            &[CArg::Double(rec.rebase_ts)],
        );
    }
}

/// `mp_recorder_destroy`. If the file was never opened, the C loses the
/// `avpkt` of each stream.
///
/// # Panics
///
/// As [`mux_packet`].
pub fn mp_recorder_destroy<H: Host>(h: &mut H, rec: MpRecorder) {
    let mut rec = rec;
    if rec.opened {
        finish_streams(h, &mut rec);
        if h.av_write_trailer(rec.mux) < 0 {
            mp_msg_text(h, rec.log, MSGL_ERR, b"Writing trailer failed.\n");
        }
    }
    if rec.mux.id != 0 {
        if h.avio_closep(rec.mux) < 0 {
            mp_msg_text(h, rec.log, MSGL_ERR, b"Closing file failed\n");
        }
        h.avformat_free_context(rec.mux);
    }
    flush_packets(h, &mut rec);
    h.talloc_free_log(rec.log);
}

/// The loop of [`mp_recorder_destroy`].
fn finish_streams<H: Host>(h: &mut H, rec: &mut MpRecorder) {
    let mut n = 0;
    while n < rec.streams.len() {
        mux_packets(h, rec, n);
        mp_free_av_packet(h, &mut rec.streams[n].avpkt);
        n += 1;
    }
}

/// `mp_recorder_mark_discontinuity`.
///
/// # Panics
///
/// As [`mux_packet`].
pub fn mp_recorder_mark_discontinuity<H: Host>(h: &mut H, rec: &mut MpRecorder) {
    let mut n = 0;
    while n < rec.streams.len() {
        mux_packets(h, rec, n);
        rec.streams[n].discont = true;
        rec.streams[n].proper_eof = false;
        n += 1;
    }
    flush_packets(h, rec);
    rec.muxing = false;
    rec.muxing_from_start = false;
}

/// `mp_recorder_get_sink`: the index of the sink for the stream with this
/// pointer, `None` for NULL.
#[must_use]
pub fn mp_recorder_get_sink(rec: &MpRecorder, stream: u64) -> Option<usize> {
    let mut n = 0;
    while n < rec.streams.len() {
        if rec.streams[n].sh == stream {
            return Some(n);
        }
        n += 1;
    }
    None
}

/// `mp_recorder_feed_packet`. `None` is NULL, the end of the stream.
///
/// # Panics
///
/// As [`mux_packet`].
pub fn mp_recorder_feed_packet<H: Host>(
    h: &mut H,
    rec: &mut MpRecorder,
    rst: usize,
    pkt: Option<&DemuxPacket>,
) {
    match pkt {
        Some(pkt) => {
            if !queue_packet(h, rec, rst, pkt) {
                return;
            }
        }
        None => rec.streams[rst].proper_eof = true,
    }
    check_restart(h, rec);
    mux_packets(h, rec, rst);
}

/// The part of [`mp_recorder_feed_packet`] for a packet: false where the C
/// returns.
fn queue_packet<H: Host>(h: &mut H, rec: &mut MpRecorder, rst: usize, pkt: &DemuxPacket) -> bool {
    if double_eq(pkt.dts, MP_NOPTS_VALUE) && !rec.dts_warning {
        warn_no_dts(h, rec.log);
        rec.dts_warning = true;
    }
    if rec.streams[rst].discont && !pkt.keyframe {
        return false;
    }
    rec.streams[rst].discont = false;
    if rec.streams[rst].packets.len() >= QUEUE_MAX_PACKETS {
        let index = h.av_stream_index(rec.streams[rst].av_stream);
        h.mp_msg(
            rec.log,
            MSGL_ERR,
            b"Stream %d has too many queued packets; dropping.\n",
            &[CArg::Int(index)],
        );
        return false;
    }
    match h.demux_copy_packet(rec.packet_pool, pkt) {
        Some(pkt) => {
            rec.streams[rst].packets.push(pkt);
            true
        }
        None => false,
    }
}

/// The warning of [`queue_packet`].
fn warn_no_dts<H: Host>(h: &mut H, log: MpLog) {
    mp_msg_text(
        h,
        log,
        MSGL_WARN,
        b"Source stream misses DTS on at least some packets!\n\
          If the target file format requires DTS, the written \
          file will be invalid.\n",
    );
}
