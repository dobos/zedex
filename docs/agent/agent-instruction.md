# Agent instructions

Project: a new 16K ROM for the ZX Spectrum 48K containing a new interpreted language,
plus the host tools to build it: Z80 emulator with TCP debugger, assembler, and a
cross compiler for a simplified C (ZC).

## Rules from the owner

- Code: allowed since 2026-12-25 for the emulator and its debugger (phases 1 and 2), and for the
  ULA, keyboard and web display (steps 1 to 4 of `display.md`), and steps 1 and 2 of `assembler.md`.
  Ask before starting on another step or phase.
- Do not read or write anything outside `/home/dobos/project/zedex`. This includes
  temporary files and agent memory. Exceptions: Cargo and rustup may use `~/.cargo`
  and `~/.rustup`, and the conda environment may be used.
- Git: reading status and history is allowed. The owner makes all changes to git.
- Save all important documentation, plans and notes in `docs/agent`. `.claude` is for
  your internal needs.
- Downloading files from the internet into `third_party/` is allowed. Keep it tidy: one
  directory per item, with source and license listed in `third_party/README.md`.
- Use Rust and Python from the conda environment, never the system Python. Activate it in
  each shell: `source /opt/miniconda3/bin/activate rust`. Standard command line tools are
  allowed too. Ask the owner if you need anything else installed or set up.
- The VS Code extension in `studio/` is written in TypeScript. Node.js:
  `export PATH=/opt/miniconda3/envs/node/bin:$PATH`. npm packages go into `studio/` only.
- Only the emulator, assembler and cross compiler are written in Rust. ROM code is written in ZC with inline assembly and built with our own
  tools.
- ZC compiler: keep plain compilation and optimizations strictly apart in the Rust code. The owner wants
  to learn from it how a compiler works. Rules in `toolchain.md`, "Compiler internals".
- ZC compiler: build one step of `zc_implementation.md` at a time, explain it with its unit tests, then wait. Say where ideas
  come from and record them in `docs/sources.md`.
- ZC language: record every decision with its arguments and the options that were not chosen in
  `docs/agent/plan/zc_design.md`. These are important for a language.
- ZC language: `docs/zc-grammar.md` is the reference for the syntax. Whenever anything in the language changes, update it in the
  same step, together with the parser. A test compares both.
- ZC compiler: before each algorithm, above all those for registers, explain it to the owner with an example.
- Keep the Rust simple and easy to follow; the owner will ask about code that is unclear.
- The emulator comes first. Its design must allow for other Z80 machines, such as
  CP/M with a terminal. Spectrum 16K and up; no ZX80, ZX81
  or Spectrum Next.
- All emulated hardware, built-in or added later, plugs in through one device interface.
- The emulator runs in virtual time: count T-states as documented, interrupts included.
  With a live display it waits after each frame to keep real speed; results stay the same.
- The emulator is controlled from the command line; the owner's machine has no screen. Screen
  dumps to PNG are needed. A live display runs in a web browser, without big libraries and
  not tied to the Spectrum; a GPU window may follow. The debugger is reached over a TCP port.
- The emulator and cross compiler need unit tests that the owner can run from VS Code's
  Testing panel.
- Helper scripts are written in Python and go in `scripts/`. Coding style is to be
  checked by scripts. The build environment is set up in the scaffolding step.
- The coding style files are written together with the owner. Do not fill them in
  alone.

## Checks

Run from the project root, in the conda environment, before handing over code:

    cargo fmt --check && cargo clippy --all-targets && cargo test
    python scripts/check_style.py
    cargo test --release -p zemu exercisers -- --ignored    # after CPU changes
    cd studio && npm run package    # after changes there, or of words in zasm

- Commands for one kind of machine are debugger tools (`debug::Tool`), not built-in
  commands.
- Each machine is a program of its own. Code for one kind of machine stays in `target/platform`,
  never in the general part of `zemu`.
- Use enums, not numbers, to select between operations. Raw opcode bits belong only in the
  instruction decoder.

## Where to look

- `docs/agent/plan/overview.md`: goal and parts of the project. Change it only when the owner asks.
- `docs/agent/plan/roadmap.md`: phases and current plan. Start here.
- `docs/agent/plan/session-1.md`: scope of the first coding session.
- `docs/agent/plan/decisions.md`: open and settled questions. Recommendations there
  are proposals until the owner agrees.
- `docs/agent/plan/{emulator,display,debugger,hardware-tricks,assembler,toolchain,optimizations,rom,rom_zest,vscode}.md`: component designs.
- `docs/agent/coding-style-{rust,typescript,zcc,zx}.md`: coding styles. Read before writing code;
  ask the owner if the one you need is empty.

## Upkeep

Add every document, website, library, program and set of test data that was used to `docs/sources.md`. Say
honestly whether it was read, or known only from a search result.

When the owner gives a new standing instruction or changes one, update this file.
When a question is settled, move it to "Settled" in `decisions.md` with the date.
