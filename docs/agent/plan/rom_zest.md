# Zest: a ROM with a language for general use

Status: draft from discussions with the owner, 2026-12-27 and 2026-12-28. Nothing is built yet, and no code is allowed yet.
What applies to every ROM of ours (hardware, debugger hooks, tape format) is in [rom](rom.md). Where the two differ about the
language, the editor or the budget, this file is newer.

*Zest* is a working name. Other languages have it too: one by Jamie Brandon, and a script language for the security tool ZAP.

## Goals

| Goal | From |
|---|---|
| At least what BASIC can do, with floating-point numbers and mathematical functions | owner |
| Functions with real recursion, fixed-size arrays with several dimensions | owner |
| For general use, not mainly for games | owner |
| Small letters and a full-screen editor. Code is typed letter by letter | owner |
| Compiled to bytecode on the Spectrum, run by a fast interpreter | owner |
| An exercise for ZC: as little machine code as possible | owner |
| 48K first, larger models later | owner |

A second ROM is planned for games: many graphics and sound functions, no floats, no interpreter, only compiled programs. It can share the
code for keyboard, tape and screen.

## The language

    fn primes(max)
      count := 0
      do i = 2..max
        if sieve[i] == 0
          count = count + 1
          k := i + i
          do
            brk if k > max
            sieve[k] = 1
            k = k + i
      ret count

| Topic | Choice | State |
|---|---|---|
| Blocks | Indentation, as in Python. No `:` at the end of the row | Idea of the owner. Replaces curly braces |
| Short form | `if n < 2: ret 1`, also at the prompt: `do i = 0..7: prt(i)` | proposed |
| Endless loop | `do`, left with `brk if i > 5`. This covers `while` and `do while` | agreed |
| Counted loop | `do i = 0..7` | Likely. One bytecode for each pass, and about 11 bytes less source than by hand |
| Keywords and built-in names | At most three letters: `fn`, `ret`, `if`, `els`, `do`, `brk`; `abs`, `sin`, `cos`, `atn`, `asn`; `lin`, `cir`, `ell`, `box` | Wish of the owner. `ell` only if there is space |
| Built-in names are reserved | Their tokens are fixed | proposed |
| Variables | `x := 1` declares, `x = 1` assigns | proposed |
| Types | Known when compiling. Integers of 16 bits by default, `flt` for floats: `fn flt root(flt value)` | **open** |
| `1 / 2` | 0.5, and `div` for whole numbers | **open** |
| Text | Arrays of bytes with a fixed size, so no heap | proposed |
| Continued row | After an operator or a comma, the statement goes on in the next row, whose depth does not count | proposed |

Why not braces: in a sample of 80 rows, 18 held only a `}`, and there are only 24 rows on the screen. The price: rows have to be
shifted when a block is put around them, and a wrong depth can be a valid program with another meaning.

### Printing

    prt("lives {n}\n")            // at the cursor
    prt(10, 5, "score {s:5}")     // column, row; 5 wide

- The compiler splits the text into "print text, print value, print text". Nothing has to be parsed when it runs.
- `{{` is a brace.
- **Open:** colours inside of texts. BASIC shows them as colours in the listing, but with 64 columns two letters share the colours of one
  cell. Idea: `\i2` and `\p6` in the source, one byte each in memory.

## The editor

| Topic | Choice |
|---|---|
| Letters | 4 x 8 pixels, two in each byte of the font. Large letters by doubling the pixels |
| Screen | 64 columns, 24 rows, one of them for status and messages |
| Row | One row of the program is one row of the screen, 63 characters with the indentation. No wrapping, no scrolling sideways (owner) |
| Current row | Plain text in a buffer of 64 bytes |
| Other rows | Tokens, with the depth as a number |
| Conversion | When the cursor leaves the row or the program starts |
| Mistakes | Never keep the cursor in a row. They are reported when compiling |

- Indentation is two spaces for each level. Enter keeps the depth, and adds one after a row that opens a block. Delete at the start of a row takes one
  away. A key shifts rows in or out.
- The editor draws the spaces around signs itself. If a row gets too long, it is drawn without those that are not needed. Numbers stay as they
  were typed, so what fitted once always fits.
- Shifting a row in is refused if it would not fit.

## Tokens

Each keyword, sign and name is one byte. A name is stored once, in a table that grows while typing: an unknown word becomes a new name.

| Values | Meaning |
|---|---|
| 16 | the numbers 0 to 15 |
| about 25 | signs |
| about 50 | keywords and built-in functions |
| 128 | names of the program |
| about 37 | larger numbers, start of a text, further names with two bytes |

Measured with one sample of 80 lines, still with braces:

| Storage | Bytes |
|---|---|
| Text with indentation | 1372 |
| Text without | 1152 |
| 5 bits for a letter | 882 |
| Best code by frequency of letters, calculated | 756 |
| **Tokens with the table of names** | **756** |

- Texts in quotes are not compressed.
- A typing mistake becomes a new name, so the status row shows `new: cuont`. Unused names are removed when saving or when the table is full.
- The numbers of the tokens never change, or a later ROM could not read saved programs.

## The interpreter

- **In ZC:** one function with a loop and a large `switch`, so that the place in the program and the current value stay in registers.
- **An accumulator** instead of a pure stack: `x = y + 1` is "load y, add 1, store x". The stack is for nested expressions and calls.
- **Calls:** arguments become the first local variables of the new frame. The stack is checked for overflow.
- **BREAK:** the interrupt sets a flag, which is tested at jumps backwards.
- **Place of an error:** compile again until the position is reached. No table of lines is needed.
- **Memory:** source below `8000`, which the display slows down; bytecode, variables and stack above.

Estimated dispatch of one bytecode: 110 T-states with a simple `switch`, 60 with an aligned table and no range check. So `zcc` needs this
optimization. Machine code remains for the start, the timing of the tape, and the loops that shift and add the digits of floats, since ZC
does not know the carry flag.

## Floating point

Size in the original 48K ROM, measured from its disassembly, without functions for strings:

| Part | Bytes |
|---|---|
| Add, multiply, divide, normalise | 810 |
| Print a number | 440 |
| Calculator, constants, series | 421 |
| Read a number, convert from and to integers | 328 |
| Compare, sign, logic, `INT` | about 300 |
| `SIN COS TAN ASN ACS ATN` | 199 |
| `EXP`, `LN` | 191 |
| `SQR`, power | 36 |
| **Total** | **about 2.7K** |

The functions are small because they are written in the bytecode of the calculator. Ours can be written in our bytecode. Proposal: 4 bytes
for each number, about 7 digits, as wished for ZC (D78).

## Budget

Guesses, except where measured above. K = 1024 bytes.

| Part | K |
|---|---|
| Vectors, reset, interrupt, errors | 0.3 |
| Font | 0.4 |
| Screen | 1.0 |
| Keyboard | 0.6 |
| Editor | 1.5 |
| Tape | 1.0 |
| Graphics and sound | 1.0 |
| Tokens and compiler | 3.0 |
| Interpreter | 2.5 |
| Numbers with floats, input and output | 3.5 |
| Arrays and texts | 0.4 |
| Messages | 0.5 |
| **Total** | **15.7** |
| **Reserve** | **0.3** |

This is very tight, and only possible if `zcc` makes small code. Ways out: rarely used functions in bytecode, fewer graphics. The 128K has two
ROMs, so the editor with the compiler and the interpreter should be separate parts from the start.

## Next steps

Neither needs `zcc`:

1. About ten sample programs, to test the syntax.
2. A compiler and interpreter on the PC as an experiment, and the core of the interpreter in `zasm`, to measure size and speed.
