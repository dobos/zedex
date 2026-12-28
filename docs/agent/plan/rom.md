# ROM and language

Status: draft for discussion. The language itself is mostly undecided; see
[decisions](decisions.md).

The first ROM is described in [rom_zest](rom_zest.md). It is newer than the budget, font and language proposal below.

## Fixed points in the hardware

- `0000` reset; `0008-0030` `RST` entry points; `0038` frame interrupt (IM 1);
  `0066` NMI.
- The I register must stay outside `40-7F`: on real machines, values pointing into
  contended RAM disturb the display.
- Keyboard reads must mask bits 5-7. The idle level of bit 6 differs between
  board issues.
- Tape routines run with interrupts off, from ROM, with timing-counted loops written
  in assembly.

## Hooks for a debugger on real hardware

Planned from the start, because there are only eight `RST` addresses. The ROM contains no debugger, only two
ways into one that is loaded into RAM:

1. **One `RST` is reserved for breakpoints.** It jumps through an address in RAM. A debugger puts this one-byte
   instruction in place of another one. This works only for code in RAM. Which `RST` it is, is open; not
   `0038`, which is the interrupt.
2. **The NMI at `0066`** jumps through an address in RAM too, for a button on an add-on. The routine in the
   original ROM has a bug: it jumps only if the address is 0, which is a reset.

- Without a debugger, both have a harmless default: the NMI returns, the breakpoint reports an error.
- The hooks change no registers before the jump, so that the debugger sees the true state.
- The emulator needs none of this: its debugger watches the machine from outside, also in ROM.
- Later, and only as an idea: a small program in RAM that lets `zdb` on the PC debug a real Spectrum. The 48K
  has no serial port, so this needs an add-on such as the Interface 1.

Stopping a program of the language with BREAK, looking at variables and going on is a matter of the
interpreter and does not use these hooks.

## ROM budget

First guesses, to be replaced by measurements. K = 1024 bytes.

| Part | K |
|---|---|
| Vectors, reset, interrupt, errors | 0.3 |
| Font (96 characters x 8 bytes) | 0.75 |
| Screen console | 1.0 |
| Keyboard | 0.6 |
| Line editor | 1.0 |
| Tape | 1.0 |
| Graphics and sound | 1.0 |
| Tokeniser and bytecode compiler | 3.0 |
| Bytecode interpreter | 2.5 |
| Integer arithmetic, number input and output | 1.5 |
| Strings and memory management | 1.0 |
| Messages | 0.5 |
| **Total** | **14.15** |
| **Reserve** | **1.85** |

Floating point would cost roughly another 1.5K or more and use most of the reserve.

## RAM

The display takes 6912 bytes, leaving 42240 (41.25K) for system variables, program,
bytecode, variables, heap and stack. Interpreter state that is used heavily should sit
at `8000` or above, which is not contended.

## Tape format

Proposal: use the original pulse timings, checksum and block structure. Existing tape
tools and TAP files then work unchanged. Our program files use their own type code.

## Font

A newly drawn font. The original ROM and its font are copyrighted, so nothing is copied
from them.

## Language: starting proposal

To give the discussion something concrete:

- Structured and imperative: blocks, `if`/`while`/`for`, procedures with local
  variables. No line numbers and no `GOTO`.
- Typed letter by letter, not by keyword keys as in Sinclair BASIC.
- Line-oriented syntax that reads well in 32 columns.
- Immediate mode: a statement typed at the prompt runs at once.
- The program is stored as tokenised source. `RUN` compiles it to bytecode for a small
  stack machine. Compared with interpreting tokens directly, this is faster and finds
  syntax errors before running, but uses RAM for both forms.
- 16-bit integers, strings and arrays at first.

Illustration only:

    proc stars(n)
      for i = 1 to n
        plot rnd(256), rnd(176)
      end
    end

    stars(100)

## Topics to discuss with the language

- How far it goes beyond ZC, and what it hides from the programmer.
- Layout of arrays: padding to powers of two, or one array for each field. See
  [optimizations](optimizations.md).
