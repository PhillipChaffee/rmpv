//! Port of `stream/network.c`: the network options, ICY (Shoutcast and
//! Icecast) metadata, and the `Content-Disposition` header.
//!
//! Of its `struct stream *s` the C reads two things: the log, for the
//! character set functions of `misc/`, and through `s->global` the
//! `--metadata-codepage` option (`demux_opts.meta_cp`). `mp_charset_guess`
//! of `rmpv_misc` logs through that crate's own outside world, so
//! `charset_guess` here calls the part of it that does not log, and logs
//! what the C function does.

use rmpv_misc::bstr::{
    bstr_case_startswith, bstr_cut, bstr_eatstart0, bstr_find, bstr_getline, bstr_lstrip,
    bstr_splice, bstr_split_tok, bstr_strip, bstr_strip_linebreaks, bstr_validate_utf8, bstr0,
    bstrcasecmp0, bstrchr, bstrrchr, bstrto0, bstrtoll,
};
use rmpv_misc::charset_conv::{
    MP_ICONV_ALLOW_CUTOFF, guess_charset, mp_charset_is_utf8, mp_iconv_to_utf8, ms_bom_guess,
};
use rmpv_misc::clib::{cstr_at, strcasecmp, strcmp};
use rmpv_misc::cprintf::CArg;

use crate::host::Host;
use crate::msg::{MSGL_V, MpLog};
use crate::printf::{conv_s, done, put, text_new};
use crate::stream::{Stream, mp_url_unescape};
use crate::tags::{MpTags, mp_tags_new, mp_tags_set_bstr};

/// `struct mp_network_opts`. A `char *` is a C string without its
/// terminator, or `None` for NULL.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpNetworkOpts {
    /// `--cookies`.
    pub cookies_enabled: bool,
    /// `--cookies-file`.
    pub cookies_file: Option<Vec<u8>>,
    /// `--user-agent`.
    pub useragent: Option<Vec<u8>>,
    /// `--referrer`.
    pub referrer: Option<Vec<u8>>,
    /// `--http-header-fields`.
    pub http_header_fields: Vec<Vec<u8>>,
    /// `--tls-verify`.
    pub tls_verify: bool,
    /// `--tls-ca-file`.
    pub tls_ca_file: Option<Vec<u8>>,
    /// `--tls-cert-file`.
    pub tls_cert_file: Option<Vec<u8>>,
    /// `--tls-key-file`.
    pub tls_key_file: Option<Vec<u8>>,
    /// `--network-timeout`, a `double`, as its bit pattern.
    pub timeout: u64,
    /// `--http-proxy`.
    pub http_proxy: Option<Vec<u8>>,
}

/// The bit pattern of the `double` 60.
const TIMEOUT_60: u64 = 0x404e_0000_0000_0000;

/// `mp_network_conf.defaults`, as the pinned build compiles it: without
/// libcurl and with libavformat 60, so `tls_verify` is off.
#[must_use]
pub fn mp_network_conf_defaults() -> MpNetworkOpts {
    MpNetworkOpts {
        cookies_enabled: false,
        cookies_file: None,
        useragent: Some(b"libmpv".to_vec()),
        referrer: None,
        http_header_fields: Vec::new(),
        tls_verify: false,
        tls_ca_file: None,
        tls_cert_file: None,
        tls_key_file: None,
        timeout: TIMEOUT_60,
        http_proxy: None,
    }
}

/// The anonymous `enum` of `struct mp_icy`: what the next body byte is.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub enum IcyState {
    /// `ICY_DATA`: stream data.
    Data,
    /// `ICY_LEN`: the length byte of a metadata block.
    Len,
    /// `ICY_META`: inside a metadata block.
    Meta,
}

/// The size of `mp_icy.meta_buf`: the longest metadata block and a NUL.
pub const META_BUF_SIZE: usize = 255 * 16 + 1;

/// `struct mp_icy`: the state for receiving ICY metadata over HTTP.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpIcy {
    /// Bytes between metadata blocks (0 = no ICY).
    pub metaint: u64,
    /// Data bytes since the last metadata block.
    pub data_read: u64,
    /// What the next body byte is.
    pub state: IcyState,
    /// Bytes left in the current metadata block.
    pub meta_pending: usize,
    /// Bytes already accumulated in `meta_buf`.
    pub meta_pos: usize,
    /// The metadata block being received.
    pub meta_buf: [u8; META_BUF_SIZE],
    /// Accumulated `Icy-Name: value\n` lines.
    pub headers: Vec<u8>,
    /// The last metadata payload.
    pub packet: Vec<u8>,
    /// New metadata to deliver.
    pub dirty: bool,
}

