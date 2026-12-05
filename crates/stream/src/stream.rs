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

use crate::backend::{
    CloseFn, ControlArg, ControlFn, FillBufferFn, GetProtocolsFn, GetSizeFn, Open2Fn, Priv, SeekFn,
    SpecialArg, StreamInfo, StreamInfoRef, WriteBufferFn, call_close, call_control,
    call_fill_buffer, call_get_protocols, call_get_size, call_open, call_open2, call_seek,
    call_write_buffer, stream_info, stream_info_ref_copy,
};
use crate::cancel::{Cancel, cancel_null, cancel_share, mp_cancel_test};
use crate::global::{MpvGlobal, get_access_references, get_stream_opts, global_log, global_share};
use crate::msg::{
    MSGL_DEBUG, MSGL_ERR, MSGL_INFO, MSGL_TRACE, MSGL_V, MSGL_WARN, MpLog, mp_log_new, mp_msg,
    mp_msg_set_max_level, mp_null_log,
};

/// `STREAM_BUFFER_SIZE`.
pub const STREAM_BUFFER_SIZE: i32 = 2048;
/// `STREAM_MAX_READ_SIZE`.
pub const STREAM_MAX_READ_SIZE: i32 = i32::MAX - 1;

/// `STREAM_READ`.
pub const STREAM_READ: i32 = 0;
/// `STREAM_WRITE`.
pub const STREAM_WRITE: i32 = 1 << 0;
/// `STREAM_SILENT`.
pub const STREAM_SILENT: i32 = 1 << 1;
/// `STREAM_ORIGIN_DIRECT`.
pub const STREAM_ORIGIN_DIRECT: i32 = 1 << 2;
/// `STREAM_ORIGIN_FS`.
pub const STREAM_ORIGIN_FS: i32 = 2 << 2;
/// `STREAM_ORIGIN_NET`.
pub const STREAM_ORIGIN_NET: i32 = 3 << 2;
/// `STREAM_ORIGIN_UNSAFE`.
pub const STREAM_ORIGIN_UNSAFE: i32 = 4 << 2;
/// `STREAM_ORIGIN_MASK`.
pub const STREAM_ORIGIN_MASK: i32 = 7 << 2;
/// `STREAM_LOCAL_FS_ONLY`.
pub const STREAM_LOCAL_FS_ONLY: i32 = 1 << 5;
/// `STREAM_LESS_NOISE`.
pub const STREAM_LESS_NOISE: i32 = 1 << 6;
/// `STREAM_ALLOW_PARTIAL_READ`.
pub const STREAM_ALLOW_PARTIAL_READ: i32 = 1 << 7;
/// `STREAM_READ_FILE_FLAGS_DEFAULT`.
pub const STREAM_READ_FILE_FLAGS_DEFAULT: i32 =
    STREAM_ORIGIN_DIRECT | STREAM_READ | STREAM_LOCAL_FS_ONLY | STREAM_LESS_NOISE;

/// `STREAM_UNSAFE`.
pub const STREAM_UNSAFE: i32 = -3;
/// `STREAM_NO_MATCH`.
pub const STREAM_NO_MATCH: i32 = -2;
/// `STREAM_UNSUPPORTED`.
pub const STREAM_UNSUPPORTED: i32 = -1;
/// `STREAM_ERROR`.
pub const STREAM_ERROR: i32 = 0;
/// `STREAM_OK`.
pub const STREAM_OK: i32 = 1;
/// `STREAM_EOF`.
pub const STREAM_EOF: i32 = -256;

/// `STREAM_MIN_BUFFER_SIZE`.
pub const STREAM_MIN_BUFFER_SIZE: i32 = STREAM_BUFFER_SIZE * 2;
/// `STREAM_MAX_BUFFER_SIZE`.
pub const STREAM_MAX_BUFFER_SIZE: i32 = 512 * 1024 * 1024;

