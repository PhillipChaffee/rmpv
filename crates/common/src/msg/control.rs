//! The part of `common/msg.c` for the program itself: start and end of the
//! logger, its options, the log file with its thread, and the early buffers.

use rmpv_misc::bstr::bstr0;
use rmpv_misc::clib::strcmp;
use rmpv_misc::cprintf::CArg;

use super::terminal::{STDERR_FILENO, STDOUT_FILENO, print_restore_cursor};
use super::{
    MP_GLOBAL_LOG, MP_LOG_BUFFER_MSGL_LOGFILE, MP_LOG_BUFFER_MSGL_TERM, MP_NULL_LOG, MSGL_ERR,
    MSGL_STATUS, MpFile, MpLogBuffer, MpLogBufferEntry, MpLogFields, MpLogOwner, MpLogRoot,
    MsgOpts, NO_FILE, WakeupCb, mp_log_levels, mp_log_new, mp_msg, mp_msg_flush_status_line,
    mp_msg_log_buffer_destroy, mp_msg_log_buffer_new, mp_msg_log_buffer_read, null_log,
    term_msg_fileno, term_msg_fp,
};
use crate::host::MsgHost;

/// `FILE_BUF`.
const FILE_BUF: i32 = 100;

/// `EARLY_TERM_BUF`.
const EARLY_TERM_BUF: i32 = 100;

/// `EARLY_FILE_BUF`.
const EARLY_FILE_BUF: i32 = 5000;

/// `mp_msg_init`.
///
/// # Panics
///
/// Where the C fails `mp_assert`: with a log that exists already.
pub fn mp_msg_init<H: MsgHost>(h: &mut H, global: &mut MpLogOwner) {
    assert!(global.log.id == 0);
    let mut dummy = null_log();
    dummy.has_root = true;
    let mut logs = Vec::new();
    logs.push(null_log());
    logs.push(mp_log_new(&dummy, Some(b"")));
    h.root_reload_counter_init(1);
    h.root_lock_init(new_root(logs));
    h.log_file_lock_init(false);
    h.log_file_wakeup_init();
    global.log = MP_GLOBAL_LOG;
}

/// The root that `mp_msg_init` makes, with the logs it has.
#[must_use]
pub fn new_root(logs: Vec<MpLogFields>) -> MpLogRoot {
    MpLogRoot {
        logs,
        msg_levels: Vec::new(),
        use_terminal: false,
        module: false,
        show_time: false,
        blank_lines: 0,
        status_lines: 0,
        color: [false, false, false],
        isatty: [false, false, false],
        verbose: 0,
        really_quiet: false,
        force_stderr: false,
        buffers: Vec::new(),
        early_buffer: None,
        early_filebuffer: None,
        stats_file: NO_FILE,
        buffer: Vec::new(),
        term_msg: Vec::new(),
        term_msg_tmp: Vec::new(),
        status_line: Vec::new(),
        status_log: MP_NULL_LOG,
        term_status_msg: Vec::new(),
        module_indent: 0,
    }
}

/// The owner's fields before `mp_msg_init`.
#[must_use]
pub fn new_owner() -> MpLogOwner {
    MpLogOwner {
        log: MP_NULL_LOG,
        log_path: None,
        stats_path: None,
        log_file_buffer: None,
    }
}

/// `fprintf(f, "[%8.3f][%c][%s] %s", time, ...)` of an entry.
fn print_entry<H: MsgHost>(h: &mut H, f: MpFile, time: u64, e: &MpLogBufferEntry) {
    h.fprintf(
        f,
        b"[%8.3f][%c][%s] %s",
        &[
            CArg::Double(time),
            CArg::Int(mp_log_levels(e.level)[0] as i32),
            CArg::Str(Some(&e.prefix)),
            CArg::Str(Some(&e.text)),
        ],
    );
}

