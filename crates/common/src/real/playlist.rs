//! What `playlist.c` calls outside `common/`, until those files are ported:
//! the log of the global, `mp_get_user_path` and the demuxers.

use std::sync::atomic::{AtomicU64, Ordering};

use rmpv_misc::clib::cstr;
use rmpv_misc::path_utils::mp_path_join_bstr;

use crate::global::MpvGlobal;
use crate::msg::MpLog;
use crate::playlist::{Cancel, Demuxer, DemuxerParams, Playlists, playlist_free};

/// `global->log`. Here the log of a global has the number of the global.
#[must_use]
pub const fn global_log(global: MpvGlobal) -> MpLog {
    MpLog { id: global.id }
}

/// The last number that [`mp_log_new`] gave out. They count down, and the
/// numbers of the globals count up.
static LAST_LOG: AtomicU64 = AtomicU64::new(u64::MAX);

/// Stand-in for `mp_log_new` of `msg.c`: a log of its own number. The prefix
/// and the level, which the C takes from `parent` and `name`, are not kept.
#[must_use]
pub fn mp_log_new(_parent: MpLog, _name: &[u8]) -> MpLog {
    MpLog {
        id: LAST_LOG.fetch_sub(1, Ordering::Relaxed),
    }
}

/// `talloc_free(log)`: the stand-in keeps nothing for a log.
pub const fn mp_log_free(_log: MpLog) {}

/// `mp_get_user_path`: expands `~/`, which is `$HOME`. The forms that start
/// with `~~` name mpv's configuration directories, which are not ported;
/// such a path is returned as it is.
#[must_use]
pub fn mp_get_user_path(_global: MpvGlobal, path: &[u8]) -> Vec<u8> {
    let path = cstr(path);
    let Some(rest) = path.strip_prefix(b"~/") else {
        return path.to_vec();
    };
    let home = rmpv_misc::real::os::getenv(b"HOME").unwrap_or_default();
    mp_path_join_bstr(cstr(&home), rest)
}

/// Stand-in for `demux_open_url` of `demux/`, which is not ported: no URL
/// opens.
pub const fn demux_open_url(
    _w: &mut Playlists,
    _url: &[u8],
    _params: &DemuxerParams,
    _cancel: Cancel,
    _global: MpvGlobal,
) -> Option<Demuxer> {
    None
}

/// `demux_free`.
pub fn demux_free(w: &mut Playlists, demuxer: &Demuxer) {
    if let Some(pl) = demuxer.playlist {
        playlist_free(w, pl);
    }
}