/// `mp_icy_new`. The talloc parent is dropped.
#[must_use]
pub fn mp_icy_new() -> MpIcy {
    MpIcy {
        metaint: 0,
        data_read: 0,
        state: IcyState::Data,
        meta_pending: 0,
        meta_pos: 0,
        meta_buf: [0; META_BUF_SIZE],
        headers: Vec::new(),
        packet: Vec::new(),
        dirty: false,
    }
}

/// `mp_icy_reset`. Where the C sets the length of a string to 0 and keeps
/// its buffer, the port takes a new `Vec`: Aeneas has no model of
/// `Vec::clear`.
pub fn mp_icy_reset(i: &mut MpIcy) {
    i.metaint = 0;
    i.data_read = 0;
    i.state = IcyState::Data;
    i.meta_pending = 0;
    i.meta_pos = 0;
    i.headers = Vec::new();
    i.packet = Vec::new();
    i.dirty = false;
}

/// `mp_icy_add_header`: takes one response header line, without its CRLF.
pub fn mp_icy_add_header(i: &mut MpIcy, line: &[u8]) {
    let (found, name, val) = bstr_split_tok(line, b":");
    if !found {
        return;
    }
    if !bstr_case_startswith(name, bstr0(b"Icy-")) {
        return;
    }
    let val = bstr_strip(val);

    if bstrcasecmp0(name, b"Icy-MetaInt") == 0 {
        let (mi, _) = bstrtoll(val, 10);
        if mi > 0 {
            i.metaint = mi as u64;
        }
        return;
    }
    // `bstr_xappend_asprintf(i, &i->headers, "%.*s: %.*s\n", BSTR_P(name),
    // BSTR_P(val))`.
    let mut t = text_new();
    put(&mut t, conv_s(name, name.len() as i32));
    put(&mut t, b": ");
    put(&mut t, conv_s(val, val.len() as i32));
    put(&mut t, b"\n");
    match done(t) {
        Some(text) => i.headers.extend_from_slice(&text),
        None => {}
    }
    i.dirty = true;
}

/// `mp_icy_active`.
#[must_use]
pub fn mp_icy_active(i: &MpIcy) -> bool {
    i.metaint > 0
}

/// `MPMIN` on two `size_t`.
fn mpmin(a: usize, b: usize) -> usize {
    if a > b { b } else { a }
}

/// `mp_icy_write_fn`: the body callback of [`mp_icy_process`], called once
/// for each contiguous stretch of bytes that are not metadata.
///
/// It is a trait because Aeneas does not translate a function pointer whose
/// arguments are references.
pub trait MpIcyWriteFn<C> {
    /// The C call `write_cb(ctx, data, len)`, with `len` the length of
    /// `data`.
    fn call(&self, ctx: &mut C, data: &[u8]);
}

/// The `ICY_DATA` case of `mp_icy_process`. Returns the new `pos`.
fn icy_data<C, F: MpIcyWriteFn<C>>(
    i: &mut MpIcy,
    buf: &[u8],
    len: usize,
    pos: usize,
    write_cb: &F,
    ctx: &mut C,
) -> usize {
    let budget = i.metaint.wrapping_sub(i.data_read) as usize;
    let take = mpmin(len - pos, budget);
    write_cb.call(ctx, &buf[pos..pos + take]);
    i.data_read = i.data_read.wrapping_add(take as u64);
    if i.data_read == i.metaint {
        i.state = IcyState::Len;
    }
    pos + take
}

/// The `ICY_LEN` case of `mp_icy_process`. Returns the new `pos`.
fn icy_len(i: &mut MpIcy, buf: &[u8], pos: usize) -> usize {
    let n = buf[pos];
    if n == 0 {
        i.state = IcyState::Data;
        i.data_read = 0;
    } else {
        i.meta_pending = n as usize * 16;
        i.meta_pos = 0;
        i.state = IcyState::Meta;
    }
    pos + 1
}

/// The `ICY_META` case of `mp_icy_process`. Returns the new `pos`.
fn icy_meta(i: &mut MpIcy, buf: &[u8], len: usize, pos: usize) -> usize {
    let take = mpmin(len - pos, i.meta_pending);
    let mut n = 0;
    while n < take {
        i.meta_buf[i.meta_pos + n] = buf[pos + n];
        n += 1;
    }
    i.meta_pos += take;
    i.meta_pending -= take;
    if i.meta_pending == 0 {
        i.meta_buf[i.meta_pos] = 0;
        i.packet = Vec::new();
        // `bstr_xappend_asprintf(i, &i->packet, "%s\n", i->meta_buf)`.
        let mut t = text_new();
        put(&mut t, conv_s(&i.meta_buf, -1));
        put(&mut t, b"\n");
        match done(t) {
            Some(text) => i.packet.extend_from_slice(&text),
            None => {}
        }
        i.dirty = true;
        i.state = IcyState::Data;
        i.data_read = 0;
    }
    pos + take
}

