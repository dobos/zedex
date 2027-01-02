# The assembler `zasm`

`zasm` translates Z80 assembly into machine code for the ZX Spectrum and other Z80 computers.

> **Not available yet:** `relocate`. `zasm` says so if you use it, and its details may still change.

New to the Z80? Read [z80.md](z80.md) first. It also lists all instructions.

## A first program

Save this as `hello.asm`:

    ; Print a text with the original ROM.
    include "basic48.inc"       ; names in the ROM, such as CHAN_OPEN

    org 0x8000

    main:
        LD A,2              ; the upper screen
        CALL CHAN_OPEN      ; ROM: select where to print
        LD HL,message
    .next:
        LD A,(HL)
        OR A                ; is it the 0 at the end?
        RET Z
        RST PRINT_A_1       ; ROM: print the character in A
        INC HL
        JR .next

    message:
        zero_text "Hello!\n"

It is also in [examples](../examples/z80/spectrum/basic48/hello.asm), together with `basic48.inc`. Assemble it and make a tape file:

    zasm hello.asm --tap hello.tap

After `cargo build --release`, the program is `target/release/zasm`.

Then load it with the debugger command `tape run hello.tap`. [debugger.md](debugger.md) explains how to start
the emulator.

[messages.asm](../examples/z80/spectrum/basic48/messages.asm) shows sections, routines and structures. A larger example,
[demo.asm](../examples/z80/spectrum/basic48/demo.asm), uses nearly everything.

## Options

    zasm FILE [OPTIONS]

| Option | Writes |
|---|---|
| `--output FILE` | the machine code; sections with a file of their own go to the same directory |
| `--tap FILE` | a tape file with a BASIC loader, which starts the program at the label `main` |
| `--listing FILE` | addresses, bytes, T-states and source, line by line |
| `--debug-file FILE` | names and source lines for the debugger; with the name of the program and the ending `.dbg`, it is loaded together with it |
| `--header FILE` | everything marked with `export`, for use in other programs |
| `--sizes` | the size of each routine and the space left, on the screen |

All sources are assembled together: name the main file, and it includes the others. There is no linker.

- Without options, `zasm` only checks the program and prints its size and addresses.
- The machine code goes from the lowest to the highest address used, with 0 in the gaps.
- For a tape, the program must begin at `0x5E00` or higher, because the BASIC loader is below.
- In the listing, a time such as `12/7` means: 12 T-states if the jump happens, otherwise 7.
- A `+` behind the line number marks a line that `zasm` inserted: from a macro or repetition, or a stored text.
- `--sizes` has no file name. It lists the largest routines first, and also the optional ones that were left out.

## Lines

    label:  INSTRUCTION operands    ; comment

- One statement per line. All parts are optional, but a label always needs its colon.
- Spaces and tabs separate words and have no other meaning. Indent as you like: no statement has to
  begin in a certain column, and a tab counts like one space.
- Lines can end as on Linux (LF), Windows (CRLF) or old systems (CR). This is recognized automatically,
  even if a file mixes them.
- **Comments can contain any characters**, in UTF-8 or an older encoding. Everywhere else only ASCII is
  allowed. An invisible UTF-8 mark at the start of a file is ignored.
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
- A name can be used before the line that defines it, except in `org`, `align`, `pad_to`, `space`, `if`, and
  in the first line of a section or structure.
- A **local label** begins with a dot and belongs to the routine around it, or else to the label above it.
  Each routine can have its own `.next`.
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
| `text "Hello", 13` | `DM`, `DEFM`, `.ascii` | only the characters |
| `zero_text "Hello"` | `.asciz` | characters, then 0 |
| `counted_text "Hello"` | `.ascic` | the length as a byte, then the characters |
| `marked_text "Hello"` | `.ascim` | characters, the last one with bit 7 set |
| `space 100` | `DS`, `DEFS` | 100 bytes with 0; `space 100, 0xFF` for another value |
| `include_binary "font.bin"` | `INCBIN` | the contents of a file |

Both forms can be mixed. `NAME EQU 5` is the classic form of `const NAME = 5`. `DB` also accepts text.

### Text

- In quotes, `\n` is a new line of the Spectrum (13), `\"` a quote, `\\` a backslash and `\x7F` any code.
- Only ASCII characters are allowed. On the Spectrum, `\x60` is the pound sign and `\x7F` the copyright sign.
- A letter directly in front of the quotes selects how the text ends: `z"Hello"` with 0, `c"Hello"` counted,
  `m"Hello"` marked. So `byte 5, z"Hello", z"World"` stores two texts that end with 0.
- In data, a text without a prefix is only its characters.
- `LD HL,"Hello"` stores the text somewhere else, ending with 0, and loads its address. Prefixes
  work here too. The statement `strings` says where these texts go; without it, they go to the end of the
  section that uses them first.
- **Equal texts are stored once**, however often `LD HL,"Hello"` appears in the program. So do not change such a
  text while the program runs. Texts in data, such as `.asciz "Hello"`, are always stored where you write them.
