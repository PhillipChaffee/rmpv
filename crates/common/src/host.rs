//! What `common/` calls outside itself: mpv's logger and the calls into
//! libavutil that reach the C library.
//!
//! Each is a method of [`Host`], named after the C function it stands for.
//! A function of the port that reaches one takes the host as its first
//! parameter, `h: &mut H`, before the parameters of the C function. Aeneas
//! translates the trait to a structure with one field per method and such a
//! function to one that takes an instance of it, so the translation names
//! no code outside the port and has no axiom for it.
//! [`crate::real::RealHost`] is the implementation the program runs.

use rmpv_misc::cprintf::CArg;

use crate::msg::{MpFile, MpLog, MpLogBuffer, MpLogBufferState, MpLogRoot};

/// The world outside the ported files. Every method may change it.
pub trait Host {
    /// `mp_msg(log, lev, format, ...)` of `common/msg.c`, with the variadic
    /// arguments in `args`.
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]);
    /// `av_strerror(errnum, errbuf, errbuf_size)` of libavutil, which asks
    /// the C library for the text of an `errno`. `errbuf` has room for
    /// `errbuf_size` bytes.
    fn av_strerror(&mut self, errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32;
}

// common/msg.c

/// What the logger itself calls outside `common/msg.c`, and the memory it
/// shares between threads.
///
/// It is a trait of its own, because its state belongs to one
/// `struct mp_log_root`: an instance *is* such a root, as one thread sees it.
/// [`Host`] stands for the world of the files that only send messages.
///
/// A lock hands out the state it guards and takes it back on unlock.
/// Between the two calls any other thread may have changed that state.
pub trait MsgHost {
    // The locks and the condition variable.

    /// `mp_mutex_init(&root->lock)`, with the first state.
    fn root_lock_init(&mut self, root: MpLogRoot);
    /// `mp_mutex_lock(&root->lock)`.
    fn root_lock(&mut self) -> MpLogRoot;
    /// `mp_mutex_unlock(&root->lock)`.
    fn root_unlock(&mut self, root: MpLogRoot);
    /// Nothing in C: where it uses the fields under `root->lock` without the
    /// lock, because no other thread may use the log any more.
    fn root_take(&mut self) -> MpLogRoot;
    /// The end of what [`MsgHost::root_take`] began.
    fn root_put(&mut self, root: MpLogRoot);
    /// `mp_mutex_destroy(&root->lock)`, with the last state.
    fn root_lock_destroy(&mut self, root: MpLogRoot);
    /// `mp_mutex_init(&root->log_file_lock)`, with the first
    /// `log_file_thread_active`.
    fn log_file_lock_init(&mut self, active: bool);
    /// `mp_mutex_lock(&root->log_file_lock)`: `log_file_thread_active`.
    fn log_file_lock(&mut self) -> bool;
    /// `mp_mutex_unlock(&root->log_file_lock)`.
    fn log_file_unlock(&mut self, active: bool);
    /// `root->log_file_thread_active = active` without the lock, as
    /// `mp_msg_update_msglevels` does around the start of the thread.
    fn set_log_file_thread_active(&mut self, active: bool);
    /// `mp_mutex_destroy(&root->log_file_lock)`.
    fn log_file_lock_destroy(&mut self);
    /// `mp_cond_init(&root->log_file_wakeup)`.
    fn log_file_wakeup_init(&mut self);
    /// `mp_cond_wait(&root->log_file_wakeup, &root->log_file_lock)`.
    fn log_file_wakeup_wait(&mut self, active: bool) -> bool;
    /// `mp_cond_broadcast(&root->log_file_wakeup)`.
    fn log_file_wakeup_broadcast(&mut self);
    /// `mp_cond_destroy(&root->log_file_wakeup)`.
    fn log_file_wakeup_destroy(&mut self);
    /// The memory of a new `struct mp_log_buffer` with this state, and
    /// `mp_mutex_init(&buffer->lock)`.
    fn buffer_new(&mut self, state: MpLogBufferState) -> MpLogBuffer;
    /// `mp_mutex_lock(&buffer->lock)`.
    fn buffer_lock(&mut self, buffer: MpLogBuffer) -> MpLogBufferState;
    /// `mp_mutex_unlock(&buffer->lock)`.
    fn buffer_unlock(&mut self, buffer: MpLogBuffer, state: MpLogBufferState);
    /// Nothing in C: the state of a buffer that is destroyed, which the C
    /// reads without the lock.
    fn buffer_take(&mut self, buffer: MpLogBuffer) -> MpLogBufferState;
    /// `mp_mutex_destroy(&buffer->lock)`, and the end of the buffer's memory.
    fn buffer_free(&mut self, buffer: MpLogBuffer);

