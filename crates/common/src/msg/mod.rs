//! Port of mpv's `common/msg.c`, the logger, and the types and constants of
//! `common/msg.h` that the other ported files use.
//!
//! Those files send a message with [`crate::host::Host::mp_msg`], so a file
//! that logs does not depend on how the logger keeps its state.
//!
//! Taking a lock hands the state it guards to the caller, and releasing it
//! gives the state back: [`MsgHost::root_lock`] returns the [`MpLogRoot`]
//! that [`MsgHost::root_unlock`] takes. A function the C calls with the lock
//! held takes that state as `root`, and no function can read the state
//! without the lock. README.md, "msg.c", has the whole map from
//! `struct mp_log_root` to the types of this file.

//!
//! `common/msg.c` is longer than a file of this crate may be, so the module
//! has parts. All functions are `msg::name`, whatever part they are in.

mod control;
mod output;
mod rings;
mod terminal;

pub use control::*;
pub use output::*;
pub use rings::*;
pub use terminal::*;

use rmpv_misc::bstr::{bstr_eatstart0, bstr_xappend, bstr_xappend_asprintf, bstr0};
use rmpv_misc::clib::{strcasecmp, strcmp};
use rmpv_misc::cprintf::CArg;

use crate::host::MsgHost;

/// `MSGL_FATAL`.
pub const MSGL_FATAL: i32 = 0;
/// `MSGL_ERR`.
pub const MSGL_ERR: i32 = 1;
/// `MSGL_WARN`.
pub const MSGL_WARN: i32 = 2;
/// `MSGL_INFO`.
pub const MSGL_INFO: i32 = 3;
/// `MSGL_STATUS`.
pub const MSGL_STATUS: i32 = 4;
/// `MSGL_V`.
pub const MSGL_V: i32 = 5;
/// `MSGL_DEBUG`.
pub const MSGL_DEBUG: i32 = 6;
/// `MSGL_TRACE`.
pub const MSGL_TRACE: i32 = 7;
/// `MSGL_STATS`.
pub const MSGL_STATS: i32 = 8;
/// `MSGL_MAX`.
pub const MSGL_MAX: i32 = MSGL_STATS;
/// `struct mp_log *`: the number of a log in the table of the host.
///
/// A number and not the struct, because every part of mpv keeps such a
/// pointer while the logger changes what it points to. Two equal numbers
/// are two equal pointers.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpLog {
    /// The number: 0 for a log without a root, such as `mp_null_log`, else
    /// the index of the log in [`MpLogRoot::logs`].
    pub id: u64,
}

/// `mp_null_log`, which never outputs anything. Every log made from it is
/// the same log here.
pub const MP_NULL_LOG: MpLog = MpLog { id: 0 };
/// `global->log`, the log `mp_msg_init` makes.
pub const MP_GLOBAL_LOG: MpLog = MpLog { id: 1 };
/// `MP_LOG_BUFFER_MSGL_TERM`: the buffer's level is the terminal's.
pub const MP_LOG_BUFFER_MSGL_TERM: i32 = MSGL_MAX + 1;
/// `MP_LOG_BUFFER_MSGL_LOGFILE`: the terminal's, and at least `MSGL_DEBUG`.
pub const MP_LOG_BUFFER_MSGL_LOGFILE: i32 = MSGL_MAX + 2;
/// `FILE *`: a number, 0 for NULL.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpFile {
    /// The number.
    pub id: u64,
}

/// A NULL `FILE *`.
pub const NO_FILE: MpFile = MpFile { id: 0 };
/// `stdout`.
pub const STDOUT: MpFile = MpFile { id: 1 };
/// `stderr`.
pub const STDERR: MpFile = MpFile { id: 2 };
/// `struct mp_log_buffer *`: a number that the host gives out.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpLogBuffer {
    /// The number.
    pub id: u64,
}

/// `wakeup_cb` and `wakeup_cb_ctx` of `struct mp_log_buffer`.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub enum WakeupCb {
    /// NULL.
    Unset,
    /// [`wakeup_log_file`].
    LogFile,
    /// A callback of a client, by the number the host knows it under.
    Client(u64),
}

/// `struct mp_log_buffer_entry`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpLogBufferEntry {
    /// `prefix`.
    pub prefix: Vec<u8>,
    /// `level`.
    pub level: i32,
    /// `text`.
    pub text: Vec<u8>,
}

