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

const VERTEX: &str = r#"#version 100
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
"#;

const FRAGMENT: &str = r#"#version 100
precision highp float;

varying highp vec2 canvas_pos;

uniform float half_size;   // canvas size / 2
uniform vec2 center;       // spiral centre on the floor, (x, z)
uniform float angle;       // current rotation, radians
uniform float arms;        // number of black arms
uniform float twist;       // radians of curl per world unit of radius
uniform float flow_level;  // arm-width modulation depth, 0 = plain arms
uniform float flow_phase;  // travelling-wave phase, radians
uniform float flow_wavelength; // world units between bulges along an arm

const float TAU = 6.28318530718;

// 1.0 = white floor, 0.0 = black arm.
float floor_color(vec2 px) {
    // Canvas pixel -> normalised device coords in [-1, 1], y up.
    vec2 ndc = vec2(px.x - half_size, half_size - px.y) / half_size;
    // On the floor plane y = -1, so ndc.y = -1 / z.
    float z = -1.0 / ndc.y;
    vec2 p = vec2(ndc.x * z, z) - center;

    float r = length(p);
    float theta = atan(p.y, p.x);
    float phase = arms * (theta - twist * r - angle);
    // Share of each arm period that is black. 0.5 gives equal black/white
    // arms; a travelling wave along the radius makes the arms bulge and thin,
    // and the bulges move in or out along the arms. (Pure radial motion of the
    // arms themselves would look identical to rotation, so the flow has to be
    // carried by something varying along them.)
    float duty = 0.5 + flow_level * sin(TAU * r / flow_wavelength - flow_phase);
    return step(duty, fract(phase / TAU));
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
"#;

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
    pub flow: Flow,
}

/// Bulges travelling along the arms (experiment).
#[derive(Clone, Debug)]
pub struct Flow {
    pub enabled: bool,
    /// Target modulation depth when enabled (0..0.5).
    pub amount: f32,
    /// World units per second; negative flows inward, toward the centre.
    pub speed: f32,
    pub wavelength: f32,
    /// Current depth, eased toward `amount`/0 so toggling doesn't snap.
    level: f32,
    phase: f32,
}

impl Flow {
    pub fn new(enabled: bool, amount: f32, speed: f32, wavelength: f32) -> Self {
        Self {
            enabled,
            amount,
            speed,
            wavelength,
            level: if enabled { amount } else { 0.0 },
            phase: 0.0,
        }
    }

    pub fn level(&self) -> f32 {
        self.level
    }
}

impl Spiral {
    pub fn new(speed: f32, twist: f32, flow: Flow) -> Self {
        let material = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX,
                fragment: FRAGMENT,
            },
            MaterialParams {
                uniforms: vec![
                    UniformDesc::new("half_size", UniformType::Float1),
                    UniformDesc::new("center", UniformType::Float2),
                    UniformDesc::new("angle", UniformType::Float1),
                    UniformDesc::new("arms", UniformType::Float1),
                    UniformDesc::new("twist", UniformType::Float1),
                    UniformDesc::new("flow_level", UniformType::Float1),
                    UniformDesc::new("flow_phase", UniformType::Float1),
                    UniformDesc::new("flow_wavelength", UniformType::Float1),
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
            flow,
        }
    }

    /// `multiplier` scales `speed` for this step (e.g. to follow the wall rate).
    pub fn update(&mut self, dt: f32, multiplier: f32) {
        use std::f32::consts::TAU;
        self.angle = (self.angle + self.speed * multiplier * dt).rem_euclid(TAU);

        let f = &mut self.flow;
        f.phase = (f.phase + TAU * f.speed / f.wavelength * multiplier * dt).rem_euclid(TAU);
        // Ease the depth over ~0.5 s.
        let target = if f.enabled { f.amount } else { 0.0 };
        let step = f.amount.max(0.01) * 2.0 * dt;
        f.level += (target - f.level).clamp(-step, step);
    }

    /// Draws the floor quad with the spiral pattern.
    pub fn draw(&self, proj: &Projector) {
        let m = &self.material;
        m.set_uniform("half_size", proj.half_size());
        // Centre of the floor, which matches the reference image.
        m.set_uniform("center", vec2(0.0, (NEAR_Z + FLOOR_END_Z) * 0.5));
        m.set_uniform("angle", self.angle);
        m.set_uniform("arms", self.arms);
        m.set_uniform("twist", self.twist);
        m.set_uniform("flow_level", self.flow.level);
        m.set_uniform("flow_phase", self.flow.phase);
        m.set_uniform("flow_wavelength", self.flow.wavelength);

        gl_use_material(m);
        corridor::draw_world_quad(proj, corridor::floor_corners(), WHITE);
        gl_use_default_material();
    }
}
