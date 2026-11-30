mod corridor;
mod projection;
mod spiral;
mod walls;

use macroquad::prelude::*;

use projection::Projector;
use spiral::Spiral;
use walls::{WallConfig, Walls};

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

/// Debug helper: `--screenshot <path>` renders one frame and exits, saving the
/// canvas to `<path>` and what the window shows to `<path>.window.png`.
fn screenshot_arg() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--screenshot" {
            return args.next();
        }
    }
    None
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
    let canvas = render_target_msaa(CANVAS_SIZE, CANVAS_SIZE);
    canvas.texture.set_filter(FilterMode::Linear);

    let size = CANVAS_SIZE as f32;
    let mut canvas_cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, size, size));
    canvas_cam.render_target = Some(canvas.clone());
    let proj = Projector::new(size);

    macroquad::rand::srand(miniquad::date::now().to_bits());
    let mut spiral = Spiral::new();
    let mut walls = Walls::new(WallConfig::default());
    walls.prewarm(5.0);
    let screenshot = screenshot_arg();

    loop {
        let dt = get_frame_time();
        spiral.update(dt);
        walls.update(dt, 1.0);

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

        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Q) {
            break;
        }

        if let Some(path) = &screenshot {
            canvas.texture.get_texture_data().export_png(path);
            get_screen_data().export_png(&format!("{path}.window.png"));
            break;
        }

        next_frame().await;
    }
}
