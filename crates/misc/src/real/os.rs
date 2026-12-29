//! The system calls `misc/` makes, each with C's result.
//!
//! Each gives the value, or the `errno` of a failed call. Paths are C
//! strings: a path with a NUL byte cannot name a file. The `nix` crate makes
//! the calls whose flags and `errno` the standard library hides, so that
//! this crate needs no `unsafe`.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Write as _;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt};
use std::os::unix::fs::OpenOptionsExt as _;

use nix::fcntl::{FcntlArg, OFlag};
use nix::sys::stat::Mode;

/// `errno` when the standard library reports an error without one.
const EINVAL: i32 = 22;
/// `ERANGE`: `getcwd`'s error for a buffer that is too small.
const ERANGE: i32 = 34;

/// The `errno` of a failed call of the standard library.
fn errno_of(e: &std::io::Error) -> i32 {
    e.raw_os_error().unwrap_or(EINVAL)
}

/// `getenv(name)`.
#[must_use]
pub fn getenv(name: &[u8]) -> Option<Vec<u8>> {
    std::env::var_os(OsStr::from_bytes(name)).map(OsStringExt::into_vec)
}

/// `stat(path, &st)`: `st_mode`, `st_dev` and `st_ino`.
///
/// # Errors
///
/// The `errno` of the failed call.
pub fn stat(path: &[u8]) -> Result<(u32, u64, u64), i32> {
    nix::sys::stat::stat(OsStr::from_bytes(path))
        .map(|st| (st.st_mode, st.st_dev, st.st_ino))
        .map_err(|e| e as i32)
}

/// `getcwd(buf, size)`: the path, where it fits in `size` bytes with its
/// NUL. The path may be longer than `PATH_MAX`, for which `nix`'s `getcwd`
/// says `ERANGE` whatever the size.
///
/// # Errors
///
/// The `errno` of the failed call; `ERANGE` for a path that does not fit.
pub fn getcwd(size: usize) -> Result<Vec<u8>, i32> {
    let wd = std::env::current_dir().map_err(|e| errno_of(&e))?;
    let wd = wd.into_os_string().into_vec();
    if wd.len() >= size {
        return Err(ERANGE);
    }
    Ok(wd)
}

/// `realpath(path, NULL)`.
///
/// # Errors
///
/// The `errno` of the failed call.
pub fn realpath(path: &[u8]) -> Result<Vec<u8>, i32> {
    std::fs::canonicalize(OsStr::from_bytes(path))
        .map(|p| p.into_os_string().into_vec())
        .map_err(|e| errno_of(&e))
}

/// `mkdir(path, mode)`.
///
/// # Errors
///
/// The `errno` of the failed call.
pub fn mkdir(path: &[u8], mode: u32) -> Result<(), i32> {
    nix::unistd::mkdir(OsStr::from_bytes(path), Mode::from_bits_truncate(mode))
        .map_err(|e| e as i32)
}

/// `open(path, flags, mode)`: the descriptor.
///
/// # Errors
///
/// The `errno` of the failed call.
pub fn open(path: &[u8], flags: i32, mode: u32) -> Result<i32, i32> {
    nix::fcntl::open(
        OsStr::from_bytes(path),
        OFlag::from_bits_truncate(flags),
        Mode::from_bits_truncate(mode),
    )
    .map_err(|e| e as i32)
}

/// The most bytes glibc gives a stream's buffer.
const BUFSIZ: usize = 8192;

/// A `FILE` open for writing, buffered as glibc does it.
///
/// A write fills what is free of the buffer, and where that is not enough the buffer goes to
/// the descriptor, then the whole blocks of what is left, and the rest waits.
/// The first write finds no buffer. Bytes that could not be written are
/// dropped, so the end of the stream does not fail for them again.
#[derive(Debug)]
pub struct CFile {
    fd: i32,
    block: usize,
    /// How many bytes the buffer holds: none before the first write.
    size: usize,
    waiting: Vec<u8>,
}

impl CFile {
    /// `fdopen(fd, "wb")`. A stream cannot be made on a descriptor that is
    /// not open for writing.
    ///
    /// # Errors
    ///
    /// The `errno` of the failed call.
    pub fn for_writing(fd: i32) -> Result<Self, i32> {
        let flags = nix::fcntl::fcntl(fd, FcntlArg::F_GETFL).map_err(|e| e as i32)?;
        let mode = OFlag::from_bits_truncate(flags) & OFlag::O_ACCMODE;
        if mode != OFlag::O_WRONLY && mode != OFlag::O_RDWR {
            return Err(nix::errno::Errno::EINVAL as i32);
        }
        let st = nix::sys::stat::fstat(fd).map_err(|e| e as i32)?;
        Ok(Self {
            fd,
            block: usize::try_from(st.st_blksize).map_or(BUFSIZ, |n| n.clamp(1, BUFSIZ)),
            size: 0,
            waiting: Vec::new(),
        })
    }

    /// `fwrite(data, data.len(), 1, fs) == 1`.
    ///
    /// # Errors
    ///
    /// The `errno` of the failed write.
    pub fn write(&mut self, data: &[u8]) -> Result<(), i32> {
        let room = self.size - self.waiting.len();
        self.size = self.block;
        let (now, rest) = data.split_at(room.min(data.len()));
        self.waiting.extend_from_slice(now);
        if rest.is_empty() {
            return Ok(());
        }
        self.flush()?;
        let (whole, rest) = rest.split_at(rest.len() - rest.len() % self.block);
        write_all(self.fd, whole)?;
        self.waiting.extend_from_slice(rest);
        Ok(())
    }

