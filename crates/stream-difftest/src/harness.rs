//! Both sides of a test at once: an mpv core and the port's `MpvGlobal`, a
//! scripted `stream_cb` client, and a C stream paired with a ported one.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};

use rmpv_misc::thread_tools::{self, MpCancel};
use rmpv_misc_difftest::input::cstring;
use rmpv_misc_difftest::{copy_cstr, copy_out};
use rmpv_stream::backend::{self, SpecialArg, StreamInfoRef};
use rmpv_stream::cancel::{Cancel, cancel_is_null, cancel_null, cancel_share};
use rmpv_stream::global::{MpvGlobal, global_share};
use rmpv_stream::real::RealHost;
use rmpv_stream::real::cancel::{cancel_free, cancel_from};
use rmpv_stream::real::client::{Callbacks, OpenRoFn, info_zero};
use rmpv_stream::real::global::{
    Options, mpv_global_free, mpv_global_with, options_default, streamcb_register,
};
use rmpv_stream::real::msg;
use rmpv_stream::stream::{Stream, StreamOpenArgs, StreamOpts, stream_create_with_args};

use crate::c;
use crate::ffi::StreamState;

/// What the callbacks of one scripted `stream_cb` stream do. The C side is
/// `struct dt_cb` of `shim/stream_shim.c`, which documents the fields.
#[derive(Debug, Clone)]
pub struct CbScript {
    /// The bytes of the stream.
    pub data: Vec<u8>,
    /// What each call of `read_fn` does, in turn.
    pub reads: Vec<i64>,
    /// What each call of `seek_fn` does, in turn.
    pub seeks: Vec<i64>,
    /// The result of the open function.
    pub open_ret: i32,
    /// Which callbacks are set: `read_fn`, `close_fn`, `seek_fn`, `size_fn`,
    /// `cancel_fn` from bit 0.
    pub fns: i32,
    /// The result of `size_fn`.
    pub size_ret: i64,
}

/// The port's side of a scripted stream: the script, the offset and the
/// call counters, in the order of `dt_cb_counters`.
#[derive(Debug)]
struct CbState {
    script: CbScript,
    counters: [i64; 7],
}

impl CbState {
    /// `cb_read` of the shim.
    fn read(&mut self, buf: &mut [u8]) -> i64 {
        let k = self.counters[1];
        self.counters[1] += 1;
        let d = if self.script.reads.is_empty() {
            i64::MAX
        } else {
            self.script.reads[(k % self.script.reads.len() as i64) as usize]
        };
        if d <= 0 {
            return d;
        }
        let off = self.counters[0];
        let left = (self.script.data.len() as i64 - off).max(0);
        let n = (buf.len() as i64).min(d).min(left) as usize;
        if n == 0 {
            return 0;
        }
        buf[..n].copy_from_slice(&self.script.data[off as usize..off as usize + n]);
        self.counters[0] += n as i64;
        n as i64
    }

    /// `cb_seek` of the shim.
    fn seek(&mut self, offset: i64) -> i64 {
        let k = self.counters[2];
        self.counters[2] += 1;
        let d = if self.script.seeks.is_empty() {
            0
        } else {
            self.script.seeks[(k % self.script.seeks.len() as i64) as usize]
        };
        if d < 0 {
            return d;
        }
        if offset < 0 {
            return -1;
        }
        self.counters[0] = offset;
        d
    }
}

fn cb_info(state: &Arc<Mutex<CbState>>) -> (i32, Callbacks) {
    let (fns, open_ret) = {
        let mut st = state.lock().unwrap();
        st.counters[6] += 1;
        (st.script.fns, st.script.open_ret)
    };
    let mut info = info_zero();
    if fns & 1 != 0 {
        let s = Arc::clone(state);
        info.read_fn = Some(Box::new(move |buf| s.lock().unwrap().read(buf)));
    }
    if fns & 2 != 0 {
        let s = Arc::clone(state);
        info.close_fn = Some(Box::new(move || s.lock().unwrap().counters[4] += 1));
    }
    if fns & 4 != 0 {
        let s = Arc::clone(state);
        info.seek_fn = Some(Box::new(move |offset| s.lock().unwrap().seek(offset)));
    }
    if fns & 8 != 0 {
        let s = Arc::clone(state);
        info.size_fn = Some(Box::new(move || {
            let mut st = s.lock().unwrap();
            st.counters[3] += 1;
            st.script.size_ret
        }));
    }
    if fns & 16 != 0 {
        let s = Arc::clone(state);
        info.cancel_fn = Some(Arc::new(move || s.lock().unwrap().counters[5] += 1));
    }
    (open_ret, info)
}

