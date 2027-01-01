# Assembler `zasm`

Status: steps 1 to 3 are done (2026-12-26). The other steps each need the go-ahead of the owner.

The manual is [docs/assembler.md](../../assembler.md). It describes the finished version.

Example with all features except `relocate`: [demo.asm](../../../examples/z80/spectrum/basic48/demo.asm), with the header of the
original ROM in [basic48.inc](../../../examples/z80/spectrum/basic48/basic48.inc).

## Purpose

- Hand-written code, for the ROM and for tests.
- The output of the ZC compiler, including inline assembly.
- ROM routines and the ZC runtime from the same source, either built into the ROM or into a program.

It runs on the PC. A version that runs on the Z80 itself may follow, see below.

## Notation

- One statement per line. A comment begins with `;`.
- Labels always end with a colon. A converter for old sources, without colons
  or in the notation of `sjasmplus`, can follow as a script. No priority.
- Every block ends with plain `end`.
- Labels are case-sensitive; everything else is not.
- `.name` is a local label. It belongs to the routine, macro use or label around it.
- Several registers in one `PUSH` or `POP` stand for one instruction each, in this order.
- Expressions: `&`, `^` and `|` come before comparisons, unlike in C, so `x & 15 == 0` works as expected.
- Spaces and tabs only separate words. Columns have no meaning.
- Line ends: LF, CRLF and CR each end a line, and CRLF counts once. No option is needed, because neither
  character has another meaning in a source. Included binary files are not touched.
- The reader works on bytes. Comments may contain any bytes, so UTF-8 and old encodings both work, and
  the listing copies them unchanged. Outside comments, a byte above `7F` is an error that shows the
  character; typical cases are quotes and spaces copied from a web page. A UTF-8 mark at the start of a
  file is skipped.
- `--tap` starts the program at the label `main`.
- An operand completely in brackets is a memory access: `LD A,(5+3)`. `LD A,(5+3)*2` is a number.

| Modern | Classic | Meaning |
|---|---|---|
| `byte` | `DB`, `DEFB` | bytes |
| `word` | `DW`, `DEFW` | 16-bit values, low byte first |
| `text` | `DM`, `DEFM`, `.ascii` | characters |
| `zero_text`, `counted_text`, `marked_text` | `.asciz`, `.ascic`, `.ascim` | text that ends with 0, begins with its length, or has bit 7 set at its end |
| `space` | `DS`, `DEFS` | reserved bytes |
| `const NAME = 5` | `NAME EQU 5` | constant |
| `org`, `align`, `pad_to` | `ORG` | placement |
| `place 0x0038 ... end place` | | a part of a section at a fixed address; without an address, in the first gap (D341) |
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
  Spectrum. Only ASCII is allowed; `\x60` is the pound sign, `\x7F` the copyright sign.
- Prefixes select the same forms inside a line: `z"..."`, `c"..."`, `m"..."`. In data, no prefix means only the characters.
- `LD HL,"Hello"` stores the text once, ending with 0 as in ZC, and loads its address.
  `strings` says where these texts are placed.
- "Once" counts for the whole program, over all files and sections. Texts are equal if all their bytes
  are, including the 0, length or bit 7. Without `strings`, a text goes to the end of the section that
  uses it first. Texts in data statements are never merged: they stay where they were written.
- `default_text` sets another form for these texts, in this file only. It is a statement, not an option,
  because the form has to match the printing routine.
- `'A'` is one character, a number.

**Alignment**

The Z80 has none: a word can be at any address, at the same speed. Alignment is only a trick for
faster tables, and the interrupt table of mode 2 needs a page of its own.

## Structure of a program

