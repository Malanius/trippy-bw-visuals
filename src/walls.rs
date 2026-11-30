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
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct WallRect {
    /// -1.0 = left wall, 1.0 = right wall.
    side: f32,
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
        let x = self.side;
        [
            vec3(x, self.y0, self.z0),
            vec3(x, self.y1, self.z0),
            vec3(x, self.y1, self.z1),
            vec3(x, self.y0, self.z1),
        ]
    }

    /// Brightness in [0, 1]: smooth ramp up after birth, down before expiry.
    fn brightness(&self, now: f64) -> f32 {
        let edge = ((now - self.born).min(self.expires - now) / self.fade).clamp(0.0, 1.0) as f32;
        edge * edge * (3.0 - 2.0 * edge)
    }
}

pub struct Walls {
    pub cfg: WallConfig,
    rects: Vec<WallRect>,
    time: f64,
    /// Next scheduled spawn time per wall (left, right).
    next_spawn: [f64; 2],
}

impl Walls {
    pub fn new(cfg: WallConfig) -> Self {
        let mut walls = Self {
            cfg,
            rects: Vec::new(),
            time: 0.0,
            next_spawn: [0.0; 2],
        };
        walls.next_spawn = [walls.gap(1.0), walls.gap(1.0)];
        walls
    }

    /// Runs the simulation for `secs` so the walls start populated instead of empty.
    pub fn prewarm(&mut self, secs: f32) {
        let step = 1.0 / 60.0;
        for _ in 0..(secs / step) as usize {
            self.update(step, 1.0);
        }
    }

    /// Waiting time until the next spawn: exponential, so spawns form a Poisson
    /// process and intervals look truly random.
    fn gap(&self, rate: f32) -> f64 {
        let u: f32 = gen_range(0.0, 1.0);
        (-(1.0 - u).ln() / (self.cfg.spawns_per_sec * rate)) as f64
    }

    fn spawn(&self, side: f32, born: f64, rate: f32) -> WallRect {
        let c = &self.cfg;
        let height = gen_range(c.height_min, c.height_max).min(2.0 - 2.0 * c.margin);
        let y0 = -height * 0.5;
        // Bias toward narrow rectangles; never wider than tall.
        let width = height * (c.min_width_ratio + (1.0 - c.min_width_ratio) * gen_range(0.0f32, 1.0).powf(1.2));
        let z0 = gen_range(c.near_z, c.far_z);
        let life = (gen_range(c.life_min, c.life_max) / rate) as f64;
        WallRect {
            side,
            z0,
            z1: z0 + width,
            y0,
            y1: y0 + height,
            born,
            expires: born + life,
            fade: (c.fade as f64).min(life * 0.3),
        }
    }

    /// Advances time by `dt`. `rate` scales spawn frequency up and lifetimes down.
    pub fn update(&mut self, dt: f32, rate: f32) {
        // Clamp so a stalled frame doesn't trigger a burst of spawns.
        self.time += dt.min(0.1) as f64;
        for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
            while self.next_spawn[i] <= self.time {
                let rect = self.spawn(side, self.next_spawn[i], rate);
                self.rects.push(rect);
                self.next_spawn[i] += self.gap(rate);
            }
        }
        let now = self.time;
        self.rects.retain(|r| r.expires > now);
    }

    pub fn draw(&self, proj: &Projector) {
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