/// `log_file_thread`. `log_file_buffer` and `log_file` are fields of the root
/// that stay as they are while the thread runs.
pub fn log_file_thread<H: MsgHost>(h: &mut H, log_file_buffer: MpLogBuffer, log_file: MpFile) {
    h.mp_thread_set_name(b"log");
    let mut active = h.log_file_lock();
    while active {
        active = match mp_msg_log_buffer_read(h, log_file_buffer) {
            Some(e) => {
                h.log_file_unlock(active);
                let now = h.mp_time_sec();
                print_entry(h, log_file, now, &e);
                h.fflush(log_file);
                let active = h.log_file_lock();
                h.log_file_wakeup_broadcast();
                active
            }
            None => h.log_file_wakeup_wait(active),
        };
    }
    h.log_file_unlock(active);
}

/// `wakeup_log_file`.
pub fn wakeup_log_file<H: MsgHost>(h: &mut H) {
    let active = h.log_file_lock();
    h.log_file_wakeup_broadcast();
    h.log_file_unlock(active);
}

/// `terminate_log_file_thread`. Messages that are still in the buffer are
/// lost, as in the C.
pub fn terminate_log_file_thread<H: MsgHost>(h: &mut H, global: &mut MpLogOwner) {
    let wait_terminate = h.log_file_lock();
    if wait_terminate {
        h.log_file_wakeup_broadcast();
    }
    h.log_file_unlock(false);
    if wait_terminate {
        h.log_file_thread_join();
    }
    mp_msg_log_buffer_destroy(h, global.log_file_buffer);
    global.log_file_buffer = None;
    let log_file = h.log_file();
    if log_file.id != 0 {
        h.fclose(log_file);
    }
    h.set_log_file(NO_FILE);
}

/// `check_new_path`. `None` is a NULL `opt`.
pub fn check_new_path<H: MsgHost>(
    h: &mut H,
    opt: Option<&[u8]>,
    current_path: &mut Option<Vec<u8>>,
) -> bool {
    let new_path = path_or_empty(&h.mp_get_user_path(opt));
    let old_path = path_or_empty(current_path);
    if strcmp(&old_path, &new_path) == 0 {
        return false;
    }
    *current_path = if new_path.is_empty() {
        None
    } else {
        Some(new_path)
    };
    true
}

/// The view of an optional C string.
fn view(s: &Option<Vec<u8>>) -> Option<&[u8]> {
    match s {
        Some(s) => Some(&s[..]),
        None => None,
    }
}

/// `path ? path : ""`.
fn path_or_empty(path: &Option<Vec<u8>>) -> Vec<u8> {
    match path {
        Some(p) => bstr0(p).to_vec(),
        None => Vec::new(),
    }
}

/// `m_option_type_msglevels.copy(NULL, &dst, &src)` to an empty `dst`.
fn copy_msg_levels(src: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut dst = Vec::new();
    let mut n = 0;
    while n < src.len() {
        dst.push(src[n].to_vec());
        n += 1;
    }
    dst
}

/// `mp_msg_update_msglevels`.
pub fn mp_msg_update_msglevels<H: MsgHost>(h: &mut H, global: &mut MpLogOwner, opts: &MsgOpts) {
    let mut root = h.root_lock();
    root.verbose = opts.verbose;
    root.really_quiet = opts.msg_really_quiet;
    root.module = opts.msg_module;
    root.use_terminal = opts.use_terminal;
    root.show_time = opts.msg_time;
    if root.really_quiet {
        root.status_lines = 0;
    }
    if root.use_terminal {
        update_isatty(h, &mut root, STDOUT_FILENO, opts.msg_color);
        update_isatty(h, &mut root, STDERR_FILENO, opts.msg_color);
    }
    root.msg_levels = copy_msg_levels(&opts.msg_levels);
    h.root_reload_counter_add(1);
    h.root_unlock(root);

    if new_log_path(h, global, opts) {
        change_log_file(h, global);
    }
    if new_stats_path(h, global, opts) {
        change_stats_file(h, global);
    }
}

/// `check_new_path(global, opts->log_file, &root->log_path)`.
fn new_log_path<H: MsgHost>(h: &mut H, global: &mut MpLogOwner, opts: &MsgOpts) -> bool {
    check_new_path(h, view(&opts.log_file), &mut global.log_path)
}

