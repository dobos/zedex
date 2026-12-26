# The assembler `zxasm`

`zxasm` translates Z80 assembly into machine code for the ZX Spectrum and other Z80 computers.

> **Not available yet.** This manual describes the planned version, and details may still change.

New to the Z80? Read [z80.md](z80.md) first. It also lists all instructions.

## A first program

Save this as `hello.asm`:

    ; Print a text with the original ROM.
    org 0x8000

    main:
        LD A,2              ; the upper screen
        CALL 0x1601         ; ROM: select where to print
        LD HL,message
    .next:
        LD A,(HL)
        OR A                ; is it the 0 at the end?
        RET Z
        RST 0x10            ; ROM: print the character in A
        INC HL
        JR .next

    message:
        zero_text "Hello!\n"

Assemble it and make a tape file:

    zxasm hello.asm --tap hello.tap

Then load it with the debugger command `tape hello.tap`. [debugger.md](debugger.md) explains how to start
the emulator.

A larger example that uses nearly everything is [demo.asm](../examples/assembler/demo.asm).

## Options

    zxasm FILE [OPTIONS]

| Option | Writes |
|---|---|
| `--output FILE` | the machine code |
| `--tap FILE` | a tape file with a BASIC loader, which starts the program at the label `main` |
| `--listing FILE` | addresses, bytes, T-states and source, line by line |
| `--debug-file FILE` | names and source lines for the debugger |
| `--header FILE` | everything marked with `export`, for use in other programs |
| `--sizes` | the size of each routine and the space left, on the screen |

All sources are assembled together: name the main file, and it includes the others. There is no linker.

## Lines

    label:  INSTRUCTION operands    ; comment

- One statement per line. All parts are optional, and spaces at the start do not matter.
- Upper and lower case are the same for instructions, registers and statements such as `byte`. They
  are different for your own names: `Score` is not `score`.
- Brackets around a **whole** operand mean memory: `LD A,(table+3)` reads a byte. `LD A,(2+3)*4` is the
  number 20.
- `PUSH BC,HL` is short for `PUSH BC` and `PUSH HL`, in this order. `POP` works the same way.

## Names

    print_text:             ; a label: the address of what follows
    .next:                  ; a local label
    const LIMIT = 24        ; a constant

- A name consists of letters, digits and `_`, and does not begin with a digit.
- A name can be used before the line that defines it.
- A **local label** begins with a dot and belongs to the label or routine above it. Each routine can
  have its own `.next`.
- Registers, conditions, `low`, `high` and `sizeof` cannot be names. `C`, for example, is taken.

## Numbers and expressions

| Kind | Write | Also accepted |
|---|---|---|
| Decimal | `255` | |
| Hexadecimal | `0xFF` | `$FF`, `0FFh` |
| Binary | `0b1010` | `%1010` |
| Character | `'A'` | |
| Current address | `$` | |

In the debugger, plain numbers are hexadecimal. Here they are decimal.

Expressions are calculated by the assembler, not by the Z80. These come first to last:

1. `( )`, `low(x)`, `high(x)`, `sizeof(x)`
2. `-x`, `~x` (all bits inverted), `!x` (not)
3. `*`, `/`, `%`
4. `+`, `-`
5. `<<`, `>>`
6. `&`, then `^`, then `|`
7. `==`, `!=`, `<`, `<=`, `>`, `>=`; the result is 1 or 0
8. `&&`, then `||`

They have 32 bits with a sign, and division drops the fraction. The result must fit where it is used:
`LD A,300` is an error. A byte can be -128 to 255, and a word -32768 to 65535.

`low(0x1234)` is `0x34`, and `high(0x1234)` is `0x12`.

## Data

| Statement | Classic form | Stores |
|---|---|---|
| `byte 1, 2, 0xFF` | `DB`, `DEFB` | bytes |
| `word 0x1234, main` | `DW`, `DEFW` | words, low byte first: `34 12` |
| `text "Hello", 13` | `DM`, `DEFM` | characters |
| `zero_text "Hello"` | | characters, then 0 |
| `counted_text "Hello"` | | the length as a byte, then the characters |
| `marked_text "Hello"` | | characters, the last one with bit 7 set |
| `space 100` | `DS`, `DEFS` | 100 bytes with 0; `space 100, 0xFF` for another value |
| `include_binary "font.bin"` | `INCBIN` | the contents of a file |

Both forms can be mixed. `NAME EQU 5` is the classic form of `const NAME = 5`. `DB` also accepts text.

### Text

