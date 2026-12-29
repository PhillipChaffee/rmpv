//! `stream_file.c`: the two exported path functions, the file-local
//! `get_size` and `check_stream_network`, and `open_f` with the callbacks it
//! sets, on real files, directories, devices, descriptors, pipes and FIFOs.
//!
//! Two streams on one path each have a descriptor of their own, so most
//! tests run both sides at once. A descriptor that is passed in, a pipe, a
//! FIFO and a file that is written have one state for both, so those tests
//! run the C to the end, build the same thing again, run the port, and
//! compare what each side saw.

use std::ffi::{c_int, c_void};
use std::io::Write as _;
use std::os::fd::AsRawFd;
use std::ptr::null_mut;

use rmpv_misc_difftest::ffi::Bstr;
use rmpv_misc_difftest::input::{Rng, bytes, cstring};
use rmpv_misc_difftest::{copy_cstr, take_malloced};
use rmpv_stream::backend::{self, StreamInfoRef};
use rmpv_stream::cancel::cancel_null;
use rmpv_stream::global::global_share;
use rmpv_stream::real::RealHost;
use rmpv_stream::real::global::global_log;
use rmpv_stream::stream::{
    self, STREAM_LOCAL_FS_ONLY, STREAM_ORIGIN_DIRECT, STREAM_WRITE, Stream, StreamOpenArgs,
    stream_zeroed,
};
use rmpv_stream::stream_file::{self, check_stream_network, is_network_fs_type};
use rmpv_stream_difftest::c;
use rmpv_stream_difftest::harness::{
    CancelPair, Env, Pair, Special, assert_same, c_summary, close, open, r_cancel, r_summary,
    sinfo_ref,
};

use crate::files::{SAMPLE_LENS, TempDir, escaped, path_bytes, sample, sample_bytes, samples};
use crate::ops::{World, printable, size};
use crate::run;

/// `F_GETFD`.
const F_GETFD: c_int = 1;

/// A descriptor number no other code of the test process gets: the system
/// gives out the lowest free number. `slot` keeps the tests apart, which
/// run on threads of one process.
const fn fixed_fd(slot: c_int) -> c_int {
    15_000 + slot
}

/// A descriptor number above the limit of the process, so never open.
const NEVER_OPEN: c_int = 1_000_000;

