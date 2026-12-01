//! Single-point perspective for a corridor shaped like the frame.
//!
//! World space: the camera sits at the origin looking down +z. The corridor is a
//! tube with walls at `x = ±tube.x`, ceiling at `y = +tube.y` and floor at
//! `y = -tube.y`. On a square canvas `tube` is (1, 1), a cube corridor; other
//! aspects stretch the cross-section to match, so with a focal length of 1 the
//! cross-section at `z = NEAR_Z` always exactly fills the canvas, and the
//! vanishing point is the canvas centre.

use macroquad::math::{Vec2, Vec3, vec2};

/// Depth at which the corridor cross-section touches the canvas edges.
pub const NEAR_Z: f32 = 1.0;
/// Depth where ceiling and floor end. At `3 * NEAR_Z` their far edge sits on
/// the middle third of the canvas, matching the reference image.
pub const FLOOR_END_Z: f32 = 3.0;

/// Maps world points to canvas pixels (origin top-left, y down).
#[derive(Clone, Copy, Debug)]
pub struct Projector {
    /// Half the canvas width and height in pixels.
    half: Vec2,
    /// Pixels per unit of `x/z` or `y/z`: half the short side.
    scale: f32,
}

impl Projector {
    pub fn new(width: f32, height: f32) -> Self {
        let half = vec2(width, height) * 0.5;
        Self {
            half,
            scale: half.x.min(half.y),
        }
    }

    pub fn half(self) -> Vec2 {
        self.half
    }

    pub fn scale(self) -> f32 {
        self.scale
    }

    /// Corridor half-width and half-height: (1, 1) on a square canvas, and
    /// stretched along the long side otherwise.
    pub fn tube(self) -> Vec2 {
        self.half / self.scale
    }

    pub fn project(self, p: Vec3) -> Vec2 {
        let inv_z = 1.0 / p.z;
        vec2(
            self.half.x + self.scale * (p.x * inv_z),
            self.half.y - self.scale * (p.y * inv_z),
        )
    }
}
