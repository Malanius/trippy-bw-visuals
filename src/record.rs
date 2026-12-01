//! Recording the canvas to video (ffmpeg) or a PNG sequence.
//!
//! Frames are read back from the canvas on the main thread and handed over a
//! small bounded channel to a writer thread, which feeds them to ffmpeg's stdin
//! as raw RGBA (or writes PNGs). The bounded channel applies back-pressure: if
//! encoding falls behind, the render loop waits instead of piling up memory.
//! The main loop runs a fixed timestep while recording, so a slow frame never
//! drops or stretches time in the output.
//!
//! Clips are named after the local start time and the show
//! (`trippy_2026-12-01_16-42-07_seed1_9x16_accel_crowd`), and get their length
//! appended once finished (`…_90s.mp4`), next to a `.txt` file describing
//! everything needed to replay them.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::{self, JoinHandle};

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

/// What a clip shows, for its filename and metadata file.
pub struct ClipInfo {
    /// Filename part after the timestamp, from [`clip_tags`].
    pub tags: String,
    /// `key: value` lines describing the show.
    pub details: Vec<(&'static str, String)>,
    /// The command line the app was started with.
    pub command: String,
    /// `--seed N` if the command lacks it (the seed was random).
    pub seed_flag: Option<String>,
    /// Whether settings were already changed with keys before the clip.
    pub keys_used: bool,
    /// Simulation time when the clip starts, in seconds.
    pub start_secs: f64,
}

/// Filename tags for a clip: seed and aspect always; the start rate if not 1,
/// acceleration and crowding if on, and the start point if not the beginning.
pub fn clip_tags(
    seed: u64,
    aspect: Aspect,
    rate: f32,
    accelerating: bool,
    crowding: bool,
    start_secs: f64,
) -> String {
    let mut tags = format!("seed{seed}_{}x{}", aspect.w, aspect.h);
    let rate = short_num(f64::from(rate), 2);
    if rate != "1" {
        let _ = write!(tags, "_rate{rate}");
    }
    if accelerating {
        tags.push_str("_accel");
    }
    if crowding {
        tags.push_str("_crowd");
    }
    let from = short_num(start_secs, 1);
    if from != "0" {
        let _ = write!(tags, "_from{from}s");
    }
    tags
}

/// `v` with at most `decimals` decimals, trailing zeros dropped: 2.50 -> "2.5".
pub fn short_num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

enum Msg {
    Frame(Vec<u8>),
    /// Sent when the clip is stopped normally; `keys_used` says whether
    /// settings were changed with keys while recording.
    End {
        keys_used: bool,
    },
}

/// One clip being written.
pub struct Recording {
    tx: SyncSender<Msg>,
    handle: JoinHandle<()>,
    pub path: PathBuf,
    pub fps: u16,
    pub frames: u32,
    /// Settings were changed with keys during this clip.
    keys_used: bool,
}

enum Sink {
    /// The process, its input, and the file it writes.
    Ffmpeg(Child, ChildStdin, PathBuf),
    /// Directory of numbered frames.
    Png(PathBuf),
}

/// Everything the writer thread needs to name and describe the finished clip.
struct Finalize {
    dir: PathBuf,
    format: Format,
    stem: String,
    fps: u16,
    size: (u16, u16),
    recorded: String,
    info: ClipInfo,
}

impl Recording {
    /// Starts a recording of RGBA frames of the canvas size `native` (w, h).
    pub fn start(opts: &RecordOptions, native: (u16, u16), info: ClipInfo) -> Result<Self, String> {
        std::fs::create_dir_all(&opts.dir)
            .map_err(|e| format!("can't create {}: {e}", opts.dir.display()))?;
        let now = jiff::ZonedDateTime::now();
        let base = format!("trippy_{}_{}", now.strftime("%Y-%m-%d_%H-%M-%S"), info.tags);
        let stem = free_stem(&opts.dir, opts.format, &base);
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
            (Sink::Ffmpeg(child, stdin, path.clone()), path)
        } else {
            if opts.format != Format::Png {
                eprintln!("ffmpeg not available, recording PNG frames instead");
            }
            let dir = opts.dir.join(&stem);
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("can't create {}: {e}", dir.display()))?;
            (Sink::Png(dir.clone()), dir)
        };

