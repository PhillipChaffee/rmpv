//! Stand-in for `struct mpv_global` (`common/global.h`) as `stream/` uses it.
//!
//! It holds the root log, the two option groups a stream reads when it is
//! created, and the protocols registered with `mpv_stream_cb_add_ro`.
//!
//! A stream keeps a pointer to the global. [`MpvGlobal`] is the number of the
//! global in a [`crate::handle::Table`], which Aeneas translates; the global
//! itself is shared as with `Arc`, and its protocol list is behind a lock as in
//! `player/client.c`. Aeneas keeps the functions of the module opaque.

#[cfg(not(aeneas))]
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use rmpv_misc::clib::cstr;

use crate::client::{OpenRo, OpenRoFn};
use crate::msg::{MSGL_DEBUG, mp_msg};
use crate::msg::{MpLog, mp_log_root, mp_log_share, mp_null_log};
use crate::network::{MpNetworkOpts, mp_network_conf_defaults};
use crate::stream::{StreamOpts, stream_opts_default};

struct CustomProtocol {
    protocol: Vec<u8>,
    open_fn: OpenRoFn,
}

/// The options `stream/` reads from a global, by option group.
#[cfg_attr(not(aeneas), derive(Debug, Clone))]
pub struct Options {
    /// `stream_conf`.
    pub stream_opts: StreamOpts,
    /// `--access-references` of `demux_conf`.
    pub access_references: bool,
    /// `--metadata-codepage` of `demux_conf`, a C string.
    pub meta_cp: Vec<u8>,
    /// `mp_network_conf`.
    pub network_opts: MpNetworkOpts,
    /// `--stream-lavf-o` of `stream_lavf_conf`: `avopts` without its NULL,
    /// so a key, its value, the next key and so on.
    pub stream_lavf_avopts: Vec<Vec<u8>>,
}

/// mpv's defaults for [`Options`].
#[must_use]
pub fn options_default() -> Options {
    Options {
        stream_opts: stream_opts_default(),
        access_references: true,
        meta_cp: b"auto".to_vec(),
        network_opts: mp_network_conf_defaults(),
        stream_lavf_avopts: Vec::new(),
    }
}

struct Inner {
    log: MpLog,
    options: Options,
    custom_protocols: Mutex<Vec<CustomProtocol>>,
}

/// The table and what reaches it, which Charon leaves out with the global's
/// contents.
mod table {
    use std::sync::Arc;

    use super::{Inner, MpvGlobal};
    use crate::handle::Table;

    pub(super) static GLOBALS: Table<Inner> = Table::new();

    /// A global that holds `inner`.
    pub(super) fn new_global(inner: Inner) -> MpvGlobal {
        MpvGlobal {
            id: GLOBALS.insert(Arc::new(inner)),
        }
    }

    /// What `g` points to.
    pub(super) fn get(g: &MpvGlobal) -> Arc<Inner> {
        GLOBALS.get(g.id)
    }
}

use table::{GLOBALS, get, new_global};

/// `struct mpv_global *`: the number of the global in the table.
pub struct MpvGlobal {
    id: u64,
}

impl Drop for MpvGlobal {
    fn drop(&mut self) {
        GLOBALS.release(self.id);
    }
}

#[cfg(not(aeneas))]
impl fmt::Debug for MpvGlobal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MpvGlobal")
            .field("options", &get(self).options)
            .finish_non_exhaustive()
    }
}

#[cfg(not(aeneas))]
impl Clone for MpvGlobal {
    fn clone(&self) -> Self {
        global_share(self)
    }
}

/// A global with the given `stream_conf` options and the given
/// `--access-references` (of `demux_conf`). With `silent` its log drops
/// every message, as mpv's does when no client and no terminal listens.
#[must_use]
pub fn mpv_global_new(stream_opts: StreamOpts, access_references: bool, silent: bool) -> MpvGlobal {
    let mut options = options_default();
    options.stream_opts = stream_opts;
    options.access_references = access_references;
    mpv_global_with(options, silent)
}

