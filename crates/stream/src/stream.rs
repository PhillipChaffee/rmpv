//! Port of `stream/stream.c` and the inline helpers of `stream/stream.h`.
//!
//! [`Stream`] has the fields of `struct stream` in the C's order. The ring
//! buffer indices are `unsigned int` in the C and `u32` here, and the C
//! mixes them with `int` in comparisons and in `MPMIN` and `MPMAX`; each
//! such expression is written with the conversion C applies (to `unsigned`
//! when one operand is, to `int64_t` when one operand is), as an `as` cast
//! at the same place.

use rmpv_misc::bstr::{bstr_startswith0, bstr0};
use rmpv_misc::clib::{cstr, cstr_at, strchr, strcmp, strlen, strncasecmp, strncmp};
use rmpv_misc::common::mp_round_next_power_of_2;
use rmpv_misc::cprintf::CArg;
use rmpv_misc::path_utils::mp_is_url;

pub use crate::stream_h::*;

use crate::backend::{
    CloseFn, ControlArg, FillBufferFn, GetSizeFn, Open2Fn, SpecialArg, StreamInfo, StreamInfoRef,
    call_close, call_control, call_fill_buffer, call_get_size, call_open, call_open2, call_seek,
    call_write_buffer, has_control, has_seek, has_write_buffer, info_protocols, stream_info,
    stream_info_ref_copy, stream_list,
};
use crate::cancel::{Cancel, cancel_null, cancel_share};
use crate::global::{MpvGlobal, global_share};
use crate::host::Host;
use crate::msg::{MSGL_DEBUG, MSGL_ERR, MSGL_INFO, MSGL_TRACE, MSGL_V, MSGL_WARN, MpLog};

/// `hex2dec`: -1 if `c` is not a hexadecimal digit.
#[must_use]
pub fn hex2dec(c: u8) -> i32 {
    if c >= b'0' && c <= b'9' {
        return (c - b'0') as i32;
    }
    if c >= b'A' && c <= b'F' {
        return 10 + (c - b'A') as i32;
    }
    if c >= b'a' && c <= b'f' {
        return 10 + (c - b'a') as i32;
    }
    -1
}

/// `mp_url_unescape_inplace`.
///
/// `url` holds a C string; the result is the C string it holds afterwards,
/// and bytes after its new end are unchanged. The terminator the C copies is written only if the slice has one.
pub fn mp_url_unescape_inplace(url: &mut [u8]) {
    let len = strlen(url) as i32;
    let mut i: i32 = 0;
    let mut o: i32 = 0;
    while i <= len {
        if cstr_at(url, i as usize) != b'%' || i > len - 3 {
            o = url_put(url, o, cstr_at(url, i as usize));
            i += 1;
        } else {
            let msd = hex2dec(cstr_at(url, (i + 1) as usize));
            let lsd = hex2dec(cstr_at(url, (i + 2) as usize));

            if msd >= 0 && lsd >= 0 {
                o = url_put(url, o, (16 * msd + lsd) as u8);
            } else {
                o = url_put(url, o, cstr_at(url, i as usize));
                o = url_put(url, o, cstr_at(url, (i + 1) as usize));
                o = url_put(url, o, cstr_at(url, (i + 2) as usize));
            }
            i += 3;
        }
    }
}

/// `url[o++] = c` of `mp_url_unescape_inplace`. Only the terminator can
/// fall outside the slice, when the slice ends where the C string does.
fn url_put(url: &mut [u8], o: i32, c: u8) -> i32 {
    if (o as usize) < url.len() {
        url[o as usize] = c;
    }
    o + 1
}

/// `mp_url_unescape`.
#[must_use]
pub fn mp_url_unescape(url: &[u8]) -> Vec<u8> {
    let mut unescaped = cstr(url).to_vec();
    mp_url_unescape_inplace(&mut unescaped);
    let len = strlen(&unescaped);
    cstr_prefix(&unescaped, len)
}

/// The first `len` bytes of `s` as a new string.
fn cstr_prefix(s: &[u8], len: usize) -> Vec<u8> {
    s[..len].to_vec()
}

/// `hex_digits`.
static HEX_DIGITS: [u8; 16] = *b"0123456789ABCDEF";

/// `url_default_ok`.
static URL_DEFAULT_OK: [u8; 66] =
    *b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~";

/// `mp_url_escape`. `ok` is `None` for NULL.
#[must_use]
pub fn mp_url_escape(url: &[u8], ok: Option<&[u8]>) -> Vec<u8> {
    let mut rv = Vec::new();
    let negate = match ok {
        Some(ok) => cstr_at(ok, 0) == b'~',
        None => false,
    };

    let url = cstr(url);
    let mut i = 0;
    while i < url.len() {
        let c = url[i];
        if url_escape_as_is(c, ok, negate) {
            rv.push(c);
        } else {
            rv.push(b'%');
            rv.push(HEX_DIGITS[(c / 16) as usize]);
            rv.push(HEX_DIGITS[(c % 16) as usize]);
        }
        i += 1;
    }

    rv
}

