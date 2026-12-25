# First session: boot the 48K ROM

Status: goal reached on 2026-12-25. The basic ULA was moved to phase 4, because the owner
prefers to do the debugger first.

| Step | State |
|---|---|
| Workspace, style checks, tests | Done |
| CPU | Done. ZEXDOC and ZEXALL pass completely, as do 16040 single-instruction cases that also check the timing and the bus address in every T-state |
| Device interface, ROM, RAM, runner thread | Done. Tested with an invented timer, plug-in ROM and port devices |
| Driver, PNG, copyright screen | Done, with only ROM and RAM plugged in |
| Basic ULA: border, frame interrupt | Moved to phase 4 |

## Goal

Run Z80 machine code without memory paging. The original 48K ROM boots, and the copyright
screen is written to a PNG file.

## Included

1. Cargo workspace, `rustfmt` settings, style-check scripts, VS Code test setup.
2. The CPU: all instructions, flags and T-state counts, interrupts.
3. The device interface described in [emulator](emulator.md), including the functions that
   show a device's registers and memory to a debugger.
4. Devices: ROM, RAM, and a basic ULA with border, frame interrupt and a keyboard with no
   key pressed.
5. Screen decoding and the PNG file.
6. The driver, a command-line program: choose a machine, load a ROM, run for a number of
   frames, write the PNG.
7. A flat 64K test machine that runs ZEXDOC and ZEXALL.

## Not included

TCP debugger, tape, beeper, key input, contention, memory paging, plug-in hardware,
running at real speed.

## Done when

- Unit tests pass in VS Code and with `cargo test`.
- ZEXDOC passes. ZEXALL is run and any remaining differences are listed.
- The PNG shows the copyright message, and a test compares the screen with the expected
  picture.

## Order

The CPU is tested with unit tests and ZEXDOC before the ROM is tried. A CPU fault is much
easier to find there than in a ROM that fails to start.
