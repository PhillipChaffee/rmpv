//! The port's host for the tests: the program's own, with the random bytes
//! of `av_random_bytes` fixed where the tests fix the C's
//! (`dt_fix_random_bytes`), and a write that fails where a test asks.

use rmpv_misc::host::Host;
use rmpv_misc::real::RealHost;

/// [`RealHost`] with two calls the tests set.
///
/// `av_random_bytes` gives `words` (and fails where it is `None`), and
/// `write_and_close` fails after closing the descriptor where `fail_writes`
/// is set, as `fwrite` or `fclose` does on a full disk.
#[derive(Debug, Default)]
pub struct TestHost {
    /// The host every other call goes to.
    pub real: RealHost,
    /// What `av_random_bytes` gives.
    pub words: Option<[u64; 4]>,
    /// Whether `write_and_close` fails.
    pub fail_writes: bool,
}

impl Host for TestHost {
    fn errno(&mut self) -> i32 {
        self.real.errno()
    }
    fn set_errno(&mut self, value: i32) {
        self.real.set_errno(value);
    }
    fn getenv(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        self.real.getenv(name)
    }
    fn stat(&mut self, path: &[u8]) -> (bool, u32, u64, u64) {
        self.real.stat(path)
    }
    fn getcwd(&mut self, size: usize) -> Option<Vec<u8>> {
        self.real.getcwd(size)
    }
    fn realpath(&mut self, path: &[u8]) -> Option<Vec<u8>> {
        self.real.realpath(path)
    }
    fn mkdir(&mut self, path: &[u8], mode: u32) -> i32 {
        self.real.mkdir(path, mode)
    }
    fn open(&mut self, path: &[u8], flags: i32, mode: u32) -> i32 {
        self.real.open(path, flags, mode)
    }
    fn write_and_close(&mut self, fd: i32, data: &[u8]) -> bool {
        if self.fail_writes {
            self.real.write_and_close(fd, &[]);
            return false;
        }
        self.real.write_and_close(fd, data)
    }
    fn rename(&mut self, from: &[u8], to: &[u8]) -> i32 {
        self.real.rename(from, to)
    }
    fn unlink(&mut self, path: &[u8]) -> i32 {
        self.real.unlink(path)
    }
    fn av_random_bytes(&mut self) -> Option<[u64; 4]> {
        self.words
    }
    fn mp_raw_time_ns(&mut self) -> u64 {
        self.real.mp_raw_time_ns()
    }
}