/// `as_is` of `mp_url_escape`.
fn url_escape_as_is(c: u8, ok: Option<&[u8]>, negate: bool) -> bool {
    match ok {
        Some(ok) => {
            if negate {
                strchr(&ok[1..], c).is_none()
            } else {
                strchr(&URL_DEFAULT_OK, c).is_some() || strchr(ok, c).is_some()
            }
        }
        None => strchr(&URL_DEFAULT_OK, c).is_some(),
    }
}

/// `match_proto`: the offset in `url` of what follows the protocol prefix,
/// or `None` for NULL.
#[must_use]
pub fn match_proto(url: &[u8], proto: &[u8]) -> Option<usize> {
    let l = strlen(proto) as i32;
    if l > 0 {
        let colon_slashes = [b':', b'/', b'/'];
        if strncasecmp(url, proto, l as usize) == 0
            && strncmp(&colon_slashes, cstr_from(url, l as usize), 3) == 0
        {
            return Some((l + 3) as usize);
        }
    } else if !mp_is_url(bstr0(url)) {
        return Some(0);
    }
    None
}

/// `s + at` for a C string: the rest of `s` from `at`, empty at or past its
/// end.
fn cstr_from(s: &[u8], at: usize) -> &[u8] {
    if at < s.len() {
        &s[at..]
    } else {
        &s[s.len()..]
    }
}

/// `check_origin`.
#[must_use]
pub fn check_origin(src: i32, new: i32) -> i32 {
    if src == STREAM_ORIGIN_DIRECT || src == STREAM_ORIGIN_UNSAFE {
        return new;
    }
    if src == STREAM_ORIGIN_FS {
        if new == STREAM_ORIGIN_FS || new == STREAM_ORIGIN_NET {
            return new;
        }
    } else if src == STREAM_ORIGIN_NET && new == STREAM_ORIGIN_NET {
        return new;
    }
    0
}

/// `ring_copy`. `dst` has room for `len` bytes.
///
/// # Panics
///
/// As the C asserts: if `len` is negative.
#[must_use]
pub fn ring_copy(s: &Stream, dst: &mut [u8], len: i32, pos: i32) -> i32 {
    assert!(len >= 0);

    if (pos as u32) < s.buf_start || pos as u32 > s.buf_end {
        return 0;
    }

    let mut copied: i32 = 0;
    let mut len = len;
    let mut pos = pos;
    let avail = s.buf_end.wrapping_sub(pos as u32);
    if len as u32 > avail {
        len = avail as i32;
    }

    if len != 0 && pos as u32 <= s.buffer_mask {
        let room = s.buffer_mask.wrapping_add(1).wrapping_sub(pos as u32);
        let copy = if len as u32 > room { room as i32 } else { len };
        dst[..copy as usize].copy_from_slice(&s.buffer[pos as usize..pos as usize + copy as usize]);
        copied += copy;
        len -= copy;
        pos += copy;
    }

    if len != 0 {
        let from = (pos as u32 & s.buffer_mask) as usize;
        dst[copied as usize..copied as usize + len as usize]
            .copy_from_slice(&s.buffer[from..from + len as usize]);
        copied += len;
    }

    copied
}

/// `stream_resize_buffer`. The allocation cannot fail here, so the result is
/// always true.
///
/// # Panics
///
/// As the C asserts.
pub fn stream_resize_buffer<H: Host>(h: &mut H, s: &mut Stream, keep: i32, new: i32) -> bool {
    assert!(keep as u32 >= s.buf_end.wrapping_sub(s.buf_cur));
    assert!(keep <= new);

    let mut new = if new > s.requested_buffer_size {
        new
    } else {
        s.requested_buffer_size
    };
    if new > STREAM_MAX_BUFFER_SIZE {
        new = STREAM_MAX_BUFFER_SIZE;
    }
    new = mp_round_next_power_of_2(new as u32) as i32;

    assert!(keep <= new);

    if new as u32 == s.buffer_mask.wrapping_add(1) {
        return true;
    }

    let old_pos = s.buf_cur.wrapping_sub(s.buf_start) as i32;
    let old_used_len = s.buf_end.wrapping_sub(s.buf_start) as i32;
    let skip = if old_used_len > new {
        old_used_len - new
    } else {
        0
    };

    h.mp_msg(
        &s.log,
        MSGL_DEBUG,
        b"resize stream to %d bytes, drop %d bytes\n",
        &[CArg::Int(new), CArg::Int(skip)],
    );

    let mut nbuf = vec![0_u8; new as usize];

    let mut new_len = 0;
    if !s.buffer.is_empty() {
        new_len = ring_copy(
            s,
            &mut nbuf,
            new,
            s.buf_start.wrapping_add(skip as u32) as i32,
        );
    }
    assert!(new_len == old_used_len - skip);
    assert!(old_pos >= skip);
    assert!(old_pos - skip <= new_len);
    s.buf_start = 0;
    s.buf_cur = (old_pos - skip) as u32;
    s.buf_end = new_len as u32;

    s.buffer = nbuf;
    s.buffer_mask = (new - 1) as u32;

    true
}