- `default_text counted` changes what `LD HL,"Hello"` without a prefix stores, up to the end of this file. Files
  that it includes are not affected. Possible are `plain`, `zero`, `counted` and `marked`; without the
  statement it is `zero`. Data is not affected.
- `'A'` is a number, `"A"` is a text.

## Placement

| Statement | Effect |
|---|---|
| `org 0x8000` | continue at this address |
| `align 256` | fill up to the next multiple of 256 with 0 |
| `pad_to 0x0038` | fill up to this address with 0; an error if it is already behind |
| `include "file.asm"` | insert another source file; its path is relative to the file with this line |

The Z80 needs no alignment for words. `align` is for fast tables and the interrupt table of mode 2.

### Sections

A section is an area of memory with a limit. Use sections to keep code and variables apart:

    section code, start = 0x0000, size = 0x4000
    section variables, start = 0x8000, size = 0x0200, extern

    section variables           ; switch to it
    score:  space 2

    section code
        LD HL,(score)

- The first line for a section defines it and needs `start` and `size`. Later, its name alone switches to
  it, and the code continues where the section was left.
- `org` must stay inside the current section. Without any section, the whole memory is available.
- It is an error if a section becomes too full.
- `extern` is for variables: the names get addresses, but nothing is written to the file. Only `space`
  without a value is possible there. **The memory
  has no defined contents at the start**, so the program must set it.
- In the file, gaps between sections are filled with 0.

**Fixed addresses inside of a section:** with `place`, a part of it has its own address, and the rest goes around it.

    section code, start = 0x0000, size = 0x4000

    place 0x0038                ; exactly here
    proc on_interrupt
        EI
        RET
    end proc
    end place

    place                       ; anywhere in the section
    proc print_text
        ...
    end proc
    end place

- Without an address, it goes to the first gap that is large enough, in the order of the source. It stays in one piece.
- Lines outside of any `place` follow each other from the start of the section, as always. They do not jump over a
  fixed address: if they reach it, that is an error.
- `place` cannot be in a `proc`, and `org` and `section` cannot be in a `place`.
- `--sizes` counts the gaps as free.

**If it may be too long for its address:** with `jump`, a jump at the address is enough.

    place 0x0038, jump
    proc on_interrupt
        ...
    end proc
    end place

- If it fits, it is exactly there, and there is no jump.
- If not, there is only `JP on_interrupt`, and the lines go to the first gap that is large enough. Others can use the
  bytes behind the `JP`.
- The room ends at the next fixed address, or with the section. Without `jump`, it is an error if there is too
  little.
- The `JP` goes to the first byte of the `place`. In the listing, it has a line of its own with a `+`.

**Parts that are loaded later** get a file of their own:

    section level1, start = 0xC000, size = 0x2000, file = "level1.bin"
    section level2, start = 0xC000, size = 0x2000, file = "level2.bin"

- All other sections go to the file of `--output`. The parts are written next to it.
- Sections in different files can use the same addresses. The assembler does not notice if the program
  uses a part that is not loaded.
- `sizeof(level1)` is the number of bytes to load.
- With `--tap`, these parts follow the main program on the tape, in the order of the source. Each is one
  block without a header, and the program loads it itself:

        LD IX,0xC000            ; where to load
        LD DE,sizeof(level1)    ; how many bytes
        LD A,0xFF               ; a data block
        SCF                     ; load, do not compare
        CALL 0x0556             ; ROM: carry is set if it worked

## Routines

    proc print_text
        ...
    .next:
        ...
        RET
    end proc

`proc` stands for *procedure*. It is like a label, but the assembler also knows where the routine ends.
Local labels cannot be used outside, and `sizeof(print_text)` is the number of bytes. `proc` creates no
code: `RET` is up to you.
A routine cannot contain another one.

The registers can be added as information for people and for `--header`:

    proc print_text (HL text) changes AF, HL
    proc find_end (HL text) returns HL end, F found changes A

- In the brackets: the registers that the routine expects, each with one word for its meaning.
- Behind `returns`: the registers with results, in the same form. `F` stands for a flag.
- Behind `changes`: all others that are different afterwards.

The second set has an underscore there: `BC_`, `DE_`, `HL_`, `AF_`. In instructions, `EX AF,AF_` is the same
as `EX AF,AF'`.

Each part can be left out if it is not known.

`optional proc NAME` is left out if nothing uses it. This suits files with useful routines that are
included as a whole.

- A routine is used if its name, or a label in it, appears in code that is part of the program.
- `export optional proc NAME` always counts as used.
- Lines that are left out are not checked, so errors in them only appear when something uses the routine.

## Structures

    struct Note
        pitch:  word
        cycles: word
    end struct

- `Note.cycles` is the offset of the field, here 2, and `sizeof(Note)` is 4.
- Fields are `byte`, `word` or `space N`. No gaps are inserted.
- `struct Frame = -2` lets the offsets begin at -2, for local variables on the stack.

Use them with `IX`: `LD L,(IX+Note.cycles)`. A structure is only a set of numbers. To reserve memory for
one, write `space sizeof(Note)`. A structure can contain `if`, but no other statements.

