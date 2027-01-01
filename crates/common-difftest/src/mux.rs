//! Both sides of a test of `common/recorder.c` or `common/encode_lavc.c`.
//!
//! [`Setup::recorded`] runs either side and returns what it called outside
//! `common/`, with the messages and the locks, in one text: see
//! `shim/mux_shim.c`. [`MuxHost`] is the port's host, which calls the same
//! functions as the C. The `show_*` functions write the state of the port as
//! the shims `static_recorder.c` and `static_encode_lavc.c` write that of the
//! C.

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut, with_exposed_provenance_mut};
use std::sync::atomic::{AtomicU32, Ordering};

use rmpv_common::real::RealHost;
use rmpv_common::recorder::MpRecorder;
use rmpv_common::{encode_lavc::EncodeLavcContext, encode_lavc::EncoderContext};
use rmpv_misc::cprintf::vsnprintf;
use rmpv_misc_difftest::ffi::{self, borrow};
use rmpv_misc_difftest::input::cstring;
use rmpv_misc_difftest::{c, copy_cstr, copy_out};

use crate::av::{self, from_c_packet, take_text, to_c_packet};
use crate::host::prelude::*;
use crate::host::{real_av_common, real_av_log, real_demuxer, real_muxer, real_stats};

/// The name of a side's folder in a path, before [`Side::path`] fills it in.
pub const DIR: &str = "DIR";

/// One side of a test: a folder for the files it writes, which goes with it.
#[derive(Debug)]
pub struct Side {
    dir: PathBuf,
}

impl Side {
    /// A side with an empty folder.
    ///
    /// # Panics
    ///
    /// If there is no folder for temporary files.
    #[must_use]
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("rmpv-mux-{}-{n:06}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self { dir }
    }

    /// The path with the folder in place of [`DIR`].
    ///
    /// # Panics
    ///
    /// If the folder's name is not UTF-8.
    #[must_use]
    pub fn path(&self, path: &str) -> Vec<u8> {
        path.replace(DIR, self.dir.to_str().unwrap()).into_bytes()
    }

    /// The text with [`DIR`] in place of the folder.
    ///
    /// # Panics
    ///
    /// As [`Side::path`].
    #[must_use]
    pub fn hide(&self, text: &str) -> String {
        text.replace(self.dir.to_str().unwrap(), DIR)
    }

    /// The files in the folder, which are removed.
    ///
    /// # Panics
    ///
    /// If a file cannot be read.
    #[must_use]
    pub fn take_files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fs::read_dir(&self.dir)
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                let bytes = fs::read(&path).unwrap();
                fs::remove_file(&path).unwrap();
                (path.strip_prefix(&self.dir).unwrap().to_owned(), bytes)
            })
            .collect()
    }

    /// The folder.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Default for Side {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Side {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// The options as the C has them.
#[derive(Debug)]
pub struct COpts {
    /// The struct.
    pub opts: ffi::EncodeOpts,
    _strings: Vec<Vec<u8>>,
    _lists: Vec<Vec<*const c_char>>,
}

impl COpts {
    /// The options of the port. An empty list is NULL.
    #[must_use]
    pub fn new(o: &EncodeOpts) -> Self {
        let mut strings: Vec<Vec<u8>> = Vec::new();
        let mut lists = Vec::new();
        let mut string = |s: Option<&Vec<u8>>| {
            s.map_or(null(), |s| {
                let s = cstring(s);
                let ptr = s.as_ptr().cast::<c_char>();
                strings.push(s);
                ptr
            })
        };
        let mut list = |l: &[Vec<u8>]| {
            if l.is_empty() {
                return null();
            }
            let mut list: Vec<_> = l.iter().map(|s| string(Some(s))).collect();
            list.push(null());
            let ptr = list.as_ptr();
            lists.push(list);
            ptr
        };
        let (fopts, vopts, aopts) = (list(&o.fopts), list(&o.vopts), list(&o.aopts));
        let set_metadata = list(&o.set_metadata);
        let remove_metadata = list(&o.remove_metadata);
        Self {
            opts: ffi::EncodeOpts {
                file: string(o.file.as_ref()),
                format: string(o.format.as_ref()),
                fopts,
                vcodec: string(o.vcodec.as_ref()),
                vopts,
                acodec: string(o.acodec.as_ref()),
                aopts,
                rawts: o.rawts,
                copy_metadata: o.copy_metadata,
                set_metadata,
                remove_metadata,
            },
            _strings: strings,
            _lists: lists,
        }
    }
}

