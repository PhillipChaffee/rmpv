//! The world of the logger: [`LogHost`], which implements
//! [`MsgHost`] with real locks, atomics, a thread and files.
//!
//! One `LogHost` is one `struct mp_log_root`; a clone is the same root for
//! another thread. With `--cfg loom` the locks, the atomics and the thread
//! are loom's, so that `tests/loom.rs` can run the port under every schedule
//! that loom explores.
//!
//! Two files that the logger calls are not ported yet. `osdep/terminal.c`
//! and `options/path.c` are functions in [`Outside`], with a stand-in each.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt;
use std::fs::File;
use std::io::{BufWriter, IsTerminal as _, Write};
use std::os::unix::ffi::OsStrExt as _;
use std::sync::{Arc, Mutex as StdMutex, MutexGuard as StdMutexGuard, PoisonError, Weak};

#[cfg(loom)]
use loom::sync::atomic::{AtomicI32, AtomicU64, Ordering};
#[cfg(loom)]
use loom::sync::{Condvar, Mutex, MutexGuard};
#[cfg(loom)]
use loom::thread;
#[cfg(not(loom))]
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
#[cfg(not(loom))]
use std::sync::{Condvar, Mutex, MutexGuard};
#[cfg(not(loom))]
use std::thread;

use rmpv_misc::cprintf::{CArg, vsnprintf};
use rmpv_misc::threads::{NS_PER_S, mp_time_ns};

use crate::host::MsgHost;
use crate::msg::{
    self, MP_NULL_LOG, MpFile, MpLog, MpLogBuffer, MpLogBufferState, MpLogRoot, NO_FILE, STDERR,
    STDOUT, WakeupCb,
};

/// A lock that hands out what it guards: [`Lock::lock`] takes the value, and
/// [`Lock::unlock`] puts it back. A thread that finds no value waits.
///
/// Before the first `unlock` there is no value, as a `mp_mutex` is unusable
/// before `mp_mutex_init`.
#[derive(Debug)]
struct Lock<T> {
    value: Mutex<Option<T>>,
    unlocked: Condvar,
}

/// `m.lock()`. Nothing panics while one of these mutexes is held.
fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T> Lock<T> {
    #[cfg_attr(
        not(loom),
        expect(
            clippy::missing_const_for_fn,
            reason = "loom's Mutex::new is not const"
        )
    )]
    fn new() -> Self {
        Self {
            value: Mutex::new(None),
            unlocked: Condvar::new(),
        }
    }

    fn lock(&self) -> T {
        self.take(guard(&self.value))
    }

    fn take(&self, mut value: MutexGuard<'_, Option<T>>) -> T {
        loop {
            if let Some(v) = value.take() {
                return v;
            }
            value = self
                .unlocked
                .wait(value)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn unlock(&self, v: T) {
        *guard(&self.value) = Some(v);
        self.unlocked.notify_one();
    }

    /// Unlocks, waits for `cond` and locks again. A broadcast by a thread
    /// that took the lock after this one gave it back is not missed: that
    /// thread needs the mutex, which this one holds until it waits.
    #[expect(
        clippy::significant_drop_tightening,
        reason = "the mutex is held until the wait begins, or a wakeup is lost"
    )]
    fn wait(&self, cond: &Condvar, v: T) -> T {
        let mut value = guard(&self.value);
        *value = Some(v);
        self.unlocked.notify_one();
        let value = cond.wait(value).unwrap_or_else(PoisonError::into_inner);
        self.take(value)
    }
}

/// A map from the numbers that stand for pointers to what they point to. Its
/// mutex is the standard library's also under loom, because it is held only
/// to look a number up.
#[derive(Debug)]
struct Table<T>(StdMutex<(u64, BTreeMap<u64, T>)>);

impl<T> Table<T> {
    /// A table that gives out the numbers from `first` on.
    const fn new(first: u64) -> Self {
        Self(StdMutex::new((first, BTreeMap::new())))
    }

    fn with<R>(&self, f: impl FnOnce(&mut (u64, BTreeMap<u64, T>)) -> R) -> R {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn add(&self, value: T) -> u64 {
        self.with(|(next, map)| {
            let id = *next;
            *next += 1;
            map.insert(id, value);
            id
        })
    }

    fn remove(&self, id: u64) -> Option<T> {
        self.with(|(_, map)| map.remove(&id))
    }
}

impl<T: Clone> Table<T> {
    fn get(&self, id: u64) -> Option<T> {
        self.with(|(_, map)| map.get(&id).cloned())
    }
}

/// The two atomic fields of `struct mp_log`.
#[derive(Debug)]
struct LogAtomics {
    level: AtomicI32,
    reload_counter: AtomicU64,
}

impl LogAtomics {
    #[cfg_attr(
        not(loom),
        expect(clippy::missing_const_for_fn, reason = "loom's atomics are not const")
    )]
    fn new() -> Self {
        Self {
            level: AtomicI32::new(0),
            reload_counter: AtomicU64::new(0),
        }
    }
}