/// One scripted stream on both sides.
#[derive(Debug)]
pub struct Cb {
    c: *mut c_void,
    r: Arc<Mutex<CbState>>,
}

impl Cb {
    /// A scripted stream that follows `script`.
    #[must_use]
    pub fn new(script: &CbScript) -> Self {
        let c = c!(dt_cb_new(
            script.data.as_ptr(),
            script.data.len() as i64,
            script.reads.as_ptr(),
            script.reads.len() as c_int,
            script.seeks.as_ptr(),
            script.seeks.len() as c_int,
            script.open_ret,
            script.fns,
            script.size_ret
        ));
        Self {
            c,
            r: Arc::new(Mutex::new(CbState {
                script: script.clone(),
                counters: [0; 7],
            })),
        }
    }

    /// Fails unless the callbacks were called the same number of times and
    /// left the same offset on both sides.
    ///
    /// # Panics
    ///
    /// If the two sides differ.
    pub fn assert_same(&self, what: &str) {
        let mut c_counters = [0_i64; 7];
        c!(dt_cb_counters(self.c, c_counters.as_mut_ptr()));
        let r_counters = self.r.lock().unwrap().counters;
        assert_eq!(
            c_counters, r_counters,
            "{what}: offset, read, seek, size, close, cancel and open calls"
        );
    }
}

impl Drop for Cb {
    fn drop(&mut self) {
        c!(dt_cb_free(self.c));
    }
}

/// An `mp_cancel` on both sides.
#[derive(Debug)]
pub struct CancelPair {
    /// The C object.
    pub c: *mut c_void,
    /// The port's object.
    pub r: Arc<MpCancel>,
    /// The port's pointer to it.
    ptr: Cancel,
}

impl CancelPair {
    /// A new pair, not triggered.
    #[must_use]
    pub fn new() -> Self {
        let r = thread_tools::mp_cancel_new();
        Self {
            c: c!(mp_cancel_new(null_mut())),
            ptr: cancel_from(&r),
            r,
        }
    }

    /// `mp_cancel_trigger` on both.
    pub fn trigger(&self) {
        c!(mp_cancel_trigger(self.c));
        thread_tools::mp_cancel_trigger(&self.r);
    }

    /// `mp_cancel_reset` on both.
    pub fn reset(&self) {
        c!(mp_cancel_reset(self.c));
        thread_tools::mp_cancel_reset(&self.r);
    }
}

impl Default for CancelPair {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for CancelPair {
    fn drop(&mut self) {
        cancel_free(cancel_share(&self.ptr));
        c!(ta_free(self.c));
    }
}

/// One log line: its level, the name of its log and its text.
pub type LogLine = (i32, Vec<u8>, Vec<u8>);

/// An mpv core and the port's global with the same options. The protocol
/// `dtcb://` is a `stream_cb` protocol on both if asked for.
pub struct Env {
    /// `struct dt_env *`.
    pub c: *mut c_void,
    /// The port's global.
    pub r: MpvGlobal,
    /// Whether `dtcb://` is a protocol here.
    pub dtcb: bool,
    next: Arc<Mutex<Option<Arc<Mutex<CbState>>>>>,
}

impl std::fmt::Debug for Env {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Env")
            .field("r", &self.r)
            .finish_non_exhaustive()
    }
}

impl Env {
    /// A core and a global with these options. Turns on the capture of the
    /// port's log messages on the calling thread.
    ///
    /// # Panics
    ///
    /// If the protocol cannot be registered; and the open function it
    /// registers panics if no script was given with [`Env::next_cb`].
    #[must_use]
    pub fn new(
        buffer_size: i64,
        load_unsafe_playlists: bool,
        access_references: bool,
        register_cb: bool,
    ) -> Self {
        Self::with(
            buffer_size,
            load_unsafe_playlists,
            access_references,
            register_cb,
            &[],
        )
    }

