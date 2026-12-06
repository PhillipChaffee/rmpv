//! The host the program runs: [`RealHost`], which implements
//! [`crate::host::Host`] with the system calls of [`os`].
//!
//! `translate.sh` excludes the module; the translated port reaches it only
//! through the trait.

pub mod os;

use crate::host::Host;

/// The host of the program. It keeps `errno` as the last failed call left
/// it, or as the port set it.
#[derive(Debug, Default)]
pub struct RealHost {
    errno: i32,
}

impl RealHost {
    /// A host whose `errno` is 0.
    #[must_use]
    pub const fn new() -> Self {
        Self { errno: 0 }
    }

    /// The result of a call that returns -1 on failure, keeping its `errno`.
    fn status(&mut self, r: Result<(), i32>) -> i32 {
        match r {
            Ok(()) => 0,
            Err(e) => {
                self.errno = e;
                -1
            }
        }
    }
}

impl Host for RealHost {
    fn errno(&mut self) -> i32 {
        self.errno
    }

    fn set_errno(&mut self, value: i32) {
        self.errno = value;
    }

    fn getenv(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        os::getenv(name)
    }

    fn stat(&mut self, path: &[u8]) -> (bool, u32, u64, u64) {
        match os::stat(path) {
            Ok(st) => (true, st.0, st.1, st.2),
            Err(e) => {
                self.errno = e;
                (false, 0, 0, 0)
            }
        }
    }

    fn getcwd(&mut self, size: usize) -> Option<Vec<u8>> {
        match os::getcwd(size) {
            Ok(wd) => Some(wd),
            Err(e) => {
                self.errno = e;
                None
            }
        }
    }

    fn realpath(&mut self, path: &[u8]) -> Option<Vec<u8>> {
        match os::realpath(path) {
            Ok(p) => Some(p),
            Err(e) => {
                self.errno = e;
                None
            }
        }
    }

    fn mkdir(&mut self, path: &[u8], mode: u32) -> i32 {
        let r = os::mkdir(path, mode);
        self.status(r)
    }

    fn open(&mut self, path: &[u8], flags: i32, mode: u32) -> i32 {
        match os::open(path, flags, mode) {
            Ok(fd) => fd,
            Err(e) => {
                self.errno = e;
                -1
            }
        }
    }

    fn write_and_close(&mut self, fd: i32, data: &[u8]) -> bool {
        os::write_and_close(fd, data)
    }

    fn rename(&mut self, from: &[u8], to: &[u8]) -> i32 {
        let r = os::rename(from, to);
        self.status(r)
    }

    fn unlink(&mut self, path: &[u8]) -> i32 {
        let r = os::unlink(path);
        self.status(r)
    }

    fn av_random_bytes(&mut self) -> Option<[u64; 4]> {
        os::random_state()
    }

    fn mp_raw_time_ns(&mut self) -> u64 {
        os::clock_ns()
    }
}
