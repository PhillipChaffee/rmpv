//! The host the program runs: [`RealHost`], which implements
//! [`crate::host::Host`] with the modules below.
//!
//! What Aeneas cannot take lives here: closures, `dyn` objects, values
//! behind a lock, thread-locals, threads and system calls.
//! `pilot/common-lean/translate.sh` excludes the module; the translated port
//! reaches it only through the trait.

pub mod avutil;
pub mod msg;
pub mod playlist;
pub mod stats;

use rmpv_misc::cprintf::CArg;

use crate::global::MpvGlobal;
use crate::host::Host;
use crate::msg::MpLog;
use crate::playlist::{Cancel, Demuxer, DemuxerParams, Playlists};
use crate::stats::{MpMutex, MpThreadId};

/// The host of the program: each method calls the function of the same name
/// in a module of [`crate::real`].
#[derive(Debug, Default, Clone, Copy)]
pub struct RealHost;

impl Host for RealHost {
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        msg::mp_msg(log, lev, format, args);
    }

    fn av_strerror(&mut self, errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32 {
        avutil::av_strerror(errnum, errbuf, errbuf_size)
    }

    // common/playlist.c
    fn global_log(&mut self, global: MpvGlobal) -> MpLog {
        playlist::global_log(global)
    }

    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog {
        playlist::mp_log_new(parent, name)
    }

    fn mp_log_free(&mut self, log: MpLog) {
        playlist::mp_log_free(log);
    }

    fn mp_get_user_path(&mut self, global: MpvGlobal, path: &[u8]) -> Vec<u8> {
        playlist::mp_get_user_path(global, path)
    }

    fn demux_open_url(
        &mut self,
        w: &mut Playlists,
        url: &[u8],
        params: &DemuxerParams,
        cancel: Cancel,
        global: MpvGlobal,
    ) -> Option<Demuxer> {
        playlist::demux_open_url(w, url, params, cancel, global)
    }

    fn demux_free(&mut self, w: &mut Playlists, demuxer: Demuxer) {
        playlist::demux_free(w, &demuxer);
    }

    // common/stats.c
    fn mp_mutex_init(&mut self) -> MpMutex {
        stats::mp_mutex_init()
    }

    fn mp_mutex_destroy(&mut self, mutex: MpMutex) {
        stats::mp_mutex_destroy(mutex);
    }

    fn mp_mutex_lock(&mut self, mutex: MpMutex) {
        stats::mp_mutex_lock(mutex);
    }

    fn mp_mutex_unlock(&mut self, mutex: MpMutex) {
        stats::mp_mutex_unlock(mutex);
    }

    fn mp_time_ns(&mut self) -> i64 {
        rmpv_misc::threads::mp_time_ns()
    }

    fn mp_thread_current_id(&mut self) -> MpThreadId {
        stats::mp_thread_current_id()
    }

    fn mp_thread_cpu_time_ns(&mut self, thread: MpThreadId) -> i64 {
        stats::mp_thread_cpu_time_ns(thread)
    }
}
