# Optimizations: ideas for later

Status: a list of candidates, collected on request of the owner. Nothing here is decided or scheduled.

T are T-states. See [z80.md](../../z80.md) for the instructions.

## Who does it

There is no linker: all sources are compiled and assembled together. So the work is divided between:

- **ZC compiler:** everything that changes instructions. It sees the whole program, as an optimizing
  linker would.
- **Assembler:** only what is asked for in the source, such as `jump`. Hand-written code stays exactly as
  written.

The Z80 has no cache, no pipeline and no prediction. The time of a piece of code is simply the sum of
its T-states, apart from contention in `4000-7FFF` on the Spectrum. So every change can be judged exactly.
The hard part is another one: few registers, each with its own abilities.

**Not on finished machine code.** There, code and data look the same, addresses are already fixed, and
nobody knows which registers or flags are still needed, or which loop is slow on purpose for its timing.
The compiler knows all this, so it works on instructions with labels, before they become bytes.

For hand-written code, the assembler could give **hints** without changing anything (`--hints`), such as
"`CALL` and `RET` could be `JP`". Not decided.

Because times are exact, a program on the PC could also search all short instruction sequences for the
fastest one that does the same, and check it in our emulator. Its results would become fixed rules of
the compiler.

## Levels

Names as in other compilers; a proposal.

| Option | Goal | For |
|---|---|---|
| `-O0` | none, easy to follow in the debugger | debugging |
| `-Os` | small code | the ROM |
| `-O2` | fast code, without techniques that need RAM | programs |
| `-O3` | also code that is larger or modifies itself | programs in RAM |

One routine should be able to choose its own level, for example a busy loop in an otherwise small ROM.

## Work in ROM and RAM

| Technique | Gain | Mind |
|---|---|---|
| Keep variables in registers | 4 T instead of 19 for a byte | the most important one |
| Leave out unused routines | size | |
| `JP x` instead of `CALL x` and `RET` | 17 T, 1 byte | the call must be the last action, with no frame left |
| `RST` for the most used routines | 6 T, 2 bytes for each call | only 8 addresses, and the ROM owns them |
| `XOR A` instead of `LD A,0` | 3 T, 1 byte | changes the flags |
| `JR` or `JP` | `JR` saves 1 byte; `JP` saves 2 T if it jumps | choose by level |
| Multiply by constants with shifts and additions | no call of a multiplication routine | |
| Put short routines in place of their call | 27 T for `CALL` and `RET` | can make code larger |
| Share equal pieces of code | size | costs a jump or call |
| Repeat the body of a loop | fewer `DJNZ`, 13 T each | larger code |
| `LDI` many times instead of `LDIR` | 16 T for each byte instead of 21 | 2 bytes of code for each byte copied |
| Fill memory with `PUSH` | 11 T for 2 bytes; `LDIR` needs 42 | `SP` is in use: no interrupts meanwhile |
| Second register set (`EXX`) | 4 T to swap three pairs | must not be used by the interrupt routine |
| Tables aligned to 256 bytes | `INC L` instead of `INC HL`, 2 T; simple index | gaps in memory |

## Only in RAM: code that modifies itself

| Technique | Gain | Who |
|---|---|---|
| Keep a value inside the instruction that reads it | `LD A,n` takes 7 T, `LD A,(nn)` 13 | compiler, or marked in the source |
| Change the target of a jump or call instead of testing the same condition again | the test and one jump each time | compiler, or marked in the source |
| Change an instruction, such as `OR (HL)` to `XOR (HL)`, to select a mode | the test each time | marked in the source |
| Generate a special routine at run time, such as one for each sprite | large | library, or a language feature |

Conditions that the compiler has to check:

- The code runs from RAM: a program, or a ROM routine copied there with `relocate`.
- It is never active twice at once, neither through recursion nor through an interrupt.
- Setting the value costs time, too (13 T for a byte), so it must be read more often than it is set.

## Layout of arrays

A topic for the new language, not for ZC: ZC stores arrays and structs exactly as written, without
padding. To discuss when the language is designed.

To find element `i`, the index has to be multiplied by the size of an element:

| Layout | Finding an element, index in `HL` or `A` | Mind |
|---|---|---|
| 5 bytes each | about 41 T for the multiplication, then add the start | no gaps |
| Padded to 8 bytes | 33 T, then add the start | 3 of 8 bytes are lost |
| One array for each field, each aligned to 256 bytes | 11 T in total for a byte: `LD H,high(table)`, `LD L,A` | at most 256 elements; gaps between the arrays |
| Any size, visited in order | one addition for each step, no multiplication | only for loops |

- Padding gains little for a size such as 5, more for sizes such as 7 or 13, and costs memory for every
  element. Of 41K RAM, that can be the worse deal.
- One array for each field gains most. A language that hides the layout can choose it by itself.
- The programmer should be able to ask for a layout, since only they know what matters.

## Possible constructs

    ; Assembler: a name for the number inside an instruction.
    ; An error if the instruction is in a section that goes to ROM.
    LD A,{limit: 0}
    LD (limit),A

    // ZC: a variable stored inside the instruction that reads it.
    patched u8 limit;

- The assembler form is small and comes in step 4 of the [assembler](assembler.md), after a
  discussion of self-modifying code with the owner.
- The compiler must know which code goes to ROM. Sections already say that, but not yet whether a
  section with code can be changed at run time.
- The debugger disassembles memory as it is, so it shows modified instructions correctly. A source view
  would still show the original number.

## Compile to machine code on the Spectrum

If the new language compiled to machine code in RAM instead of bytecode, it could use all of this. The
compiler would have to fit into the ROM, and programs would need more memory (D14).

## Suggested order

1. Registers, unused routines, `CALL` and `RET`, small replacements: with the first compiler.
2. A size report and T-states for each routine, so that every further step can be measured.
3. The rest one by one, where a measurement shows a gain. Self-modifying code comes last.