fn show(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn c_string(p: *mut std::ffi::c_char) -> Option<Vec<u8>> {
    (!p.is_null()).then(|| {
        let out = copy_cstr(p);
        c!(free(p.cast()));
        out
    })
}

/// A string that may be a `file://` URL, another URL or a path.
fn url_text(rng: &mut Rng) -> Vec<u8> {
    let mut out = rng
        .pick(&[
            &b"file://"[..],
            b"file://",
            b"FILE://",
            b"fIlE://",
            b"file:/",
            b"file:",
            b"files://",
            b"fil://",
            b"http://",
            b"appending://",
            b"://",
            b"",
            b"",
        ])
        .to_vec();
    for _ in 0..rng.below(12) {
        match rng.below(8) {
            0 => out.extend_from_slice(format!("%{:02x}", rng.below(256)).as_bytes()),
            1 => out.extend_from_slice(rng.pick(&[&b"%"[..], b"%4", b"%zz", b"%00", b"%2F", b"/"])),
            2 => out.push(rng.below(256) as u8),
            _ => out.push(b' ' + rng.below(95) as u8),
        }
    }
    out
}

#[test]
fn mp_file_url_to_filename_c() {
    run("mp_file_url_to_filename", 0x5401, 100_000, |rng| {
        let url = url_text(rng);
        assert_eq!(
            c_string(c!(dt_mp_file_url_to_filename(Bstr::of(&url)))),
            stream_file::mp_file_url_to_filename(&url),
            "mp_file_url_to_filename({:?})",
            show(&url)
        );
    });
}

#[test]
fn mp_file_get_path_c() {
    run("mp_file_get_path", 0x5402, 100_000, |rng| {
        let url = url_text(rng);
        assert_eq!(
            c_string(c!(dt_mp_file_get_path(Bstr::of(&url)))),
            stream_file::mp_file_get_path(&url),
            "mp_file_get_path({:?})",
            show(&url)
        );
    });
}

/// The file system types of the table of `check_stream_network`.
const NETWORK_TYPES: [i64; 24] = [
    0x5346_414F,
    0x6175_6673,
    0x00C3_6400,
    0xFF53_4D42,
    0x7375_7245,
    0x1983_0326,
    0x6573_5546,
    0x6573_5543,
    0x0116_1970,
    0x4750_4653,
    0x6B41_4653,
    0x0BD0_0BD0,
    0x564C,
    0x6969,
    0x6E66_7364,
    0xAAD7_AAEA,
    0x5049_5045,
    0x517B,
    0xBEEF_DEAD,
    0xBACB_ACBC,
    0x7461_636f,
    0xFE53_4D42,
    0x6163_6673,
    0x0131_11A8,
];

/// `check_stream_network` with every file system type: the test's copy of
/// the C function asks a stand-in for `fstatfs`, which reports the type.
#[test]
fn check_stream_network_c() {
    run("check_stream_network", 0x5403, 100_000, |rng| {
        let near = rng.pick(&NETWORK_TYPES);
        let f_type = match rng.below(8) {
            0 => near,
            1 => near + 1,
            2 => near - 1,
            // The same 32 bits as a negative `long`, and with bits above.
            3 => i64::from(near as u32 as i32),
            4 => near | (1 << (32 + rng.below(31))),
            5 => near ^ (1 << rng.below(32)),
            6 => rng.pick(&[0, -1, 0xEF53, 0x0102_1994, 0x9fa0, i64::MAX, i64::MIN]),
            _ => rng.next_u64() as i64,
        };
        assert_eq!(
            c!(dt_check_stream_network_type(f_type)),
            is_network_fs_type(f_type),
            "check_stream_network with f_type {f_type:#x}"
        );
    });
    // And with the real `fstatfs`, on what the test process can open.
    let dir = TempDir::new("statfs");
    std::fs::write(dir.0.join("f"), b"x").unwrap();
    let file = std::fs::File::open(dir.0.join("f")).unwrap();
    let proc_file = std::fs::File::open("/proc/self/status").unwrap();
    let null = std::fs::File::open("/dev/null").unwrap();
    let mut pipe = [0; 2];
    assert_eq!(c!(pipe(pipe.as_mut_ptr())), 0);
    for fd in [
        file.as_raw_fd(),
        proc_file.as_raw_fd(),
        null.as_raw_fd(),
        pipe[0],
        pipe[1],
        -1,
        NEVER_OPEN,
    ] {
        assert_eq!(
            c!(dt_check_stream_network(fd)),
            check_stream_network(&mut RealHost, fd),
            "check_stream_network(&mut RealHost, {fd})"
        );
    }
    c!(close(pipe[0]));
    c!(close(pipe[1]));
}

/// A stream of the port with the private data of `stream_file.c` around
/// `fd`, as the C shim builds one.
fn file_stream(env: &Env, fd: c_int, seekable: bool) -> Stream {
    let mut s = stream_zeroed(
        StreamInfoRef::File,
        Vec::new(),
        Vec::new(),
        global_log(&env.r),
        global_share(&env.r),
        cancel_null(),
    );
    s.seekable = seekable;
    s.priv_ = backend::Priv::File(stream_file::Priv {
        fd,
        close: false,
        use_poll: false,
        regular_file: false,
        appending: false,
        orig_size: 0,
        cancel: cancel_null(),
    });
    s
}

/// `get_size` on every kind of descriptor, with `seekable` set and not.
#[test]
fn get_size_c() {
    let w = World::new();
    let dir = TempDir::new("size");
    let mut pipe = [0; 2];
    assert_eq!(c!(pipe(pipe.as_mut_ptr())), 0);
    let mut held = vec![
        std::fs::File::open(&dir.0).unwrap(),
        std::fs::File::open("/dev/null").unwrap(),
        std::fs::File::open("/proc/self/status").unwrap(),
    ];
    for len in SAMPLE_LENS {
        held.push(std::fs::File::open(samples().join(format!("sample-{len}"))).unwrap());
    }
    let mut fds: Vec<c_int> = held.iter().map(AsRawFd::as_raw_fd).collect();
    fds.extend_from_slice(&[pipe[0], pipe[1], -1, NEVER_OPEN]);
    run("get_size (stream_file.c)", 0x5404, 20_000, |rng| {
        let fd = rng.pick(&fds);
        let seekable = rng.chance(2);
        let mut s = file_stream(&w.env, fd, seekable);
        assert_eq!(
            c!(dt_file_get_size(fd, seekable)),
            stream_file::get_size(&mut RealHost, &mut s),
            "get_size on fd {fd}, seekable {seekable}"
        );
    });
    c!(close(pipe[0]));
    c!(close(pipe[1]));
}

/// The backend to open with: `stream_info_file`, `stream_info_fd`, or
/// whichever `stream_list` finds for the URL.
const fn any_sinfo(rng: &mut Rng) -> i32 {
    rng.pick(&[9, 11, -1, -1])
}

/// Flags of an open that reads.
fn read_flags(rng: &mut Rng) -> i32 {
    let mut flags = rng.pick(&[1, 1, 2, 3, 4]) << 2;
    for (one_in, flag) in [
        (5, stream::STREAM_SILENT),
        (4, STREAM_LOCAL_FS_ONLY),
        (5, stream::STREAM_LESS_NOISE),
        (5, stream::STREAM_ALLOW_PARTIAL_READ),
    ] {
        if rng.chance(one_in) {
            flags |= flag;
        }
    }
    flags
}

/// A path as one of the spellings `stream_file.c` takes.
fn spelled(rng: &mut Rng, path: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    match rng.below(8) {
        0 | 1 => out.extend_from_slice(b"file://"),
        2 => out.extend_from_slice(rng.pick(&[&b"FILE://"[..], b"File://"])),
        3 => {
            out.extend_from_slice(b"file://");
            out.extend_from_slice(&escaped(rng, path));
            return out;
        }
        _ => {}
    }
    out.extend_from_slice(path);
    out
}

/// What a URL of [`read_url`] names, for the use the test makes of the
/// stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// A file with this many bytes, or anything else a read cannot hang
    /// on.
    Plain,
    /// A descriptor both sides share: not read.
    Shared,
}

