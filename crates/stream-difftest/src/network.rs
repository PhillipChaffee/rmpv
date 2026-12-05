//! The C side of `stream/network.c`.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;

use rmpv_misc_difftest::ffi::{Bstr, ta_free};
use rmpv_misc_difftest::input::cstring;
use rmpv_misc_difftest::{copy_cstr, copy_out};
use rmpv_stream::backend::StreamInfoRef;
use rmpv_stream::cancel::cancel_null;
use rmpv_stream::global::global_share;
use rmpv_stream::real::global::{mpv_global_free, mpv_global_with, options_default};
use rmpv_stream::real::msg::mp_null_log;
use rmpv_stream::stream::{Stream, stream_zeroed};

/// `struct dt_network_opts` of `shim/network_shim.c`.
#[repr(C)]
struct DtNetworkOpts {
    cookies_enabled: c_int,
    cookies_file: *const c_char,
    useragent: *const c_char,
    referrer: *const c_char,
    http_header_fields: *const *const c_char,
    tls_verify: c_int,
    tls_ca_file: *const c_char,
    tls_cert_file: *const c_char,
    tls_key_file: *const c_char,
    timeout: f64,
    http_proxy: *const c_char,
}

/// `struct dt_icy` of `shim/static_network.c`.
#[repr(C)]
struct DtIcy {
    metaint: u64,
    data_read: u64,
    state: c_int,
    meta_pending: usize,
    meta_pos: usize,
    meta_buf: *const u8,
    meta_buf_size: usize,
    headers: Bstr,
    packet: Bstr,
    dirty: c_int,
}

type WriteFn = extern "C" fn(ctx: *mut c_void, data: *const c_char, len: usize);

unsafe extern "C" {
    // shim/network_shim.c
    fn dt_net_env_new(meta_cp: *const c_char) -> *mut c_void;
    fn dt_net_env_stream(env: *mut c_void) -> *mut c_void;
    fn dt_net_env_global(env: *mut c_void) -> *mut c_void;
    fn dt_net_env_log(env: *mut c_void) -> *mut c_void;
    fn dt_network_defaults(out: *mut DtNetworkOpts);
    fn dt_tags_num(tags: *const c_void) -> c_int;
    fn dt_tags_key(tags: *const c_void, n: c_int) -> *const c_char;
    fn dt_tags_value(tags: *const c_void, n: c_int) -> *const c_char;

    // shim/static_network.c
    fn dt_header_to_utf8(s: *mut c_void, text: Bstr, cp: *const c_char, same: *mut c_int) -> Bstr;
    fn dt_icy_dump(icy: *const c_void, out: *mut DtIcy);

    // stream/network.c
    fn mp_icy_new(ta_parent: *mut c_void) -> *mut c_void;
    fn mp_icy_reset(icy: *mut c_void);
    fn mp_icy_add_header(icy: *mut c_void, line: Bstr);
    fn mp_icy_active(icy: *const c_void) -> bool;
    fn mp_icy_process(
        icy: *mut c_void,
        buf: *const c_char,
        len: usize,
        write_cb: WriteFn,
        ctx: *mut c_void,
    );
    fn mp_icy_get_metadata(icy: *mut c_void, s: *mut c_void) -> *mut c_void;
    fn mp_parse_icy_metadata(s: *mut c_void, headers: Bstr, packet: Bstr) -> *mut c_void;
    fn mp_parse_content_disposition(
        talloc_ctx: *mut c_void,
        s: *mut c_void,
        value: Bstr,
    ) -> *mut c_char;
}

/// An `mpv_global` with mpv's default options and a `struct stream` that
/// points to it.
///
/// `r` is the port's side: a stream whose global has the same
/// `--metadata-codepage` and a log that discards.
#[derive(Debug)]
pub struct Env {
    c: *mut c_void,
    /// The port's stream.
    pub r: Stream,
}

