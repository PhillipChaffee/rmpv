//! `common/encode_lavc.c`, with the encoders and muxers of the linked
//! `FFmpeg`.

use std::collections::BTreeSet;
use std::ffi::{c_char, c_void};
use std::fs;
use std::ptr::null_mut;

use rmpv_common::avutil::AvRational;
use rmpv_common::common::MP_NOPTS_VALUE;
use rmpv_common::demux::{STREAM_AUDIO, STREAM_SUB, STREAM_VIDEO};
use rmpv_common::encode_lavc::encoder::{self, EncoderContext};
use rmpv_common::encode_lavc::{
    self as port, EncodeLavcContext, EncodeOpts, EncoderStreamInfo, encode_opts_new, help,
};
use rmpv_common::ffmpeg::{
    AvCodecParameters, AvFrame, AvObject, AvPacket, av_codec_parameters_new, av_packet_new,
};
use rmpv_common::global::MpvGlobal;
use rmpv_common::host::Host;
use rmpv_common::msg::MpLog;
use rmpv_common::real::RealHost;
use rmpv_common::tags::MpTags;
use rmpv_common_difftest::av::{
    from_c_packet, from_c_rational, install, take_text, to_c_packet, to_c_parameters, to_c_rational,
};
use rmpv_common_difftest::mux::{
    COpts, MuxHost, Setup, Side, new_global, show_encode, show_encoder,
};
use rmpv_common_difftest::{N, run, show};
use rmpv_misc_difftest::c;
use rmpv_misc_difftest::ffi::{self, borrow};
use rmpv_misc_difftest::input::{self, Rng, cstring};

use crate::av_common::script;
use crate::cdouble::double_bits;

/// Files that are encoded.
const FILES: usize = 2500;

/// `AV_CODEC_FLAG_PASS1` and `AV_CODEC_FLAG_PASS2`.
const PASSES: [i32; 2] = [1 << 9, 1 << 10];

/// The log that the players of video and audio pass, the same for both
/// sides.
fn player_log() -> MpLog {
    MpLog {
        id: c"player".as_ptr().expose_provenance() as u64,
    }
}

/// The pointer that the port has as a number.
const fn c_log(log: MpLog) -> *mut c_void {
    std::ptr::with_exposed_provenance_mut(log.id as usize)
}

fn strings(list: &[&str]) -> Vec<Vec<u8>> {
    list.iter().map(|s| s.as_bytes().to_vec()).collect()
}

fn string(rng: &mut Rng, of: &[Option<&str>]) -> Option<Vec<u8>> {
    rng.pick(of).map(|s| s.as_bytes().to_vec())
}

/// Options that reach an encoder in most cases.
fn options(rng: &mut Rng) -> EncodeOpts {
    let mut opts = any_options(rng);
    // Matroska and MP4 have x264 for video. It does not encode the same frames
    // to the same bytes each time, and keeps the log of its first pass in a
    // file of its own in the current folder.
    let ends_with = |end: &[u8]| opts.file.as_ref().is_some_and(|file| file.ends_with(end));
    let x264 =
        opts.format.as_deref() == Some(b"matroska") || ends_with(b"mkv") || ends_with(b"mp4");
    if opts.vcodec.is_none() && x264 {
        opts.vcodec = Some(b"mpeg4".to_vec());
    }
    opts
}

fn any_options(rng: &mut Rng) -> EncodeOpts {
    EncodeOpts {
        file: string(
            rng,
            &[
                Some("DIR/out.mkv"),
                Some("DIR/out.mkv"),
                Some("DIR/out.mkv"),
                Some("DIR/out.mp4"),
                Some("DIR/out.avi"),
                Some("DIR/out.ts"),
                Some("DIR/out%d.jpg"),
                Some("~/home.mkv"),
                Some("DIR/out.no_such_format"),
                Some("DIR/no_such_folder/out.mkv"),
            ],
        ),
        format: string(
            rng,
            &[
                None,
                None,
                None,
                None,
                Some(""),
                Some("matroska"),
                Some("image2"),
                Some("nope"),
            ],
        ),
        fopts: strings(rng.pick(&[
            &[],
            &[],
            &["avoid_negative_ts", "disabled"],
            &["no_such_option", "1", "flush_packets", "1"],
            &["cluster_time_limit", "not a number"],
        ])),
        vcodec: string(
            rng,
            &[
                None,
                None,
                Some("mpeg4"),
                Some("mpeg4"),
                Some("mjpeg"),
                Some("ffv1"),
                Some("nope"),
                Some("pcm_s16le"),
            ],
        ),
        vopts: strings(rng.pick(&[
            &[],
            &[],
            &["b", "200k", "g", "3"],
            &["flags", "+pass1"],
            &["flags", "+pass2"],
            &["flags", "+pass1+pass2"],
            &["no_such_option", "1"],
        ])),
        acodec: string(
            rng,
            &[
                None,
                None,
                Some(""),
                Some("pcm_s16le"),
                Some("flac"),
                // Experimental. Others do not do here: dca does not encode the
                // same frame to the same bytes each time, and vorbis can give
                // empty packets without an end.
                Some("s302m"),
                Some("nope"),
                Some("mjpeg"),
            ],
        ),
        aopts: strings(rng.pick(&[
            &[],
            &[],
            &["b", "96k"],
            &["flags", "+pass1"],
            &["nope", "2"],
        ])),
        rawts: rng.chance(2),
        copy_metadata: !rng.chance(3),
        set_metadata: strings(rng.pick(&[
            &[],
            &[],
            &["title", "A song", "b", "2"],
            &["a", "set", "A", "again"],
        ])),
        remove_metadata: strings(rng.pick(&[&[], &[], &["title"], &["B", "nope"]])),
    }
}

