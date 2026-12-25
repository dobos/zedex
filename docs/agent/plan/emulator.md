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
  allows. Running at real speed is a later topic.
- **Optional fixed delay.** For slowing down a run by eye, the emulator can sleep for a
  fixed time after each frame. It is off by default and does not affect results. The delay
  is not per T-state: one lasts 286 ns, far shorter than an operating system can sleep.
- **Scriptable.** Every debugger command works the same over TCP and from a script,
  so tests and interactive use share one interface.

## CPU core

- Each memory access, I/O access and internal delay reports its T-states to the
  machine. Contention can then be added in phase 4 without rewriting the core.
- Includes undocumented opcodes, flag bits 3 and 5, MEMPTR (WZ), the R register,
  the interrupt delay after `EI`, and IM 0/1/2.
- Has no knowledge of any particular machine.
- Opcodes are decoded into a named `Instruction`; only `cpu/instruction.rs` knows bit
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
the address that is on the bus. `tests/instructions.rs` compares both with independent data.

## Machines and devices

A machine is a CPU, a clock rate, and a list of devices on a shared bus. All hardware uses
the same device interface: ROM, RAM, ULA and tape as well as plug-in hardware added later.
A 48K Spectrum is only a particular list of devices.

### Choosing the hardware

A machine is built by a short piece of Rust that creates the devices and adds them in order
of priority. Changing the hardware means editing it and recompiling. Each machine is a
program of its own, such as `spectrum48`, with everything linked in.

### Crates

| Crate | Contents |
|---|---|
| `emulator` | CPU, bus, device interface, common devices, debugger core, the thread that runs a machine. Gets ROM images as bytes; never reads the command line or opens files |
| `terminal` | Command-line options, line editing, command history, Ctrl+C |
| `debug_console` | The program `zdb`, which knows no machine |
| `machine_driver` | What all machines share: run limits, debug modes, files, debugger commands, TCP |
| `spectrum` | Spectrum hardware, screen decoding, debugger tools, and one program per model in `src/bin` |

To add a machine, write a function that builds it and a `main` that passes its name, usage
text and run function to `machine_driver::run_program`. `RunMode` then supplies the run limits
and all debug modes. Another Spectrum goes into `spectrum`, other machines get their own crate.

Unit tests use the libraries directly and do not need the programs.

### The device interface

The interface is a Rust trait. Rust has no base classes, but a trait can supply default
behaviour, so a device only writes the functions it needs. See
[hardware-tricks](hardware-tricks.md) for the special cases it must allow.

| A device can | Used by, for example |
|---|---|
| Answer memory reads and writes in an address range | ROM, RAM |
| Cover part of another device's range, and switch this on and off while running | Plug-in ROMs |
| Answer port reads and writes, deciding from the full 16-bit address | ULA, joystick |
| See each instruction fetch, before and after it happens | Interface 1 |
| Request a maskable interrupt, hold it for a time, and supply a data byte | ULA frame interrupt |
| Request a non-maskable interrupt | Snapshot hardware |
| Take the bus and transfer data itself (DMA) | Disk interfaces, later |
| Delay the CPU during an access | ULA contention, later |
| Name the T-state at which it next needs attention | ULA, tape |
| Reset | All |
| Show its registers and memory to the debugger, without side effects | All |

### Bus rules

- **Memory:** if several devices cover an address, the one with the highest priority
  answers. Built-in ROM and RAM have the lowest. A lookup table keeps this fast; it is
  rebuilt only when a device switches its memory on or off.
- **Ports:** several devices may answer one port, because Spectrum hardware decodes only
  some address bits. All writes reach every device that matches. Reads are combined with
  AND; an unanswered read gives `FF`. This is a simplification of real bus conflicts.
- **Interrupts:** the maskable line is active while any device holds it. The CPU samples it
  at the end of an instruction, as the real one does.
- **Time:** the machine runs the CPU up to the nearest T-state named by any device, then
  calls that device. Devices are not called on every T-state.
- **Screen:** the ULA reads display memory through a separate read-only path that costs no
  CPU time.

