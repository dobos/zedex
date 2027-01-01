# Emulator

Status: draft for discussion.

Written in Rust. Libraries beyond the standard library are kept to a minimum.

## Principles

- **Deterministic.** Time is counted in T-states, never host time. The same inputs
  give the same run, so a failure can always be replayed.
- **Portable later.** Linux first. The Rust standard library covers sockets and files
  on Windows too; anything else host-specific stays in one place.
- **Virtual time only.** Everything, interrupts included, happens at a T-state taken from
  the hardware documentation, never at a host time. The program runs as fast as the host
  allows, except with a live display, where it waits after each frame.
- **Optional fixed delay.** For slowing down a run by eye, the emulator can sleep for a
  fixed time after each frame. It is off by default and does not affect results. The delay
  is not per T-state: one lasts 286 ns, far shorter than an operating system can sleep.
- **Scriptable.** Every debugger command works the same over TCP and from a script,
  so tests and interactive use share one interface.

## CPU core

- Each memory access, I/O access and internal delay reports its T-states to the
  machine. Contention can then be added in phase 6 without rewriting the core.
- Includes undocumented opcodes, flag bits 3 and 5, MEMPTR (WZ), the R register,
  the interrupt delay after `EI`, and IM 0/1/2.
- Has no knowledge of any particular machine.
- Opcodes are decoded into a named `Instruction`; only `target/z80/cpu/instruction.rs` knows bit
  patterns. The decoder fills lookup tables at compile time. Decoding at run time instead
  made the CPU about 40% slower.

## How time is counted

The CPU keeps no time and there is no table of cycles per instruction. The bus adds the
documented cost of each access to the clock of the machine:

| Bus function | T-states |
|---|---|
| `fetch_opcode` | 4 |
| `read_memory`, `write_memory` | 3 |
| `read_port`, `write_port` | 4 |
| `acknowledge_interrupt` | 6 |
| `wait(address, n)` | n, while the CPU works internally |

`INC (HL)`, for example: fetch 4, read 3, wait 1, write 3, together 11. Conditional and
repeated instructions get the right time without special cases. The time of each access within
an instruction is known too, which the ULA needs for contention; that is also why `wait` gets
the address that is on the bus. `crates/zemu/tests/integration/target/cpu/z80/instructions.rs` compares both with independent data.

## Machines and devices

A machine is a CPU, a clock rate, its memories, and a list of devices on a shared bus. ROM and RAM are not
devices: the machine owns them, so that the CPU, the ULA and the debugger can all read them (D319). All other hardware uses
the same device interface, ULA and tape as well as plug-in hardware added later.
A 48K Spectrum is only a particular list of memories and devices.

### Choosing the hardware

A machine is built by a short piece of Rust that creates the devices and adds them in order
of priority. Changing the hardware means editing it and recompiling. Each machine is a
program of its own, such as `spectrum48`, with everything linked in.

### Crates

| Crate | Contents |
|---|---|
| `zemu` | CPU, bus, device interface, common devices, the thread that runs a machine; gets ROM images as bytes |
| `zemu`, module `target` | What is emulated: `target/cpu/z80`, and in `target/platform/spectrum` the hardware, screen, tapes, original ROM and debugger tools of the Spectrum. Only the programs in `src/bin`, one for each model, may name a platform; `check_style.py` checks this |
| `zemu`, module `debug` | The debugger: core, console, and what VS Code sees |
| `zemu`, module `host` | What all machines share on the PC: run limits, speed, files, pictures, live display in a browser. Only this module opens files and reads the command line |
| `zedex` | What all programs share: `shell` (command-line options, line editing, command history, Ctrl+C) and `vscode` (messages of the debug protocol) |
| `zdb` | The program `zdb`, which knows no machine |

To add a machine, write a function that builds it and a `main` that passes its name, usage
text and run function to `zemu::host::run_program`. `RunSettings` then supplies the run limits
and all debug modes. Another Spectrum goes into `target/platform/spectrum`, other machines get a directory next to it.

Unit tests use the libraries directly and do not need the programs.

### The device interface

The interface is a Rust trait. Rust has no base classes, but a trait can supply default
behavior, so a device only writes the functions it needs. See
[hardware-tricks](hardware-tricks.md) for the special cases it must allow.

| A device can | Used by, for example |
|---|---|
| Make a memory visible at some addresses, and switch this on and off while running | Memory banks, plug-in ROMs |
| Read a memory without the CPU | ULA, for the picture |
| Answer single memory addresses itself, as registers | None on the Spectrum |
| Answer port reads and writes, deciding from the full 16-bit address | ULA, joystick |
| See each instruction fetch, before and after it happens | Interface 1 |
| Request a maskable interrupt, hold it for a time, and supply a data byte | ULA frame interrupt |
| Request a non-maskable interrupt | Snapshot hardware |
| Take the bus and transfer data itself (DMA) | Disk interfaces, later |
| Delay the CPU during an access | ULA [contention](contention.md); built for 16K, 48K, 128 and +2 |
| Name the T-state at which it next needs attention | ULA, tape |
| Reset | All |
| Show its registers to the debugger, without side effects | All |

