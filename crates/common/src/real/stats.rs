//! What `stats.c` calls in `osdep/`: a lock, the id of a thread and the
//! processor time it used.

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use nix::time::{ClockId, clock_gettime};
use nix::unistd::gettid;

use crate::stats::{MpMutex, MpThreadId};

/// The locks by their number, each with the thread that holds it, or 0.
static LOCKS: Mutex<BTreeMap<u64, u64>> = Mutex::new(BTreeMap::new());
/// Tells the waiting threads that a lock is free.
static UNLOCKED: Condvar = Condvar::new();

fn locks() -> MutexGuard<'static, BTreeMap<u64, u64>> {
    LOCKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `mp_mutex_init` of a lock that returns an error where the thread that
/// holds it takes it again. mpv drops that error.
#[must_use]
pub fn mp_mutex_init() -> MpMutex {
    let mut locks = locks();
    let id = locks.last_key_value().map_or(1, |(last, _)| last + 1);
    locks.insert(id, 0);
    drop(locks);
    MpMutex { id }
}

/// `mp_mutex_destroy`. A lock that is held stays as it is.
pub fn mp_mutex_destroy(mutex: MpMutex) {
    let mut locks = locks();
    if locks.get(&mutex.id) == Some(&0) {
        locks.remove(&mutex.id);
    }
}

/// `mp_mutex_lock`.
pub fn mp_mutex_lock(mutex: MpMutex) {
    let me = mp_thread_current_id().id;
    let mut locks = locks();
    loop {
        match locks.get_mut(&mutex.id) {
            Some(owner) if *owner == 0 => {
                *owner = me;
                return;
            }
            Some(owner) if *owner != me => {}
            _ => return,
        }
        locks = UNLOCKED.wait(locks).unwrap_or_else(PoisonError::into_inner);
    }
}

/// `mp_mutex_unlock`, which does nothing on a lock of another thread.
pub fn mp_mutex_unlock(mutex: MpMutex) {
    let me = mp_thread_current_id().id;
    if let Some(owner) = locks().get_mut(&mutex.id)
        && *owner == me
    {
        *owner = 0;
        UNLOCKED.notify_all();
    }
}

/// `mp_thread_current_id`. The number is the kernel's id of the thread, as
/// safe Rust has no use for a `pthread_t`.
#[must_use]
pub fn mp_thread_current_id() -> MpThreadId {
    MpThreadId {
        id: u64::from(gettid().as_raw().unsigned_abs()),
    }
}

/// `mp_thread_cpu_time_ns`: -1 for a thread that is gone, where the C's
/// `pthread_t` is dangling.
///
/// The clock is the one that glibc's `pthread_getcpuclockid` names:
/// `make_thread_cpuclock(tid, CPUCLOCK_SCHED)` of the kernel.
#[must_use]
pub fn mp_thread_cpu_time_ns(thread: MpThreadId) -> i64 {
    let Ok(tid) = i32::try_from(thread.id) else {
        return -1;
    };
    // Id 0 names the calling thread for the kernel, and no thread here.
    if tid == 0 {
        return -1;
    }
    clock_gettime(ClockId::from_raw(!tid << 3 | 6))
        .map_or(-1, |ts| ts.tv_sec() * 1_000_000_000 + ts.tv_nsec())
}
