//! Static corridor: black walls (the cleared background), white ceiling and floor
//! that end at `FLOOR_END_Z`, leaving the walls to run on to the vanishing point.

use macroquad::prelude::*;

use crate::projection::{FLOOR_END_Z, Projector};

pub const WALL: Color = BLACK;
pub const SURFACE: Color = WHITE;

/// Draws a quad given in world space as two triangles.
pub fn draw_world_quad(proj: Projector, corners: [Vec3; 4], color: Color) {
    let [a, b, c, d] = corners.map(|p| proj.project(p));
    draw_triangle(a, b, c, color);
    draw_triangle(a, c, d, color);
}

/// Floor quad corners in world space, near edge first. The near edge is the
/// nearest depth still in view, so a tall canvas shows more floor.
pub fn floor_corners(proj: Projector) -> [Vec3; 4] {
    let near = proj.floor_near_z();
    [
        vec3(-1.0, -1.0, near),
        vec3(1.0, -1.0, near),
        vec3(1.0, -1.0, FLOOR_END_Z),
        vec3(-1.0, -1.0, FLOOR_END_Z),
    ]
}

pub fn ceiling_corners(proj: Projector) -> [Vec3; 4] {
    floor_corners(proj).map(|p| vec3(p.x, -p.y, p.z))
}

/// Clears to the wall colour and draws the ceiling. The floor is drawn by
/// [`crate::spiral::Spiral`].
pub fn draw(proj: Projector) {
    clear_background(WALL);
    draw_world_quad(proj, ceiling_corners(proj), SURFACE);
}