/// The first part of `stream_create_instance`: the offset of the path in
/// `url`, or `None` where the C returns `STREAM_NO_MATCH`.
fn instance_path<H: Host>(h: &mut H, sinfo: &StreamInfo, url: &[u8], flags: i32) -> Option<usize> {
    let mut path = Some(0);

    if flags & STREAM_LOCAL_FS_ONLY != 0 {
        if !sinfo.local_fs {
            return None;
        }
    } else {
        match info_protocols(h, sinfo) {
            Some(protocols) => {
                let mut n = 0;
                let mut found = false;
                while !found && n < protocols.len() {
                    path = match_proto(url, &protocols[n]);
                    if path.is_some() {
                        found = true;
                    }
                    n += 1;
                }
            }
            None => {}
        }
    }
    path
}

/// The `talloc_zero` and the assignments of `stream_create_instance` up to
/// the access checks.
fn instance_new<H: Host>(
    h: &mut H,
    sinfo_ref: &StreamInfoRef,
    sinfo: &StreamInfo,
    args: &StreamOpenArgs,
    path: usize,
    opts: &StreamOpts,
) -> Stream {
    let url = cstr(&args.url);
    let flags = args.flags;
    let log = if flags & STREAM_SILENT != 0 {
        h.mp_null_log()
    } else {
        let parent = h.global_log(&args.global);
        h.mp_log_new(&parent, &sinfo.name)
    };
    let mut s = stream_zeroed(
        stream_info_ref_copy(sinfo_ref),
        url.to_vec(),
        url[path..].to_vec(),
        log,
        global_share(&args.global),
        cancel_share(&args.cancel),
    );
    s.autoprobed = args.sinfo.is_none();
    s.mode = flags & (STREAM_READ | STREAM_WRITE);
    s.requested_buffer_size = opts.buffer_size as i32;
    s.allow_partial_read = flags & STREAM_ALLOW_PARTIAL_READ != 0;

    if flags & STREAM_LESS_NOISE != 0 {
        h.mp_msg_set_max_level(&mut s.log, MSGL_WARN);
    }

    s.access_references = h.get_access_references(&s.global);
    s
}

/// The checks of `stream_create_instance` between the creation of the
/// stream and the call of its `open`: `STREAM_OK` if it may be opened, and
/// otherwise what the C returns.
fn instance_check<H: Host>(
    h: &mut H,
    s: &mut Stream,
    sinfo: &StreamInfo,
    flags: i32,
    opts: &StreamOpts,
) -> i32 {
    h.mp_msg(&s.log, MSGL_V, b"Opening %s\n", &[CArg::Str(Some(&s.url))]);

    if s.url.len() > (i32::MAX / 8) as usize {
        h.mp_msg(&s.log, MSGL_ERR, b"URL too large.\n", &[]);
        return STREAM_ERROR;
    }

    if s.mode & STREAM_WRITE != 0 && !sinfo.can_write {
        h.mp_msg(&s.log, MSGL_DEBUG, b"No write access implemented.\n", &[]);
        return STREAM_NO_MATCH;
    }

    s.stream_origin = flags & STREAM_ORIGIN_MASK;
    if opts.load_unsafe_playlists {
        s.stream_origin = STREAM_ORIGIN_DIRECT;
    } else if sinfo.stream_origin != 0 {
        s.stream_origin = check_origin(s.stream_origin, sinfo.stream_origin);
    }

    if s.stream_origin == 0 {
        return STREAM_UNSAFE;
    }
    STREAM_OK
}

/// The call of `open2` or `open` in `stream_create_instance`.
fn instance_open<H: Host>(
    h: &mut H,
    s: &mut Stream,
    sinfo: &StreamInfo,
    args: &mut StreamOpenArgs,
) -> i32 {
    let mut r = STREAM_UNSUPPORTED;
    match sinfo.open2 {
        Open2Fn::Null => match args.special_arg {
            SpecialArg::Null => r = call_open(h, &sinfo.open, s),
            _ => {}
        },
        _ => r = call_open2(h, &sinfo.open2, s, args),
    }
    r
}