/// `check_new_path(global, opts->dump_stats, &root->stats_path)`.
fn new_stats_path<H: MsgHost>(h: &mut H, global: &mut MpLogOwner, opts: &MsgOpts) -> bool {
    check_new_path(h, view(&opts.dump_stats), &mut global.stats_path)
}

/// The body of the loop of `mp_msg_update_msglevels` over the two outputs.
fn update_isatty<H: MsgHost>(h: &mut H, root: &mut MpLogRoot, fd: i32, msg_color: bool) {
    let tty = h.isatty(fd);
    root.isatty[fd as usize] = tty;
    root.color[fd as usize] = msg_color && tty;
}

/// The part of `mp_msg_update_msglevels` for a new `--log-file`.
fn change_log_file<H: MsgHost>(h: &mut H, global: &mut MpLogOwner) {
    terminate_log_file_thread(h, global);
    let path = match &global.log_path {
        Some(p) => p.to_vec(),
        None => return,
    };
    let log_file = h.fopen(&path, b"wb");
    h.set_log_file(log_file);
    if log_file.id == 0 {
        mp_msg(
            h,
            global.log,
            MSGL_ERR,
            b"Failed to open log file '%s'\n",
            &[CArg::Str(Some(&path))],
        );
        return;
    }
    flush_early_filebuffer(h, log_file);
    let buffer = mp_msg_log_buffer_new(h, FILE_BUF, MP_LOG_BUFFER_MSGL_LOGFILE, WakeupCb::LogFile);
    global.log_file_buffer = Some(buffer);
    h.set_log_file_thread_active(true);
    if h.log_file_thread_create(buffer, log_file) != 0 {
        h.set_log_file_thread_active(false);
        terminate_log_file_thread(h, global);
    }
}

/// The part of `mp_msg_update_msglevels` that moves the messages from before
/// the log file to it.
///
/// It is done before the log file's own buffer exists, because the early
/// buffer has no thread that empties it, and a message that waits for room
/// could then wait for ever.
fn flush_early_filebuffer<H: MsgHost>(h: &mut H, log_file: MpFile) {
    let mut root = h.root_lock();
    let earlybuf = root.early_filebuffer;
    root.early_filebuffer = None;
    h.root_unlock(root);
    if let Some(buffer) = earlybuf {
        let mut more = true;
        while more {
            more = match mp_msg_log_buffer_read(h, buffer) {
                Some(e) => {
                    print_entry(h, log_file, 0, &e);
                    true
                }
                None => false,
            };
        }
        mp_msg_log_buffer_destroy(h, Some(buffer));
    }
}

/// The part of `mp_msg_update_msglevels` for a new `--dump-stats`.
fn change_stats_file<H: MsgHost>(h: &mut H, global: &MpLogOwner) {
    let path = path_or_empty(&global.stats_path);
    let mut root = h.root_lock();
    if root.stats_file.id != 0 {
        h.fclose(root.stats_file);
    }
    root.stats_file = NO_FILE;
    let open_error = open_stats_file(h, &mut root, &path);
    h.root_unlock(root);
    if open_error {
        mp_msg(
            h,
            global.log,
            MSGL_ERR,
            b"Failed to open stats file '%s'\n",
            &[CArg::Str(Some(&path))],
        );
    }
}

/// Opens the stats file, if there is a path: whether that failed.
fn open_stats_file<H: MsgHost>(h: &mut H, root: &mut MpLogRoot, path: &[u8]) -> bool {
    if path.is_empty() {
        return false;
    }
    root.stats_file = h.fopen(path, b"wb");
    root.stats_file.id == 0
}

/// `mp_msg_force_stderr`.
pub fn mp_msg_force_stderr<H: MsgHost>(h: &mut H, force_stderr: bool) {
    let mut root = h.root_lock();
    root.force_stderr = force_stderr;
    h.root_unlock(root);
}

