//! Command-line options: starting values for everything tweakable at runtime.

use std::path::PathBuf;

use clap::error::ErrorKind;
use clap::{Args as ClapArgs, CommandFactory, Parser};

use crate::aspect::Aspect;
use crate::record::{Format, RecordOptions};
use crate::tempo::MIN_RATE;
use crate::walls::{Crowding, WallConfig};

#[derive(Parser, Debug)]
#[command(
    version,
    about = "Black & white corridor with a spinning floor and flickering walls"
)]
pub struct Args {
    #[command(flatten)]
    pub tempo: TempoArgs,

    #[command(flatten)]
    pub spiral: SpiralArgs,

    #[command(flatten)]
    pub walls: WallArgs,

    #[command(flatten)]
    pub record: RecordArgs,

    /// Frame aspect ratio, W:H (e.g. 1:1, 16:9, 9:16, 4:5). Wider or taller
    /// frames show more of the same corridor around the square view.
    #[arg(long, default_value_t = Aspect::SQUARE)]
    pub aspect: Aspect,

    /// Random seed. The same seed and flags replay the same show (shown in the
    /// HUD; random if omitted).
    #[arg(long)]
    pub seed: Option<u64>,

    /// Start with the HUD hidden.
    #[arg(long)]
    pub no_hud: bool,

    /// Render one frame, save the canvas to `PATH` and the window to
    /// `PATH.window.png`, then exit.
    #[arg(long, value_name = "PATH")]
    pub screenshot: Option<String>,
}

#[derive(ClapArgs, Debug)]
#[command(next_help_heading = "Tempo")]
pub struct TempoArgs {
    /// Starting wall rate (1.0 = baseline).
    #[arg(long, default_value_t = 1.0, value_parser = rate_value)]
    pub rate: f32,

    /// Upper bound for the rate, manual or accelerated.
    #[arg(long, default_value_t = 6.0, value_parser = rate_value)]
    pub max_rate: f32,

    /// Start with acceleration already on (toggle with A).
    #[arg(long)]
    pub accel: bool,

    /// Acceleration strength (higher = reaches max sooner).
    #[arg(long, default_value_t = 0.02, value_parser = non_negative)]
    pub accel_strength: f32,

    /// Acceleration shape: 0 = linear, 1 = exponential, between = slow then faster.
    #[arg(long, default_value_t = 0.5, value_parser = non_negative)]
    pub accel_curve: f32,
}

#[derive(ClapArgs, Debug)]
#[command(next_help_heading = "Floor spiral")]
pub struct SpiralArgs {
    /// Rotation, radians per second (negative = clockwise).
    #[arg(
        long = "spiral-speed",
        value_parser = finite,
        default_value_t = 0.15,
        allow_negative_numbers = true
    )]
    pub speed: f32,

    /// Curl, radians per world unit of radius.
    #[arg(
        long = "spiral-twist",
        value_parser = finite,
        default_value_t = 1.5,
        allow_negative_numbers = true
    )]
    pub twist: f32,

    /// How strongly rotation follows the wall rate (0 = independent,
    /// 1 = proportional).
    #[arg(long = "spiral-follow", default_value_t = 1.0, value_parser = non_negative)]
    pub follow: f32,

    /// Start with the spiral unlinked from the wall rate (toggle with S).
    #[arg(long = "spiral-unlinked")]
    pub unlinked: bool,
}

#[derive(ClapArgs, Debug)]
#[command(next_help_heading = "Wall rectangles")]
pub struct WallArgs {
    /// Average spawns per second per wall, at rate 1.0.
    #[arg(long, value_parser = positive)]
    pub spawns: Option<f32>,

    /// Shortest lifetime in seconds, at rate 1.0.
    #[arg(long, value_parser = positive)]
    pub life_min: Option<f32>,

    /// Longest lifetime in seconds, at rate 1.0.
    #[arg(long, value_parser = positive)]
    pub life_max: Option<f32>,

    /// Fade in/out duration in seconds.
    #[arg(long, value_parser = non_negative)]
    pub fade: Option<f32>,

    /// Most rectangles allowed in one merged shape.
    #[arg(long, value_parser = clap::value_parser!(u16).range(1..))]
    pub max_cluster: Option<u16>,

