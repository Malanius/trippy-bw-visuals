# Repository guidance

This program recreates a specific visual the user experienced. The look is the
spec: changes must stay faithful to it, and anything that changes how it looks
or moves needs the user's sign-off before it lands on `main`.

## The visual (confirmed with the user)

- Square view, one vanishing point in the centre, static camera. Other
  aspects (`--aspect`) stretch the corridor's cross-section to the frame, so
  its near edge always fills the frame. The spiral stays circular on the
  floor; wall rectangles stretch with the wall height only.
- Ceiling and floor are white and end at the middle third of the frame. The
  black walls continue to the vanishing point.
- Floor: a 4-arm black/white spiral lying flat on the floor plane in true
  perspective. It only rotates, slowly.
- Walls: white rectangles on both walls only, never on floor or ceiling.
  - Always vertically centred on the wall, never taller than the wall allows,
    and never wider than tall.
  - Spread evenly along the wall's real depth, from beyond the near edge
    (overflowing the view is fine) out to the vanishing point.
  - Quick fade in and out, not an instant pop. At high rates the fade is
    capped to 30% of the (short) lifetime and becomes nearly a pop; that is
    intended and confirmed, so don't add a minimum fade.
  - Overlaps merge into one white shape, at most 3 rectangles per merged shape
    unless crowding mode raises the limit.
- Speed-up is off by default, toggleable, bounded by a max, and slow at first
  then faster, between linear and exponential.

Tried and rejected: making the spiral flow inward or outward ("wasn't
happening"). It's kept for reference on the `experiment/spiral-flow` bookmark.
Don't merge or revive it.

## Code map

- `src/main.rs`: window config and the frame loop.
- `src/app.rs`: `App` owns everything; per frame `handle_input` → `advance`
  → `draw`. `advance` runs whole fixed 120 Hz ticks; never feed the real
  frame time into the simulation, or same-seed runs stop matching.
- `src/projection.rs`: world-to-canvas projection. The corridor is a tube with
  walls at x = ±tube.x, floor/ceiling at y = ∓tube.y (`Projector::tube`,
  (1, 1) when square), focal length 1 in units of half the canvas's short
  side, near edge at z = 1, floor end at z = 3. Rectangles are simulated in
  the cube and scaled by `tube` when drawn, so layouts match across aspects.
- `src/aspect.rs`: `--aspect` parsing and pixel sizes (even long side).
- `src/corridor.rs`: background, ceiling, and the quad helper used everywhere.
- `src/spiral.rs`: floor material. The fragment shader un-projects each pixel
  onto the floor plane; don't interpolate floor coordinates as vertex
  attributes, because projection happens on the CPU and the GPU would
  interpolate them affinely.
- `src/walls.rs`: rectangle spawning (Poisson process per wall on a
  rate-scaled clock), the merged-shape cap, crowding, and drawing.
- `src/tempo.rs`: rate, acceleration curve, multipliers.
- `src/rng.rs`: stateless seeded randomness. Every value is a hash of the
  seed and the event it's for (wall, spawn number, attempt, purpose); don't
  introduce a shared sequential generator.
- `src/record.rs`: `Recording` (one clip) and `Recorder` (lifecycle, fixed-step
  pacing, length limit). Clips are named from `ClipInfo` (built by
  `App::clip_info`); the writer thread appends the length and writes the
  `.txt` metadata once the clip is done. Keys in `app::SETTING_KEYS` mark a
  run as no longer replayable from its command line.
- `src/hud.rs`: overlay drawn on the window only.
- `src/cli.rs`: clap options, grouped into flattened sections.

## Rendering pitfalls (each of these has already bitten once)

- Everything renders into an MSAA canvas with a 1080 px short side, then gets letterboxed
  into the window with `flip_y: true`, because render-target textures are
  stored bottom-up.
- Read the canvas back only after the window draw. macroquad batches draw
  calls, and reading earlier returns a blank frame.
- Readback rows are bottom-up. `Image::export_png` flips them itself; raw frames
  piped to ffmpeg need the `vflip` filter.
- Fading rectangles are drawn as opaque greys, dimmest first, so overlaps take
  the brighter value (a max blend). Don't switch to alpha blending: overlaps
  would brighten and stop reading as one shape.
- Because rectangles are vertically centred, two on the same wall overlap
  exactly when their depth spans overlap; the cluster cap relies on this.

## Verifying visual changes

`--screenshot <path>` renders one frame and exits, writing the canvas to
`<path>` and the actual window (HUD included) to `<path>.window.png`. Check the
window image for orientation, not just the canvas. Use `--seed` for comparable
frames. To check determinism, record the same seeded clip twice as PNGs and
compare the frames' hashes. For motion or acceleration, record a short clip, for example
`--accel --accel-strength 1 --record --record-seconds 6 --record-format png`,
and inspect frames.

## Source control

- Use colocated Jujutsu. Prefer `jj status`, `jj diff`, `jj describe`, `jj new`
  and bookmarks over direct Git commands.
- `main` is the bookmark for accepted work. Put experiments on their own
  `experiment/...` bookmark until the user accepts them.
- Use conventional commit subjects (`feat:`, `fix:`, `refactor:`, `docs:`,
  `chore:`, `experiment:`) and small, atomic commits.
- Sign every AI-authored commit with an accurate
  `Co-authored-by: <agent or model> <email>` trailer, using the actual
  harness/model identity.

## Code standards

Lints: `unsafe_code` is forbidden, and clippy `all` + `pedantic` run as
warnings (errors in `just check`). Keep the code warning-free:

- Choose integer widths so conversions are lossless (`f32::from(u16)`,
  `f64::from(u32)`).
- Use `#[expect(lint, reason = "...")]` only for casts that are genuinely
  narrowing but safe, and say why.
- No float equality; use enums for discrete states.

## Verification

Before handing off a change, run:

```console
just check
```

which runs:

```console
cargo fmt --all -- --check
cargo build
cargo clippy --all-targets -- -D warnings
cargo test
```