    // The fields that are read and written without a lock.

    /// The first value of `root->reload_counter`.
    fn root_reload_counter_init(&mut self, value: u64);
    /// `atomic_load_explicit(&root->reload_counter, memory_order_relaxed)`.
    fn root_reload_counter_relaxed(&mut self) -> u64;
    /// `atomic_load(&root->reload_counter)`.
    fn root_reload_counter(&mut self) -> u64;
    /// `atomic_fetch_add(&root->reload_counter, value)`.
    fn root_reload_counter_add(&mut self, value: u64);
    /// `atomic_load_explicit(&log->reload_counter, memory_order_relaxed)`.
    fn log_reload_counter_relaxed(&mut self, log: MpLog) -> u64;
    /// `atomic_store(&log->reload_counter, value)`.
    fn log_reload_counter_store(&mut self, log: MpLog, value: u64);
    /// `atomic_load_explicit(&log->level, memory_order_relaxed)`.
    fn log_level_relaxed(&mut self, log: MpLog) -> i32;
    /// `atomic_store_explicit(&log->level, level, memory_order_relaxed)`.
    fn log_level_store_relaxed(&mut self, log: MpLog, level: i32);
    /// `root->log_file`. It is no atomic field in C, although
    /// `update_loglevel` reads it on any thread while the owner's thread may
    /// change it.
    fn log_file(&mut self) -> MpFile;
    /// `root->log_file = file`.
    fn set_log_file(&mut self, file: MpFile);

    // The thread of the log file, and the callbacks.

    /// `mp_thread_create(&root->log_file_thread, log_file_thread, root)`: 0
    /// if a thread now runs [`crate::msg::log_file_thread`] with these two.
    fn log_file_thread_create(&mut self, log_file_buffer: MpLogBuffer, log_file: MpFile) -> i32;
    /// `mp_thread_join(root->log_file_thread)`.
    fn log_file_thread_join(&mut self);
    /// `mp_thread_set_name(name)`.
    fn mp_thread_set_name(&mut self, name: &[u8]);
    /// `buffer->wakeup_cb(buffer->wakeup_cb_ctx)` for the client's callback
    /// with this number.
    fn wakeup_cb(&mut self, id: u64);

    // Files, the terminal, the clock and the options.

    /// `fopen(path, mode)`.
    fn fopen(&mut self, path: &[u8], mode: &[u8]) -> MpFile;
    /// `fclose(file)`.
    fn fclose(&mut self, file: MpFile);
    /// `fprintf(file, format, ...)`, with the variadic arguments in `args`.
    fn fprintf(&mut self, file: MpFile, format: &[u8], args: &[CArg<'_>]);
    /// `fwrite(data, data.len(), 1, file)`.
    fn fwrite(&mut self, data: &[u8], file: MpFile);
    /// `fflush(file)`.
    fn fflush(&mut self, file: MpFile);
    /// `isatty(fd)`.
    fn isatty(&mut self, fd: i32) -> bool;
    /// `terminal_in_background()`.
    fn terminal_in_background(&mut self) -> bool;
    /// `terminal_get_size(&w, &h)` with 0 in both before the call.
    fn terminal_get_size(&mut self) -> (i32, i32);
    /// `terminal_lock_output()`.
    fn terminal_lock_output(&mut self);
    /// `terminal_unlock_output()`.
    fn terminal_unlock_output(&mut self);
    /// `mp_time_sec()`, as the bits of the `double`.
    fn mp_time_sec(&mut self) -> u64;
    /// `mp_time_ns()`.
    fn mp_time_ns(&mut self) -> i64;
    /// `mp_get_user_path(tmp, root->global, path)`. `None` is NULL.
    fn mp_get_user_path(&mut self, path: Option<&[u8]>) -> Option<Vec<u8>>;
}
