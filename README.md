# zedex

A new ROM for the ZX Spectrum and the tools to build it. The emulator works, and the assembler is in
progress; see [the overview](docs/agent/plan/overview.md).

## Setup

Create a conda environment with Rust, and Python for the scripts, then activate it:

    conda create -n zedex-env -c conda-forge rust rust-src python
    conda activate zedex-env

- `rust` includes `cargo`, `rustfmt` and `clippy`. `rust-src` is only for `rust-analyzer` in VS Code.
- The Python scripts need no further packages.
- Rust also needs a C compiler for linking, such as the `gcc` of the system.
- The original 48K ROM is not in git. Put it at `third_party/spectrum-roms/48.rom`; see
  [third_party](third_party/README.md). The examples and some tests need it.
  `python -I scripts/build_rom_names.py` adds names of its routines for the debugger, see
  [debugger.md](docs/debugger.md#names-instead-of-addresses).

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

`target/release/spectrum16` is the same with 16K of RAM. Programs for it have to be below `8000`.
`spectrum128` and `spectrum_plus2` have 128K in banks and two ROMs, without the sound chip.
`spectrum_plus3` has four ROMs and no disk drive:

    target/release/spectrum128 --rom third_party/spectrum-roms/128-0.rom third_party/spectrum-roms/128-1.rom --display web

Assemble a program ([manual](docs/assembler.md)) and make a tape of it:

    target/release/zasm examples/z80/spectrum/basic48/hello.asm --tap target/hello.tap

Then start it with the debugger command `tape run target/hello.tap`.

## VS Code extension

*Zedex Studio* in [studio](studio/README.md) shows our files in colors, builds programs and debugs them. It needs Node.js 22.18
or newer:

    cd studio
    npm ci
    npm run package

Install or update it from the project root in the terminal of VS Code, then run `Developer: Reload Window`:

    code --install-extension studio/build/zedex.vsix --force

## Test

    cargo test
    ZEDEX_RANDOM_PROGRAMS=200 cargo test -p zcc random::  # more random programs
    cargo test --release -p zemu exercisers -- --ignored    # slow CPU tests
    python scripts/check_style.py
    python scripts/test_check_style.py