        let (tx, rx) = sync_channel::<Msg>(4);
        let fin = Finalize {
            dir: opts.dir.clone(),
            format: opts.format,
            stem,
            fps,
            size,
            recorded: now.strftime("%Y-%m-%d %H:%M:%S %:z").to_string(),
            info,
        };
        let handle = thread::spawn(move || {
            if let Some(written) = write_frames(sink, &rx, native) {
                fin.finish(&written);
            }
        });

        Ok(Self {
            tx,
            handle,
            path,
            fps,
            frames: 0,
            keys_used: false,
        })
    }

    /// Queues one RGBA frame. Blocks briefly if the encoder is behind.
    /// Returns `false` if the writer has stopped (e.g. ffmpeg exited).
    pub fn push(&mut self, rgba: Vec<u8>) -> bool {
        if self.tx.send(Msg::Frame(rgba)).is_ok() {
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
        // Fails only if the writer already stopped, which it has reported.
        let _ = self.tx.send(Msg::End {
            keys_used: self.keys_used,
        });
        drop(self.tx);
        self.handle
    }
}

/// What the writer thread produced, if it finished cleanly.
struct Written {
    path: PathBuf,
    frames: u32,
    keys_used: bool,
}

/// Writes frames until the clip ends. Returns `None` if writing failed or the
/// clip ended without being stopped normally (errors are printed).
fn write_frames(sink: Sink, rx: &Receiver<Msg>, native: (u16, u16)) -> Option<Written> {
    let mut frames = 0u32;
    let mut keys_used = None;
    match sink {
        Sink::Ffmpeg(mut child, mut stdin, path) => {
            for msg in rx {
                match msg {
                    Msg::Frame(frame) => {
                        if let Err(e) = stdin.write_all(&frame) {
                            eprintln!("recording: ffmpeg stopped accepting frames: {e}");
                            break;
                        }
                        frames += 1;
                    }
                    Msg::End { keys_used: k } => keys_used = Some(k),
                }
            }
            drop(stdin);
            match child.wait() {
                Ok(s) if s.success() => {}
                Ok(s) => {
                    eprintln!("recording: ffmpeg exited with {s}");
                    return None;
                }
                Err(e) => {
                    eprintln!("recording: waiting for ffmpeg failed: {e}");
                    return None;
                }
            }
            Some(Written {
                path,
                frames,
                keys_used: keys_used?,
            })
        }
        Sink::Png(dir) => {
            for msg in rx {
                match msg {
                    Msg::Frame(bytes) => {
                        let img = Image {
                            bytes,
                            width: native.0,
                            height: native.1,
                        };
                        img.export_png(
                            &dir.join(format!("frame_{frames:05}.png")).to_string_lossy(),
                        );
                        frames += 1;
                    }
                    Msg::End { keys_used: k } => keys_used = Some(k),
                }
            }
            Some(Written {
                path: dir,
                frames,
                keys_used: keys_used?,
            })
        }
    }
}

impl Finalize {
    /// Appends the length to the clip's name and writes its metadata file.
    fn finish(self, written: &Written) {
        let secs = f64::from(written.frames) / f64::from(self.fps);
        let base = format!("{}_{}s", self.stem, short_num(secs, 1));
        let stem = free_stem(&self.dir, self.format, &base);
        let path = match self.format.extension() {
            Some(ext) => self.dir.join(format!("{stem}.{ext}")),
            None => self.dir.join(&stem),
        };
        let path = match std::fs::rename(&written.path, &path) {
            Ok(()) => path,
            Err(e) => {
                eprintln!("recording: couldn't rename {}: {e}", written.path.display());
                written.path.clone()
            }
        };
        let meta = self.dir.join(format!("{stem}.txt"));
        match std::fs::write(&meta, self.describe(&path, written, secs)) {
            Ok(()) => println!(
                "recording saved: {} (details in {})",
                path.display(),
                meta.display()
            ),
            Err(e) => {
                println!("recording saved: {}", path.display());
                eprintln!("recording: couldn't write {}: {e}", meta.display());
            }
        }
    }

