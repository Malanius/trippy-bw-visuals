//! Seeded, stateless randomness.
//!
//! Every random value is a hash of the seed and the event it's for (which wall,
//! which spawn, which placement attempt, what the value is used for). Nothing
//! depends on how many values were drawn before, so an extra placement attempt
//! or a new kind of value doesn't reshuffle everything after it, and the two
//! walls don't affect each other.

/// `SplitMix64`'s mixing function: a fast, well-scrambled 64-bit permutation.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Identifies one random event. Narrow it with [`Key::with`], then read a
/// value from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key(u64);

impl Key {
    pub fn new(seed: u64) -> Self {
        Self(mix(seed))
    }

    /// A key for a sub-event of this one, such as "spawn 17" of a wall.
    #[must_use]
    pub fn with(self, part: u64) -> Self {
        Self(mix(self.0 ^ mix(part)))
    }

    /// Uniform in [0, 1).
    pub fn unit(self) -> f32 {
        #[expect(clippy::cast_precision_loss, reason = "a 24-bit value is exact in f32")]
        let bits = (self.0 >> 40) as f32;
        bits / 16_777_216.0
    }

    /// Uniform in [lo, hi).
    pub fn range(self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
}

#[cfg(test)]
mod tests {
    use super::Key;

    #[test]
    fn same_key_same_value() {
        let a = Key::new(42).with(1).with(7);
        let b = Key::new(42).with(1).with(7);
        assert_eq!(a, b);
        assert_ne!(a, Key::new(43).with(1).with(7));
        assert_ne!(a, Key::new(42).with(7).with(1));
    }

    #[test]
    fn unit_is_in_range_and_spread() {
        let key = Key::new(1);
        let values: Vec<f32> = (0..10_000).map(|i| key.with(i).unit()).collect();
        assert!(values.iter().all(|v| (0.0..1.0).contains(v)));
        let mean = values.iter().sum::<f32>() / 10_000.0;
        assert!((mean - 0.5).abs() < 0.02, "mean {mean}");
    }
}