    /// As [`Env::new`], with more options set: each is the name of an mpv
    /// option that [`set_option`] knows and its value, which mpv must
    /// accept.
    ///
    /// # Panics
    ///
    /// As [`Env::new`], and if mpv refuses an option.
    #[must_use]
    pub fn with(
        buffer_size: i64,
        load_unsafe_playlists: bool,
        access_references: bool,
        register_cb: bool,
        more: &[(&str, Vec<u8>)],
    ) -> Self {
        let c = c!(dt_env_new(
            buffer_size,
            c_int::from(load_unsafe_playlists),
            c_int::from(access_references),
            c_int::from(register_cb)
        ));
        let mut options = options_default();
        options.stream_opts = StreamOpts {
            buffer_size,
            load_unsafe_playlists,
        };
        options.access_references = access_references;
        for (name, value) in more {
            set_option(&mut options, name, value);
            let ret = c_set_option(c, &options, name, value);
            assert!(ret >= 0, "mpv refuses --{name}: {ret}");
        }
        let r = mpv_global_with(options, false);
        let next: Arc<Mutex<Option<Arc<Mutex<CbState>>>>> = Arc::new(Mutex::new(None));
        if register_cb {
            let slot = Arc::clone(&next);
            let open_fn: OpenRoFn = Arc::new(move |_uri| {
                let state = slot.lock().unwrap().clone().expect("a script for dtcb://");
                cb_info(&state)
            });
            assert!(streamcb_register(&r, b"dtcb", open_fn));
        }
        crate::lavf::install();
        msg::capture(true);
        let env = Self {
            c,
            r,
            dtcb: register_cb,
            next,
        };
        env.drain_logs();
        env
    }

    /// The core's `struct mpv_global *`.
    #[must_use]
    pub fn global(&self) -> *mut c_void {
        c!(dt_env_global(self.c))
    }

    /// Makes `cb` the script the next open of a `dtcb://` URL takes.
    ///
    /// # Panics
    ///
    /// If a callback panicked before.
    pub fn next_cb(&self, cb: &Cb) {
        c!(dt_env_next_cb(self.c, cb.c));
        *self.next.lock().unwrap() = Some(Arc::clone(&cb.r));
    }

    /// The lines the C logged since the last call.
    #[must_use]
    pub fn c_logs(&self) -> Vec<LogLine> {
        let mut out = Vec::new();
        loop {
            let mut level: c_int = 0;
            let mut prefix: *mut c_char = null_mut();
            let mut text: *mut c_char = null_mut();
            if !c!(dt_env_log(
                self.c,
                &raw mut level,
                &raw mut prefix,
                &raw mut text
            )) {
                return out;
            }
            out.push((level, copy_cstr(prefix), copy_cstr(text)));
            c!(free(prefix.cast()));
            c!(free(text.cast()));
        }
    }

    /// The lines the port logged on this thread since the last call. mpv
    /// hands a message to its log buffers line by line, so each message is
    /// cut after every newline.
    #[must_use]
    pub fn r_logs() -> Vec<LogLine> {
        let mut out = Vec::new();
        for m in msg::take_captured() {
            for line in m.text.split_inclusive(|&b| b == b'\n') {
                out.push((m.level, m.prefix.clone(), line.to_vec()));
            }
        }
        out
    }

    /// Forgets what both sides logged so far.
    pub fn drain_logs(&self) {
        let _ = self.c_logs();
        let _ = Self::r_logs();
    }

    /// Fails unless both sides logged the same lines since the last call.
    ///
    /// # Panics
    ///
    /// If the two sides differ.
    pub fn assert_same_logs(&self, what: &str) {
        let c_logs = self.c_logs();
        let r_logs = Self::r_logs();
        assert_eq!(show_logs(&c_logs), show_logs(&r_logs), "{what}: log lines");
    }
}

fn show_logs(lines: &[LogLine]) -> Vec<(i32, String, String)> {
    lines
        .iter()
        .map(|(level, prefix, text)| {
            (
                *level,
                String::from_utf8_lossy(prefix).into_owned(),
                String::from_utf8_lossy(text).into_owned(),
            )
        })
        .collect()
}

impl Drop for Env {
    fn drop(&mut self) {
        // The capture of the port's messages stays on: another `Env` of
        // this thread may still use it.
        mpv_global_free(global_share(&self.r));
        c!(dt_env_free(self.c));
    }
}

