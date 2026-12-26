# Assembler and ZC compiler

Status: draft for discussion. Syntax here is illustrative, not final.

Both tools are written in Rust.

## Pipeline

    .zc files -> zc -> one .asm file -> zasm -> .bin + .sym + .lst

- The compiler emits readable assembly with source lines as comments.
- **No linker or object files.** The ROM is one small program, so it is compiled whole.
  This also lets the compiler drop unused functions and share variable storage.

## Assembler

See [assembler](assembler.md). It also has the calling convention of ZC.

## ZC language

ZC is an assembler with comfort, like an early C compiler but simpler (the owner's words: "an assembler
on steroids"). One can tell from the source what code comes out: no hidden padding, copies or
allocations. Comfort beyond that belongs in the new language.

What it keeps from C: functions, `if`/`while`/`for`/`switch`, structs, arrays,
pointers, the usual operators, declarations and comments.

| Area | Proposal | Why |
|---|---|---|
| Types | `u8 i8 u16 i16`, pointers, arrays, structs; no float or 32-bit | Matches the CPU |
| Arithmetic | `u8 + u8` stays 8-bit unless widened by a cast or the target type | C's promotion to `int` is costly on a Z80. A deliberate difference from C |
| Locals | On the stack, in registers where possible; `static` gives a fixed address | Wish of the owner; recursion works everywhere |
| Arguments | By value or by reference; the first byte in `A`, others in `HL`, `DE`, `BC`, then on the stack | Small, fast calls, easy to use from assembly |
| Data | `const` goes to ROM. Initialised RAM variables are an error | ROM code must set up RAM explicitly |
| Placement | A variable or function can be fixed at an address | Reset vectors, display file, system variables |
| Preprocessor | `include`, constants, `if` on constants; no macros | Keeps the compiler small |
| Order | Declare before use; local variables at the start of a function | Allows a compiler on the Spectrum, see below |

## Small ZC: a compiler that runs on the Spectrum

Wish of the owner: the syntax of ZC must allow a compiler that runs on a 48K Spectrum, on top of the
original ROM, possibly with restrictions. That compiler is an idea for later; the syntax has to be
ready for it from the start.

**An example that it is possible:** HiSoft C (1984) ran on the 48K Spectrum. Compiler, editor and runtime
together have 25,600 bytes, at `6270-C66F`. About 14K above them were left for the source, the tables and
the compiled program.

| HiSoft C had | It did not have |
|---|---|
| `char` and 16-bit `int`, signed and unsigned | floating point; `long` was only 16 bits |
| pointers, arrays, `struct`, `union`, `typedef` | bit fields, the comma operator |
| `if`, `while`, `for`, `switch` (at most 50 active cases), `goto` | conditional compilation, macros with parameters |
| recursion, local variables on the stack | variables declared inside inner blocks, start values for local variables |
| `inline` with numbers for machine code | an assembler |
| names of any length | difference after the first 8 characters |
| | variables in registers: the word was accepted and ignored |

It compiled the whole program at once, without a linker, and wrote machine code directly, without
assembly text.

**Rules for the syntax of ZC**, so that the source can be read once from start to end:

- Everything is declared before it is used. A function that is used earlier needs a declaration first.
- The first word of a statement or declaration decides what it is, and the parser never looks more than
  one word ahead.
- Local variables are declared at the start of a function.
- Constant expressions have 16 bits.
- No feature needs the whole program in memory at once. Only optimizations may.

**Restrictions of Small ZC**, a subset of ZC:

| Restriction | Why |
|---|---|
| Names of at most 8 characters | tables with entries of a fixed size |
| At most about 120 bytes of local variables and stack arguments | reach of `(IX+d)` |
| No `asm` blocks, only bytes as numbers | saves an assembler |
| Included files cannot include others | one file open at a time |
| Limits for the number of names, types and `switch` cases | tables of a fixed size |
| No optimizations and no warnings about slow code | memory |

- One language, not two: every Small ZC program compiles on the PC and does the same there.
- `zc --small` reports everything that goes beyond the subset. Names that are too long are an error, so
  that two of them are never mixed up without notice.
- The compiler on the PC still builds a tree and has separate stages. The one on the Spectrum would
  generate code while it reads. They share the language and the tests, not the design.
- It could be written in Small ZC itself and first be compiled on the PC. Whether it then fits is the main
  risk. With our own ROM, editor and runtime could be in ROM and leave more space.

Sources: the [manual of HiSoft C](https://worldofspectrum.org/pub/sinclair/games-info/h/HiSoftC.pdf), and a
[documented disassembly](https://github.com/oldcompcz/HiSoft-C), to learn from but not to copy.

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

- `C` stands for `zc`, `Z` for `zasm`. The two lists are independent: `C0203` and `Z0203` are different mistakes.
- The hundreds of the number are the group: 01 characters and syntax, 02 types, 03 names, 04 expressions, 05 statements
  and functions, 06 placement and data, 07 inline assembly, 08 limits of Small ZC, 09 files, 10 warnings,
  11 warnings about slow code, 12 warnings about large code.
- A number stands for a kind of mistake, not for a wording. It never changes and is never used again.
- As in `zasm`: one enum with all numbers, a wrong program as a test for each, and a list in the manual that a
  test compares with the enum. Numbers are given when the messages are written, not in advance.
- `zasm` can report an error in an `asm` block. It keeps its `Z` number, and `line` leads to the place in the ZC
  source. An error in code that `zc` itself wrote is a mistake of the compiler.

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
