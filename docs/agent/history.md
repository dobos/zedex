# How zedex came to life

The way from an empty directory to a compiler that understands its own language, 25 to 28 December 2026, in the order in which it happened.
Numbers such as D29 lead to [decisions](plan/decisions.md).

| Day | What was built |
|---|---|
| 25 Dec | Plan, CPU, the original ROM boots, debugger, `zdb`, ULA and keyboard, display in the browser |
| 26 Dec | Games from tape, the assembler, saving and loading, debugger with source lines, the VS Code extension; the first talk about ZC |
| 27 Dec | The language ZC, its lexer, parser, `#` lines and imports; names and types |
| 28 Dec | Expressions, statements, attributes, sections, registers; the first part of lowering |

## 1. The emulator (25 December)

**The start.** The goal was a new 16K ROM with a language of its own. The first question was the order of work. Compiled code can only be tested by running it, so the emulator came first, then
assembler and compiler, and the ROM last (D1).

**How it grew**

1. **CPU first.** All instructions with flags and exact times, checked with ZEXDOC, ZEXALL and 16040 single instructions, before any ROM was tried. A mistake in the CPU is much easier to find there.
2. **Booting the ROM** with only ROM and RAM, no ULA. The proof was a picture of the copyright screen (D24).
3. **Debugger** instead of the ULA, as the owner wished (D28).
4. **ULA and keyboard**, then a **display in the browser** with its keyboard, and `--speed real` or `full`.
5. **Tapes** (26 December): the emulator steps in where the ROM loads and saves, so games run without the sound of a tape (D53).

**The important questions**

| Question | Outcome |
|---|---|
| C, C++ or Rust? | It began with C, then C++20. The wish for unit tests in VS Code led to the owner's question "What if we wrote it in Rust?" Rust since then (D2) |
| A Spectrum, or any Z80 machine? | Any. The Spectrum has its own namespace, and each machine is a program of its own that shares the libraries (D21, D29) |
| How is hardware added? | Everything plugs in through one interface for interrupts, ports and memory, also what is invented later. A machine is a Rust file, so a change means compiling again (D23, D25) |
| Is every instruction one step? | The result, yes; the time is counted exactly in T-states (D2c) |
| Where do the tools of the debugger live? | In the emulator. `zdb` only sends lines, so it works with every machine (D30) |
| How does one see the screen? | A small web server of our own, for any video device. A window with graphics hardware may come later (D31) |
| Real speed or full speed? | Both. Real for playing, full without pictures for developing the ROM (D36) |

## 2. The assembler (26 December)

**The start.** VS Code was nearly next. The owner chose the assembler, which looked easier and was needed first (D37). An explanation of the CPU, [z80.md](../z80.md), was written on the way.

**How it grew**

1. **Instructions, data, names, listing.** Checked against the original ROM: disassembled, assembled again, and all 16384 bytes were the same. No independent assembler was used; emulator and documents were the reference.
2. **Sections, texts, routines,** and names in the debugger.
3. **Comfort:** macros, `jump`, optional routines, stack offsets with names.
4. **Around it:** fixed numbers for all messages (D63), `!command` and local files in `zdb` (D65), then stepping by source line (D66, D67).

**The main questions**

| Question | Outcome |
|---|---|
| Old or modern notation? | Both names for data, but labels always with a colon, and blocks end with `end` (D39, D42, D51) |
| How does a text end? | Four forms. Plain data has only its characters, `LD HL,"text"` ends with 0 as in ZC. Equal texts are stored once (D40) |
| May the assembler hide code? | No, only named offsets, scopes and `PUSH` of several registers (D41) |
| How does one decide where code goes? | Sections with a start and a size, each with a file of its own if needed. The ROM needs fixed addresses, and slow memory has to be avoided |
| Code that changes itself, or moves? | Collected as ideas for the compiler, not built yet |
| Where do names of the ROM come from? | From the known disassembly, for the assembler and the debugger (D52) |

**VS Code came before the compiler** after all (D66). *Zedex Studio* got colours, a viewer for screens, building and debugging. The emulator speaks the protocol of VS Code itself, so there is no translation through `zdb` (D71).

## 3. The compiler (26 December until now)

### The design

It began with sample programs in a language that did not exist yet, then a list of questions, each with contrasting options from which the owner chose. The reasons are in [zc_design](plan/zc_design.md).
Four ideas shaped nearly everything:

- **"We are going for speed."** `u8` is calculated with 8 bits, unlike in C and C# (D160). The language itself describes how the routines of a ROM are called, instead of glue in assembly (D126).
- **Consistent with C# in what is checked, with C in how numbers are widened** (D176). And C code should be easy to convert.
- **Learning.** Compilation is complete without optimization, and optimizations are separate files (D45). One step at a time, explained and read before the next (D93).
- **The Z80 is isolated,** so the general part knows no register (D92).

**The important discussions**