    /// Start with crowding on (toggle with C): as the rate rises, merged shapes
    /// may grow and the walls fill up.
    #[arg(long)]
    pub crowd: bool,

    /// Crowding: how strongly the cluster cap follows the rate
    /// (cap = `max_cluster` * (rate/start)^this).
    #[arg(long, default_value_t = 1.0, value_parser = non_negative)]
    pub crowd_cap_follow: f32,

    /// Crowding: how strongly the number of rectangles follows the rate
    /// (count ~ (rate/start)^this; 0 = constant).
    #[arg(long, default_value_t = 0.5, value_parser = non_negative)]
    pub crowd_density_follow: f32,
}

#[derive(ClapArgs, Debug)]
#[command(next_help_heading = "Recording")]
pub struct RecordArgs {
    /// Recording format (toggle recording with R).
    #[arg(long, value_enum, default_value_t = Format::Mp4)]
    pub record_format: Format,

    /// Frame rate [default: 60 for mp4/png, 25 for gif].
    #[arg(long, value_parser = clap::value_parser!(u16).range(1..))]
    pub record_fps: Option<u16>,

    /// Output short side in pixels (even); the long side follows --aspect
    /// [default: 1080, 540 for gif].
    #[arg(long, value_parser = even_size)]
    pub record_size: Option<u16>,

    /// Directory for recordings.
    #[arg(long, default_value = "recordings")]
    pub record_dir: PathBuf,

    /// Start recording immediately.
    #[arg(long)]
    pub record: bool,

    /// Stop recording after this many seconds of footage. Combined with
    /// --record, the app quits once the clip is saved.
    #[arg(long, value_parser = positive_seconds)]
    pub record_seconds: Option<f64>,
}

impl Args {
    /// Parses the command line and checks constraints that span several
    /// options, exiting with a usage error like clap does for single values.
    pub fn parse_checked() -> Self {
        let args = Self::parse();
        if let Err(msg) = args.check() {
            Self::command()
                .error(ErrorKind::ArgumentConflict, msg)
                .exit();
        }
        args
    }

    fn check(&self) -> Result<(), String> {
        let t = &self.tempo;
        if t.rate > t.max_rate {
            return Err(format!(
                "--rate ({}) must not exceed --max-rate ({})",
                t.rate, t.max_rate
            ));
        }
        let walls = self.walls.config();
        if walls.life_min > walls.life_max {
            return Err(format!(
                "--life-min ({}) must not exceed --life-max ({})",
                walls.life_min, walls.life_max
            ));
        }
        Ok(())
    }
}

fn finite(s: &str) -> Result<f32, String> {
    let v: f32 = s.parse().map_err(|e| format!("{e}"))?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err("must be a finite number".into())
    }
}

fn non_negative(s: &str) -> Result<f32, String> {
    let v = finite(s)?;
    if v >= 0.0 {
        Ok(v)
    } else {
        Err("must be zero or more".into())
    }
}

fn positive(s: &str) -> Result<f32, String> {
    let v = finite(s)?;
    if v > 0.0 {
        Ok(v)
    } else {
        Err("must be greater than zero".into())
    }
}

fn rate_value(s: &str) -> Result<f32, String> {
    let v = finite(s)?;
    if v >= MIN_RATE {
        Ok(v)
    } else {
        Err(format!("must be at least {MIN_RATE}"))
    }
}

fn positive_seconds(s: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|e| format!("{e}"))?;
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err("must be a number of seconds greater than zero".into())
    }
}

/// H.264 with yuv420p needs even dimensions.
fn even_size(s: &str) -> Result<u16, String> {
    let v: u16 = s.parse().map_err(|e| format!("{e}"))?;
    if (2..=4096).contains(&v) && v.is_multiple_of(2) {
        Ok(v)
    } else {
        Err("must be an even number of pixels, from 2 to 4096".into())
    }
}

impl WallArgs {
    pub fn config(&self) -> WallConfig {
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

    pub fn crowding(&self) -> Crowding {
        Crowding {
            enabled: self.crowd,
            cap_follow: self.crowd_cap_follow,
            density_follow: self.crowd_density_follow,
        }
    }
}

impl RecordArgs {
    pub fn options(&self) -> RecordOptions {
        RecordOptions {
            format: self.record_format,
            fps: self.record_fps,
            size: self.record_size,
            dir: self.record_dir.clone(),
        }
    }
}
