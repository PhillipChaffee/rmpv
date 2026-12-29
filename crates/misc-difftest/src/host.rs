//! The port's host for the tests: the program's own, with the random bytes
//! of `av_random_bytes` fixed where the tests fix the C's
//! (`dt_fix_random_bytes`), and a write that fails where a test asks.

use rmpv_misc::cprintf::CArg;
use rmpv_misc::host::Host;
use rmpv_misc::msg::MpLog;
use rmpv_misc::real::RealHost;

/// [`RealHost`] with two calls the tests set.
///
/// `av_random_bytes` gives `words` (and fails where it is `None`), and
/// the calls of `mp_save_to_file` that `failing` names fail, as on a full
/// disk or where the process is out of memory.
#[derive(Debug, Default)]
pub struct TestHost {
    /// The host every other call goes to.
    pub real: RealHost,
    /// What `av_random_bytes` gives.
    pub words: Option<[u64; 4]>,
    /// The call that fails.
    pub failing: Option<Failing>,
}

/// A call of `mp_save_to_file` a test makes fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failing {
    /// `fdopen` returns NULL.
    Fdopen,
    /// `fwrite` returns 0.
    Fwrite,
    /// `fclose` closes the file and returns -1.
    Fclose,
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
    fn fdopen(&mut self, fd: i32, mode: &[u8]) -> Option<u64> {
        if self.failing == Some(Failing::Fdopen) {
            return None;
        }
        self.real.fdopen(fd, mode)
    }
    fn fwrite(&mut self, data: &[u8], fs: u64) -> usize {
        if self.failing == Some(Failing::Fwrite) {
            return 0;
        }
        self.real.fwrite(data, fs)
    }
    fn fclose(&mut self, fs: u64) -> i32 {
        let r = self.real.fclose(fs);
        if self.failing == Some(Failing::Fclose) {
            return -1;
        }
        r
    }
    fn close(&mut self, fd: i32) -> i32 {
        self.real.close(fd)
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
    fn mp_msg(&mut self, log: &MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        self.real.mp_msg(log, lev, format, args);
    }
}
