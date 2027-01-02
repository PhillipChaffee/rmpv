//! The locks and the tables that the host's modules share.
//!
//! With `--cfg loom` the locks are loom's, so that `tests/loom.rs` can run
//! the port under every schedule that loom explores.

use std::collections::BTreeMap;
use std::sync::{Mutex as StdMutex, PoisonError};

#[cfg(loom)]
use loom::sync::{Condvar, Mutex, MutexGuard};
#[cfg(not(loom))]
use std::sync::{Condvar, Mutex, MutexGuard};

/// A lock that hands out what it guards: [`Lock::lock`] takes the value, and
/// [`Lock::unlock`] puts it back. A thread that finds no value waits.
///
/// Before the first `unlock` there is no value, as a `mp_mutex` is unusable
/// before `mp_mutex_init`.
#[derive(Debug)]
pub(crate) struct Lock<T> {
    value: Mutex<Option<T>>,
    unlocked: Condvar,
}

/// `m.lock()`. Nothing panics while one of these mutexes is held.
fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T> Lock<T> {
    #[cfg_attr(
        not(loom),
        expect(
            clippy::missing_const_for_fn,
            reason = "loom's Mutex::new is not const"
        )
    )]
    pub(crate) fn new() -> Self {
        Self {
            value: Mutex::new(None),
            unlocked: Condvar::new(),
        }
    }

    pub(crate) fn lock(&self) -> T {
        self.take(guard(&self.value))
    }

    fn take(&self, mut value: MutexGuard<'_, Option<T>>) -> T {
        loop {
            if let Some(v) = value.take() {
                return v;
            }
            value = self
                .unlocked
                .wait(value)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub(crate) fn unlock(&self, v: T) {
        *guard(&self.value) = Some(v);
        self.unlocked.notify_one();
    }

    /// Unlocks, waits for `cond` and locks again. A broadcast by a thread
    /// that took the lock after this one gave it back is not missed: that
    /// thread needs the mutex, which this one holds until it waits.
    #[expect(
        clippy::significant_drop_tightening,
        reason = "the mutex is held until the wait begins, or a wakeup is lost"
    )]
    pub(crate) fn wait(&self, cond: &Condvar, v: T) -> T {
        let mut value = guard(&self.value);
        *value = Some(v);
        self.unlocked.notify_one();
        let value = cond.wait(value).unwrap_or_else(PoisonError::into_inner);
        self.take(value)
    }
}

/// A map from the numbers that stand for pointers to what they point to. Its
/// mutex is the standard library's also under loom, because it is held only
/// to look a number up.
#[derive(Debug)]
pub(crate) struct Table<T>(StdMutex<(u64, BTreeMap<u64, T>)>);

impl<T> Table<T> {
    /// A table that gives out the numbers from `first` on.
    pub(crate) const fn new(first: u64) -> Self {
        Self(StdMutex::new((first, BTreeMap::new())))
    }

    fn with<R>(&self, f: impl FnOnce(&mut (u64, BTreeMap<u64, T>)) -> R) -> R {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(crate) fn add(&self, value: T) -> u64 {
        self.with(|(next, map)| {
            let id = *next;
            *next += 1;
            map.insert(id, value);
            id
        })
    }

    pub(crate) fn remove(&self, id: u64) -> Option<T> {
        self.with(|(_, map)| map.remove(&id))
    }
}

impl<T: Clone> Table<T> {
    pub(crate) fn get(&self, id: u64) -> Option<T> {
        self.with(|(_, map)| map.get(&id).cloned())
    }
}
