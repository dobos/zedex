# Roadmap

Status: phase 1 and the first version of the debugger (phase 2) are done.

Related: [overview](overview.md) (the brief), [decisions](decisions.md) (open
questions), [emulator](emulator.md), [display](display.md), [debugger](debugger.md),
[hardware tricks](hardware-tricks.md), [assembler](assembler.md), [toolchain](toolchain.md),
[optimizations](optimizations.md) (ideas for later), [media](media.md) (tapes),
[rom](rom.md).

## Deliverables

| Name (working) | What | Written in | Runs on |
|---|---|---|---|
| `spectrum48` | ZX Spectrum 48K emulator with TCP debugger; other machines get programs of their own | Rust | host |
| `zdb` | Console for the debugger in a running emulator | Rust | host |
| `zasm` | Z80 assembler | Rust | host |
| `dzasm` | Disassembler for files, later | Rust | host |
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
| 3 | Assembler | Steps 1 to 3 of 5 **done**, with names in the debugger; relocated and self-modifying code are left, see [assembler](assembler.md) |
| 3a | Loading and saving through the ROM, with requests to the user, see [media](media.md) | **Done**; dialogs come later |
| 3a+ | `!command` in `zdb` and the console; files on the computer of `zdb`, or with `remote:` on that of the emulator | **Done** |
| 3b | Debugger with source lines, T-states between two stops, stepping by line and through macros | **Done**, being tested by the owner |
| 4 | VS Code extension: colors, screen viewer, building, debugger; needs 3b. See [vscode](vscode.md) | 4a to 4d **done**; 4e (commands in the debug console) and 4g (screen in a tab) are written, a test by the owner is not noted yet. 4f (memory, disassembly) and 4i (contents of tapes) come later, 4h (help while writing) was put off |
| 5 | ZC compiler; needs 3 and 3b. ZC source then also appears in VS Code | **In progress**: language designed, steps 1 to 8 of 11 done, from the lexer to Z80 code that a verifier checks. Of step 9, calls, routines of the ROM and the gaps up to strings are done (9a to 9c). ZC programs run from a tape, and `zdb` and VS Code debug them. Next: the table of places for variables (9d), then `asm` in all functions and `[interrupt]` (9e), the rest of sections (10) and the optimizer (11). See [zc_implementation](zc_implementation.md) |
| 5a | **Language server for ZC** in VS Code: going to definitions, types and values under the mouse, mistakes while writing. The parser has to give a tree for source that is partly wrong, too. See 4h in [vscode](vscode.md) | After step 5 of the ZC compiler (names and types), at a time that the owner chooses |
| 5b | Floating-point numbers: a discussion with the owner, then a plan for assembler, ZC and ROM | After 4 and 5 work with the original 48K ROM |
| 6 | Spectrum hardware: ULA, keyboard, tape, sound; display in a web browser | ULA, keyboard, web display and its keyboard **done**, games load through the ROM (3a). contention too. Sound and the tape signal are left; needed for phase 7. See [display](display.md) |
| 6b | **Front end:** typing, transport of the picture, status of the devices, sound in the browser, a local program or not (D324). See [front_end](front_end.md) | For later, after the ZC compiler |
| 7 | ROM kernel; needs 5 and 6. Of the sound, it only needs the WAV file | |
| 8 | Language design, on paper; any time | |
| 9 | Language implementation | |
| 10 | Release on real hardware | |

**Order set by the owner (2026-12-26):** first the VS Code debugger, then ZC, both with the original 48K ROM.
Only then floating point, and the ROM of our own.

**Changed by the owner (2026-12-31, D315):** before step 9d of ZC come [contention](contention.md), then [memory banks](memory_banks.md) with the 128, +2 and +3 and the ROMs of the
interfaces. Contention, the 128, +2 and +3, their addresses in the debugger and VS Code, and the ROM of Interface 1 are **built**. Only the memory and disassembly views in VS Code are still planned. Sound, Microdrives and disk drives wait.