## Conditions, repetition and macros

    if DEBUG
        CALL show_registers
    else
        NOP
    end if

    repeat 8, index             ; index counts from 0 to 7
        byte index * index
    end repeat

    macro wait_frames count
        LD B,count
    .wait:
        HALT
        DJNZ .wait
    end macro

        wait_frames 50          ; inserts the lines above, with B = 50

- Every block ends with `end`. If one is missing, the error names the line where the block begins.
- You can write behind `end` which block ends: `end if`, `end proc`, `end struct`, `end macro`, `end repeat`,
  `end relocate`. The assembler then checks that it is this one. This helps when blocks are nested.
- A block must end in the file where it begins.
- The assembler evaluates `if` while it translates. It is not a test at run time. Lines that are left out are
  not checked.
- A macro must be defined above its first use.
- A macro parameter is a whole operand: a number, an expression, a register or a text. Each use needs a
  value for every parameter.
- An expression stays together: with `size * 2` in the macro and `1 + 2` as `size`, the result is 6.
- Local labels in a macro or repetition are new each time. The local labels around it can also be used.
- Macros can use other macros, up to 16 levels deep.
- An error in a macro shows the line in the macro, and then the line that uses it:
  `demo.asm:42: error Z0204: 300 is not a byte, -128 to 255 (used in demo.asm:79)`.
- The number behind `repeat` must be known at this place. 0 leaves the lines out.
- Each use inserts the code again. For longer code, a routine saves memory.

`assert $ <= 0x0038` is an error if the condition is not true. The message shows both values.

## Jumps

`JR` is 1 byte shorter than `JP` but reaches only about 127 bytes. If it is too far, you get an error.
`jump target` or `jump NZ,target` chooses `JR` if it reaches and otherwise `JP`.

If the target is too far for `JR`, there is a warning, because the jump is longer than you may expect:

    hello.asm:12: warning Z1001: the target is too far for JR, so this jump is a JP; write JP if that is intended

There is no warning for the conditions `PO`, `PE`, `P` and `M`, which `JR` does not have.

## Code that is moved before it runs

Not available yet.

    source:
    relocate 0x9000
    proc fast_copy
        ...
    end proc
    end relocate
    const SIZE = $ - source

The code is stored where it stands, but its labels are those for address `0x9000`. The program copies it
there with `LDIR` and then calls `fast_copy`.

## Calling routines of the ROM

A header describes routines that exist elsewhere:

    extern BEEPER = 0x03B5 (HL pitch, DE cycles) changes AF, BC, DE, HL, IX

Then `CALL BEEPER` works like any other call. The registers in the line are information for you, the
debugger and the ZC compiler. The assembler does not load or save them.

[basic48.inc](../examples/z80/spectrum/basic48/basic48.inc) has the most useful routines of the original ROM, all
system variables and the control characters for colors and positions:

    include "basic48.inc"

        LD A,2                  ; the upper screen
        CALL CHAN_OPEN
        LD A,'!'
        RST PRINT_A_1

- It stores nothing in your program. The names are those of the
  [Complete Spectrum ROM Disassembly](https://skoolkid.github.io/rom/), which explains every routine.
- For other routines, look up the address there and write an `extern` line of your own.
- Leave `IY` unchanged while you use this ROM or its interrupts. The file lists the other rules.

To offer your own routines and constants to other programs, write `export` in front:

    export proc print_text (HL text) changes AF, HL
    export const LIMIT = 24
    export table                ; something defined elsewhere

`--header` then creates such a file.

## Errors

    hello.asm:12: error Z0203: the jump is too far: 140 bytes, possible are -128 to 127

Each error and warning has a number that never changes. [messages.md](messages.md) lists all of them.

The assembler reports as many errors as possible in one run. It writes no files if there are any.

A **warning** does not stop it: the files are written. There are two:

- `Z1001`: a `jump` that is too far for `JR`
- `Z1002`: a text of an instruction that is stored in a section with a file of its own, but also used from elsewhere,
  because this file may not be loaded. `strings` puts all texts into a section of your choice.

The assembler never changes or removes instructions that you wrote. The only exceptions are the ones
you ask for: `jump` and `optional`.

## All statements

| Purpose | Statements |
|---|---|
| Data | `byte`, `word`, `text`, `zero_text`, `counted_text`, `marked_text`, `space`, `strings`, `default_text` |
| Files | `include`, `include_binary` |
| Placement | `org`, `align`, `pad_to`, `section`, `place`, `relocate` |
| Structure | `const`, `proc`, `optional`, `struct`, `end` |
| Control | `if`, `else`, `repeat`, `macro`, `assert`, `jump` |
| Other programs | `extern`, `export` |
| Written by the ZC compiler | `line "FILE", NUMBER`: the source line of the code that follows, for the debug file |
| Written by the ZC compiler | `debug_type NUMBER, "TEXT"`: a type of the source, for the debug file |
| Written by the ZC compiler | `debug_variable "NAME", TYPE, address, VALUE`: where a variable is from here on; also `frame` and `reference`, for a distance from `IX`, and `nowhere` |