/// The fields of `struct mp_log_buffer` that its `lock` guards.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpLogBufferState {
    /// `entries`, a ring of `capacity` slots. A slot without an entry is
    /// `None`; in C it holds what was there before.
    pub entries: Vec<Option<MpLogBufferEntry>>,
    /// `capacity`.
    pub capacity: i32,
    /// `entry0`, the slot of the oldest entry.
    pub entry0: i32,
    /// `num_entries`.
    pub num_entries: i32,
    /// `dropped`, the number of entries that were overwritten.
    pub dropped: u64,
    /// `silent`.
    pub silent: bool,
}

/// An element of `buffers` of `struct mp_log_root`, with the fields of the
/// buffer that the root's lock guards.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct MpLogBufferRef {
    /// The pointer itself.
    pub buffer: MpLogBuffer,
    /// `level`, which never changes.
    pub level: i32,
    /// `wakeup_cb` with its context. The C calls it immutable, but
    /// `mp_msg_log_buffer_new` sets it again for the early buffer.
    pub wakeup_cb: WakeupCb,
}

/// The fields of `struct mp_log`, apart from the two atomic ones.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpLogFields {
    /// Whether `root` is not NULL.
    pub has_root: bool,
    /// `prefix`.
    pub prefix: Option<Vec<u8>>,
    /// `verbose_prefix`, empty for NULL, which only a log without a root
    /// has.
    pub verbose_prefix: Vec<u8>,
    /// `max_level`.
    pub max_level: i32,
    /// `terminal_level`.
    pub terminal_level: i32,
    /// `partial`, the unfinished line of each level.
    pub partial: Vec<Vec<u8>>,
}

/// The fields of `struct mp_log_root` that its `lock` guards.
#[expect(clippy::struct_excessive_bools, reason = "the C's fields, one for one")]
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpLogRoot {
    /// Every `struct mp_log` of this root; an [`MpLog`] is the index. The
    /// first is `mp_null_log`.
    pub logs: Vec<MpLogFields>,
    /// `msg_levels`: a module, its level, the next module, and so on.
    pub msg_levels: Vec<Vec<u8>>,
    /// `use_terminal`.
    pub use_terminal: bool,
    /// `module`.
    pub module: bool,
    /// `show_time`.
    pub show_time: bool,
    /// `blank_lines`.
    pub blank_lines: i32,
    /// `status_lines`.
    pub status_lines: i32,
    /// `color`, by file descriptor.
    pub color: [bool; 3],
    /// `isatty`, by file descriptor.
    pub isatty: [bool; 3],
    /// `verbose`.
    pub verbose: i32,
    /// `really_quiet`.
    pub really_quiet: bool,
    /// `force_stderr`.
    pub force_stderr: bool,
    /// `buffers`.
    pub buffers: Vec<MpLogBufferRef>,
    /// `early_buffer`.
    pub early_buffer: Option<MpLogBuffer>,
    /// `early_filebuffer`.
    pub early_filebuffer: Option<MpLogBuffer>,
    /// `stats_file`.
    pub stats_file: MpFile,
    /// `buffer`, the message being written.
    pub buffer: Vec<u8>,
    /// `term_msg`.
    pub term_msg: Vec<u8>,
    /// `term_msg_tmp`.
    pub term_msg_tmp: Vec<u8>,
    /// `status_line`, the last status message.
    pub status_line: Vec<u8>,
    /// `status_log`, [`MP_NULL_LOG`] for NULL.
    pub status_log: MpLog,
    /// `term_status_msg`.
    pub term_status_msg: Vec<u8>,
    /// `module_indent`. The C lists it under `log_file_lock`, but only
    /// `pretty_print_module` uses it, with `lock` held.
    pub module_indent: i32,
}

/// The fields of `struct mp_log_root` that only the thread which called
/// `mp_msg_init` uses, and `global->log`. The functions that the C allows on
/// that thread alone take it.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MpLogOwner {
    /// `global->log`, [`MP_NULL_LOG`] for NULL.
    pub log: MpLog,
    /// `log_path`.
    pub log_path: Option<Vec<u8>>,
    /// `stats_path`.
    pub stats_path: Option<Vec<u8>>,
    /// `log_file_buffer`.
    pub log_file_buffer: Option<MpLogBuffer>,
}