/// A string option set to `value`. mpv leaves the option as it is when the
/// two are equal as strings, and NULL equals the empty string there.
fn set_text(option: &mut Option<Vec<u8>>, value: &[u8]) {
    if option.as_deref().unwrap_or_default() != value {
        *option = Some(value.to_vec());
    }
}

/// Sets in the port's options what `--name=value` sets in mpv's.
///
/// It knows the options the tests set. A list option takes `name-append`, which adds
/// `value` as it is. For `stream-lavf-o-append` the value is split at its
/// first `=`, and the pair replaces one with the same key.
///
/// # Panics
///
/// If the name is not one of them, or the value is not what the option
/// takes.
pub fn set_option(o: &mut Options, name: &str, value: &[u8]) {
    let flag = || match value {
        b"yes" => true,
        b"no" => false,
        _ => panic!("--{name} takes yes or no"),
    };
    let n = &mut o.network_opts;
    match name {
        "metadata-codepage" => o.meta_cp = value.to_vec(),
        "cookies" => n.cookies_enabled = flag(),
        "cookies-file" => set_text(&mut n.cookies_file, value),
        "user-agent" => set_text(&mut n.useragent, value),
        "referrer" => set_text(&mut n.referrer, value),
        "http-header-fields-append" => n.http_header_fields.push(value.to_vec()),
        "tls-verify" => n.tls_verify = flag(),
        "tls-ca-file" => set_text(&mut n.tls_ca_file, value),
        "tls-cert-file" => set_text(&mut n.tls_cert_file, value),
        "tls-key-file" => set_text(&mut n.tls_key_file, value),
        "network-timeout" => {
            let seconds: f64 = std::str::from_utf8(value).unwrap().parse().unwrap();
            n.timeout = seconds.to_bits();
        }
        "http-proxy" => set_text(&mut n.http_proxy, value),
        "stream-lavf-o-append" => {
            let at = value.iter().position(|&b| b == b'=').expect("key=value");
            let list = &mut o.stream_lavf_avopts;
            if let Some(i) = list.chunks(2).position(|kv| kv[0] == value[..at]) {
                list.drain(2 * i..2 * i + 2);
            }
            list.push(value[..at].to_vec());
            list.push(value[at + 1..].to_vec());
        }
        _ => panic!("set_option does not know --{name}"),
    }
}

/// Sets `--name=value` in the C core whose port's options are `o`, after
/// [`set_option`]. The client API takes no `name-append` before the core
/// runs, so a list is set whole, to what the port's options hold.
fn c_set_option(c: *mut c_void, o: &Options, name: &str, value: &[u8]) -> c_int {
    let list = match name {
        "http-header-fields-append" => {
            Some(("http-header-fields", 0, &o.network_opts.http_header_fields))
        }
        "stream-lavf-o-append" => Some(("stream-lavf-o", 1, &o.stream_lavf_avopts)),
        _ => None,
    };
    let Some((list_name, map, items)) = list else {
        let (c_name, c_value) = (cstring(name.as_bytes()), cstring(value));
        return c!(dt_env_set(
            c,
            c_name.as_ptr().cast(),
            c_value.as_ptr().cast()
        ));
    };
    let c_items: Vec<_> = items.iter().map(|item| cstring(item)).collect();
    let mut ptrs: Vec<*mut c_char> = c_items
        .iter()
        .map(|item| item.as_ptr().cast_mut().cast())
        .collect();
    let c_name = cstring(list_name.as_bytes());
    c!(dt_env_set_list(
        c,
        c_name.as_ptr().cast(),
        map,
        ptrs.as_mut_ptr(),
        ptrs.len() as c_int
    ))
}

/// A C stream and the ported stream opened the same way.
#[derive(Debug)]
pub struct Pair {
    /// `struct stream *`.
    pub c: *mut c_void,
    /// The port's stream.
    pub r: Stream,
}

/// `special_arg` for [`open`].
#[derive(Debug)]
pub enum Special {
    /// NULL.
    None,
    /// The data of a memory stream.
    Bstr(Vec<u8>),
    /// The sub-streams of a concatenation.
    Concat(Vec<Pair>),
}

