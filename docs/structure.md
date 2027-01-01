# Rust library structure

Version 7, 2026-12-31. Decided by the owner: `machine_driver` and `web_display` go into `zemu`, with the name `host`.
Proposed by the owner: `shell`, `vscode` and what is shared about platforms go below `zedex`. Agreed on 2026-12-31 and built in five steps:

1. `shell` and `vscode` into `zedex`. **Built.**
2. `machine_driver` and `web_display` into `zemu`, as `host` and `debug`, and the integration tests of `zemu`. **Built.**
3. `spectrum` into `zemu/src/target/platform`, the CPU into `target/cpu`, the devices into `device`, and the new rule in `check_style.py`. **Built.**
4. The format of tapes, `\n` and the characters after `\` into `zedex`. **Built.**
5. The integration tests of `zasm`, `zcc` and `zdb` into `tests/integration`. **Built.**

New in version 7: the 48K is called `spectrum48` everywhere, and the integration tests mirror `src`, too (see [Tests](#tests)).

## Crates

`A <-- B` means that B uses A:

    zedex  <--  zasm  <--  zcc
    zedex  <--  zemu
    zedex  <--  zdb

| Crate | What |
|---|---|
| `zemu` | the emulator with its debugger, and the CPUs and platforms that it emulates |
| `zasm`, `zcc` | assembler and compiler; what they do for a CPU stays in their own `target/z80` |
| `zdb` | the command-line interface for the debugger. It knows only `zedex` |
| `zedex` | what the programs share: `shell`, `vscode`, facts about platforms |

`spectrum`, `machine_driver` and `web_display` disappear.

## `zemu`

There are two sides: the **target** is the computer that is emulated, the **host** is the PC on which the emulator runs. Everything else is general.

    ./zemu/src/bin/spectrum16.rs, spectrum48.rs, spectrum128.rs, spectrum_plus2.rs,
    ./zemu/src/bin/spectrum_plus3.rs
                                                 the programs: they only name their model
    ./zemu/src/machine.rs, runner.rs
    ./zemu/src/memory.rs                         all ROMs and RAMs, and which of them the CPU sees
    ./zemu/src/memory/layout.rs                  which memory is behind each address, also at an earlier time

    ./zemu/src/device.rs                         what every device can do
    ./zemu/src/device/drive.rs                   generic for tape, microdrive, floppy disk
    ./zemu/src/device/video.rs, keyboard.rs
    ./zemu/src/device/contention.rs              how long a device makes the CPU wait

    ./zemu/src/debug/                            breakpoints, steps, calls, symbols, registers.rs;
                                                 stack.rs and text.rs, for console and editor
    ./zemu/src/debug/places.rs                   addresses with a memory bank, and conditions
    ./zemu/src/debug/console/                    commands and their texts
    ./zemu/src/debug/editor/                     what VS Code sees

    ./zemu/src/host/                             now machine_driver, without its debugger
    ./zemu/src/host/running.rs, speed.rs         the options themselves are in zedex::shell
    ./zemu/src/host/files.rs, client.rs          files on this PC and behind zdb
    ./zemu/src/host/pictures.rs                  PNG
    ./zemu/src/host/display.rs, display/web.rs   now web_display

    ./zemu/src/target/cpu/z80/                   arithmetic.rs, bus.rs, disassembler.rs, register_list.rs, ...
    ./zemu/src/target/platform/spectrum/
        model.rs                                 what the program has to know about a model
        model/spectrum48.rs                      builds the 16K and the 48K
        model/spectrum128.rs                     builds the 128 and the +2, and all boards with banks
        model/spectrum_plus3.rs                  the numbers of the +3 without its disk drive, which is a +2A
        program.rs                               options, tape and pictures, for the programs of all models
        keyboard.rs, screen.rs, screenshot.rs
        device/ula.rs                            picture, keyboard, border, and when the CPU has to wait
        device/paging.rs                         the ports that switch the banks (D319)
        device/sound.rs                          later: the AY chip
        device/tape.rs, tape/drive.rs, tool.rs
        device/tape/profile.rs                   what the drive asks any ROM
        rom/basic48.rs                           the answers of the original 48K ROM: its addresses
        rom/basic48/basic.rs, keywords.rs
        extension/interface1.rs                  its ROM; later Microdrives and the serial port
        extension/interface2.rs                  later: two joysticks; its cartridges work already

**Names:** `spectrum` is what all models share, `spectrum48` is the board of the 48K, which the 16K has, too. The programs `bin/spectrum16.rs` and
`bin/spectrum48.rs` start the two models of `model/spectrum48.rs`. See [larger models](#larger-models-and-interfaces) for the rule.

**Why one crate:** the machine needs the CPU, and the Spectrum needs the machine. Between crates, Rust refuses such a circle; inside of one crate, it is allowed.
So the program can be in `zemu/src/bin`, too.

**The price:** today, `machine_driver` cannot use anything of `spectrum`, because it is another crate and not in its `Cargo.toml`. In one crate, a line such as
`use crate::target::platform::spectrum::screen` in `debug/console` would compile, although this code is for all machines. So there is a rule: outside of
`target` and `bin`, nothing names `target::platform`. `scripts/check_style.py` checks it. The processors and `target.rs` may not name one either.

### Larger models and interfaces

The 128, the +2, the +3 and the ROMs of the interfaces 1 and 2 are built (D309, D310). This section says where things go, and [memory banks](agent/plan/memory_banks.md) has the steps.

**The rule:** three things change independently, so each has its own directory.

| | Directory | Examples |
|---|---|---|
| The board: memory, clock, ports | `model` | 48K, 128, +3 |
| The ROM: addresses, BASIC | `rom` | `basic48`, later ours |
| What is plugged in | `extension` | Interface 1, Interface 2 |

- Models with the same board share a file. What all models use must not name one of them.
- `basic48` is not part of a model: the larger ones have the BASIC of the 48K as their last ROM, number 1 of 0 and 1, or 3 of 0 to 3.
- **Interface 1** has 8K of ROM. It appears when the CPU fetches an instruction from `0008` or `1708`, and disappears after the fetch from `0700`.
- **Interface 2** has no ROM of its own. Its cartridge replaces the built-in ROM. It is one way to run our ROM on a real 48K.
- Both are options of the models that they fit: `--interface1 FILE` and `--cartridge FILE`. **Built** for 16K and 48K. A cartridge needs no file of its own yet: the model
  only gives the ROM another name.

**With memory banks:**

- The machine has all banks, `device/paging.rs` switches them, and the ULA draws from bank 5 or 7 (D319).
- The tape drive works only while the ROM with its routines is visible. Breakpoints and names know the memory, too, see [memory banks](agent/plan/memory_banks.md#how-it-works).
- `--rom` takes one file with all ROMs, or one file for each.
- The tape routines and the loop that waits for a key are at the same addresses in the last ROM of the larger models (checked).

**Open:**

- How does a ZC program choose both its board and its ROM? The directories of `library` are one path. The proposal is `library/z80/spectrum` for the hardware
  and `library/z80/spectrum/basic48` for the ROM; it is on the list of names to review.

## `zasm` and `zcc`

    ./zasm/src/target/z80, ./zcc/src/target/z80        stay

- Out of `zasm`: the format of tapes, and the character for `\n`. What turns an assembled program into a tape stays, because it needs the program and has messages of the assembler. It calls `zedex`, so `zasm` needs nothing of `zemu`.
- Out of `zcc`: only the character for `\n`.

## `zedex`: what the programs share

A file goes here if more than one program uses it **and** it needs none of the other crates. `vscode` is an exception: only `zemu` uses it
until there is a language server.

    ./zedex/src/shell/                 options, line editing, file transfer; used by all four programs
    ./zedex/src/vscode/debug/          messages of the debug protocol; used by zemu
    ./zedex/src/platform/spectrum/tape.rs             blocks, headers, checksums; used by zasm and zemu
    ./zedex/src/platform/spectrum/rom.rs              the character for \n; used by zasm, zcc and zemu
    ./zedex/src/text.rs                what \n, \" and \x41 mean; used by zasm, zcc and the debugger

- **One crate with modules,** so the code says `zedex::shell::...` and `zedex::vscode::debug::...`. A directory `zedex` with two crates in it would only look like a namespace.
- `shell` and `vscode` are no names of crates any more, so nothing can collide with them, and no prefix such as `zedex_shell` is needed.
- **Not here: the ULA, the keyboard, the screen, the tape drive and the commands.** They need the machine, the devices and the debugger of `zemu`. If those came along, `zedex` would be the emulator, and `zasm` and `zcc` would depend on it again. Only `zemu` uses them, so there is nothing to share.
- **Not here either: the keywords.** They would fit, but only the command `basic` uses them. They can move when `zasm` or `zcc` needs them.
- **Perhaps later:** the format of debug files. `zasm` writes them and `zemu` reads them, and each has its own code for the format.
- **The rule:** `zedex` uses none of the other crates, because all of them use it. A language server needs `zcc`, so only its messages can go to `zedex/vscode`, and the server itself goes on top of `zcc`.
- **The price:** `zdb`, `zasm` and `zcc` also get the library for JSON, which only `vscode` needs. One effect in the tests of `zcc`: Rust no longer knows the type of `[]` in `assert_eq!(numbers, [])`, so it is written as `NO_NUMBERS`.

`zemu`, `zasm`, `zcc` and `zdb` stay crates of their own. Their names are distinctive enough for other projects. One crate for everything was tried and works,
but then `zdb` could use the emulator by mistake, and a release build takes 10.3 s after each change instead of 2.4 to 7.7 s.

## Tests

All tests have the directories of `src`:

    ./zemu/src/debug/console/commands.rs                      the code
    ./zemu/tests/unit/debug/console/test_commands.rs          its unit tests, as today

    ./zemu/src/debug/lines.rs                                 the code
    ./zemu/tests/integration/debug/lines.rs                   its integration tests
    ./zemu/tests/integration/main.rs                          the list of the files

- **Unit tests** keep their rule. They only move together with the code.
- **Integration tests** are where the module is that they test, and have its name. If a test is about a whole directory, it is in this directory and named after its topic: `target/cpu/z80/exercisers.rs`.
- **Tests of a whole program** have no place in `src` to mirror. They are at the top of `tests/integration`: `comfort`, `programs` and `structure` in `zasm`; `arithmetic`, `library`, `random`, `spectrum` and `strings` in `zcc`; `zdb` in `zdb`.
- **`boot.rs` is split,** because it tests two modules: starting the machine goes to `spectrum48.rs`, typing and the command `basic` to `rom/basic48/basic.rs`.
- **Tests may name a platform.** `debug/console.rs` and `debug/editor.rs` test general code, but on a real 48K. The rule about `target::platform` is only for `src`.

**How Cargo finds them:** it only looks at files directly in `tests`, and at a `main.rs` one directory below. So each crate gets one `main.rs`, which lists the others:

    mod debug;                  // debug.rs has tests itself, and names lines, console, ...
    mod host {                  // host has no tests itself
        mod display;
    }

- All integration tests of a crate become one program, so Cargo links 1 instead of 7 in `zasm`, for example.
- `cargo test -p zemu debug::lines` runs the unit tests and the integration tests of this module.
- Two commands change: `cargo test --release -p zemu exercisers -- --ignored` and `cargo test -p zcc random::`.
- **The price:** Rust silently leaves out a file that nobody lists. `scripts/check_style.py` finds this for unit tests and for integration tests, also for their directories.

## Answers

### 1. What can the Spectrum models share?

Almost everything. A 16K Spectrum is a 48K one with less memory.

| | 48K | 128K, +2 | +2A, +3 |
|---|---|---|---|
| **Tape files** | TAP | same | same |
| **Tape routines in the ROM** | known addresses | the same addresses, in ROM 1 | the same addresses, in ROM 3 |
| **Keyboard** | 40 keys | same matrix; optional keypad | same matrix |
| **Keywords** | one key for each word | same words, plus `SPECTRUM` and `PLAY` (163, 164); typed letter by letter in the 128 editor | same as 128K; the words for disks, such as `FORMAT`, are in the 48K already |
| **Screen** | 6912 bytes at `4000` | same layout; a second one in bank 7 | same |
| **Time of a frame** | 69,888 T-states | 70,908 | 70,908 |
| **Memory** | fixed | banks, port `7FFD` | also port `1FFD` |
| **ROMs** | 1 | 2: editor, 48K BASIC | 4: editor, syntax, +3DOS, 48K BASIC |
| **Sound** | beeper | also the AY chip | same as 128K |

- **Shared as they are:** the format of tapes, `keyboard.rs`, `screen.rs`, and the tape drive, which looks whether it knows the ROM before it does anything.
- **Shared with other numbers:** the ULA, which gets the time of a frame and of a line from the model.
- **Shared with an addition:** the keywords. How they are typed is different: the command `basic` presses keys in 48K mode, and would have to spell the words in the 128 editor.
- **New for the 128K:** paging, the second screen, the AY chip. Since D319, the ULA has no memory of its own.

### 2. What do the compiler and the assembler share?

**Already shared:** `zcc` writes assembly and calls `zasm` as a library. Labels, sections, `JR` or `JP`, sizes, listing, tape and debug file exist only once, in `zasm`.
The table of what each instruction reads and changes (`effects.rs`) is also in `zasm`, and `zcc` uses it for its registers.

**Twice today, and easy to share:**

| What | Where | Proposal |
|---|---|---|
| Characters after a `\` | both `lexer.rs`, and `variables.rs` of the debugger | `zedex/text.rs` |
| Text for a character that is not allowed | both `lexer.rs` | the same |
| The character for `\n` | both, also in the debugger and in `basic.rs` | `zedex/platform`. The debugger is general and must not name it: it asks the `Machine`, which gets it from `model/spectrum48.rs` |

**Looks alike, but should stay apart:**

- *Lexer, parser, expressions:* two different languages. ZC has types, assembly has none.
- *Messages:* each has its own numbers. `zcc` also has levels and pragmas.
- *Instructions:* `zasm` turns text into bytes, the emulator executes bytes, the disassembler turns bytes into text. They check each other in the tests; with one common table, nobody would find a mistake in it.

So the compiler and the assembler need no crate of their own for this; `zedex` is enough.

## Decided

The structure is D306 and the place of the integration tests is D307 in [decisions](agent/plan/decisions.md).
