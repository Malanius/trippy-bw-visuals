//! Recording the canvas to video (ffmpeg) or a PNG sequence.
//!
//! Frames are read back from the canvas on the main thread and handed over a
//! small bounded channel to a writer thread, which feeds them to ffmpeg's stdin
//! as raw RGBA (or writes PNGs). The bounded channel applies back-pressure: if
//! encoding falls behind, the render loop waits instead of piling up memory.
//! The main loop runs a fixed timestep while recording, so a slow frame never
//! drops or stretches time in the output.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::ValueEnum;
use macroquad::texture::Image;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Mp4,
    Gif,
    /// Numbered PNG frames in a directory (no ffmpeg needed).
    Png,
}

impl Format {
    pub fn default_fps(self) -> u16 {
        match self {
            Format::Mp4 | Format::Png => 60,
            // GIF frame delays are whole centiseconds; 25 fps = exactly 4 cs.
            Format::Gif => 25,
        }
    }

    pub fn default_size(self, native: u16) -> u16 {
        match self {
            // Keeps GIFs a sensible file size.
            Format::Gif => native / 2,
            _ => native,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RecordOptions {
    pub format: Format,
    pub fps: Option<u16>,
    pub size: Option<u16>,
    pub dir: PathBuf,
}

/// One clip being written.
pub struct Recording {
    tx: SyncSender<Vec<u8>>,
    handle: JoinHandle<()>,
    pub path: PathBuf,
    pub fps: u16,
    pub frames: u32,
}

enum Sink {
    Ffmpeg(Child, ChildStdin),
    Png(PathBuf),
}

impl Recording {
    /// Starts a recording of `native`×`native` RGBA frames.
    pub fn start(opts: &RecordOptions, native: u16) -> Result<Self, String> {
        std::fs::create_dir_all(&opts.dir)
            .map_err(|e| format!("can't create {}: {e}", opts.dir.display()))?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let fps = opts.fps.unwrap_or(opts.format.default_fps());
        let size = opts.size.unwrap_or(opts.format.default_size(native));

        let (sink, path) = if let Ok(Some((child, stdin, path))) =
            spawn_ffmpeg(opts.format, fps, native, size, &opts.dir, stamp)
        {
            (Sink::Ffmpeg(child, stdin), path)
        } else {
            if opts.format != Format::Png {
                eprintln!("ffmpeg not available, recording PNG frames instead");
            }
            let dir = opts.dir.join(format!("trippy-{stamp}"));
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("can't create {}: {e}", dir.display()))?;
            (Sink::Png(dir.clone()), dir)
        };

        let (tx, rx) = sync_channel::<Vec<u8>>(4);
        let out = path.clone();
        let handle = thread::spawn(move || match sink {
            Sink::Ffmpeg(mut child, mut stdin) => {
                for frame in rx {
                    if let Err(e) = stdin.write_all(&frame) {
                        eprintln!("recording: ffmpeg stopped accepting frames: {e}");
                        break;
                    }
                }
                drop(stdin);
                match child.wait() {
                    Ok(s) if s.success() => println!("recording saved: {}", out.display()),
                    Ok(s) => eprintln!("recording: ffmpeg exited with {s}"),
                    Err(e) => eprintln!("recording: waiting for ffmpeg failed: {e}"),
                }
            }
            Sink::Png(dir) => {
                for (i, bytes) in rx.into_iter().enumerate() {
                    let img = Image {
                        bytes,
                        width: native,
                        height: native,
                    };
                    img.export_png(&dir.join(format!("frame_{i:05}.png")).to_string_lossy());
                }
                println!("recording saved: {}", out.display());
            }
        });

        Ok(Self {
            tx,
            handle,
            path,
            fps,
            frames: 0,
        })
    }

    /// Queues one RGBA frame. Blocks briefly if the encoder is behind.
    pub fn push(&mut self, rgba: Vec<u8>) {
        if self.tx.send(rgba).is_ok() {
            self.frames += 1;
        }
    }

    pub fn seconds(&self) -> f64 {
        f64::from(self.frames) / f64::from(self.fps)
    }

    pub fn step(&self) -> f32 {
        1.0 / f32::from(self.fps)
    }

    /// Closes the stream. Encoding finishes in the background; join the
    /// returned handle before exiting so the file is complete.
    pub fn finish(self) -> JoinHandle<()> {
        drop(self.tx);
        self.handle
    }
}

/// Owns the recording lifecycle for the app: starting/stopping, fixed-step
/// pacing, the optional length limit, and encoders still finishing.
pub struct Recorder {
    opts: RecordOptions,
    native: u16,
    /// Stop automatically after this many seconds of footage.
    limit: Option<f64>,
    current: Option<Recording>,
    finishing: Vec<JoinHandle<()>>,
    /// Real time accumulated toward the next fixed step.
    acc: f32,
}

impl Recorder {
    pub fn new(opts: RecordOptions, native: u16, limit: Option<f64>) -> Self {
        Self {
            opts,
            native,
            limit,
            current: None,
            finishing: Vec::new(),
            acc: 0.0,
        }
    }

    pub fn current(&self) -> Option<&Recording> {
        self.current.as_ref()
    }

    pub fn start(&mut self) {
        self.acc = 0.0;
        match Recording::start(&self.opts, self.native) {
            Ok(r) => {
                println!("recording to {}", r.path.display());
                self.current = Some(r);
            }
            Err(e) => eprintln!("can't start recording: {e}"),
        }
    }

    pub fn stop(&mut self) {
        if let Some(r) = self.current.take() {
            self.finishing.push(r.finish());
        }
    }

    pub fn toggle(&mut self) {
        if self.current.is_some() {
            self.stop();
        } else {
            self.start();
        }
    }

    /// Simulation step for this frame and whether to capture it.
    ///
    /// While recording, time advances in fixed steps of 1/fps and every step is
    /// captured. Steps are paced to real time when rendering keeps up; if it
    /// can't, the window slows down instead of the video skipping.
    pub fn advance(&mut self, frame_time: f32) -> (f32, bool) {
        let Some(rec) = &self.current else {
            return (frame_time, false);
        };
        let step = rec.step();
        self.acc += frame_time;
        if self.acc >= step {
            self.acc = (self.acc - step).min(step);
            (step, true)
        } else {
            (0.0, false)
        }
    }

    /// Adds a frame. Returns `true` if this frame reached the length limit and
    /// the recording was stopped.
    pub fn capture(&mut self, rgba: Vec<u8>) -> bool {
        let Some(rec) = self.current.as_mut() else {
            return false;
        };
        rec.push(rgba);
        if self.limit.is_some_and(|s| rec.seconds() >= s) {
            self.stop();
            return true;
        }
        false
    }

    /// Stops any recording and waits for all encoders to finish writing.
    pub fn finish_all(mut self) {
        self.stop();
        if !self.finishing.is_empty() {
            println!("finishing recording…");
        }
        for h in self.finishing {
            let _ = h.join();
        }
    }
}

/// Returns `Ok(None)` for PNG output, or the running ffmpeg process.
fn spawn_ffmpeg(
    format: Format,
    fps: u16,
    native: u16,
    size: u16,
    dir: &Path,
    stamp: u64,
) -> Result<Option<(Child, ChildStdin, PathBuf)>, std::io::Error> {
    let ext = match format {
        Format::Mp4 => "mp4",
        Format::Gif => "gif",
        Format::Png => return Ok(None),
    };
    let path = dir.join(format!("trippy-{stamp}.{ext}"));
    // GL readback rows are bottom-up (macroquad's export_png flips them for
    // PNGs), so flip here too.
    let mut filters = String::from("vflip");
    if size != native {
        let _ = write!(filters, ",scale={size}:{size}:flags=lanczos");
    }

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{native}x{native}")])
        .args(["-r", &fps.to_string()])
        .args(["-i", "-"]);
    match format {
        Format::Mp4 => {
            cmd.args(["-vf", &filters])
                .args(["-c:v", "libx264", "-preset", "slow", "-crf", "16"])
                .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"]);
        }
        Format::Gif => {
            // Palette from the whole clip; no dithering keeps flat black/white
            // areas clean while still allowing greys for fades and edges.
            let palette = "split[a][b];[a]palettegen=max_colors=32:stats_mode=full[p];[b][p]paletteuse=dither=none";
            let vf = format!("{filters},{palette}");
            cmd.args(["-vf", &vf]).args(["-loop", "0"]);
        }
        Format::Png => unreachable!(),
    }
    cmd.arg(&path).stdin(Stdio::piped()).stdout(Stdio::null());

    let mut child = cmd.spawn()?;
    let stdin = child.stdin.take().expect("stdin was piped");
    Ok(Some((child, stdin, path)))
}
