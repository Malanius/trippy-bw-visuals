//! Ties the scene, controls, HUD and recording together; one call per frame.

use macroquad::prelude::*;

use crate::aspect::Aspect;
use crate::cli::Args;
use crate::corridor;
use crate::hud;
use crate::projection::Projector;
use crate::record::{Capture, ClipInfo, Recorder, clip_tags, short_num};
use crate::spiral::Spiral;
use crate::tempo::Tempo;
use crate::walls::{Crowding, Pace, Walls};

/// Short side of the internal canvas. Everything renders here first, then gets
/// scaled into the window, so the look (and exports) are resolution-stable.
const CANVAS_SHORT: u16 = 1080;

/// Longest stretch of real time one frame may advance the scene by, in seconds.
const MAX_FRAME_TIME: f32 = 0.1;

/// Simulation ticks per second. The scene always advances in ticks of exactly
/// [`TICK`], however long frames take, so the same seed and flags replay the
/// same show.
const TICK_HZ: f64 = 120.0;
const TICK: f32 = 1.0 / 120.0;
/// Slack when counting due ticks, so that, say, a 1/60 s recording step counts
/// as exactly two ticks despite float rounding.
const TICK_SLACK: f64 = 1e-6;
/// How long the walls are simulated before the first frame (5 s), so they
/// start populated.
const PREWARM_TICKS: u32 = 600;

/// Window-level toggles.
#[derive(Default)]
struct View {
    show_hud: bool,
    paused: bool,
    fullscreen: bool,
}

pub struct App {
    canvas: RenderTarget,
    canvas_cam: Camera2D,
    aspect: Aspect,
    proj: Projector,
    seed: u64,

    tempo: Tempo,
    spiral: Spiral,
    walls: Walls,
    crowding: Crowding,
    base_cap: u16,

    /// Simulation time owed but not yet ticked, in ticks.
    pending_ticks: f64,
    /// Ticks simulated since the first frame.
    ticks: u64,
    /// Settings were changed with keys at some point, so the command line
    /// alone no longer replays the show.
    keys_used: bool,
    /// The command line, for recording metadata.
    command: String,
    /// `--seed` was given; otherwise replaying needs it added.
    seed_given: bool,

    view: View,
    recorder: Recorder,
    /// Quit once a `--record-seconds` clip started by `--record` is saved.
    quit_after_record: bool,
    screenshot: Option<String>,
    /// Process exit code once the loop ends.
    exit_code: i32,
}

/// What `advance` decided for this frame; used after drawing.
pub struct Frame {
    capture: bool,
    pace: Pace,
    density: f32,
    spiral_mult: f32,
}