/// A URL for an open that reads, which may fail.
fn read_url(rng: &mut Rng, held: c_int) -> (Vec<u8>, Target) {
    let (file, _) = sample(rng);
    let dir = path_bytes(samples());
    match rng.below(20) {
        0..=7 => (spelled(rng, &file), Target::Plain),
        8 => (spelled(rng, &dir), Target::Plain),
        9 => {
            let mut path = rng.pick(&[&file, &dir]).clone();
            path.extend_from_slice(rng.pick(&[&b"/nope"[..], b"-nope", b"/", b"/."]));
            (spelled(rng, &path), Target::Plain)
        }
        10 => {
            // A file of /proc reports size 0 but has bytes; the two sides
            // read it one after the other, so its bytes must not change.
            let path = rng.pick(&[&b"/dev/null"[..], b"/dev/zero", b"/proc/version", b"", b"."]);
            (spelled(rng, path), Target::Plain)
        }
        11 => {
            let mut path = dir;
            path.push(b'/');
            path.extend(std::iter::repeat_n(b'n', rng.pick(&[255, 256, 5000])));
            (spelled(rng, &path), Target::Plain)
        }
        12 => {
            // A file that grows is read again and again at its end, with
            // a wait each time; a read of the test stays inside this one.
            let mut out = b"appending://".to_vec();
            out.extend_from_slice(&path_bytes(&samples().join("sample-140000")));
            (out, Target::Plain)
        }
        13 => (
            rng.pick(&[&b"-"[..], b"file://-", b"file://%2d"]).to_vec(),
            Target::Shared,
        ),
        14 | 15 => {
            let mut out = rng
                .pick(&[&b"fd://"[..], b"fdclose://", b"FD://", b"fd:/"])
                .to_vec();
            out.extend_from_slice(
                match rng.below(8) {
                    0 => format!("{held:#x}"),
                    1 => format!("0{held:o}"),
                    2 => format!(" +{held}"),
                    3 => format!("{held}x"),
                    4 => NEVER_OPEN.to_string(),
                    _ => held.to_string(),
                }
                .as_bytes(),
            );
            (out, Target::Shared)
        }
        16 => {
            let number = rng.pick(&[
                &b""[..],
                b"x",
                b"-1",
                b"-",
                b" ",
                b"99999999999999999999",
                b"-99999999999999999999",
                b"2147483648",
                b"4294967296",
                b"0x",
                b"1e3",
            ]);
            // 4294967296 is descriptor 0 as an `int`, and so is what
            // `strtol` saturates -99999999999999999999 to: `fdclose://`
            // would close the test process's standard input, and the next
            // file any thread opened would take its number.
            let mut out = if number == b"4294967296" || number == b"-99999999999999999999" {
                b"fd://".to_vec()
            } else {
                rng.pick(&[&b"fd://"[..], b"fdclose://"]).to_vec()
            };
            out.extend_from_slice(number);
            (out, Target::Shared)
        }
        _ => {
            let mut out = rng
                .pick(&[&b"file://"[..], b"", b"fd://", b"appending://"])
                .to_vec();
            out.extend_from_slice(&printable(rng, 8));
            // Not a name that could be a file of the directory the test
            // runs in, and not a descriptor.
            out.extend_from_slice(b"/no such file");
            (out, Target::Shared)
        }
    }
}