/// `stream_create_instance`: the result and `*ret`.
///
/// # Panics
///
/// As the C asserts: if the backend left `seekable` and `seek` in
/// disagreement.
pub fn stream_create_instance<H: Host>(
    h: &mut H,
    sinfo: &StreamInfoRef,
    args: &mut StreamOpenArgs,
) -> (i32, Option<Stream>) {
    let sinfo_ref = sinfo;
    let sinfo = stream_info(sinfo_ref);
    let flags = args.flags;

    let path = match instance_path(h, &sinfo, &args.url, flags) {
        Some(path) => path,
        None => return (STREAM_NO_MATCH, None),
    };

    let opts = h.get_stream_opts(&args.global);
    let mut s = instance_new(h, sinfo_ref, &sinfo, args, path, &opts);

    let check = instance_check(h, &mut s, &sinfo, flags, &opts);
    if check != STREAM_OK {
        h.talloc_free(s);
        return (check, None);
    }

    let r = instance_open(h, &mut s, &sinfo, args);
    if r != STREAM_OK {
        h.talloc_free(s);
        return (r, None);
    }

    if !stream_resize_buffer(h, &mut s, 0, 0) {
        free_stream(h, Some(s));
        return (STREAM_ERROR, None);
    }

    assert!(s.seekable == has_seek(&s));

    match &s.mime_type {
        Some(mime_type) => h.mp_msg(
            &s.log,
            MSGL_V,
            b"Mime-type: '%s'\n",
            &[CArg::Str(Some(mime_type))],
        ),
        None => {}
    }
    match &s.server_filename {
        Some(server_filename) => h.mp_msg(
            &s.log,
            MSGL_V,
            b"Server filename: '%s'\n",
            &[CArg::Str(Some(server_filename))],
        ),
        None => {}
    }

    h.mp_msg(&s.log, MSGL_DEBUG, b"Stream opened successfully.\n", &[]);

    (STREAM_OK, Some(s))
}

/// The loop of `stream_create_with_args` over `stream_list`.
fn create_autoprobe<H: Host>(h: &mut H, args: &mut StreamOpenArgs) -> (i32, Option<Stream>) {
    let list = stream_list();
    let mut r = STREAM_NO_MATCH;
    let mut ret = None;
    let mut i = 0;
    let mut done = false;
    while !done && i < list.len() {
        let (r1, ret1) = stream_create_instance(h, &list[i], args);
        r = r1;
        ret = ret1;
        if r != STREAM_NO_MATCH && r != STREAM_UNSUPPORTED && r != STREAM_UNSAFE {
            done = true;
        }
        i += 1;
    }
    (r, ret)
}

/// `stream_create_with_args`: the result and `*ret`.
pub fn stream_create_with_args<H: Host>(
    h: &mut H,
    args: &mut StreamOpenArgs,
) -> (i32, Option<Stream>) {
    let (r, ret) = match &args.sinfo {
        Some(sinfo) => {
            let sinfo = stream_info_ref_copy(sinfo);
            stream_create_instance(h, &sinfo, args)
        }
        None => create_autoprobe(h, args),
    };

    if ret.is_none() && args.flags & STREAM_SILENT == 0 && !h.mp_cancel_test(&args.cancel) {
        let parent = h.global_log(&args.global);
        let log = h.mp_log_new(&parent, b"!stream");

        if r == STREAM_UNSAFE {
            h.mp_msg(
                &log,
                MSGL_ERR,
                b"\nRefusing to load potentially unsafe URL from a playlist.\n\
                  Use the --load-unsafe-playlists option to load it anyway.\n\n",
                &[],
            );
        } else if r == STREAM_NO_MATCH || r == STREAM_UNSUPPORTED {
            h.mp_msg(
                &log,
                MSGL_ERR,
                b"No protocol handler found to open URL %s\n",
                &[CArg::Str(Some(&args.url))],
            );
            h.mp_msg(
                &log,
                MSGL_ERR,
                b"The protocol is either unsupported, or was disabled at compile-time.\n",
                &[],
            );
        } else {
            h.mp_msg(
                &log,
                MSGL_ERR,
                b"Failed to open %s.\n",
                &[CArg::Str(Some(&args.url))],
            );
        }
    }

    (r, ret)
}

/// `stream_create`.
#[must_use]
pub fn stream_create<H: Host>(
    h: &mut H,
    url: &[u8],
    flags: i32,
    c: &Cancel,
    g: &MpvGlobal,
) -> Option<Stream> {
    let mut args = StreamOpenArgs {
        global: global_share(g),
        cancel: cancel_share(c),
        url: cstr(url).to_vec(),
        flags,
        sinfo: None,
        special_arg: SpecialArg::Null,
    };
    let (_, s) = stream_create_with_args(h, &mut args);
    s
}

/// `open_output_stream`.
#[must_use]
pub fn open_output_stream<H: Host>(h: &mut H, filename: &[u8], g: &MpvGlobal) -> Option<Stream> {
    let s = stream_create(
        h,
        filename,
        STREAM_ORIGIN_DIRECT | STREAM_WRITE,
        &cancel_null(),
        g,
    );
    match s {
        Some(s) => {
            if s.is_directory {
                free_stream(h, Some(s));
                None
            } else {
                Some(s)
            }
        }
        None => None,
    }
}

/// `stream_read_unbuffered`. `buf` has room for `len` bytes.
///
/// # Panics
///
/// As the C asserts: if `len` is negative, or the backend returned more
/// than `len`.
pub fn stream_read_unbuffered<H: Host>(h: &mut H, s: &mut Stream, buf: &mut [u8], len: i32) -> i32 {
    assert!(len >= 0);
    if len <= 0 {
        return 0;
    }

    let mut res = 0;
    let has_fill_buffer = match s.fill_buffer {
        FillBufferFn::Null => false,
        _ => true,
    };
    if has_fill_buffer && !h.mp_cancel_test(&s.cancel) {
        res = call_fill_buffer(h, s, buf, len);
    }
    if res <= 0 {
        s.eof = 1;
        return 0;
    }
    assert!(res <= len);
    s.eof = 0;
    s.pos += res as i64;
    s.total_unbuffered_read_bytes = s.total_unbuffered_read_bytes.wrapping_add(res as u64);
    res
}

