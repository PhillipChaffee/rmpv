//! What `encode_lavc.c` calls outside `FFmpeg`: the lock of the context, the
//! clock, and the files of `stream/` until that folder is ported.

use std::sync::Arc;

use rmpv_misc::threads::mp_time_ns;

use crate::cdouble::{double_div, double_from_i64};
use crate::encode_lavc::{EncodeLock, EncodePriv, Stream};
use crate::global::MpvGlobal;
use crate::real::sync::{Lock, Table};

/// The `double` 1e9.
const NS_PER_SEC: u64 = 0x41cd_cd65_0000_0000;

/// The locks, each with what it guards.
static LOCKS: Table<Arc<Lock<EncodePriv>>> = Table::new(1);

/// A lock. One that was destroyed waits for ever, like a lock that nobody
/// gives back: to use it is undefined in C.
fn get(lock: EncodeLock) -> Arc<Lock<EncodePriv>> {
    LOCKS.get(lock.id).unwrap_or_else(|| Arc::new(Lock::new()))
}

/// See [`crate::host::Host::encode_lock_init`].
#[must_use]
pub fn encode_lock_init(state: EncodePriv) -> EncodeLock {
    let lock = Lock::new();
    lock.unlock(state);
    EncodeLock {
        id: LOCKS.add(Arc::new(lock)),
    }
}

/// See [`crate::host::Host::encode_lock`]. A thread that holds the lock must
/// not call it.
#[must_use]
pub fn encode_lock(lock: EncodeLock) -> EncodePriv {
    get(lock).lock()
}

/// See [`crate::host::Host::encode_unlock`].
pub fn encode_unlock(lock: EncodeLock, state: EncodePriv) {
    get(lock).unlock(state);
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
    LOCKS.remove(lock.id);
}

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
