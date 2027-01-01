//! What `common/` calls outside itself: mpv's logger, its demuxers and its
//! paths, and the calls into libavutil that reach the C library.
//!
//! Each is a method of [`Host`], named after the C function it stands for.
//! A function of the port that reaches one takes the host as its first
//! parameter, `h: &mut H`, before the parameters of the C function. Aeneas
//! translates the trait to a structure with one field per method and such a
//! function to one that takes an instance of it, so the translation names
//! no code outside the port and has no axiom for it.
//! [`crate::real::RealHost`] is the implementation the program runs.

use rmpv_misc::cprintf::CArg;

use crate::global::MpvGlobal;
use crate::msg::MpLog;
use crate::playlist::{Cancel, Demuxer, DemuxerParams, Playlists};
use crate::stats::{MpMutex, MpThreadId};

/// The world outside the ported files. Every method may change it.
pub trait Host {
    /// `mp_msg(log, lev, format, ...)` of `common/msg.c`, with the variadic
    /// arguments in `args`.
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]);
    /// `av_strerror(errnum, errbuf, errbuf_size)` of libavutil, which asks
    /// the C library for the text of an `errno`. `errbuf` has room for
    /// `errbuf_size` bytes.
    fn av_strerror(&mut self, errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32;

    // common/playlist.c
    /// `global->log`.
    fn global_log(&mut self, global: MpvGlobal) -> MpLog;
    /// `mp_log_new(NULL, parent, name)` of `common/msg.c`.
    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog;
    /// `talloc_free(log)` on what [`Host::mp_log_new`] returned.
    fn mp_log_free(&mut self, log: MpLog);
    /// `mp_get_user_path(NULL, global, path)` of `options/path.c`. Not NULL
    /// for a `path` that is not.
    fn mp_get_user_path(&mut self, global: MpvGlobal, path: &[u8]) -> Vec<u8>;
    /// `demux_open_url(url, params, cancel, global)` of `demux/demux.c`. The
    /// playlist of a demuxer that has one, and its entries, are made in
    /// `w`.
    fn demux_open_url(
        &mut self,
        w: &mut Playlists,
        url: &[u8],
        params: &DemuxerParams,
        cancel: Cancel,
        global: MpvGlobal,
    ) -> Option<Demuxer>;
    /// `demux_free(demuxer)` of `demux/demux.c`, which also frees the
    /// demuxer's playlist.
    fn demux_free(&mut self, w: &mut Playlists, demuxer: Demuxer);

    // common/stats.c
    /// `mp_mutex_init(&lock)` of `osdep/threads.h`: a new lock. mpv drops
    /// the errors of all four functions of a lock.
    fn mp_mutex_init(&mut self) -> MpMutex;
    /// `mp_mutex_destroy(&lock)`.
    fn mp_mutex_destroy(&mut self, mutex: MpMutex);
    /// `mp_mutex_lock(&lock)`.
    fn mp_mutex_lock(&mut self, mutex: MpMutex);
    /// `mp_mutex_unlock(&lock)`.
    fn mp_mutex_unlock(&mut self, mutex: MpMutex);
    /// `mp_time_ns()` of `osdep/timer.h`.
    fn mp_time_ns(&mut self) -> i64;
    /// `mp_thread_current_id()` of `osdep/threads.h`.
    fn mp_thread_current_id(&mut self) -> MpThreadId;
    /// `mp_thread_cpu_time_ns(thread)` of `osdep/threads.h`, or -1.
    fn mp_thread_cpu_time_ns(&mut self, thread: MpThreadId) -> i64;
}
