mod app;
mod aspect;
mod cli;
mod corridor;
mod hud;
mod projection;
mod record;
mod rng;
mod spiral;
mod tempo;
mod walls;

use macroquad::prelude::*;

use app::App;
use aspect::Aspect;

/// Window in the frame's aspect: 900 px tall, or 1280 px wide for landscape.
fn window_conf(aspect: Aspect) -> Conf {
    let ratio = f32::from(aspect.w) / f32::from(aspect.h);
    let (w, h) = if ratio > 1.0 {
        (1280.0, 1280.0 / ratio)
    } else {
        (900.0 * ratio, 900.0)
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "window sizes of at most a few thousand pixels"
    )]
    let (w, h) = (w.round() as i32, h.round() as i32);
    Conf {
        window_title: "trippy-bw-visuals".to_owned(),
        window_width: w,
        window_height: h,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

fn main() {
    // Parse before opening the window, so bad arguments fail without one.
    let args = cli::Args::parse_checked();
    macroquad::Window::from_config(window_conf(args.aspect), run(args));
}

async fn run(args: cli::Args) {
    // A failure here is already reported.
    let Ok(mut app) = App::new(args) else {
        std::process::exit(1)
    };
    while app.handle_input() {
        let frame = app.advance();
        if !app.draw(&frame) {
            break;
        }
        next_frame().await;
    }
    let code = app.shutdown();
    if code != 0 {
        std::process::exit(code);
    }
}