/// A few reads, size queries and seeks on a stream that reads.
pub(crate) fn read_and_seek(rng: &mut Rng, p: &mut Pair, what: &str) {
    for _ in 0..rng.below(4) {
        let n = size(rng);
        let (mut cb, mut rb) = (vec![0_u8; n as usize], vec![0_u8; n as usize]);
        assert_eq!(
            c!(stream_read(p.c, cb.as_mut_ptr().cast(), n)),
            stream::stream_read(&mut RealHost, &mut p.r, &mut rb, n),
            "{what}: stream_read({n})"
        );
        assert_eq!(cb, rb, "{what}: stream_read({n}), the bytes");
        assert_eq!(
            c!(stream_get_size(p.c)),
            stream::stream_get_size(&mut RealHost, &mut p.r),
            "{what}: stream_get_size"
        );
        let pos = rng.below(150_000) as i64;
        assert_eq!(
            c!(stream_seek(p.c, pos)),
            stream::stream_seek(&mut RealHost, &mut p.r, pos),
            "{what}: stream_seek({pos})"
        );
        assert_same(p, &format!("{what}, read {n}, seek {pos}"));
    }
}

/// `open_f` for reading, by itself and through the protocol list, with the
/// callbacks it sets: every spelling of a path, files of every size,
/// directories, devices, names that do not open, and `fd://` with every
/// kind of number.
#[test]
fn stream_file_open_c() {
    let w = World::new();
    let held_file = std::fs::File::open(samples().join("sample-5000")).unwrap();
    let held = fixed_fd(0);
    run("open_f (stream_file.c), reading", 0x5405, 30_000, |rng| {
        // `fdclose://` closed it in the case before.
        assert_eq!(c!(dup2(held_file.as_raw_fd(), held)), held);
        let (url, target) = read_url(rng, held);
        let flags = read_flags(rng);
        let sinfo = any_sinfo(rng);
        match rng.below(6) {
            0 => w.cancel.trigger(),
            1 => w.cancel.reset(),
            _ => {}
        }
        let cancel = rng.chance(2).then_some(&w.cancel);
        let (ret, pair, _) = open(&w.env, cancel, &url, flags, sinfo, Special::None);
        let what = format!("{:?} flags {flags:#x} sinfo {sinfo} -> {ret}", show(&url));
        w.assert_same(&what);
        let Some(mut p) = pair else { return };
        assert_same(&p, &what);
        if target == Target::Plain {
            read_and_seek(rng, &mut p, &what);
        }
        close(p);
        w.assert_same(&format!("{what}, closed"));
    });
    c!(close(held));
}

