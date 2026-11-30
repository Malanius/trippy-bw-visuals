//! White rectangles popping in and out of existence on the two side walls.
//!
//! Rectangles live in wall space: depth `z` along the corridor and height `y`.
//! They are projected every frame, so perspective, shrinking toward the
//! vanishing point and overflowing past the near edge all come for free.
//!
//! Rectangles fade in and out quickly. To keep overlaps merging into a single
//! shape mid-fade (instead of brightening where they stack), each is drawn as an
//! opaque grey, dimmest first: wherever they overlap the brightest wins, which is
//! a max-blend done with draw order.

use macroquad::prelude::*;
use macroquad::rand::gen_range;

use crate::corridor::{self, SURFACE};
use crate::projection::Projector;
use crate::tempo::Tempo;

#[derive(Clone, Debug)]
pub struct WallConfig {
    /// Nearest depth a rectangle may start at. Below 1.0 it overflows the view.
    pub near_z: f32,
    /// Farthest depth a rectangle may start at (effectively the vanishing point).
    pub far_z: f32,
    /// Gap kept between a rectangle and the floor/ceiling (world units, wall is 2 tall).
    /// Rectangles are centred vertically on the wall.
    pub margin: f32,
    pub height_min: f32,
    pub height_max: f32,
    /// Smallest width as a fraction of the rectangle's height.
    pub min_width_ratio: f32,
    /// Average spawns per second on each wall at rate 1.0.
    pub spawns_per_sec: f32,
    /// Lifetime range in seconds at rate 1.0.
    pub life_min: f32,
    pub life_max: f32,
    /// Fade-in and fade-out duration in seconds, capped to a fraction of the
    /// rectangle's lifetime so short-lived ones still reach full white.
    pub fade: f32,
    /// Most rectangles allowed to merge into one connected white shape (the
    /// base value; crowding mode raises it with the rate).
    pub max_cluster: u16,
    /// Placement attempts per spawn before giving up when every spot would
    /// grow a shape past `max_cluster`.
    pub placement_attempts: usize,
}

impl Default for WallConfig {
    fn default() -> Self {
        Self {
            near_z: 0.6,
            far_z: 10.0,
            margin: 0.2,
            height_min: 0.5,
            height_max: 1.5,
            min_width_ratio: 0.02,
            spawns_per_sec: 10.0,
            life_min: 0.4,
            life_max: 3.0,
            fade: 0.15,
            max_cluster: 3,
            placement_attempts: 12,
        }
    }
}

/// Per-step pacing, derived from the tempo each frame.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Multiplies spawn frequency.
    pub spawn_rate: f32,
    /// Divides lifetimes. Equal to `spawn_rate` keeps the number of rectangles
    /// on the walls constant; lower lets the walls fill up.
    pub life_rate: f32,
    /// Most rectangles allowed in one merged shape.
    pub max_cluster: u16,
}

impl Pace {
    /// Faster flicker, same crowding.
    pub fn uniform(rate: f32, max_cluster: u16) -> Self {
        Self {
            spawn_rate: rate,
            life_rate: rate,
            max_cluster,
        }
    }
}

/// Crowding mode: as the rate rises, merged shapes may grow and the walls fill
/// up, instead of the rectangle count staying constant.
#[derive(Clone, Copy, Debug)]
pub struct Crowding {
    pub enabled: bool,
    /// Cluster cap = base cap * (rate/start)^this.
    pub cap_follow: f32,
    /// Rectangle count grows by (rate/start)^this.
    pub density_follow: f32,
}