/// The port's `StreamInfoRef` for a shim `sinfo` number.
#[must_use]
pub const fn sinfo_ref(sinfo: i32) -> Option<StreamInfoRef> {
    match sinfo {
        0 => Some(StreamInfoRef::Memory),
        1 => Some(StreamInfoRef::Null),
        2 => Some(StreamInfoRef::Slicing),
        3 => Some(StreamInfoRef::Cb),
        4 => Some(StreamInfoRef::Concat),
        5 => Some(StreamInfoRef::Mpv),
        6 => Some(StreamInfoRef::Avdevice),
        7 => Some(StreamInfoRef::Mf),
        8 => Some(StreamInfoRef::Edl),
        9 => Some(StreamInfoRef::File),
        10 => Some(StreamInfoRef::AesCtr),
        11 => Some(StreamInfoRef::Fd),
        12 => Some(StreamInfoRef::Ffmpeg),
        13 => Some(StreamInfoRef::FfmpegUnsafe),
        14 => Some(StreamInfoRef::Env),
        _ => None,
    }
}

/// The port's pointer for an optional cancel pair.
#[must_use]
pub fn r_cancel(cancel: Option<&CancelPair>) -> Cancel {
    cancel.map_or_else(cancel_null, |c| cancel_share(&c.ptr))
}

/// `stream_create_with_args` on both sides.
///
/// `sinfo` is the shim's number, -1 for NULL. Returns the result both agree on, the streams if both made
/// one, and the sub-streams of a concatenation that was not created.
///
/// # Panics
///
/// If the two sides return different results.
#[must_use]
pub fn open(
    env: &Env,
    cancel: Option<&CancelPair>,
    url: &[u8],
    flags: i32,
    sinfo: i32,
    special: Special,
) -> (i32, Option<Pair>, Vec<Pair>) {
    let c_url = cstring(url);
    let mut c_stream: *mut c_void = null_mut();
    let c_cancel = cancel.map_or(null_mut(), |c| c.c);
    let mut args = StreamOpenArgs {
        global: global_share(&env.r),
        cancel: r_cancel(cancel),
        url: url.to_vec(),
        flags,
        sinfo: sinfo_ref(sinfo),
        special_arg: SpecialArg::Null,
    };
    let mut c_subs: Vec<*mut c_void> = Vec::new();
    let c_ret = match special {
        Special::None => c!(dt_stream_create_with_args(
            env.global(),
            c_cancel,
            c_url.as_ptr().cast(),
            flags,
            sinfo,
            0,
            null_mut(),
            0,
            &raw mut c_stream
        )),
        Special::Bstr(data) => {
            let r = c!(dt_stream_create_with_args(
                env.global(),
                c_cancel,
                c_url.as_ptr().cast(),
                flags,
                sinfo,
                1,
                data.as_ptr().cast_mut().cast(),
                data.len() as i64,
                &raw mut c_stream
            ));
            args.special_arg = SpecialArg::Bstr(data);
            r
        }
        Special::Concat(pairs) => {
            let mut r_subs = Vec::new();
            for p in pairs {
                c_subs.push(p.c);
                r_subs.push(p.r);
            }
            args.special_arg = SpecialArg::Concat(r_subs);
            c!(dt_stream_create_with_args(
                env.global(),
                c_cancel,
                c_url.as_ptr().cast(),
                flags,
                sinfo,
                2,
                c_subs.as_mut_ptr().cast(),
                c_subs.len() as i64,
                &raw mut c_stream
            ))
        }
    };
    let (r_ret, r_stream) = stream_create_with_args(&mut RealHost, &mut args);
    let what = String::from_utf8_lossy(url).into_owned();
    assert_eq!(
        c_ret, r_ret,
        "stream_create_with_args(&mut RealHost, {what:?}, {flags:#x}, {sinfo})"
    );
    assert_eq!(c_stream.is_null(), r_stream.is_none(), "{what:?}: *ret");
    let mut rest = Vec::new();
    if let SpecialArg::Concat(r_subs) = args.special_arg {
        assert_eq!(r_subs.is_empty(), r_stream.is_some() || c_subs.is_empty());
        for (c, r) in c_subs.into_iter().zip(r_subs) {
            rest.push(Pair { c, r });
        }
    }
    let pair = r_stream.map(|r| Pair { c: c_stream, r });
    (c_ret, pair, rest)
}