Phase 8 is design only and should start early, alongside phases 1-5: what the
language needs decides what ZC must be good at.

## Phases

Current focus: phase 5 again, the ZC compiler. The hardware of D315 is built. ROM size is not a concern for now.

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
- Needs no ULA. Commands that count frames come with phase 6.
- The second version follows in steps, as the assembler and Spectrum hardware need it.
- **Exit:** a scripted session debugs a small program with no human input.

### 3. Assembler
- Five steps: core, structure, comfort, relocated code, self-modifying code. Details in [assembler](assembler.md).
- Emits binary, TAP file, listing, header and debug file; the debugger reads the symbols.
- **Exit:** every opcode encodes correctly against an independent reference;
  assemble, disassemble, reassemble is byte-identical.

### 3a. Loading and saving (done)
- Steps 1 and 2 of [media](media.md), with the original ROM. The debugger asks for a tape or a file name.
- **Exit:** a BASIC program is saved under the suggested name and loaded again; a game in two files asks for
  the second one.

### 3a+. Shell commands and files of `zdb` (done)
`!command` and the prefixes `local:` (default) and `remote:`; see "Files and shell" in [debugger](debugger.md).

### 3b. Debugger with source lines
Done, all in `zdb` and the console; details in "Source lines" in [debugger](debugger.md):
1. **Completion** with Tab: commands, subcommands and options, labels, local files.
2. **T-states** since the last stop, shown at every stop.
3. **Source lines:** each stop shows file, line and text; breakpoints at a line; a command that lists the source.
4. **Stepping by line**, into or over calls, and over a whole macro.
5. **Where a macro is used**, next to the line inside it, also for nested macros. The debug file has a new record for it.
6. **Frames:** `up`, `down`, `frame N`, and `stack` with the return addresses.
- **Exit:** the owner steps through an assembled program by source line in `zdb` and sees what each line costs in
  T-states.

### 4. VS Code
A full extension in TypeScript, see [vscode](vscode.md). Steps:
1. **4a:** extension, syntax highlighting, installing and updating.
2. **4b:** viewer for `.scr` files and tapes with screens.
3. **4c:** building, with errors in the editor.
4. **4d:** debugger basics: start and attach, breakpoints, stepping by line, registers, call stack.
5. **4e:** all commands of `zdb` in the debug console, T-states.
6. **4f:** memory, disassembly, stepping by instruction.
7. **4g:** the screen of the machine in a tab.
8. **4h:** help while writing, to discuss.
9. **4i:** viewer for the contents of TAP files. Not urgent, needs none of the others.

The dialogs for tapes in VS Code are done (D72), those in the browser come after ZC, see [media](media.md). ZC source needs no new functions, only the debug file of `zcc`.
- **Exit:** the owner steps through an assembled program in VS Code and sees source, registers,
  memory and T-states.

### 5. ZC compiler
The steps are in [zc_implementation](zc_implementation.md); steps 1 to 3 (lexer and parser) are done, and so are the
colors for `.zc` files, see [vscode](vscode.md). The syntax is in [zc-grammar](../../zc-grammar.md).
Plan the compiler as a library that a **language server** can use, too (wish of the owner), see step 4h in [vscode](vscode.md).
Includes local variables in the debugger, see "Local variables of ZC" in [debugger](debugger.md).
Built in slices, each one tested by running compiled code in the emulator:
1. `u8`/`u16`, globals, functions, `if`/`while`, inline asm.
2. Pointers, arrays, structs, `const` data in ROM.
3. Signed types, `switch`, multiply/divide helpers.
4. Optimizations, in files of their own: unused functions, registers, small replacements; size report.

Slices 1 to 3 have no optimizations at all; see "Compiler internals" in [toolchain](toolchain.md).
- **Exit:** the test suite passes, and a trial driver (print a string, scan the
  keyboard) written in ZC is acceptably close in size to hand-written assembly.
  The trial is a go/no-go check on the 16K budget before phase 7.