/// One side of a test that runs the two sides one after the other.
enum One {
    /// `struct stream *`.
    C(*mut c_void),
    /// The port's stream.
    R(Box<Stream>),
}

/// `stream_create_with_args` on one side.
fn open_one(
    env: &Env,
    c_side: bool,
    cancel: Option<&CancelPair>,
    url: &[u8],
    flags: i32,
    sinfo: i32,
) -> (i32, Option<One>) {
    if c_side {
        let c_url = cstring(url);
        let mut s: *mut c_void = null_mut();
        let ret = c!(dt_stream_create_with_args(
            env.global(),
            cancel.map_or(null_mut(), |c| c.c),
            c_url.as_ptr().cast(),
            flags,
            sinfo,
            0,
            null_mut(),
            0,
            &raw mut s
        ));
        (ret, (!s.is_null()).then_some(One::C(s)))
    } else {
        let mut args = StreamOpenArgs {
            global: global_share(&env.r),
            cancel: r_cancel(cancel),
            url: url.to_vec(),
            flags,
            sinfo: sinfo_ref(sinfo),
            special_arg: backend::SpecialArg::Null,
        };
        let (ret, s) = stream::stream_create_with_args(&mut RealHost, &mut args);
        (ret, s.map(|s| One::R(Box::new(s))))
    }
}

impl One {
    fn summary(&self) -> String {
        match self {
            Self::C(s) => c_summary(*s),
            Self::R(s) => r_summary(s),
        }
    }

    /// The private data of `stream_file.c`, without the descriptor.
    fn file_priv(&self) -> String {
        match self {
            Self::C(s) => {
                let (mut fd, mut flags, mut orig_size) = (0, [0; 5], 0_i64);
                c!(dt_file_priv(
                    *s,
                    &raw mut fd,
                    flags.as_mut_ptr(),
                    &raw mut orig_size
                ));
                format!("{:?} {orig_size}", &flags[..4])
            }
            Self::R(s) => match &s.priv_ {
                backend::Priv::File(p) => format!(
                    "{:?} {}",
                    [p.close, p.use_poll, p.regular_file, p.appending].map(c_int::from),
                    p.orig_size
                ),
                _ => "not a file".to_owned(),
            },
        }
    }

    fn read_partial(&mut self, n: i32) -> (i32, Vec<u8>) {
        let mut buf = vec![0_u8; n as usize];
        let ret = match self {
            Self::C(s) => c!(stream_read_partial(*s, buf.as_mut_ptr().cast(), n)),
            Self::R(s) => stream::stream_read_partial(&mut RealHost, s, &mut buf, n),
        };
        (ret, buf)
    }

    fn read(&mut self, n: i32) -> (i32, Vec<u8>) {
        let mut buf = vec![0_u8; n as usize];
        let ret = match self {
            Self::C(s) => c!(stream_read(*s, buf.as_mut_ptr().cast(), n)),
            Self::R(s) => stream::stream_read(&mut RealHost, s, &mut buf, n),
        };
        (ret, buf)
    }

    fn write(&mut self, data: &[u8]) -> i32 {
        match self {
            Self::C(s) => c!(stream_write_buffer(
                *s,
                data.as_ptr().cast_mut().cast(),
                data.len() as c_int
            )),
            Self::R(s) => stream::stream_write_buffer(&mut RealHost, s, data, data.len() as i32),
        }
    }

    fn seek(&mut self, pos: i64) -> bool {
        match self {
            Self::C(s) => c!(stream_seek(*s, pos)),
            Self::R(s) => stream::stream_seek(&mut RealHost, s, pos),
        }
    }

    fn size(&mut self) -> i64 {
        match self {
            Self::C(s) => c!(stream_get_size(*s)),
            Self::R(s) => stream::stream_get_size(&mut RealHost, s),
        }
    }

    fn close(self) {
        match self {
            Self::C(s) => c!(free_stream(s)),
            Self::R(s) => stream::free_stream(&mut RealHost, Some(*s)),
        }
    }
}

