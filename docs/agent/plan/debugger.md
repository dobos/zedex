# Debugger

Status: draft for discussion.

## Structure

    text console (TCP, script file) --+
                                      +--> debugger core --> machine --> CPU, devices
    VS Code (later) ------------------+

- The core offers operations such as "step" or "read memory" and returns data, not text.
- The text console turns commands into operations and results into text. VS Code later
  uses the same core through the Debug Adapter Protocol, the standard way to connect a
  debugger to it.
- Looking at the machine never changes it. Memory is read by a separate route with no side
  effects and no T-states.

## First version

| Group | Commands |
|---|---|
| Run | step one or N instructions, step over a call, run, run to address, run for N T-states or frames, pause, reset |
| Registers | show and set all registers, flags by name, interrupt mode and state, halted, T-state count |
| Memory | peek, poke, dump as hex and text, fill, load a binary image at an address, save a range to a file |
| Code | disassemble at an address or at PC |
| Stop | set, list and remove breakpoints; every stop reports its reason |
| History | list the last instructions executed |
| Devices | list devices, show and set their registers, dump their memory |
| Screen | write PNG |

One command per line, plain text, usable with `nc`. Replies end with a fixed marker so that
a program can parse them. It listens on `127.0.0.1` only, because there is no
authentication. One client at a time. A script file can hold the same commands.

## Devices take part

Each device can offer the debugger:

- **Registers**: name, size and value; some can be changed. Example: `ula.border`.
- **Memory areas**: name, size and contents, also when not visible to the CPU. Example:
  `interface1.rom`.
- **Events** to stop on, later. Example: a ROM swap or the start of a frame.

A device only describes these; the debugger does the display. New hardware therefore needs
no new debugger code. The functions exist from the first session, so that no device has to
be changed later.

## Second version

- Stop on memory read or write, on port access, and on conditions.
- Checks for ROM development: write to ROM, read of RAM never written, stack outside a
  given range.
- Call trace, key input, tape control, screen as text, snapshots.
- Symbols from our assembler.

## Later

- ZC source lines, variables and types.
- VS Code integration: breakpoints in the editor, stepping by source line.
- Execution profile and coverage by function.

What this asks of the assembler and compiler: a debug file that maps addresses to source
lines and names, with the type and location of each variable. Locals at fixed addresses
(D5) make them easy to show.