impl Crowding {
    /// Pace for this frame, plus the density multiplier (for the HUD).
    pub fn pace(&self, tempo: &Tempo, base_cap: u16) -> (Pace, f32) {
        if !self.enabled {
            return (Pace::uniform(tempo.rate, base_cap), 1.0);
        }
        // Lifetimes shrink less than spawn intervals, so the count grows by
        // `density`.
        let density = tempo.multiplier(self.density_follow);
        let cap = (f32::from(base_cap) * tempo.multiplier(self.cap_follow))
            .round()
            .clamp(1.0, f32::from(u16::MAX));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 1..=u16::MAX and rounded just above"
        )]
        let max_cluster = cap as u16;
        let pace = Pace {
            spawn_rate: tempo.rate,
            life_rate: tempo.rate / density,
            max_cluster,
        };
        (pace, density)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

impl Side {
    const BOTH: [Side; 2] = [Side::Left, Side::Right];

    /// The wall's x coordinate in world space.
    fn x(self) -> f32 {
        match self {
            Side::Left => -1.0,
            Side::Right => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct WallRect {
    side: Side,
    z0: f32,
    z1: f32,
    y0: f32,
    y1: f32,
    born: f64,
    expires: f64,
    fade: f64,
}

impl WallRect {
    fn corners(&self) -> [Vec3; 4] {
        let x = self.side.x();
        [
            vec3(x, self.y0, self.z0),
            vec3(x, self.y1, self.z0),
            vec3(x, self.y1, self.z1),
            vec3(x, self.y0, self.z1),
        ]
    }

    /// Brightness in [0, 1]: smooth ramp up after birth, down before expiry.
    fn brightness(&self, now: f64) -> f32 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "value is clamped to [0, 1]"
        )]
        let edge = ((now - self.born).min(self.expires - now) / self.fade).clamp(0.0, 1.0) as f32;
        edge * edge * (3.0 - 2.0 * edge)
    }
}

pub struct Walls {
    pub cfg: WallConfig,
    rects: Vec<WallRect>,
    time: f64,
    /// Rate-scaled clock driving spawns: advances by `dt * rate`, so a rate
    /// change takes effect immediately instead of after an already-scheduled gap.
    spawn_clock: f64,
    /// Next spawn per wall (left, right), on `spawn_clock`.
    next_spawn: [f64; 2],
}

impl Walls {
    pub fn new(cfg: WallConfig) -> Self {
        let mut walls = Self {
            cfg,
            rects: Vec::new(),
            time: 0.0,
            spawn_clock: 0.0,
            next_spawn: [0.0; 2],
        };
        walls.next_spawn = [walls.gap(), walls.gap()];
        walls
    }

    /// Runs the simulation for `secs` so the walls start populated instead of empty.
    pub fn prewarm(&mut self, secs: f32, pace: Pace) {
        let step = 1.0 / 60.0;
        let mut t = 0.0;
        while t < secs {
            self.update(step, pace);
            t += step;
        }
    }

    pub fn count(&self) -> usize {
        self.rects.len()
    }

    /// Waiting time until the next spawn: exponential, so spawns form a Poisson
    /// process and intervals look truly random.
    /// Measured on `spawn_clock`, i.e. at rate 1.0.
    fn gap(&self) -> f64 {
        let u: f32 = gen_range(0.0, 1.0);
        f64::from(-(1.0 - u).ln() / self.cfg.spawns_per_sec)
    }

    fn spawn(&self, side: Side, born: f64, life_rate: f32) -> WallRect {
        let c = &self.cfg;
        let height = gen_range(c.height_min, c.height_max).min(2.0 - 2.0 * c.margin);
        let y0 = -height * 0.5;
        // Bias toward narrow rectangles; never wider than tall.
        let width = height
            * (c.min_width_ratio + (1.0 - c.min_width_ratio) * gen_range(0.0f32, 1.0).powf(1.2));
        let z0 = gen_range(c.near_z, c.far_z);
        let life = f64::from(gen_range(c.life_min, c.life_max) / life_rate);
        WallRect {
            side,
            z0,
            z1: z0 + width,
            y0,
            y1: y0 + height,
            born,
            expires: born + life,
            fade: f64::from(c.fade).min(life * 0.3),
        }
    }

