//! The host of the tests, which gives the answers that a test scripts.
//!
//! It notes each call among the messages of `rmpv_common::real::msg`, as the
//! C's side does in `shim/playlist_shim.c` and `shim/stats_shim.c`.

use rmpv_common::global::MpvGlobal;
use rmpv_common::host::Host;
use rmpv_common::msg::MpLog;
use rmpv_common::playlist::{Cancel, Demuxer, DemuxerParams, Playlists, playlist_entry_count};
use rmpv_common::real::RealHost;
use rmpv_common::real::msg::mp_msg;
use rmpv_common::stats::{MpMutex, MpThreadId};
use rmpv_misc::cprintf::CArg;

/// The scripted host.
#[derive(Debug, Default)]
pub struct ScriptHost {
    /// The number of the log that `mp_log_new` returns.
    pub log: u64,
    /// What `demux_open_url` finds.
    pub demuxer: Option<Demuxer>,
    /// The answers of the clocks and of `mp_thread_current_id`, last one
    /// first.
    pub answers: Vec<i64>,
}

/// Notes a call, as the macro `EVENT` of the shims does.
fn event(text: &str) {
    mp_msg(
        MpLog { id: 0 },
        -1,
        b"%s",
        &[CArg::Str(Some(text.as_bytes()))],
    );
}

/// `s` in an [`event`], whose text has no byte outside ASCII.
fn ascii(s: &[u8]) -> &str {
    std::str::from_utf8(s).unwrap()
}

impl Host for ScriptHost {
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        mp_msg(log, lev, format, args);
    }

    fn av_strerror(&mut self, errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32 {
        RealHost.av_strerror(errnum, errbuf, errbuf_size)
    }

    // common/playlist.c
    fn global_log(&mut self, global: MpvGlobal) -> MpLog {
        MpLog { id: global.id }
    }

    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog {
        event(&format!("mp_log_new(1, {}, {})", parent.id, ascii(name)));
        MpLog { id: self.log }
    }

    fn mp_log_free(&mut self, log: MpLog) {
        event(&format!("talloc_free({})", i32::from(log.id == self.log)));
    }

    fn mp_get_user_path(&mut self, global: MpvGlobal, path: &[u8]) -> Vec<u8> {
        let path = ascii(path);
        event(&format!("mp_get_user_path({}, {path})", global.id));
        format!("user:{path}").into_bytes()
    }

    fn demux_open_url(
        &mut self,
        _w: &mut Playlists,
        url: &[u8],
        params: &DemuxerParams,
        cancel: Cancel,
        global: MpvGlobal,
    ) -> Option<Demuxer> {
        event(&format!(
            "demux_open_url({}, {}, {}, 0, {}, {})",
            ascii(url),
            ascii(&params.force_format),
            params.stream_flags,
            cancel.ptr.unwrap_or_default(),
            global.id
        ));
        self.demuxer.take()
    }

    fn demux_free(&mut self, w: &mut Playlists, demuxer: Demuxer) {
        let count = demuxer
            .playlist
            .map_or(-1, |pl| playlist_entry_count(w, pl));
        event(&format!("demux_free({count})"));
        RealHost.demux_free(w, demuxer);
    }

    // common/stats.c
    fn mp_mutex_init(&mut self) -> MpMutex {
        event("mp_mutex_init");
        MpMutex { id: 1 }
    }

    fn mp_mutex_destroy(&mut self, mutex: MpMutex) {
        event(&format!("mp_mutex_destroy({})", mutex.id));
    }

    fn mp_mutex_lock(&mut self, mutex: MpMutex) {
        event(&format!("mp_mutex_lock({})", mutex.id));
    }

    fn mp_mutex_unlock(&mut self, mutex: MpMutex) {
        event(&format!("mp_mutex_unlock({})", mutex.id));
    }

    fn mp_time_ns(&mut self) -> i64 {
        event("mp_time_ns");
        self.answers.pop().unwrap()
    }

    fn mp_thread_current_id(&mut self) -> MpThreadId {
        event("mp_thread_current_id");
        MpThreadId {
            id: self.answers.pop().unwrap() as u64,
        }
    }

    fn mp_thread_cpu_time_ns(&mut self, thread: MpThreadId) -> i64 {
        event(&format!("mp_thread_cpu_time_ns({})", thread.id));
        self.answers.pop().unwrap().max(-1)
    }
}
