# trippy-bw-visuals

A recreation of a vivid black-and-white visual: a single-point-perspective
corridor with a slowly rotating four-arm spiral on the floor, and white
rectangles fading in and out of existence along both walls. Over time it can
speed up, slowly at first and then faster and faster.

![A frame of the corridor](docs/screenshot.png)

Built with [macroquad](https://macroquad.rs/).

## Running

Needs a recent stable Rust toolchain. Recording to MP4/GIF also needs `ffmpeg`
on `PATH`; without it, recordings fall back to PNG frames.

```console
cargo run --release
```

or, with [`just`](https://github.com/casey/just):

```console
just run                # same as above
just run --accel        # pass any flags through
just --list             # all recipes
```

## Keys

| Key | Action |
|---|---|
| `A` | Toggle acceleration (off at start) |
| `↑` / `↓` | Rate ×1.1 / ÷1.1 |
| `.` / `,` | Max rate ×1.1 / ÷1.1 |
| `0` | Reset rate and stop acceleration |
| `]` / `[` | Spiral base speed ±0.025 rad/s |
| `S` | Link the spiral's speed to the wall rate, or unlink it |
| `C` | Crowding on/off |
| `R` | Start/stop recording |
| `Space` | Pause |
| `H` | Show/hide the HUD |
| `F` | Fullscreen |
| `Q` / `Esc` | Quit |

The HUD shows the current values, so you can note settings you like and pass
them as flags next time.

## How the speed works

- **Rate** makes rectangles spawn more often and live shorter. At rate 1 there
  are roughly 35 rectangles on the walls at any moment.
- **Acceleration** grows the rate as `d(rate)/dt = strength · rate^curve`.
  `--accel-curve 0` is linear growth, `1` is exponential, and the default `0.5`
  sits in between: slow at first, then faster and faster. It stops at
  `--max-rate`. With the defaults it takes about 2.5 minutes to go from 1× to 6×.
- **Spiral** rotation follows the rate when linked: at 3× the wall rate it
  turns 3× faster. `--spiral-follow 0.5` makes it follow more gently.
- **Crowding** (`C`) lets the walls fill up as the rate rises. Without it the
  rectangle count stays constant and only the flicker speeds up. With it, more
  rectangles are on the walls at once (`--crowd-density-follow`) and merged
  shapes may contain more of them (`--crowd-cap-follow`; the base limit is 3).

## Options

Every starting value can be set on the command line; `--help` lists them all,
grouped by area. A few useful ones:

```console
trippy-bw-visuals --accel --max-rate 4            # start accelerating, cap at 4×
trippy-bw-visuals --spiral-speed 0.25 --spiral-twist 2
trippy-bw-visuals --spawns 14 --life-max 2        # busier walls
trippy-bw-visuals --seed 42                       # repeatable show
trippy-bw-visuals --aspect 16:9                   # widescreen
```

### Aspect ratio

The square is the original view. `--aspect W:H` (for example `16:9`, `9:16`
or `4:5`) shapes the corridor like the frame, so it still fills the frame edge
to edge: wider frames get a wider corridor, taller ones a taller one. The
floor spiral stays circular, and wall rectangles grow taller with the wall.
With `--aspect 16:9`, fullscreen (`F`) fills a 16:9 monitor.

The same seed and flags play the same show, frame for frame, as long as
nothing is changed with the keys during the run. The simulation runs in fixed
120 Hz ticks whatever the frame rate, so a recording made with `--record` is
reproducible too. Exact matches are only guaranteed on the same build and
machine.

## Recording

Press `R` to start and stop. Files go to `recordings/` (ignored by version
control) and the terminal prints each file's path once it's written. Only the
scene is recorded; the HUD and the red `REC` indicator never appear in the
output.

Each clip is named after its local start time and what it shows, with its
length added once it's saved:

```text
trippy_2026-12-01_16-42-07_seed1_9x16_accel_crowd_90s.mp4
trippy_2026-12-01_16-50-13_seed1_1x1_rate2.5_accel_from75s_20s.mp4
```

The seed and aspect are always there. The start rate shows when it isn't 1,
`accel` and `crowd` when they're on, and `from…s` when the clip started partway
through the run. Next to each clip, a `.txt` file lists every setting, the full
command line, and how to replay the clip exactly (or that it can't be, if
settings were changed with keys).

| Format | Flag | Default output |
|---|---|---|
| MP4 | default | 1080 px short side, 60 fps, H.264 |
| GIF | `--record-format gif` | 540 px short side, 25 fps, 32-colour palette |
| PNG frames | `--record-format png` | 1080 px short side, 60 fps, numbered files in a folder |

The long side follows `--aspect`, so `--aspect 9:16` records 1080×1920.
`--record-fps`, `--record-size` (the short side) and `--record-dir` override
the defaults.

While recording, the scene advances exactly one video frame per step. If your
machine can't keep up in real time, the window slows down but the video stays
smooth.

For scripted clips, `--record --record-seconds N` starts immediately and quits
once the file is saved:

```console
just record 30 gif                # 30 s GIF
just record-accel 120             # 2 min MP4, accelerating with crowding
just instagram-reel 90 --seed 1   # 9:16 Reel, reaching max speed at 75 s
just instagram-feed 90 --seed 1   # same show as a 4:5 feed post
```

## Development

```console
just check      # fmt check, build, clippy (pedantic, warnings as errors), tests
```

See [`AGENTS.md`](AGENTS.md) for how the code is organised and the rules it
follows.

## License

[MIT](LICENSE)