/// `mp_icy_process`: takes the first `len` bytes of `buf` as body bytes.
///
/// Metadata is kept in `i`; each stretch of other bytes goes to `write_cb`.
/// `buf` must hold at least `len` bytes.
pub fn mp_icy_process<C, F: MpIcyWriteFn<C>>(
    i: &mut MpIcy,
    buf: &[u8],
    len: usize,
    write_cb: &F,
    ctx: &mut C,
) {
    if !mp_icy_active(i) {
        if len != 0 {
            write_cb.call(ctx, &buf[..len]);
        }
        return;
    }
    let mut pos = 0;
    while pos < len {
        pos = match i.state {
            IcyState::Data => icy_data(i, buf, len, pos, write_cb, ctx),
            IcyState::Len => icy_len(i, buf, pos),
            IcyState::Meta => icy_meta(i, buf, len, pos),
        };
    }
}

/// `mp_icy_get_metadata`: the tags of the headers and the last metadata
/// block, if they changed since the last call.
pub fn mp_icy_get_metadata<H: Host>(h: &mut H, i: &mut MpIcy, s: &Stream) -> Option<MpTags> {
    if !i.dirty {
        return None;
    }
    i.dirty = false;
    mp_parse_icy_metadata(h, s, &i.headers, &i.packet)
}

/// `mp_parse_icy_metadata`: `None` where the C returns NULL, when both
/// `headers` and `packet` are empty.
#[must_use]
pub fn mp_parse_icy_metadata<H: Host>(
    h: &mut H,
    s: &Stream,
    headers: &[u8],
    packet: &[u8],
) -> Option<MpTags> {
    if headers.is_empty() && packet.is_empty() {
        return None;
    }

    let mut res = mp_tags_new();

    let mut headers = headers;
    while !headers.is_empty() {
        let (line, rest) = bstr_getline(headers);
        headers = rest;
        let line = bstr_strip_linebreaks(line);
        let (found, name, val) = bstr_split_tok(line, b": ");
        if found {
            mp_tags_set_bstr(&mut res, name, val);
        }
    }

    let head = bstr0(b"StreamTitle='");
    let i = bstr_find(packet, head);
    if i >= 0 {
        let mut packet = bstr_cut(packet, (i as usize).wrapping_add(head.len()) as i32);
        let end = bstr_find(packet, bstr0(b"';"));
        if end >= 0 {
            packet = bstr_splice(packet, 0, end);
        }

        let meta_cp = h.get_meta_cp(&s.global);
        let charset = charset_guess(h, &s.log, packet, &meta_cp, 0);
        let conv = if mp_charset_is_utf8(charset) {
            None
        } else {
            mp_iconv_to_utf8(packet, charset, 0)
        };
        match conv {
            Some(conv) => mp_tags_set_bstr(&mut res, bstr0(b"icy-title"), &conv),
            None => mp_tags_set_bstr(&mut res, bstr0(b"icy-title"), packet),
        }
    }

    Some(res)
}

/// `mp_verbose(log, format, text)`.
fn verbose<H: Host>(h: &mut H, log: &MpLog, format: &[u8], text: &[u8]) {
    h.mp_msg(log, MSGL_V, format, &[CArg::Str(Some(text))]);
}

/// `mp_verbose(log, text)`.
fn verbose0<H: Host>(h: &mut H, log: &MpLog, text: &[u8]) {
    h.mp_msg(log, MSGL_V, text, &[]);
}

/// `mp_charset_guess(.., log, buf, user_cp, flags)`: the result of the port
/// in `rmpv_misc`, with the messages the C logs on the way to it.
fn charset_guess<'a, H: Host>(
    h: &mut H,
    log: &MpLog,
    buf: &[u8],
    user_cp: &'a [u8],
    flags: i32,
) -> &'a [u8] {
    let res = guess_charset(buf, user_cp, flags);
    if cstr_at(user_cp, 0) == b'+' {
        verbose(h, log, b"Forcing charset '%s'.\n", res);
        return res;
    }
    match ms_bom_guess(buf) {
        Some(bom_cp) => {
            verbose(h, log, b"Data has a BOM, assuming %s as charset.\n", bom_cp);
            return res;
        }
        None => {}
    }
    let r = bstr_validate_utf8(buf);
    if r >= 0 || (r > -8 && (flags & MP_ICONV_ALLOW_CUTOFF) != 0) {
        if strcmp(user_cp, b"auto") != 0 && !mp_charset_is_utf8(user_cp) {
            verbose0(
                h,
                log,
                b"Data looks like UTF-8, ignoring user-provided charset.\n",
            );
        }
        return res;
    }
    if strcasecmp(user_cp, b"auto") == 0 {
        verbose0(h, log, b"Charset auto-detection failed.\n");
    }
    verbose(h, log, b"Using charset '%s'.\n", res);
    res
}

