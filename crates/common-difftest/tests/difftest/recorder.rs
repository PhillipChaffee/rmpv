//! `common/recorder.c`, with the muxers of the linked `FFmpeg`.

use std::collections::BTreeSet;
use std::ffi::{c_char, c_void};
use std::ptr::null;

use rmpv_common::chmap::MpChmap;
use rmpv_common::common::MP_NOPTS_VALUE;
use rmpv_common::demux::{
    DemuxAttachment, MpCodecParams, STREAM_AUDIO, STREAM_SUB, STREAM_VIDEO, ShStream,
    stream_type_name,
};
use rmpv_common::encode_lavc::encode_opts_new;
use rmpv_common::global::MpvGlobal;
use rmpv_common::recorder::{self as port, MpRecorder, QUEUE_MAX_PACKETS};
use rmpv_common_difftest::av::take_text;
use rmpv_common_difftest::mux::{
    COpts, MuxHost, Setup, Side, from_c_demux_packet, new_global, show_recorder,
};
use rmpv_common_difftest::{run, show};
use rmpv_misc_difftest::c;
use rmpv_misc_difftest::ffi::{self, copy_cstr};
use rmpv_misc_difftest::input::{self, Rng, cstring};

use crate::av_common::{CCodecParams, script, to_c_codec_params};

/// Files that are recorded.
const FILES: usize = 2000;

/// A stream for both sides.
struct Source {
    sh: *mut c_void,
    port: ShStream,
    _codec: CCodecParams,
}

/// The parameters of a codec that the muxers take, or now and then of none.
fn codec_params(rng: &mut Rng, r#type: i32) -> MpCodecParams {
    let codec: &[u8] = match r#type {
        _ if rng.chance(40) => b"no such codec",
        STREAM_VIDEO => rng.pick(&[&b"mjpeg"[..], b"mpeg4", b"vp8"]),
        STREAM_AUDIO => rng.pick(&[&b"pcm_s16le"[..], b"mp3", b"flac"]),
        _ => rng.pick(&[&b"subrip"[..], b"ass"]),
    };
    let mut extradata = Vec::new();
    if codec == b"flac" {
        extradata = b"fLaC\x80\0\0\x22".to_vec();
        extradata.extend([7; 34]);
    }
    MpCodecParams {
        r#type,
        codec: Some(codec.to_vec()),
        codec_desc: None,
        codec_profile: None,
        decoder: None,
        decoder_desc: None,
        // "MJPG" and a tag that the muxers know for another codec.
        codec_tag: rng.pick(&[0, 0, 0x4750_4a4d, 1]),
        extradata,
        lav_codecpar: None,
        native_tb_num: rng.pick(&[0, 1, 1, 1001]),
        native_tb_den: rng.pick(&[0, 25, 1000, 24000, 48000]),
        samplerate: 48000,
        channels: MpChmap {
            num: 2,
            speaker: std::array::from_fn(|n| u8::from(n == 1)),
        },
        block_align: 4,
        fps: 25.0_f64.to_bits(),
        reliable_fps: rng.chance(2),
        disp_w: 64,
        disp_h: 48,
        bits_per_coded_sample: 16,
        bitrate: 0,
    }
}

