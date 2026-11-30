mod cli;
mod corridor;
mod hud;
mod projection;
mod record;
mod spiral;
mod tempo;
mod walls;

use macroquad::prelude::*;

use clap::Parser;

use projection::Projector;
use record::Recording;
use spiral::{Flow, Spiral};
use tempo::Tempo;
use walls::{Pace, Walls};

/// Internal square canvas resolution. Everything renders here first, then gets
/// scaled into the window, so the look (and later, exports) is resolution-stable.
const CANVAS_SIZE: u32 = 1080;

fn window_conf() -> Conf {
    Conf {
        window_title: "trippy-bw-visuals".to_owned(),
        window_width: 900,
        window_height: 900,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

/// Largest centred square that fits the window.
fn letterbox() -> Rect {
    let side = screen_width().min(screen_height());
    Rect::new(
        (screen_width() - side) * 0.5,
        (screen_height() - side) * 0.5,
        side,
        side,
    )
}

#[macroquad::main(window_conf)]
async fn main() {
    let args = cli::Args::parse();

    let canvas = render_target_msaa(CANVAS_SIZE, CANVAS_SIZE);
    canvas.texture.set_filter(FilterMode::Linear);

    let size = CANVAS_SIZE as f32;
    let mut canvas_cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, size, size));
    canvas_cam.render_target = Some(canvas.clone());
    let proj = Projector::new(size);

    let seed = args.seed.unwrap_or_else(|| miniquad::date::now().to_bits());
    macroquad::rand::srand(seed);

    let mut tempo = Tempo {
        rate: args.rate,
        base_rate: args.rate,
        max_rate: args.max_rate,
        accelerating: args.accel,
        strength: args.accel_strength,
        curve: args.accel_curve,
    };
    let mut spiral = Spiral::new(
        args.spiral_speed,
        args.spiral_twist,
        Flow::new(
            args.flow,
            args.flow_amount.clamp(0.0, 0.5),
            args.flow_speed,
            args.flow_wavelength.max(0.01),
        ),
    );
    let wall_cfg = args.wall_config();
    let base_cap = wall_cfg.max_cluster;
    let mut walls = Walls::new(wall_cfg);
    walls.prewarm(5.0, Pace::uniform(tempo.rate, base_cap));

    let mut show_hud = !args.no_hud;
    let mut paused = false;
    let mut spiral_linked = !args.spiral_unlinked;
    let mut crowding = args.crowd;
    let mut fullscreen = false;

    let record_opts = args.record_options();
    let mut recording: Option<Recording> = None;
    // Encoders still finishing in the background; joined before exit.
    let mut finishing = Vec::new();
    // Real time accumulated toward the next fixed recording step.
    let mut record_acc = 0.0f32;
    let start_recording =
        |recording: &mut Option<Recording>| match Recording::start(&record_opts, CANVAS_SIZE) {
            Ok(r) => {
                println!("recording to {}", r.path.display());
                *recording = Some(r);
            }
            Err(e) => eprintln!("can't start recording: {e}"),
        };
    if args.record {
        start_recording(&mut recording);
    }

    loop {
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Q) {
            break;
        }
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
            spiral.speed += 0.025;
        }
        if is_key_pressed(KeyCode::LeftBracket) {
            spiral.speed -= 0.025;
        }
        if is_key_pressed(KeyCode::S) {
            spiral_linked = !spiral_linked;
        }
        if is_key_pressed(KeyCode::W) {
            spiral.flow.enabled = !spiral.flow.enabled;
        }
        if is_key_pressed(KeyCode::C) {
            crowding = !crowding;
        }
        if is_key_pressed(KeyCode::Space) {
            paused = !paused;
        }
        if is_key_pressed(KeyCode::H) {
            show_hud = !show_hud;
        }
        if is_key_pressed(KeyCode::R) {
            match recording.take() {
                Some(r) => finishing.push(r.finish()),
                None => {
                    record_acc = 0.0;
                    start_recording(&mut recording);
                }
            }
        }
        if is_key_pressed(KeyCode::F) {
            fullscreen = !fullscreen;
            set_fullscreen(fullscreen);
        }

        // While recording, time advances in fixed steps of 1/fps and every step
        // is captured. Steps are paced to real time when rendering keeps up; if
        // it can't, the window slows down instead of the video skipping.
        let (dt, capture) = match &recording {
            _ if paused => (0.0, false),
            Some(rec) => {
                record_acc += get_frame_time();
                if record_acc >= rec.step() {
                    record_acc = (record_acc - rec.step()).min(rec.step());
                    (rec.step(), true)
                } else {
                    (0.0, false)
                }
            }
            None => (get_frame_time(), false),
        };
        tempo.update(dt);
        let spiral_mult = if spiral_linked {
            tempo.multiplier(args.spiral_follow)
        } else {
            1.0
        };
        spiral.update(dt, spiral_mult);
        // Crowding experiment: lifetimes shrink less than spawn intervals, so
        // the rect count grows by `density`, and bigger merged shapes are allowed.
        let (pace, density) = if crowding {
            let density = tempo.multiplier(args.crowd_density_follow);
            let cap = (base_cap as f32 * tempo.multiplier(args.crowd_cap_follow)).round();
            let pace = Pace {
                spawn_rate: tempo.rate,
                life_rate: tempo.rate / density,
                max_cluster: (cap as usize).max(1),
            };
            (pace, density)
        } else {
            (Pace::uniform(tempo.rate, base_cap), 1.0)
        };
        walls.update(dt, pace);

        set_camera(&canvas_cam);
        corridor::draw(&proj);
        spiral.draw(&proj);
        walls.draw(&proj);

        set_default_camera();
        clear_background(BLACK);
        let dst = letterbox();
        draw_texture_ex(
            &canvas.texture,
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

        if show_hud {
            hud::draw(&hud::HudInfo {
                tempo: &tempo,
                spiral_speed: spiral.speed,
                spiral_mult,
                spiral_linked,
                flow: &spiral.flow,
                rects: walls.count(),
                crowding,
                cluster_cap: pace.max_cluster,
                density,
                paused,
                seed,
            });
        }

        // Read back only after the window draw: macroquad batches draw calls,
        // and the canvas isn't rendered until the camera switches away from it.
        if capture && let Some(rec) = recording.as_mut() {
            rec.push(canvas.texture.get_texture_data().bytes);
            if args.record_seconds.is_some_and(|s| rec.seconds() >= s) {
                finishing.push(recording.take().unwrap().finish());
                if args.record {
                    break;
                }
            }
        }

        if let Some(rec) = &recording {
            hud::draw_recording(rec.seconds(), rec.frames);
        }

        if let Some(path) = &args.screenshot {
            canvas.texture.get_texture_data().export_png(path);
            get_screen_data().export_png(&format!("{path}.window.png"));
            break;
        }

        next_frame().await;
    }

    if let Some(r) = recording.take() {
        finishing.push(r.finish());
    }
    if !finishing.is_empty() {
        println!("finishing recording…");
    }
    for h in finishing {
        let _ = h.join();
    }
}
