//! Tables of the values Aeneas cannot take: closures, `dyn` objects, values
//! behind a lock or an `Arc`.
//!
//! A handle type of the port (`Cancel`, `MpvGlobal`, `StreamCbInfo`,
//! `AvioContext`) holds the number of an entry in a table here, where the C
//! has a pointer. Copying the number is copying the pointer. The entry
//! lives until the owner frees the object, as the C object does.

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
    map: BTreeMap<u64, Arc<T>>,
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

    /// Adds `value` and returns its number.
    pub fn insert(&self, value: Arc<T>) -> u64 {
        let mut slots = self.lock();
        let id = slots.next;
        slots.next += 1;
        slots.map.insert(id, value);
        id
    }

    /// The value of entry `id`.
    ///
    /// # Panics
    ///
    /// If there is no entry `id`: the object was freed, or never made.
    #[must_use]
    pub fn get(&self, id: u64) -> Arc<T> {
        match self.lock().map.get(&id) {
            Some(value) => Arc::clone(value),
            None => unreachable!("no entry {id}"),
        }
    }

    /// Removes entry `id`. The value is dropped after the table is
    /// unlocked: dropping it may remove an entry of this table.
    ///
    /// # Panics
    ///
    /// If there is no entry `id`.
    pub fn remove(&self, id: u64) {
        let removed = self.lock().map.remove(&id);
        match removed {
            Some(value) => drop(value),
            None => unreachable!("no entry {id}"),
        }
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
    fn an_entry_lives_until_it_is_removed() {
        let table = Table::new();
        let value = Arc::new(7);
        let id = table.insert(Arc::clone(&value));
        assert_eq!(*table.get(id), 7);
        assert_eq!(Arc::strong_count(&value), 2, "the table holds it");
        table.remove(id);
        assert_eq!(Arc::strong_count(&value), 1, "entry dropped");
    }

    #[test]
    fn numbers_start_at_one_and_are_not_reused() {
        let table = Table::default();
        let a = table.insert(Arc::new(()));
        table.remove(a);
        let b = table.insert(Arc::new(()));
        assert_eq!((a, b), (1, 2));
    }

    #[test]
    fn a_value_may_remove_an_entry_of_its_table_when_dropped() {
        static TABLE: Table<Guard> = Table::new();
        struct Guard(Option<u64>);
        impl Drop for Guard {
            fn drop(&mut self) {
                if let Some(id) = self.0 {
                    TABLE.remove(id);
                }
            }
        }
        let inner = TABLE.insert(Arc::new(Guard(None)));
        let outer = TABLE.insert(Arc::new(Guard(Some(inner))));
        TABLE.remove(outer);
        assert!(TABLE.lock().map.is_empty());
    }

    #[test]
    #[should_panic(expected = "no entry 5")]
    fn get_of_a_missing_entry_panics() {
        let _ = Table::<()>::new().get(5);
    }

    #[test]
    #[should_panic(expected = "no entry 5")]
    fn remove_of_a_missing_entry_panics() {
        Table::<()>::new().remove(5);
    }
}
