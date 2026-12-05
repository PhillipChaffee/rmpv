//! Port of `stream/stream_file.c` as the pinned build compiles it: for
//! Linux, with `fstatfs`.
//!
//! The system calls are methods of [`crate::host::Host`], on the descriptor
//! numbers the C uses. What the C does around them is here: which flags a
//! file is opened with, `fd://` and `appending://`, the retries of a read
//! at the end of a file that grows, and what the kind of the file decides.

use rmpv_misc::bstr::{bstr_startswith0, bstr0, bstrcasecmp0, bstrto0};
use rmpv_misc::clib::{cstr_at, strcmp, strncmp, strtoll};
use rmpv_misc::cprintf::CArg;
use rmpv_misc::path_utils::mp_split_proto;

use crate::backend::{
    self, CloseFn, FillBufferFn, GetProtocolsFn, GetSizeFn, Open2Fn, OpenFn, SeekFn, StreamInfo,
    WriteBufferFn,
};
use crate::cancel::{Cancel, cancel_is_null, cancel_null};
use crate::host::Host;
use crate::msg::{MSGL_ERR, MSGL_INFO, MSGL_WARN, MpLog};
use crate::stream::{
    STREAM_ERROR, STREAM_LOCAL_FS_ONLY, STREAM_OK, STREAM_ORIGIN_FS, STREAM_ORIGIN_UNSAFE,
    STREAM_WRITE, Stream, StreamOpenArgs, mp_url_unescape,
};

/// `O_RDONLY` on Linux.
pub const O_RDONLY: i32 = 0;
/// `O_RDWR`.
pub const O_RDWR: i32 = 2;
/// `O_CREAT`.
pub const O_CREAT: i32 = 0o100;
/// `O_TRUNC`.
pub const O_TRUNC: i32 = 0o1000;
/// `O_NONBLOCK`.
pub const O_NONBLOCK: i32 = 0o4000;
/// `O_CLOEXEC`.
pub const O_CLOEXEC: i32 = 0o2_000_000;

/// `S_IFMT`.
const S_IFMT: u32 = 0o170_000;
/// `S_IFDIR`.
const S_IFDIR: u32 = 0o040_000;
/// `S_IFREG`.
const S_IFREG: u32 = 0o100_000;
/// `S_IFSOCK`.
const S_IFSOCK: u32 = 0o140_000;
/// `S_IFIFO`.
const S_IFIFO: u32 = 0o010_000;

/// `struct priv`.
#[cfg_attr(not(aeneas), derive(Debug))]
pub struct Priv {
    /// `fd`.
    pub fd: i32,
    /// `close`.
    pub close: bool,
    /// `use_poll`.
    pub use_poll: bool,
    /// `regular_file`.
    pub regular_file: bool,
    /// `appending`.
    pub appending: bool,
    /// `orig_size`.
    pub orig_size: i64,
    /// `cancel`.
    pub cancel: Cancel,
}

/// `RETRY_TIMEOUT`, in milliseconds.
const RETRY_TIMEOUT: i32 = 200;
/// `MAX_RETRIES`.
const MAX_RETRIES: i32 = 10;

/// `((struct priv *)s->priv)->fd`.
fn priv_fd(s: &Stream) -> i32 {
    match &s.priv_ {
        backend::Priv::File(p) => p.fd,
        _ => unreachable!("not a stream_file stream"),
    }
}

/// `get_size`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn get_size<H: Host>(h: &mut H, s: &mut Stream) -> i64 {
    let (ok, st_mode, st_size) = h.fstat(priv_fd(s));
    if ok {
        if st_mode & S_IFMT != S_IFREG && !s.seekable {
            return -1;
        }
        if st_size >= 0 {
            return st_size;
        }
    }
    -1
}

/// The `poll` at the start of `fill_buffer`: whether the cancel object was
/// triggered while the stream waited for data.
fn fill_poll<H: Host>(h: &mut H, s: &Stream) -> bool {
    match &s.priv_ {
        backend::Priv::File(p) => {
            if p.use_poll {
                let c = h.mp_cancel_get_fd(&p.cancel);
                h.poll_in(p.fd, c)
            } else {
                false
            }
        }
        _ => unreachable!("not a stream_file stream"),
    }
}

/// The test of `fill_buffer` for a file that grew: sets `appending` and
/// returns true if the C warns.
fn fill_grew(s: &mut Stream, size: i64) -> bool {
    match &mut s.priv_ {
        backend::Priv::File(p) => {
            if p.regular_file && size > p.orig_size && !p.appending {
                p.appending = true;
                return true;
            }
            false
        }
        _ => unreachable!("not a stream_file stream"),
    }
}