/// The options as the C and the port get them, each with its folder.
fn for_side(opts: &EncodeOpts, side: &Side) -> COpts {
    COpts::new(&EncodeOpts {
        file: opts
            .file
            .as_ref()
            .map(|file| side.path(std::str::from_utf8(file).unwrap())),
        ..opts.clone()
    })
}

/// An encoder on each side.
struct Encoder {
    c: *mut c_void,
    r: EncoderContext,
    /// Whether `mp_encoder_init_codec_and_muxer` ran, and succeeded.
    ready: Option<bool>,
    pts: i64,
    frames: i32,
}

/// A context on each side, or none if `encode_lavc_init` failed.
struct Session<'a> {
    c: *mut c_void,
    r: Option<EncodeLavcContext>,
    host: MuxHost,
    sides: &'a [Side; 2],
    opts: [COpts; 2],
    global: *mut c_void,
    now: f64,
    encoders: Vec<Encoder>,
    seen: &'a mut BTreeSet<String>,
}

impl<'a> Session<'a> {
    /// Calls `encode_lavc_init` on both sides.
    fn new(
        opts: &EncodeOpts,
        global: *mut c_void,
        sides: &'a [Side; 2],
        fail: u64,
        seen: &'a mut BTreeSet<String>,
    ) -> Self {
        let mut session = Self {
            c: null_mut(),
            r: None,
            host: MuxHost::default(),
            sides,
            opts: [for_side(opts, &sides[0]), for_side(opts, &sides[1])],
            global,
            now: 100.0,
            encoders: Vec::new(),
            seen,
        };
        let port_global = MpvGlobal {
            id: global.expose_provenance() as u64,
        };
        let (c, r) = session.call(
            fail,
            |_, _| c!(encode_lavc_init(global)),
            |h, _, _| port::encode_lavc_init(h, port_global),
        );
        assert_eq!(c.is_null(), r.is_none());
        session.c = c;
        session.r = r;
        session.same_state();
        session
    }

    /// Calls a function on both sides, with the context and the encoders,
    /// and compares the calls that it made.
    fn call<C, R>(
        &mut self,
        fail: u64,
        c_call: impl FnOnce(*mut c_void, &[Encoder]) -> C,
        r_call: impl FnOnce(&mut MuxHost, Option<&EncodeLavcContext>, &mut [Encoder]) -> R,
    ) -> (C, R) {
        let setup = |n: usize| Setup {
            fail,
            no_memory: false,
            global: self.global,
            opts: &self.opts[n],
            now: self.now,
        };
        let (c, c_calls) = setup(0).recorded(&self.sides[0], || c_call(self.c, &self.encoders));
        let (host, r, encoders) = (&mut self.host, self.r.as_ref(), &mut self.encoders);
        let (r, r_calls) = setup(1).recorded(&self.sides[1], || r_call(host, r, encoders));
        assert_eq!(c_calls, r_calls);
        self.seen.extend(r_calls.lines().map(str::to_owned));
        (c, r)
    }

    fn same_state(&self) {
        let Some(r) = &self.r else { return };
        let c_text = take_text(c!(dt_enc_show(self.c)));
        let c_text = self.sides[0].hide(&String::from_utf8_lossy(&c_text));
        assert_eq!(c_text, self.sides[1].hide(&show_encode(r)));
        for e in &self.encoders {
            let c_text = take_text(c!(dt_enc_show_encoder(e.c)));
            assert_eq!(show(&c_text), show(show_encoder(&e.r).as_bytes()));
        }
    }

    /// A call whose results are equal, and the state after it.
    fn same<T: PartialEq + std::fmt::Debug>(
        &mut self,
        fail: u64,
        c_call: impl FnOnce(*mut c_void, &[Encoder]) -> T,
        r_call: impl FnOnce(&mut MuxHost, &EncodeLavcContext, &mut [Encoder]) -> T,
    ) -> T {
        let (c, r) = self.call(fail, c_call, |h, ctx, e| r_call(h, ctx.unwrap(), e));
        assert_eq!(c, r);
        self.same_state();
        r
    }