/// `free_stream` on both sides.
pub fn close(pair: Pair) {
    c!(free_stream(pair.c));
    rmpv_stream::stream::free_stream(&mut RealHost, Some(pair.r));
}

/// The scalar fields of the port's stream, as `dt_stream_get` reports the
/// C's.
#[must_use]
pub fn r_state(s: &Stream) -> StreamState {
    let flags = [
        s.streaming,
        s.seekable,
        s.fast_skip,
        s.is_network,
        s.is_local_fs,
        s.is_directory,
        s.is_regular,
        s.access_references,
        s.allow_partial_read,
        s.autoprobed,
    ];
    let has = [
        s.fill_buffer != backend::FillBufferFn::Null,
        s.write_buffer != backend::WriteBufferFn::Null,
        s.seek != backend::SeekFn::Null,
        s.get_size != backend::GetSizeFn::Null,
        s.control != backend::ControlFn::Null,
        s.close != backend::CloseFn::Null,
        !s.buffer.is_empty(),
        !cancel_is_null(&s.cancel),
    ];
    let bits = |b: &[bool]| {
        b.iter()
            .enumerate()
            .fold(0, |acc, (i, &on)| acc | (i32::from(on) << i))
    };
    StreamState {
        pos: s.pos,
        total_unbuffered_read_bytes: s.total_unbuffered_read_bytes,
        total_stream_seeks: s.total_stream_seeks,
        eof: s.eof,
        mode: s.mode,
        stream_origin: s.stream_origin,
        flags: bits(&flags),
        has: bits(&has),
        requested_buffer_size: s.requested_buffer_size,
        buf_start: s.buf_start,
        buf_cur: s.buf_cur,
        buf_end: s.buf_end,
        buffer_mask: s.buffer_mask,
    }
}

/// The scalar fields of a C stream.
#[must_use]
pub fn c_state(pair: &Pair) -> StreamState {
    c_fields(pair.c)
}

fn c_fields(s: *mut c_void) -> StreamState {
    let mut st = StreamState::default();
    c!(dt_stream_get(s, &raw mut st));
    st
}

/// A C stream as text, for a test that runs the two sides one after the
/// other: the fields, the buffered bytes and the strings that
/// [`assert_same`] compares.
#[must_use]
#[expect(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "test helper, always passed a pointer the C side of the test made"
)]
pub fn c_summary(c: *mut c_void) -> String {
    let strings: Vec<Option<Vec<u8>>> = (0..7)
        .map(|which| {
            let p = c!(dt_stream_str(c, which));
            (!p.is_null()).then(|| copy_cstr(p))
        })
        .collect();
    format!("{:?} {:?} {strings:?}", c_fields(c), c_ring(c))
}

/// The port's stream as [`c_summary`] writes the C's.
#[must_use]
pub fn r_summary(r: &Stream) -> String {
    let strings = vec![
        Some(r.url.clone()),
        Some(r.path.clone()),
        Some(backend::stream_info(&r.info).name),
        r.demuxer.clone(),
        r.lavf_type.clone(),
        r.mime_type.clone(),
        r.effective_url.clone(),
    ];
    format!("{:?} {:?} {strings:?}", r_state(r), r_ring(r))
}

/// Sets the fields `dt_stream_set` sets, on both sides.
pub fn set_state(pair: &mut Pair, st: &StreamState) {
    c!(dt_stream_set(pair.c, st));
    let s = &mut pair.r;
    s.pos = st.pos;
    s.total_unbuffered_read_bytes = st.total_unbuffered_read_bytes;
    s.total_stream_seeks = st.total_stream_seeks;
    s.eof = st.eof;
    s.mode = st.mode;
    s.stream_origin = st.stream_origin;
    let bit = |n: i32| st.flags >> n & 1 != 0;
    s.streaming = bit(0);
    s.seekable = bit(1);
    s.fast_skip = bit(2);
    s.is_network = bit(3);
    s.is_local_fs = bit(4);
    s.is_directory = bit(5);
    s.is_regular = bit(6);
    s.access_references = bit(7);
    s.allow_partial_read = bit(8);
    s.autoprobed = bit(9);
    s.requested_buffer_size = st.requested_buffer_size;
}

