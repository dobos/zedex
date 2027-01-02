# Assembler and ZC compiler

Status: draft for discussion. Syntax here is illustrative, not final.

Both tools are written in Rust.

## Pipeline

    .zc files -> zcc -> one .asm file -> zasm -> .bin + .sym + .lst

- The compiler emits readable assembly with source lines as comments.
- **No linker or object files.** The ROM is one small program, so it is compiled whole.
  This also lets the compiler drop unused functions and share variable storage.

## Assembler

See [assembler](assembler.md). It also has the calling convention of ZC.

## ZC language

The owner describes the language in [zc_compiler](zc_compiler.md), which comes before the notes here. Open questions are
decided one by one in [zc_discussion](zc_discussion.md).

ZC is an assembler with comfort, like an early C compiler but simpler (the owner's words: "an assembler
on steroids"). One can tell from the source what code comes out: no hidden padding, copies or
allocations. Comfort beyond that belongs in the new language.

The decisions about the language and their reasons are in [zc_design](zc_design.md).

### Sample programs

In [examples/z80/spectrum](../../../examples/z80/spectrum/) and [library/z80/spectrum](../../../library/z80/spectrum/), written before the compiler to try the language (owner,
2026-12-26). They were checked by
translating them to C and running parts of them, and their `asm` blocks with `zasm`. The lexer of
`zcc` reads them in its tests.

| File | Shows |
|---|---|
| `hardware.zc` | screen and ports, without a ROM |
| `rom.zc`, `float.zc` | ROM routines with their registers |
| `sprite.zc`, `keyboard.zc` | pointers, tables, `switch` |
| `game.zc` | a program for tape: sections in slow and fast memory, start values |
| `line_editor.zc` | a ROM of its own: code at `0x0000` and `0x0038`, its variables in an `extern` section, set with `MEMORY_TABLE` |

### Arithmetic routines

Wish of the owner (2026-12-26): the compiler is for every Z80, but uses routines of the ROM where they exist (D76).

Proposal: the compiler knows no ROM. For `*`, `/`, `%` and shifts by a variable it calls routines with fixed names, such
as `multiply_u16`. A library for every Z80 has them all, and only the used ones get into the program. If the program
declares one of these names itself, with `extern` or as a function, that one is used. So the header of a ROM decides.

- A routine must do exactly what the operator promises: the low 16 bits of the result, also after an overflow.
- **`HL_HLxDE` (`30A9`) of the original ROM does not:** it stops at the first overflow with an unfinished value in
  `HL`. It can be called by its name, but not stand behind `*`. The library has its own there.
- The original ROM has no other integer routine for `*`, `/` or `%` among those we know; it divides in its calculator.

### Floating point

Wish of the owner: a type `f4`, with a stack of our own in our ROM, unlike that of the original ROM. The format is
still open, see phase 5b in the [roadmap](roadmap.md).

- `f4` is one format of 4 bytes, the same on every machine. The operators call `add_f4` and so on, found like the
  integer routines: in our ROM, or in the library.
- The 5 bytes of the original ROM are another type: the struct `f5` of a library, with operators through `add_f5` and so
  on, which use its calculator (D128, D129). No silent change from one to the other.
- How a ROM calculates, with a stack or without, is not part of the type. Only the 4 bytes and the calls are fixed.
- To decide: the name. The 8 in `u8` counts bits, the 4 in `f4` bytes; `f32` would match.

## Inline assembly

- `asm { ... }` blocks use normal assembler syntax and can name ZC variables,
  constants, functions and struct offsets directly. Locals are offsets from `IX`.
- A block is assumed to destroy all registers unless it declares what it changes.
- `naked` functions have no generated entry or exit code.
- Parameters can be bound to registers, so an assembly routine is called like any
  other function.
- `RST` instructions can be assigned to chosen functions: one byte per call, not three.

## Errors and warnings

Each has a fixed number (D63), in the same form as for `zasm`:

    demo.zc:12: error C0301: count is not defined
    demo.zc:30: warning C1101: argument 4 of draw_row is passed on the stack

- `C` stands for `zcc`, `Z` for `zasm`. The two lists are independent: `C0203` and `Z0203` are different mistakes.
- The hundreds of the number are the group: 01 characters and syntax, 02 types, 03 names, 04 expressions, 05 statements
  and functions, 06 placement and data, 07 inline assembly, 08 not used, 09 files, 10 warnings,
  11 warnings about slow code, 12 warnings about large code.
- A number stands for a kind of mistake, not for a wording. It never changes and is never used again.
- As in `zasm`: one enum with all numbers, a wrong program as a test for each, and a list in the manual that a
  test compares with the enum. Numbers are given when the messages are written, not in advance.
- `zasm` can report an error in an `asm` block. It keeps its `Z` number, and `line` leads to the place in the ZC
  source. An error in code that `zcc` itself wrote is a mistake of the compiler.

## Warnings about slow code

Idea of the owner. A switch, for example `-Wslow`, reports where the source forces the compiler to
generate slow code. Such code is correct, so the switch is off by default and never stops a build.

    demo.zc:12: warning C1101: argument 4 of draw_row is passed on the stack
                reading it takes 38 T-states; HL, DE and BC are taken by arguments 1 to 3

| Reported | Why it is slow | What helps |
|---|---|---|
| More arguments than registers | pushed, read through `IX`, and removed again | fewer arguments, or a reference to a struct |
| Local variables that did not fit into registers | 19 T-states for each byte, instead of 4 | fewer variables at once, smaller blocks, `static` |
| Struct passed by value | copied for each call | pass it by reference |
| Multiplication, division or remainder | the Z80 has none, so a routine is called | constants, powers of two, a table |
| Array whose elements have an odd size, such as 5 | the index has to be multiplied | sizes that are powers of two, or a pointer that moves on |
| Shift by a variable number of bits | a loop, one bit at a time | constant shifts, a table |
| `u16` where `u8` is enough, mainly for counting | two registers and more instructions; no `DJNZ` | `u8` |
| Signed 16-bit comparison | needs extra instructions for the overflow | unsigned types |

- The compiler warns only about code that it really generates, after optimization. If a slow
  operation could be avoided, there is no warning.
- Loops matter most, so a warning says whether the code is in a loop, and how deep.
- A place that is known and accepted can be marked in the source, so that new warnings stand out. The
  notation is open.
- `-Wslow=loops` could report only what is inside loops.
- The number of T-states comes from the generated instructions. For called routines it is an estimate.
- `-Wlarge` could do the same for size, which matters more for the ROM.

## Compiler internals

**Requirement of the owner:** in the Rust code, plain compilation and optimization are clearly
separated. The owner wants to learn from the code how a compiler works, so it must be readable from start
to end without knowing any optimization.

    source -> tokens -> syntax tree -> checked tree -> intermediate code -> instructions -> assembly text
                                                          |      ^            |      ^
                                                          +------+            +------+
                                                        optimizations       optimizations

| Stage | Does | Module |
|---|---|---|
| Lexer | splits the text into words and signs | `lexer` |
| Parser | builds a tree of statements and expressions | `parser` |
| Checker | finds the meaning of names, checks types | `checker` |
| Lowering | turns the tree into a list of simple steps, such as "add a and b" | `lowering` |
| Code generator | turns each step into Z80 instructions | `generator` |
| Writer | writes the instructions as text for `zasm` | `writer` |

Rules:

- **Complete without optimization.** The stages above compile every ZC program correctly. This is
  `-O0`, and it is finished and tested first.
- **The plain code generator is simple on purpose.** It translates one step at a time and keeps every
  local variable in the stack frame. Keeping variables in registers is already an optimization. The
  calling convention is the same at all levels.
- **Optimizations are in a directory of their own**, `optimizer/`, with one file for each. The stages above never
  use anything from there and contain no shortcuts "for speed".
- **Each optimization is a function from code to the same kind of code**: intermediate code to intermediate
  code, or instructions to instructions. So each can be left out, and the result is still correct.
- **One list** says which optimizations belong to which level, in which order.
- Each file begins with a short explanation: what it does, an example before and after, and when it is not
  allowed.
- `--show tokens`, `tree`, `intermediate` or `instructions` prints the result of a stage.
  `--show-changes` prints the code before and after each optimization. `--without NAME` leaves one out.
- Warnings about slow code are a separate step that only reads the final instructions.

The price: `-O0` code is large and slow, clearly more so than from a compiler that optimizes everywhere.
The ROM will need `-Os`.

Ideas for optimizations are in [optimizations](optimizations.md). Each is added only where a report of
size or T-states shows a gain.

## Testing

- Assembler: opcode table against an independent assembler; expected-error cases.
- Compiler: small programs run in the emulator in flat memory mode, with results
  checked in memory; expected-error cases.
- Every program runs at `-O0` and at each other level, with the same results. An error that appears only with
  optimization is then easy to find, by leaving out one after the other.
- Size: record the size of a fixed set of programs, to notice regressions.