/// `stream_read_more`.
///
/// The C hands `&s->buffer[pos]` to the backend together with `s`. Here the
/// buffer is taken out of the stream for the call, so the backend sees a
/// stream whose `buffer` is empty; no backend reads it.
///
/// # Panics
///
/// As the C asserts.
pub fn stream_read_more<H: Host>(h: &mut H, s: &mut Stream, forward: i32) -> bool {
    assert!(forward >= 0);

    let forward_avail = s.buf_end.wrapping_sub(s.buf_cur) as i32;
    if forward_avail >= forward {
        return false;
    }

    let half = s.requested_buffer_size / 2;
    let forward = if forward > half { forward } else { half };
    assert!(forward_avail < forward);

    let used = s.buf_cur.wrapping_sub(s.buf_start);
    let buf_old = if used > half as u32 {
        half
    } else {
        used as i32
    };

    let want = buf_old + forward;
    let new_size = if want as u32 > s.buffer_mask.wrapping_add(1) {
        want
    } else {
        s.buffer_mask.wrapping_add(1) as i32
    };

    if !stream_resize_buffer(h, s, buf_old + forward_avail, new_size) {
        return false;
    }

    let buf_alloc = s.buffer_mask.wrapping_add(1) as i32;

    assert!(s.buf_start <= s.buf_cur);
    assert!(s.buf_cur <= s.buf_end);
    assert!(s.buf_cur < (buf_alloc * 2) as u32);
    assert!(s.buf_end < (buf_alloc * 2) as u32);
    assert!(s.buf_start < buf_alloc as u32);

    let mut read = buf_alloc - (buf_old + forward_avail);

    let pos = (s.buf_end & s.buffer_mask) as i32;
    if read > buf_alloc - pos {
        read = buf_alloc - pos;
    }

    let mut buffer = core::mem::replace(&mut s.buffer, Vec::new());
    read = stream_read_unbuffered(h, s, &mut buffer[pos as usize..(pos + read) as usize], read);
    s.buffer = buffer;

    s.buf_end = s.buf_end.wrapping_add(read as u32);

    read_more_wrap(s, buf_alloc);

    assert!(s.buf_cur.wrapping_sub(s.buf_start) >= buf_old as u32);

    if s.buf_cur < s.buf_end {
        s.eof = 0;
    }

    read != 0
}

/// The part of `stream_read_more` under "May have overwritten old data".
fn read_more_wrap(s: &mut Stream, buf_alloc: i32) {
    if s.buf_end.wrapping_sub(s.buf_start) >= buf_alloc as u32 {
        assert!(s.buf_end >= buf_alloc as u32);

        s.buf_start = s.buf_end.wrapping_sub(buf_alloc as u32);

        assert!(s.buf_start <= s.buf_cur);
        assert!(s.buf_cur <= s.buf_end);

        if s.buf_start >= buf_alloc as u32 {
            s.buf_start = s.buf_start.wrapping_sub(buf_alloc as u32);
            s.buf_cur = s.buf_cur.wrapping_sub(buf_alloc as u32);
            s.buf_end = s.buf_end.wrapping_sub(buf_alloc as u32);
        }
    }
}

/// `stream_read_partial`. `buf` has room for `buf_size` bytes.
///
/// # Panics
///
/// As the C asserts.
pub fn stream_read_partial<H: Host>(
    h: &mut H,
    s: &mut Stream,
    buf: &mut [u8],
    buf_size: i32,
) -> i32 {
    assert!(s.buf_cur <= s.buf_end);
    assert!(buf_size >= 0);
    if s.buf_cur == s.buf_end && buf_size > 0 {
        if buf_size as u32 > s.buffer_mask.wrapping_add(1) / 2 {
            stream_drop_buffers(h, s);
            return stream_read_unbuffered(h, s, buf, buf_size);
        }
        stream_read_more(h, s, 1);
    }
    let res = ring_copy(s, buf, buf_size, s.buf_cur as i32);
    s.buf_cur = s.buf_cur.wrapping_add(res as u32);
    res
}

/// `stream_read_char` of `stream.h`.
pub fn stream_read_char<H: Host>(h: &mut H, s: &mut Stream) -> i32 {
    if s.buf_cur < s.buf_end {
        let c = s.buffer[(s.buf_cur & s.buffer_mask) as usize];
        s.buf_cur = s.buf_cur.wrapping_add(1);
        c as i32
    } else {
        stream_read_char_fallback(h, s)
    }
}

/// `stream_read_char_fallback`.
pub fn stream_read_char_fallback<H: Host>(h: &mut H, s: &mut Stream) -> i32 {
    let mut c = [0_u8; 1];
    if stream_read_partial(h, s, &mut c, 1) != 0 {
        c[0] as i32
    } else {
        STREAM_EOF
    }
}