- In quotes, `\n` is a new line (13), `\"` a quote, `\\` a backslash and `\x7F` any code.
- `£` and `©` get their Spectrum codes. Other characters outside ASCII are errors.
- `LD HL,"Hello"` stores the text somewhere else, ending with 0, and loads its address. Equal texts
  are stored once. The statement `strings` says where they go; without it, they go to the end of the
  section.
- `'A'` is a number, `"A"` is a text.

## Placement

| Statement | Effect |
|---|---|
| `org 0x8000` | continue at this address |
| `align 256` | continue at the next multiple of 256 |
| `pad_to 0x0038` | fill up to this address with 0; an error if it is already behind |
| `include "file.asm"` | insert another source file |

The Z80 needs no alignment for words. `align` is for fast tables and the interrupt table of mode 2.

### Sections

A section is an area of memory with a limit. Use sections to keep code and variables apart:

    section code, start = 0x0000, size = 0x4000
    section variables, start = 0x8000, size = 0x0200, reserve

    section variables           ; switch to it
    score:  space 2

    section code
        LD HL,(score)

- The first line for a section defines it. Later, its name alone switches to it.
- It is an error if a section becomes too full.
- `reserve` is for variables: the names get addresses, but nothing is written to the file. **The memory
  has no defined contents at the start**, so the program must set it.
- In the file, gaps between sections are filled with 0.

## Routines

    routine print_text
        ...
    .next:
        ...
        RET
    end

This is like a label, but the assembler also knows where the routine ends. Local labels cannot be used
outside, and the size appears in the size report. `routine` creates no code: `RET` is up to you.

`optional routine NAME` is left out if nothing uses it. This suits files with useful routines that are
included as a whole.

## Structures

    struct Note
        pitch:  word
        cycles: word
    end

- `Note.cycles` is the offset of the field, here 2, and `sizeof(Note)` is 4.
- Fields are `byte`, `word` or `space N`. No gaps are inserted.
- `struct Frame = -2` lets the offsets begin at -2, for local variables on the stack.

Use them with `IX`: `LD L,(IX+Note.cycles)`. A structure is only a set of numbers. To reserve memory for
one, write `space sizeof(Note)`.

## Conditions, repetition and macros

    if DEBUG
        CALL show_registers
    else
        NOP
    end

    repeat 8, index             ; index counts from 0 to 7
        byte index * index
    end

    macro wait_frames count
        LD B,count
    .wait:
        HALT
        DJNZ .wait
    end

        wait_frames 50          ; inserts the lines above, with B = 50

- The assembler evaluates `if` while it translates. It is not a test at run time.
- A macro parameter is a whole operand: a number, an expression, a register or a text.
- Local labels in a macro are new each time it is used.
- Each use inserts the code again. For longer code, a routine saves memory.

`assert $ <= 0x0038` stops with an error if the condition is not true.

## Jumps

`JR` is 1 byte shorter than `JP` but reaches only about 127 bytes. If it is too far, you get an error.
`jump target` or `jump NZ,target` chooses `JR` if it reaches and otherwise `JP`.

## Code that is moved before it runs

    source:
    relocate 0x9000
    routine fast_copy
        ...
    end
    end
    const SIZE = $ - source

The code is stored where it stands, but its labels are those for address `0x9000`. The program copies it
there with `LDIR` and then calls `fast_copy`.

## Calling routines of the ROM

A header describes routines that exist elsewhere:

    extern rom_beep = 0x03B5 (HL pitch, DE cycles) changes AF, BC, DE, HL, IX

Then `CALL rom_beep` works like any other call. The registers in the line are information for you, the
debugger and the ZC compiler. The assembler does not load or save them.

[spectrum48.inc](../examples/assembler/spectrum48.inc) has some routines of the original ROM. While you use
that ROM with interrupts on, leave `IY` unchanged.

To offer your own routines to other programs, write `export` in front: `export routine print_text`.
`--header` then creates such a file.

## Errors

    hello.asm:12: error: the jump is too far: 140 bytes, JR reaches 127

The assembler reports as many errors as possible in one run. It writes no files if there are any.

The assembler never changes or removes instructions that you wrote. The only exceptions are the ones
you ask for: `jump` and `optional`.

## All statements

| Purpose | Statements |
|---|---|
| Data | `byte`, `word`, `text`, `zero_text`, `counted_text`, `marked_text`, `space`, `strings` |
| Files | `include`, `include_binary` |
| Placement | `org`, `align`, `pad_to`, `section`, `relocate` |
| Structure | `const`, `routine`, `optional`, `struct`, `end` |
| Control | `if`, `else`, `repeat`, `macro`, `assert`, `jump` |
| Other programs | `extern`, `export` |
| Written by the ZC compiler | `line "FILE", NUMBER` |