/// What the calls outside `common/` answer.
#[derive(Debug, Clone, Copy)]
pub struct Setup<'a> {
    /// As in [`av::Script`].
    pub fail: u64,
    /// Whether the calls that fail only without memory may fail too.
    pub no_memory: bool,
    /// The `struct mpv_global *`, from [`new_global`].
    pub global: *mut c_void,
    /// The options that the program was started with.
    pub opts: &'a COpts,
    /// The time.
    pub now: f64,
}

/// A `struct mpv_global *` with a log and a pool of packets.
#[must_use]
pub fn new_global() -> *mut c_void {
    c!(dt_mux_global_new(c"global".as_ptr()))
}

impl Setup<'_> {
    /// Runs `f` for `side` and returns its result with the record.
    pub fn recorded<T>(&self, side: &Side, f: impl FnOnce() -> T) -> (T, String) {
        av::install();
        let home = cstring(side.dir.as_os_str().as_encoded_bytes());
        c!(dt_mux_start(
            self.fail,
            self.no_memory,
            self.global,
            &raw const self.opts.opts,
            self.now,
            home.as_ptr().cast()
        ));
        let result = f();
        c!(dt_mux_stop());
        let text = take_text(c!(dt_av_recorded()));
        (result, side.hide(&String::from_utf8_lossy(&text)))
    }
}

/// The port's host.
#[derive(Debug, Default)]
pub struct MuxHost {
    /// The packets of `demux_copy_packet`: the number of their buffer, which
    /// no other packet has, and the `struct demux_packet *`.
    packets: Vec<(u64, *mut c_void)>,
}

const fn pointer(id: u64) -> *mut c_void {
    with_exposed_provenance_mut(id as usize)
}

fn number(ptr: *mut c_void) -> u64 {
    ptr.expose_provenance() as u64
}

fn note(text: &str) {
    c!(dt_mux_note(cstring(text.as_bytes()).as_ptr().cast()));
}

/// The packet of the C as the port has it.
#[expect(clippy::not_unsafe_ptr_arg_deref, reason = "the tests pass packets")]
#[must_use]
pub fn from_c_demux_packet(dp: *const c_void) -> DemuxPacket {
    let p = ffi::filled(|p| c!(dt_demux_packet_get(dp, p)));
    DemuxPacket {
        pts: p.pts.to_bits(),
        dts: p.dts.to_bits(),
        duration: p.duration.to_bits(),
        buffer: p.buffer,
        len: p.len,
        keyframe: p.keyframe,
        avpacket: (!p.avpacket.is_null())
            .then(|| from_c_packet(borrow::<ffi::AvPacket>(p.avpacket.cast()))),
    }
}

/// The number of a packet's buffer.
const fn buffer_of(dp: &DemuxPacket) -> u64 {
    match &dp.avpacket {
        Some(pkt) => pkt.buf,
        None => 0,
    }
}