/// The functions of mpv that the logger calls and that are not ported yet.
#[derive(Debug, Clone, Copy)]
pub struct Outside {
    /// `terminal_in_background`. The stand-in returns false.
    pub terminal_in_background: fn() -> bool,
    /// `terminal_get_size`. The stand-in returns 0 twice, which is an unknown
    /// size.
    pub terminal_get_size: fn() -> (i32, i32),
    /// `mp_get_user_path`. The stand-in returns the path as it is.
    pub mp_get_user_path: fn(Option<&[u8]>) -> Option<Vec<u8>>,
}

impl Default for Outside {
    fn default() -> Self {
        Self {
            terminal_in_background: || false,
            terminal_get_size: || (0, 0),
            mp_get_user_path: |path| path.map(<[u8]>::to_vec),
        }
    }
}

/// A callback that a client gave for its buffer.
type Callback = Arc<dyn Fn() + Send + Sync>;

/// Every root of the process. The number of a root is what
/// [`LogHost::handle`] puts in a log's number.
static ROOTS: Table<Weak<Shared>> = Table::new(1);

/// What all threads that use one root share.
struct Shared {
    /// The number of this root in [`ROOTS`].
    number: u64,
    outside: Outside,
    root: Lock<MpLogRoot>,
    log_file_lock: Lock<bool>,
    log_file_wakeup: Condvar,
    /// The lock of `osdep/terminal.c`, which is one for the process there.
    output_lock: Lock<()>,
    buffers: Table<Arc<Lock<MpLogBufferState>>>,
    logs: Table<Arc<LogAtomics>>,
    callbacks: Table<Callback>,
    /// A `FILE` writes in blocks, as a `BufWriter` does.
    files: Table<Arc<StdMutex<BufWriter<File>>>>,
    reload_counter: AtomicU64,
    /// The number of `root->log_file`. An atomic, where the C has a field
    /// that two threads may use at a time.
    log_file: AtomicU64,
    log_file_thread: StdMutex<Option<thread::JoinHandle<()>>>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        ROOTS.remove(self.number);
    }
}

/// One `struct mp_log_root`, as one thread sees it.
#[derive(Clone)]
pub struct LogHost {
    shared: Arc<Shared>,
}

impl fmt::Debug for LogHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogHost").finish_non_exhaustive()
    }
}

impl LogHost {
    /// The memory of a root, which [`msg::mp_msg_init`] then sets up.
    #[must_use]
    pub fn new(outside: Outside) -> Self {
        let logs = Table::new(0);
        logs.add(Arc::new(LogAtomics::new()));
        logs.add(Arc::new(LogAtomics::new()));
        let output_lock = Lock::new();
        output_lock.unlock(());
        Self {
            shared: Arc::new_cyclic(|shared| Shared {
                number: ROOTS.add(Weak::clone(shared)),
                outside,
                root: Lock::new(),
                log_file_lock: Lock::new(),
                log_file_wakeup: Condvar::new(),
                output_lock,
                buffers: Table::new(1),
                logs,
                callbacks: Table::new(1),
                files: Table::new(STDERR.id + 1),
                reload_counter: AtomicU64::new(0),
                log_file: AtomicU64::new(NO_FILE.id),
                log_file_thread: StdMutex::new(None),
            }),
        }
    }

    /// `mp_log_new(talloc_ctx, parent, name)`.
    ///
    /// The C takes no lock, because it writes only to the new log. Here the
    /// logs are in one table, so this takes the lock of the root: no caller
    /// may hold it, and none in mpv does. The log lives as long as the root.
    #[must_use]
    pub fn mp_log_new(&self, parent: MpLog, name: Option<&[u8]>) -> MpLog {
        if parent.id == 0 {
            return MP_NULL_LOG;
        }
        let mut root = self.shared.root.lock();
        let log = usize::try_from(parent.id)
            .ok()
            .and_then(|n| root.logs.get(n))
            .map(|parent| msg::mp_log_new(parent, name));
        let mut id = MP_NULL_LOG.id;
        if let Some(log) = log {
            id = self.shared.logs.add(Arc::new(LogAtomics::new()));
            root.logs.push(log);
        }
        self.shared.root.unlock(root);
        MpLog { id }
    }

    /// The number of `log` in the whole process, for the files that log
    /// through [`crate::host::Host::mp_msg`]: the number of the root is in
    /// the upper half. In C the pointer to the log leads to its root.
    #[must_use]
    pub fn handle(&self, log: MpLog) -> MpLog {
        if log.id == 0 {
            return MP_NULL_LOG;
        }
        MpLog {
            id: (self.shared.number << 32) | log.id,
        }
    }