    /// Writes the bytes that wait, which wait no longer even where that
    /// fails.
    fn flush(&mut self) -> Result<(), i32> {
        let written = write_all(self.fd, &self.waiting);
        self.waiting.clear();
        written
    }

    /// `fclose(fs)`: the descriptor is closed whether or not the bytes that
    /// wait can be written.
    ///
    /// # Errors
    ///
    /// The `errno` of the first call that failed.
    pub fn close(mut self) -> Result<(), i32> {
        let written = self.flush();
        let closed = close(self.fd);
        written.and(closed)
    }
}

/// `write` until all of `data` is written.
fn write_all(fd: i32, data: &[u8]) -> Result<(), i32> {
    let mut done = 0;
    while done < data.len() {
        match nix::unistd::write(fd, &data[done..]) {
            Ok(n) => done += n,
            Err(nix::errno::Errno::EINTR) => {}
            Err(e) => return Err(e as i32),
        }
    }
    Ok(())
}

/// `close(fd)`.
///
/// # Errors
///
/// The `errno` of the failed call.
pub fn close(fd: i32) -> Result<(), i32> {
    nix::unistd::close(fd).map_err(|e| e as i32)
}

/// `rename(from, to)`.
///
/// # Errors
///
/// The `errno` of the failed call.
pub fn rename(from: &[u8], to: &[u8]) -> Result<(), i32> {
    std::fs::rename(OsStr::from_bytes(from), OsStr::from_bytes(to)).map_err(|e| errno_of(&e))
}

/// `unlink(path)`.
///
/// # Errors
///
/// The `errno` of the failed call.
pub fn unlink(path: &[u8]) -> Result<(), i32> {
    std::fs::remove_file(OsStr::from_bytes(path)).map_err(|e| errno_of(&e))
}

/// 32 bytes from the operating system as four words, where the C calls
/// `av_random_bytes` of libavutil. `None` if the system has none to give.
#[must_use]
pub fn random_state() -> Option<[u64; 4]> {
    use std::io::Read as _;
    let mut buf = [0_u8; 32];
    let mut file = File::open("/dev/urandom").ok()?;
    file.read_exact(&mut buf).ok()?;
    let mut v = [0_u64; 4];
    for (word, chunk) in v.iter_mut().zip(buf.as_chunks::<8>().0) {
        *word = u64::from_ne_bytes(*chunk);
    }
    Some(v)
}

/// The clock in nanoseconds, for `mp_raw_time_ns`.
#[must_use]
pub fn clock_ns() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(1, |d| {
        d.as_secs()
            .wrapping_mul(1_000_000_000)
            .wrapping_add(u64::from(d.subsec_nanos()))
    })
}

/// `O_NONBLOCK` on Linux.
const O_NONBLOCK: i32 = 0o4000;

/// The pipe of `mp_make_wakeup_pipe` (`osdep/io.c`): both ends
/// non-blocking and close-on-exec.
///
/// The standard library makes a pipe but cannot set `O_NONBLOCK` on it.
/// Opening `/proc/self/fd/N` opens the same pipe again, with the flags the
/// opener asks for, so each end is opened again that way and the first two
/// descriptors are closed. Without `/proc` this fails, which mpv's callers
/// see as they would a failed `pipe()`.
#[derive(Debug)]
pub struct WakeupPipe {
    read: File,
    write: File,
}

/// Opens the pipe end `fd` again, non-blocking.
fn reopen_nonblocking(fd: i32, write: bool) -> Option<File> {
    std::fs::OpenOptions::new()
        .read(!write)
        .write(write)
        .custom_flags(O_NONBLOCK)
        .open(format!("/proc/self/fd/{fd}"))
        .ok()
}

impl WakeupPipe {
    /// `mp_make_wakeup_pipe`; `None` where it returns -1.
    #[must_use]
    pub fn new() -> Option<Self> {
        use std::os::fd::AsRawFd as _;
        let (r, w) = std::io::pipe().ok()?;
        let read = reopen_nonblocking(r.as_raw_fd(), false)?;
        let write = reopen_nonblocking(w.as_raw_fd(), true)?;
        Some(Self { read, write })
    }

    /// The read end, for `poll`.
    #[must_use]
    pub fn read_fd(&self) -> i32 {
        use std::os::fd::AsRawFd as _;
        self.read.as_raw_fd()
    }

    /// `write(fd[1], &(char){0}, 1)`, ignoring the result as mpv does: on a
    /// full pipe it fails with `EAGAIN`.
    pub fn write_byte(&self) {
        let _ = (&self.write).write(&[0]);
    }

    /// Reads 256 bytes at a time until the pipe is empty, as
    /// `mp_cancel_reset` does: it stops at the first result that is not a
    /// positive count, except `EINTR`.
    pub fn drain(&self) {
        use std::io::Read as _;
        let mut buf = [0_u8; 256];
        loop {
            match (&self.read).read(&mut buf) {
                Ok(n) if n > 0 => {}
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                _ => break,
            }
        }
    }
}