impl Host for MuxHost {
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        let text = cstring(&vsnprintf(format, args).unwrap());
        c!(dt_mux_msg(
            pointer(log.id).cast(),
            lev,
            text.as_ptr().cast()
        ));
    }

    fn global_log(&mut self, global: MpvGlobal) -> MpLog {
        MpLog {
            id: number(c!(dt_global_log(pointer(global.id)))),
        }
    }

    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog {
        let name = cstring(name);
        MpLog {
            id: number(c!(dt_mux_port_log(
                pointer(parent.id).cast(),
                name.as_ptr().cast()
            ))),
        }
    }

    fn talloc_free_log(&mut self, log: MpLog) {
        c!(ta_free(pointer(log.id)));
    }

    fn encode_lock_init(&mut self, state: EncodePriv) -> EncodeLock {
        note("mp_mutex_init");
        RealHost.encode_lock_init(state)
    }

    fn encode_lock(&mut self, lock: EncodeLock) -> EncodePriv {
        note("mp_mutex_lock");
        RealHost.encode_lock(lock)
    }

    fn encode_unlock(&mut self, lock: EncodeLock, state: EncodePriv) {
        note("mp_mutex_unlock");
        RealHost.encode_unlock(lock, state);
    }

    fn encode_take(&mut self, lock: EncodeLock) -> EncodePriv {
        RealHost.encode_take(lock)
    }

    fn encode_put(&mut self, lock: EncodeLock, state: EncodePriv) {
        RealHost.encode_put(lock, state);
    }

    fn encode_lock_destroy(&mut self, lock: EncodeLock, state: EncodePriv) {
        note("mp_mutex_destroy");
        RealHost.encode_lock_destroy(lock, state);
    }

    fn mp_get_encode_opts(&mut self, global: MpvGlobal) -> EncodeOpts {
        let opts = c!(dt_mux_get_opts(pointer(global.id)));
        let copy = from_c_opts(borrow::<ffi::EncodeOpts>(opts.cast()));
        c!(ta_free(opts.cast()));
        copy
    }

    fn mp_msg_force_stderr(&mut self, global: MpvGlobal, force_stderr: bool) {
        c!(mp_msg_force_stderr(pointer(global.id), force_stderr));
    }

    fn mp_time_sec(&mut self) -> u64 {
        c!(mp_time_sec()).to_bits()
    }

    fn mp_get_user_path(&mut self, global: MpvGlobal, path: &[u8]) -> Vec<u8> {
        let path = cstring(path);
        let global = pointer(global.id);
        let user_path = c!(mp_get_user_path(null_mut(), global, path.as_ptr().cast()));
        let copy = copy_cstr(user_path);
        c!(ta_free(user_path.cast()));
        copy
    }

    fn stream_create(&mut self, url: &[u8], flags: i32, global: MpvGlobal) -> Stream {
        let url = cstring(url);
        let global = pointer(global.id);
        Stream {
            id: number(c!(stream_create(
                url.as_ptr().cast(),
                flags,
                null_mut(),
                global
            ))),
        }
    }

    fn stream_read_complete(&mut self, s: Stream, max_size: i32) -> Option<Vec<u8>> {
        let text = c!(stream_read_complete(pointer(s.id), null_mut(), max_size));
        if text.start.is_null() {
            return None;
        }
        let copy = copy_out(text.start, text.len);
        c!(ta_free(text.start.cast()));
        Some(copy)
    }

    fn free_stream(&mut self, s: Stream) {
        c!(free_stream(pointer(s.id)));
    }

    fn open_output_stream(&mut self, filename: &[u8], global: MpvGlobal) -> Stream {
        let filename = cstring(filename);
        let global = pointer(global.id);
        Stream {
            id: number(c!(open_output_stream(filename.as_ptr().cast(), global))),
        }
    }

    fn stream_write_buffer(&mut self, s: Stream, buf: &[u8]) -> i32 {
        let data = buf.as_ptr().cast_mut().cast();
        c!(stream_write_buffer(pointer(s.id), data, buf.len() as i32))
    }

    fn demux_packet_pool_get(&mut self, global: MpvGlobal) -> DemuxPacketPool {
        DemuxPacketPool {
            id: number(c!(demux_packet_pool_get(pointer(global.id)))),
        }
    }

    fn demux_copy_packet(
        &mut self,
        pool: DemuxPacketPool,
        dp: &DemuxPacket,
    ) -> Option<DemuxPacket> {
        let avpacket = dp.avpacket.as_ref().map(to_c_packet);
        let flat = ffi::DtDemuxPacket {
            pts: f64::from_bits(dp.pts),
            dts: f64::from_bits(dp.dts),
            duration: f64::from_bits(dp.duration),
            buffer: dp.buffer,
            len: dp.len,
            avpacket: avpacket.as_ref().map_or(null(), std::ptr::from_ref),
            keyframe: dp.keyframe,
        };
        let copy = c!(dt_demux_copy_packet(pointer(pool.id), &raw const flat));
        if copy.is_null() {
            return None;
        }
        let dp = from_c_demux_packet(copy);
        self.packets.push((buffer_of(&dp), copy));
        Some(dp)
    }

    fn talloc_free_packet(&mut self, dp: &DemuxPacket) {
        let buffer = buffer_of(dp);
        let n = self.packets.iter().position(|p| p.0 == buffer).unwrap();
        c!(ta_free(self.packets.swap_remove(n).1));
    }

    real_av_common!();
    real_av_log!();
    real_muxer!();
    real_demuxer!();
    real_stats!();
}

/// The options of the C as the port has them.
#[must_use]
pub fn from_c_opts(o: &ffi::EncodeOpts) -> EncodeOpts {
    let string = |s: *const c_char| (!s.is_null()).then(|| copy_cstr(s));
    let list = |l: *const *const c_char| {
        let mut strings = Vec::new();
        while !l.is_null() {
            let s = *borrow::<*const c_char>(l.wrapping_add(strings.len()).cast());
            if s.is_null() {
                break;
            }
            strings.push(copy_cstr(s));
        }
        strings
    };
    EncodeOpts {
        file: string(o.file),
        format: string(o.format),
        fopts: list(o.fopts),
        vcodec: string(o.vcodec),
        vopts: list(o.vopts),
        acodec: string(o.acodec),
        aopts: list(o.aopts),
        rawts: o.rawts,
        copy_metadata: o.copy_metadata,
        set_metadata: list(o.set_metadata),
        remove_metadata: list(o.remove_metadata),
    }
}

