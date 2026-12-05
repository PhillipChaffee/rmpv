//! Stand-in for `struct mpv_global` (`common/global.h`) as `stream/` uses it.
//!
//! It holds the root log, the two option groups a stream reads when it is
//! created, and the protocols registered with `mpv_stream_cb_add_ro`.
//!
//! A stream keeps a pointer to the global, so the handle is shared with
//! `Arc`, and the protocol list is behind a lock as in `player/client.c`.
//! Aeneas keeps the module opaque.

#[cfg(not(aeneas))]
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use rmpv_misc::clib::cstr;

use crate::client::{OpenRo, OpenRoFn};
use crate::msg::{MpLog, mp_log_root, mp_log_share, mp_null_log};
use crate::stream::StreamOpts;

struct CustomProtocol {
    protocol: Vec<u8>,
    open_fn: OpenRoFn,
}

struct Inner {
    log: MpLog,
    stream_opts: StreamOpts,
    access_references: bool,
    custom_protocols: Mutex<Vec<CustomProtocol>>,
}

/// `struct mpv_global *`.
#[cfg_attr(not(aeneas), derive(Clone))]
pub struct MpvGlobal {
    inner: Arc<Inner>,
}

#[cfg(not(aeneas))]
impl fmt::Debug for MpvGlobal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MpvGlobal")
            .field("stream_opts", &self.inner.stream_opts)
            .field("access_references", &self.inner.access_references)
            .finish_non_exhaustive()
    }
}

/// A global with the given `stream_conf` options and the given
/// `--access-references` (of `demux_conf`). With `silent` its log drops
/// every message, as mpv's does when no client and no terminal listens.
#[must_use]
pub fn mpv_global_new(stream_opts: StreamOpts, access_references: bool, silent: bool) -> MpvGlobal {
    MpvGlobal {
        inner: Arc::new(Inner {
            log: if silent { mp_null_log() } else { mp_log_root() },
            stream_opts,
            access_references,
            custom_protocols: Mutex::new(Vec::new()),
        }),
    }
}

/// A second pointer to the same global.
#[must_use]
pub fn global_share(g: &MpvGlobal) -> MpvGlobal {
    MpvGlobal {
        inner: Arc::clone(&g.inner),
    }
}

/// `global->log`.
#[must_use]
pub fn global_log(g: &MpvGlobal) -> MpLog {
    mp_log_share(&g.inner.log)
}

/// `mp_get_config_group(.., global, &stream_conf)`.
#[must_use]
pub fn get_stream_opts(g: &MpvGlobal) -> StreamOpts {
    StreamOpts {
        buffer_size: g.inner.stream_opts.buffer_size,
        load_unsafe_playlists: g.inner.stream_opts.load_unsafe_playlists,
    }
}

/// `access_references` of `mp_get_config_group(.., global, &demux_conf)`.
#[must_use]
pub fn get_access_references(g: &MpvGlobal) -> bool {
    g.inner.access_references
}

/// What `mpv_stream_cb_add_ro` does to the list: registers `open_fn` for
/// `protocol`.
///
/// The C also refuses a built-in protocol name. Returns
/// false, as the C returns `MPV_ERROR_INVALID_PARAMETER`, if the protocol
/// is already registered.
#[cfg(not(aeneas))]
pub fn streamcb_register(g: &MpvGlobal, protocol: &[u8], open_fn: OpenRoFn) -> bool {
    let protocol = cstr(protocol);
    let mut list = g
        .inner
        .custom_protocols
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if list.iter().any(|p| p.protocol == protocol) {
        return false;
    }
    list.push(CustomProtocol {
        protocol: protocol.to_vec(),
        open_fn,
    });
    true
}

/// `mp_streamcb_lookup`: the open function registered for `protocol`.
#[must_use]
pub fn mp_streamcb_lookup(g: &MpvGlobal, protocol: &[u8]) -> Option<OpenRo> {
    let protocol = cstr(protocol);
    let list = g
        .inner
        .custom_protocols
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    list.iter()
        .find(|p| p.protocol == protocol)
        .map(|p| OpenRo {
            open_fn: Arc::clone(&p.open_fn),
        })
}
