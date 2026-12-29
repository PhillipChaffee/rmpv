//! What `misc/` calls outside itself: the system calls, `errno`, the C
//! library's files, libavutil's random bytes, mpv's clock and its logger.
//!
//! Each is a method of [`Host`], named after the C function it stands for.
//! A function of the port that reaches one takes the host as its first
//! parameter, `h: &mut H`, before the parameters of the C function. Aeneas
//! translates the trait to a structure with one field per method and such a
//! function to one that takes an instance of it, so the translation names
//! no code outside the port and has no axiom for it.
//! [`crate::real::RealHost`] is the implementation the program runs.
//!
//! `errno` belongs to the world: a method that fails sets it, as the C
//! call does, and the port reads it back with [`Host::errno`] where the C
//! reads `errno`.

use crate::cprintf::CArg;
use crate::msg::MpLog;

/// The world outside `misc/`. Every method may change it.
pub trait Host {
    /// `errno`.
    fn errno(&mut self) -> i32;
    /// `errno = value`.
    fn set_errno(&mut self, value: i32);
    /// `getenv(name)` on the C string `name`.
    fn getenv(&mut self, name: &[u8]) -> Option<Vec<u8>>;
    /// `stat(path, &st)` on the C string `path`: whether it returned 0,
    /// and `st.st_mode`, `st.st_dev` and `st.st_ino` (0 where it failed).
    fn stat(&mut self, path: &[u8]) -> (bool, u32, u64, u64);
    /// `getcwd(buf, size)`: the path, where it fits in `size` bytes with
    /// its NUL; `None` where the C returns NULL.
    fn getcwd(&mut self, size: usize) -> Option<Vec<u8>>;
    /// `realpath(path, NULL)` on the C string `path`.
    fn realpath(&mut self, path: &[u8]) -> Option<Vec<u8>>;
    /// `mkdir(path, mode)` on the C string `path`.
    fn mkdir(&mut self, path: &[u8], mode: u32) -> i32;
    /// `open(path, flags, mode)` on the C string `path`: the descriptor or
    /// -1.
    fn open(&mut self, path: &[u8], flags: i32, mode: u32) -> i32;
    /// `fdopen(fd, mode)` on the C string `mode`: a number for the `FILE`,
    /// or `None` where the C returns NULL.
    fn fdopen(&mut self, fd: i32, mode: &[u8]) -> Option<u64>;
    /// `fwrite(data, data.len(), 1, fs)` on the `FILE` that `fs` stands
    /// for: 1, or 0 where not all of `data` was written.
    fn fwrite(&mut self, data: &[u8], fs: u64) -> usize;
    /// `fclose(fs)` on the `FILE` that `fs` stands for.
    fn fclose(&mut self, fs: u64) -> i32;
    /// `close(fd)`.
    fn close(&mut self, fd: i32) -> i32;
    /// `rename(from, to)` on two C strings.
    fn rename(&mut self, from: &[u8], to: &[u8]) -> i32;
    /// `unlink(path)` on the C string `path`.
    fn unlink(&mut self, path: &[u8]) -> i32;
    /// `av_random_bytes(buf, 32)` into the four words of an
    /// `mp_rand_state`: the words, or `None` where it returns an error.
    fn av_random_bytes(&mut self) -> Option<[u64; 4]>;
    /// `mp_raw_time_ns()`.
    fn mp_raw_time_ns(&mut self) -> u64;
    /// `mp_msg(log, lev, format, ...)`, with the variadic arguments in
    /// `args`.
    fn mp_msg(&mut self, log: &MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]);
}
