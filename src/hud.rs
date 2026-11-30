//! On-screen readout and key help. Drawn on the window, not the canvas, so it
//! never ends up in screenshots of the canvas or recordings.

use macroquad::prelude::*;

use crate::spiral::Flow;
use crate::tempo::Tempo;

pub struct HudInfo<'a> {
    pub tempo: &'a Tempo,
    pub spiral_speed: f32,
    pub spiral_mult: f32,
    pub spiral_linked: bool,
    pub flow: &'a Flow,
    pub rects: usize,
    pub crowding: bool,
    pub cluster_cap: usize,
    pub density: f32,
    pub paused: bool,
    pub seed: u64,
}

const KEYS: &[&str] = &[
    "A        toggle acceleration",
    "Up/Down  rate x/÷ 1.1",
    "./,      max rate x/÷ 1.1",
    "0        reset rate, stop accel",
    "]/[      spiral base speed +/-",
    "S        link spiral to rate",
    "W        spiral flow (experiment)",
    "C        crowding",
    "R        start/stop recording",
    "Space    pause",
    "F        fullscreen",
    "H        hide this",
    "Q/Esc    quit",
];

/// Recording indicator, top-right. Shown even when the HUD is hidden.
pub fn draw_recording(seconds: f32, frames: u64) {
    let text = format!(
        "REC {:02}:{:05.2}  {} frames",
        (seconds / 60.0) as u32,
        seconds % 60.0,
        frames
    );
    let size = 22.0;
    let w = measure_text(&text, None, size as u16, 1.0).width;
    let x = screen_width() - w - 40.0;
    draw_rectangle(
        x - 30.0,
        8.0,
        w + 60.0,
        32.0,
        Color::new(0.0, 0.0, 0.0, 0.8),
    );
    draw_circle(x - 12.0, 24.0, 7.0, RED);
    draw_text(&text, x, 31.0, size, RED);
}

pub fn draw(info: &HudInfo) {
    let t = info.tempo;
    let mut lines = vec![
        format!(
            "rate {:.2} / max {:.2}{}",
            t.rate,
            t.max_rate,
            if info.paused { "   PAUSED" } else { "" }
        ),
        format!(
            "accel {}  (strength {:.3}, curve {:.2})",
            if t.accelerating { "ON" } else { "off" },
            t.strength,
            t.curve
        ),
        format!(
            "spiral {:+.3} rad/s  (base {:+.3} x{:.2}, {})",
            info.spiral_speed * info.spiral_mult,
            info.spiral_speed,
            info.spiral_mult,
            if info.spiral_linked {
                "linked"
            } else {
                "unlinked"
            }
        ),
        format!(
            "flow {}  {:+.2} u/s  depth {:.2}",
            if info.flow.enabled { "ON" } else { "off" },
            info.flow.speed,
            info.flow.level()
        ),
        format!(
            "crowding {}  cap {}  density x{:.2}",
            if info.crowding { "ON" } else { "off" },
            info.cluster_cap,
            info.density
        ),
        format!(
            "rects {}  fps {}  seed {}",
            info.rects,
            get_fps(),
            info.seed
        ),
        String::new(),
    ];
    lines.extend(KEYS.iter().map(|s| s.to_string()));

    let size = 20.0;
    let line_h = size * 1.1;
    let pad = 10.0;
    let width = lines
        .iter()
        .map(|l| measure_text(l, None, size as u16, 1.0).width)
        .fold(0.0, f32::max);
    draw_rectangle(
        pad,
        pad,
        width + 2.0 * pad,
        line_h * lines.len() as f32 + pad,
        Color::new(0.0, 0.0, 0.0, 0.8),
    );
    for (i, l) in lines.iter().enumerate() {
        draw_text(
            l,
            2.0 * pad,
            pad + line_h * (i as f32 + 1.0),
            size,
            Color::new(1.0, 0.3, 0.3, 1.0),
        );
    }
}