### Check of the design: Interface 1 (Microdrive)

Not built now, but the interface must be able to support it. Its 8K ROM replaces the start
of the main ROM when an instruction is fetched from `0008` or `1708`, and is removed after
the fetch from `0700`. It also has its own ports. Both are covered by the table above.
A small invented plug-in ROM in the unit tests will prove this in the first session.

### Planned machines

| Machine | Adds | When |
|---|---|---|
| Test machine | Flat 64K RAM, minimal CP/M print call for ZEX | First session |
| Spectrum 16K | As the 48K, but nothing at `8000-FFFF` | With the 48K, only a smaller RAM |
| Spectrum 48K | ROM, RAM and ULA; then keyboard, tape, beeper | First session, then phase 4 |
| CP/M machine | 64K RAM, console port, disk images | After the assembler |
| Spectrum 128K, +2 | Memory paging, AY sound chip, slightly different timing | Later |
| Spectrum +2A, +3 | Further hardware | Put aside |

The ZX80, ZX81 and Spectrum Next are excluded.

- Code for one family of machines goes in a module of its own. `spectrum` holds the screen
  decoder and later the ULA; a CP/M machine gets its own module. Everything else in the
  library, including the CPU and the debugger core, is free of Spectrum details.
- Debugger addresses can carry an optional memory bank, for paged machines.

### CP/M machine

- Runs real CP/M 2.2 with a small BIOS of our own, written in Z80 assembly. This is also
  the first real program for our assembler.
- The BIOS uses simple invented ports for the console and for reading and writing disk
  sectors in image files. It does not copy a historical computer.
- The console is a byte stream on its own TCP port. The user's own terminal program
  does the display, so no terminal emulator has to be written at first. Programs that
  expect another terminal type may need translated control codes later.
- Benefit to the project: CP/M assemblers can run on it as an independent check of ours.
- To do: verify the licence of CP/M 2.2 before downloading it.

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

Tape is modelled as pulses on EAR and MIC, not by intercepting ROM routines. Our ROM
has its own tape code, and that code is what needs testing.

Not planned for the 48K model at first: floating bus, TZX, joystick, snow effect.

## Debugger

See [debugger](debugger.md).

## Screen output

### Now: PNG file

- A debugger command writes the screen to a named PNG file while the machine is paused.
- It decodes the video memory as it is at that moment: bitmap, attributes, bright, and
  the current flash phase. Reading it does not change the machine state.
- 256 x 192 pixels, with an option to add a border in the current border colour.
- Use the `png` library with a colour palette, giving files of a few KB.

### Later: real-time display tool

A separate program that connects to the emulator, probably over TCP on its own port, and
shows the screen live. It is not built now. To make room for it:

- **Decoding is separate from output.** One module turns video memory into an image of
  palette indexes. The PNG writer uses it now; the display tool uses it later.
- **End-of-frame hook.** The machine announces each finished frame. Frames can then be
  sent without changes to the CPU or ULA code.
- **Optional pacing.** A run mode limited to the real rate, about 50.08 frames per second.
  Off by default.
- **The viewer cannot affect the machine.** A slow viewer misses frames; the emulator does
  not wait for it. Runs stay deterministic.
- **Input as timed events.** Key presses go through one queue stamped with a T-state, no
  matter whether they come from a script, the debugger or a display tool.

Hardware acceleration: the emulator only produces a small picture of palette indexes, so any
graphics system can show it. For the display tool, the `wgpu` library is the first
candidate: it uses Vulkan on Linux and DirectX 12 or Vulkan on Windows. Its shaders could
also imitate a television tube. It belongs in a separate crate so that the emulator does not
depend on it.

Known limit: decoding memory once per frame misses effects made by changing attributes or
the border while the picture is being drawn. If needed, the ULA model can later record
the picture line by line behind the same interface.

## Testing

- ZEXDOC and ZEXALL on the test machine.
- Device interface: small invented devices for interrupts, ports and memory overlay.
- Our own small tests for interrupts, contention and timing, which ZEX does not cover.
- The original ROM as an integration test, if supplied.
