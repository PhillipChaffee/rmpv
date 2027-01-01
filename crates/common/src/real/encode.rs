//! What `encode_lavc.c` calls outside `FFmpeg`: the lock of the context, the
//! clock, and the files of `options/` and `stream/` until they are ported.

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use rmpv_misc::threads::mp_time_ns;

use crate::cdouble::{double_div, double_from_i64};
use crate::encode_lavc::{EncodeLock, EncodeOpts, EncodePriv, Stream, encode_opts_new};
use crate::global::MpvGlobal;

/// The `double` 1e9.
const NS_PER_SEC: u64 = 0x41cd_cd65_0000_0000;

/// The locks by their number, each with what it guards, or `None` while a
/// thread holds it.
static LOCKS: Mutex<BTreeMap<u64, Option<EncodePriv>>> = Mutex::new(BTreeMap::new());
/// Tells the waiting threads that a lock is free.
static UNLOCKED: Condvar = Condvar::new();

fn locks() -> MutexGuard<'static, BTreeMap<u64, Option<EncodePriv>>> {
    LOCKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// See [`crate::host::Host::encode_lock_init`].
#[must_use]
pub fn encode_lock_init(state: EncodePriv) -> EncodeLock {
    let mut locks = locks();
    let id = locks.last_key_value().map_or(1, |(last, _)| last + 1);
    locks.insert(id, Some(state));
    drop(locks);
    EncodeLock { id }
}

/// See [`crate::host::Host::encode_lock`]. A thread that holds the lock must
/// not call it.
///
/// # Panics
///
/// If the lock is destroyed.
#[must_use]
pub fn encode_lock(lock: EncodeLock) -> EncodePriv {
    let mut locks = locks();
    loop {
        let state = locks.get_mut(&lock.id);
        assert!(state.is_some(), "lock {} is destroyed", lock.id);
        if let Some(state) = state.and_then(Option::take) {
            return state;
        }
        locks = UNLOCKED.wait(locks).unwrap_or_else(PoisonError::into_inner);
    }
}

/// See [`crate::host::Host::encode_unlock`].
pub fn encode_unlock(lock: EncodeLock, state: EncodePriv) {
    locks().insert(lock.id, Some(state));
    UNLOCKED.notify_all();
}

/// See [`crate::host::Host::encode_take`].
#[must_use]
pub fn encode_take(lock: EncodeLock) -> EncodePriv {
    encode_lock(lock)
}

/// See [`crate::host::Host::encode_put`].
pub fn encode_put(lock: EncodeLock, state: EncodePriv) {
    encode_unlock(lock, state);
}

/// See [`crate::host::Host::encode_lock_destroy`].
pub fn encode_lock_destroy(lock: EncodeLock, _state: EncodePriv) {
    locks().remove(&lock.id);
}

/// Stand-in for `mp_get_config_group` of `options/`, which is not ported: the
/// options as they are without a command line.
#[must_use]
pub fn mp_get_encode_opts(_global: MpvGlobal) -> EncodeOpts {
    encode_opts_new()
}

/// Stand-in for `mp_msg_force_stderr`, which needs the log of the global.
pub const fn mp_msg_force_stderr(_global: MpvGlobal, _force_stderr: bool) {}

/// See [`crate::host::Host::mp_time_sec`].
#[must_use]
pub fn mp_time_sec() -> u64 {
    double_div(double_from_i64(mp_time_ns()), NS_PER_SEC)
}

/// Stand-in for `stream_create` of `stream/`: nothing opens.
#[must_use]
pub const fn stream_create(_url: &[u8], _flags: i32, _global: MpvGlobal) -> Stream {
    Stream { id: 0 }
}

/// Stand-in for `stream_read_complete`.
#[must_use]
pub const fn stream_read_complete(_s: Stream, _max_size: i32) -> Option<Vec<u8>> {
    None
}

/// Stand-in for `free_stream`.
pub const fn free_stream(_s: Stream) {}

/// Stand-in for `open_output_stream`: nothing opens.
#[must_use]
pub const fn open_output_stream(_filename: &[u8], _global: MpvGlobal) -> Stream {
    Stream { id: 0 }
}

/// Stand-in for `stream_write_buffer`, which fails.
#[must_use]
pub const fn stream_write_buffer(_s: Stream, _buf: &[u8]) -> i32 {
    -1
}