impl App {
    /// Fails only if `--record` was given and the recording can't start.
    pub fn new(args: Args) -> Result<Self, String> {
        let (cw, ch) = args.aspect.fit(CANVAS_SHORT);
        let canvas = render_target_msaa(u32::from(cw), u32::from(ch));
        canvas.texture.set_filter(FilterMode::Linear);
        let (w, h) = (f32::from(cw), f32::from(ch));
        let mut canvas_cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, w, h));
        canvas_cam.render_target = Some(canvas.clone());

        // Random seeds stay short, so they read well in the HUD and filenames.
        let seed = args
            .seed
            .unwrap_or_else(|| miniquad::date::now().to_bits() % 1_000_000);

        let t = &args.tempo;
        let tempo = Tempo {
            rate: t.rate,
            base_rate: t.rate,
            max_rate: t.max_rate,
            accelerating: t.accel,
            strength: t.accel_strength,
            curve: t.accel_curve,
        };
        let s = &args.spiral;
        let spiral = Spiral::new(s.speed, s.twist, s.follow, !s.unlinked);
        let proj = Projector::new(w, h);
        let wall_cfg = args.walls.config();
        let base_cap = wall_cfg.max_cluster;
        let mut walls = Walls::new(wall_cfg, seed);
        walls.prewarm(PREWARM_TICKS, TICK, Pace::uniform(tempo.rate, base_cap));

        let recorder = Recorder::new(args.record.options(), (cw, ch), args.record.record_seconds);

        let mut app = Self {
            canvas,
            canvas_cam,
            aspect: args.aspect,
            proj,
            seed,
            tempo,
            spiral,
            walls,
            crowding: args.walls.crowding(),
            base_cap,
            pending_ticks: 0.0,
            ticks: 0,
            keys_used: false,
            command: command_line(),
            seed_given: args.seed.is_some(),
            view: View {
                show_hud: !args.no_hud,
                ..View::default()
            },
            recorder,
            quit_after_record: args.record.record,
            screenshot: args.screenshot,
            exit_code: 0,
        };
        if args.record.record {
            let info = app.clip_info();
            app.recorder.start(info)?;
        }
        Ok(app)
    }

    /// Describes the show from this moment, for a clip starting now.
    fn clip_info(&self) -> ClipInfo {
        #[expect(
            clippy::cast_precision_loss,
            reason = "tick counts stay far below 2^52"
        )]
        let start_secs = self.ticks as f64 / TICK_HZ;
        let t = &self.tempo;
        let c = &self.crowding;
        let s = &self.spiral;
        let on_off = |on: bool| if on { "on" } else { "off" };
        let num = |v: f32| short_num(f64::from(v), 5);
        ClipInfo {
            tags: clip_tags(
                self.seed,
                self.aspect,
                t.rate,
                t.accelerating,
                c.enabled,
                start_secs,
            ),
            details: vec![
                ("seed", self.seed.to_string()),
                ("aspect", self.aspect.to_string()),
                ("rate", format!("{} (max {})", num(t.rate), num(t.max_rate))),
                (
                    "acceleration",
                    format!(
                        "{} (strength {}, curve {})",
                        on_off(t.accelerating),
                        num(t.strength),
                        num(t.curve)
                    ),
                ),
                (
                    "crowding",
                    format!(
                        "{} (cap follow {}, density follow {})",
                        on_off(c.enabled),
                        num(c.cap_follow),
                        num(c.density_follow)
                    ),
                ),
                (
                    "spiral",
                    format!(
                        "{} rad/s, twist {}, {}",
                        num(s.speed),
                        num(s.twist),
                        if s.linked {
                            format!("linked to the rate (follow {})", num(s.follow))
                        } else {
                            "unlinked".to_string()
                        }
                    ),
                ),
            ],
            command: self.command.clone(),
            seed_flag: (!self.seed_given).then(|| format!("--seed {}", self.seed)),
            keys_used: self.keys_used,
            start_secs,
        }
    }

    /// Applies key presses. Returns `false` when the user asked to quit.
    pub fn handle_input(&mut self) -> bool {
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Q) {
            return false;
        }
        let tempo = &mut self.tempo;
        if is_key_pressed(KeyCode::A) {
            tempo.accelerating = !tempo.accelerating;
        }
        if is_key_pressed(KeyCode::Up) {
            tempo.scale(1.1);
        }
        if is_key_pressed(KeyCode::Down) {
            tempo.scale(1.0 / 1.1);
        }
        if is_key_pressed(KeyCode::Period) {
            tempo.scale_max(1.1);
        }
        if is_key_pressed(KeyCode::Comma) {
            tempo.scale_max(1.0 / 1.1);
        }
        if is_key_pressed(KeyCode::Key0) {
            tempo.reset();
        }
        if is_key_pressed(KeyCode::RightBracket) {
            self.spiral.speed += 0.025;
        }
        if is_key_pressed(KeyCode::LeftBracket) {
            self.spiral.speed -= 0.025;
        }
        if is_key_pressed(KeyCode::S) {
            self.spiral.linked = !self.spiral.linked;
        }
        if is_key_pressed(KeyCode::C) {
            self.crowding.enabled = !self.crowding.enabled;
        }
        if is_key_pressed(KeyCode::Space) {
            self.view.paused = !self.view.paused;
        }
        if is_key_pressed(KeyCode::H) {
            self.view.show_hud = !self.view.show_hud;
        }
        // Checked before R, so a change in the same frame counts as made
        // before the clip starts.
        if SETTING_KEYS.iter().any(|&k| is_key_pressed(k)) {
            self.keys_used = true;
            self.recorder.note_keys_used();
        }
        if is_key_pressed(KeyCode::R) {
            if self.recorder.current().is_some() {
                self.recorder.stop();
            } else {
                // Already reported; the app keeps running without recording.
                let _ = self.recorder.start(self.clip_info());
            }
        }
        if is_key_pressed(KeyCode::F) {
            self.view.fullscreen = !self.view.fullscreen;
            set_fullscreen(self.view.fullscreen);
        }
        true
    }

    /// Advances the simulation by the ticks this frame owes.
    pub fn advance(&mut self) -> Frame {
        // One cap for everything: after a stall (window drag, suspend, the
        // first frame after startup) the scene advances by a short stretch
        // instead of jumping.
        let frame_time = get_frame_time().min(MAX_FRAME_TIME);
        let (dt, capture) = if self.view.paused {
            (0.0, false)
        } else {
            self.recorder.advance(frame_time)
        };
        self.pending_ticks += f64::from(dt) * TICK_HZ;
        while self.pending_ticks >= 1.0 - TICK_SLACK {
            self.tick();
            self.pending_ticks -= 1.0;
        }
        let (pace, density) = self.crowding.pace(&self.tempo, self.base_cap);
        Frame {
            capture,
            pace,
            density,
            spiral_mult: self.spiral.multiplier(&self.tempo),
        }
    }

    /// One fixed simulation step.
    fn tick(&mut self) {
        self.ticks += 1;
        self.tempo.update(TICK);
        let spiral_mult = self.spiral.multiplier(&self.tempo);
        self.spiral.update(TICK, spiral_mult);
        let (pace, _) = self.crowding.pace(&self.tempo, self.base_cap);
        self.walls.update(TICK, pace);
    }

    /// Renders the canvas, shows it in the window, and handles capture.
    /// Returns `false` when the app should exit.
    pub fn draw(&mut self, frame: &Frame) -> bool {
        set_camera(&self.canvas_cam);
        corridor::draw(self.proj);
        self.spiral.draw(self.proj);
        self.walls.draw(self.proj);

        set_default_camera();
        clear_background(BLACK);
        let dst = letterbox(self.aspect);
        draw_texture_ex(
            &self.canvas.texture,
            dst.x,
            dst.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(dst.size()),
                // Render-target textures are stored bottom-up; flip so the
                // canvas shows upright in the window.
                flip_y: true,
                ..Default::default()
            },
        );

        if self.view.show_hud {
            hud::draw(&hud::HudInfo {
                tempo: &self.tempo,
                spiral_speed: self.spiral.speed,
                spiral_mult: frame.spiral_mult,
                spiral_linked: self.spiral.linked,
                rects: self.walls.count(),
                crowding: self.crowding.enabled,
                cluster_cap: frame.pace.max_cluster,
                density: frame.density,
                paused: self.view.paused,
                seed: self.seed,
            });
        }

        // Read back only after the window draw: macroquad batches draw calls,
        // and the canvas isn't rendered until the camera switches away from it.
        if frame.capture {
            let outcome = self
                .recorder
                .capture(self.canvas.texture.get_texture_data().bytes);
            if outcome == Capture::Failed {
                self.exit_code = 1;
            }
            if outcome != Capture::Continue && self.quit_after_record {
                return false;
            }
        }
        if let Some(rec) = self.recorder.current() {
            hud::draw_recording(rec.seconds(), rec.frames);
        }

        if let Some(path) = &self.screenshot {
            self.canvas.texture.get_texture_data().export_png(path);
            get_screen_data().export_png(&format!("{path}.window.png"));
            return false;
        }
        true
    }

    /// Waits for any recording to finish writing. Returns the exit code.
    pub fn shutdown(self) -> i32 {
        self.recorder.finish_all();
        self.exit_code
    }
}

