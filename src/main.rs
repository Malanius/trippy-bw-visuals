mod app;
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

fn main() {
    // Parse before opening the window, so bad arguments fail without one.
    let args = cli::Args::parse_checked();
    macroquad::Window::from_config(window_conf(), run(args));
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
