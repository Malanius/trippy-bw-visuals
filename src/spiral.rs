//! Rotating 4-arm spiral painted on the floor plane.
//!
//! The floor quad is drawn with a custom material. Its fragment shader takes each
//! canvas pixel, un-projects it onto the floor plane (`y = -1`) and evaluates the
//! spiral there, so the pattern is foreshortened exactly like the rest of the
//! corridor. Interpolating floor coordinates as vertex attributes would not work:
//! our projection happens on the CPU, so the GPU would interpolate them affinely.

use macroquad::prelude::*;

use crate::corridor;
use crate::projection::{FLOOR_END_Z, NEAR_Z, Projector};
use crate::tempo::Tempo;

const VERTEX: &str = r"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

uniform mat4 Model;
uniform mat4 Projection;

// Canvas pixel position (origin top-left, y down). Linear in screen space, so
// plain interpolation is exact.
varying highp vec2 canvas_pos;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    canvas_pos = position.xy;
}
";

const FRAGMENT: &str = r"#version 100
precision highp float;

varying highp vec2 canvas_pos;

uniform vec2 half_size;    // canvas width and height / 2
uniform float scale;       // pixels per unit of x/z: half the short side
uniform float floor_y;     // floor height below the camera (corridor half-height)
uniform vec2 center;       // spiral centre on the floor, (x, z)
uniform float angle;       // current rotation, radians
uniform float arms;        // number of black arms
uniform float twist;       // radians of curl per world unit of radius

// 1.0 = white floor, 0.0 = black arm.
float floor_color(vec2 px) {
    // Canvas pixel -> view coords, y up; [-1, 1] across the centred square.
    vec2 ndc = vec2(px.x - half_size.x, half_size.y - px.y) / scale;
    // On the floor plane y = -floor_y, so ndc.y = -floor_y / z. The pattern
    // stays circular in world space, so a wider floor shows more of it.
    float z = -floor_y / ndc.y;
    vec2 p = vec2(ndc.x * z, z) - center;

    float r = length(p);
    float theta = atan(p.y, p.x);
    float phase = arms * (theta - twist * r - angle);
    return step(0.0, -sin(phase));
}

void main() {
    // 4-tap rotated-grid supersampling: MSAA only smooths triangle edges, not
    // edges produced inside the shader.
    float c = floor_color(canvas_pos + vec2( 0.125,  0.375))
            + floor_color(canvas_pos + vec2(-0.375,  0.125))
            + floor_color(canvas_pos + vec2( 0.375, -0.125))
            + floor_color(canvas_pos + vec2(-0.125, -0.375));
    gl_FragColor = vec4(vec3(c * 0.25), 1.0);
}
";

pub struct Spiral {
    material: Material,
    /// Current rotation in radians. Accumulated on the CPU so speed changes
    /// never make the pattern jump.
    pub angle: f32,
    /// Rotation speed in radians per second (positive = counter-clockwise seen
    /// from above).
    pub speed: f32,
    pub arms: f32,
    pub twist: f32,
    /// Whether rotation speeds up together with the wall rate.
    pub linked: bool,
    /// How strongly a linked spiral follows the rate (1 = proportional).
    pub follow: f32,
}

impl Spiral {
    pub fn new(speed: f32, twist: f32, follow: f32, linked: bool) -> Self {
        let material = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX,
                fragment: FRAGMENT,
            },
            MaterialParams {
                uniforms: vec![
                    UniformDesc::new("half_size", UniformType::Float2),
                    UniformDesc::new("scale", UniformType::Float1),
                    UniformDesc::new("floor_y", UniformType::Float1),
                    UniformDesc::new("center", UniformType::Float2),
                    UniformDesc::new("angle", UniformType::Float1),
                    UniformDesc::new("arms", UniformType::Float1),
                    UniformDesc::new("twist", UniformType::Float1),
                ],
                ..Default::default()
            },
        )
        .expect("spiral shader failed to compile");

        Self {
            material,
            angle: 0.0,
            speed,
            arms: 4.0,
            twist,
            linked,
            follow,
        }
    }

    /// Speed multiplier from the tempo: `(rate/start)^follow` when linked.
    pub fn multiplier(&self, tempo: &Tempo) -> f32 {
        if self.linked {
            tempo.multiplier(self.follow)
        } else {
            1.0
        }
    }

    /// `multiplier` scales `speed` for this step (see [`Self::multiplier`]).
    pub fn update(&mut self, dt: f32, multiplier: f32) {
        self.angle = (self.angle + self.speed * multiplier * dt).rem_euclid(std::f32::consts::TAU);
    }

    /// Draws the floor quad with the spiral pattern.
    pub fn draw(&self, proj: Projector) {
        let m = &self.material;
        m.set_uniform("half_size", proj.half());
        m.set_uniform("scale", proj.scale());
        m.set_uniform("floor_y", proj.tube().y);
        // Centre of the floor, which matches the reference image.
        m.set_uniform("center", vec2(0.0, f32::midpoint(NEAR_Z, FLOOR_END_Z)));
        m.set_uniform("angle", self.angle);
        m.set_uniform("arms", self.arms);
        m.set_uniform("twist", self.twist);

        gl_use_material(m);
        corridor::draw_world_quad(proj, corridor::floor_corners(proj), WHITE);
        gl_use_default_material();
    }
}