/// `stream_read`. `mem` has room for `total` bytes.
pub fn stream_read<H: Host>(h: &mut H, s: &mut Stream, mem: &mut [u8], total: i32) -> i32 {
    let mut len = total;
    let mut at: usize = 0;
    let mut eof = false;
    while !eof && len > 0 {
        let read = stream_read_partial(h, s, &mut mem[at..], len);
        if read <= 0 {
            eof = true;
        } else {
            at += read as usize;
            len -= read;
        }
    }
    total - len
}

/// `stream_peek`.
pub fn stream_peek<H: Host>(h: &mut H, s: &mut Stream, forward_size: i32) -> i32 {
    while stream_read_more(h, s, forward_size) {}
    s.buf_end.wrapping_sub(s.buf_cur) as i32
}

/// `stream_read_peek`. `buf` has room for `buf_size` bytes.
pub fn stream_read_peek<H: Host>(h: &mut H, s: &mut Stream, buf: &mut [u8], buf_size: i32) -> i32 {
    stream_peek(h, s, buf_size);
    ring_copy(s, buf, buf_size, s.buf_cur as i32)
}

/// `stream_write_buffer`. `buf` holds `len` bytes.
pub fn stream_write_buffer<H: Host>(h: &mut H, s: &mut Stream, buf: &[u8], len: i32) -> i32 {
    if !has_write_buffer(s) {
        return -1;
    }
    let orig_len = len;
    let mut len = len;
    let mut at: usize = 0;
    let mut failed = false;
    while !failed && len != 0 {
        let w = call_write_buffer(h, s, &buf[at..], len);
        if w <= 0 {
            failed = true;
        } else {
            s.pos += w as i64;
            at += w as usize;
            len -= w;
        }
    }
    if failed { -1 } else { orig_len }
}

/// `stream_skip_read`.
pub fn stream_skip_read<H: Host>(h: &mut H, s: &mut Stream, len: i64) -> bool {
    let mut len = len;
    let mut ok = true;
    while ok && len > 0 {
        let left = s.buf_end.wrapping_sub(s.buf_cur);
        if left == 0 {
            if !stream_read_more(h, s, 1) {
                ok = false;
            }
        } else {
            let skip = if len > left as i64 { left } else { len as u32 };
            s.buf_cur = s.buf_cur.wrapping_add(skip);
            len -= skip as i64;
        }
    }
    ok
}

/// `stream_tell` of `stream.h`.
#[must_use]
pub fn stream_tell(s: &Stream) -> i64 {
    s.pos + s.buf_cur as i64 - s.buf_end as i64
}

/// `stream_drop_buffers`.
pub fn stream_drop_buffers<H: Host>(h: &mut H, s: &mut Stream) {
    s.pos = stream_tell(s);
    s.buf_start = 0;
    s.buf_cur = 0;
    s.buf_end = 0;
    s.eof = 0;
    stream_resize_buffer(h, s, 0, 0);
}

/// `stream_rebase_position`.
pub fn stream_rebase_position<H: Host>(h: &mut H, s: &mut Stream) {
    stream_drop_buffers(h, s);
    s.pos = 0;
}

/// `stream_seek_unbuffered`.
pub fn stream_seek_unbuffered<H: Host>(h: &mut H, s: &mut Stream, newpos: i64) -> bool {
    if newpos != s.pos {
        h.mp_msg(
            &s.log,
            MSGL_V,
            b"stream level seek from %ld to %ld\n",
            &[CArg::Long(s.pos), CArg::Long(newpos)],
        );

        s.total_stream_seeks = s.total_stream_seeks.wrapping_add(1);

        if newpos > s.pos && !s.seekable {
            h.mp_msg(
                &s.log,
                MSGL_ERR,
                b"Cannot seek forward in this stream\n",
                &[],
            );
            return false;
        }
        if newpos < s.pos && !s.seekable {
            h.mp_msg(
                &s.log,
                MSGL_ERR,
                b"Cannot seek backward in linear streams!\n",
                &[],
            );
            return false;
        }
        if call_seek(h, s, newpos) <= 0 {
            let level = if h.mp_cancel_test(&s.cancel) {
                MSGL_V
            } else {
                MSGL_ERR
            };
            let size = stream_get_size(h, s);
            h.mp_msg(
                &s.log,
                level,
                b"Seek failed (to %lld, size %lld)\n",
                &[CArg::Long(newpos), CArg::Long(size)],
            );
            return false;
        }
        stream_drop_buffers(h, s);
        s.pos = newpos;
    }
    true
}