/// What the stream of a [`Plan`] is opened on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The read end of a pipe, as `fd://`.
    Pipe,
    /// A FIFO, by its path.
    Fifo,
    /// A descriptor of a file, as `fd://`.
    FileFd,
    /// A file that is created or cut to no bytes, by its path.
    WritePath,
    /// A descriptor of a file open for writing, as `fd://`.
    WriteFd,
    /// A file by its path, as `appending://` or not, that may grow.
    Growing,
}

/// A call of a [`Plan`].
#[derive(Debug, Clone)]
enum Step {
    ReadPartial(i32),
    Read(i32),
    Write(Vec<u8>),
    Seek(i64),
    Size,
    /// The test adds bytes to the pipe, the FIFO or the file.
    Feed(Vec<u8>),
    /// The test closes its end of the pipe or the FIFO.
    Hangup,
    Trigger,
}

/// A test case that each side runs on things of its own.
#[derive(Debug, Clone)]
struct Plan {
    kind: Kind,
    /// `fdclose://`, not `fd://`.
    fdclose: bool,
    /// What is there before the open.
    initial: Vec<u8>,
    flags: i32,
    sinfo: i32,
    with_cancel: bool,
    steps: Vec<Step>,
}

/// The steps of a plan. A stream that waits for data (`use_poll`) is read
/// only when the read returns: after the hangup, or with a cancel object
/// that is triggered. A file that is taken as growing (one the test or the
/// stream added to, or any file as `appending://`) is read at its end only
/// with a triggered cancel object, but for one wait of two seconds in every
/// few hundred plans: `fill_buffer` retries such a read for two seconds.
fn plan(rng: &mut Rng) -> Plan {
    let kind = rng.pick(&[
        Kind::Pipe,
        Kind::Pipe,
        Kind::Fifo,
        Kind::FileFd,
        Kind::WritePath,
        Kind::WriteFd,
        Kind::Growing,
    ]);
    let fdclose = rng.chance(2);
    let writes = matches!(kind, Kind::WritePath | Kind::WriteFd);
    let waits = matches!(kind, Kind::Pipe | Kind::Fifo);
    let with_cancel = !rng.chance(4);
    let mut flags = STREAM_ORIGIN_DIRECT;
    if writes {
        flags |= STREAM_WRITE;
    }
    if rng.chance(3) {
        flags |= stream::STREAM_ALLOW_PARTIAL_READ;
    }
    let mut steps = Vec::new();
    let mut hung_up = false;
    let mut triggered = false;
    // `appending://` (fdclose for a growing file) retries from the start.
    let mut grown = kind == Kind::Growing && fdclose;
    let patient = rng.chance(300);
    for _ in 0..rng.below(14) {
        let may_read = if waits {
            hung_up || (with_cancel && triggered)
        } else {
            !grown || (with_cancel && triggered) || patient
        };
        let step = match rng.below(12) {
            0..=2 if may_read => Step::ReadPartial(size(rng)),
            3 | 4 if may_read => Step::Read(size(rng)),
            5 if writes || rng.chance(4) => {
                grown |= writes;
                Step::Write(bytes(rng, 3000))
            }
            5 | 6 if writes => {
                grown = true;
                Step::Write(bytes(rng, 30))
            }
            7 if !waits => Step::Seek(rng.below(9000) as i64),
            9 if !hung_up && !writes => {
                grown = true;
                Step::Feed(bytes(rng, 3000))
            }
            10 if waits && !hung_up => {
                hung_up = true;
                Step::Hangup
            }
            11 if rng.chance(2) => {
                triggered = true;
                Step::Trigger
            }
            _ => Step::Size,
        };
        steps.push(step);
    }
    // A pipe holds 65536 bytes; the test must not wait to write.
    let initial_len = rng.pick(&[0, 10, 5000, 20_000]);
    Plan {
        kind,
        fdclose,
        initial: bytes(rng, initial_len),
        flags,
        sinfo: any_sinfo(rng),
        with_cancel,
        steps,
    }
}

/// Opens a file the way `std` does, for reading and maybe writing.
fn options(write: bool) -> std::fs::OpenOptions {
    let mut o = std::fs::OpenOptions::new();
    o.read(true).write(write);
    o
}

