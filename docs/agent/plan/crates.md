# Crates: general and platform-specific parts

Asked for by the owner on 2026-12-30: keep the general part and the platform-specific part separate, but only where it is worth it (D303).
`zasm` is done. Everything under "Proposed" is **not decided**.

## Done: `zasm`

| Where | What |
|---|---|
| `target/z80/operand.rs`, `instruction.rs` | registers, conditions, machine code |
| `target/z80/timing.rs`, `effects.rs` | T-states; what each instruction reads and changes |
| `target/z80.rs` | reads an instruction and a `jump`; memory size, reach of `JR` |
| `target/z80/spectrum48.rs`, `spectrum48/tape.rs` | the character for `\n`; the tape with its BASIC loader |
| `target.rs` | the only door for the general part |
| `part.rs` | `Part`, `ValueKind`, `Jump`: what both sides exchange |

Left in the general part: words are written low byte first, addresses have 16 bits, and examples in messages name registers.

## Report: `zemu` and `machine_driver`

**The Spectrum** is separate already: its hardware, screen, tapes and BASIC are in the crate `spectrum`. Outside of it are only two places in
`machine_driver/src/debugging/variables.rs`, where `\n` is 13, and a comment.

**The Z80:**

| Part of `zemu` | Lines | |
|---|---|---|
| `cpu/` | 2563 | only Z80 |
| `disassembler.rs` | 559 | only Z80 |
| `debugger/register_access.rs` | 117 | only Z80 |
| `bus.rs` | 83 | only Z80: ports, interrupts, 4 T-states for a fetch |
| `machine.rs`, `flat_memory.rs`, rest of `debugger/` | 3091 | general, with a few Z80 places: the field `cpu`, `LDIR` in `step_over`, a `CALL` pushes 2 bytes |
| `device.rs`, `devices/`, `drive.rs`, `keyboard.rs`, `video.rs`, `runner.rs` | 776 | general, except for ports and interrupts of the Z80 in `Device` |

In `machine_driver`, five files of the debugger know registers: `views.rs` (groups for VS Code), `text.rs` (the lines of the console), `stack.rs`,
`evaluation.rs` (flags) and `variables.rs` (`IX` is the register for frames). The names of the registers are listed in four places.

## Proposed

1. **`zemu/src/target/z80`** for `cpu/`, `disassembler.rs`, `bus.rs` and `register_access.rs`, with a `target.rs` as door. Moving only.
2. **The Z80 places go there, too:** "is this a repeated instruction?", the register for frames, the list of registers with their groups, pairs and
   flags. `machine_driver` then shows what the list says.
3. **The crate `debug_console` becomes `zdb`,** as its program.
4. **`\n` in the debugger** together with `\n` in `zcc`, when `--platform` decides it.

**Not worth it:**

- **A trait for processors,** so that another one could be plugged in. `Machine`, `Debugger`, `Device` and all tools would need it, in the innermost loop, and all planned machines (Spectrum 128K, CP/M) have a Z80.
- **One table of instructions** for assembler, disassembler and emulator. They check each other; with a common table, a mistake in it would be found by nobody (see the risks in [roadmap](roadmap.md)).
- **A crate for the Z80,** used by `zasm`, `zcc` and `zemu`: they would share little more than the names of the registers.
- **Splitting `spectrum`** into hardware and original ROM: `tape/profile.rs` has the addresses of the ROM already. When there is a ROM of our own, it gets a second profile.
- `terminal`, `web_display` and `debug_protocol` have nothing about the Z80 or the Spectrum.
