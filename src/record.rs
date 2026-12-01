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

use crate::aspect::Aspect;
use macroquad::texture::Image;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Mp4,
    Gif,
    /// Numbered PNG frames in a directory (no ffmpeg needed).
    Png,
}

impl Format {
    /// File extension, or `None` for a directory of frames.
    pub fn extension(self) -> Option<&'static str> {
        match self {
            Format::Mp4 => Some("mp4"),
            Format::Gif => Some("gif"),
            Format::Png => None,
        }
    }

    pub fn default_fps(self) -> u16 {
        match self {
            Format::Mp4 | Format::Png => 60,
            // GIF frame delays are whole centiseconds; 25 fps = exactly 4 cs.
            Format::Gif => 25,
        }
    }

    /// Default short side of the output, given the canvas's short side.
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
    /// Short side of the output; the long side follows the canvas aspect.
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
    /// Starts a recording of RGBA frames of the canvas size `native` (w, h).
    pub fn start(opts: &RecordOptions, native: (u16, u16)) -> Result<Self, String> {
        std::fs::create_dir_all(&opts.dir)
            .map_err(|e| format!("can't create {}: {e}", opts.dir.display()))?;
        let stem = unique_stem(&opts.dir, opts.format);
        let fps = opts.fps.unwrap_or(opts.format.default_fps());
        let short = opts
            .size
            .unwrap_or(opts.format.default_size(native.0.min(native.1)));
        let size = Aspect {
            w: native.0,
            h: native.1,
        }
        .fit(short);

        let (sink, path) = if let Ok(Some((child, stdin, path))) =
            spawn_ffmpeg(opts.format, fps, native, size, &opts.dir.join(&stem))
        {
            (Sink::Ffmpeg(child, stdin), path)
        } else {
            if opts.format != Format::Png {
                eprintln!("ffmpeg not available, recording PNG frames instead");
            }
            let dir = opts.dir.join(&stem);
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
                        width: native.0,
                        height: native.1,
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
    /// Returns `false` if the writer has stopped (e.g. ffmpeg exited).
    pub fn push(&mut self, rgba: Vec<u8>) -> bool {
        if self.tx.send(rgba).is_ok() {
            self.frames += 1;
            true
        } else {
            false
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

/// Outcome of [`Recorder::capture`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    /// Frame stored; keep going.
    Continue,
    /// Frame stored and the length limit was reached; recording stopped.
    Done,
    /// The writer stopped accepting frames; recording stopped.
    Failed,
}

/// Owns the recording lifecycle for the app: starting/stopping, fixed-step
/// pacing, the optional length limit, and encoders still finishing.
pub struct Recorder {
    opts: RecordOptions,
    native: (u16, u16),
    /// Stop automatically after this many seconds of footage.
    limit: Option<f64>,
    current: Option<Recording>,
    finishing: Vec<JoinHandle<()>>,
    /// Real time accumulated toward the next fixed step.
    acc: f32,
}

impl Recorder {
    pub fn new(opts: RecordOptions, native: (u16, u16), limit: Option<f64>) -> Self {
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

    /// Starts a new clip. Errors are also printed, so callers that can carry
    /// on (the R key) may ignore them.
    pub fn start(&mut self) -> Result<(), String> {
        self.acc = 0.0;
        match Recording::start(&self.opts, self.native) {
            Ok(r) => {
                println!("recording to {}", r.path.display());
                self.current = Some(r);
                Ok(())
            }
            Err(e) => {
                eprintln!("can't start recording: {e}");
                Err(e)
            }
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
            // Already reported; the app keeps running without recording.
            let _ = self.start();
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

    /// Adds a frame to the current clip, stopping it when the length limit is
    /// reached or the writer has died.
    pub fn capture(&mut self, rgba: Vec<u8>) -> Capture {
        let Some(rec) = self.current.as_mut() else {
            return Capture::Continue;
        };
        if !rec.push(rgba) {
            eprintln!(
                "recording stopped: the encoder quit after {} frames ({})",
                rec.frames,
                rec.path.display()
            );
            self.stop();
            return Capture::Failed;
        }
        if self.limit.is_some_and(|s| rec.seconds() >= s) {
            self.stop();
            return Capture::Done;
        }
        Capture::Continue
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

/// A file/directory name in `dir` that no earlier clip uses: a millisecond
/// timestamp, plus a counter on the rare clash, so restarting a recording
/// quickly never overwrites the previous clip.
fn unique_stem(dir: &Path, format: Format) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    free_stem(dir, format, &format!("trippy-{millis}"))
}

/// `base`, or `base-2`, `base-3`, … whichever is not yet taken in `dir`.
fn free_stem(dir: &Path, format: Format, base: &str) -> String {
    let taken = |stem: &str| match format.extension() {
        Some(ext) => dir.join(format!("{stem}.{ext}")).exists(),
        None => dir.join(stem).exists(),
    };
    let mut stem = base.to_string();
    let mut n = 2;
    while taken(&stem) {
        stem = format!("{base}-{n}");
        n += 1;
    }
    stem
}

/// Returns `Ok(None)` for PNG output, or the running ffmpeg process writing to
/// `stem` plus the format's extension.
fn spawn_ffmpeg(
    format: Format,
    fps: u16,
    native: (u16, u16),
    size: (u16, u16),
    stem: &Path,
) -> Result<Option<(Child, ChildStdin, PathBuf)>, std::io::Error> {
    let Some(ext) = format.extension() else {
        return Ok(None);
    };
    let path = stem.with_extension(ext);
    // GL readback rows are bottom-up (macroquad's export_png flips them for
    // PNGs), so flip here too.
    let mut filters = String::from("vflip");
    if size != native {
        let _ = write!(filters, ",scale={}:{}:flags=lanczos", size.0, size.1);
    }

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{}x{}", native.0, native.1)])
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

#[cfg(test)]
mod tests {
    use super::{Format, free_stem};

    #[test]
    fn free_stem_skips_existing_files_and_dirs() {
        let dir = std::env::temp_dir().join(format!("trippy-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_stem(&dir, Format::Mp4, "clip"), "clip");

        std::fs::write(dir.join("clip.mp4"), b"").unwrap();
        std::fs::write(dir.join("clip-2.mp4"), b"").unwrap();
        assert_eq!(free_stem(&dir, Format::Mp4, "clip"), "clip-3");
        // A GIF of the same name doesn't clash with the MP4.
        assert_eq!(free_stem(&dir, Format::Gif, "clip"), "clip");

        std::fs::create_dir(dir.join("clip")).unwrap();
        assert_eq!(free_stem(&dir, Format::Png, "clip"), "clip-2");

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