/// Makes the target of a plan in `dir`. Returns the URL to open, or `None`
/// for a descriptor passed at `fd`, and the test's end: of the pipe or the
/// FIFO, or the file to add to.
fn set_up(plan: &Plan, dir: &TempDir, fd: c_int) -> (Option<Vec<u8>>, Option<std::fs::File>) {
    let path = dir.path("target");
    let std_path = dir.0.join("target");
    match plan.kind {
        Kind::Pipe => {
            let mut ends = [0; 2];
            assert_eq!(c!(pipe(ends.as_mut_ptr())), 0);
            assert_eq!(c!(dup2(ends[0], fd)), fd);
            c!(close(ends[0]));
            let end = c!(dup2(ends[1], fd + 1));
            c!(close(ends[1]));
            let feeder = options(true).open(format!("/proc/self/fd/{end}")).unwrap();
            c!(close(end));
            (None, Some(feeder))
        }
        Kind::Fifo => {
            let c_path = cstring(&path);
            assert_eq!(c!(mkfifo(c_path.as_ptr().cast(), 0o600)), 0);
            let feeder = options(true).open(&std_path).unwrap();
            (Some(path), Some(feeder))
        }
        Kind::FileFd | Kind::WriteFd => {
            std::fs::write(&std_path, &plan.initial).unwrap();
            let file = options(plan.kind == Kind::WriteFd).open(&std_path).unwrap();
            assert_eq!(c!(dup2(file.as_raw_fd(), fd)), fd);
            let feeder = options(true).append(true).open(&std_path).unwrap();
            (None, Some(feeder))
        }
        Kind::WritePath => {
            if !plan.fdclose {
                std::fs::write(&std_path, &plan.initial).unwrap();
            }
            (Some(path), None)
        }
        Kind::Growing => {
            std::fs::write(&std_path, &plan.initial).unwrap();
            let feeder = options(true).append(true).open(&std_path).unwrap();
            let mut url = if plan.fdclose {
                b"appending://".to_vec()
            } else {
                b"file://".to_vec()
            };
            url.extend_from_slice(&path);
            (Some(url), Some(feeder))
        }
    }
}

/// Does one step of a plan and returns what it gave.
fn play_step(w: &World, one: &mut One, step: &Step, feeder: &mut Option<std::fs::File>) -> String {
    match step {
        Step::ReadPartial(n) => format!("{:?}", one.read_partial(*n)),
        Step::Read(n) => format!("{:?}", one.read(*n)),
        Step::Write(data) => format!("{}", one.write(data)),
        Step::Seek(pos) => format!("{}", one.seek(*pos)),
        Step::Size => format!("{}", one.size()),
        Step::Feed(data) => {
            if let Some(f) = feeder.as_mut() {
                f.write_all(data).unwrap();
            }
            String::new()
        }
        Step::Hangup => {
            *feeder = None;
            String::new()
        }
        Step::Trigger => {
            w.cancel.trigger();
            String::new()
        }
    }
}

/// Runs a plan on one side and returns what the side saw, line by line.
fn play(w: &World, c_side: bool, plan: &Plan, dir: &TempDir, fd: c_int) -> Vec<String> {
    let mut seen = Vec::new();
    w.cancel.reset();
    let std_path = dir.0.join("target");
    let _ = std::fs::remove_file(&std_path);
    let (url, mut feeder) = set_up(plan, dir, fd);
    if matches!(plan.kind, Kind::Pipe | Kind::Fifo) {
        feeder.as_mut().unwrap().write_all(&plan.initial).unwrap();
    }
    let by_fd = url.is_none();
    let url = url.unwrap_or_else(|| {
        format!("{}://{fd}", if plan.fdclose { "fdclose" } else { "fd" }).into_bytes()
    });
    let cancel = plan.with_cancel.then_some(&w.cancel);
    let (ret, one) = open_one(&w.env, c_side, cancel, &url, plan.flags, plan.sinfo);
    seen.push(format!("open {:?} -> {ret}", show(&url)));
    if let Some(mut one) = one {
        seen.push(format!("{} {}", one.summary(), one.file_priv()));
        for step in &plan.steps {
            let line = play_step(w, &mut one, step, &mut feeder);
            seen.push(format!("{step:?}: {line}"));
            seen.push(format!("{} {}", one.summary(), one.file_priv()));
        }
        one.close();
    }
    if by_fd {
        // `fdclose://` closed it, `fd://` did not.
        seen.push(format!("fd open after: {}", c!(fcntl(fd, F_GETFD)) != -1));
        c!(close(fd));
    }
    drop(feeder);
    // A FIFO without a writer would block the read.
    if plan.kind != Kind::Fifo {
        seen.push(format!("left: {:?}", std::fs::read(&std_path).ok()));
    }
    let _ = std::fs::remove_file(&std_path);
    seen
}