    /// The root and the log that a [`LogHost::handle`] names, while the root
    /// exists.
    #[must_use]
    pub fn of_handle(log: MpLog) -> Option<(Self, MpLog)> {
        let shared = ROOTS.get(log.id >> 32)?.upgrade()?;
        let id = log.id & u64::from(u32::MAX);
        Some((Self { shared }, MpLog { id }))
    }

    /// The `wakeup_cb` and `wakeup_cb_ctx` of a client, for
    /// [`msg::mp_msg_log_buffer_new`]. As the C says, the callback must not
    /// use the log, because the lock of the root is held around it.
    #[must_use]
    pub fn client_callback(&self, f: impl Fn() + Send + Sync + 'static) -> WakeupCb {
        WakeupCb::Client(self.shared.callbacks.add(Arc::new(f)))
    }

    fn log(&self, log: MpLog) -> Option<Arc<LogAtomics>> {
        self.shared.logs.get(log.id)
    }

    /// The lock of a buffer. Using one that was destroyed is undefined in C;
    /// here it waits for ever, like a lock that nobody gives back.
    fn buffer(&self, buffer: MpLogBuffer) -> Arc<Lock<MpLogBufferState>> {
        self.shared
            .buffers
            .get(buffer.id)
            .unwrap_or_else(|| Arc::new(Lock::new()))
    }

    /// Runs `f` on a stream. As the C ignores what `fprintf`, `fwrite` and
    /// `fflush` return, this drops the error.
    fn with_file(&self, file: MpFile, f: impl FnOnce(&mut dyn Write) -> std::io::Result<()>) {
        let _ = if file.id == STDOUT.id {
            f(&mut std::io::stdout())
        } else if file.id == STDERR.id {
            f(&mut std::io::stderr())
        } else if let Some(file) = self.shared.files.get(file.id) {
            f(&mut *file.lock().unwrap_or_else(PoisonError::into_inner))
        } else {
            Ok(())
        };
    }