/// The end of a round of the loop of `fill_buffer`: whether the loop ends.
fn fill_stops<H: Host>(h: &mut H, s: &Stream) -> bool {
    match &s.priv_ {
        backend::Priv::File(p) => {
            if !p.appending || p.use_poll {
                return true;
            }
            h.mp_cancel_wait(&p.cancel, RETRY_TIMEOUT)
        }
        _ => unreachable!("not a stream_file stream"),
    }
}

/// The warning of `fill_buffer` for a file that grew.
fn warn_grew<H: Host>(h: &mut H, log: &MpLog) {
    h.mp_msg(
        log,
        MSGL_WARN,
        b"File is apparently being appended to, will keep retrying with timeouts.\n",
        &[],
    );
}

/// A round of the loop of `fill_buffer` after a read that returned no
/// data: whether the loop ends.
fn fill_retry_ends<H: Host>(h: &mut H, s: &mut Stream) -> bool {
    let size = get_size(h, s);
    let grew = fill_grew(s, size);
    if grew {
        warn_grew(h, &s.log);
    }
    fill_stops(h, s)
}

/// `fill_buffer`. `buffer` has room for `max_len` bytes.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn fill_buffer<H: Host>(h: &mut H, s: &mut Stream, buffer: &mut [u8], max_len: i32) -> i32 {
    if fill_poll(h, s) {
        return -1;
    }

    let fd = priv_fd(s);
    let mut result = 0;
    let mut done = false;
    let mut retries = 0;
    while !done && retries < MAX_RETRIES {
        let r = h.read(fd, buffer, max_len);
        if r > 0 {
            result = r;
            done = true;
        } else if fill_retry_ends(h, s) {
            done = true;
        }
        retries += 1;
    }

    result
}

/// `write_buffer`. `buffer` holds `len` bytes.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn write_buffer<H: Host>(h: &mut H, s: &mut Stream, buffer: &[u8], len: i32) -> i32 {
    h.write(priv_fd(s), buffer, len)
}

/// `seek`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn seek<H: Host>(h: &mut H, s: &mut Stream, newpos: i64) -> i32 {
    if h.lseek_set(priv_fd(s), newpos) == -1 {
        0
    } else {
        1
    }
}

/// `s_close`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn s_close<H: Host>(h: &mut H, s: &mut Stream) {
    match &s.priv_ {
        backend::Priv::File(p) => {
            if p.close {
                h.close(p.fd);
            }
        }
        _ => unreachable!("not a stream_file stream"),
    }
}

/// `mp_file_url_to_filename`: the local file name of a `file://` URL, or
/// `None` for NULL. The talloc parent is dropped.
#[must_use]
pub fn mp_file_url_to_filename(url: &[u8]) -> Option<Vec<u8>> {
    let (proto, url) = mp_split_proto(url, url);
    if bstrcasecmp0(proto, b"file") != 0 {
        return None;
    }
    Some(mp_url_unescape(&bstrto0(url)))
}

/// `mp_file_get_path`: the path of `url` if it is local, or `None` for
/// NULL. The talloc parent is dropped.
#[must_use]
pub fn mp_file_get_path(url: &[u8]) -> Option<Vec<u8>> {
    let (proto, _) = mp_split_proto(url, &url[url.len()..]);
    if proto.is_empty() {
        Some(bstrto0(url))
    } else {
        mp_file_url_to_filename(url)
    }
}

/// `stypes` of `check_stream_network`: the `f_type` of the file systems
/// that are read over a network.
static STYPES: [u32; 24] = [
    0x5346_414F, // AFS
    0x6175_6673, // AUFS
    0x00C3_6400, // CEPH
    0xFF53_4D42, // CIFS
    0x7375_7245, // CODA
    0x1983_0326, // FHGFS
    0x6573_5546, // FUSEBLK
    0x6573_5543, // FUSECTL
    0x0116_1970, // GFS
    0x4750_4653, // GPFS
    0x6B41_4653, // KAFS
    0x0BD0_0BD0, // LUSTRE
    0x564C,      // NCP
    0x6969,      // NFS
    0x6E66_7364, // NFSD
    0xAAD7_AAEA, // PANFS
    0x5049_5045, // PIPEFS
    0x517B,      // SMB
    0xBEEF_DEAD, // SNFS
    0xBACB_ACBC, // VMHGFS
    0x7461_636f, // OCFS2
    0xFE53_4D42, // SMB2
    0x6163_6673, // ACFS
    0x0131_11A8, // IBRIX
];