/// `stream_seek`.
///
/// # Panics
///
/// As the C asserts.
pub fn stream_seek<H: Host>(h: &mut H, s: &mut Stream, pos: i64) -> bool {
    h.mp_msg(
        &s.log,
        MSGL_TRACE,
        b"seek request from %ld to %ld\n",
        &[CArg::Long(stream_tell(s)), CArg::Long(pos)],
    );

    s.eof = 0;

    let mut pos = pos;
    if pos < 0 {
        h.mp_msg(
            &s.log,
            MSGL_ERR,
            b"Invalid seek to negative position %lld!\n",
            &[CArg::Long(pos)],
        );
        pos = 0;
    }

    if pos <= s.pos {
        let x = pos - (s.pos - (s.buf_end as i32) as i64);
        if x >= (s.buf_start as i32) as i64 {
            s.buf_cur = x as u32;
            assert!(s.buf_cur >= s.buf_start);
            assert!(s.buf_cur <= s.buf_end);
            return true;
        }
    }

    if s.mode == STREAM_WRITE {
        return s.seekable && call_seek(h, s, pos) != 0;
    }

    if pos >= s.pos
        && ((!s.seekable && s.fast_skip) || pos - s.pos <= s.requested_buffer_size as i64)
    {
        return stream_skip_read(h, s, pos - stream_tell(s));
    }

    stream_seek_unbuffered(h, s, pos)
}

/// `stream_seek_skip`. The C compares the positions as `uint64_t`.
pub fn stream_seek_skip<H: Host>(h: &mut H, s: &mut Stream, pos: i64) -> bool {
    let cur_pos = stream_tell(s) as u64;

    if cur_pos == pos as u64 {
        return true;
    }

    if !s.seekable && pos as u64 > cur_pos {
        stream_skip_read(h, s, (pos as u64).wrapping_sub(cur_pos) as i64)
    } else {
        stream_seek(h, s, pos)
    }
}

/// `stream_control`.
pub fn stream_control<H: Host>(h: &mut H, s: &mut Stream, cmd: i32, arg: &mut ControlArg) -> i32 {
    if has_control(s) {
        call_control(h, s, cmd, arg)
    } else {
        STREAM_UNSUPPORTED
    }
}

/// `stream_get_size`.
pub fn stream_get_size<H: Host>(h: &mut H, s: &mut Stream) -> i64 {
    match s.get_size {
        GetSizeFn::Null => -1,
        _ => call_get_size(h, s),
    }
}

/// `free_stream`.
pub fn free_stream<H: Host>(h: &mut H, s: Option<Stream>) {
    match s {
        None => {}
        Some(mut s) => {
            stream_close(h, &mut s);
            h.talloc_free(s);
        }
    }
}

/// The call of `close` in `free_stream`, for a stream that another stream
/// owns: the owner calls this where the C calls `free_stream`, and the
/// `talloc_free` of the owner frees the stream afterwards.
pub fn stream_close<H: Host>(h: &mut H, s: &mut Stream) {
    match s.close {
        CloseFn::Null => {}
        _ => call_close(h, s),
    }
}

/// `bom`.
static BOM: [[u8; 3]; 3] = [[0xEF, 0xBB, 0xBF], [0xFF, 0xFE, 0], [0xFE, 0xFF, 0]];

/// `stream_skip_bom`.
pub fn stream_skip_bom<H: Host>(h: &mut H, s: &mut Stream) -> i32 {
    let mut buf = [0_u8; 4];
    let len = stream_read_peek(h, s, &mut buf, 4);
    let data = &buf[..len as usize];
    let mut n: i32 = 0;
    let mut found: i32 = -1;
    while found < 0 && n < 3 {
        if bstr_startswith0(data, &BOM[n as usize]) {
            found = n;
        } else {
            n += 1;
        }
    }
    if found >= 0 {
        let skip = strlen(&BOM[found as usize]) as i64;
        stream_seek_skip(h, s, stream_tell(s) + skip);
    }
    found
}

/// `stream_read_complete`: `None` where the C returns the NULL string.
///
/// # Panics
///
/// As the C aborts: if `max_size` is negative or above
/// [`STREAM_MAX_READ_SIZE`].
pub fn stream_read_complete<H: Host>(h: &mut H, s: &mut Stream, max_size: i32) -> Option<Vec<u8>> {
    assert!(max_size >= 0 && max_size <= STREAM_MAX_READ_SIZE);
    if s.is_directory {
        return None;
    }

    let size = stream_get_size(h, s) - stream_tell(s);
    if size > max_size as i64 && !s.allow_partial_read {
        return None;
    }
    let mut bufsize = read_complete_bufsize(s, size, max_size);
    let mut total_read: i32 = 0;
    let mut buf: Vec<u8> = Vec::new();
    let mut state = 0;
    while state == 0 {
        buf.resize(bufsize as usize, 0);
        let readsize = stream_read(h, s, &mut buf[total_read as usize..], bufsize - total_read);
        total_read += readsize;
        state = read_complete_state(s.allow_partial_read, total_read, bufsize, max_size);
        if state == 0 {
            bufsize = min_int(bufsize + (bufsize >> 1), max_size + 1);
        }
    }
    if state == 3 {
        return None;
    }
    if state == 1 {
        total_read = max_size;
    }
    buf.resize(total_read as usize, 0);
    Some(buf)
}