| Statement | Purpose |
|---|---|
| `section NAME, start, size [, extern] [, file]` | an area with a limit; `extern` (D346, was `noload`) gives addresses without bytes; `file` writes it to its own file, for parts that are loaded later and may share addresses |
| `proc NAME ... end` | scope of local labels; name and size for debugger and size report |
| `optional proc` | left out if nothing uses it, so runtime files can be included whole |
| `struct`, `sizeof` | offsets with names, also for stack frames |
| `macro`, `repeat`, `if`/`else`, `assert` | as usual; macros replace whole parameters, not text |
| `relocate ADDRESS ... end` | code that is copied before it runs |
| `jump` | `JR` if near enough, otherwise `JP` with a warning |
| `line FILE, NUMBER` | position in the ZC source, until the next `line` or the end of the `proc` or file; `origin` in the debug file |

## Headers

- `extern NAME = ADDRESS (REGISTERS) returns REGISTERS changes REGISTERS` describes a routine that exists elsewhere.
- `proc NAME (REGISTERS) returns REGISTERS changes REGISTERS` takes the same lists, so that `--header` can pass them on.
- `export` marks what others may use. `zasm --header FILE` writes these as `extern` lines, so the
  header of our ROM is always generated and never out of date.
- The register lists do not change any code. The debugger can show them, and ZC needs them to call
  the routine.
- For programs that must survive a new ROM version, the ROM should offer its calls through a table of
  `JP` instructions at fixed addresses, 3 bytes for each.

**The original ROM** has no official interface, but its routines are well documented and their
addresses never changed. It has no common calling convention: each routine has its own registers.

- [basic48.inc](../../../examples/z80/spectrum/basic48/basic48.inc) describes the useful ones, with the names of the book by
  Logan and O'Hara. A test calls them in the emulator and compares the registers.
- `scripts/build_rom_names.py` turns the disassembly into source for `zasm`. The result equals the ROM, and
  its debug file gives the debugger the names.
- Many take values on the stack of the floating-point calculator instead.
- Errors do not return. `RST 8` jumps back to BASIC through the variable `ERR_SP`.
- With interrupts on, `IY` must be `5C3A`. `HL'` must be unchanged on return to BASIC.

## Calling convention of ZC

Agreed (D38), chosen to be easy to write by hand:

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
(`proc`) and `PUSH` with several registers, but nothing that generates hidden code. Calls with
arguments are the job of ZC.

### To discuss: hidden code

The owner wants to know more before this is decided. Topics:

- What it means: one line such as `CALL draw_row(10, 4, 24, '*')` becomes several instructions, which load
  registers, push arguments and clean up the stack.
- For it: shorter source, fewer errors with the order of arguments.
- Against it: one no longer sees the size, the time and the registers that change. ZC does the same.
- A middle way: allowed only with a mark, and the listing shows every instruction.
- Until then, macros can do much of it, written by the programmer.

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

The debug file is text with one fact per line. The format is described in
`crates/zasm/src/debug_file.rs`; the debugger reads it in `crates/zemu/src/debug/symbols.rs`. It already
has the source line of each instruction, and each use of a macro with its code.

## Later on the Z80

To keep this possible, the notation has a small core: instructions, labels, constants, expressions,
data, `org`, `include` and sections. It can be read line by line, needs two passes, and the first word
decides what a line means. ZC emits only the core and `line`. Everything else may stay on the PC.
Expressions have 32 bits on the PC; a Z80 version would have 16.

## Steps

Each step ends with something the owner can try.

1. **Core. Done.** All instructions, labels, expressions, data, strings, several files, error messages.
   Binary, listing and TAP file. *Test:* a small program started with `tape`.
2. **Structure. Done.** Sections, also with files of their own, routines, structs, conditions,
   assertions, placement, headers, debug file,
   names in the debugger. *Test:* `break print_text` and names in the disassembly of `zdb`.
3. **Comfort. Done.** Macros, repetition, `jump`, string literals as addresses, optional routines,
   `line`, size report. *Test:* `demo.asm` runs, and a test reads its screen.
4. **Relocated code.** `relocate`, a step of its own by request of the owner. The part that was in `demo.asm` is below.
5. **Self-modifying code.** `LD A,{limit: 0}`, a name for a number inside an instruction. To be discussed
   with the owner first, see [optimizations](optimizations.md).

