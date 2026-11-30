mod cli;
mod corridor;
mod hud;
mod projection;
mod spiral;
mod tempo;
mod walls;

use macroquad::prelude::*;

use clap::Parser;

use projection::Projector;
use spiral::Spiral;
use tempo::Tempo;
use walls::Walls;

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
    let mut spiral = Spiral::new(args.spiral_speed, args.spiral_twist);
    let mut walls = Walls::new(args.wall_config());
    walls.prewarm(5.0, tempo.rate);

    let mut show_hud = !args.no_hud;
    let mut paused = false;
    let mut spiral_linked = !args.spiral_unlinked;
    let mut fullscreen = false;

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
        if is_key_pressed(KeyCode::Space) {
            paused = !paused;
        }
        if is_key_pressed(KeyCode::H) {
            show_hud = !show_hud;
        }
        if is_key_pressed(KeyCode::F) {
            fullscreen = !fullscreen;
            set_fullscreen(fullscreen);
        }

        let dt = if paused { 0.0 } else { get_frame_time() };
        tempo.update(dt);
        let spiral_mult = if spiral_linked {
            tempo.multiplier(args.spiral_follow)
        } else {
            1.0
        };
        spiral.update(dt, spiral_mult);
        walls.update(dt, tempo.rate);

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
                rects: walls.count(),
                paused,
                seed,
            });
        }

        if let Some(path) = &args.screenshot {
            canvas.texture.get_texture_data().export_png(path);
            get_screen_data().export_png(&format!("{path}.window.png"));
            break;
        }

        next_frame().await;
    }
}