Tasks beside the steps of `zcc`:
- [x] `zasm` accepts `AF_` beside `AF'` (D132), and the extension colors both. `BC_`, `DE_` and `HL_` are only possible in lists of registers, as no instruction has them.
- [ ] **Discuss with the owner which features of the original ROM the library offers, and how** (wish of the owner, 2026-12-29; not urgent). `rom.zc` only has what the examples needed: text, numbers, `plot`, `beep`, keys, loading. Questions:
  how programs load and save files (the most important one for the owner, 2027-01-01), and whether tape, Microdrive and the disk of the +3 can look the same to them;
  which routines are worth it, one file or several by topic, plain `extern` declarations or functions that are easier to use, and which of them our own ROM should offer in the same way.

### 5b. Floating-point numbers
A discussion first; nothing is decided. No code and no notation in the assembler before that. Questions:
- Are they needed at all, or is fixed point enough? It is smaller and faster, but has a limited range.
- Which format? The 5 bytes of the original ROM, whose routines could then be used; 4 bytes like IEEE 754, as
  on the PC; or a format of our own that suits the Z80.
- Who calculates? The calculator of the original ROM (`RST 0x28`) for programs that run with it, a library
  linked to the program, or our ROM. What does each cost in bytes and T-states?
- Assembler: constants such as `3.14` in data. Calculations in expressions too, or only plain numbers?
- ZC: a type `float`, how it is passed and returned, and conversion from and to integers and text.
- The new language: which numbers does it have? This decides D13.
- Measured on 2026-12-27, one command of the calculator with full numbers on its stack, start and end included: `+` 2026 T, `*` 5565 T, `/` 7186 T, `SIN` 144581 T.
  Fetching a command takes only 211 T; the time goes into the 32 bits of the mantissa. A first multiplication for 4 bytes (mantissa of 24
  bits, written for speed, 170 bytes) needs 1560 T with loading and storing. It cuts off instead of rounding, and does not yet treat 0 and overflow.
- **Exit:** the owner has chosen, and the plans of assembler, ZC and ROM are updated.

**To do with the calculator of the original ROM.** Put off by the owner (2026-12-28) until a compiled program runs; then it is tested with the actual ROM.

- Run `library/z80/spectrum/basic48/float.zc` compiled, and compare all its functions with the expected numbers. Also with the same variable as argument and result, `x = x * y`. From reading the ROM, this is safe without `[careful]`: the calculator works on copies.
- Is it worth it to skip the command loop? A `[naked]` function could push both numbers and call the routine itself: addition `0x3014`, subtraction `0x300F`, multiplication `0x30CA`, division `0x31AF`, with `HL` and `DE` at the two copies, and
  correct `STKEND` afterwards. By the measurement above, this saves little: a command is fetched in 211 T, an addition takes 2026 T.
- These routines must never get the addresses of variables: they change both operands (`PREP-ADD`, `0x2F9B`) and write the result over the first. `[careful]` does not help, it only protects the place of the result.

### 6. Spectrum hardware
- ULA port, frame interrupt, border and keyboard (done); beeper.
- Contention (done), tape at pulse level, TAP files (done, through the ROM).
- To discuss, see "Speed" in [display](display.md): which device sets the pace, no waiting while a tape loads, and
  sound while the debugger has stopped the machine.
- Screen output as PNG files and live in a web browser, for any machine with a video device.
- **Exit:** the original 48K ROM, if supplied by the owner, boots, accepts typed
  BASIC, and saves and reloads a program by tape.

### 7. ROM kernel
- Reset, RAM test, interrupts, screen console, font, keyboard, line editor, tape,
  beeper, error handling.
- **Exit:** boots to a prompt in the emulator; edits a line; saves and loads a
  memory block by tape.

