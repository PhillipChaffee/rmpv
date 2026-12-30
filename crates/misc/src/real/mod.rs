//! The host the program runs: [`RealHost`], which implements
//! [`crate::host::Host`] with the system calls of [`os`].
//!
//! `translate.sh` excludes the module; the translated port reaches it only
//! through the trait.

pub mod os;

use std::collections::BTreeMap;

use crate::cprintf::{CArg, vsnprintf};
use crate::host::Host;
use crate::msg::MpLog;

/// One message of [`Host::mp_msg`], as [`RealHost::take_captured`] returns
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The name of the log it was sent to.
    pub prefix: Vec<u8>,
    /// Its `MSGL_*` level.
    pub level: i32,
    /// The formatted text.
    pub text: Vec<u8>,
}

/// The host of the program. It keeps `errno` as the last failed call left
/// it, or as the port set it, and the files that are open.
///
/// mpv's logger is not ported: a message is formatted as `printf` would and
/// kept where [`RealHost::capture`] turned that on, and dropped elsewhere.
#[derive(Debug, Default)]
pub struct RealHost {
    errno: i32,
    files: BTreeMap<u64, os::CFile>,
    last_file: u64,
    captured: Option<Vec<Message>>,
}

impl RealHost {
    /// A host whose `errno` is 0.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            errno: 0,
            files: BTreeMap::new(),
            last_file: 0,
            captured: None,
        }
    }

    /// Keeps the messages from here on.
    pub fn capture(&mut self) {
        self.captured = Some(Vec::new());
    }

    /// Takes the messages kept since the last call.
    pub fn take_captured(&mut self) -> Vec<Message> {
        self.captured
            .as_mut()
            .map(core::mem::take)
            .unwrap_or_default()
    }

    /// The result of a call that returns -1 on failure, keeping its `errno`.
    const fn status(&mut self, r: Result<(), i32>) -> i32 {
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

    fn fdopen(&mut self, fd: i32, mode: &[u8]) -> Option<u64> {
        // `misc/` opens files for writing only.
        debug_assert_eq!(mode, b"wb");
        match os::CFile::for_writing(fd) {
            Ok(file) => {
                self.last_file += 1;
                self.files.insert(self.last_file, file);
                Some(self.last_file)
            }
            Err(e) => {
                self.errno = e;
                None
            }
        }
    }

    fn fwrite(&mut self, data: &[u8], fs: u64) -> usize {
        let Some(file) = self.files.get_mut(&fs) else {
            return 0;
        };
        match file.write(data) {
            Ok(()) => 1,
            Err(e) => {
                self.errno = e;
                0
            }
        }
    }

    fn fclose(&mut self, fs: u64) -> i32 {
        let Some(file) = self.files.remove(&fs) else {
            return -1;
        };
        let r = file.close();
        self.status(r)
    }

    fn close(&mut self, fd: i32) -> i32 {
        let r = os::close(fd);
        self.status(r)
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

    fn mp_msg(&mut self, log: &MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        if let Some(list) = &mut self.captured {
            list.push(Message {
                prefix: log.prefix.clone(),
                level: lev,
                text: vsnprintf(format, args).unwrap_or_default(),
            });
        }
    }
}
