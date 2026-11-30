//! How fast the walls churn, and the optional build-up over time.
//!
//! `rate` multiplies the spawn frequency and divides rectangle lifetimes. When
//! acceleration is on, it grows by
//!
//! ```text
//! d(rate)/dt = strength * rate^curve
//! ```
//!
//! `curve = 0` is linear growth and `curve = 1` exponential. Values in between
//! start slow and keep speeding up without exploding: the default 0.5 makes
//! `sqrt(rate)` grow linearly, so rate grows quadratically. Being a rate of
//! change (not a fixed timeline), it continues smoothly from whatever rate you
//! set by hand.

pub const MIN_RATE: f32 = 0.05;

#[derive(Clone, Debug)]
pub struct Tempo {
    pub rate: f32,
    /// Rate restored by reset.
    pub base_rate: f32,
    /// Acceleration never pushes past this. Manual changes can't either.
    pub max_rate: f32,
    pub accelerating: bool,
    pub strength: f32,
    pub curve: f32,
}

impl Tempo {
    pub fn update(&mut self, dt: f32) {
        if self.accelerating && self.rate < self.max_rate {
            self.rate += self.strength * self.rate.powf(self.curve) * dt;
        }
        self.rate = self.rate.clamp(MIN_RATE, self.max_rate);
    }

    /// Multiplies the rate, e.g. 1.1 for +10 %.
    pub fn scale(&mut self, factor: f32) {
        self.rate = (self.rate * factor).clamp(MIN_RATE, self.max_rate);
    }

    pub fn scale_max(&mut self, factor: f32) {
        self.max_rate = (self.max_rate * factor).max(MIN_RATE);
        self.rate = self.rate.min(self.max_rate);
    }

    /// How far the rate has moved from its starting value, raised to `follow`.
    /// Lets other motion (the spiral) speed up together with the walls:
    /// `follow = 1` keeps them proportional, 0.5 follows more gently.
    pub fn multiplier(&self, follow: f32) -> f32 {
        (self.rate / self.base_rate).powf(follow)
    }

    pub fn reset(&mut self) {
        self.rate = self.base_rate.min(self.max_rate);
        self.accelerating = false;
    }
}

#[cfg(test)]
mod tests {
    use super::Tempo;

    #[track_caller]
    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-5,
            "expected {expected}, got {actual}"
        );
    }

    fn tempo() -> Tempo {
        Tempo {
            rate: 1.0,
            base_rate: 1.0,
            max_rate: 4.0,
            accelerating: true,
            strength: 0.05,
            curve: 0.5,
        }
    }

    #[test]
    fn idle_when_acceleration_off() {
        let mut t = Tempo {
            accelerating: false,
            ..tempo()
        };
        t.update(100.0);
        assert_close(t.rate, 1.0);
    }

    #[test]
    fn speeds_up_ever_faster_and_stops_at_max() {
        let mut t = tempo();
        let mut prev_gain = 0.0;
        // sqrt(rate) grows 0.025/s, so rate stays below max for these 30 s.
        for _ in 0..3 {
            let before = t.rate;
            for _ in 0..600 {
                t.update(1.0 / 60.0);
            }
            let gain = t.rate - before;
            assert!(gain > prev_gain, "growth should accelerate");
            prev_gain = gain;
        }
        for _ in 0..100_000 {
            t.update(1.0 / 60.0);
        }
        assert_close(t.rate, 4.0);
    }

    #[test]
    fn manual_changes_respect_bounds() {
        let mut t = tempo();
        t.scale(100.0);
        assert_close(t.rate, 4.0);
        t.scale_max(0.5);
        assert_close(t.rate, 2.0);
    }

    #[test]
    fn multiplier_tracks_rate_relative_to_base() {
        let t = Tempo {
            rate: 4.0,
            ..tempo()
        };
        assert_close(t.multiplier(1.0), 4.0);
        assert_close(t.multiplier(0.5), 2.0);
        assert_close(t.multiplier(0.0), 1.0);
    }
}
