use std::ops::Range;

/// A deterministic PCG32 generator with a fixed stream and a 64-bit seed.
///
/// Equal seeds and method calls produce equal results across platforms.
/// Intended for simulation and replay. Its state is predictable.
#[derive(Clone, Debug)]
pub struct DetRng {
    state: u64,
}

impl DetRng {
    const INCREMENT: u64 = 1_442_695_040_888_963_407;

    /// Seeds the generator. Zero is a valid seed.
    pub fn new(seed: u64) -> Self {
        let mut rng = Self {
            state: seed.wrapping_add(Self::INCREMENT),
        };
        rng.next_u32();
        rng
    }

    /// Advances the generator and returns 32 random bits.
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(Self::INCREMENT);
        let bits = (((old >> 18) ^ old) >> 27) as u32;
        bits.rotate_right((old >> 59) as u32)
    }

    /// Samples a uniform integer in the given half-open range.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty.
    pub fn range(&mut self, range: Range<u32>) -> u32 {
        assert!(range.start < range.end, "range must be nonempty");
        let width = range.end - range.start;
        // Discard the short bucket so every remainder has the same number of inputs.
        let threshold = width.wrapping_neg() % width;
        loop {
            let bits = self.next_u32();
            if bits >= threshold {
                return range.start + bits % width;
            }
        }
    }

    /// Draw from a 64-bit range, including loot tables whose total weight
    /// exceeds [`u32::MAX`]. Each attempt consumes two consecutive 32-bit draws.
    ///
    /// # Panics
    ///
    /// Panics on an empty range.
    pub fn range_u64(&mut self, range: Range<u64>) -> u64 {
        assert!(range.start < range.end, "range must be nonempty");
        let width = range.end - range.start;
        let threshold = width.wrapping_neg() % width;
        loop {
            let bits = (u64::from(self.next_u32()) << 32) | u64::from(self.next_u32());
            if bits >= threshold {
                return range.start + bits % width;
            }
        }
    }

    /// Shuffle a deck or spawn list in place. Empty and single-entry lists
    /// consume no draws, so they leave the replay stream unchanged.
    pub fn shuffle<T>(&mut self, values: &mut [T]) {
        for last in (1..values.len()).rev() {
            let other = self.range_u64(0..(last as u64 + 1)) as usize;
            values.swap(last, other);
        }
    }

    /// Samples a Bernoulli trial using two draws to form a 53-bit uniform fraction.
    /// Probabilities zero and one always return false and true, respectively.
    ///
    /// # Panics
    ///
    /// Panics unless the probability is finite and between zero and one inclusive.
    pub fn chance(&mut self, probability: f64) -> bool {
        assert!(
            (0.0..=1.0).contains(&probability),
            "probability must be in [0, 1]"
        );
        let high = u64::from(self.next_u32()) << 21;
        let low = u64::from(self.next_u32() >> 11);
        (high | low) as f64 * (1.0 / (1_u64 << 53) as f64) < probability
    }
}
