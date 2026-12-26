# Roadmap

Status: phase 1 and the first version of the debugger (phase 2) are done.

Related: [overview](overview.md) (the brief), [decisions](decisions.md) (open
questions), [emulator](emulator.md), [display](display.md), [debugger](debugger.md),
[hardware tricks](hardware-tricks.md), [assembler](assembler.md), [toolchain](toolchain.md),
[optimizations](optimizations.md) (ideas for later),
[rom](rom.md).

## Deliverables

| Name (working) | What | Written in | Runs on |
|---|---|---|---|
| `spectrum48` | ZX Spectrum 48K emulator with TCP debugger; other machines get programs of their own | Rust | host |
| `zdb` | Console for the debugger in a running emulator | Rust | host |
| `zxasm` | Z80 assembler | Rust | host |
| `zcc` | Cross compiler for ZC, our simplified C | Rust | host |
| ROM | 16K image: hardware drivers and the language | ZC + inline asm | Spectrum |

## Order of work

The emulator comes first, then the assembler, then the compiler. Compiler output can only be tested
by running it, so the emulator has to exist before the compiler does.

| Phase | What | State |
|---|---|---|
| 0 | Plan | Done |
| 1 | CPU, device interface, driver, screen to PNG | **Done** |
| 2 | Debugger | **First version done**, being tested by the owner |
| 3 | Assembler | **Next**, planned in [assembler](assembler.md) |
| 3b | Debugger with symbols, and T-states between two stops; then VS Code: disassembly, stepping, registers, memory, assembly source | After the assembler, when it writes symbols |
| 4 | Spectrum hardware: ULA, keyboard, tape, sound; display in a web browser | ULA, keyboard, web display and its keyboard **done**, games load with the debugger command `tape`. Contention, sound and the tape signal are left; needed for phase 6. See [display](display.md) |
| 5 | ZC compiler; needs 2 and 3 | |
| 6 | ROM kernel; needs 4 and 5 | |
| 7 | Language design, on paper; any time | |
| 8 | Language implementation | |
| 9 | Release on real hardware | |

Phases 3 and 4 do not depend on each other, so their order can change.

Phase 7 is design only and should start early, alongside phases 1-5: what the
language needs decides what ZC must be good at.

## Phases

Current focus: the plan of the assembler. ROM size is not a
concern for now.

Each phase ends when its exit test passes, not when the code is written.

### 0. Agree the plan
- Settle the "blocks phase 1" items in [decisions](decisions.md).
- Agree the coding style; the Rust style is done except for new-line rules.
- **Exit:** owner approves this roadmap and permits code.

### 1. Z80 CPU core
- All documented and undocumented instructions, flags and T-state counts.
- The device interface, and a flat 64K test machine without Spectrum hardware.
- Batch mode with exit status.
- Cargo workspace, style checks and host tests.
- **Exit:** passes external CPU test suites (ZEXDOC, then ZEXALL).

### 2. Debugger
- The first version described in [debugger](debugger.md), over TCP and from a script file.
- Built in this order: disassembler; debugger core (step, breakpoints, registers, memory,
  history, call frames); text console for terminal and script files; TCP; inspection of devices.
- Needs no ULA. Commands that count frames come with phase 4.
- The second version follows in steps, as the assembler and Spectrum hardware need it.
- **Exit:** a scripted session debugs a small program with no human input.

### 3. Assembler
- Three steps: core, structure, comfort. Details in [assembler](assembler.md).
- Emits binary, TAP file, listing, header and debug file; the debugger reads the symbols.
- **Exit:** every opcode encodes correctly against an independent reference;
  assemble, disassemble, reassemble is byte-identical.

### 3b. Debugger with symbols, VS Code
- Changes to the debugger first: symbols of the assembler, and the T-states since the last stop. See
  "Measuring time" in [debugger](debugger.md).
- Then the VS Code extension, which uses the same functions.
- **Exit:** the owner steps through an assembled program in VS Code and sees its source, registers,
  memory and T-states.

### 4. Spectrum hardware
- ULA port, frame interrupt, border and keyboard (done); beeper.
- Contention, tape at pulse level, TAP files.
- Screen output as PNG files and live in a web browser, for any machine with a video device.
- **Exit:** the original 48K ROM, if supplied by the owner, boots, accepts typed
  BASIC, and saves and reloads a program by tape.

### 5. ZC compiler
Built in slices, each one tested by running compiled code in the emulator:
1. `u8`/`u16`, globals, functions, `if`/`while`, inline asm.
2. Pointers, arrays, structs, `const` data in ROM.
3. Signed types, `switch`, multiply/divide helpers.
4. Optimizations, in files of their own: unused functions, registers, small replacements; size report.

