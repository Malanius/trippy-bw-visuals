//! Single-point perspective for a square corridor.
//!
//! World space: the camera sits at the origin looking down +z. The corridor is a
//! square tube with walls at `x = ±1`, ceiling at `y = +1` and floor at `y = -1`.
//! With a focal length of 1, the tube's cross-section at `z = NEAR_Z` exactly
//! fills the square canvas, and the vanishing point is the canvas centre.

use macroquad::math::{Vec2, Vec3, vec2};

/// Depth at which the corridor cross-section touches the canvas edges.
pub const NEAR_Z: f32 = 1.0;
/// Depth where ceiling and floor end. At `3 * NEAR_Z` their far edge sits on
/// the middle third of the canvas, matching the reference image.
pub const FLOOR_END_Z: f32 = 3.0;

/// Maps world points to canvas pixels (origin top-left, y down).
#[derive(Clone, Copy, Debug)]
pub struct Projector {
    half: f32,
}

impl Projector {
    pub fn new(canvas_size: f32) -> Self {
        Self {
            half: canvas_size * 0.5,
        }
    }

    pub fn half_size(&self) -> f32 {
        self.half
    }

    pub fn project(&self, p: Vec3) -> Vec2 {
        let inv_z = 1.0 / p.z;
        vec2(
            self.half * (1.0 + p.x * inv_z),
            self.half * (1.0 - p.y * inv_z),
        )
    }
}
