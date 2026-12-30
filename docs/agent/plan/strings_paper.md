# Strings without a heap: is it new?

Notes for a possible paper about strings in ZC. The compiler has a [simple rule](../../zc-strings.md) (D288), and the detailed design is a [proposal](../../zc-strings-proposal.md). It is on the to-do list (D287). A paper does not
mean that all of it will be implemented. Links are in [sources](../../sources.md).

**How reliable this is:** only the paper on destination-passing style was read. Everything else is known from
summaries of web searches on 2026-12-30. "Not found" means "not found in about 20 searches", not "does not exist".

## Already known

| Our idea | Earlier |
|---|---|
| The caller provides the memory for a result | Destination-passing style; its authors call it folklore if the size is known. Fortran |
| Pieces are written directly behind each other into the target | `TryWrite` in C#, `STRING` in COBOL |
| The compiler builds parts of a joined value at their final place | Futhark (2022), for arrays |
| Each piece returns where the next one goes on | `seprint` in Plan 9 |
| Longest size from the types of the values | Ada, GCC (warnings for `sprintf`), C++ proposal P1228 |
| Cutting off as defined behaviour | Ada, COBOL, Siemens S7-SCL |
| A second buffer if the target is also read | Fortran 90, PL/I. Zig leaves it to the programmer |
| Each value is calculated at its turn | Java and .NET both had to deal with changes of this order |

## The paper on destination-passing style

| | There | Here |
|---|---|---|
| Size of a result | exact, calculated before the call | only the longest size; the real length depends on the characters |
| Result that depends on the contents (`filter`) | not possible, or calculated while running | the normal case |
| Two branches with different sizes | error | the larger one counts |
| Not enough space | cannot happen | defined: the rest is cut off |
| Where the next piece goes | not discussed; each array has its own place | known only when the piece before is finished, so it is returned |
| Target is read at the same time | cannot happen: no variable is ever changed | must be solved |
| Meaning and proof | left as future work | also missing |

## What could be new

No source was found for these. The first is the most promising.

1. **Which functions can write directly into a target that is too small?** Exactly those where the cut
   result is the beginning of the full result. Joining keeps this property, so it holds for a whole string expression
   if it holds for each piece. Then the space that is left can be handed down through any number of calls, and the
   result is the same as building everything and cutting at the end. Stars and alignment to the right do
   not have the property, and need to know where they began. This could be stated and proved.
2. **Functions with a string as their result as pieces of a larger string**, compiled once, without knowing the
   target, its size or whether they are the first piece.
3. **The combination** in a language with variables that change: longest size from types, direct writing, defined
   cutting, and a rule for second buffers that one can see in the line itself.
4. **The price on an 8-bit processor**: two registers (`HL` and `A`) carry the whole agreement.

## When is it worth a paper?

The owner's measure: even if each piece has been described before, a compiler that combines them for
string interpolation can be a paper, if this combination is new. So the search must look for the *combination*, and not
only for the pieces.

## What to read

First where compilers are developed most actively (owner): C#, Rust and GCC. The names below come from general knowledge
or search summaries and have to be checked. For each: what is known when compiling, where the pieces are written, what
happens without enough space, what happens if the target is read.

| Where | What to look at |
|---|---|
| C# | how Roslyn translates `$"..."`; `DefaultInterpolatedStringHandler` and how it guesses the size; `TryWrite`; the design notes for C# 10; order of the values |
| Rust | `format_args!` and what the compiler joins in advance; `fmt::Write`; `heapless`, μfmt; how results are written directly into a variable, and the pass "destination propagation" |
| GCC | `gimple-ssa-sprintf.c` (longest output); `tree-ssa-strlen` (`strcpy`, `strcat`, `stpcpy`); return slot optimization; `ipa-modref` (what a function reads and writes); array temporaries of gfortran |
| Others | Futhark 2022 and the thesis; Zig; Swift; `format_to_n` of C++; character assignments in Fortran and PL/I compilers |
| Theory | Minamide 1998, Larus 1989, Dybvig 1990, Bagrel and Spiwack 2025; papers that cite the one on destination-passing style |

## The deep analysis

The compiler can stay simple and look only at the line. For a paper, the deep analysis is needed at least for comparison: how
often does the simple rule miss an overlap, and how many second buffers does each rule make?

The analysis itself is not new. "Which variables does a function read, with all functions that it calls?" is
known since about 1979 (Banning; Cooper and Kennedy 1988), and GCC does it in `ipa-modref`. Functions on a circle of the call graph are part of it: begin
with "reads nothing", add up, and repeat until nothing changes, or treat the whole circle as one function.

## What a paper needs

1. The reading above, instead of summaries.
2. A small language on paper with its meaning, and the proof for point 1.
3. Measurements against `sprintf` of SDCC and z88dk: bytes of code, memory, time. Also on one processor
   that is still sold (AVR or Cortex-M0), or the result is only interesting for old computers.
4. Programs of a realistic size, not only single lines.

## Measured so far

Today's compiler, `other` is `Ada`, `wrap` returns a `str[10]`. Bytes are for the whole test program with its
library routines.

| | Time | Bytes | Extra memory |
|---|---|---|---|
| `line = "a" + wrap(other);` | 1004 T | 303 | 0 |
| `str[10] t = wrap(other); line = "a" + t;` | 1555 T | 343 | 10 |
| `line = $"{wrap(other)}, {wrap(other)}";` | 2936 T | 397 | 0 |
| the same with two variables | 3343 T | 411 | 20 |
| `line = $"n {measure(other)}";` | 2354 T | 413 | 1 |
| `u8 t = measure(other); line = $"n {t}";` | 2354 T | 413 | 1 |
