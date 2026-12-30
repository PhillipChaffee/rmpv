//! The C side of `stream/network.c`.

use std::ffi::{c_char, c_void};
use std::ptr::null_mut;

use rmpv_misc_difftest::ffi::{Bstr, DtIcy, DtNetworkOpts, borrow_mut, filled};
use rmpv_misc_difftest::input::cstring;
use rmpv_misc_difftest::{c, copy_cstr, copy_out};
use rmpv_stream::backend::StreamInfoRef;
use rmpv_stream::cancel::cancel_null;
use rmpv_stream::global::global_share;
use rmpv_stream::real::global::{mpv_global_free, mpv_global_with, options_default};
use rmpv_stream::real::msg::mp_null_log;
use rmpv_stream::stream::{Stream, stream_zeroed};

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
        let env = c!(dt_net_env_new(cp.as_ptr().cast()));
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
        c!(dt_net_env_stream(self.c))
    }

    /// The `struct mpv_global *`.
    #[must_use]
    pub fn global(&self) -> *mut c_void {
        c!(dt_net_env_global(self.c))
    }

    /// The `struct mp_log *`, which discards what is logged.
    #[must_use]
    pub fn log(&self) -> *mut c_void {
        c!(dt_net_env_log(self.c))
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        mpv_global_free(global_share(&self.r.global));
        c!(ta_free(self.c));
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
    let d: DtNetworkOpts = filled(|d| c!(dt_network_defaults(d)));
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
    let num = c!(dt_tags_num(tags));
    let keys = (0..num)
        .map(|n| copy_cstr(c!(dt_tags_key(tags, n))))
        .collect();
    let values = (0..num)
        .map(|n| copy_cstr(c!(dt_tags_value(tags, n))))
        .collect();
    c!(ta_free(tags));
    Some((keys, values))
}

/// `mp_parse_icy_metadata`.
#[must_use]
pub fn parse_icy_metadata(env: &Env, headers: &[u8], packet: &[u8]) -> Option<Tags> {
    take_tags(c!(mp_parse_icy_metadata(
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
    let r = c!(dt_header_to_utf8(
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
    c!(ta_free(r.start.cast()));
    Some(out)
}

/// `mp_parse_content_disposition`: `None` for NULL.
#[must_use]
pub fn parse_content_disposition(env: &Env, value: &[u8]) -> Option<Vec<u8>> {
    let r = c!(mp_parse_content_disposition(
        null_mut(),
        env.stream(),
        Bstr::of(value)
    ));
    if r.is_null() {
        return None;
    }
    let out = copy_cstr(r);
    c!(ta_free(r.cast()));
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
    // `Icy::process` passes a pointer to its own `Vec`, which lives across
    // the call and is not otherwise used during it.
    let chunks = borrow_mut::<Vec<Vec<u8>>>(ctx);
    chunks.push(copy_out(data.cast(), len));
}

impl Icy {
    /// `mp_icy_new(NULL)`.
    #[must_use]
    pub fn new() -> Self {
        Self(c!(mp_icy_new(null_mut())))
    }

    /// `mp_icy_reset`.
    pub fn reset(&mut self) {
        c!(mp_icy_reset(self.0));
    }

    /// `mp_icy_add_header`.
    pub fn add_header(&mut self, line: &[u8]) {
        c!(mp_icy_add_header(self.0, Bstr::of(line)));
    }

    /// `mp_icy_active`.
    #[must_use]
    pub fn active(&self) -> bool {
        c!(mp_icy_active(self.0))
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
        c!(mp_icy_process(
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
        take_tags(c!(mp_icy_get_metadata(self.0, env.stream())))
    }

    /// Every field of the struct.
    #[must_use]
    pub fn dump(&self) -> IcyDump {
        let d: DtIcy = filled(|d| c!(dt_icy_dump(self.0, d)));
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
        c!(ta_free(self.0));
    }
}