/// A global with the given options. With `silent` its log drops every
/// message.
#[must_use]
pub fn mpv_global_with(options: Options, silent: bool) -> MpvGlobal {
    new_global(Inner {
        log: if silent { mp_null_log() } else { mp_log_root() },
        options,
        custom_protocols: Mutex::new(Vec::new()),
    })
}

/// A second pointer to the same global.
#[must_use]
pub fn global_share(g: &MpvGlobal) -> MpvGlobal {
    MpvGlobal {
        id: GLOBALS.share(g.id),
    }
}

/// `global->log`.
#[must_use]
pub fn global_log(g: &MpvGlobal) -> MpLog {
    mp_log_share(&get(g).log)
}

/// `mp_get_config_group(.., global, &stream_conf)`.
#[must_use]
pub fn get_stream_opts(g: &MpvGlobal) -> StreamOpts {
    let inner = get(g);
    StreamOpts {
        buffer_size: inner.options.stream_opts.buffer_size,
        load_unsafe_playlists: inner.options.stream_opts.load_unsafe_playlists,
    }
}

/// `access_references` of `mp_get_config_group(.., global, &demux_conf)`.
#[must_use]
pub fn get_access_references(g: &MpvGlobal) -> bool {
    get(g).options.access_references
}

/// `meta_cp` of `mp_get_config_group(.., global, &demux_conf)`.
#[must_use]
pub fn get_meta_cp(g: &MpvGlobal) -> Vec<u8> {
    get(g).options.meta_cp.clone()
}

/// `mp_get_config_group(.., global, &mp_network_conf)`.
#[must_use]
pub fn get_network_opts(g: &MpvGlobal) -> MpNetworkOpts {
    let inner = get(g);
    let o = &inner.options.network_opts;
    MpNetworkOpts {
        cookies_enabled: o.cookies_enabled,
        cookies_file: o.cookies_file.clone(),
        useragent: o.useragent.clone(),
        referrer: o.referrer.clone(),
        http_header_fields: o.http_header_fields.clone(),
        tls_verify: o.tls_verify,
        tls_ca_file: o.tls_ca_file.clone(),
        tls_cert_file: o.tls_cert_file.clone(),
        tls_key_file: o.tls_key_file.clone(),
        timeout: o.timeout,
        http_proxy: o.http_proxy.clone(),
    }
}

/// `avopts` of `mp_get_config_group(.., global, &stream_lavf_conf)`,
/// without the NULL at its end.
#[must_use]
pub fn get_stream_lavf_avopts(g: &MpvGlobal) -> Vec<Vec<u8>> {
    get(g).options.stream_lavf_avopts.clone()
}

/// Stand-in for `mp_get_user_path` of `options/path.c` on a `path` that is
/// not NULL.
///
/// It knows `~/`, which is `$HOME`. The forms that start with `~~` name
/// mpv's configuration directories, which are not ported; such a path is
/// returned as it is.
#[must_use]
pub fn mp_get_user_path(g: &MpvGlobal, path: &[u8]) -> Vec<u8> {
    let path = cstr(path);
    let Some(rest) = path.strip_prefix(b"~/") else {
        return path.to_vec();
    };
    let home = rmpv_misc::os::getenv("HOME").unwrap_or_default();
    let res = rmpv_misc::path_utils::mp_path_join_bstr(cstr(&home), rest);
    mp_msg(
        &get(g).log,
        MSGL_DEBUG,
        b"user path: '%s' -> '%s'\n",
        &[
            rmpv_misc::cprintf::CArg::Str(Some(path)),
            rmpv_misc::cprintf::CArg::Str(Some(&res)),
        ],
    );
    res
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
    let inner = get(g);
    let mut list = inner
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
    let inner = get(g);
    let list = inner
        .custom_protocols
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    list.iter()
        .find(|p| p.protocol == protocol)
        .map(|p| OpenRo {
            open_fn: Arc::clone(&p.open_fn),
        })
}
