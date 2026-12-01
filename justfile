set shell := ["bash", "-eu", "-o", "pipefail", "-c"]

# List the available recipes.
default:
    @just --list

# Run the visual (release build). Extra flags are passed through, e.g. `just run --accel`.
run *args:
    cargo run --release -- {{args}}

# Run a debug build. Extra flags are passed through.
dev *args:
    cargo run -- {{args}}

# Record a clip and quit when it's saved. Extra flags are passed through.
record seconds="30" format="mp4" *args:
    cargo run --release -- --record --record-seconds {{seconds}} --record-format {{format}} {{args}}

# Record a clip that accelerates from the start, with crowding on.
record-accel seconds="60" format="mp4" *args:
    cargo run --release -- --accel --crowd --record --record-seconds {{seconds}} --record-format {{format}} {{args}}

# Instagram Reel (9:16, 1080×1920 MP4), accelerating to max at 5/6 of the clip, crowding on. Add e.g. `--seed 1`.
instagram-reel seconds="90" *args: (_instagram "9:16" seconds args)

# Instagram feed post (4:5, 1080×1350 MP4), paced like `instagram-reel`.
instagram-feed seconds="90" *args: (_instagram "4:5" seconds args)

# Acceleration strength that takes rate 1 to the default max (6) in 5/6 of the
# clip: the curve gives t = 2·(√max − 1) / strength.
[private]
_instagram aspect seconds *args:
    strength=$(awk 'BEGIN { printf "%.5f", 2 * (sqrt(6) - 1) / ({{seconds}} * 5 / 6) }') && \
    cargo run --release -- --aspect {{aspect}} --accel --crowd --accel-strength "$strength" \
        --record --record-seconds {{seconds}} {{args}}

# Render a single frame to a PNG (plus `<path>.window.png` with the HUD) and exit.
screenshot path="screenshot.png" *args:
    cargo run --release -- --screenshot {{path}} {{args}}

# Format the code.
fmt:
    cargo fmt --all

# Run every check expected before committing.
check:
    cargo fmt --all -- --check
    cargo build
    cargo clippy --all-targets -- -D warnings
    cargo test

# Install the binary into ~/.cargo/bin.
install-local:
    cargo install --path . --locked --force

# Delete everything in the recordings directory.
clean-recordings:
    rm -rf recordings