Slices 1 to 3 have no optimizations at all; see "Compiler internals" in [toolchain](toolchain.md).
- **Exit:** the test suite passes, and a trial driver (print a string, scan the
  keyboard) written in ZC is acceptably close in size to hand-written assembly.
  The trial is a go/no-go check on the 16K budget before phase 6.

### 6. ROM kernel
- Reset, RAM test, interrupts, screen console, font, keyboard, line editor, tape,
  beeper, error handling.
- **Exit:** boots to a prompt in the emulator; edits a line; saves and loads a
  memory block by tape.

### 7. Language design (paper)
- Data types, syntax, editing model, error model, memory layout, bytecode.
- **Exit:** a language reference plus about ten sample programs the owner likes.

### 8. Language implementation
Slices: expressions at the prompt; variables and control flow; stored programs and
editing; procedures; strings and arrays; graphics, sound and tape commands.
- **Exit:** all sample programs run; the image fits 16K.

### 9. Hardening and release
- Tests on a second, independent emulator, then real hardware.
- Profiling and size reduction; user manual.
- **Exit:** runs from EPROM or a ROM cartridge interface on a real 48K machine.

## Further machines and programs (optional)

Not needed for the ROM, so they never hold up the phases above. Each can be added at any
time after the phase given. Details in [emulator](emulator.md).

| Machine | After |
|---|---|
| ZC compiler on the Spectrum itself (Small ZC, see [toolchain](toolchain.md)) | Phase 5 |
| CP/M with a terminal | Phase 3, because its BIOS needs our assembler |
| Spectrum 128K, +2 | Phase 4. For ROM code, paged memory is a matter for the ZC design (D22) |

## Unit tests

Tests for the emulator, assembler and compiler run from VS Code's Testing panel and from
the command line with the same results.

- Rust's built-in test framework, run with `cargo test`. The `rust-analyzer` extension
  shows the tests in the Testing panel.
- Each tool is a library plus a small `main`, so that tests can call the code directly.
- Long tests, such as ZEXALL, are marked `#[ignore]` and run only on request. They need
  an optimised build (`--release`) and then take about 15 seconds.
- ZC programs are tested by compiling them and running the result in the emulator library,
  without starting separate programs or using TCP.

## Main risks

| Risk | Response |
|---|---|
| Compiled code is too large for 16K | Trial at the end of phase 5; per-function size report on every build; hand-written asm where it pays; budget in [rom](rom.md) |
| Our assembler and emulator share the same mistake and agree with each other | External test suites, an independent reference assembler, the original ROM as a test program |
| Emulator timing is wrong, so tape works only in emulation | Model contention and pulses; check against a second emulator and hardware |
| Further machines delay the ROM | They are optional and come after the 48K model |
| ZC grows into full C | A feature is added only when the ROM needs it |
| Language scope exceeds ROM | Decide number types early; ship slices in priority order |

## Proposed repository layout

    Cargo.toml            workspace
    crates/emulator/      CPU, bus, devices, debugger core; no files, no command line
    crates/terminal/      command-line options, line editing and history
    crates/debug_console/ zdb, the console for a running emulator
    crates/machine_driver/  options, running, debugger commands, TCP
    crates/web_display/   HTTP server and page for picture and keyboard
    crates/spectrum/      Spectrum hardware and tools; one program per model
    crates/assembler/     assembler
    crates/compiler/      ZC compiler
    scripts/              Python helpers, such as style checks
    examples/             programs that show how to use the tools
    rom/                  ZC and asm sources of the ROM
    third_party/          externally supplied test data (not our code)
    docs/agent/           plans, notes, specifications
    target/               all generated files; git-ignored

Unit tests sit next to the code they test; larger tests go in the `tests/` directory of
each crate.

## Development environment

Present: gdb, nc, git, and GCC, whose linker Rust uses. Python is used for helper scripts
and style checks, not to build the tools.

Rust 1.99.1 (with `rustfmt`, `clippy`, `rust-analyzer`) and Python come from a conda
environment and are used instead of the system versions:

    source /opt/miniconda3/bin/activate rust

Requested from the owner:
- VS Code extensions: `rust-analyzer`, and CodeLLDB for debugging. VS Code must be started
  from the activated environment, or be told where its `cargo` is.
- A git repository in the project root.
- Nothing further for test data: ZEXDOC, ZEXALL and the 48K ROM are in `third_party/`.
- Optional packages: an independent Z80 assembler (such as `sjasmplus`) as a
  reference, a second Spectrum emulator (such as FUSE) for phase 9.