/// `stypes[i] == fs.f_type` for some `i`. The C compares a `uint32_t` with
/// the `long` `f_type`, so as 64-bit values.
#[must_use]
pub fn is_network_fs_type(f_type: i64) -> bool {
    let mut found = false;
    let mut i = 0;
    while !found && i < STYPES.len() {
        if STYPES[i] as i64 == f_type {
            found = true;
        }
        i += 1;
    }
    found
}

/// `check_stream_network`.
#[must_use]
pub fn check_stream_network<H: Host>(h: &mut H, fd: i32) -> bool {
    let (ok, f_type) = h.fstatfs_type(fd);
    ok && is_network_fs_type(f_type)
}

/// The `fd://` and `fdclose://` branch of `open_f`: `STREAM_OK` and the
/// descriptor, or `STREAM_ERROR` after the C's message.
fn open_fd_url<H: Host>(h: &mut H, st: &Stream) -> (i32, i32) {
    // `strstr(stream->url, "://") + 3`: the URL starts with one of the two
    // protocol names.
    let at = if strncmp(&st.url, b"fd://", 5) == 0 {
        5
    } else {
        10
    };
    let begin = &st.url[at..];
    let r = strtoll(begin, 0);
    let fd = r.value as i32;
    if r.consumed == 0 || cstr_at(begin, r.consumed) != 0 || fd < 0 {
        h.mp_msg(
            &st.log,
            MSGL_ERR,
            b"Invalid FD number: %s\n",
            &[CArg::Str(Some(&st.url))],
        );
        return (STREAM_ERROR, fd);
    }
    if h.fcntl_getfd(fd) == -1 {
        h.mp_msg(&st.log, MSGL_ERR, b"Invalid FD: %d\n", &[CArg::Int(fd)]);
        return (STREAM_ERROR, fd);
    }
    (STREAM_OK, fd)
}

/// The branch of `open_f` that opens `filename`: `STREAM_OK` and the
/// descriptor, or `STREAM_ERROR` after the C's message.
fn open_path<H: Host>(h: &mut H, st: &Stream, filename: &[u8], m: i32, write: bool) -> (i32, i32) {
    let mut m = m;
    if !write {
        m |= O_NONBLOCK;
    }
    let (fd, errno) = h.open(filename, m, 0o666);
    if fd < 0 {
        let error = h.mp_strerror(errno);
        h.mp_msg(
            &st.log,
            MSGL_ERR,
            b"Cannot open file '%s': %s\n",
            &[CArg::Str(Some(filename)), CArg::Str(Some(&error))],
        );
        return (STREAM_ERROR, fd);
    }
    (STREAM_OK, fd)
}

/// The part of `open_f` that gets the descriptor into `p`: `STREAM_OK`, or
/// what the C returns.
fn open_descriptor<H: Host>(h: &mut H, st: &mut Stream, p: &mut Priv, strict_fs: bool) -> i32 {
    let write = st.mode == STREAM_WRITE;
    let url = if strict_fs {
        Vec::new()
    } else {
        url_to_path(st)
    };

    let is_fdclose = strncmp(&url, b"fdclose://", 10) == 0;
    if strncmp(&url, b"fd://", 5) == 0 || is_fdclose {
        open_fd_into(h, st, p, is_fdclose)
    } else if !strict_fs && strcmp(&st.path, b"-") == 0 {
        open_stdio(h, st, p, write);
        STREAM_OK
    } else {
        open_path_into(h, st, p, write)
    }
}

/// Sets `st.path` from a `file://` URL and returns a copy of the URL.
fn url_to_path(st: &mut Stream) -> Vec<u8> {
    match mp_file_url_to_filename(bstr0(&st.url)) {
        Some(filename) => st.path = filename,
        None => {}
    }
    st.url.clone()
}

/// The `fd://` and `fdclose://` branch of `open_f`.
fn open_fd_into<H: Host>(h: &mut H, st: &mut Stream, p: &mut Priv, is_fdclose: bool) -> i32 {
    st.is_local_fs = false;
    let (r, fd) = open_fd_url(h, st);
    p.fd = fd;
    if r != STREAM_OK {
        return r;
    }
    if is_fdclose {
        p.close = true;
    }
    STREAM_OK
}