/// The fields of `struct MPOpts` that the logger reads.
#[expect(clippy::struct_excessive_bools, reason = "the C's fields, one for one")]
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct MsgOpts {
    /// `verbose`.
    pub verbose: i32,
    /// `msg_really_quiet`.
    pub msg_really_quiet: bool,
    /// `msg_module`.
    pub msg_module: bool,
    /// `use_terminal`.
    pub use_terminal: bool,
    /// `msg_time`.
    pub msg_time: bool,
    /// `msg_color`.
    pub msg_color: bool,
    /// `msg_levels`.
    pub msg_levels: Vec<Vec<u8>>,
    /// `log_file`.
    pub log_file: Option<Vec<u8>>,
    /// `dump_stats`.
    pub dump_stats: Option<Vec<u8>>,
}

/// Appends a formatted text whose format fails only on a text longer than
/// `INT_MAX`.
pub(super) fn appendf(s: &mut Vec<u8>, fmt: &[u8], args: &[CArg<'_>]) {
    let _ = bstr_xappend_asprintf(s, fmt, args);
}

/// `MPMAX` of two `int`.
pub(super) fn max(a: i32, b: i32) -> i32 {
    if a > b { a } else { b }
}

/// `match_mod`.
#[must_use]
pub fn match_mod(name: &[u8], module: &[u8]) -> bool {
    if strcmp(module, b"all") == 0 {
        return true;
    }
    let (found, rest) = bstr_eatstart0(bstr0(name), module);
    if !found {
        return false;
    }
    let (slash, rest) = bstr_eatstart0(rest, b"/");
    slash || rest.is_empty()
}

/// The loop of `update_loglevel` over `msg_levels`: the level of the last
/// entry that matches, or `level`.
fn configured_level(msg_levels: &[Vec<u8>], name: &[u8], level: i32) -> i32 {
    let mut level = level;
    let mut n = 0;
    while n < msg_levels.len() {
        if match_mod(name, &msg_levels[n]) {
            level = mp_msg_find_level(&msg_levels[n + 1]);
        }
        n += 2;
    }
    level
}

/// The loop of `update_loglevel` over `buffers`.
fn buffers_level(buffers: &[MpLogBufferRef], level: i32) -> i32 {
    let mut level = level;
    let mut n = 0;
    while n < buffers.len() {
        let mut buffer_level = buffers[n].level;
        if buffer_level == MP_LOG_BUFFER_MSGL_LOGFILE {
            buffer_level = MSGL_DEBUG;
        }
        if buffer_level != MP_LOG_BUFFER_MSGL_TERM {
            level = max(level, buffer_level);
        }
        n += 1;
    }
    level
}

/// `update_loglevel`.
pub fn update_loglevel<H: MsgHost>(h: &mut H, log: MpLog) {
    let mut root = h.root_lock();
    let i = log.id as usize;
    let mut level = MSGL_STATUS + root.verbose;
    if root.really_quiet {
        level = -1;
    }
    level = configured_level(&root.msg_levels, &root.logs[i].verbose_prefix, level);
    root.logs[i].terminal_level = level;
    level = buffers_level(&root.buffers, level);
    if h.log_file().id != 0 {
        level = max(level, MSGL_DEBUG);
    }
    if root.stats_file.id != 0 {
        level = max(level, MSGL_STATS);
    }
    let max_level = root.logs[i].max_level;
    if level > max_level {
        level = max_level;
    }
    h.log_level_store_relaxed(log, level);
    let counter = h.root_reload_counter();
    h.log_reload_counter_store(log, counter);
    h.root_unlock(root);
}

/// `mp_msg_set_max_level`.
pub fn mp_msg_set_max_level<H: MsgHost>(h: &mut H, log: MpLog, lev: i32) {
    if log.id == 0 {
        return;
    }
    let mut root = h.root_lock();
    let low = if lev < -1 { -1 } else { lev };
    root.logs[log.id as usize].max_level = if low > MSGL_MAX { MSGL_MAX } else { low };
    h.root_unlock(root);
    update_loglevel(h, log);
}

/// `mp_msg_level`. C leaves open which of the two counters is read first.
pub fn mp_msg_level<H: MsgHost>(h: &mut H, log: MpLog) -> i32 {
    if log.id == 0 {
        return -1;
    }
    if h.log_reload_counter_relaxed(log) != h.root_reload_counter_relaxed() {
        update_loglevel(h, log);
    }
    h.log_level_relaxed(log)
}

/// `mp_msg_test`.
pub fn mp_msg_test<H: MsgHost>(h: &mut H, log: MpLog, lev: i32) -> bool {
    lev <= mp_msg_level(h, log)
}

/// `destroy_log`. It runs when the memory of the log is freed.
pub fn destroy_log(log: &mut MpLogFields) {
    log.partial = Vec::new();
}

/// A zeroed `struct mp_log`, which is what `mp_null_log` points to.
#[must_use]
pub fn null_log() -> MpLogFields {
    MpLogFields {
        has_root: false,
        prefix: None,
        verbose_prefix: Vec::new(),
        max_level: 0,
        terminal_level: 0,
        partial: Vec::new(),
    }
}

/// An empty `partial`.
fn no_partial() -> Vec<Vec<u8>> {
    let mut partial = Vec::new();
    let mut n = 0;
    while n < MSGL_MAX + 1 {
        partial.push(Vec::new());
        n += 1;
    }
    partial
}

/// `parent->prefix ? "parent->prefix/name" : "name"`.
fn join_prefix(parent: &Option<Vec<u8>>, name: &[u8]) -> Vec<u8> {
    let mut s = Vec::new();
    if let Some(p) = parent {
        bstr_xappend(&mut s, bstr0(p));
        bstr_xappend(&mut s, b"/");
    }
    bstr_xappend(&mut s, bstr0(name));
    s
}

/// `mp_log_new`. Returns the new log; its number is the host's to give.
/// Like the C it takes no lock: it reads only what never changes.
#[must_use]
pub fn mp_log_new(parent: &MpLogFields, name: Option<&[u8]>) -> MpLogFields {
    let mut log = null_log();
    if !parent.has_root {
        return log;
    }
    log.has_root = true;
    log.max_level = MSGL_MAX;
    log.partial = no_partial();
    match name {
        Some(name) => set_prefixes(&mut log, parent, bstr0(name)),
        None => {
            log.prefix = match &parent.prefix {
                Some(p) => Some(p.to_vec()),
                None => None,
            };
            log.verbose_prefix = parent.verbose_prefix.to_vec();
        }
    }
    log
}

/// The part of `mp_log_new` for a name that is not NULL.
fn set_prefixes(log: &mut MpLogFields, parent: &MpLogFields, name: &[u8]) {
    let (hidden, rest) = bstr_eatstart0(name, b"!");
    let (absolute, rest) = if hidden {
        (false, rest)
    } else {
        bstr_eatstart0(name, b"/")
    };
    let prefix = if absolute {
        rest.to_vec()
    } else {
        join_prefix(&parent.prefix, rest)
    };
    if !hidden && !prefix.is_empty() {
        log.prefix = Some(prefix);
    }
    log.verbose_prefix = join_prefix(&parent.prefix, rest);
    if log.verbose_prefix.is_empty() {
        log.verbose_prefix = b"global".to_vec();
    }
}

/// `mp_msg`, with the variadic arguments in `args`.
pub fn mp_msg<H: MsgHost>(h: &mut H, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
    mp_msg_va(h, log, lev, format, args);
}

/// `mp_log_levels[n]`. A copy, because Aeneas does not return a constant by
/// reference from a `match`.
///
/// # Panics
///
/// Outside the table.
#[must_use]
pub fn mp_log_levels(n: i32) -> Vec<u8> {
    match n {
        MSGL_FATAL => b"fatal".to_vec(),
        MSGL_ERR => b"error".to_vec(),
        MSGL_WARN => b"warn".to_vec(),
        MSGL_INFO => b"info".to_vec(),
        MSGL_STATUS => b"status".to_vec(),
        MSGL_V => b"v".to_vec(),
        MSGL_DEBUG => b"debug".to_vec(),
        MSGL_TRACE => b"trace".to_vec(),
        MSGL_STATS => b"stats".to_vec(),
        _ => unreachable!(),
    }
}

/// `mp_mpv_log_levels`: the `MPV_LOG_LEVEL_*` of each level, 0 for the two
/// that clients never see.
pub const MP_MPV_LOG_LEVELS: [i32; 9] = [10, 20, 30, 40, 0, 50, 60, 70, 0];
/// `mp_msg_find_level`.
#[must_use]
pub fn mp_msg_find_level(s: &[u8]) -> i32 {
    let mut n = 0;
    while n < MSGL_MAX + 1 {
        if strcasecmp(s, &mp_log_levels(n)) == 0 {
            return n;
        }
        n += 1;
    }
    -1
}
