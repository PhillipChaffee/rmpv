//! `qsort` of the C library, which decides what mpv gets from a comparison
//! function that is no order.

use std::cell::RefCell;
use std::ffi::c_int;

use rmpv_common::clib::{Compar, qsort as port};
use rmpv_common_difftest::{N, run};
use rmpv_misc_difftest::c;
use rmpv_misc_difftest::input::Rng;

/// Compares two elements by a table of the answers for their kinds, which
/// are their remainders, and notes which ones it was asked about.
struct Table {
    answers: Vec<c_int>,
    kinds: usize,
    calls: RefCell<Vec<i64>>,
}

impl Compar<usize> for Table {
    fn compar(&self, a: usize, b: usize) -> i32 {
        let pair = i64::try_from(a << 32 | b).unwrap_or(-1);
        self.calls.borrow_mut().push(pair);
        self.answers[a % self.kinds * self.kinds + b % self.kinds]
    }
}

/// Any answers: in most tables they contradict each other.
fn no_order(rng: &mut Rng) -> Table {
    let kinds = 1 + rng.below(12);
    let answers = (0..kinds * kinds)
        .map(|_| match rng.below(6) {
            0 => 0,
            1 => rng.int(),
            2 | 3 => 1,
            _ => -1,
        })
        .collect();
    Table {
        answers,
        kinds,
        calls: RefCell::default(),
    }
}

/// The order of the kinds, in which many elements are equal.
fn order(rng: &mut Rng) -> Table {
    let kinds = 1 + rng.below(12);
    let answers = (0..kinds * kinds)
        .map(|n| (n / kinds).cmp(&(n % kinds)) as c_int)
        .collect();
    Table {
        answers,
        kinds,
        calls: RefCell::default(),
    }
}

/// Sorts the same elements with both, and compares the results and the
/// pairs that were compared.
fn same(rng: &mut Rng, len: usize, table: &Table) {
    let mut c_base: Vec<usize> = (0..len).map(|_| rng.below(1000)).collect();
    let mut r_base = c_base.clone();
    let mut c_calls = vec![0; len * 16];
    let num_calls = c!(dt_qsort(
        c_base.as_mut_ptr(),
        len,
        table.answers.as_ptr(),
        table.kinds,
        c_calls.as_mut_ptr()
    ));
    port(&mut r_base, table);
    assert_eq!(c_base, r_base);
    assert_eq!(c_calls[..num_calls], *table.calls.borrow());
}

#[test]
fn qsort() {
    run("qsort without an order", 60, N, |rng| {
        let (len, table) = (rng.below(40), no_order(rng));
        same(rng, len, &table);
    });
    run("qsort", 61, N, |rng| {
        let (len, table) = (rng.below(40), order(rng));
        same(rng, len, &table);
    });
    // From 129 elements on, glibc's buffer comes from malloc.
    run("qsort of many elements", 62, N / 50, |rng| {
        let (len, table) = (120 + rng.below(1000), no_order(rng));
        same(rng, len, &table);
    });
}