impl Env {
    /// A global whose `--metadata-codepage` is `meta_cp`.
    ///
    /// # Panics
    ///
    /// If mpv refuses the option value.
    #[must_use]
    pub fn new(meta_cp: &[u8]) -> Self {
        let cp = cstring(meta_cp);
        let env = lc!(dt_net_env_new(cp.as_ptr().cast()));
        assert!(!env.is_null(), "--metadata-codepage={meta_cp:?} refused");
        let mut options = options_default();
        options.meta_cp = meta_cp.to_vec();
        let g = mpv_global_with(options, true);
        let r = stream_zeroed(
            StreamInfoRef::Null,
            Vec::new(),
            Vec::new(),
            mp_null_log(),
            g,
            cancel_null(),
        );
        Self { c: env, r }
    }

    fn stream(&self) -> *mut c_void {
        lc!(dt_net_env_stream(self.c))
    }

    /// The `struct mpv_global *`.
    #[must_use]
    pub fn global(&self) -> *mut c_void {
        lc!(dt_net_env_global(self.c))
    }

    /// The `struct mp_log *`, which discards what is logged.
    #[must_use]
    pub fn log(&self) -> *mut c_void {
        lc!(dt_net_env_log(self.c))
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        mpv_global_free(global_share(&self.r.global));
        lc!(ta_free(self.c));
    }
}

/// The `.defaults` of `mp_network_conf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkDefaults {
    /// `cookies_enabled`.
    pub cookies_enabled: bool,
    /// The `char *` fields in the order of the struct, `None` for NULL.
    pub strings: [Option<Vec<u8>>; 7],
    /// Whether `http_header_fields` is NULL.
    pub http_header_fields_null: bool,
    /// `tls_verify`.
    pub tls_verify: bool,
    /// The bit pattern of `timeout`.
    pub timeout: u64,
}

/// Reads `mp_network_conf` of `libmpv.a`.
#[must_use]
pub fn network_defaults() -> NetworkDefaults {
    let mut d = std::mem::MaybeUninit::<DtNetworkOpts>::uninit();
    lc!(dt_network_defaults(d.as_mut_ptr()));
    // SAFETY: dt_network_defaults wrote every field.
    let d = unsafe { d.assume_init() };
    let string = |p: *const c_char| (!p.is_null()).then(|| copy_cstr(p));
    NetworkDefaults {
        cookies_enabled: d.cookies_enabled != 0,
        strings: [
            string(d.cookies_file),
            string(d.useragent),
            string(d.referrer),
            string(d.tls_ca_file),
            string(d.tls_cert_file),
            string(d.tls_key_file),
            string(d.http_proxy),
        ],
        http_header_fields_null: d.http_header_fields.is_null(),
        tls_verify: d.tls_verify != 0,
        timeout: d.timeout.to_bits(),
    }
}

/// The keys and values of a `struct mp_tags`.
pub type Tags = (Vec<Vec<u8>>, Vec<Vec<u8>>);

/// Copies and frees the tags a C function returned; `None` for NULL.
#[must_use]
#[expect(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "test helper, always passed a pointer the C side of the test made"
)]
pub fn take_tags(tags: *mut c_void) -> Option<Tags> {
    if tags.is_null() {
        return None;
    }
    let num = lc!(dt_tags_num(tags));
    let keys = (0..num)
        .map(|n| copy_cstr(lc!(dt_tags_key(tags, n))))
        .collect();
    let values = (0..num)
        .map(|n| copy_cstr(lc!(dt_tags_value(tags, n))))
        .collect();
    lc!(ta_free(tags));
    Some((keys, values))
}

/// `mp_parse_icy_metadata`.
#[must_use]
pub fn parse_icy_metadata(env: &Env, headers: &[u8], packet: &[u8]) -> Option<Tags> {
    take_tags(lc!(mp_parse_icy_metadata(
        env.stream(),
        Bstr::of(headers),
        Bstr::of(packet)
    )))
}

/// `header_to_utf8`: `None` if it returns `text` itself.
///
/// # Panics
///
/// If the C returns the start of `text` with another length.
#[must_use]
pub fn header_to_utf8(env: &Env, text: &[u8], cp: &[u8]) -> Option<Vec<u8>> {
    let cp = cstring(cp);
    let mut same = 0;
    let r = lc!(dt_header_to_utf8(
        env.stream(),
        Bstr::of(text),
        cp.as_ptr().cast(),
        &raw mut same
    ));
    if same != 0 {
        assert_eq!(r.len, text.len());
        return None;
    }
    let out = copy_out(r.start, r.len);
    lc!(ta_free(r.start.cast()));
    Some(out)
}