### 8. Language design (paper)
- Data types, syntax, editing model, error model, memory layout, bytecode.
- The language has to be very easy to compile to bytecode (owner). See "Easy to compile" in [rom_zest](rom_zest.md).
- **Exit:** a language reference plus about ten sample programs the owner likes.

### 9. Language implementation
Slices: expressions at the prompt; variables and control flow; stored programs and
editing; procedures; strings and arrays; graphics, sound and tape commands.
- **Exit:** all sample programs run; the image fits 16K.

### 10. Hardening and release
- Tests on a second, independent emulator, then real hardware.
- Profiling and size reduction; user manual.
- **Exit:** runs from EPROM or a ROM cartridge interface on a real 48K machine.

### Later: device status and sound
Wishes of the owner, 2026-12-31. For both there is only a draft, which the owner wants to review before anything is built.

- [Device status](device_status.md): the web page shows what the devices are doing, such as the visible banks.
- [Sound](sound.md): the speaker, then the sound chip of the 128.

### Later: `dzasm`, a disassembler for files
Agreed as an item for later (2026-12-26); nothing depends on it. A small program on top of
`zemu::disassembler`, which needs no running machine.
- Reads binary and TAP files, with a start address and names from a debug file.
- Tells code from data by following jumps and calls from known entry points. What is never reached
  becomes `byte` lines. Bytes behind a call, as after `RST 8`, need special handling.
- Writes source for `zasm`, with labels for the targets of jumps.
- Second step: the emulator records which addresses were executed, and `dzasm` uses this as entry points.
- **Exit:** the original ROM and a game, disassembled and assembled again, have the same bytes.

## Further machines and programs (optional)

Not needed for the ROM, so they never hold up the phases above. Each can be added at any
time after the phase given. Details in [emulator](emulator.md).

| Machine | After |
|---|---|
| CP/M with a terminal | Phase 3, because its BIOS needs our assembler |
| Spectrum 128K, +2, then +3 | Built, also in the debugger and in VS Code; Interface 1 and cartridges too, see [memory banks](memory_banks.md). For ROM code, paged memory is a matter for the ZC design (D22) |

## Unit tests

Tests for the emulator, assembler and compiler run from VS Code's Testing panel and from
the command line with the same results.

- Rust's built-in test framework, run with `cargo test`. The `rust-analyzer` extension
  shows the tests in the Testing panel.
- Each tool is a library plus a small `main`, so that tests can call the code directly.
- Long tests, such as ZEXALL, are marked `#[ignore]` and run only on request. They need
  an optimized build (`--release`) and then take about 15 seconds.
- ZC programs are tested by compiling them and running the result in the emulator library,
  without starting separate programs or using TCP.

## Main risks

| Risk | Response |
|---|---|
| Compiled code is too large for 16K | Trial at the end of phase 5; per-function size report on every build; hand-written asm where it pays; budget in [rom](rom.md) |
| Our assembler and emulator share the same mistake and agree with each other | External test suites, the original ROM as a test program |
| Emulator timing is wrong, so tape works only in emulation | Model contention and pulses; check against a second emulator and hardware |
| Further machines delay the ROM | They are optional and come after the 48K model |
| ZC grows into full C | A feature is added only when the ROM needs it |
| Language scope exceeds ROM | Decide number types early; ship slices in priority order |

## Proposed repository layout

    Cargo.toml            workspace
    crates/zemu/          CPU, bus, devices; the debugger
                          in `debug`; options, files and display in `host`
    crates/zedex/         what all programs share: command-line options, line
                          editing and history (`shell`), messages for VS Code
    crates/zdb/           the console for a running emulator
                          Z80 and Spectrum are in `target`, one program per model
                          in `src/bin`
    crates/zasm/          assembler; all about the Z80 is in `target/z80`
    crates/zcc/      ZC compiler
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
- Optional packages: a second Spectrum emulator (such as FUSE) for phase 10.
