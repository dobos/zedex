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

## Variables at fixed addresses

An open question for step 11, noted on request of the owner (2026-12-28). **D5 decided against it:** locals are on the stack. So this could only be an optimization for some functions, and only if the owner agrees.

A function that is never active twice at the same time does not need a new frame for each call. Its variables could always be at the same place:

| 16 bits | Load or store | Bytes |
|---|---|---|
| in the frame, `(IX+d)` | 38 T | 6 |
| fixed, `LD HL,(nn)` | 16 T | 3 |

The frame itself would go, too, with its instructions at the start and the end. Registers are still faster, so they come first, and this is for what does not fit into them.

- **RAM:** every such function occupies its bytes all the time. Functions that are never active together can share them, which the tree of calls tells.
- **Not possible** for a function that can call itself, also through others.
- **Care is needed** with functions that an interrupt routine also calls, with function pointers, and with `extern` functions that call back: for all of them, the tree of calls is not complete.
- **Not for code in ROM without RAM for it:** the variables need a section where something can be stored.

Questions for the owner:

1. Is it wanted at all, in spite of D5?
2. If so, by default, only for functions with a hint, or as an option of the command line?
3. Measured first: how much is left to gain after the variables that fit are in registers?

## Access to arrays: the plan

Asked by the owner (2026-12-28). A plan for step 11 of [zc_implementation](zc_implementation.md), nothing is built.

There are two optimizers, and both run before the assembler:

    lowering -> steps -> [general optimizer] -> steps -> Z80 generator -> instructions -> [Z80 optimizer] -> text for zasm

- The **general** one changes steps, and knows no processor. It removes work.
- The one for the **Z80** changes instructions that still have labels and notes about their registers. It chooses how the work is done.

After the general one, the program is still in steps. So the interpreter can run it before and after, and random functions must give the same results.

Example, with `u8[4][10] table`:

    for (u8 y = 0; y < 4; y++) { sum += table[y][2]; }

    body:   t1 = y * 10                 8 bits, since the array is small (D220)
            t2 = (u16)t1
            t3 = &table + 2 + t2
            t4 = load u8 at t3

| | Rule | What happens here | Who |
|---|---|---|---|
| 1 | **Put constants together** | Lowering has done it here. For large arrays, `t = &big + i; u = t + 2` becomes `&big + 2 + i` | general |
| 2 | **Do nothing twice** | In `if (a[i] > m) { m = a[i]; }`, the second address is the first one. The value is only used again if nothing was stored in between that could have changed it | general |
| 3 | **Move on instead of multiplying** | If an index grows by a fixed number in each round, its address does, too: `p = &table + 2` before the loop, `p = p + 10` behind the body | general |
| 4 | **Leave out what nobody uses** | If `y` was only needed for the address, the loop can count down, or compare `p` with the end | general |
| 5 | **Multiply cheaply** | What is left: `* 10` with shifts and additions, `* 256` by moving a byte | Z80 |
| 6 | **Good instructions** | `p` in `HL`, `INC HL` for elements of one byte, `DJNZ` for the counter | Z80 |

The loop then only needs this for the address:

    before: p = &table + 2
    body:   t4 = load u8 at p
            p = p + 10

T-states to find the address in each round, with the index in `A`, calculated from the times of the instructions:

| How | T | Code |
|---|---|---|
| Rule 5 alone, 8 bits | 52 | 20 for `* 10` in `A`, then `LD L,A`, `LD H,0`, `LD DE,table + 2`, `ADD HL,DE` |
| Rule 5 alone, 16 bits, for large arrays | 84 | `LD L,A`, `LD H,0`, 52 for `* 10` in `HL`, then as above |
| Rule 3, step of 10 | 11 | `ADD HL,DE`, with 10 in `DE` all the time |
| Rule 3, step of 1 | 6 | `INC HL` |

- **Order:** 1 and 2 first, since they are simple. 3 needs to know the loops and which variables grow evenly. 5 is needed in any case: an index such as `table[get_random()][2]` has no pattern.
- **What stops rule 3:** something else changes `y` in the loop, or there are more pointers than registers. Two arrays with the same index can need two pointers, so the cost has to be compared, not only assumed.
- **The programmer can do rule 3 by hand** with a pointer, today already.
- Rule 1 is known as constant folding, 2 as common subexpression elimination, 3 as strength reduction, 4 as dead code elimination. All are textbook knowledge; no source was read. Before building them, the
  literature has to be looked up and noted here.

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

- The assembler form is small and comes in step 5 of the [assembler](assembler.md), after a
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