/// `struct stream_opts`, the option group `stream_conf`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, Copy, PartialEq, Eq))]
pub struct StreamOpts {
    /// `--stream-buffer-size`.
    pub buffer_size: i64,
    /// `--load-unsafe-playlists`.
    pub load_unsafe_playlists: bool,
}

/// The `defaults` of `stream_conf`.
#[must_use]
pub fn stream_opts_default() -> StreamOpts {
    StreamOpts {
        buffer_size: 128 * 1024,
        load_unsafe_playlists: false,
    }
}

/// `struct stream`.
///
/// A `char *` that may be NULL is an `Option`; `url` and `path` are set
/// when the stream is created. The bit-fields are `bool`s. `buffer` is
/// empty where the C pointer is NULL, and otherwise `buffer_mask + 1` bytes
/// long.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct Stream {
    /// `info`.
    pub info: StreamInfoRef,

    /// `fill_buffer`.
    pub fill_buffer: FillBufferFn,
    /// `write_buffer`.
    pub write_buffer: WriteBufferFn,
    /// `seek`.
    pub seek: SeekFn,
    /// `get_size`.
    pub get_size: GetSizeFn,
    /// `control`.
    pub control: ControlFn,
    /// `close`.
    pub close: CloseFn,

    /// `pos`.
    pub pos: i64,
    /// `eof`.
    pub eof: i32,
    /// `mode`.
    pub mode: i32,
    /// `stream_origin`.
    pub stream_origin: i32,
    /// `priv`.
    pub priv_: Priv,
    /// `url`.
    pub url: Vec<u8>,
    /// `path`.
    pub path: Vec<u8>,
    /// `effective_url`.
    pub effective_url: Option<Vec<u8>>,
    /// `mime_type`.
    pub mime_type: Option<Vec<u8>>,
    /// `server_filename`.
    pub server_filename: Option<Vec<u8>>,
    /// `demuxer`.
    pub demuxer: Option<Vec<u8>>,
    /// `lavf_type`.
    pub lavf_type: Option<Vec<u8>>,
    /// `streaming`.
    pub streaming: bool,
    /// `seekable`.
    pub seekable: bool,
    /// `fast_skip`.
    pub fast_skip: bool,
    /// `is_network`.
    pub is_network: bool,
    /// `is_local_fs`.
    pub is_local_fs: bool,
    /// `is_directory`.
    pub is_directory: bool,
    /// `is_regular`.
    pub is_regular: bool,
    /// `access_references`.
    pub access_references: bool,
    /// `allow_partial_read`.
    pub allow_partial_read: bool,
    /// `autoprobed`.
    pub autoprobed: bool,
    /// `log`.
    pub log: MpLog,
    /// `global`.
    pub global: MpvGlobal,

    /// `cancel`.
    pub cancel: Cancel,

    /// `total_unbuffered_read_bytes`.
    pub total_unbuffered_read_bytes: u64,
    /// `total_stream_seeks`.
    pub total_stream_seeks: u64,

    /// `requested_buffer_size`.
    pub requested_buffer_size: i32,

    /// `buf_start`.
    pub buf_start: u32,
    /// `buf_cur`.
    pub buf_cur: u32,
    /// `buf_end`.
    pub buf_end: u32,

    /// `buffer_mask`.
    pub buffer_mask: u32,
    /// `buffer`.
    pub buffer: Vec<u8>,
}

/// `struct stream_open_args`.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct StreamOpenArgs {
    /// `global`.
    pub global: MpvGlobal,
    /// `cancel`.
    pub cancel: Cancel,
    /// `url`: a C string.
    pub url: Vec<u8>,
    /// `flags`.
    pub flags: i32,
    /// `sinfo`: `None` for NULL.
    pub sinfo: Option<StreamInfoRef>,
    /// `special_arg`.
    pub special_arg: SpecialArg,
}