fn source(rng: &mut Rng) -> Source {
    let r#type = if rng.chance(40) {
        rng.pick(&[3, -1])
    } else {
        rng.pick(&[STREAM_VIDEO, STREAM_VIDEO, STREAM_AUDIO, STREAM_SUB])
    };
    let mut params = codec_params(rng, r#type);
    if rng.chance(4) {
        // As of a file that libavformat reads.
        params.lav_codecpar =
            port_codecpar(&params).filter(|par| par.codec_type != -1 && par.codec_id != 0);
    }
    let codec = to_c_codec_params(&params);
    let sh = c!(dt_sh_stream_new(r#type, &raw const codec.flat));
    Source {
        sh,
        port: ShStream {
            ptr: sh.expose_provenance() as u64,
            r#type,
            codec: params,
        },
        _codec: codec,
    }
}

/// The parameters that the C makes of `params`.
fn port_codecpar(params: &MpCodecParams) -> Option<rmpv_common::ffmpeg::AvCodecParameters> {
    let codec = to_c_codec_params(params);
    let par = c!(dt_mp_codec_params_to_av(&raw const codec.flat));
    if par.is_null() {
        return None;
    }
    let copy = rmpv_common_difftest::av::from_c_parameters(par);
    c!(dt_av_parameters_free(par));
    Some(copy)
}

/// Attachments for both sides.
struct Attachments {
    port: Vec<DemuxAttachment>,
    c: Vec<ffi::DemuxAttachment>,
    _strings: Vec<Option<Vec<u8>>>,
}

fn attachments(rng: &mut Rng) -> Attachments {
    let port: Vec<_> = (0..rng.below(3))
        .map(|_| DemuxAttachment {
            name: (!rng.chance(8)).then(|| b"font.ttf".to_vec()),
            r#type: (!rng.chance(8)).then(|| b"application/x-truetype-font".to_vec()),
            data: input::bytes(rng, 20),
        })
        .collect();
    let mut strings = Vec::new();
    let mut string = |s: &Option<Vec<u8>>| -> *const c_char {
        strings.push(s.as_deref().map(cstring));
        strings
            .last()
            .unwrap()
            .as_ref()
            .map_or(null(), |s| s.as_ptr().cast())
    };
    let c = port
        .iter()
        .map(|a| ffi::DemuxAttachment {
            name: string(&a.name),
            r#type: string(&a.r#type),
            data: a.data.as_ptr(),
            data_size: a.data.len() as u32,
        })
        .collect();
    Attachments {
        port,
        c,
        _strings: strings,
    }
}

/// The time of the next packet of each stream.
struct Clock(Vec<f64>);

impl Clock {
    /// A packet of stream `n`, which both sides read.
    fn packet(&mut self, rng: &mut Rng, n: usize) -> *mut c_void {
        let data = input::bytes(rng, 30);
        let dp = c!(dt_demux_packet_from(
            data.as_ptr(),
            data.len(),
            rng.chance(10)
        ));
        let time = &mut self.0[n];
        *time += match rng.below(20) {
            0 => -1.0,
            1 => 5.0,
            _ => 0.04,
        };
        let nopts = f64::from_bits(MP_NOPTS_VALUE);
        let wild = [nopts, 0.0, -0.0, 1e300, -1e9, 1e15, f64::INFINITY];
        let mut pts = *time + rng.pick(&[0.0, 0.0, 0.08]);
        let mut dts = *time;
        if rng.chance(15) {
            pts = rng.pick(&wild);
        }
        if rng.chance(15) {
            dts = rng.pick(&wild);
        }
        c!(dt_demux_packet_set(
            dp,
            &ffi::DtDemuxPacket {
                pts,
                dts,
                duration: rng.pick(&[-1.0, 0.0, 0.04, 0.04, 2.0]),
                buffer: 0,
                len: 0,
                avpacket: null(),
                keyframe: !rng.chance(3),
            }
        ));
        dp
    }
}

/// A recorder on each side.
struct Recorders {
    c: *mut c_void,
    r: MpRecorder,
    host: MuxHost,
    sides: [Side; 2],
    streams: Vec<Source>,
    clock: Clock,
    global: *mut c_void,
    opts: COpts,
}

/// The muxer of NUT is not here: it aborts on timestamps that are far apart.
const FILE_NAMES: [&str; 12] = [
    "DIR/out.mkv",
    "DIR/out.mkv",
    "DIR/out.mkv",
    "DIR/out.mp4",
    "DIR/out.webm",
    "DIR/out.ts",
    "DIR/out.avi",
    "DIR/out.mov",
    "DIR/out.mka",
    "DIR/out.srt",
    "DIR/out.no_such_format",
    "DIR/no_such_folder/out.mkv",
];

impl Recorders {
    /// Calls `mp_recorder_create` on both sides, and returns the recorders if
    /// it does not fail. The record goes to `seen`.
    fn create(rng: &mut Rng, global: *mut c_void, seen: &mut BTreeSet<String>) -> Option<Self> {
        let sides = [Side::new(), Side::new()];
        let streams: Vec<_> = (0..rng.pick(&[0, 1, 1, 2, 2, 3, 3, 3]))
            .map(|_| source(rng))
            .collect();
        let attachments = attachments(rng);
        let name = rng.pick(&FILE_NAMES);
        let opts = COpts::new(&encode_opts_new());
        let setup = Setup {
            fail: if rng.chance(3) { script(rng).fail } else { 0 },
            no_memory: true,
            global,
            opts: &opts,
            now: 0.0,
        };

        let headers: Vec<_> = streams.iter().map(|s| s.sh).collect();
        let c_attachments: Vec<_> = attachments.c.iter().map(std::ptr::from_ref).collect();
        let file = cstring(&sides[0].path(name));
        let (c, c_calls) = setup.recorded(&sides[0], || {
            c!(mp_recorder_create(
                global,
                file.as_ptr().cast(),
                headers.as_ptr(),
                headers.len() as i32,
                c_attachments.as_ptr(),
                c_attachments.len() as i32
            ))
        });
        let mut host = MuxHost::default();
        let port_streams: Vec<_> = streams.iter().map(|s| s.port.clone()).collect();
        let (r, r_calls) = setup.recorded(&sides[1], || {
            port::mp_recorder_create(
                &mut host,
                MpvGlobal {
                    id: global.expose_provenance() as u64,
                },
                &sides[1].path(name),
                &port_streams,
                &attachments.port,
            )
        });
        assert_eq!(c_calls, r_calls, "{name}");
        seen.extend(r_calls.lines().map(str::to_owned));
        assert_eq!(c.is_null(), r.is_none());
        let Some(r) = r else {
            assert_eq!(sides[0].take_files(), sides[1].take_files());
            return None;
        };
        let clock = Clock(vec![rng.pick(&[0.0, 10.0]); streams.len()]);
        let recorders = Self {
            c,
            r,
            host,
            sides,
            streams,
            clock,
            global,
            opts,
        };
        recorders.same_state();
        Some(recorders)
    }

    fn same_state(&self) {
        let c_state = take_text(c!(dt_rec_show(self.c)));
        assert_eq!(show(&c_state), show(show_recorder(&self.r).as_bytes()));
    }

    /// Calls a function on both sides, and compares the calls and the state.
    fn call(
        &mut self,
        fail: u64,
        seen: &mut BTreeSet<String>,
        c_call: impl FnOnce(*mut c_void),
        r_call: impl FnOnce(&mut MuxHost, &mut MpRecorder),
    ) {
        let setup = Setup {
            fail,
            no_memory: true,
            global: self.global,
            opts: &self.opts,
            now: 0.0,
        };
        let ((), c_calls) = setup.recorded(&self.sides[0], || c_call(self.c));
        let (host, r) = (&mut self.host, &mut self.r);
        let ((), r_calls) = setup.recorded(&self.sides[1], || r_call(host, r));
        assert_eq!(c_calls, r_calls);
        seen.extend(r_calls.lines().map(str::to_owned));
        self.same_state();
    }

    /// `mp_recorder_feed_packet` with a new packet.
    fn feed(&mut self, rng: &mut Rng, n: usize, fail: u64, seen: &mut BTreeSet<String>) {
        let dp = self.clock.packet(rng, n);
        let port_dp = from_c_demux_packet(dp);
        self.call(
            fail,
            seen,
            |r| {
                let sink = c!(dt_rec_sink(r, n as i32));
                c!(mp_recorder_feed_packet(sink, dp));
            },
            |h, r| port::mp_recorder_feed_packet(h, r, n, Some(&port_dp)),
        );
        c!(ta_free(dp));
    }

    /// One call of any function.
    fn step(&mut self, rng: &mut Rng, seen: &mut BTreeSet<String>) {
        let n = rng.below(self.streams.len());
        let fail = if rng.chance(8) { script(rng).fail } else { 0 };
        match rng.below(60) {
            0 => {
                for _ in 0..QUEUE_MAX_PACKETS + 2 {
                    self.feed(rng, n, 0, seen);
                }
            }
            1 => self.call(
                fail,
                seen,
                |r| c!(mp_recorder_mark_discontinuity(r)),
                port::mp_recorder_mark_discontinuity,
            ),
            2 | 3 => self.call(
                fail,
                seen,
                |r| {
                    let sink = c!(dt_rec_sink(r, n as i32));
                    c!(mp_recorder_feed_packet(sink, std::ptr::null_mut()));
                },
                |h, r| port::mp_recorder_feed_packet(h, r, n, None),
            ),
            4 => self.call(
                fail,
                seen,
                |r| c!(dt_rec_check_restart(r)),
                port::check_restart,
            ),
            5 => self.call(
                fail,
                seen,
                |r| c!(dt_rec_mux_packets(r, n as i32)),
                |h, r| port::mux_packets(h, r, n),
            ),
            6 => self.call(
                fail,
                seen,
                |r| c!(dt_rec_flush_packets(r)),
                port::flush_packets,
            ),
            7 => {
                let dp = self.clock.packet(rng, n);
                let port_dp = from_c_demux_packet(dp);
                self.call(
                    fail,
                    seen,
                    |r| c!(dt_rec_mux_packet(r, n as i32, dp)),
                    |h, r| port::mux_packet(h, r, n, &port_dp),
                );
                c!(ta_free(dp));
            }
            8 => {
                let sh = if rng.chance(4) {
                    self.c
                } else {
                    self.streams[n].sh
                };
                let c_sink = c!(mp_recorder_get_sink(self.c, sh));
                let c_index = c!(dt_rec_sink_index(self.c, c_sink));
                let sink = port::mp_recorder_get_sink(&self.r, sh.expose_provenance() as u64);
                assert_eq!(c_index, sink.map_or(-1, |n| n as i32));
            }
            _ => self.feed(rng, n, fail, seen),
        }
    }

    /// `mp_recorder_destroy` on both sides. The files must be equal.
    fn destroy(self, rng: &mut Rng, seen: &mut BTreeSet<String>) {
        let Self {
            c,
            r,
            mut host,
            sides,
            global,
            opts,
            ..
        } = self;
        let setup = Setup {
            fail: if rng.chance(4) { script(rng).fail } else { 0 },
            no_memory: true,
            global,
            opts: &opts,
            now: 0.0,
        };
        let ((), c_calls) = setup.recorded(&sides[0], || c!(mp_recorder_destroy(c)));
        let ((), r_calls) = setup.recorded(&sides[1], || port::mp_recorder_destroy(&mut host, r));
        assert_eq!(c_calls, r_calls);
        seen.extend(r_calls.lines().map(str::to_owned));
        assert_eq!(sides[0].take_files(), sides[1].take_files());
    }
}

/// The messages of `recorder.c`, and the calls that show what it did.
const MESSAGES: [&str; 15] = [
    "No streams.",
    "Output format not found.",
    "Failed opening output file.",
    "Can't mux one of the input streams.",
    "Can't mux one of the attachments.",
    "Writing header failed.",
    "This is an experimental feature.",
    "Failed to allocate packet.",
    "Failed writing packet.",
    "Discontinuity at timestamp",
    "Writing trailer failed.",
    "Closing file failed",
    "Source stream misses DTS",
    "has too many queued packets; dropping.",
    "av_mallocz(",
];

#[test]
fn recorder() {
    let global = new_global();
    let mut seen = BTreeSet::new();
    let mut created = 0;
    run("recorder.c", 120, FILES, |rng| {
        let Some(mut r) = Recorders::create(rng, global, &mut seen) else {
            return;
        };
        created += 1;
        for _ in 0..rng.pick(&[0, 5, 40, 120]) {
            r.step(rng, &mut seen);
        }
        r.destroy(rng, &mut seen);
    });
    assert!(created > FILES / 4, "{created}");
    for message in MESSAGES {
        assert!(seen.iter().any(|line| line.contains(message)), "{message}");
    }
}

/// The version that `mp_recorder_create` writes to the file.
#[test]
fn version() {
    let version = copy_cstr(c!(dt_mpv_version()));
    assert_eq!(show(&version), show(rmpv_common::common::MPV_VERSION));
}

#[test]
fn stream_type_names() {
    for r#type in -3..8 {
        let name = copy_cstr(c!(stream_type_name(r#type)));
        assert_eq!(show(&name), show(&stream_type_name(r#type)));
    }
}