    fn describe(&self, path: &Path, written: &Written, secs: f64) -> String {
        let info = &self.info;
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let format = match self.format {
            Format::Png => "PNG frames".to_string(),
            f => f.extension().unwrap_or_default().to_uppercase(),
        };
        let mut lines: Vec<(&str, String)> = vec![
            ("file", name),
            ("recorded", self.recorded.clone()),
            ("version", env!("CARGO_PKG_VERSION").to_string()),
            (
                "video",
                format!(
                    "{format}, {}x{}, {} fps",
                    self.size.0, self.size.1, self.fps
                ),
            ),
            (
                "length",
                format!("{} s ({} frames)", short_num(secs, 2), written.frames),
            ),
            (
                "starts",
                format!("{} s into the show", short_num(info.start_secs, 3)),
            ),
        ];
        lines.extend(info.details.iter().cloned());
        lines.push(("command", info.command.clone()));
        let replay = if info.keys_used || written.keys_used {
            "not exact: settings were changed with keys during the run".to_string()
        } else {
            let mut how = String::from("identical with the command above");
            if let Some(flag) = &info.seed_flag {
                let _ = write!(how, " plus {flag}");
            }
            if info.start_secs > 0.0 {
                let _ = write!(
                    how,
                    ", recording {} s from {} s in",
                    short_num(secs, 2),
                    short_num(info.start_secs, 3)
                );
            } else {
                let _ = write!(
                    how,
                    ", recording {} s from the start (--record --record-seconds {})",
                    short_num(secs, 2),
                    short_num(secs, 2)
                );
            }
            how
        };
        lines.push(("replay", replay));

        let width = lines.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
        let mut out = String::from("# trippy-bw-visuals recording\n");
        for (k, v) in lines {
            let _ = writeln!(out, "{:width$}  {v}", format!("{k}:"), width = width + 1);
        }
        out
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
    pub fn start(&mut self, info: ClipInfo) -> Result<(), String> {
        self.acc = 0.0;
        match Recording::start(&self.opts, self.native, info) {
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

    /// Notes that settings were changed with keys, so the clip being
    /// recorded can't be replayed from the command line alone.
    pub fn note_keys_used(&mut self) {
        if let Some(r) = self.current.as_mut() {
            r.keys_used = true;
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
    // Not `with_extension`: stems may contain dots (`rate2.5`).
    let mut path = stem.as_os_str().to_owned();
    path.push(format!(".{ext}"));
    let path = PathBuf::from(path);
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
    use super::{Format, clip_tags, free_stem, short_num};
    use crate::aspect::Aspect;

    #[test]
    fn short_num_trims_zeros() {
        assert_eq!(short_num(2.5, 2), "2.5");
        assert_eq!(short_num(1.0, 2), "1");
        assert_eq!(short_num(0.999, 2), "1");
        assert_eq!(short_num(75.25, 1), "75.2");
        assert_eq!(short_num(90.0, 0), "90");
    }

    #[test]
    fn tags_only_mention_what_differs() {
        let reel = Aspect { w: 9, h: 16 };
        assert_eq!(clip_tags(1, reel, 1.0, false, false, 0.0), "seed1_9x16");
        assert_eq!(
            clip_tags(1, reel, 1.0, true, true, 0.0),
            "seed1_9x16_accel_crowd"
        );
        assert_eq!(
            clip_tags(42, Aspect::SQUARE, 2.5, true, false, 75.0),
            "seed42_1x1_rate2.5_accel_from75s"
        );
    }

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
