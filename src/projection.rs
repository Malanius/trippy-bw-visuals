//! Single-point perspective for a square corridor.
//!
//! World space: the camera sits at the origin looking down +z. The corridor is a
//! square tube with walls at `x = ±1`, ceiling at `y = +1` and floor at `y = -1`.
//! With a focal length of 1, the tube's cross-section at `z = NEAR_Z` exactly
//! fills the canvas's centred square (its short side), and the vanishing point
//! is the canvas centre. A wider or taller canvas sees more of the same tube,
//! closer to the camera.

use macroquad::math::{Vec2, Vec3, vec2};

/// Depth at which the corridor cross-section touches the centred square's edges.
pub const NEAR_Z: f32 = 1.0;
/// Depth where ceiling and floor end. At `3 * NEAR_Z` their far edge sits on
/// the middle third of the centred square, matching the reference image.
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

    /// Nearest depth at which the side walls are still in view.
    pub fn wall_near_z(self) -> f32 {
        NEAR_Z * self.scale / self.half.x
    }

    /// Nearest depth at which the floor and ceiling are still in view.
    pub fn floor_near_z(self) -> f32 {
        NEAR_Z * self.scale / self.half.y
    }

    pub fn project(self, p: Vec3) -> Vec2 {
        let inv_z = 1.0 / p.z;
        vec2(
            self.half.x + self.scale * (p.x * inv_z),
            self.half.y - self.scale * (p.y * inv_z),
        )
    }
}