/// `stream_list`, with the entries whose backend is ported, in the C's
/// order. `stream_info_mpv`, `stream_info_avdevice`, `stream_info_mf`,
/// `stream_info_edl`, `stream_info_file`, `stream_info_aes_ctr`,
/// `stream_info_fd`, `stream_info_ffmpeg`, `stream_info_ffmpeg_unsafe` and
/// `stream_info_env` are missing until their files are.
#[must_use]
pub fn stream_list() -> Vec<StreamInfoRef> {
    let mut list = Vec::new();
    list.push(StreamInfoRef::Memory);
    list.push(StreamInfoRef::Null);
    list.push(StreamInfoRef::Slicing);
    list.push(StreamInfoRef::Cb);
    list
}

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

/// `mp_url_unescape_inplace`. `url` holds a C string; the result is the C
/// string it holds afterwards, and bytes after its new end are unchanged.
/// The terminator the C copies is written only if the slice has one.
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
                i += 3;
            } else {
                o = url_put(url, o, cstr_at(url, i as usize));
                o = url_put(url, o, cstr_at(url, (i + 1) as usize));
                o = url_put(url, o, cstr_at(url, (i + 2) as usize));
                i += 3;
            }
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
pub fn stream_resize_buffer(s: &mut Stream, keep: i32, new: i32) -> bool {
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

    mp_msg(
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

/// The protocol list `stream_create_instance` and the protocol functions
/// walk: what `get_protocols` returns if it is set and returns a list, and
/// `protocols` otherwise.
fn info_protocols(sinfo: &StreamInfo) -> Option<Vec<Vec<u8>>> {
    let get_protocols = if has_get_protocols(sinfo) {
        call_get_protocols(&sinfo.get_protocols)
    } else {
        None
    };
    match get_protocols {
        Some(list) => Some(list),
        None => clone_protocols(&sinfo.protocols),
    }
}

/// `sinfo->get_protocols != NULL`.
fn has_get_protocols(sinfo: &StreamInfo) -> bool {
    match sinfo.get_protocols {
        GetProtocolsFn::Null => false,
    }
}

/// `s->seek != NULL`.
fn has_seek(s: &Stream) -> bool {
    match s.seek {
        SeekFn::Null => false,
        _ => true,
    }
}

/// `s->write_buffer != NULL`.
fn has_write_buffer(s: &Stream) -> bool {
    match s.write_buffer {
        WriteBufferFn::Null => false,
    }
}

/// `s->control != NULL`.
fn has_control(s: &Stream) -> bool {
    match s.control {
        ControlFn::Null => false,
    }
}

/// A copy of a protocol list.
fn clone_protocols(protocols: &Option<Vec<Vec<u8>>>) -> Option<Vec<Vec<u8>>> {
    match protocols {
        Some(list) => {
            let mut copy = Vec::new();
            let mut n = 0;
            while n < list.len() {
                copy.push(list[n].to_vec());
                n += 1;
            }
            Some(copy)
        }
        None => None,
    }
}

/// The first part of `stream_create_instance`: the offset of the path in
/// `url`, or `None` where the C returns `STREAM_NO_MATCH`.
fn instance_path(sinfo: &StreamInfo, url: &[u8], flags: i32) -> Option<usize> {
    let mut path = Some(0);

    if flags & STREAM_LOCAL_FS_ONLY != 0 {
        if !sinfo.local_fs {
            return None;
        }
    } else {
        match info_protocols(sinfo) {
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
fn instance_new(
    sinfo_ref: &StreamInfoRef,
    sinfo: &StreamInfo,
    args: &StreamOpenArgs,
    path: usize,
    opts: &StreamOpts,
) -> Stream {
    let url = cstr(&args.url);
    let flags = args.flags;
    let log = if flags & STREAM_SILENT != 0 {
        mp_null_log()
    } else {
        mp_log_new(&global_log(&args.global), &sinfo.name)
    };
    let mut s = Stream {
        info: stream_info_ref_copy(sinfo_ref),
        fill_buffer: FillBufferFn::Null,
        write_buffer: WriteBufferFn::Null,
        seek: SeekFn::Null,
        get_size: GetSizeFn::Null,
        control: ControlFn::Null,
        close: CloseFn::Null,
        pos: 0,
        eof: 0,
        mode: flags & (STREAM_READ | STREAM_WRITE),
        stream_origin: 0,
        priv_: Priv::Null,
        url: url.to_vec(),
        path: url[path..].to_vec(),
        effective_url: None,
        mime_type: None,
        server_filename: None,
        demuxer: None,
        lavf_type: None,
        streaming: false,
        seekable: false,
        fast_skip: false,
        is_network: false,
        is_local_fs: false,
        is_directory: false,
        is_regular: false,
        access_references: false,
        allow_partial_read: flags & STREAM_ALLOW_PARTIAL_READ != 0,
        autoprobed: args.sinfo.is_none(),
        log,
        global: global_share(&args.global),
        cancel: cancel_share(&args.cancel),
        total_unbuffered_read_bytes: 0,
        total_stream_seeks: 0,
        requested_buffer_size: opts.buffer_size as i32,
        buf_start: 0,
        buf_cur: 0,
        buf_end: 0,
        buffer_mask: 0,
        buffer: Vec::new(),
    };

    if flags & STREAM_LESS_NOISE != 0 {
        mp_msg_set_max_level(&mut s.log, MSGL_WARN);
    }

    s.access_references = get_access_references(&s.global);
    s
}

/// The checks of `stream_create_instance` between the creation of the
/// stream and the call of its `open`: `STREAM_OK` if it may be opened, and
/// otherwise what the C returns.
fn instance_check(s: &mut Stream, sinfo: &StreamInfo, flags: i32, opts: &StreamOpts) -> i32 {
    mp_msg(&s.log, MSGL_V, b"Opening %s\n", &[CArg::Str(Some(&s.url))]);

    if s.url.len() > (i32::MAX / 8) as usize {
        mp_msg(&s.log, MSGL_ERR, b"URL too large.\n", &[]);
        return STREAM_ERROR;
    }

    if s.mode & STREAM_WRITE != 0 && !sinfo.can_write {
        mp_msg(&s.log, MSGL_DEBUG, b"No write access implemented.\n", &[]);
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
fn instance_open(s: &mut Stream, sinfo: &StreamInfo, args: &mut StreamOpenArgs) -> i32 {
    let mut r = STREAM_UNSUPPORTED;
    match sinfo.open2 {
        Open2Fn::Null => match args.special_arg {
            SpecialArg::Null => r = call_open(&sinfo.open, s),
            _ => {}
        },
        _ => r = call_open2(&sinfo.open2, s, args),
    }
    r
}

/// `stream_create_instance`: the result and `*ret`.
///
/// # Panics
///
/// As the C asserts: if the backend left `seekable` and `seek` in
/// disagreement.
pub fn stream_create_instance(
    sinfo: &StreamInfoRef,
    args: &mut StreamOpenArgs,
) -> (i32, Option<Stream>) {
    let sinfo_ref = sinfo;
    let sinfo = stream_info(sinfo_ref);
    let flags = args.flags;

    let path = match instance_path(&sinfo, &args.url, flags) {
        Some(path) => path,
        None => return (STREAM_NO_MATCH, None),
    };

    let opts = get_stream_opts(&args.global);
    let mut s = instance_new(sinfo_ref, &sinfo, args, path, &opts);

    let check = instance_check(&mut s, &sinfo, flags, &opts);
    if check != STREAM_OK {
        return (check, None);
    }

    let r = instance_open(&mut s, &sinfo, args);
    if r != STREAM_OK {
        return (r, None);
    }

    if !stream_resize_buffer(&mut s, 0, 0) {
        free_stream(Some(s));
        return (STREAM_ERROR, None);
    }

    assert!(s.seekable == has_seek(&s));

    match &s.mime_type {
        Some(mime_type) => mp_msg(
            &s.log,
            MSGL_V,
            b"Mime-type: '%s'\n",
            &[CArg::Str(Some(mime_type))],
        ),
        None => {}
    }
    match &s.server_filename {
        Some(server_filename) => mp_msg(
            &s.log,
            MSGL_V,
            b"Server filename: '%s'\n",
            &[CArg::Str(Some(server_filename))],
        ),
        None => {}
    }

    mp_msg(&s.log, MSGL_DEBUG, b"Stream opened successfully.\n", &[]);

    (STREAM_OK, Some(s))
}

/// The loop of `stream_create_with_args` over `stream_list`.
fn create_autoprobe(args: &mut StreamOpenArgs) -> (i32, Option<Stream>) {
    let list = stream_list();
    let mut r = STREAM_NO_MATCH;
    let mut ret = None;
    let mut i = 0;
    let mut done = false;
    while !done && i < list.len() {
        let (r1, ret1) = stream_create_instance(&list[i], args);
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
pub fn stream_create_with_args(args: &mut StreamOpenArgs) -> (i32, Option<Stream>) {
    let (r, ret) = match &args.sinfo {
        Some(sinfo) => {
            let sinfo = stream_info_ref_copy(sinfo);
            stream_create_instance(&sinfo, args)
        }
        None => create_autoprobe(args),
    };

    if ret.is_none() && args.flags & STREAM_SILENT == 0 && !mp_cancel_test(&args.cancel) {
        let log = mp_log_new(&global_log(&args.global), b"!stream");

        if r == STREAM_UNSAFE {
            mp_msg(
                &log,
                MSGL_ERR,
                b"\nRefusing to load potentially unsafe URL from a playlist.\n\
                  Use the --load-unsafe-playlists option to load it anyway.\n\n",
                &[],
            );
        } else if r == STREAM_NO_MATCH || r == STREAM_UNSUPPORTED {
            mp_msg(
                &log,
                MSGL_ERR,
                b"No protocol handler found to open URL %s\n",
                &[CArg::Str(Some(&args.url))],
            );
            mp_msg(
                &log,
                MSGL_ERR,
                b"The protocol is either unsupported, or was disabled at compile-time.\n",
                &[],
            );
        } else {
            mp_msg(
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
pub fn stream_create(url: &[u8], flags: i32, c: &Cancel, g: &MpvGlobal) -> Option<Stream> {
    let mut args = StreamOpenArgs {
        global: global_share(g),
        cancel: cancel_share(c),
        url: cstr(url).to_vec(),
        flags,
        sinfo: None,
        special_arg: SpecialArg::Null,
    };
    let (_, s) = stream_create_with_args(&mut args);
    s
}

/// `open_output_stream`.
#[must_use]
pub fn open_output_stream(filename: &[u8], g: &MpvGlobal) -> Option<Stream> {
    let s = stream_create(
        filename,
        STREAM_ORIGIN_DIRECT | STREAM_WRITE,
        &cancel_null(),
        g,
    );
    match s {
        Some(s) => {
            if s.is_directory {
                free_stream(Some(s));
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
pub fn stream_read_unbuffered(s: &mut Stream, buf: &mut [u8], len: i32) -> i32 {
    assert!(len >= 0);
    if len <= 0 {
        return 0;
    }

    let mut res = 0;
    let has_fill_buffer = match s.fill_buffer {
        FillBufferFn::Null => false,
        _ => true,
    };
    if has_fill_buffer && !mp_cancel_test(&s.cancel) {
        res = call_fill_buffer(s, buf, len);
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
pub fn stream_read_more(s: &mut Stream, forward: i32) -> bool {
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

    if !stream_resize_buffer(s, buf_old + forward_avail, new_size) {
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
    read = stream_read_unbuffered(s, &mut buffer[pos as usize..(pos + read) as usize], read);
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
pub fn stream_read_partial(s: &mut Stream, buf: &mut [u8], buf_size: i32) -> i32 {
    assert!(s.buf_cur <= s.buf_end);
    assert!(buf_size >= 0);
    if s.buf_cur == s.buf_end && buf_size > 0 {
        if buf_size as u32 > s.buffer_mask.wrapping_add(1) / 2 {
            stream_drop_buffers(s);
            return stream_read_unbuffered(s, buf, buf_size);
        }
        stream_read_more(s, 1);
    }
    let res = ring_copy(s, buf, buf_size, s.buf_cur as i32);
    s.buf_cur = s.buf_cur.wrapping_add(res as u32);
    res
}

/// `stream_read_char` of `stream.h`.
pub fn stream_read_char(s: &mut Stream) -> i32 {
    if s.buf_cur < s.buf_end {
        let c = s.buffer[(s.buf_cur & s.buffer_mask) as usize];
        s.buf_cur = s.buf_cur.wrapping_add(1);
        c as i32
    } else {
        stream_read_char_fallback(s)
    }
}

/// `stream_read_char_fallback`.
pub fn stream_read_char_fallback(s: &mut Stream) -> i32 {
    let mut c = [0_u8; 1];
    if stream_read_partial(s, &mut c, 1) != 0 {
        c[0] as i32
    } else {
        STREAM_EOF
    }
}

/// `stream_read`. `mem` has room for `total` bytes.
pub fn stream_read(s: &mut Stream, mem: &mut [u8], total: i32) -> i32 {
    let mut len = total;
    let mut at: usize = 0;
    let mut eof = false;
    while !eof && len > 0 {
        let read = stream_read_partial(s, &mut mem[at..], len);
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
pub fn stream_peek(s: &mut Stream, forward_size: i32) -> i32 {
    while stream_read_more(s, forward_size) {}
    s.buf_end.wrapping_sub(s.buf_cur) as i32
}

/// `stream_read_peek`. `buf` has room for `buf_size` bytes.
pub fn stream_read_peek(s: &mut Stream, buf: &mut [u8], buf_size: i32) -> i32 {
    stream_peek(s, buf_size);
    ring_copy(s, buf, buf_size, s.buf_cur as i32)
}

/// `stream_write_buffer`. `buf` holds `len` bytes.
pub fn stream_write_buffer(s: &mut Stream, buf: &[u8], len: i32) -> i32 {
    if !has_write_buffer(s) {
        return -1;
    }
    let orig_len = len;
    let mut len = len;
    let mut at: usize = 0;
    let mut failed = false;
    while !failed && len != 0 {
        let w = call_write_buffer(s, &buf[at..], len);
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
pub fn stream_skip_read(s: &mut Stream, len: i64) -> bool {
    let mut len = len;
    let mut ok = true;
    while ok && len > 0 {
        let left = s.buf_end.wrapping_sub(s.buf_cur);
        if left == 0 {
            if !stream_read_more(s, 1) {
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
pub fn stream_drop_buffers(s: &mut Stream) {
    s.pos = stream_tell(s);
    s.buf_start = 0;
    s.buf_cur = 0;
    s.buf_end = 0;
    s.eof = 0;
    stream_resize_buffer(s, 0, 0);
}

/// `stream_rebase_position`.
pub fn stream_rebase_position(s: &mut Stream) {
    stream_drop_buffers(s);
    s.pos = 0;
}

/// `stream_seek_unbuffered`.
pub fn stream_seek_unbuffered(s: &mut Stream, newpos: i64) -> bool {
    if newpos != s.pos {
        mp_msg(
            &s.log,
            MSGL_V,
            b"stream level seek from %ld to %ld\n",
            &[CArg::Long(s.pos), CArg::Long(newpos)],
        );

        s.total_stream_seeks = s.total_stream_seeks.wrapping_add(1);

        if newpos > s.pos && !s.seekable {
            mp_msg(
                &s.log,
                MSGL_ERR,
                b"Cannot seek forward in this stream\n",
                &[],
            );
            return false;
        }
        if newpos < s.pos && !s.seekable {
            mp_msg(
                &s.log,
                MSGL_ERR,
                b"Cannot seek backward in linear streams!\n",
                &[],
            );
            return false;
        }
        if call_seek(s, newpos) <= 0 {
            let level = if mp_cancel_test(&s.cancel) {
                MSGL_V
            } else {
                MSGL_ERR
            };
            let size = stream_get_size(s);
            mp_msg(
                &s.log,
                level,
                b"Seek failed (to %lld, size %lld)\n",
                &[CArg::Long(newpos), CArg::Long(size)],
            );
            return false;
        }
        stream_drop_buffers(s);
        s.pos = newpos;
    }
    true
}

/// `stream_seek`.
///
/// # Panics
///
/// As the C asserts.
pub fn stream_seek(s: &mut Stream, pos: i64) -> bool {
    mp_msg(
        &s.log,
        MSGL_TRACE,
        b"seek request from %ld to %ld\n",
        &[CArg::Long(stream_tell(s)), CArg::Long(pos)],
    );

    s.eof = 0;

    let mut pos = pos;
    if pos < 0 {
        mp_msg(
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
        return s.seekable && call_seek(s, pos) != 0;
    }

    if pos >= s.pos
        && ((!s.seekable && s.fast_skip) || pos - s.pos <= s.requested_buffer_size as i64)
    {
        return stream_skip_read(s, pos - stream_tell(s));
    }

    stream_seek_unbuffered(s, pos)
}

/// `stream_seek_skip`. The C compares the positions as `uint64_t`.
pub fn stream_seek_skip(s: &mut Stream, pos: i64) -> bool {
    let cur_pos = stream_tell(s) as u64;

    if cur_pos == pos as u64 {
        return true;
    }

    if !s.seekable && pos as u64 > cur_pos {
        stream_skip_read(s, (pos as u64).wrapping_sub(cur_pos) as i64)
    } else {
        stream_seek(s, pos)
    }
}

/// `stream_control`.
pub fn stream_control(s: &mut Stream, cmd: i32, arg: &mut ControlArg) -> i32 {
    if has_control(s) {
        call_control(s, cmd, arg)
    } else {
        STREAM_UNSUPPORTED
    }
}

/// `stream_get_size`.
pub fn stream_get_size(s: &mut Stream) -> i64 {
    match s.get_size {
        GetSizeFn::Null => -1,
        _ => call_get_size(s),
    }
}

/// `free_stream`. The stream's memory is freed when the value is dropped.
pub fn free_stream(s: Option<Stream>) {
    match s {
        None => {}
        Some(mut s) => stream_close(&mut s),
    }
}

/// The call of `close` in `free_stream`, for a stream that another stream
/// owns: the owner calls this where the C calls `free_stream`, and drops
/// the stream afterwards.
pub fn stream_close(s: &mut Stream) {
    match s.close {
        CloseFn::Null => {}
        _ => call_close(s),
    }
}

/// `bom`.
static BOM: [[u8; 3]; 3] = [[0xEF, 0xBB, 0xBF], [0xFF, 0xFE, 0], [0xFE, 0xFF, 0]];

/// `stream_skip_bom`.
pub fn stream_skip_bom(s: &mut Stream) -> i32 {
    let mut buf = [0_u8; 4];
    let len = stream_read_peek(s, &mut buf, 4);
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
        stream_seek_skip(s, stream_tell(s) + skip);
    }
    found
}

/// `stream_read_complete`: `None` where the C returns the NULL string.
///
/// # Panics
///
/// As the C aborts: if `max_size` is negative or above
/// [`STREAM_MAX_READ_SIZE`].
pub fn stream_read_complete(s: &mut Stream, max_size: i32) -> Option<Vec<u8>> {
    assert!(max_size >= 0 && max_size <= STREAM_MAX_READ_SIZE);
    if s.is_directory {
        return None;
    }

    let mut bufsize: i32;
    let mut total_read: i32 = 0;
    let padding: i32 = 1;
    let mut buf: Vec<u8> = Vec::new();
    let size = stream_get_size(s) - stream_tell(s);
    if size > max_size as i64 && !s.allow_partial_read {
        return None;
    }
    if size > 0 {
        bufsize = (size + padding as i64) as i32;
    } else {
        bufsize = 1000;
    }
    if s.allow_partial_read && bufsize > max_size + padding {
        bufsize = max_size + padding;
    }
    let mut done = false;
    let mut failed = false;
    while !done {
        buf.resize(bufsize as usize, 0);
        let readsize = stream_read(s, &mut buf[total_read as usize..], bufsize - total_read);
        total_read += readsize;
        if total_read >= max_size && s.allow_partial_read {
            total_read = max_size;
            done = true;
        } else if total_read < bufsize {
            done = true;
        } else if bufsize > max_size {
            failed = true;
            done = true;
        } else {
            let grown = bufsize + (bufsize >> 1);
            bufsize = if grown > max_size + padding {
                max_size + padding
            } else {
                grown
            };
        }
    }
    if failed {
        return None;
    }
    buf.resize(total_read as usize, 0);
    Some(buf)
}

/// `stream_read_file`.
#[must_use]
pub fn stream_read_file(filename: &[u8], g: &MpvGlobal, max_size: i32) -> Option<Vec<u8>> {
    stream_read_file2(filename, STREAM_READ_FILE_FLAGS_DEFAULT, g, max_size)
}

/// `stream_read_file2`.
#[must_use]
pub fn stream_read_file2(
    filename: &[u8],
    flags: i32,
    g: &MpvGlobal,
    max_size: i32,
) -> Option<Vec<u8>> {
    let mut res = None;
    let s = stream_create(filename, flags, &cancel_null(), g);
    match s {
        Some(mut s) => {
            if s.is_directory {
                mp_msg(
                    &s.log,
                    MSGL_ERR,
                    b"Failed to open %s (not a file).\n",
                    &[CArg::Str(Some(filename))],
                );
            } else {
                res = stream_read_complete(&mut s, max_size);
            }
            free_stream(Some(s));
        }
        None => {}
    }
    res
}

/// `stream_get_proto_list`. The list has no NULL at its end.
#[must_use]
pub fn stream_get_proto_list(safe_only: bool) -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    let infos = stream_list();
    let mut i = 0;
    while i < infos.len() {
        let stream_info = stream_info(&infos[i]);
        if !(safe_only && stream_info.stream_origin & STREAM_ORIGIN_UNSAFE != 0) {
            proto_list_append(&mut list, &stream_info);
        }
        i += 1;
    }
    list
}

/// The inner loop of `stream_get_proto_list`.
fn proto_list_append(list: &mut Vec<Vec<u8>>, stream_info: &StreamInfo) {
    match info_protocols(stream_info) {
        Some(protocols) => {
            let mut j = 0;
            while j < protocols.len() {
                if cstr_at(&protocols[j], 0) != 0 {
                    list.push(protocols[j].to_vec());
                }
                j += 1;
            }
        }
        None => {}
    }
}

/// The loop of `stream_print_proto_list`: prints each protocol and returns
/// the count.
fn print_protos(log: &MpLog, list: &[Vec<u8>]) -> i32 {
    let mut count: i32 = 0;
    let mut i = 0;
    while i < list.len() {
        mp_msg(log, MSGL_INFO, b" %s://\n", &[CArg::Str(Some(&list[i]))]);
        count += 1;
        i += 1;
    }
    count
}

/// `stream_print_proto_list`.
pub fn stream_print_proto_list(log: &MpLog) {
    mp_msg(log, MSGL_INFO, b"Protocols:\n\n", &[]);
    let list = stream_get_proto_list(false);
    let count = print_protos(log, &list);
    mp_msg(
        log,
        MSGL_INFO,
        b"\nTotal: %d protocols\n",
        &[CArg::Int(count)],
    );
}
/// `stream_has_proto`.
#[must_use]
pub fn stream_has_proto(proto: &[u8]) -> bool {
    let infos = stream_list();
    let mut i = 0;
    let mut matched = false;
    while !matched && i < infos.len() {
        let stream_info = stream_info(&infos[i]);
        matched = has_proto_in(&stream_info, proto);
        i += 1;
    }
    matched
}

/// The inner loop of `stream_has_proto`.
fn has_proto_in(stream_info: &StreamInfo, proto: &[u8]) -> bool {
    let mut matched = false;
    match info_protocols(stream_info) {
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
