//! The system calls `stream/` makes, on file descriptors as C has them:
//! plain numbers.
//!
//! Each function is one call with C's result convention (-1 for a failed
//! call). The `nix` crate makes the calls, so that this crate needs no
//! `unsafe`.

use std::ffi::OsStr;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};

use nix::fcntl::{FcntlArg, OFlag};
use nix::poll::{PollFd, PollFlags};
use nix::sys::stat::Mode;
use nix::unistd::Whence;

/// `open(path, flags, mode)` on the C string `path`: the descriptor or -1,
/// and `errno` after a failed call.
#[must_use]
pub fn open(path: &[u8], flags: i32, mode: u32) -> (i32, i32) {
    let opened = nix::fcntl::open(
        OsStr::from_bytes(path),
        OFlag::from_bits_truncate(flags),
        Mode::from_bits_truncate(mode),
    );
    match opened {
        Ok(fd) => (fd, 0),
        Err(e) => (-1, e as i32),
    }
}

/// `read(fd, buffer, len)`, with the result as the `int` the C stores it
/// in. `buffer` has room for `len` bytes.
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    reason = "a length that is negative or past the buffer is a bug of the caller, and must \
              panic; the result is at most the length, an i32"
)]
pub fn read(fd: i32, buffer: &mut [u8], len: i32) -> i32 {
    nix::unistd::read(fd, &mut buffer[..len as usize]).map_or(-1, |n| n as i32)
}

/// `write(fd, buffer, len)`, with the result as an `int`.
#[must_use]
#[expect(
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    reason = "a length that is negative or past the buffer is a bug of the caller, and must \
              panic; the result is at most the length, an i32"
)]
pub fn write(fd: i32, buffer: &[u8], len: i32) -> i32 {
    nix::unistd::write(fd, &buffer[..len as usize]).map_or(-1, |n| n as i32)
}

/// `lseek(fd, offset, SEEK_SET)`.
#[must_use]
pub fn lseek_set(fd: i32, offset: i64) -> i64 {
    nix::unistd::lseek(fd, offset, Whence::SeekSet).unwrap_or(-1)
}

/// `lseek(fd, 0, SEEK_END)`.
#[must_use]
pub fn lseek_end(fd: i32) -> i64 {
    nix::unistd::lseek(fd, 0, Whence::SeekEnd).unwrap_or(-1)
}

/// `close(fd)`. The C ignores the result.
pub fn close(fd: i32) {
    let _ = nix::unistd::close(fd);
}

/// `fstat(fd, &st)`: whether it returned 0, `st.st_mode` and `st.st_size`.
#[must_use]
pub fn fstat(fd: i32) -> (bool, u32, i64) {
    nix::sys::stat::fstat(fd).map_or((false, 0, 0), |st| (true, st.st_mode, st.st_size))
}

/// `fcntl(fd, F_GETFD)`.
#[must_use]
pub fn fcntl_getfd(fd: i32) -> i32 {
    nix::fcntl::fcntl(fd, FcntlArg::F_GETFD).unwrap_or(-1)
}

/// `fcntl(fd, F_GETFL)`.
#[must_use]
pub fn fcntl_getfl(fd: i32) -> i32 {
    nix::fcntl::fcntl(fd, FcntlArg::F_GETFL).unwrap_or(-1)
}

/// `fcntl(fd, F_SETFL, val)`. The C ignores the result.
pub fn fcntl_setfl(fd: i32, val: i32) {
    let _ = nix::fcntl::fcntl(fd, FcntlArg::F_SETFL(OFlag::from_bits_truncate(val)));
}

/// The `poll` of `fill_buffer` in `stream_file.c`.
///
/// Waits without a timeout until `fd` or, if it is not negative, `c` is
/// readable, and returns `fds[1].revents & POLLIN`, which is whether `c`
/// is. The C ignores the result of `poll`.
#[must_use]
pub fn poll_in(fd: i32, c: i32) -> bool {
    let mut fds = [
        PollFd::new(fd, PollFlags::POLLIN),
        PollFd::new(c, PollFlags::POLLIN),
    ];
    let polled = if c >= 0 { &mut fds[..] } else { &mut fds[..1] };
    let _ = nix::poll::poll(polled, -1);
    c >= 0
        && fds[1]
            .revents()
            .is_some_and(|r| r.contains(PollFlags::POLLIN))
}

/// `fstatfs(fd, &fs)`: whether it returned 0, and `fs.f_type`.
#[must_use]
pub fn fstatfs_type(fd: i32) -> (bool, i64) {
    nix::sys::statfs::fstatfs(&fd).map_or((false, 0), |fs| (true, fs.filesystem_type().0))
}

/// `getenv(name)` as glibc searches: the value of the first entry of the
/// environment that starts with `name` and a `=`. So a name with a `=` in
/// it can find a variable, and the empty name finds none.
#[must_use]
pub fn getenv(name: &[u8]) -> Option<Vec<u8>> {
    if name.is_empty() {
        return None;
    }
    std::env::vars_os().find_map(|(key, value)| {
        let mut entry = key.into_vec();
        entry.push(b'=');
        entry.extend_from_slice(&value.into_vec());
        let value = entry.strip_prefix(name)?.strip_prefix(b"=")?;
        Some(value.to_vec())
    })
}

/// `mp_strerror(errnum)` of `common/common.h`, which is `strerror_r`.
#[must_use]
pub fn mp_strerror(errnum: i32) -> Vec<u8> {
    let text = std::io::Error::from_raw_os_error(errnum).to_string();
    let suffix = format!(" (os error {errnum})");
    text.strip_suffix(suffix.as_str())
        .unwrap_or(text.as_str())
        .as_bytes()
        .to_vec()
}
