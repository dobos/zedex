# zedex

A new ROM for the ZX Spectrum and the tools to build it. Work has started with the emulator;
see [the overview](docs/agent/plan/overview.md).

## Setup

Create a conda environment with Rust, and Python for the scripts, then activate it:

    conda create -n zedex-env -c conda-forge rust rust-src python
    conda activate zedex-env

- `rust` includes `cargo`, `rustfmt` and `clippy`. `rust-src` is only for `rust-analyzer` in VS Code.
- The Python scripts need no further packages.
- Rust also needs a C compiler for linking, such as the `gcc` of the system.
- The original 48K ROM is not in git. Put it at `third_party/spectrum-roms/48.rom`; see
  [third_party](third_party/README.md). The examples and some tests need it.

## Build and run

    cargo build --release

Boot the original ROM and save its screen:

    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --screenshot boot.png

Start it with the debugger ([manual](docs/debugger.md)):

    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --debug console

Or start it with `--debug wait` and connect from another terminal:

    target/release/zdb

Watch it in a web browser at `http://localhost:8048/`:

    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --display web

## Test

    cargo test
    cargo test --release --test exercisers -- --ignored    # slow CPU tests
    python scripts/check_style.py
    python scripts/test_check_style.py
