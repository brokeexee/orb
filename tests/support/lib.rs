//! Support code for the workspace-level tests.
//!
//! The property tests need random inputs and must be reproducible without a
//! dependency, so this module carries a small deterministic generator
//! (SplitMix64). Every test names its seed; a failure can be replayed by
//! running the same test again.

use orb_core::Amount;

/// SplitMix64. Not for cryptography; it only has to spread test inputs.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A value in `0..n`. `n` must be positive. The slight modulo bias is
    /// irrelevant for test generation.
    pub fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0);
        self.next_u64() % n
    }

    /// A value in `lo..=hi`.
    pub fn range(&mut self, lo: u64, hi: u64) -> u64 {
        assert!(lo <= hi);
        lo + self.below(hi - lo + 1)
    }

    pub fn chance(&mut self, numerator: u64, denominator: u64) -> bool {
        self.below(denominator) < numerator
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }

    /// An amount of `lo..=hi` hundredths.
    pub fn cents(&mut self, lo: u64, hi: u64) -> Amount {
        Amount::from_cents(self.range(lo, hi) as i64)
    }

    /// An amount of `lo..=hi` micro-units, for exercising rounding.
    pub fn micro(&mut self, lo: u64, hi: u64) -> Amount {
        Amount::from_micro(self.range(lo, hi) as i128)
    }
}

/// Runs `body` once per seed in `0..cases`, labelling a panic with the seed.
pub fn for_seeds(cases: u64, mut body: impl FnMut(u64, &mut Rng)) {
    for seed in 0..cases {
        let mut rng = Rng::new(seed.wrapping_mul(0xA24B_AED4_963E_E407) ^ 0x5EED);
        body(seed, &mut rng);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generator_is_deterministic() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        let xs: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let ys: Vec<u64> = (0..8).map(|_| b.next_u64()).collect();
        assert_eq!(xs, ys);
        assert_ne!(xs[0], xs[1]);
    }

    #[test]
    fn known_first_output() {
        // First output of SplitMix64 seeded with zero.
        assert_eq!(Rng::new(0).next_u64(), 0xE220_A839_7B1D_CDAF);
    }

    #[test]
    fn ranges_are_respected() {
        let mut r = Rng::new(7);
        for _ in 0..1_000 {
            let v = r.range(10, 13);
            assert!((10..=13).contains(&v));
        }
    }
}
