# Crates: general and platform-specific parts

Asked for by the owner on 2026-12-30: keep the general part and the platform-specific part separate, but only where it is worth it (D303).
`zasm`, `zemu`, the debugger and `zdb` are done (D303, D304).

## Done: `zasm`

| Where | What |
|---|---|
| `target/z80/operand.rs`, `instruction.rs` | registers, conditions, machine code |
| `target/z80/timing.rs`, `effects.rs` | T-states; what each instruction reads and changes |
| `target/z80.rs` | reads an instruction and a `jump`; memory size, reach of `JR` |
| `target/spectrum.rs` | the tape with its BASIC loader. The format of tapes and the character for `\n` are in `zedex/src/platform/spectrum` |
| `target.rs` | the only door for the general part |
| `part.rs` | `Part`, `ValueKind`, `Jump`: what both sides exchange |

Left in the general part: words are written low byte first, addresses have 16 bits, and examples in messages name registers.

## Done: `zemu`

The emulator is for the Z80 only: a `Machine` has a `Cpu`, which is a Z80. The debugger is general as far as possible (D304).

| Where | What |
|---|---|
| `zemu/src/target/cpu/z80.rs`, `z80/` | the processor and its bus |
| `zemu/src/target/cpu/z80/disassembler.rs` | the disassembler |
| `zemu/src/target/cpu/z80/register_list.rs` | the only list of registers; their groups in VS Code, their lines in the console, the flags; which ones point to the stack; the names `Z80` and `T-states` |
| `zemu/src/target/cpu/z80/conventions.rs` | how programs call an address in a register, and where a compiled function has its variables |
| `zemu/src/target.rs` | the only door for the general part |
| `zemu/src/debug/registers.rs` | `Register`, `RegisterKind`, `Flag`, `RegisterGroup`: what both sides exchange |

**How it works:** each register has one row with its name, its kind, and how to get and set it:

    build("a", Character, |it| it.a.into(), |it, new| it.a = new as u8),
    build("im", Setting(2), ...),

The kind decides how the register is shown and what it can hold. `Character` gives `0x41 (65) 'A'`, `Setting(2)` only `1`, and not more than 2;
`Flags` and `Pair` can be unfolded. The debugger goes through the list and names no register. A new register is one more row, and its
name in a group.

**Left in the general part** (the last two are on the to-do list in [zc_implementation](zc_implementation.md)):

- `registers.pc` and `registers.sp` in `zemu/src/debug`: every processor has them, and the emulator stays Z80 only.
- Addresses have 16 bits, words have the low byte first, and the stack grows down.
- `T-states` in two help texts, `cycles` and `--cycles`.

**The Spectrum** is in `zemu/src/target/platform/spectrum`: hardware, screen, tapes and BASIC.

## The place of `spectrum` and of the shared parts

Decided on 2026-12-31 (D306), in [structure](../../structure.md): `spectrum` is in `zemu/src/target/platform` (**built**), and what several programs need
is in `zedex`: the format of tapes, the character for `\n`, and how characters in quotes are written (`text.rs`, **built**). This replaces the opinion below that splitting `spectrum` is not worth it.

**Not worth it:**

- **A trait for processors,** so that another one could be plugged in. `Machine`, `Debugger`, `Device` and all tools would need it, in the innermost loop, and all planned machines (Spectrum 128K, CP/M) have a Z80.
- **One table of instructions** for assembler, disassembler and emulator. They check each other; with a common table, a mistake in it would be found by nobody (see the risks in [roadmap](roadmap.md)).
- **A crate for the Z80,** used by `zasm`, `zcc` and `zemu`: they would share little more than the names of the registers.
- **Splitting `spectrum`** into hardware and original ROM: `tape/profile.rs` has the addresses of the ROM already. When there is a ROM of our own, it gets a second profile.
- `zedex` and `zemu/src/host` have nothing about the Z80 or the Spectrum.
