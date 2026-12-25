# Overview

## Goal

Develop a new ROM for the ZX Spectrum that contains an interpreted language of our own
design. The ROM must:

- fit into 16K and be able to use the 48K RAM;
- be compatible with the ZX Spectrum hardware: keyboard, display, tape interface and ULA.

All tools needed to build and test it are developed in this project.

## Parts, in order of work

1. **Z80 emulator**, written in Rust. It has debugging capabilities and is controlled
   through a command-line interface on a TCP port. The screen can be saved as a PNG file. A
   live display in a web browser follows, for any machine with video hardware, and later
   perhaps a hardware-accelerated window. The ZX Spectrum 48K comes first. The design allows for other
   Z80 machines, such as a CP/M machine with a terminal instead of a display, and for
   plug-in hardware.
2. **Assembler and cross compiler**, written in Rust and run on the host. The compiler
   translates ZC, a simplified C with easy inline assembly, to Z80 machine code.
3. **The ROM**, written in ZC and Z80 assembly and built with our own tools: hardware
   drivers first, then the interpreted language.

The current work is the emulator. The ROM and its size are not a concern yet.

## Working method

- Plans, notes and documentation are kept in `docs/agent`.
- The owner makes all changes to git.
- No code is generated until the owner allows it.

See [roadmap](roadmap.md) for the phases, [decisions](decisions.md) for open and settled
questions, and [agent-instruction](../agent-instruction.md) for the full rules.
