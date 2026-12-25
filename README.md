# zedex

A new ROM for the ZX Spectrum and the tools to build it. Work has started with the emulator;
see [the overview](docs/agent/plan/overview.md).

Boot the original 48K ROM and save its screen:

    source /opt/miniconda3/bin/activate rust
    cargo run --release --bin spectrum48 -- --rom third_party/spectrum-roms/48.rom --screenshot boot.png

Start it with the debugger ([manual](docs/debugger.md)):

    cargo run --release --bin spectrum48 -- --rom third_party/spectrum-roms/48.rom --debug console

Or start it with `--debug wait` and connect from another terminal:

    cargo run --release --bin zdb

Watch it in a web browser at `http://localhost:8048/`:

    cargo run --release --bin spectrum48 -- --rom third_party/spectrum-roms/48.rom --display web

Run the tests:

    cargo test
    cargo test --release --test exercisers -- --ignored
