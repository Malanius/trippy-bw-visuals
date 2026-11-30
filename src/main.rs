mod app;
mod cli;
mod corridor;
mod hud;
mod projection;
mod record;
mod spiral;
mod tempo;
mod walls;

use clap::Parser;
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

#[macroquad::main(window_conf)]
async fn main() {
    let mut app = App::new(cli::Args::parse());
    while app.handle_input() {
        let frame = app.advance();
        if !app.draw(&frame) {
            break;
        }
        next_frame().await;
    }
    app.shutdown();
}
