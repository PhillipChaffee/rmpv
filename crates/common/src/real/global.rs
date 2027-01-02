//! What the program's `struct mpv_global`s point to, and the calls that reach
//! the logger from there.
//!
//! The logger is `common/msg.c`. A log is known here by its
//! [`LogHost::handle`], which leads to its root, as the pointer does in C.

use std::sync::Arc;

use crate::encode_lavc::{EncodeOpts, encode_opts_new};
use crate::global::MpvGlobal;
use crate::msg::{self, MP_NULL_LOG, MpLog};
use crate::real::logger::LogHost;
use crate::real::sync::Table;

/// `struct mpv_global`, as far as `common/` reads it.
#[derive(Debug)]
pub struct Global {
    /// `log`, the handle of a log.
    pub log: MpLog,
    /// The options of `encode_config`. `options/` is not ported, so whoever
    /// makes the global gives them.
    pub encode_opts: EncodeOpts,
}

static GLOBALS: Table<Arc<Global>> = Table::new(1);

/// A new global. It lives until [`mpv_global_free`].
#[must_use]
pub fn mpv_global_new(global: Global) -> MpvGlobal {
    MpvGlobal {
        id: GLOBALS.add(Arc::new(global)),
    }
}

/// Frees a global. Its number names none from here on.
pub fn mpv_global_free(global: MpvGlobal) {
    GLOBALS.remove(global.id);
}

/// See [`crate::host::Host::global_log`]: `mp_null_log` for a number that
/// names no global.
#[must_use]
pub fn global_log(global: MpvGlobal) -> MpLog {
    GLOBALS.get(global.id).map_or(MP_NULL_LOG, |g| g.log)
}

/// See [`crate::host::Host::mp_log_new`].
#[must_use]
pub fn mp_log_new(parent: MpLog, name: &[u8]) -> MpLog {
    LogHost::of_handle(parent).map_or(MP_NULL_LOG, |(host, parent)| {
        host.handle(host.mp_log_new(parent, Some(name)))
    })
}

/// See [`crate::host::Host::talloc_free_log`].
pub fn talloc_free_log(log: MpLog) {
    if let Some((host, log)) = LogHost::of_handle(log) {
        host.talloc_free(log);
    }
}

/// See [`crate::host::Host::mp_msg_test`].
#[must_use]
pub fn mp_msg_test(log: MpLog, lev: i32) -> bool {
    LogHost::of_handle(log).is_some_and(|(mut host, log)| msg::mp_msg_test(&mut host, log, lev))
}

/// See [`crate::host::Host::mp_msg_force_stderr`].
pub fn mp_msg_force_stderr(global: MpvGlobal, force_stderr: bool) {
    if let Some((mut host, _)) = LogHost::of_handle(global_log(global)) {
        msg::mp_msg_force_stderr(&mut host, force_stderr);
    }
}

/// Stand-in for `mp_get_config_group` of `options/` with `encode_config`:
/// what [`Global::encode_opts`] says.
#[must_use]
pub fn mp_get_encode_opts(global: MpvGlobal) -> EncodeOpts {
    GLOBALS
        .get(global.id)
        .map_or_else(encode_opts_new, |g| g.encode_opts.clone())
}