/// The `-` branch of `open_f`: standard output or standard input.
fn open_stdio<H: Host>(h: &mut H, st: &mut Stream, p: &mut Priv, write: bool) {
    st.is_local_fs = false;
    if write {
        h.mp_msg(&st.log, MSGL_INFO, b"Writing to stdout...\n", &[]);
        p.fd = 1;
    } else {
        h.mp_msg(&st.log, MSGL_INFO, b"Reading from stdin...\n", &[]);
        p.fd = 0;
    }
}

/// The path branch of `open_f`: opens `st.path`.
fn open_path_into<H: Host>(h: &mut H, st: &Stream, p: &mut Priv, write: bool) -> i32 {
    let m = O_CLOEXEC
        | if write {
            O_RDWR | O_CREAT | O_TRUNC
        } else {
            O_RDONLY
        };
    if bstr_startswith0(bstr0(&st.url), b"appending://") {
        p.appending = true;
    }
    let (r, fd) = open_path(h, st, &st.path, m, write);
    p.fd = fd;
    if r != STREAM_OK {
        return r;
    }
    p.close = true;
    STREAM_OK
}

/// The `fstat` of `open_f`: sets what the kind of the file decides, and
/// returns `is_sock_or_fifo`.
fn open_stat<H: Host>(h: &mut H, st: &mut Stream, p: &mut Priv) -> bool {
    let mut is_sock_or_fifo = false;
    let (ok, st_mode, _) = h.fstat(p.fd);
    if ok {
        let kind = st_mode & S_IFMT;
        if kind == S_IFDIR {
            st.is_directory = true;
        } else if kind == S_IFREG {
            p.regular_file = true;
            st.is_regular = true;
            // O_NONBLOCK has weird semantics on file locks; remove it.
            let val = (h.fcntl_getfl(p.fd) as u32 & !(O_NONBLOCK as u32)) as i32;
            h.fcntl_setfl(p.fd, val);
        } else {
            is_sock_or_fifo = kind == S_IFSOCK || kind == S_IFIFO;
            p.use_poll = true;
        }
    }
    is_sock_or_fifo
}

/// `open_f`.
pub fn open_f<H: Host>(h: &mut H, st: &mut Stream, args: &mut StreamOpenArgs) -> i32 {
    let mut p = Priv {
        fd: -1,
        close: false,
        use_poll: false,
        regular_file: false,
        appending: false,
        orig_size: 0,
        cancel: cancel_null(),
    };
    st.is_local_fs = true;

    let strict_fs = args.flags & STREAM_LOCAL_FS_ONLY != 0;
    let r = open_descriptor(h, st, &mut p, strict_fs);
    if r != STREAM_OK {
        return r;
    }

    let is_sock_or_fifo = open_stat(h, st, &mut p);

    let len = h.lseek_end(p.fd);
    let _ = h.lseek_set(p.fd, 0);
    if len != -1 {
        st.seek = SeekFn::FileSeek;
        st.seekable = true;
    }

    st.fast_skip = true;
    st.fill_buffer = FillBufferFn::FileFillBuffer;
    st.write_buffer = WriteBufferFn::FileWriteBuffer;
    st.get_size = GetSizeFn::FileGetSize;
    st.close = CloseFn::FileClose;

    if is_sock_or_fifo || check_stream_network(h, p.fd) {
        st.streaming = true;
    }

    p.cancel = h.mp_cancel_new();
    if !cancel_is_null(&st.cancel) {
        h.mp_cancel_set_parent(&p.cancel, &st.cancel);
    }
    st.priv_ = backend::Priv::File(p);

    let orig_size = get_size(h, st);
    match &mut st.priv_ {
        backend::Priv::File(p) => p.orig_size = orig_size,
        _ => {}
    }

    STREAM_OK
}

/// `stream_info_file`.
#[must_use]
pub fn stream_info_file() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"file".to_vec());
    protocols.push(Vec::new());
    protocols.push(b"appending".to_vec());
    StreamInfo {
        name: b"file".to_vec(),
        open: OpenFn::Null,
        open2: Open2Fn::FileOpenF,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: true,
        local_fs: true,
        stream_origin: STREAM_ORIGIN_FS,
    }
}

/// `stream_info_fd`.
#[must_use]
pub fn stream_info_fd() -> StreamInfo {
    let mut protocols = Vec::new();
    protocols.push(b"fd".to_vec());
    protocols.push(b"fdclose".to_vec());
    StreamInfo {
        name: b"fd".to_vec(),
        open: OpenFn::Null,
        open2: Open2Fn::FileOpenF,
        protocols: Some(protocols),
        get_protocols: GetProtocolsFn::Null,
        can_write: true,
        local_fs: false,
        stream_origin: STREAM_ORIGIN_UNSAFE,
    }
}