/// How a round of the loop of `stream_read_complete` ends: 0 to go on with
/// a larger buffer, 1 for the `break` that cuts the result to `max_size`,
/// 2 for the `break` at the end of the data, 3 for the `return` of the
/// NULL string.
fn read_complete_state(
    allow_partial_read: bool,
    total_read: i32,
    bufsize: i32,
    max_size: i32,
) -> i32 {
    if total_read >= max_size && allow_partial_read {
        return 1;
    }
    if total_read < bufsize {
        return 2;
    }
    if bufsize > max_size {
        return 3;
    }
    0
}

/// `MPMIN` of two `int`s.
pub(crate) fn min_int(a: i32, b: i32) -> i32 {
    if a > b { b } else { a }
}

/// The first `bufsize` of `stream_read_complete`: the size left with the
/// padding byte, or 1000 if it is unknown, and at most `max_size` with the
/// padding if a partial read is allowed.
fn read_complete_bufsize(s: &Stream, size: i64, max_size: i32) -> i32 {
    let padding: i32 = 1;
    let bufsize = if size > 0 {
        (size + padding as i64) as i32
    } else {
        1000
    };
    if s.allow_partial_read {
        return min_int(bufsize, max_size + padding);
    }
    bufsize
}

/// `stream_read_file`.
#[must_use]
pub fn stream_read_file<H: Host>(
    h: &mut H,
    filename: &[u8],
    g: &MpvGlobal,
    max_size: i32,
) -> Option<Vec<u8>> {
    stream_read_file2(h, filename, STREAM_READ_FILE_FLAGS_DEFAULT, g, max_size)
}

/// `stream_read_file2`.
#[must_use]
pub fn stream_read_file2<H: Host>(
    h: &mut H,
    filename: &[u8],
    flags: i32,
    g: &MpvGlobal,
    max_size: i32,
) -> Option<Vec<u8>> {
    let mut res = None;
    let s = stream_create(h, filename, flags, &cancel_null(), g);
    match s {
        Some(mut s) => {
            if s.is_directory {
                h.mp_msg(
                    &s.log,
                    MSGL_ERR,
                    b"Failed to open %s (not a file).\n",
                    &[CArg::Str(Some(filename))],
                );
            } else {
                res = stream_read_complete(h, &mut s, max_size);
            }
            free_stream(h, Some(s));
        }
        None => {}
    }
    res
}

/// `stream_get_proto_list`. The list has no NULL at its end.
#[must_use]
pub fn stream_get_proto_list<H: Host>(h: &mut H, safe_only: bool) -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    let infos = stream_list();
    let mut i = 0;
    while i < infos.len() {
        let stream_info = stream_info(&infos[i]);
        if !(safe_only && stream_info.stream_origin & STREAM_ORIGIN_UNSAFE != 0) {
            proto_list_append(h, &mut list, &stream_info);
        }
        i += 1;
    }
    list
}

/// The inner loop of `stream_get_proto_list`.
fn proto_list_append<H: Host>(h: &mut H, list: &mut Vec<Vec<u8>>, stream_info: &StreamInfo) {
    match info_protocols(h, stream_info) {
        Some(protocols) => {
            let mut j = 0;
            while j < protocols.len() {
                if cstr_at(&protocols[j], 0) != 0 {
                    list.push(protocols[j].clone());
                }
                j += 1;
            }
        }
        None => {}
    }
}

/// The loop of `stream_print_proto_list`: prints each protocol and returns
/// the count.
fn print_protos<H: Host>(h: &mut H, log: &MpLog, list: &[Vec<u8>]) -> i32 {
    let mut count: i32 = 0;
    let mut i = 0;
    while i < list.len() {
        h.mp_msg(log, MSGL_INFO, b" %s://\n", &[CArg::Str(Some(&list[i]))]);
        count += 1;
        i += 1;
    }
    count
}

/// `stream_print_proto_list`.
pub fn stream_print_proto_list<H: Host>(h: &mut H, log: &MpLog) {
    h.mp_msg(log, MSGL_INFO, b"Protocols:\n\n", &[]);
    let list = stream_get_proto_list(h, false);
    let count = print_protos(h, log, &list);
    h.mp_msg(
        log,
        MSGL_INFO,
        b"\nTotal: %d protocols\n",
        &[CArg::Int(count)],
    );
}
/// `stream_has_proto`.
#[must_use]
pub fn stream_has_proto<H: Host>(h: &mut H, proto: &[u8]) -> bool {
    let infos = stream_list();
    let mut i = 0;
    let mut matched = false;
    while !matched && i < infos.len() {
        let stream_info = stream_info(&infos[i]);
        matched = has_proto_in(h, &stream_info, proto);
        i += 1;
    }
    matched
}

/// The inner loop of `stream_has_proto`.
fn has_proto_in<H: Host>(h: &mut H, stream_info: &StreamInfo, proto: &[u8]) -> bool {
    let mut matched = false;
    match info_protocols(h, stream_info) {
        Some(protocols) => {
            let mut j = 0;
            while !matched && j < protocols.len() {
                if strcmp(&protocols[j], proto) == 0 {
                    matched = true;
                }
                j += 1;
            }
        }
        None => {}
    }
    matched
}