/// `open_f` and its callbacks on what the two sides cannot share: pipes
/// and files passed as `fd://` and `fdclose://`, FIFOs, files that are
/// written, and files that grow while they are read.
#[test]
fn stream_file_fds_c() {
    let w = World::new();
    let dir = TempDir::new("fds");
    let fd = fixed_fd(10);
    run(
        "open_f (stream_file.c), descriptors and writing",
        0x5406,
        6000,
        |rng| {
            let plan = plan(rng);
            let c_seen = play(&w, true, &plan, &dir, fd);
            let r_seen = play(&w, false, &plan, &dir, fd);
            assert_eq!(c_seen, r_seen, "{plan:?}");
            w.assert_same(&format!("{plan:?}"));
        },
    );
}

/// `stream_read_file` and `open_output_stream` on paths, which only the
/// file backend takes: files of every size against every limit, and files
/// written through the stream the C makes for output.
#[test]
fn stream_file_whole_c() {
    let w = World::new();
    let dir = TempDir::new("whole");
    run(
        "stream_read_file, open_output_stream on files",
        0x5407,
        4000,
        |rng| {
            let (mut path, _) = sample(rng);
            if rng.chance(8) {
                path.extend_from_slice(b"-nope");
            }
            let max_size = rng.pick(&[0, 1, 300, 4096, 5000, 20_001, 20_002, 1 << 20]);
            let c_path = cstring(&path);
            let mut out: *mut u8 = null_mut();
            let len = c!(dt_stream_read_file(
                c_path.as_ptr().cast(),
                w.env.global(),
                max_size,
                &raw mut out
            ));
            let c_out = (len >= 0).then(|| take_malloced(out, len as usize));
            let what = format!("stream_read_file({:?}, {max_size})", show(&path));
            assert_eq!(
                c_out,
                stream::stream_read_file(&mut RealHost, &path, &w.env.r, max_size),
                "{what}"
            );
            w.assert_same(&what);

            let data = bytes(rng, 9000);
            let name = rng.pick(&["out", "out", "no such dir/out", ""]);
            let target = dir.path(name);
            let mut left = Vec::new();
            for c_side in [true, false] {
                let _ = std::fs::remove_file(dir.0.join("out"));
                let mut one = if c_side {
                    let c_target = cstring(&target);
                    let s = c!(open_output_stream(c_target.as_ptr().cast(), w.env.global()));
                    (!s.is_null()).then_some(One::C(s))
                } else {
                    stream::open_output_stream(&mut RealHost, &target, &w.env.r)
                        .map(|s| One::R(Box::new(s)))
                };
                let mut seen = vec![format!("{}", one.is_some())];
                if let Some(one) = one.as_mut() {
                    seen.push(one.summary());
                    seen.push(format!("{}", one.write(&data)));
                    seen.push(one.summary());
                }
                if let Some(one) = one {
                    one.close();
                }
                seen.push(format!("{:?}", std::fs::read(dir.0.join("out")).ok()));
                left.push(seen);
            }
            assert_eq!(left[0], left[1], "open_output_stream({:?})", show(&target));
            w.assert_same("open_output_stream");
        },
    );
    // The sample files are as they were: no test wrote to one.
    for len in SAMPLE_LENS {
        let path = samples().join(format!("sample-{len}"));
        assert_eq!(std::fs::read(path).unwrap(), sample_bytes(len));
    }
}
