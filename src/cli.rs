//! Command-line options: starting values for everything tweakable at runtime.

use clap::Parser;

use crate::walls::WallConfig;

#[derive(Parser, Debug)]
#[command(
    version,
    about = "Black & white corridor with a spinning floor and flickering walls"
)]
pub struct Args {
    /// Starting wall rate (1.0 = baseline).
    #[arg(long, default_value_t = 1.0)]
    pub rate: f32,

    /// Upper bound for the rate, manual or accelerated.
    #[arg(long, default_value_t = 6.0)]
    pub max_rate: f32,

    /// Start with acceleration already on.
    #[arg(long)]
    pub accel: bool,

    /// Acceleration strength (higher = reaches max sooner).
    #[arg(long, default_value_t = 0.02)]
    pub accel_strength: f32,

    /// Acceleration shape: 0 = linear, 1 = exponential, between = slow then faster.
    #[arg(long, default_value_t = 0.5)]
    pub accel_curve: f32,

    /// Floor spiral rotation, radians per second (negative = clockwise).
    #[arg(long, default_value_t = 0.15, allow_negative_numbers = true)]
    pub spiral_speed: f32,

    /// Spiral curl, radians per world unit of radius.
    #[arg(long, default_value_t = 1.5, allow_negative_numbers = true)]
    pub spiral_twist: f32,

    /// How strongly spiral rotation follows the wall rate (0 = independent,
    /// 1 = proportional). Toggle the link at runtime with S.
    #[arg(long, default_value_t = 1.0)]
    pub spiral_follow: f32,

    /// Start with the spiral unlinked from the wall rate.
    #[arg(long)]
    pub spiral_unlinked: bool,

    /// Average rectangle spawns per second per wall, at rate 1.0.
    #[arg(long)]
    pub spawns: Option<f32>,

    /// Shortest rectangle lifetime in seconds, at rate 1.0.
    #[arg(long)]
    pub life_min: Option<f32>,

    /// Longest rectangle lifetime in seconds, at rate 1.0.
    #[arg(long)]
    pub life_max: Option<f32>,

    /// Rectangle fade in/out duration in seconds.
    #[arg(long)]
    pub fade: Option<f32>,

    /// Most rectangles allowed in one merged shape.
    #[arg(long)]
    pub max_cluster: Option<usize>,

    /// Random seed (printed in the HUD; random if omitted).
    #[arg(long)]
    pub seed: Option<u64>,

    /// Start with the HUD hidden.
    #[arg(long)]
    pub no_hud: bool,

    /// Render one frame, save the canvas to PATH and the window to
    /// PATH.window.png, then exit.
    #[arg(long, value_name = "PATH")]
    pub screenshot: Option<String>,
}

impl Args {
    pub fn wall_config(&self) -> WallConfig {
        let mut c = WallConfig::default();
        if let Some(v) = self.spawns {
            c.spawns_per_sec = v;
        }
        if let Some(v) = self.life_min {
            c.life_min = v;
        }
        if let Some(v) = self.life_max {
            c.life_max = v;
        }
        if let Some(v) = self.fade {
            c.fade = v;
        }
        if let Some(v) = self.max_cluster {
            c.max_cluster = v;
        }
        c
    }
}
