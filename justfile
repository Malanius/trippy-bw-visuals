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