/// What `dt_rec_show` writes for the C.
///
/// # Panics
///
/// If a stream has no packet.
#[must_use]
pub fn show_recorder(r: &MpRecorder) -> String {
    let mut text = format!(
        "opened {} muxing {} from_start {} dts_warning {} base_ts {:x} rebase_ts {:x}\n",
        i32::from(r.opened),
        i32::from(r.muxing),
        i32::from(r.muxing_from_start),
        i32::from(r.dts_warning),
        r.base_ts,
        r.rebase_ts
    );
    for s in &r.streams {
        let p = s.avpkt.as_ref().unwrap();
        writeln!(
            text,
            "sink type {} index {} discont {} proper_eof {} max_out_pts {:x} \
             avpkt {} {} {} {} {:x} {}",
            s.sh_type,
            RealHost.av_stream_index(s.av_stream),
            i32::from(s.discont),
            i32::from(s.proper_eof),
            s.max_out_pts,
            p.pts,
            p.dts,
            p.duration,
            p.size,
            p.flags,
            p.stream_index
        )
        .unwrap();
        for dp in &s.packets {
            writeln!(
                text,
                "  packet len {} keyframe {} pts {:x} dts {:x} duration {:x}",
                dp.len,
                i32::from(dp.keyframe),
                dp.pts,
                dp.dts,
                dp.duration
            )
            .unwrap();
        }
    }
    text
}

/// What `dt_enc_show` writes for the C.
///
/// # Panics
///
/// If the context has no format.
#[must_use]
pub fn show_encode(ctx: &EncodeLavcContext) -> String {
    let p = RealHost.encode_take(ctx.lock);
    let url = RealHost.avformat_url(p.muxer);
    let mut text = format!(
        "oformat {} url {} pb {} failed {} header_written {} t0 {:x} abytes {} vbytes {} \
         frames {} audioseconds {:x} next_in_pts {:x} offset {:x}\n",
        String::from_utf8_lossy(&ctx.oformat.as_ref().unwrap().name),
        String::from_utf8_lossy(&url),
        i32::from(RealHost.avformat_pb(p.muxer).id != 0),
        i32::from(p.failed),
        i32::from(p.header_written),
        p.t0,
        p.abytes,
        p.vbytes,
        p.frames,
        p.audioseconds,
        p.next_in_pts,
        p.discontinuity_pts_offset
    );
    for s in &p.streams {
        let st = if s.st.id == 0 {
            -1
        } else {
            RealHost.av_stream_index(s.st)
        };
        writeln!(
            text,
            "stream {} {} type {} timebase {}/{} st {st}",
            s.index,
            String::from_utf8_lossy(&s.name),
            s.codec_type,
            s.encoder_timebase.num,
            s.encoder_timebase.den
        )
        .unwrap();
    }
    if let Some(tags) = &p.metadata {
        text.push_str("metadata");
        for (key, value) in tags.keys.iter().zip(&tags.values) {
            let (key, value) = (String::from_utf8_lossy(key), String::from_utf8_lossy(value));
            write!(text, " {key}={value}").unwrap();
        }
        text.push('\n');
    }
    RealHost.encode_put(ctx.lock, p);
    text
}

/// What `dt_enc_show_encoder` writes for the C.
#[must_use]
pub fn show_encoder(p: &EncoderContext) -> String {
    let par = &p.info.codecpar;
    let mut text = format!(
        "type {} timebase {}/{} codecpar {} {} {} {}x{} {} encoder {} mux_stream {} twopass {}",
        p.r#type,
        p.info.timebase.num,
        p.info.timebase.den,
        par.codec_type,
        par.codec_id,
        // NULL has no field.
        if par.codec_type == -1 { 0 } else { par.format },
        par.width,
        par.height,
        par.sample_rate,
        i32::from(p.encoder.id != 0),
        p.mux_stream.as_ref().map_or(-1, |s| s.index),
        i32::from(p.twopass_bytebuffer.id != 0)
    );
    if let Some(pkt) = &p.pkt {
        write!(
            text,
            " pkt {} {} {} {} {:x} {}",
            pkt.pts, pkt.dts, pkt.duration, pkt.size, pkt.flags, pkt.stream_index
        )
        .unwrap();
    }
    text.push('\n');
    text
}