    fn log_file_thread(&self) -> StdMutexGuard<'_, Option<thread::JoinHandle<()>>> {
        self.shared
            .log_file_thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl MsgHost for LogHost {
    fn root_lock_init(&mut self, root: MpLogRoot) {
        self.shared.root.unlock(root);
    }

    fn root_lock(&mut self) -> MpLogRoot {
        self.shared.root.lock()
    }

    fn root_unlock(&mut self, root: MpLogRoot) {
        self.shared.root.unlock(root);
    }

    fn root_take(&mut self) -> MpLogRoot {
        self.shared.root.lock()
    }

    fn root_put(&mut self, root: MpLogRoot) {
        self.shared.root.unlock(root);
    }

    fn root_lock_destroy(&mut self, _root: MpLogRoot) {}

    fn log_file_lock_init(&mut self, active: bool) {
        self.shared.log_file_lock.unlock(active);
    }

    fn log_file_lock(&mut self) -> bool {
        self.shared.log_file_lock.lock()
    }

    fn log_file_unlock(&mut self, active: bool) {
        self.shared.log_file_lock.unlock(active);
    }

    /// With the lock, which the C does not take.
    fn set_log_file_thread_active(&mut self, active: bool) {
        self.shared.log_file_lock.lock();
        self.shared.log_file_lock.unlock(active);
    }

    fn log_file_lock_destroy(&mut self) {
        self.shared.log_file_lock.lock();
    }

    fn log_file_wakeup_init(&mut self) {}

    fn log_file_wakeup_wait(&mut self, active: bool) -> bool {
        self.shared
            .log_file_lock
            .wait(&self.shared.log_file_wakeup, active)
    }

    fn log_file_wakeup_broadcast(&mut self) {
        self.shared.log_file_wakeup.notify_all();
    }

    fn log_file_wakeup_destroy(&mut self) {}

    fn buffer_new(&mut self, state: MpLogBufferState) -> MpLogBuffer {
        let buffer = Lock::new();
        buffer.unlock(state);
        MpLogBuffer {
            id: self.shared.buffers.add(Arc::new(buffer)),
        }
    }

    fn buffer_lock(&mut self, buffer: MpLogBuffer) -> MpLogBufferState {
        self.buffer(buffer).lock()
    }

    fn buffer_unlock(&mut self, buffer: MpLogBuffer, state: MpLogBufferState) {
        self.buffer(buffer).unlock(state);
    }

    fn buffer_take(&mut self, buffer: MpLogBuffer) -> MpLogBufferState {
        self.buffer(buffer).lock()
    }

    fn buffer_free(&mut self, buffer: MpLogBuffer) {
        self.shared.buffers.remove(buffer.id);
    }

    fn root_reload_counter_init(&mut self, value: u64) {
        self.shared.reload_counter.store(value, Ordering::SeqCst);
    }

    fn root_reload_counter_relaxed(&mut self) -> u64 {
        self.shared.reload_counter.load(Ordering::Relaxed)
    }

    fn root_reload_counter(&mut self) -> u64 {
        self.shared.reload_counter.load(Ordering::SeqCst)
    }

    fn root_reload_counter_add(&mut self, value: u64) {
        self.shared
            .reload_counter
            .fetch_add(value, Ordering::SeqCst);
    }

    fn log_reload_counter_relaxed(&mut self, log: MpLog) -> u64 {
        self.log(log)
            .map_or(0, |l| l.reload_counter.load(Ordering::Relaxed))
    }

    fn log_reload_counter_store(&mut self, log: MpLog, value: u64) {
        if let Some(l) = self.log(log) {
            l.reload_counter.store(value, Ordering::SeqCst);
        }
    }

    fn log_level_relaxed(&mut self, log: MpLog) -> i32 {
        self.log(log)
            .map_or(-1, |l| l.level.load(Ordering::Relaxed))
    }

    fn log_level_store_relaxed(&mut self, log: MpLog, level: i32) {
        if let Some(l) = self.log(log) {
            l.level.store(level, Ordering::Relaxed);
        }
    }

    fn log_file(&mut self) -> MpFile {
        MpFile {
            id: self.shared.log_file.load(Ordering::Relaxed),
        }
    }

    fn set_log_file(&mut self, file: MpFile) {
        self.shared.log_file.store(file.id, Ordering::Relaxed);
    }

    /// The thread gets its name here; the standard library cuts it to what
    /// the system allows, as `mp_thread_set_name` does.
    fn log_file_thread_create(&mut self, log_file_buffer: MpLogBuffer, log_file: MpFile) -> i32 {
        const EAGAIN: i32 = 11;
        let mut host = self.clone();
        let spawned = thread::Builder::new()
            .name("log".to_owned())
            .spawn(move || msg::log_file_thread(&mut host, log_file_buffer, log_file));
        match spawned {
            Ok(handle) => {
                *self.log_file_thread() = Some(handle);
                0
            }
            Err(e) => e.raw_os_error().unwrap_or(EAGAIN),
        }
    }

    /// A panic of the thread goes on in the caller; in C it ends the process.
    fn log_file_thread_join(&mut self) {
        let handle = self.log_file_thread().take();
        if let Some(Err(panic)) = handle.map(thread::JoinHandle::join) {
            std::panic::resume_unwind(panic);
        }
    }

    /// Done by [`MsgHost::log_file_thread_create`].
    fn mp_thread_set_name(&mut self, _name: &[u8]) {}

    fn wakeup_cb(&mut self, id: u64) {
        if let Some(f) = self.shared.callbacks.get(id) {
            f();
        }
    }

    /// `mode` is `wb`, the only one that the logger uses.
    fn fopen(&mut self, path: &[u8], _mode: &[u8]) -> MpFile {
        File::create(OsStr::from_bytes(path)).map_or(NO_FILE, |file| MpFile {
            id: self
                .shared
                .files
                .add(Arc::new(StdMutex::new(BufWriter::new(file)))),
        })
    }

    fn fclose(&mut self, file: MpFile) {
        self.fflush(file);
        self.shared.files.remove(file.id);
    }

    fn fprintf(&mut self, file: MpFile, format: &[u8], args: &[CArg<'_>]) {
        if let Ok(text) = vsnprintf(format, args) {
            self.fwrite(&text, file);
        }
    }

    fn fwrite(&mut self, data: &[u8], file: MpFile) {
        self.with_file(file, |f| f.write_all(data));
    }

    fn fflush(&mut self, file: MpFile) {
        self.with_file(file, |f| f.flush());
    }

    fn isatty(&mut self, fd: i32) -> bool {
        if fd == 1 {
            std::io::stdout().is_terminal()
        } else {
            std::io::stderr().is_terminal()
        }
    }

    fn terminal_in_background(&mut self) -> bool {
        (self.shared.outside.terminal_in_background)()
    }

    fn terminal_get_size(&mut self) -> (i32, i32) {
        (self.shared.outside.terminal_get_size)()
    }

    fn terminal_lock_output(&mut self) {
        self.shared.output_lock.lock();
    }

    fn terminal_unlock_output(&mut self) {
        self.shared.output_lock.unlock(());
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "mpv's mp_time_sec rounds in the same way"
    )]
    fn mp_time_sec(&mut self) -> u64 {
        (mp_time_ns() as f64 / NS_PER_S as f64).to_bits()
    }

    fn mp_time_ns(&mut self) -> i64 {
        mp_time_ns()
    }

    fn mp_get_user_path(&mut self, path: Option<&[u8]>) -> Option<Vec<u8>> {
        (self.shared.outside.mp_get_user_path)(path)
    }
}