For step 4, `demo.asm` had this at the end of the code, and `main` copied `PULSE_SIZE` bytes from
`pulse_source` to `pulse` with `LDIR` before `CALL pulse`:

    const PULSE_ADDRESS = 0x9100

    pulse_source:
    relocate PULSE_ADDRESS
    proc pulse
        LD B,50
    .frame:
        HALT
        LD A,B
        AND 7
        OUT (ULA_PORT),A
        DJNZ .frame
        RET
    end proc
    end relocate
    const PULSE_SIZE = $ - pulse_source

## Choices that depend on the whole program

The form of a `jump`, the optional routines and the texts at `strings` are only known at the end, but
addresses depend on them. So `zasm` guesses, runs both passes, corrects the guess and starts again; see
`crates/zasm/src/assembler/choices.rs`. A long jump never becomes short again, so this ends.

## Numbers for messages

Done (D63). Each error and warning has a fixed number: `demo.asm:12: error Z0203: the jump is too far: ...`

- The list for users is [messages.md](../../messages.md), and the one in the code is the enum in
  `crates/zasm/src/messages.rs`.
- `Z` stands for `zasm`. The first two digits are the group: 01 lines and statements, 02 instructions, 03 names,
  04 expressions, 05 blocks, 06 addresses and sections, 07 macros, 08 texts and data, 09 files and results,
  10 warnings.
- A number stands for a kind of mistake, not for a wording. It never changes and is never used again. A new
  kind gets the next free number of its group.
- `crates/zasm/tests/integration/messages.rs` has a wrong program for each number, and checks that each one is in the
  manual. Tests compare numbers, and texts only where these contain a value.
- Mistakes on the command line, such as an unknown option, have no number. All tools share that code.

## Debug information of ZC

Settled together with the ZC compiler (D62). `line` is enough for the source line of an address, but not to
show variables: these need a name, a type, a place, and the code where the place is valid.

**Built 2026-12-28:** two statements create no bytes and only go to the debug file. Types name each other by numbers, so
a struct can have a pointer to itself.

| Statement | Meaning |
|---|---|
| `debug_type 4, "struct 3 Ball 0:1:x 1:4:next"` | size, name, and for each field its offset, type and name |
| `debug_type 2, "pointer 1"`, `"array 1 768"`, `"u8"` | an address of type 1; 768 of type 1 (0: unknown); a plain type |
| `debug_type 5, "string 1 20"` | a string in 20 characters of type 1, with the 0 (0: its size travels with it) |
| `debug_type 6, "string_address 1"` | the address of a string that can only be read, `const str` |
| `debug_variable "a", 1, frame, -3` | from here on, `a` with type 1 is at `IX-3` |
| `debug_variable "a", 1, reference, 4` | the address of `a` is at `IX+4` |
| `debug_variable "a", 1, address, table` | it is at this address; outside of a `proc`, the whole program knows it |
| `debug_variable "a", 1, nowhere` | from here on, it is not known |

A place is valid until the next line for the same variable or the end of the `proc`. In the debug file, this becomes
`variable START SIZE TYPE PLACE VALUE NAME`, with `0000 10000` for the whole program.

A variable `line.size` has the size of the string `line`. No name of the source has a point, so the debugger can hide it.

This is not enough yet for variables that are pushed before a call or exchanged with the second register set. They
need places relative to the return address, two places at once, and names such as `bc'`. See "Local variables of ZC"
in [debugger](debugger.md).

## Tests

- Every instruction: assemble, disassemble, compare. Encoder and disassembler share no code.
- The original ROM: disassemble it, assemble the result, and compare all 16384 bytes.
- The time of every instruction in the listing: compare with the CPU of the emulator.
- `hello.asm`: make a tape, load it in the emulator, read the screen.
- No independent assembler: the owner prefers the emulator and the documents as reference.
- A wrong program for each error message.
