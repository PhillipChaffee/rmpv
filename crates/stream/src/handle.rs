//! Tables of the values Aeneas cannot take: closures, `dyn` objects, values
//! behind a lock or an `Arc`.
//!
//! A type that a [`crate::stream_h::Stream`] holds and whose value is one of
//! these (`Cancel`, `MpvGlobal`, `StreamCbInfo`, `AvioContext`) holds only
//! the number of an entry in a table here, so that Aeneas translates the
//! type as a structure with a number in it. Its module, opaque to Aeneas,
//! reaches the value through the number. The number stands where the C has
//! a pointer.
//!
//! An entry counts the handles that name it, as an `Arc` counts its
//! pointers, and its value is dropped with the last of them.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A table of `T`, for a `static`.
#[derive(Debug)]
pub struct Table<T> {
    slots: Mutex<Slots<T>>,
}

#[derive(Debug)]
struct Slots<T> {
    /// The number the next entry gets. 0 is never used, so that a handle
    /// may keep it for NULL.
    next: u64,
    /// Each entry with the number of handles that name it.
    map: BTreeMap<u64, (Arc<T>, usize)>,
}

impl<T> Table<T> {
    /// An empty table.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: Mutex::new(Slots {
                next: 1,
                map: BTreeMap::new(),
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Slots<T>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds `value`, named by one handle, and returns its number.
    pub fn insert(&self, value: Arc<T>) -> u64 {
        let mut slots = self.lock();
        let id = slots.next;
        slots.next += 1;
        slots.map.insert(id, (value, 1));
        id
    }

    /// The value of entry `id`.
    ///
    /// # Panics
    ///
    /// If no handle names `id`, which a handle's owner cannot cause.
    #[must_use]
    pub fn get(&self, id: u64) -> Arc<T> {
        match self.lock().map.get(&id) {
            Some((value, _)) => Arc::clone(value),
            None => unreachable!("no entry {id}"),
        }
    }

    /// Counts one more handle for entry `id`, and returns `id`.
    ///
    /// # Panics
    ///
    /// If no handle names `id`.
    pub fn share(&self, id: u64) -> u64 {
        match self.lock().map.get_mut(&id) {
            Some((_, refs)) => *refs += 1,
            None => unreachable!("no entry {id}"),
        }
        id
    }

    /// Counts one handle less for entry `id`, and removes the entry with the
    /// last one. The value is dropped after the table is unlocked: dropping
    /// it may release a handle of this table.
    ///
    /// # Panics
    ///
    /// If no handle names `id`.
    pub fn release(&self, id: u64) {
        let removed = {
            let mut slots = self.lock();
            let last = match slots.map.get_mut(&id) {
                Some((_, refs)) => {
                    *refs -= 1;
                    *refs == 0
                }
                None => unreachable!("no entry {id}"),
            };
            if last { slots.map.remove(&id) } else { None }
        };
        drop(removed);
    }
}

impl<T> Default for Table<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_lives_until_its_last_handle_is_released() {
        let table = Table::new();
        let value = Arc::new(7);
        let id = table.insert(Arc::clone(&value));
        assert_eq!(table.share(id), id);
        assert_eq!(*table.get(id), 7);
        table.release(id);
        assert_eq!(Arc::strong_count(&value), 2, "one handle left");
        table.release(id);
        assert_eq!(Arc::strong_count(&value), 1, "entry dropped");
    }

    #[test]
    fn numbers_start_at_one_and_are_not_reused() {
        let table = Table::default();
        let a = table.insert(Arc::new(()));
        table.release(a);
        let b = table.insert(Arc::new(()));
        assert_eq!((a, b), (1, 2));
    }

    #[test]
    fn a_value_may_release_a_handle_of_its_table_when_dropped() {
        static TABLE: Table<Guard> = Table::new();
        struct Guard(Option<u64>);
        impl Drop for Guard {
            fn drop(&mut self) {
                if let Some(id) = self.0 {
                    TABLE.release(id);
                }
            }
        }
        let inner = TABLE.insert(Arc::new(Guard(None)));
        let outer = TABLE.insert(Arc::new(Guard(Some(inner))));
        TABLE.release(outer);
        assert!(TABLE.lock().map.is_empty());
    }

    #[test]
    #[should_panic(expected = "no entry 5")]
    fn get_of_a_missing_entry_panics() {
        let _ = Table::<()>::new().get(5);
    }

    #[test]
    #[should_panic(expected = "no entry 5")]
    fn share_of_a_missing_entry_panics() {
        let _ = Table::<()>::new().share(5);
    }

    #[test]
    #[should_panic(expected = "no entry 5")]
    fn release_of_a_missing_entry_panics() {
        Table::<()>::new().release(5);
    }
}
