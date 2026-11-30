//! On-screen readout and key help. Drawn on the window, not the canvas, so it
//! never ends up in screenshots of the canvas or recordings.

use macroquad::prelude::*;

use crate::tempo::Tempo;

pub struct HudInfo<'a> {
    pub tempo: &'a Tempo,
    pub spiral_speed: f32,
    pub spiral_mult: f32,
    pub spiral_linked: bool,
    pub rects: usize,
    pub crowding: bool,
    pub cluster_cap: u16,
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
    "C        crowding",
    "R        start/stop recording",
    "Space    pause",
    "F        fullscreen",
    "H        hide this",
    "Q/Esc    quit",
];

const HUD_FONT: u16 = 20;
const REC_FONT: u16 = 22;
const PANEL: Color = Color::new(0.0, 0.0, 0.0, 0.8);
const TEXT: Color = Color::new(1.0, 0.3, 0.3, 1.0);

fn on_off(on: bool) -> &'static str {
    if on { "ON" } else { "off" }
}

/// Recording indicator, top-right. Shown even when the HUD is hidden.
pub fn draw_recording(seconds: f64, frames: u32) {
    let text = format!(
        "REC {:02.0}:{:05.2}  {frames} frames",
        (seconds / 60.0).floor(),
        seconds % 60.0,
    );
    let w = measure_text(&text, None, REC_FONT, 1.0).width;
    let x = screen_width() - w - 40.0;
    draw_rectangle(x - 30.0, 8.0, w + 60.0, 32.0, PANEL);
    draw_circle(x - 12.0, 24.0, 7.0, RED);
    draw_text(&text, x, 31.0, f32::from(REC_FONT), RED);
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
            on_off(t.accelerating),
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
            "crowding {}  cap {}  density x{:.2}",
            on_off(info.crowding),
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
    lines.extend(KEYS.iter().map(ToString::to_string));

    let size = f32::from(HUD_FONT);
    let line_h = size * 1.1;
    let pad = 10.0;
    let width = lines
        .iter()
        .map(|l| measure_text(l, None, HUD_FONT, 1.0).width)
        .fold(0.0, f32::max);
    let height = lines.iter().fold(pad, |h, _| h + line_h);
    draw_rectangle(pad, pad, width + 2.0 * pad, height, PANEL);

    let mut y = pad;
    for l in &lines {
        y += line_h;
        draw_text(l, 2.0 * pad, y, size, TEXT);
    }
}