/// `header_to_utf8`: `text` in UTF-8, read in the character set `cp` (a C
/// string) or a guessed one. `None` where the C returns `text` itself. The
/// C reads only the log of `s`.
#[must_use]
pub fn header_to_utf8<H: Host>(h: &mut H, s: &Stream, text: &[u8], cp: &[u8]) -> Option<Vec<u8>> {
    let charset = charset_guess(h, &s.log, text, cp, 0);
    mp_iconv_to_utf8(text, charset, 0)
}

/// One parameter of the header in `mp_parse_content_disposition`: the one
/// whose `=` is at `eq` in `value`. Returns its name, its value, and the
/// rest of `value` after it.
fn disposition_param(value: &[u8], eq: i32) -> (&[u8], &[u8], &[u8]) {
    let name = bstr_strip(bstr_splice(value, 0, eq));
    let value = bstr_lstrip(bstr_cut(value, eq + 1));
    let (quoted, value) = bstr_eatstart0(value, b"\"");
    let val;
    let semi;
    let rest;
    if quoted {
        let end = bstrchr(value, b'"' as i32);
        val = if end < 0 {
            value
        } else {
            bstr_splice(value, 0, end)
        };
        rest = bstr_cut(value, val.len() as i32);
        semi = bstrchr(rest, b';' as i32);
    } else {
        semi = bstrchr(value, b';' as i32);
        val = bstr_strip(if semi < 0 {
            value
        } else {
            bstr_splice(value, 0, semi)
        });
        rest = value;
    }
    let rest = if semi < 0 {
        &rest[rest.len()..]
    } else {
        bstr_cut(rest, semi + 1)
    };
    (name, val, rest)
}

/// The loop of `mp_parse_content_disposition`: the values of the last
/// `filename` and the last `filename*` parameter, each empty if there is
/// none.
fn disposition_filenames(value: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut value = value;
    let mut plain = Vec::new();
    let mut ext = Vec::new();

    // A quoted value may contain ";" or "=", so its closing quote is found
    // before splitting.
    let mut done = false;
    while !done && !value.is_empty() {
        let eq = bstrchr(value, b'=' as i32);
        let semi = bstrchr(value, b';' as i32);
        if eq < 0 || (semi >= 0 && semi < eq) {
            // Without a ";" the C leaves the loop; the cut at 0 then
            // changes nothing.
            done = semi < 0;
            value = bstr_cut(value, semi + 1);
        } else {
            let (name, val, rest) = disposition_param(value, eq);
            value = rest;
            if bstrcasecmp0(name, b"filename*") == 0 {
                ext = val.to_vec();
            } else if bstrcasecmp0(name, b"filename") == 0 {
                plain = val.to_vec();
            }
        }
    }
    (plain, ext)
}

/// The file name an RFC 5987 `filename*` value `ext` names, in UTF-8. Empty
/// if `ext` does not have the two `'` of `charset'language'value`.
fn disposition_ext_name<H: Host>(h: &mut H, s: &Stream, ext: &[u8]) -> Vec<u8> {
    let (found, charset, rest) = bstr_split_tok(ext, b"'");
    if !found {
        return Vec::new();
    }
    let (found, _, rest) = bstr_split_tok(rest, b"'");
    if !found {
        return Vec::new();
    }
    let unescaped = mp_url_unescape(&bstrto0(rest));
    let decoded = bstr0(&unescaped);
    match header_to_utf8(h, s, decoded, &bstrto0(charset)) {
        Some(conv) => conv,
        None => decoded.to_vec(),
    }
}

/// `mp_parse_content_disposition`: the file name in the value of an HTTP
/// `Content-Disposition` header, without any directory part.
///
/// `None` where the C returns NULL. The result is what the C copies with
/// `bstrto0`; as a C string it ends at its first NUL byte.
#[must_use]
pub fn mp_parse_content_disposition<H: Host>(
    h: &mut H,
    s: &Stream,
    value: &[u8],
) -> Option<Vec<u8>> {
    let (plain, ext) = disposition_filenames(value);

    let mut name = disposition_ext_name(h, s, &ext);
    if name.is_empty() && !plain.is_empty() {
        let meta_cp = h.get_meta_cp(&s.global);
        name = match header_to_utf8(h, s, &plain, &meta_cp) {
            Some(conv) => conv,
            None => plain,
        };
    }
    let slash = bstrrchr(&name, b'/' as i32);
    let backslash = bstrrchr(&name, b'\\' as i32);
    let sep = if slash > backslash { slash } else { backslash };
    let name = bstr_strip(bstr_cut(&name, sep + 1));
    if name.is_empty() {
        None
    } else {
        Some(bstrto0(name))
    }
}