### Bus rules

- **Memory:** a memory has a fixed place, or a device makes it visible. A later device covers
  an earlier one, and all devices cover the fixed places. A lookup table with one entry for each 256 bytes
  keeps this fast (`memory.rs`); it is rebuilt only when a device switches something.
- **Ports:** several devices may answer one port, because Spectrum hardware decodes only
  some address bits. All writes reach every device that matches. Reads are combined with
  AND; an unanswered read gives `FF`. This is a simplification of real bus conflicts.
- **Interrupts:** the maskable line is active while any device holds it. The CPU samples it
  at the end of an instruction, as the real one does.
- **Time:** the machine runs the CPU up to the nearest T-state named by any device, then
  calls that device. Devices are not called on every T-state.
- **Screen:** a video device has the handle of the memory it displays. It reads it directly, no matter what
  the CPU sees, and this costs no CPU time.

### Check of the design: Interface 1 (Microdrive)

Not built now, but the interface must be able to support it. Its 8K ROM replaces the start
of the main ROM when an instruction is fetched from `0008` or `1708`, and is removed after
the fetch from `0700`. It also has its own ports. Both are covered by the table above.
A small invented plug-in ROM in the unit tests will prove this in the first session.

### Planned machines

| Machine | Adds | When |
|---|---|---|
| Test machine | Flat 64K RAM, minimal CP/M print call for ZEX | First session |
| Spectrum 16K | As the 48K, but nothing at `8000-FFFF` | Built (`spectrum16`) |
| Spectrum 48K | ROM, RAM and ULA; then keyboard, tape, beeper | First session, then phase 6 |
| CP/M machine | 64K RAM, console port, disk images | After the assembler |
| Interface 1, Interface 2 | ROMs that cover the built-in one; see [structure](../../structure.md#larger-models-and-interfaces) | ROM of Interface 1 and cartridges built for 16K and 48K |
| Spectrum 128K, +2 | Memory paging, slightly different timing; the AY sound chip later | Built without sound (`spectrum128`, `spectrum_plus2`) |
| Spectrum +3, +2A | More paging, the disk drive of the +3 | Built without sound and disk drive (`spectrum_plus3`) |

The ZX80, ZX81 and Spectrum Next are excluded.

- Code for one family of machines goes in a module of its own. `target/platform/spectrum` holds
  the screen decoder and the ULA; a CP/M machine gets a directory next to it. Everything else in `zemu`, including the CPU and the debugger core, is free of Spectrum details.
- Debugger addresses can carry an optional memory bank, for paged machines. Built, see [memory banks](memory_banks.md#addresses-and-breakpoints).

### CP/M machine

- Runs real CP/M 2.2 with a small BIOS of our own, written in Z80 assembly. This is also
  the first real program for our assembler.
- The BIOS uses simple invented ports for the console and for reading and writing disk
  sectors in image files. It does not copy a historical computer.
- The console is a UART whose bytes go to a TCP port. The user's own terminal program
  does the display, so no terminal emulator has to be written at first. Programs that
  expect another terminal type may need translated control codes later.
- Benefit to the project: CP/M assemblers can run on it as an independent check of ours.
- To do: verify the license of CP/M 2.2 before downloading it.

## Spectrum 48K hardware

| Item | Value |
|---|---|
| ROM / RAM | `0000-3FFF` / `4000-FFFF` |
| Bitmap / attributes | `4000`, 6144 bytes / `5800`, 768 bytes |
| Contended RAM | `4000-7FFF` |
| Clock, frame | 3.5 MHz; 69888 T-states (312 lines of 224) |
| Interrupt | once per frame, held for about 32 T-states |
| ULA port | any port with A0 = 0 |
| ULA write | bits 0-2 border, bit 3 MIC, bit 4 speaker |
| ULA read | bits 0-4 keyboard half-row (selected by A8-A15), bit 6 EAR |

All devices run on the CPU's T-state counter. The tape player computes the EAR level
for the current T-state whenever the port is read, so tape loading works at any host
speed and needs no adjustment.

Tape is modeled as pulses on EAR and MIC, not by intercepting ROM routines. Our ROM
has its own tape code, and that code is what needs testing. This is not built yet.

Until then, and later as the faster way, a drive does the work of the tape routines of the ROM: see [media](media.md).
Games with their own loader need the pulses, or snapshot files (`.z80`, `.sna`), which are not planned yet.

Not planned for the 48K model at first: floating bus, TZX, joystick, snow effect.

## Debugger

See [debugger](debugger.md).

## Screen output

### Now: PNG file

- A debugger command writes the screen to a named PNG file while the machine is paused.
- It decodes the video memory as it is at that moment: bitmap, attributes, bright, and
  the current flash phase. Reading it does not change the machine state.
- Two commands, with and without border; see [display](display.md).
- Use the `png` library with a color palette, giving files of a few KB.

### Live display

See [display](display.md).

## Testing

- ZEXDOC and ZEXALL on the test machine.
- Device interface: small invented devices for interrupts, ports and memory overlay.
- Our own small tests for interrupts, contention and timing, which ZEX does not cover.
- The original ROM as an integration test, if supplied.
