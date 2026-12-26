# Assembler `zxasm`

Status: proposal, waiting for the owner. No code yet.

The manual is [docs/assembler.md](../../assembler.md). It describes the finished version.

Example with all features: [demo.asm](../../../examples/assembler/demo.asm), with the header of the
original ROM in [spectrum48.inc](../../../examples/assembler/spectrum48.inc).

## Purpose

- Hand-written code, for the ROM and for tests.
- The output of the ZC compiler, including inline assembly.
- ROM routines and the ZC runtime from the same source, either built into the ROM or into a program.

It runs on the PC. A version that runs on the Z80 itself may follow, see below.

## Notation

- One statement per line. A comment begins with `;`.
- Labels end with a colon. They are case-sensitive; everything else is not.
- `.name` is a local label. It belongs to the routine, macro use or label around it.
- Several registers in one `PUSH` or `POP` stand for one instruction each, in this order.
- Expressions: `&`, `^` and `|` come before comparisons, unlike in C, so `x & 15 == 0` works as expected.
- `--tap` starts the program at the label `main`.
- An operand completely in brackets is a memory access: `LD A,(5+3)`. `LD A,(5+3)*2` is a number.

| Modern | Classic | Meaning |
|---|---|---|
| `byte` | `DB`, `DEFB` | bytes |
| `word` | `DW`, `DEFW` | 16-bit values, low byte first |
| `text` | `DM`, `DEFM` | characters |
| `zero_text`, `counted_text`, `marked_text` | | text that ends with 0, begins with its length, or has bit 7 set at its end |
| `space` | `DS`, `DEFS` | reserved bytes |
| `const NAME = 5` | `NAME EQU 5` | constant |
| `org`, `align`, `pad_to` | `ORG` | placement |
| `include`, `include_binary` | `INCLUDE`, `INCBIN` | other files |
| `0xFF`, `0b1010` | `$FF`, `0FFh`, `%1010` | numbers; without a mark they are decimal |

Both columns can be mixed freely.

**Name collisions**

- Names such as `byte` or `text` have their meaning only at the start of a statement, so a label may
  have the same name.
- Reserved everywhere: registers (`A`, `HL`), conditions (`NZ`, `C`), and `low`, `high`, `sizeof`.
- `C` is a register or a condition; the instruction decides.
- `$` alone is the current address, and `$FF` a number. `%` is a remainder between two values, and
  starts a binary number elsewhere.
- ZC names get a `_` in front in assembly. A ZC variable `hl` becomes `_hl` and cannot collide.

**Strings**

- `"..."` in data gives its characters, with `\n`, `\"`, `\\` and `\x7F`. `\n` is 13, as on the
  Spectrum. `£` and `©` are translated; other characters outside ASCII are errors.
- `LD HL,"Hello"` stores the text once, ending with 0, and loads its address. `strings` says where
  these texts are placed.
- `'A'` is one character, a number.

**Alignment**

The Z80 has none: a word can be at any address, at the same speed. Alignment is only a trick for
faster tables, and the interrupt table of mode 2 needs a page of its own.

## Structure of a program

| Statement | Purpose |
|---|---|
| `section NAME, start, size [, reserve]` | an area with a limit; `reserve` gives addresses without bytes |
| `routine NAME ... end` | scope of local labels; name and size for debugger and size report |
| `optional routine` | left out if nothing uses it, so runtime files can be included whole |
| `struct`, `sizeof` | offsets with names, also for stack frames |
| `macro`, `repeat`, `if`/`else`, `assert` | as usual; macros replace whole parameters, not text |
| `relocate ADDRESS ... end` | code that is copied before it runs |
| `jump` | `JR` if near enough, otherwise `JP` |
| `line FILE, NUMBER` | position in the ZC source |

## Headers

- `extern NAME = ADDRESS (REGISTERS) changes REGISTERS` describes a routine that exists elsewhere.
- `export` marks what others may use. `zxasm --header FILE` writes these as `extern` lines, so the
  header of our ROM is always generated and never out of date.