/// `mp_msg_has_log_file`.
pub fn mp_msg_has_log_file<H: MsgHost>(h: &mut H) -> bool {
    h.log_file().id != 0
}

/// `mp_msg_uninit`.
///
/// The C reads the root without its lock here, because no other thread may
/// use the log any more; that is [`MsgHost::root_take`].
///
/// # Panics
///
/// Where the C fails `mp_assert`: with a log buffer left.
pub fn mp_msg_uninit<H: MsgHost>(h: &mut H, global: &mut MpLogOwner) {
    mp_msg_flush_status_line(h, global.log, true);
    let root = h.root_take();
    if root.really_quiet && root.isatty[term_msg_fileno(&root, MSGL_STATUS) as usize] {
        h.terminal_lock_output();
        print_restore_cursor(h, term_msg_fp(&root, MSGL_STATUS));
        h.terminal_unlock_output();
    }
    let early_buffer = root.early_buffer;
    let early_filebuffer = root.early_filebuffer;
    h.root_put(root);
    terminate_log_file_thread(h, global);
    mp_msg_log_buffer_destroy(h, early_buffer);
    mp_msg_log_buffer_destroy(h, early_filebuffer);
    let root = h.root_take();
    assert!(root.buffers.is_empty());
    if root.stats_file.id != 0 {
        h.fclose(root.stats_file);
    }
    global.stats_path = None;
    global.log_path = None;
    h.root_lock_destroy(root);
    h.log_file_lock_destroy();
    h.log_file_wakeup_destroy();
    global.log = MP_NULL_LOG;
}

/// Which field of the root `mp_msg_set_early_logging_raw` changes, where the
/// C passes a pointer to it.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub enum EarlyBuffer {
    /// `early_buffer`.
    Term,
    /// `early_filebuffer`.
    File,
}

/// `*root_logbuf`.
fn early_get(root: &MpLogRoot, which: EarlyBuffer) -> Option<MpLogBuffer> {
    match which {
        EarlyBuffer::Term => root.early_buffer,
        EarlyBuffer::File => root.early_filebuffer,
    }
}

/// `*root_logbuf = buffer`.
fn early_set(root: &mut MpLogRoot, which: EarlyBuffer, buffer: Option<MpLogBuffer>) {
    match which {
        EarlyBuffer::Term => root.early_buffer = buffer,
        EarlyBuffer::File => root.early_filebuffer = buffer,
    }
}

/// `mp_msg_set_early_logging_raw`.
///
/// # Panics
///
/// Where the C fails `mp_assert`: if another thread calls it meanwhile.
pub fn mp_msg_set_early_logging_raw<H: MsgHost>(
    h: &mut H,
    enable: bool,
    root_logbuf: EarlyBuffer,
    size: i32,
    level: i32,
) {
    let mut root = h.root_lock();
    let old = early_get(&root, root_logbuf);
    if enable == old.is_some() {
        h.root_unlock(root);
        return;
    }
    if enable {
        h.root_unlock(root);
        let buf = mp_msg_log_buffer_new(h, size, level, WakeupCb::Unset);
        let mut root = h.root_lock();
        assert!(early_get(&root, root_logbuf).is_none());
        early_set(&mut root, root_logbuf, Some(buf));
        h.root_unlock(root);
    } else {
        early_set(&mut root, root_logbuf, None);
        h.root_unlock(root);
        mp_msg_log_buffer_destroy(h, old);
    }
}

/// `mp_msg_set_early_logging`.
pub fn mp_msg_set_early_logging<H: MsgHost>(h: &mut H, enable: bool) {
    mp_msg_set_early_logging_raw(
        h,
        enable,
        EarlyBuffer::Term,
        EARLY_TERM_BUF,
        MP_LOG_BUFFER_MSGL_TERM,
    );
    mp_msg_set_early_logging_raw(
        h,
        enable,
        EarlyBuffer::File,
        EARLY_FILE_BUF,
        MP_LOG_BUFFER_MSGL_LOGFILE,
    );
}