/// `mp_parse_content_disposition`: `None` for NULL.
#[must_use]
pub fn parse_content_disposition(env: &Env, value: &[u8]) -> Option<Vec<u8>> {
    let r = lc!(mp_parse_content_disposition(
        null_mut(),
        env.stream(),
        Bstr::of(value)
    ));
    if r.is_null() {
        return None;
    }
    let out = copy_cstr(r);
    lc!(ta_free(r.cast()));
    Some(out)
}

/// The fields of a `struct mp_icy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcyDump {
    /// `metaint`.
    pub metaint: u64,
    /// `data_read`.
    pub data_read: u64,
    /// `state`: 0 for `ICY_DATA`, 1 for `ICY_LEN`, 2 for `ICY_META`.
    pub state: i32,
    /// `meta_pending`.
    pub meta_pending: usize,
    /// `meta_pos`.
    pub meta_pos: usize,
    /// All of `meta_buf`.
    pub meta_buf: Vec<u8>,
    /// `headers`.
    pub headers: Vec<u8>,
    /// `packet`.
    pub packet: Vec<u8>,
    /// `dirty`.
    pub dirty: bool,
}

/// A `struct mp_icy` of the C.
#[derive(Debug)]
pub struct Icy(*mut c_void);

extern "C" fn collect(ctx: *mut c_void, data: *const c_char, len: usize) {
    // SAFETY: `Icy::process` passes a pointer to its own `Vec`, which lives
    // across the call and is not otherwise used during it.
    let chunks = unsafe { &mut *ctx.cast::<Vec<Vec<u8>>>() };
    chunks.push(copy_out(data.cast(), len));
}

impl Icy {
    /// `mp_icy_new(NULL)`.
    #[must_use]
    pub fn new() -> Self {
        Self(lc!(mp_icy_new(null_mut())))
    }

    /// `mp_icy_reset`.
    pub fn reset(&mut self) {
        lc!(mp_icy_reset(self.0));
    }

    /// `mp_icy_add_header`.
    pub fn add_header(&mut self, line: &[u8]) {
        lc!(mp_icy_add_header(self.0, Bstr::of(line)));
    }

    /// `mp_icy_active`.
    #[must_use]
    pub fn active(&self) -> bool {
        lc!(mp_icy_active(self.0))
    }

    /// `mp_icy_process` on the first `len` bytes of `buf`: the data of each
    /// call of the write callback, in order.
    ///
    /// # Panics
    ///
    /// If `buf` is shorter than `len`.
    pub fn process(&mut self, buf: &[u8], len: usize) -> Vec<Vec<u8>> {
        assert!(len <= buf.len());
        let mut chunks: Vec<Vec<u8>> = Vec::new();
        lc!(mp_icy_process(
            self.0,
            buf.as_ptr().cast(),
            len,
            collect,
            (&raw mut chunks).cast()
        ));
        chunks
    }

    /// `mp_icy_get_metadata`.
    pub fn get_metadata(&mut self, env: &Env) -> Option<Tags> {
        take_tags(lc!(mp_icy_get_metadata(self.0, env.stream())))
    }

    /// Every field of the struct.
    #[must_use]
    pub fn dump(&self) -> IcyDump {
        let mut d = std::mem::MaybeUninit::<DtIcy>::uninit();
        lc!(dt_icy_dump(self.0, d.as_mut_ptr()));
        // SAFETY: dt_icy_dump wrote every field.
        let d = unsafe { d.assume_init() };
        IcyDump {
            metaint: d.metaint,
            data_read: d.data_read,
            state: d.state,
            meta_pending: d.meta_pending,
            meta_pos: d.meta_pos,
            meta_buf: copy_out(d.meta_buf, d.meta_buf_size),
            headers: copy_out(d.headers.start, d.headers.len),
            packet: copy_out(d.packet.start, d.packet.len),
            dirty: d.dirty != 0,
        }
    }
}

impl Default for Icy {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Icy {
    fn drop(&mut self) {
        lc!(ta_free(self.0));
    }
}