- The register lists do not change any code. The debugger can show them, and ZC needs them to call
  the routine.
- For programs that must survive a new ROM version, the ROM should offer its calls through a table of
  `JP` instructions at fixed addresses, 3 bytes for each.

**The original ROM** has no official interface, but its routines are well documented and their
addresses never changed. It has no common calling convention: each routine has its own registers.

- Many take values on the stack of the floating-point calculator instead.
- Errors do not return. `RST 8` jumps back to BASIC through the variable `ERR_SP`.
- With interrupts on, `IY` must be `5C3A`. `HL'` must be unchanged on return to BASIC.

## Calling convention of ZC

Proposal, chosen to be easy to write by hand:

| | |
|---|---|
| First byte argument | `A` |
| Other arguments | `HL`, `DE`, `BC`, in this order; a byte is in the low half: `L`, `E`, `C` |
| Further arguments | on the stack, one word each, the last one pushed first; the caller removes them |
| By reference | the address, like any other word |
| Structs by value | a copy on the stack |
| Result | `HL`, or `A` for a byte |
| Unchanged | `IX`, `IY`, `SP`. Everything else may change |
| Locals | on the stack, reached with `IX` as frame pointer: `IX-1` and below. Arguments on the stack start at `IX+4` |

For example, `f(u16 x, u8 c, u8 d)` gets `x` in `HL`, `c` in `A` and `d` in `E`.

- A routine without locals whose arguments all fit into registers needs no frame at all.
- `A` suits a byte because comparisons and arithmetic need it there. The same goes for many ROM
  routines, which can then be called without moving anything.
- Nearly every calculation uses `A`, so the caller loads it last, after the other arguments. The routine
  has to save it if it needs `A` for something else first.

**Cost of locals on the stack:** reading a word takes 38 T-states and 6 bytes, instead of 16 and 3 at
a fixed address. To keep code small and fast:

- The compiler keeps locals in registers where it can.
- `static` gives a local a fixed address, as in C.

ROM routines with other registers are declared with `extern`, and ZC loads the registers named there.

## Help for calls and stacks

Large assemblers for other processors have procedures with parameters, locals and automatic calls.
Assemblers for the Z80 mostly have little of it. Proposal: names for offsets (`struct`), scopes
(`routine`) and `PUSH` with several registers, but nothing that generates hidden code. Calls with
arguments are the job of ZC.

## Output

| Option | File |
|---|---|
| `--output` | binary |
| `--tap` | tape file with a BASIC loader, for the debugger command `tape` |
| `--listing` | addresses, bytes, T-states and source |
| `--debug-file` | symbols, routines and source lines, for `zdb` and later VS Code |
| `--header` | `extern` lines for everything exported |
| `--sizes` | bytes per routine and what is left in each section |

No object files and no linker: all sources are assembled together.

## Later on the Z80

To keep this possible, the notation has a small core: instructions, labels, constants, expressions,
data, `org`, `include` and sections. It can be read line by line, needs two passes, and the first word
decides what a line means. ZC emits only the core and `line`. Everything else may stay on the PC.
Expressions have 32 bits on the PC; a Z80 version would have 16.

## Steps

Each step ends with something the owner can try.

1. **Core.** All instructions, labels, expressions, data, strings, several files, error messages.
   Binary, listing and TAP file. *Test:* a small program started with `tape`.
2. **Structure.** Sections, routines, structs, conditions, assertions, placement, headers, debug file.
   *Test:* `break print_text` and names in the disassembly of `zdb`.
3. **Comfort.** Macros, repetition, `jump`, string literals as addresses, optional routines,
   relocated code, size report. *Test:* `demo.asm` runs.

## Tests

- Every instruction: assemble, disassemble, compare. Encoder and disassembler share no code.
- The original ROM: disassemble it, assemble the result, and compare all 16384 bytes.
- An independent assembler such as `sjasmplus` as a reference, if the owner installs one.
- A wrong program for each error message.