/// Keys that change the show; using one means the command line alone no
/// longer replays it.
const SETTING_KEYS: [KeyCode; 10] = [
    KeyCode::A,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Period,
    KeyCode::Comma,
    KeyCode::Key0,
    KeyCode::RightBracket,
    KeyCode::LeftBracket,
    KeyCode::S,
    KeyCode::C,
];

/// The command line as typed, shell-quoted where needed, with the program
/// shown by its file name.
fn command_line() -> String {
    std::env::args()
        .enumerate()
        .map(|(i, arg)| {
            if i == 0 {
                return std::path::Path::new(&arg)
                    .file_name()
                    .map_or(arg.clone(), |n| n.to_string_lossy().into_owned());
            }
            let plain = !arg.is_empty()
                && arg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./:=+,".contains(c));
            if plain {
                arg
            } else {
                format!("'{}'", arg.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Largest centred rectangle of the canvas's aspect that fits the window.
fn letterbox(aspect: Aspect) -> Rect {
    let ratio = f32::from(aspect.w) / f32::from(aspect.h);
    let (sw, sh) = (screen_width(), screen_height());
    let (w, h) = if sw / sh > ratio {
        (sh * ratio, sh)
    } else {
        (sw, sw / ratio)
    };
    Rect::new((sw - w) * 0.5, (sh - h) * 0.5, w, h)
}