    fn set_metadata(&mut self, rng: &mut Rng) {
        let c_tags = c!(dt_tags_new());
        let mut tags = MpTags {
            keys: Vec::new(),
            values: Vec::new(),
        };
        for _ in 0..rng.below(4) {
            let key = rng.pick(&[&b"title"[..], b"a", b"A", b"b"]);
            let value = input::text(rng, 5);
            let (k, v) = (cstring(key), cstring(&value));
            c!(dt_tags_push(c_tags, k.as_ptr().cast(), v.as_ptr().cast()));
            tags.keys.push(key.to_vec());
            tags.values.push(value);
        }
        self.same(
            0,
            |ctx, _| c!(encode_lavc_set_metadata(ctx, c_tags)),
            |h, ctx, _| port::encode_lavc_set_metadata(h, ctx, &tags),
        );
        c!(ta_free(c_tags));
    }

    fn expect_stream(&mut self, r#type: i32) {
        self.same(
            0,
            |ctx, _| c!(encode_lavc_expect_stream(ctx, r#type)),
            |h, ctx, _| port::encode_lavc_expect_stream(h, ctx, r#type),
        );
    }

    /// `mp_encoder_context_alloc`, and the parameters that the player sets.
    fn alloc(&mut self, rng: &mut Rng, r#type: i32, fail: u64) {
        let log = player_log();
        let (c, r) = self.call(
            fail,
            |ctx, _| c!(mp_encoder_context_alloc(ctx, r#type, c_log(log))),
            |h, ctx, _| encoder::mp_encoder_context_alloc(h, ctx, r#type, log),
        );
        assert_eq!(c.is_null(), r.is_none());
        let Some(r) = r else {
            self.same_state();
            return;
        };
        // 1 is no width that an encoder takes.
        let width = rng.pick(&[16, 32, 32, 48, 1]);
        let rate = if r#type == STREAM_VIDEO {
            rng.pick(&[25, 30])
        } else {
            rng.pick(&[44100, 48000, 48000, 7])
        };
        for avctx in [c!(dt_enc_encoder(c)), c_log(MpLog { id: r.encoder.id })] {
            c!(dt_enc_setup(avctx, width, rate, 0));
        }
        self.encoders.push(Encoder {
            c,
            r,
            ready: None,
            pts: 0,
            frames: 0,
        });
        self.same_state();
    }

    fn init_encoder(&mut self, n: usize, fail: u64) {
        fill_empty_logs(self.sides);
        let ready = self.same(
            fail,
            |_, e| c!(mp_encoder_init_codec_and_muxer(e[n].c)),
            |h, ctx, e| encoder::mp_encoder_init_codec_and_muxer(h, &mut e[n].r, ctx),
        );
        self.encoders[n].ready = Some(ready);
    }

    /// `mp_encoder_encode` with a new frame, or with NULL.
    fn encode(&mut self, rng: &mut Rng, n: usize, flush: bool, fail: u64) {
        let e = &mut self.encoders[n];
        let mut frames = [null_mut(); 2];
        if !flush {
            let avctx = [c!(dt_enc_encoder(e.c)), c_log(MpLog { id: e.r.encoder.id })];
            frames = avctx.map(|c| c!(dt_frame_new(c, e.frames, e.pts)));
            e.frames += 1;
            e.pts += if e.r.r#type == STREAM_VIDEO {
                rng.pick(&[1, 1, 1, 2, 0])
            } else {
                rng.pick(&[256, 1152])
            };
        }
        let frame = (!flush).then(|| AvFrame {
            ptr: frames[1].expose_provenance() as u64,
            pts: c!(dt_frame_pts(frames[1])),
        });
        self.same(
            fail,
            |_, e| c!(mp_encoder_encode(e[n].c, frames[0])),
            |h, ctx, e| encoder::mp_encoder_encode(h, &mut e[n].r, ctx, frame),
        );
        for frame in frames {
            c!(dt_frame_free(frame));
        }
    }

    /// `encode_lavc_add_packet` with any packet.
    fn add_packet(&mut self, rng: &mut Rng, n: usize, fail: u64) {
        let mut pkt = av_packet_new();
        pkt.pts = self.encoders[n].pts;
        pkt.dts = pkt.pts;
        pkt.duration = rng.pick(&[0, 1, 100]);
        let mut data = input::bytes(rng, 20);
        data.push(1);
        pkt.data = data.as_ptr().expose_provenance() as u64;
        pkt.size = data.len() as i32;
        // The first write into the muxer makes a copy of data that no buffer
        // holds, so each side has its own packet.
        let flat = to_c_packet(&pkt);
        let c_pkt = c!(dt_av_packet_new(&raw const flat));
        let own = c!(dt_av_packet_new(&raw const flat));
        let mut r_pkt: AvPacket = from_c_packet(borrow::<ffi::AvPacket>(own.cast()));
        self.same(
            fail,
            |_, e| c!(dt_enc_add_packet(e[n].c, c_pkt)),
            |h, ctx, e| {
                let dst = e[n].r.mux_stream.as_ref().unwrap();
                port::encode_lavc_add_packet(h, ctx, dst, &mut r_pkt);
            },
        );
    }

    /// `encode_lavc_add_stream` of a stream without an encoder.
    fn add_stream(&mut self, rng: &mut Rng) {
        let codec_type = rng.below(4) as i32 - 1;
        let codecpar = parameters(codec_type);
        let info = EncoderStreamInfo {
            timebase: AvRational { num: 1, den: 1000 },
            codecpar,
        };
        let c_par = to_c_parameters(&info.codecpar);
        self.same(
            0,
            |ctx, _| {
                c!(dt_enc_add_stream(
                    ctx,
                    to_c_rational(info.timebase),
                    &raw const *c_par.par
                ))
            },
            |h, ctx, _| port::encode_lavc_add_stream(h, ctx, &info).is_some(),
        );
    }

    /// One call of any function that an encoding program may call.
    fn step(&mut self, rng: &mut Rng) {
        let fail = if rng.chance(10) { script(rng).fail } else { 0 };
        self.now += rng.below(1000) as f64 / 128.0;
        match rng.below(40) {
            0 => self.expect_stream(rng.pick(&[STREAM_VIDEO, STREAM_AUDIO, STREAM_SUB])),
            1 => self.add_stream(rng),
            2 => {
                self.same(
                    0,
                    |ctx, _| c!(encode_lavc_discontinuity(ctx)),
                    |h, ctx, _| port::encode_lavc_discontinuity(h, Some(ctx)),
                );
            }
            3 => self.set_state(rng),
            4 => {
                self.same(
                    0,
                    |ctx, _| c!(encode_lavc_didfail(ctx)),
                    |h, ctx, _| port::encode_lavc_didfail(h, Some(ctx)),
                );
            }
            5 => {
                self.same(
                    fail,
                    |ctx, _| c!(dt_enc_maybe_init_muxer(ctx)),
                    |h, ctx, _| {
                        let mut p = RealHost.encode_take(ctx.lock);
                        port::maybe_init_muxer(h, ctx, &mut p);
                        RealHost.encode_put(ctx.lock, p);
                    },
                );
            }
            6 => {
                let codec_type = rng.below(5) as i32 - 1;
                self.same(
                    0,
                    |ctx, _| c!(dt_enc_find_mux_stream(ctx, codec_type)),
                    |_, ctx, _| {
                        let p = RealHost.encode_take(ctx.lock);
                        let found = port::find_mux_stream(&p, codec_type);
                        RealHost.encode_put(ctx.lock, p);
                        found.map_or(-1, |n| n as i32)
                    },
                );
            }
            7 | 8 => self.status(rng.below(4001) as f32 / 4000.0, 80),
            _ => self.step_encoder(rng, fail),
        }
    }

    /// One call of a function that takes an encoder, if there is one.
    fn step_encoder(&mut self, rng: &mut Rng, fail: u64) {
        if self.encoders.is_empty() {
            return;
        }
        let n = rng.below(self.encoders.len());
        match self.encoders[n].ready {
            None if rng.chance(8) => {
                self.same(
                    fail,
                    |_, e| c!(dt_enc_2pass_prepare(e[n].c)),
                    |h, ctx, e| encoder::encoder_2pass_prepare(h, &mut e[n].r, ctx),
                );
            }
            None => {
                let fail = if rng.chance(3) { script(rng).fail } else { 0 };
                self.init_encoder(n, fail);
            }
            Some(false) => {}
            Some(true) if rng.chance(12) => self.add_packet(rng, n, fail),
            Some(true) if rng.chance(12) => {
                self.same(
                    0,
                    |_, e| from_c_rational(c!(mp_encoder_get_mux_timebase_unlocked(e[n].c))),
                    |h, _, e| encoder::mp_encoder_get_mux_timebase_unlocked(h, &e[n].r),
                );
            }
            // libavcodec crashes on a frame for an encoder of subtitles.
            Some(true) if self.encoders[n].r.r#type == STREAM_SUB => {}
            Some(true) => self.encode(rng, n, rng.clone().chance(25), fail),
        }
    }

    /// Sets the counters, and what only the players change.
    fn set_state(&mut self, rng: &mut Rng) {
        let small = |rng: &mut Rng| rng.pick(&[0, 1, 1000, 123_456_789]);
        let ints = [small(rng), small(rng), small(rng)];
        let mut time = || {
            if rng.chance(8) {
                f64::from_bits(double_bits(rng))
            } else {
                rng.below(200_000) as f64 / 1024.0
            }
        };
        let dbls = [time(), time(), time(), f64::from_bits(MP_NOPTS_VALUE)];
        let Some(ctx) = &self.r else { return };
        c!(dt_enc_set_state(self.c, ints.as_ptr(), dbls.as_ptr()));
        let mut p = RealHost.encode_take(ctx.lock);
        p.abytes = ints[0];
        p.vbytes = ints[1];
        p.frames = ints[2] as u32;
        p.t0 = dbls[0].to_bits();
        p.audioseconds = dbls[1].to_bits();
        p.next_in_pts = dbls[2].to_bits();
        p.discontinuity_pts_offset = dbls[3].to_bits();
        RealHost.encode_put(ctx.lock, p);
    }

    /// `encode_lavc_getstatus`.
    fn status(&mut self, relative_position: f32, size: usize) {
        let mut c_buf = vec![0xaa_u8; size];
        let mut r_buf = c_buf.clone();
        self.same(
            0,
            |ctx, _| {
                c!(encode_lavc_getstatus(
                    ctx,
                    c_buf.as_mut_ptr().cast(),
                    size as i32,
                    relative_position
                ))
            },
            |h, ctx, _| {
                let position = relative_position.to_bits();
                port::encode_lavc_getstatus(h, Some(ctx), &mut r_buf, size as i32, position)
            },
        );
        assert_eq!(show(&c_buf), show(&r_buf));
    }

    /// What the players do between the start and the end, in random order.
    fn use_all(&mut self, rng: &mut Rng) {
        if rng.chance(2) {
            self.set_metadata(rng);
        }
        let types = rng.pick(&[
            &[STREAM_VIDEO][..],
            &[STREAM_AUDIO],
            &[STREAM_VIDEO, STREAM_AUDIO],
            &[STREAM_AUDIO, STREAM_VIDEO, STREAM_VIDEO],
            &[STREAM_VIDEO, STREAM_SUB],
            &[],
        ]);
        for r#type in types {
            self.expect_stream(*r#type);
        }
        for r#type in types {
            let fail = any_fail(rng);
            self.alloc(rng, *r#type, fail);
        }
        for _ in 0..rng.pick(&[0, 10, 30, 60]) {
            self.step(rng);
        }
    }

    /// Frees the encoders, as the players do, and then the context. Whether
    /// the encoding succeeded.
    fn free(mut self, fail: u64) -> bool {
        while let Some(e) = self.encoders.pop() {
            self.call(
                fail,
                |_, _| c!(ta_free(e.c)),
                |h, _, _| encoder::encoder_destroy(h, e.r),
            );
        }
        let r = self.r.take();
        let (c, r) = self.call(
            fail,
            |ctx, _| c!(encode_lavc_free(ctx)),
            |h, _, _| port::encode_lavc_free(h, r),
        );
        assert_eq!(c, r);
        r
    }
}

/// Now and then a call that fails.
const fn any_fail(rng: &mut Rng) -> u64 {
    if rng.chance(6) { script(rng).fail } else { 0 }
}

/// The parameters of a stream that has no encoder here.
fn parameters(codec_type: i32) -> AvCodecParameters {
    let mut par = av_codec_parameters_new();
    par.codec_type = codec_type;
    // AV_CODEC_ID_MPEG4, AV_CODEC_ID_PCM_S16LE and AV_CODEC_ID_SUBRIP.
    par.codec_id = match codec_type {
        0 => 12,
        1 => 0x10000,
        _ => 0x1780d,
    };
    (par.width, par.height) = (32, 16);
    par.sample_rate = 48000;
    par.sample_aspect_ratio = AvRational { num: 4, den: 3 };
    par
}

/// The same files on both sides, which it removes unless `keep`.
fn same_files(sides: &[Side; 2]) -> usize {
    let (c, r) = (sides[0].take_files(), sides[1].take_files());
    assert_eq!(c.keys().collect::<Vec<_>>(), r.keys().collect::<Vec<_>>());
    for (name, bytes) in &c {
        assert!(*bytes == r[name], "{}", name.display());
    }
    c.len()
}

/// Writes a text to each log of a first pass that is empty. An encoder leaves
/// one until it has a packet, and where a second encoder of the session reads
/// it, libavcodec reads past the end of the text.
fn fill_empty_logs(sides: &[Side; 2]) {
    for side in sides {
        for file in fs::read_dir(side.dir()).unwrap() {
            let path = file.unwrap().path();
            let is_log = path.to_string_lossy().ends_with("-pass1.log");
            if is_log && fs::metadata(&path).unwrap().len() == 0 {
                fs::write(&path, "no log").unwrap();
            }
        }
    }
}

/// Writes a file in the place of the log of a first pass for both sides.
fn write_pass1_log(rng: &mut Rng, sides: &[Side; 2], opts: &EncodeOpts) {
    let Some(file) = opts
        .file
        .as_deref()
        .and_then(|file| file.strip_prefix(b"DIR/"))
    else {
        return;
    };
    // Not an empty one, see `fill_empty_logs`.
    let text = rng.pick(&[
        &b"no log"[..],
        b"in:0 out:0 type:1 q:236 itex:0 ptex:0 mv:0 misc:0 fcode:1 bcode:1 mc-var:0 var:0 \
          icount:2 skipcount:0 hbits:150;\n",
    ]);
    let name = format!("{}-video-pass1.log", std::str::from_utf8(file).unwrap());
    for side in sides {
        // The name may have a folder that does not exist.
        let _ = fs::write(side.dir().join(&name), text);
    }
}

/// The messages of `encode_lavc.c` in a session, and the calls that show
/// what it did.
const MESSAGES: [&str; 29] = [
    "format not found",
    "setting metadata value",
    "removing metadata key",
    "no data written to target file",
    "error writing trailer",
    "muxing overhead",
    "Closing file failed",
    "Opening output file",
    "could not open 'DIR",
    "Opening muxer: ",
    "Failed to initialize muxer.",
    "no_such_option",
    "Cannot add a stream during encoding.",
    "Cannot add a stream at runtime.",
    "Encoder was reinitialized; this is not allowed.",
    "Writing packet failed.",
    "codec 'nope' not found.",
    "has wrong media type",
    "codec for video not found",
    "Reading 2-pass log",
    "disabling 2-pass encoding at pass 2",
    "could not read",
    "Writing to 2-pass log",
    "disabling 2-pass encoding at pass 1",
    "Experimental codec selected!",
    "Could not initialize encoder.",
    "new data after sending EOF to encoder",
    "error encoding at 0.",
    "error encoding at EOF",
];

#[test]
fn encode_lavc() {
    let global = new_global();
    let mut seen = BTreeSet::new();
    let (mut succeeded, mut files) = (0, 0);
    run("encode_lavc.c", 130, FILES, |rng| {
        let sides = [Side::new(), Side::new()];
        let opts = options(rng);
        if rng.chance(2) {
            write_pass1_log(rng, &sides, &opts);
        }
        let fail = any_fail(rng);
        let mut session = Session::new(&opts, global, &sides, fail, &mut seen);
        if session.r.is_some() {
            session.use_all(rng);
        }
        let fail = if rng.chance(3) { script(rng).fail } else { 0 };
        succeeded += usize::from(session.free(fail));
        files += same_files(&sides);
    });
    assert!(!seen.iter().any(|line| line.contains("[libx264]")));
    assert!(succeeded > FILES / 10, "{succeeded}");
    assert!(files > FILES / 4, "{files}");
    for message in MESSAGES {
        assert!(seen.iter().any(|line| line.contains(message)), "{message}");
    }
}

/// The options of a whole encoding of a few frames to one file.
fn two_pass_options(pass: &str) -> EncodeOpts {
    EncodeOpts {
        file: Some(b"DIR/out.mkv".to_vec()),
        vcodec: Some(b"mpeg4".to_vec()),
        vopts: strings(&["b", "50k", "flags", pass]),
        ..encode_opts_new()
    }
}

/// The second pass reads what the first one wrote.
#[test]
fn two_passes() {
    let global = new_global();
    run("encoder_2pass_prepare", 131, 50, |rng| {
        let sides = [Side::new(), Side::new()];
        let mut seen = BTreeSet::new();
        let frames = 1 + rng.below(20);
        for (pass, flag) in ["+pass1", "+pass2"].into_iter().zip(PASSES) {
            let mut session = Session::new(&two_pass_options(pass), global, &sides, 0, &mut seen);
            session.expect_stream(STREAM_VIDEO);
            session.alloc(&mut Rng(3), STREAM_VIDEO, 0);
            session.init_encoder(0, 0);
            let flags = RealHost.avctx_flags(session.encoders[0].r.encoder);
            assert_eq!(flags & (PASSES[0] | PASSES[1]), flag);
            for n in 0..=frames {
                // The encoder aborts on a log of frames without an order.
                session.encoders[0].pts = n as i64;
                session.encode(rng, 0, n == frames, 0);
            }
            assert!(session.free(0));
        }
        assert_eq!(same_files(&sides), 2);
        assert!(seen.iter().any(|line| line.contains("stream_write_buffer")));
        assert!(!seen.iter().any(|line| line.contains("disabling 2-pass")));
    });
}

/// `encode_lavc_getstatus` with any numbers, and a context that failed.
#[test]
fn encode_lavc_getstatus() {
    let global = new_global();
    let sides = [Side::new(), Side::new()];
    let mut seen = BTreeSet::new();
    let opts = EncodeOpts {
        acodec: Some(b"pcm_s16le".to_vec()),
        ..two_pass_options("+pass1")
    };
    let mut session = Session::new(&opts, global, &sides, 0, &mut seen);
    session.expect_stream(STREAM_AUDIO);
    let count = |session: &mut Session<'_>, seed, count| {
        run("encode_lavc_getstatus", seed, count, |rng| {
            session.set_state(rng);
            session.now = if rng.chance(8) {
                f64::from_bits(double_bits(rng))
            } else {
                rng.below(400_000) as f64 / 1024.0
            };
            let position = match rng.below(4) {
                0 => f32::from_bits(rng.next_u64() as u32),
                1 => rng.pick(&[0.0, -0.0, 1.0, 0.0001, 0.000_100_001, -1.0, 2.0]),
                _ => rng.below(1000) as f32 / 1000.0,
            };
            let size = rng.pick(&[1, 2, 10, 25, 80, 80, 80]);
            session.status(position, size);
        });
    };
    count(&mut session, 132, N / 10);
    // With an open file, whose size it prints.
    session.alloc(&mut Rng(2), STREAM_AUDIO, 0);
    session.init_encoder(0, 0);
    for _ in 0..40 {
        session.encode(&mut Rng(2), 0, false, 0);
    }
    count(&mut session, 133, N / 10);
    session.free(0);
}

/// Without a context these functions do nothing.
#[test]
fn no_context() {
    let global = new_global();
    let sides = [Side::new(), Side::new()];
    let mut seen = BTreeSet::new();
    // Without `--o` the program has no context. A format that does not exist
    // gives none either.
    let opts = EncodeOpts {
        file: Some(b"DIR/out.nope".to_vec()),
        ..two_pass_options("+pass1")
    };
    let mut session = Session::new(&opts, global, &sides, 0, &mut seen);
    assert!(session.r.is_none());
    session.alloc(&mut Rng(1), STREAM_VIDEO, 0);
    assert!(session.encoders.is_empty());
    let mut buf = [0_u8; 4];
    let (c, r) = session.call(
        0,
        |ctx, _| {
            c!(encode_lavc_discontinuity(ctx));
            let status = c!(encode_lavc_getstatus(ctx, null_mut(), 0, 0.0));
            (status, c!(encode_lavc_didfail(ctx)))
        },
        |h, ctx, _| {
            port::encode_lavc_discontinuity(h, ctx);
            let status = port::encode_lavc_getstatus(h, ctx, &mut buf, 4, 0);
            (status, port::encode_lavc_didfail(h, ctx))
        },
    );
    assert_eq!(c, r);
    assert!(session.free(0));
    let wanted = "the option --o (output file) must be specified";
    assert!(seen.iter().any(|line| line.contains(wanted)));
}

/// `-` is the standard output, which this test does not write to.
#[test]
fn to_stdout() {
    let global = new_global();
    for file in ["-", "pipe:1", "--"] {
        let sides = [Side::new(), Side::new()];
        let mut seen = BTreeSet::new();
        let opts = EncodeOpts {
            file: Some(file.as_bytes().to_vec()),
            format: Some(b"matroska".to_vec()),
            ..encode_opts_new()
        };
        let session = Session::new(&opts, global, &sides, 0, &mut seen);
        assert!(!session.free(0));
        let path = if file == "--" { "--" } else { "pipe:1" };
        let wanted = format!("mp_get_user_path(1, {path})");
        assert!(seen.iter().any(|line| line.contains(&wanted)), "{file}");
    }
}

/// `find_codec_for` and `encode_lavc_stream_type_ok`, with all formats.
#[test]
fn find_codec_for() {
    let global = new_global();
    let mut seen = BTreeSet::new();
    install();
    let formats: Vec<_> = {
        let mut iter = 0;
        std::iter::from_fn(|| RealHost.av_muxer_iterate(&mut iter))
            .map(|format| format.name)
            .collect()
    };
    run(
        "find_codec_for, encode_lavc_stream_type_ok",
        134,
        2000,
        |rng| {
            let sides = [Side::new(), Side::new()];
            let mut opts = options(rng);
            opts.file = string(rng, &[Some("DIR/out.mkv"), Some("DIR/out.jpg"), Some("-")]);
            // The first of the names that the format has.
            let format = &formats[rng.below(formats.len())];
            let name = format.split(|c| *c == b',').next().unwrap();
            opts.format = Some(name.to_vec());
            if rng.chance(4) {
                opts.vcodec = Some(Vec::new());
            }
            let mut session = Session::new(&opts, global, &sides, 0, &mut seen);
            for r#type in [STREAM_VIDEO, STREAM_AUDIO, STREAM_SUB, 3, -1] {
                let fail = u64::from(rng.chance(8));
                session.same(
                    fail,
                    |ctx, _| {
                        let mut used_auto = false;
                        let codec = c!(dt_enc_find_codec_for(ctx, r#type, &raw mut used_auto));
                        (codec.expose_provenance() as u64, used_auto)
                    },
                    |h, ctx, _| {
                        let (codec, used_auto) = encoder::find_codec_for(h, ctx, r#type);
                        (codec.map_or(0, |codec| codec.ptr), used_auto)
                    },
                );
                session.same(
                    fail,
                    |ctx, _| c!(encode_lavc_stream_type_ok(ctx, r#type)),
                    |h, ctx, _| encoder::encode_lavc_stream_type_ok(h, ctx, r#type),
                );
            }
            session.free(0);
        },
    );
}

/// Calls a function that takes only a log on both sides.
fn same_calls<T: PartialEq + std::fmt::Debug>(
    opts: &EncodeOpts,
    c_call: impl FnOnce(*mut c_void) -> T,
    r_call: impl FnOnce(&mut MuxHost, MpvGlobal) -> T,
) -> String {
    let side = Side::new();
    let c_opts = COpts::new(opts);
    let global = new_global();
    let setup = Setup {
        fail: 0,
        no_memory: false,
        global,
        opts: &c_opts,
        now: 0.0,
    };
    let (c, c_calls) = setup.recorded(&side, || c_call(global));
    let port_global = MpvGlobal {
        id: global.expose_provenance() as u64,
    };
    let (r, r_calls) = setup.recorded(&side, || r_call(&mut MuxHost::default(), port_global));
    assert_eq!(c, r);
    assert!(c_calls == r_calls, "{opts:?}");
    r_calls
}

#[test]
fn encode_lavc_showhelp() {
    let mut all = String::new();
    // First each option alone asks for help, then random ones do.
    let mut case = 0;
    run("encode_lavc_showhelp", 135, 46, |rng| {
        let mut option = 0;
        let mut help = |others: &[&str]| {
            option += 1;
            if case < 6 {
                return (option == case + 1).then(|| b"help".to_vec());
            }
            let n = rng.below(others.len() + 3);
            others.get(n).map_or_else(
                || (n > others.len()).then(|| b"help".to_vec()),
                |s| Some(s.as_bytes().to_vec()),
            )
        };
        let opts = EncodeOpts {
            format: help(&["", "helper"]),
            fopts: help(&["helper"]).into_iter().collect(),
            vcodec: help(&["", "mpeg4", "flac"]),
            vopts: help(&["b"]).into_iter().collect(),
            acodec: help(&["", "flac", "mpeg4"]),
            aopts: help(&["b"]).into_iter().collect(),
            ..encode_opts_new()
        };
        case += 1;
        let c_opts = COpts::new(&opts);
        let log = player_log();
        all += &same_calls(
            &opts,
            |_| c!(encode_lavc_showhelp(c_log(log), &raw const c_opts.opts)),
            |h, _| help::encode_lavc_showhelp(h, log, &opts),
        );
    });
    for text in [
        "  --of=matroska      Matroska",
        "Additionally, for --of=matroska",
        "Additionally, for --ovc=mpeg4",
        "Additionally, for --oac=flac",
        "  --ovc=mpeg4        MPEG-4 part 2",
        "  --oac=flac         FLAC",
    ] {
        assert!(all.contains(text), "{text}");
    }
}

/// `encode_lavc_printoptions` for classes with every type of option.
#[test]
fn encode_lavc_printoptions() {
    install();
    let mut objects = vec![
        c!(avformat_alloc_context()),
        c!(avcodec_alloc_context3(std::ptr::null())),
    ];
    let mut iter = 0;
    while let Some(format) = RealHost.av_muxer_iterate(&mut iter) {
        objects.extend(format.priv_class.map(|class| c_log(MpLog { id: class.id })));
    }
    run("encode_lavc_printoptions", 136, 300, |rng| {
        let object = objects[rng.pick(&[0, 0, 1, 1, rng.clone().below(objects.len())])];
        let unit = rng.pick(&[None, None, Some("flags"), Some("avioflags"), Some("nope")]);
        let (filter_and, filter_eq) = (
            rng.pick(&[0, 1, 1 | 16, 1 | 8, 2]),
            rng.pick(&[0, 1, 1 | 16, 1 | 8, 2]),
        );
        let log = player_log();
        let c_unit = unit.map(|unit| cstring(unit.as_bytes()));
        same_calls(
            &encode_opts_new(),
            |_| {
                c!(dt_enc_printoptions(
                    c_log(log),
                    object,
                    c"<in>".as_ptr(),
                    c"<sub>".as_ptr(),
                    c_unit
                        .as_ref()
                        .map_or(std::ptr::null(), |unit| unit.as_ptr().cast::<c_char>()),
                    filter_and,
                    filter_eq
                ));
            },
            |h, _| {
                help::encode_lavc_printoptions(
                    h,
                    log,
                    AvObject {
                        id: object.expose_provenance() as u64,
                    },
                    b"<in>",
                    b"<sub>",
                    unit.map(str::as_bytes),
                    filter_and,
                    filter_eq,
                );
            },
        );
    });
}

#[test]
fn mp_encoder_update_log() {
    for (file, to_stderr) in [
        (None, false),
        (Some("-"), true),
        (Some("/dev/stdout"), true),
        (Some("pipe:"), true),
        (Some("pipe:1"), true),
        (Some(""), false),
        (Some("pipe:12"), false),
        (Some("out.mkv"), false),
    ] {
        let opts = EncodeOpts {
            file: file.map(|file| file.as_bytes().to_vec()),
            ..encode_opts_new()
        };
        let calls = same_calls(
            &opts,
            |global| c!(mp_encoder_update_log(global)),
            encoder::mp_encoder_update_log,
        );
        assert_eq!(calls.contains("mp_msg_force_stderr(1, 1)"), to_stderr);
    }
}

/// The values of the options that no one set.
#[test]
fn defaults() {
    let mut others_zero = false;
    let copy_metadata = c!(dt_enc_defaults(&raw mut others_zero));
    assert!(others_zero);
    let opts = encode_opts_new();
    assert_eq!(opts.copy_metadata, copy_metadata);
    let c_opts = COpts::new(&opts).opts;
    assert!(c_opts.file.is_null() && c_opts.fopts.is_null() && !c_opts.rawts);
}