    /// Tries random placements until one keeps every merged shape within
    /// `pace.max_cluster` rectangles. Returns `None` (spawn skipped) if none fit.
    fn spawn_fitting(&self, side: Side, born: f64, pace: Pace) -> Option<WallRect> {
        let spans: Vec<(f32, f32)> = self
            .rects
            .iter()
            .filter(|r| r.side == side)
            .map(|r| (r.z0, r.z1))
            .collect();
        (0..self.cfg.placement_attempts)
            .map(|_| self.spawn(side, born, pace.life_rate))
            .find(|r| cluster_size_with(&spans, (r.z0, r.z1)) <= usize::from(pace.max_cluster))
    }

    /// Advances time by `dt`. The caller keeps `dt` short (see
    /// `app::MAX_FRAME_TIME`), so a stalled frame doesn't spawn a burst.
    pub fn update(&mut self, dt: f32, pace: Pace) {
        let dt = f64::from(dt);
        self.time += dt;
        self.spawn_clock += dt * f64::from(pace.spawn_rate);
        for (i, side) in Side::BOTH.into_iter().enumerate() {
            while self.next_spawn[i] <= self.spawn_clock {
                if let Some(rect) = self.spawn_fitting(side, self.time, pace) {
                    self.rects.push(rect);
                }
                self.next_spawn[i] += self.gap();
            }
        }
        let now = self.time;
        self.rects.retain(|r| r.expires > now);
    }

    pub fn draw(&self, proj: Projector) {
        let mut lit: Vec<(f32, &WallRect)> = self
            .rects
            .iter()
            .map(|r| (r.brightness(self.time), r))
            .filter(|(b, _)| *b > 0.0)
            .collect();
        lit.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (b, r) in lit {
            let color = Color::new(SURFACE.r * b, SURFACE.g * b, SURFACE.b * b, 1.0);
            corridor::draw_world_quad(proj, r.corners(), color);
        }
    }
}

/// Number of rectangles in the merged shape a new span would belong to.
///
/// All rectangles are vertically centred, so on one wall two of them overlap
/// exactly when their depth spans overlap. That reduces merged shapes to
/// connected runs of 1D intervals. The new span may bridge several runs, so the
/// result is the sum of every run it touches, plus itself.
fn cluster_size_with(spans: &[(f32, f32)], new: (f32, f32)) -> usize {
    let mut sorted = spans.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut total = 1;
    // Current run: (start, end, count).
    let mut run: Option<(f32, f32, usize)> = None;
    let mut flush = |r: (f32, f32, usize)| {
        if r.0 <= new.1 && new.0 <= r.1 {
            total += r.2;
        }
    };
    for &(z0, z1) in &sorted {
        run = match run {
            Some((s, e, n)) if z0 <= e => Some((s, e.max(z1), n + 1)),
            Some(r) => {
                flush(r);
                Some((z0, z1, 1))
            }
            None => Some((z0, z1, 1)),
        };
    }
    if let Some(r) = run {
        flush(r);
    }
    total
}

#[cfg(test)]
mod tests {
    use super::cluster_size_with;

    #[test]
    fn isolated_span_is_alone() {
        assert_eq!(cluster_size_with(&[(0.0, 1.0)], (2.0, 3.0)), 1);
    }

    #[test]
    fn counts_whole_run_not_just_direct_overlaps() {
        // A-B-C chain; new span only touches C but joins all three.
        let spans = [(0.0, 1.0), (0.9, 2.0), (1.9, 3.0)];
        assert_eq!(cluster_size_with(&spans, (2.5, 4.0)), 4);
    }

    #[test]
    fn bridging_two_runs_sums_them() {
        let spans = [(0.0, 1.0), (0.5, 1.5), (3.0, 4.0)];
        assert_eq!(cluster_size_with(&spans, (1.2, 3.5)), 4);
        assert_eq!(cluster_size_with(&spans, (2.0, 2.5)), 1);
    }
}
