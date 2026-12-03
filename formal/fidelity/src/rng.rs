//! The random number generator every target's script generator draws from.

/// `SplitMix64`: small, deterministic, and good enough to pick test inputs.
#[derive(Debug)]
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `low..=high`.
    pub(crate) fn range(&mut self, low: i64, high: i64) -> i64 {
        let span = u64::try_from(high - low + 1).unwrap_or(1);
        low + i64::try_from(self.next() % span).unwrap_or(0)
    }

    pub(crate) const fn direction(&mut self) -> i64 {
        if self.next().is_multiple_of(2) { -1 } else { 1 }
    }

    pub(crate) fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        let index = usize::try_from(self.next()).unwrap_or(0) % items.len().max(1);
        items.get(index).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn the_same_seed_gives_the_same_numbers() {
        let (mut a, mut b, mut c) = (Rng(7), Rng(7), Rng(8));
        let first: Vec<u64> = (0..5).map(|_| a.next()).collect();
        let again: Vec<u64> = (0..5).map(|_| b.next()).collect();
        let other: Vec<u64> = (0..5).map(|_| c.next()).collect();
        assert_eq!(first, again);
        assert_ne!(first, other);
    }

    #[test]
    fn range_stays_within_its_bounds_and_reaches_both() {
        let mut rng = Rng(1);
        let drawn: Vec<i64> = (0..1000).map(|_| rng.range(-2, 3)).collect();
        assert!(drawn.iter().all(|n| (-2..=3).contains(n)));
        assert!(drawn.contains(&-2) && drawn.contains(&3));
        assert!((0..20).all(|_| rng.range(4, 4) == 4));
    }

    #[test]
    fn direction_is_one_step_either_way() {
        let mut rng = Rng(3);
        let drawn: Vec<i64> = (0..100).map(|_| rng.direction()).collect();
        assert!(drawn.iter().all(|d| *d == 1 || *d == -1));
        assert!(drawn.contains(&1) && drawn.contains(&-1));
    }

    #[test]
    fn pick_takes_an_item_or_nothing_from_an_empty_slice() {
        let mut rng = Rng(5);
        let items = [10, 20, 30];
        for _ in 0..50 {
            assert!(rng.pick(&items).is_some_and(|item| items.contains(&item)));
        }
        assert_eq!(rng.pick::<i32>(&[]), None);
    }
}
