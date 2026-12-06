//! What `misc/` calls outside itself: the system calls, `errno`,
//! libavutil's random bytes and mpv's clock.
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
    /// What `mp_save_to_file` does with the descriptor `fd` it opened:
    /// `fdopen(fd, "wb")`, then `fwrite(data, size, 1, fs)` where `data`
    /// is not empty, then `fclose(fs)`; `close(fd)` instead where `fdopen`
    /// fails. Whether `fdopen` worked, the write wrote its item and
    /// `fclose` returned 0.
    fn write_and_close(&mut self, fd: i32, data: &[u8]) -> bool;
    /// `rename(from, to)` on two C strings.
    fn rename(&mut self, from: &[u8], to: &[u8]) -> i32;
    /// `unlink(path)` on the C string `path`.
    fn unlink(&mut self, path: &[u8]) -> i32;
    /// `av_random_bytes(buf, 32)` into the four words of an
    /// `mp_rand_state`: the words, or `None` where it returns an error.
    fn av_random_bytes(&mut self) -> Option<[u64; 4]>;
    /// `mp_raw_time_ns()`.
    fn mp_raw_time_ns(&mut self) -> u64;
}