fn r_ring(s: &Stream) -> Vec<u8> {
    let n = s.buf_end.wrapping_sub(s.buf_start);
    (0..n)
        .map(|i| s.buffer[(s.buf_start.wrapping_add(i) & s.buffer_mask) as usize])
        .collect()
}

fn c_ring(s: *mut c_void) -> Vec<u8> {
    let mut len = 0_usize;
    let p = c!(dt_stream_ring(s, &raw mut len));
    let out = copy_out(p, len);
    c!(free(p.cast()));
    out
}

/// Fails unless the C stream and the ported one are in the same state.
///
/// That is: every scalar field, which pointers are set, the URL, the path,
/// the name of the backend, `demuxer`, `lavf_type`, `mime_type`,
/// `effective_url`, the
/// buffered bytes, the backend's private data, and the same of every stream
/// inside a concatenation, a slice or an `aes-ctr://` stream. Of a
/// `stream_lavf` stream the private data is libavformat's and is not
/// compared.
///
/// # Panics
///
/// If the two differ.
pub fn assert_same(pair: &Pair, what: &str) {
    same(pair.c, &pair.r, what);
}

fn same(c: *mut c_void, r: &Stream, what: &str) {
    assert_eq!(c_fields(c), r_state(r), "{what}: state");
    assert_eq!(c_ring(c), r_ring(r), "{what}: buffered bytes");
    assert_eq!(copy_cstr(c!(dt_stream_str(c, 0))), r.url, "{what}: url");
    assert_eq!(copy_cstr(c!(dt_stream_str(c, 1))), r.path, "{what}: path");
    assert_eq!(
        copy_cstr(c!(dt_stream_str(c, 2))),
        backend::stream_info(&r.info).name,
        "{what}: info->name"
    );
    for (which, field) in [
        (3, &r.demuxer),
        (4, &r.lavf_type),
        (5, &r.mime_type),
        (6, &r.effective_url),
    ] {
        let p = c!(dt_stream_str(c, which));
        let c_field = (!p.is_null()).then(|| copy_cstr(p));
        assert_eq!(&c_field, field, "{what}: string {which}");
    }
    match &r.priv_ {
        backend::Priv::File(p) => {
            let (mut fd, mut flags, mut orig_size) = (0, [0; 5], 0_i64);
            c!(dt_file_priv(
                c,
                &raw mut fd,
                flags.as_mut_ptr(),
                &raw mut orig_size
            ));
            let r_flags = [
                p.close,
                p.use_poll,
                p.regular_file,
                p.appending,
                !cancel_is_null(&p.cancel),
            ]
            .map(c_int::from);
            // The descriptors are two, so only whether each is one is the same.
            assert_eq!(
                (fd >= 0, flags, orig_size),
                (p.fd >= 0, r_flags, p.orig_size),
                "{what}: file priv"
            );
        }
        backend::Priv::AesCtr(p) => {
            let mut iv = [0_u8; 16];
            c!(dt_aes_priv(c, iv.as_mut_ptr()));
            assert_eq!(iv, p.iv, "{what}: aes-ctr priv");
            let c_inner = c!(dt_aes_inner(c));
            assert_eq!(c_inner.is_null(), p.inner.is_none(), "{what}: inner");
            if let Some(inner) = &p.inner {
                same(c_inner, inner, &format!("{what} inner"));
            }
        }
        backend::Priv::Concat(p) => {
            let (mut num, mut size, mut cur) = (0, 0_i64, 0);
            c!(dt_concat_priv(c, &raw mut num, &raw mut size, &raw mut cur));
            assert_eq!(
                (num, size, cur),
                (p.streams.len() as i32, p.size, p.cur),
                "{what}: concat priv"
            );
            for (n, sub) in p.streams.iter().enumerate() {
                same(
                    c!(dt_concat_sub(c, n as c_int)),
                    sub,
                    &format!("{what} sub {n}"),
                );
            }
        }
        backend::Priv::Slicing(p) => {
            let (mut start, mut max_end) = (0_i64, 0_i64);
            c!(dt_slice_priv(c, &raw mut start, &raw mut max_end));
            assert_eq!(
                (start, max_end),
                (p.slice_start, p.slice_max_end),
                "{what}: slice priv"
            );
            let inner = p.inner.as_ref().expect("an inner stream");
            same(c!(dt_slice_inner(c)), inner, &format!("{what} inner"));
        }
        _ => {}
    }
}