| Topic | The way to the decision |
|---|---|
| Should ZC run on the Spectrum itself? | At first the language was meant to allow it (D46). A day later: no, only on the PC (D79). That freed it from short names and from declaring everything in advance |
| Hints: how to write them? | Own words, then `[[at(...)]]` as in C23, then `[at(...)]` as in C# (D108). They say how something is translated, never what it means |
| `#` or keyword? | `#` decides which text is compiled, keywords say what is in the program (D107). So `import` and `section`, and no macros |
| `switch` | C# instead of C: no silent running into the next case, but `goto case` (D122) |
| Several results | `out` as in C#, each in a register (D123). `in` for what is only read (D137) |
| Assignments as values | First forbidden (D73), then allowed as in C# (D146) |
| Bytes behind a call | The calculator of the ROM reads its commands at the return address. It became a third place for arguments (D127), today `[atreturnaddress]` (D212) |
| Numbers with a fraction | Turning expressions into commands of the calculator was "a compiler within the compiler" and was dropped. `f5` is a struct of a library, and its operators call functions such as `add_f5` (D128, D129) |
| 8 or 16 bits | The longest one. 8 bits by default, a cast for 16, a warning where bits may be lost, and `#pragma wide on` for code from C (D160 to D164) |
| `u16` with a signed number | An error for one evening (D174), then as in C (D175), with an optional warning (D177) |
| What a function needs | As in C#: no missing `return`, no variable without a value. A pragma for each, for code from C (D178, D179) |
| Errors of the ROM, `volatile` | No `try` and `catch` for now (D202). No `volatile`: the compiler is to find these variables itself (D205) |
| `[banana]` | A valid attribute that does nothing except give a warning (D191) |

### The building

| Step | Content | How it was checked |
|---|---|---|
| 1, 2, 3 | Lexer and parser, written by hand; the grammar as a document | Order of operators against GCC; random programs from the grammar |
| 4 | `#define`, `#if`, `import` | Tests for each part |
| 5a to 5c | Names, types, constants | Sizes and names against GCC |
| 5d | Types of expressions, conversions | Random calculations against GCC; it found no difference that had no warning |
| 5e | Is this place reached, does this variable have a value? | 8000 random functions against a second method |
| 5f | Attributes, sections, registers | Wrong programs for each message |
| 6a | Statements with their typed expressions, ready for lowering | No statement of the samples gets lost |
| 6b | Calculations as simple steps, and an interpreter that runs them | 2880 random functions against GCC |
| 6c | Conditions, loops and `switch` as jumps between blocks | 3120 random functions against GCC |
| 6d-1 | Arrays and pointers as calculations with addresses | 12,000 random functions against GCC |
| 6d-2 | Structs, copied in one step | 9000 random functions against GCC |
| 6e-1 | Calls with several results, structs as arguments and results | 11,000 random functions against GCC |
| 6e-2 | Operators between structs, bytes behind a call, `asm`, a warning if a result is written over an argument | 5760 random functions against GCC |
| 6e-3 | Function pointers: `function void Handler(u8 key);` | 11,760 random functions against GCC |
| 7a | Stack frame and calculations as instructions of the Z80 | 10,240 random functions on the emulator against the interpreter |
| 7b | Comparisons and jumps: `if`, `while`, `for` | 4333 random functions, the same way |
| 7c | The writer: sections, start values, a tape. The first program runs | 36 random programs on the emulator, and stripes of colours on the Spectrum |
| 7c+ | The debugger goes through the lines of ZC and shows and changes variables by name, also in VS Code | Steps, places and values in tests, also on the Spectrum |
| 7d | Random programs as a permanent test; temporary values share places in the frame | 5000 random functions on the emulator, 1200 against GCC |
| 8 | A table of what each instruction reads and changes, and a verifier that follows the contents of all registers | All 1144 instructions against the emulator; mistakes on purpose |
| 9a | Functions call each other, with several results and recursion | Random programs with functions that call each other, on the emulator and against GCC; a picture of triangles on the Spectrum |
| 9b | Registers from the source: routines of the ROM print text and numbers, draw and beep | Random registers in random programs; routines written by hand; the text on the screen |
| 9c-1 | `*`, `/` and `%` with a library in ZC and assembly | All pairs of bytes against Rust; random programs; a table and prime numbers on the Spectrum |
| 9c-2 | Calls through function pointers | Random programs; four breaks on purpose; four curves on the screen |
| 9c-3 | Libraries for platforms, `--platform`; library and examples in a new order | The same machine code before and after, except for functions that are left out now |
| 9c-4 | `switch` as comparisons or as a table of addresses | Random programs; five breaks on purpose; the months on the screen, and `game.zc` can be played for the first time |
| 9c-5 | Structs and lists: copying, passing by value, results | Random programs, now with structs, on the emulator and against GCC; six breaks on purpose; a table of scores that is sorted on the screen |
| 9c-6 | Texts: first the types `str` and `const str` | The same steps as with `char[20]` and `const char*`; names and titles on the screen |
| 9c-6 | Texts: `str` as a parameter and result, with a hidden size | The same steps as with address and size passed by hand; results from assembly code on the emulator; a cut-off name on the screen |
| 9c-6 | Texts: copying, `+`, `+=` and `==`, with a library in ZC and assembly | Random programs whose texts are also calculated in Rust, in the interpreter and on the emulator |
| 9c-6 | Texts: values in texts, `$"n = {n}"`, written directly where they belong; stars for numbers that do not fit if one wants them | The same random programs, now with numbers; all 65,536 numbers with 16 bits; 20 breaks on purpose |
| 9c-6 | Strings: formats and widths, `{n,5:D3}`, and `print($"...")` in pieces or through a buffer, whatever needs less memory | Random programs with both ways, on the emulator and in the interpreter; all kinds of strings on the screen |

There were pauses for order in between: unit tests moved to directories of their own (D156), and a try to improve the layout of `rustfmt` was given up.

## Where we are

The compiler understands a program and finds its mistakes. It turns the whole language into simple steps, which a small interpreter can run (D217). Calculations, conditions and loops become instructions of the Z80, and on 28 December the first program ran from a tape: stripes of colours that move over the screen, then `0 OK`. Functions can call each other, and draw triangles by recursion. Then the first text appeared: `Hello from ZC!`. Soon after, a program printed prime numbers. Next: a second look at the generated code. After that come numbers with a
fraction, the rest of the hardware, and the ROM, which is what all this is for. See the [roadmap](plan/roadmap.md).
