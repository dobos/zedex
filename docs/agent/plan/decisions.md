# Decisions

Status: mostly open. Recommendations are proposals until the owner agrees.
Move each item to "Settled", with the date, once agreed.

## Blocks phase 1

| # | Question | Recommendation |
|---|---|---|
| D2b | Debugger transport | TCP on `127.0.0.1`, from the standard library, which also works on Windows |

## Blocks phase 3 (assembler)

| # | Question | Recommendation |
|---|---|---|
| D47 | Hidden code in the assembler, such as calls with arguments in one line | To discuss, see [assembler](assembler.md) |
| D48 | `LD A,{limit: 0}`, a name for a number inside an instruction | Later, together with self-modifying code (owner, 2026-12-26) |

## Blocks phase 6 (hardware)

| # | Question | Recommendation |
|---|---|---|
| D57 | Commands for tapes | `tape play`, `record`, `eject`, `run`, `on`, `off`, in a tool of the `spectrum` crate. Other media get tools of their own. See [media](media.md) |
| D33 | Who holds the memory of the screen? | The video device; on the 48K, the ULA has `4000-7FFF`; on the 128K, one device for ULA and paging has all banks |
| D34 | Characters or pixels for machines with a character generator? | Pixels, drawn with the character ROM |

## Blocks phase 5 (compiler)

| # | Question | Recommendation |
|---|---|---|
| D6 | 8-bit arithmetic without C's promotion to `int` | Yes, with a warning where a result may be cut off |
| D7 | Whole-program compilation, no linker | Yes |
| D22 | How ZC handles the paged memory of the 128K | Open; decide with the ZC design |
| D77 | All other questions about ZC | See [zc_discussion](zc_discussion.md); decisions with their reasons are in [zc_design](zc_design.md) |
| D78 | Floating-point type of ZC | `f4` with 4 bytes everywhere (wish of the owner), the 5 bytes of the original ROM as a separate type (with operators since D129); name `f4` or `f32`; format in phase 5b |

## Blocks phase 7 (ROM kernel)

| # | Question | Recommendation |
|---|---|---|
| D8 | Must existing Spectrum software that calls the original ROM work? | No. Compatible with the hardware, not with ROM entry points |
| D9 | Original tape encoding | Yes |
| D10 | Support 16K machines | No, but detect them and report clearly |

## Blocks phase 9 (language)

| # | Question | Recommendation |
|---|---|---|
| D11 | What is the language for: games, learning, general use? | Owner's choice; it drives D12-D15 |
| D12 | Style: structured BASIC-like, C-like, Forth-like, Lisp-like | Structured BASIC-like, no line numbers |
| D13 | Numbers: 16-bit integer, 32-bit, fixed point, floating point | 16-bit integer first; floating point is discussed in phase 5b of the [roadmap](roadmap.md) |
| D14 | Execution: bytecode or direct token interpretation | Bytecode |
| D15 | Program editing: full-screen editor or line editor | Full-screen if the budget allows; the line editor comes first |

## Settled

| # | Decision | Date |
|---|---|---|
| D1 | Order of work: emulator, then assembler and cross compiler, then ROM | 2026-12-25 |
| D2 | The emulator, assembler and cross compiler are written in Rust. Replaces the earlier choices of C and C++20 | 2026-12-25 |
| D3 | Cargo builds and tests the host tools | 2026-12-25 |
| D21 | The emulator design allows for other Z80 machines, including CP/M with a terminal; the 48K Spectrum comes first | 2026-12-25 |
| D4 | Rust coding style as in [coding-style-rust](../coding-style-rust.md); new-line rules still to come from the owner | 2026-12-25 |
| D18 | Cargo and rustup may use `~/.cargo` and `~/.rustup` | 2026-12-25 |
| D19 | As few external libraries as possible: `png`, and for the debugger terminal `rustyline` (editing, history) and `ctrlc` (pausing) | 2026-12-25 |
| D2c | Exact T-state counting in virtual time, following the timing documentation. Real-time running comes later | 2026-12-25 |
| D20 | Spectrum 16K and up, plain Z80 only: no ZX80, ZX81 or Spectrum Next. +2A and +3 are put aside (the +3 no longer, D309) | 2026-12-25 |
| D23 | All hardware, built-in or added later, plugs in through one device interface: interrupts, ports, and memory that can cover ROM or RAM | 2026-12-25 |
| D25 | A machine is defined in a Rust file; changing hardware means recompiling | 2026-12-25 |
| D26 | Devices show their registers and memory to the debugger. The debugger is designed for later use with ZC symbols and VS Code | 2026-12-25 |
| D27 | The bus leaves room for DMA devices, to be added later | 2026-12-25 |
| D24 | The first session ends with the 48K ROM booted and its copyright screen saved as PNG | 2026-12-25 |
| D28 | The debugger comes before the ULA | 2026-12-25 |
| D17 | The emulator and cross compiler have unit tests that run from VS Code's Testing panel | 2026-12-25 |
| D29 | Every machine is a program of its own; `machine_driver` holds what they share | 2026-12-25 |
| D30 | Debugger tools run inside the emulator. The console program `zdb` is independent of the machines; it sends lines as typed | 2026-12-25 |
| D31 | Live display in a web browser, served by a small HTTP server of our own without external libraries. Any video device can use it. A GPU window comes later | 2026-12-25 |
| D32 | Terminal machines have an emulated UART; the user's own terminal program does the display. `xterm.js` from a CDN is optional | 2026-12-25 |
| D35 | Two kinds of screenshot: the frame of the video device, for every machine, and Spectrum memory decoded as a screen. The 48K also runs without a ULA | 2026-12-25 |
| D36 | `--speed real` or `full`, for all commands. Real is the default with a display. The ROM is developed at full speed without any pictures | 2026-12-25 |
| D16 | Replaced by D31. No user interface now. The paused machine can write its screen to a PNG file. The design leaves room for a separate real-time display tool, possibly over TCP | 2026-12-25 |
| D5 | ZC has locals on the stack, and arguments by value and by reference. Replaces the proposal of locals at fixed addresses | 2026-12-26 |
| D37 | The assembler comes next, before VS Code | 2026-12-26 |
| D42 | The assembler has classic and modern names for data, and string literals | 2026-12-26 |
| D43 | Assembler and ZC compiler run on the PC. Porting them to the Z80 is possible later, if they stay simple enough | 2026-12-26 |
| D44 | ZC stays close to assembly, like an early C compiler but simpler. Features that hide the layout or cost of data belong in the new language | 2026-12-26 |
| D45 | In the ZC compiler, plain compilation is complete without optimizations, and these are in separate files; the code should teach how a compiler works | 2026-12-26 |
| D46 | The syntax of ZC allows a compiler that runs on a 48K Spectrum on top of the original ROM. A subset, Small ZC, may have more restrictions, such as short names | 2026-12-26 |
| D39 | Notation of the assembler as in the [manual](../../assembler.md): labels always with a colon, blocks end with `end` (see D51), any spaces and tabs, all kinds of line ends, other characters than ASCII only in comments | 2026-12-26 |
| D40 | Texts have four forms: only characters, 0 at the end, counted, marked. Without a prefix, data has only the characters, and `LD HL,"text"` ends with 0, as in ZC. Statements `.ascii`, `.asciz`, `.ascic`, `.ascim` beside the long names; prefixes `z`, `c`, `m`; `default_text` in the source changes the form for `LD HL,"text"` | 2026-12-26 |
| D41 | The assembler has named stack offsets, routine scopes and `PUSH` of several registers, and generates no hidden code for now | 2026-12-26 |
| D49 | The assembler is called `zasm`, the compiler `zc`, the debugger console `zdb` | 2026-12-26 |
| D51 | The word that began a block can stand behind `end`, as in `end if`, and is checked then. The keyword for routines is `proc` instead of `routine` | 2026-12-26 |
| D52 | Names in the original ROM are those of the Complete Spectrum ROM Disassembly, in the include file and in the debugger. The debugger finds them next to the ROM file and stays independent of the machine | 2026-12-26 |
| D53 | Loading and saving are served at the routines of the ROM, with a small profile for each ROM, also for our own. Only the standard way; games with their own loader wait for the tape signal. See [media](media.md) | 2026-12-26 |
| D54 | While a program waits for a tape, the machine stands still | 2026-12-26 |
| D55 | When a program saves, the user gets a suggested file name and can change it, in the debugger and in VS Code | 2026-12-26 |
| D56 | Loading and saving are built after step 3 of the assembler, before phase 3b | 2026-12-26 |
| D58 | The profile of a ROM is Rust code, not a text file | 2026-12-26 |
| D59 | Our ROM has hooks for a debugger on real hardware: one reserved `RST` and the NMI, both through addresses in RAM. No debugger in the ROM. See [rom](rom.md) | 2026-12-26 |
| D60 | `jump` gives a warning when the target is too far for `JR` | 2026-12-26 |
| D61 | `relocate` is a step of the assembler of its own, after step 3 | 2026-12-26 |
| D62 | Statements that describe variables and types for the debugger are designed with the ZC compiler, not before | 2026-12-26 |
| D63 | Each error and warning has a fixed number: `Z0203` for `zasm`, `C0203` for `zc`. See [assembler](assembler.md) and [toolchain](toolchain.md) | 2026-12-26 |
| D64 | Loading and saving first work only in the debugger. No dialogs in VS Code or in the browser, no games with their own loader and no contention before ZC. `tape run FILE` replaces `tape FILE` | 2026-12-26 |
| D65 | `!command` runs on the side of `zdb`, never over TCP. Files are on the side of `zdb` by default, also written `local:FILE`; `remote:FILE` is on the side of the emulator. Both are built before ZC | 2026-12-26 |
| D66 | Phase 3b is the debugger with Tab completion, source lines, T-states and macros. VS Code is a phase of its own, 4, before ZC (5). The rest of the Spectrum hardware moves from 4 to 6, and the ROM and all after it move by one. Earlier entries use the old numbers | 2026-12-26 |
| D67 | `step` and `next` stay with instructions; `line` and `nextline` step by source line. `zdb` may send the source and symbol files that belong to a debug file the user has loaded | 2026-12-26 |
| D68 | The debugger gets `up`, `down`, `frame N` and a view of the stack now. Local variables follow with ZC | 2026-12-26 |
| D69 | The VS Code support is a full extension in TypeScript: colors for all our files, a viewer for `.scr`, building and the debugger. It works locally and over SSH. Highlighting comes first | 2026-12-26 |
| D70 | The extension is called *Zedex Studio*, in code `zedex` with the publisher `dobos`. It stays in this repository, in a directory that is not called `vscode` | 2026-12-26 |
| D71 | The emulator speaks the Debug Adapter Protocol itself, in Rust. The text protocol of `zdb` is not used for VS Code. TypeScript follows the style of our Rust | 2026-12-26 |
| D72 | VS Code opens its dialog for files when a program needs a tape, already before ZC. This replaces that part of D64 | 2026-12-26 |
| D38 | Calling convention of ZC: first byte argument in `A`, others in `HL`, `DE`, `BC`, then on the stack; see [assembler](assembler.md) | 2026-12-26 |
| D73 | In ZC, assignments and `++` are statements, not values. Replaced by D146 | 2026-12-26 |
| D74 | ZC writes the whole type in front, as in C#: `u8[32] line`. Source files end with `.zc` | 2026-12-26 |
| D75 | Examples for one machine are in a directory of that machine, `examples/spectrum48/` | 2026-12-26 |
| D76 | ZC is a compiler for every Z80. Arithmetic routines of a ROM are used where they exist | 2026-12-26 |
| D79 | ZC only runs on the PC, never on the Spectrum. This replaces D46, and D43 for the compiler. The rules made for it, such as declaring before use, are open again | 2026-12-27 |
| D80 | ZC: only `x++`, no `++x` (this part is replaced by D146); a `switch` has no fall-through and needs a `default` | 2026-12-27 |
| D81 | Types of ZC: `u8`, `i8`, `u16`, `i16`. `typedef` for standard C comes later | 2026-12-27 |
| D82 | ZC declarations can be in any order | 2026-12-27 |
| D83 | `include` in ZC adds a file once, without namespaces. Settings such as the section end with the file. A name declared twice is an error | 2026-12-27 |
| D84 | ZC has conditions around whole declarations and statements, and `#define` for constants, both handled by the parser. No macros, but constants are calculated at compile time | 2026-12-27 |
| D85 | In ZC, the current section holds for all functions and global variables that follow; nothing is sorted automatically. A section can be named again any number of times | 2026-12-27 |
| D86 | ZC has register hints for local variables, too | 2026-12-27 |
| D87 | `#include "help.zc" in slow` sets the default section of a file | 2026-12-27 |
| D88 | Hints and placement in ZC are attributes as in C23, `[[at(0x1601)]]`; registers use the old keyword, `register(HL)` | 2026-12-27 |
| D89 | `#define` in ZC is always a number, calculated once, not a replacement of text | 2026-12-27 |
| D90 | The basic path of `zc` translates one to one. Calculating calls of `inline` functions with constants is an optimization, not a rule of the language | 2026-12-27 |
| D91 | Register hints of functions are obeyed. A hint of a local variable that cannot be fulfilled is a warning; pragmas and options can make it an error | 2026-12-27 |
| D92 | In `zc`, everything about the Z80 is isolated from the general stages | 2026-12-27 |
| D93 | `zc` is built step by step, and the owner reads each step with its tests before the next one | 2026-12-27 |
| D94 | Placement in ZC is an attribute of a function or variable. No `section` line that holds for all that follows; this replaces that part of D85 | 2026-12-27 |
| D95 | Registers of parameters are attributes, too: `[[register(BC)]]`. This replaces `register(BC)` of D88 | 2026-12-27 |
| D96 | ZC has the comments `//` and `/* */` | 2026-12-27 |
| D97 | Lines with `#` end with the line, without `;`. Sections are defined with `#section`, not with `#pragma`. ZC does not have to be readable for a C compiler | 2026-12-27 |
| D98 | `variables = NAME` is possible for every section; one section is the default. No `#include ... in`, which replaces D87 | 2026-12-27 |
| D99 | A function can stand where a constant is required, if it consists of one `return` with constant parts. The checker finds out | 2026-12-27 |
| D100 | Code that is copied before it runs is compiled for its final address. Copying it is the task of the program | 2026-12-27 |
| D101 | The compiler and its crate are called `zcc`, not `zc` (replaces that part of D49). Files end with `.zc` | 2026-12-27 |
| D102 | Unit tests are in a file of their own, such as `lexer/tests.rs`, not at the end of the code | 2026-12-27 |
| D103 | ZC: local variables also in `for (u8 i = 0; ...)` | 2026-12-27 |
| D104 | ZC: a condition is a comparison or a `bool`, never a number | 2026-12-27 |
| D105 | ZC: comparisons come before `&`, `^` and `\|`, as in C, unlike in `zasm` | 2026-12-27 |
| D106 | ZC: `enum` with start values | 2026-12-27 |
| D107 | ZC: `#` is for what decides which text is compiled, keywords for what is in the program. `section NAME { ... }` defines a section; replaces `#section` of D97. An undefined section is an error, without guards | 2026-12-27 |
| D108 | Hints in ZC have single brackets as in C#: `[at(0x1601)]`. Replaces the notation of D88 and D95 | 2026-12-27 |
| D109 | ZC is not compatible with C, but C code never means something else without an error or warning | 2026-12-27 |
| D110 | ZC: variables can be declared in every block. A name that hides an outer one is an error | 2026-12-27 |
| D111 | ZC has `do ... while` and `condition ? a : b`, the second also in constant functions, but not in `#if` and `#define` | 2026-12-27 |
| D112 | ZC: `import "file.zc";` instead of `#include`, without `in`. `use section NAME;` at the top of a file sets its section | 2026-12-27 |
| D113 | ZC: a `#define` ends with its file, as in C#. A `const` is known in the whole program, and only once | 2026-12-27 |
| D114 | ZC: `import "file.zc"` for files of the project, `import <file.zc>` for libraries in the directories of `-L`. Options `-D` and `-L` of `zcc` without defaults and without environment variables; `--machine` later | 2026-12-27 |
| D115 | ZC: any file can define a section, each once in the program. Names of sections are a convention; a file of the machine defines them, the compiler has none built in | 2026-12-27 |
| D116 | ZC has no private global names: no `static` outside of functions, and the same name twice is an error | 2026-12-27 |
| D117 | ZC: `import` stands at the top of a file | 2026-12-27 |
| D118 | ZC: an empty `case` shares the code of the next one, as in C | 2026-12-27 |
| D119 | `zcc` keeps the order of the source in memory; optimizations may change it later | 2026-12-27 |
| D120 | ZC: global variables can have start values. They are loaded into RAM with the program | 2026-12-27 |
| D121 | Warnings of `zcc` come from a list of rules in a directory of their own, not from code spread over the stages | 2026-12-27 |
| D122 | ZC: `switch` as in C#: `break` ends it, every case has to end with `break`, `continue`, `return` or `goto`; `goto case VALUE;` and `goto default;` jump without a test | 2026-12-27 |
| D123 | ZC: further results of a function are `out` parameters as in C#, each in a register. Structs are only in memory | 2026-12-27 |
| D124 | ZC: structs can be passed by value, on the stack. An `out` parameter is always a value | 2026-12-27 |
| D125 | ZC: a result that is not needed is written as `out` alone: `test_key(shift, number, out)` | 2026-12-27 |
| D126 | ZC: the language itself describes the special ways of calling a ROM, instead of small `asm` functions in the library. Speed comes first | 2026-12-27 |
| D127 | ZC: `[after_call]` puts a constant argument into the program directly behind the call, where the return address points. For `extern` functions only at first | 2026-12-27 |
| D128 | ZC: for an operator, also between structs, the description of the target says whether there is an instruction. If not, a function with a fixed name is called, such as `multiply_u16` or `add_f5` | 2026-12-27 |
| D129 | ZC: `f5` is a struct defined by a library, not a type of the compiler. Its operators and mathematical functions use the calculator of the original ROM; one of our own comes later | 2026-12-27 |
| D130 | ZC: the second set of registers is written with an underscore, `AF_`, `BC_`, `DE_`, `HL_`, in `register`, `returns` and `changes` | 2026-12-27 |
| D131 | ZC: `(name)` is a cast if a name, a number, a text, `(`, `!` or `~` follows, as in C#; before `-`, `*`, `&` and other operators it is a value in brackets | 2026-12-27 |
| D132 | `zasm` accepts both `AF'` and `AF_` for the second set of registers, so that `asm` blocks can use the names of ZC. `zcc` writes `AF'`, and the disassembler and debugger keep it. On the task list | 2026-12-27 |
| D133 | Replaced by D134: conversions marked `[implicit]` | 2026-12-27 |
| D134 | Replaced by D136: a whole number becomes a struct silently, everything else needs a cast. Still valid: functions such as `convert_u16_to_f5` do it, and no attribute | 2026-12-27 |
| D135 | ZC: `typedef` as in C: another name for a type, not a new type | 2026-12-27 |
| D136 | ZC: a conversion is silent if every value of the old type fits into the new one, otherwise it needs a cast. Each number type is described by its sign and its bits before and behind the point; types of a library describe themselves | 2026-12-27 |
| D137 | ZC: `in` parameters can only be read. They are allowed for every type, also pointers | 2026-12-27 |
| D138 | ZC: `const u8*` as in C: the data behind the pointer can only be read through it. `u8*` becomes `const u8*` silently, back only with a cast | 2026-12-27 |
| D139 | ZC: with `in`, numbers and pointers travel as values and structs as addresses. The type alone decides, never the optimizer | 2026-12-27 |
| D140 | ZC: a keyword says what a parameter means (`in`, `out`, or a copy), attributes only say where it travels. They are the same for all three | 2026-12-27 |
| D141 | ZC: one declaration can have several names, `u8 a = 1, b;`, also in a `struct` and in `for`. The type belongs to all of them, so `u8* a, b;` are two pointers | 2026-12-27 |
| D142 | ZC: local variables can be declared anywhere in a block and are known from there to its end. Makes D103 and D110 more precise | 2026-12-27 |
| D143 | ZC: no lone `;` as a statement. Braces after `if` and loops are optional | 2026-12-27 |
| D144 | ZC: any number of `[...]` in front of a declaration, with the same meaning as one with commas | 2026-12-27 |
| D145 | ZC: the first and last part of `for` can be several statements with commas, `i++, j--`, as in C#. There is still no comma operator | 2026-12-27 |
| D146 | ZC: `=`, `+=`, `x++`, `++x` and so on are expressions with a value, as in C#. Only an assignment, a step or a call can be a statement, so `*p++;` is an error. Replaces D73 | 2026-12-27 |
| D147 | ZC: expressions are calculated strictly from left to right, as in C#. An optimization may change the order only if nobody can notice | 2026-12-27 |
| D148 | ZC: a declaration cannot be the only statement behind `if`, `else` or a loop, as in C#; it needs a block | 2026-12-27 |
| D149 | ZC: a `;` behind the `}` of `struct` or `enum`, as C requires it, is an error. C# allows it | 2026-12-27 |
| D150 | ZC: `#define NAME` without a value is 1, like `-D NAME` | 2026-12-27 |
| D151 | ZC has no `#ifndef`; `#ifdef NAME` with `#else` does the same | 2026-12-27 |
| D152 | ZC: an unknown name in `#if` or `#elif` is an error, not 0 as in C. In a part that is left out, conditions are not calculated | 2026-12-27 |
| D153 | ZC: `#if` can stand around whole imports, declarations, statements, struct fields, section entries, enum values and `case` parts, not inside of an expression or a parameter list | 2026-12-27 |
| D154 | ZC: `#define` of a name that `-D` has already is an error, like any second definition. A default value is written with `#ifdef`, `#else` | 2026-12-27 |
| D155 | ZC: in a part that is left out, only the syntax is checked. Names are looked up after the `#` lines are decided, so none are looked up there | 2026-12-27 |
| D156 | Unit tests are in `tests/unit`, with the directories of `src` and `test_` in front of the file name, such as `tests/unit/parser/test_files.rs`. Integration tests stay in `tests`. Replaces D102 | 2026-12-27 |
| D157 | Tests of the VS Code extension are grouped: `unit` like `src`, `extension`, `languages`, and `support` for helpers. Names keep the ending `.test.ts` | 2026-12-27 |
| D158 | ZC: `u32`, `i32` and `f4` are reserved words, so that no program uses them as names. Whether and when they are implemented is open | 2026-12-27 |
| D159 | ZC: `char` is a type of its own for characters, as in C#, but with 1 byte and without a sign. `'A'` is a `char`, a text is `const char*`. `char` becomes a number silently, a number becomes a `char` with a cast | 2026-12-27 |
| D160 | ZC: `u8` and `i8` are calculated with 8 bits, for every operator, also `-`. For 16 bits, one operand needs a cast; the target of an assignment does not matter. Results wrap around, there is no `checked`. Settles D6 | 2026-12-27 |
| D161 | ZC: an optional warning, off by default, for every place where an operand is widened to 16 bits without a cast | 2026-12-27 |
| D162 | ZC: mixed types are calculated as in C#, but from 8 bits on: with the smallest type that holds all values of both, `u8` with `i8` is `i16`. `u16` with `i8` or `i16` has none and needs a cast. Constants take the type of the other side if they fit, otherwise the next that does; constants alone are calculated exactly and have to fit the target | 2026-12-27 |
| D163 | ZC: the warning that bits may be lost, as in `u16 sum = x + y` with two `u8`, is on by default | 2026-12-27 |
| D164 | ZC: `#pragma wide on` for a file that comes from C: `u8` and `i8` become `i16` before each calculation, `u16` if the other side is `u16`. It counts only for what is calculated in this file, not for the types of variables and parameters. No option on the command line | 2026-12-27 |
| D165 | ZC: also a global name cannot be hidden by a local one. Every name is unique in its scope and all scopes around it. Makes D110 more precise | 2026-12-27 |
| D166 | ZC: a name that is declared between braces ends with them, so all cases of a `switch` share their names. One in the head of a `for` ends with the loop, a parameter with its function | 2026-12-27 |
| D167 | ZC: names of sections are apart from all others, so a section and a variable can have the same. By convention they have capitals, `section SLOW` | 2026-12-27 |
| D168 | ZC: a call cannot declare a variable. `out key` needs a `key` that exists. `out u8 key` was only in an example and never decided | 2026-12-27 |
| D169 | ZC: the pragma of D164 is written `#pragma wide on`, not `widen` (wish of the owner) | 2026-12-28 |
| D170 | ZC: a calculation is widened to the signed type first, as in C and C#: `u8`, `i8`, `i16`, `u16`. `u16` only if one side is `u16`, or a constant is above 32767. Makes D162 more precise | 2026-12-28 |
| D171 | ZC: a constant from 0 to 65535 becomes an address without a cast, also 0 and named constants: `u8* screen = 0x4000;`, `p != 0`. Variables need a cast, characters too | 2026-12-28 |
| D172 | ZC: a `char` can change by a number with `+=` and `-=`, if the number fits into `u8`: `c -= 32`. More than C# allows. `c = 65` and `c = c + 1` still need a cast | 2026-12-28 |
| D173 | ZC: widening follows C. Whether a conversion needs a cast depends only on the types, never on the known range of a calculation: `u16 offset = b + 300;` needs one, since `b + 300` is `i16` | 2026-12-28 |
| D174 | Replaced by D175: `u16` with `i8` or `i16` is an error | 2026-12-28 |
| D175 | ZC: `u16` with `i8` or `i16` is calculated with `u16`, as in C: -1 becomes 65535. No cast, no warning. Also for constants (`w + -1`) and for `w += s`. Replaces D174 and this part of D162 | 2026-12-28 |
| D176 | ZC: D170, D171 and D173 confirmed: widening as in C, so signed first; constants as addresses; a cast is needed even if the values are known to fit. `c += 1` and `c++` for a `char`: yes (D172) | 2026-12-28 |
| D177 | ZC: warning C1004, off by default, for comparisons of `u16` with a number that can be negative, as `-Wsign-compare` of GCC. Only comparisons, not `/`, `%`, `>>` or `? :` | 2026-12-28 |
| D178 | ZC: which code is reached and which variables have a value is checked as in C#: a case that runs into the next one, a function that can end without its result, and a variable or `out` parameter that may have no value are errors. Arrays and structs are not followed | 2026-12-28 |
| D179 | ZC: `#pragma fallthrough on`, `#pragma unreturned on` and `#pragma unassigned on` allow what C allows, each for one of the errors of D178. Like `wide`, one word each, only `on`, from their line to the end of the file | 2026-12-28 |
| D180 | ZC: code that is never reached gets the warning C1005, on by default | 2026-12-28 |
| D181 | ZC: an `asm` block counts as if it gave a value to every variable, and it may return from the function | 2026-12-28 |
| D182 | ZC: `#pragma fallthrough on` also allows a `switch` without a `default`, as in C; the other values go on behind it. No pragma of its own. Makes D80 more precise | 2026-12-28 |
| D183 | ZC: a value of an `enum` becomes a `char` silently, if it is 0 to 255: `case FIRE:`, `key = LEFT;`. Only the value itself; `LEFT + 1` is a number and needs a cast. Makes D159 more precise | 2026-12-28 |
| D184 | ZC: a warning for code that is never reached also comes behind a constant condition, as in C#: `if (DEBUG)` with `DEBUG` = `false`, and for a `break` behind `return`. No pragma of its own; `#pragma warning(C1005, off)` is enough | 2026-12-28 |
| D185 | ZC: a named constant counts with its declared type: with `const u16 SIZE = 5`, `b + SIZE` is `u16`. Numbers, `#define` and `enum` values have no type and take that of the other side | 2026-12-28 |
| D186 | ZC: `bool` and numbers become each other only with a cast: `(bool)x` is `x != 0`, `(u8)flag` is 0 or 1 | 2026-12-28 |
| D187 | ZC: lost bits in comparisons have a warning of their own, C1006, off by default, because they are very common | 2026-12-28 |
| D188 | ZC: `sizeof` of a calculation is an error. An `out` argument needs exactly the type of the parameter | 2026-12-28 |
| D189 | ZC: a constant index outside of its array gets the warning C1007, no error: nobody should think that the program checks indexes | 2026-12-28 |
| D190 | ZC: only warnings can be switched on and off within a file. Pragmas that change what is accepted or calculated (`wide`, `fallthrough`, `unreturned`, `unassigned`) have no `off` | 2026-12-28 |
| D191 | ZC: `[banana]` is a valid attribute at every place, with any values. It has no effect except for the warning C1008 | 2026-12-28 |
| D192 | ZC: a program without a section for its functions is an error only when code is generated, not when a file is checked. Makes D98 more precise | 2026-12-28 |
| D193 | A language server for ZC is on the roadmap, once parsing, names and types are complete. It has to work with source that is partly wrong | 2026-12-28 |
| D194 | ZC: `[at(...)]` overrides every section, also one in `[section]` or `use section`. If explicit places overlap, `zasm` reports it, except for `extern` | 2026-12-28 |
| D195 | ZC: the entry of a section is `readonly`, in one word, not `read_only`. `bank` and `same_as` are put off until it is clear how banks are switched; the 48K comes first | 2026-12-28 |
| D196 | ZC: `IX` and `IY` for parameters only at `extern` and `[naked]` functions. Our own code needs the stack far more than assembly written by hand, and `IX` leads to it | 2026-12-28 |
| D197 | ZC: a `[naked]` function contains only `asm` blocks, and each of its parameters has a `[register]` | 2026-12-28 |
| D198 | ZC: a section can have `file = "level2.bin"`, as in `zasm`: it gets an output file of its own | 2026-12-28 |
| D199 | ZC: `[noreturn]` marks a function that never comes back. A way through a function ends at such a call | 2026-12-28 |
| D200 | ZC: `[interrupt]` marks a function that the hardware calls. The general part only checks what holds everywhere: no parameters, no result, no call. How registers are saved and how it ends belongs to the target | 2026-12-28 |
| D201 | ZC and `zasm`: a section that gives only addresses, without bytes in the output, is `noload`. It was `reserve` in `zasm` | 2026-12-28 |
| D202 | ZC: no `try` and `catch` for now, since that would need raising errors, too. The handler of BASIC gets the errors of the ROM. Perhaps later a callback, or a mechanism of our own ROM | 2026-12-28 |
| D203 | ZC: `switch` on a `bool`, as in C# | 2026-12-28 |
| D204 | ZC: `static` variables can have `[at]` and `[section]`; `[at]` stands only at a declaration with a single name | 2026-12-28 |
| D205 | ZC has no `volatile`. `zcc` finds the variables that are used by `[interrupt]` functions and all that these call. They and all `extern` variables are read and written in memory every time | 2026-12-28 |
| D206 | ZC: the interrupt that `DI` cannot stop (NMI) has no word of its own: `[interrupt, at(0x0066)]`. The Z80 target knows this address: it ends such a function with `RETN`, without `EI`, so interrupts are on or off afterwards as they were before | 2026-12-28 |
| D207 | ZC: only a `[naked]` function can end without a `return`. In all others, an `asm` block does not replace it, because the compiler may have something on the stack. Replaces this part of D181 | 2026-12-28 |
| D208 | ZC: an `extern` function without `[at]` is only an error when code is generated, like a missing section (D192) | 2026-12-28 |
| D209 | ZC: `[after_call]` only at `extern` functions, never with `out`; the argument has to be constant, because it is a part of the program | 2026-12-28 |
| D210 | ZC: `[changes]` stands at `extern` and `[naked]` functions, at `asm` blocks, and at functions that contain an `asm` block. Anywhere else it is an error, since the compiler knows what its own code changes | 2026-12-28 |
| D211 | ZC: a `switch` needs no `default` if there is a case for every value, as `true` and `false` | 2026-12-28 |
| D212 | ZC: `[after_call]` is now `[atreturnaddress]` (D127, D209): the argument stands where the return address of the call points. It says how the routine finds it, and has no underscore, like all other attributes. Not chosen: `aftercall`; `returnaddress`, which reads as if the argument were the address; `atreturn`, which sounds like a result | 2026-12-28 |
| D213 | ZC: flags and the second set of registers are only possible at `extern` and `[naked]` functions, like `IX` (D196). No instruction calculates with the second set, and nearly every calculation changes the flags. Allowing it later breaks no program | 2026-12-28 |
| D214 | ZC: `[changes]` at a normal function stands for all its `asm` blocks without a list of their own | 2026-12-28 |
| D215 | `zcc`: the condition of a loop stands behind its body in the intermediate code, with one jump to it at the beginning. Each round has one jump instead of two, for the same number of bytes | 2026-12-28 |
| D216 | `zcc`: `switch` stays a single step of the intermediate code, with a list of values and blocks. The target chooses between comparisons and a table of addresses | 2026-12-28 |
| D217 | `zcc` gets an interpreter for the intermediate code, as a module of its own (`interpreter`) with the option `--run "f(5)"`. No other stage uses it. Random programs can be compared with GCC before there is Z80 code, and the Z80 code with it later. Not chosen: a separate program, which would need a file format for the steps | 2026-12-28 |
| D218 | `zcc`: lowering writes the multiplication for an index as it is, `y * 10` or `y * 8`. Shifts and additions instead of it are the optimizer's work, so that one rule also covers `x * 8` in the program. Not chosen: padding arrays to powers of two. It saves 8 T-states for rows of 10 bytes and costs 6 bytes in each | 2026-12-28 |
| D219 | `zcc`: the interpreter knows no processor. The size of an address comes from the description of the target, and memory exists only where something is stored. `--run` reports how much memory is used for variables | 2026-12-28 |
| D220 | `zcc`: in an array of at most 256 bytes, the distance of an element is calculated with 8 bits, and only its sum with the address needs 16. Lowering does this, since the size of the array is known there. Not for pointers: nobody knows how much is behind them | 2026-12-28 |
| D221 | ZC: an array as a parameter, `u8[4] a`, is passed by its address, and the argument has to be an array of the same type. In the function, `sizeof(a)` is the size of the array. The function changes the array of the caller, unless the parameter is `const` or `in`. `u8*` takes arrays of any size | 2026-12-28 |
| D222 | ZC: a global or `static` variable without a start value is 0, as in C and C#. In a `noload` section, a routine of the compiler sets it to 0. Not chosen: whatever was in memory before | 2026-12-28 |
| D223 | ZC: a variable in a `noload` section can have a start value, `u8 level = 1;`, so also in a ROM. The value is stored in the ROM and copied. The variables of such a section are put into two blocks, one for those that are 0 and one for all others: the first is cleared, the second copied in one piece. Replaces the error of D120 for a ROM. Not chosen: only zeros. From three bytes on, copying is smaller than instructions that set them | 2026-12-28 |
| D224 | ZC: the routine that clears and copies them (D222, D223) is `boot()`. The program calls it itself, once, as soon as there is a stack: in a ROM behind `LD SP`, before `EI`. Other things for the start can follow there later, such as connecting the hardware. The name is easy to change. Not chosen: `initialize_variables` | 2026-12-28 |
| D225 | ZC: refines D223 (owner). Each `noload` section has two blocks of its own, one that is cleared and one that is copied, because the start values have to get to the addresses of the right section. `boot()` goes through all these sections; an empty block costs nothing. Not possible: two blocks for the whole program, since sections lie at different addresses | 2026-12-28 |
| D226 | ZC: the type of a function pointer is declared with a name, `function void Handler(u8 key);`, then `Handler handler = on_key;` and `handler(5);` (R33). The word is `function`, not `delegate` as in C#: a delegate can have variables of its surroundings with it (a closure), ours never will. Not chosen: `void(u8)* handler;`, which looks strange; the form of C with the name in the middle | 2026-12-28 |
| D227 | ZC: in the type of a function pointer, the names of the parameters are optional: `function void Handler(u8);` is the same type as with `u8 key`. Only the types count. As in C, so its code is easy to convert; C# needs the names | 2026-12-28 |
| D228 | ZC: a function whose code the compiler does not write (`extern`, or its `asm` delivers the result) is expected to read all that it needs before it writes a result that is a struct. So the result goes directly to its place, also in `a = turn(a)`. Where this can go wrong, there is a warning, which a pragma silences. With `[careful]` at the function, the result goes to a temporary place first and is copied. `[careful]` asks the compiler for the safe way and can get further meanings of this kind later. Not chosen: a copy unless `[readsfirst]` promises the order; such functions are written because they are fast | 2026-12-28 |
| D229 | ZC: a function pointer can be empty: `handler = 0;`, `if (handler != 0)`. A global one is 0 without a start value (D222). A call of an empty one is not checked, it jumps to the address 0 and so restarts the machine. The owner wants "to see that nice screen on every seg fault". Not chosen: a check at each call, which costs time | 2026-12-28 |
| D230 | ZC: the type of a function pointer can have the attributes that say how a function is called: `[register]`, `[stack]`, `[atreturnaddress]`, `[returns]`, `[changes]`, `[noreturn]`. So every calling convention is possible through a pointer, although it will rarely be used. The function has to have the same ones | 2026-12-28 |
| D231 | ZC: `handler = &on_key;` and `(*handler)(5);` are possible, too, as in C, and mean the same as without `&` and `*`. So C code is easier to convert; both cost nothing and cannot be misunderstood. `*handler` is only a value, so `*handler = on_key;` is an error | 2026-12-28 |
| D232 | `zcc` calls the assembler itself: `zcc game.zc --tap game.tap`, with the options of `zasm`. `--assembly FILE` also writes the text (question 33, H1). Not chosen: only writing the text | 2026-12-28 |
| D233 | `zcc`: loading and storing at an address belongs to step 7, not to step 10, so that the first program can already fill the screen (H2) | 2026-12-28 |
| D234 | ZC: `main` returns like every function, for a program on tape to BASIC (H3). So a program must not damage what BASIC needs (owner). Test programs and examples for tape use a section from `0x8000`, at most to `0xFF57`: below are the variables of the ROM, the BASIC program and the stack, above the characters that the user can draw. The generated code never changes `IY` and the second set of registers | 2026-12-28 |
| D235 | `zcc`: if `zasm` does not allow a name, such as a global variable `a` or `low`, the writer puts a `_` behind it. Messages keep the name of the source (H4) | 2026-12-28 |
| D236 | VS Code: a build of a ZC program writes the assembly only if `zedex.build.results` has `assembly` | 2026-12-28 |
| D237 | VS Code: `stopOnEntry` stops a ZC program at the first statement of `main`, not at its first instruction. There, the frame exists and variables are known | 2026-12-28 |
| D238 | ZC variables can be changed in the debugger from the beginning, not only shown | 2026-12-28 |
| D239 | `zcc --locals stack\|pinned\|register` chooses where local variables are. The three ways exist side by side and come before any optimizer. *Pinned* means at known addresses, shared between functions that are never active together. "Fixed" and "static" already mean other things in C | 2026-12-29 |
| D240 | The default of `--locals` is `stack`, the safest and the easiest to debug. Better code is only generated on request, with `-O1`, `-O2` and so on. D5 stays valid for the default | 2026-12-29 |
| D241 | `[changes]` must be right. The compiler relies on it and does not look into the function to find out, even where it could. A tool that checks these promises is an idea for later | 2026-12-29 |
| D242 | A pass of its own, the *placement*, decides where each variable is, between the steps and the generator. The generator only follows its table of places. No code for the stack is generated first and rewritten: the best instructions depend on the place. `--locals` says what the pass may use. Order: function pointers, the table with frames only, `pinned`, `register` | 2026-12-29 |
| D243 | `[reserves(IY)]` will say which registers an interrupt routine outside of the program relies on. It stands at an `extern` declaration with `[interrupt]` in the file that describes the ROM. The compiler assumes that such an interrupt is active. To be built with `[interrupt]` | 2026-12-29 |
| D244 | The library is ordered by platform: `generic`, `z80`, `z80/spectrum48` for the machine, `z80/spectrum48/original` for its ROM. `--platform` selects one, and the search goes from the most special directory to `generic`. Replaces `--machine` in D114. The examples have the same order | 2026-12-29 |
| D245 | A platform replaces whole files of a library, never single functions. There is no `[replaces]`: it would be hard to see which function is used. If two files have the same functions, it is an error | 2026-12-29 |
| D246 | No `#include` for text that several versions share: such code is a file of its own, which they import | 2026-12-29 |
| D247 | The library has no version numbers. It belongs to the compiler and changes together with it | 2026-12-29 |
| D248 | ZC: `u8[]` is only possible for a parameter with `[atreturnaddress]`, where the bytes themselves stand behind the call and the argument says how many, for a variable whose start value gives the size, and for an `extern` variable, such as a table of a ROM whose length is not known; `sizeof` of it is an error. So not for other parameters or `typedef`. For arrays of any size there is `const u8*`. Before, other parameters took only lists that were written in the call, no existing array; nobody had decided that. Not chosen: `u8[]` for any array, which would be another way to write `u8*` | 2026-12-29 |
| D249 | ZC: `sizeof` of a parameter `u8[4] a` stays 4 (D221), though C gives the size of a pointer for `u8 a[4]`. So that C code does not change its meaning silently (D109), the message for `u8 a[4]` as a parameter suggests `u8* a`, which is the same as in C, and names the difference. Not chosen: a warning at `sizeof`, as GCC has it, because it would also stand at correct code | 2026-12-29 |
| D250 | ZC: strings are a type of their own, `str`, without a heap (owner). A text ends with a 0, as in C; `str[20]` is a buffer of 20 bytes, for 19 characters and the 0, at most 255 bytes. Without a size, the start value gives it, as with `u8[]`. See [zc_strings](zc_strings.md). Not chosen: size and length in front of the characters, because then an address inside of a text is no text; the name `string` | 2026-12-29 |
| D251 | ZC: a function writes a text into a buffer of its caller, never into one of its own. The size of the buffer travels with the address as a hidden argument, for `str` and `out str` and for a result `str[20]`. `const str` is only an address. So `out str` is an exception from D124, where `out` is always a value | 2026-12-29 |
| D252 | ZC: a text that is too long is cut off without notice when the program runs, with a 0 at the end (owner). If the compiler knows that it does not fit, it is an error | 2026-12-29 |
| D253 | ZC: `sizeof` of a parameter `str a` is its hidden size (owner), so it can be passed on to a routine that wants an address and a size. It is known only when the program runs. For `const str` it is an error | 2026-12-29 |
| D254 | ZC: a `str` becomes a `char*` silently, but not the other way: a `char*` is no string (owner). `(str[20])p` gives it a size, `(const str)p` promises a 0 | 2026-12-29 |
| D255 | ZC: `a + b` joins texts and means the same as `$"{a}{b}"`, `a += b` appends, `a == b` compares the characters. If the target is also read behind the first piece, the compiler uses a hidden place first. Through two pointers it does not notice that, the programmer has to know | 2026-12-29 |
| D256 | ZC: returning the address of a text in the own frame is a warning where the compiler sees it, not an error (owner): a pointer can always be wrong | 2026-12-29 |
| D257 | ZC: `str[4][20]` are four texts of 20 bytes: the last brackets are the length, as in `u8[2][3]`. All texts of such an array have the same size, there are no jagged arrays. Not chosen: `str[20][4]` | 2026-12-29 |
| D258 | ZC: a variable `const str` is an address that is set once, and never has a size. So `const str[12] MONTHS` are the addresses of twelve texts. Not chosen: an array of characters, as `const char[]` is | 2026-12-29 |
| D259 | ZC: `+` and `+=` join texts and `char`. A number is an error that suggests `$"{name}{n}"`, since `name + 5` could also mean an address | 2026-12-29 |
| D260 | ZC: `str == char*` is an error and needs a cast, so that addresses are not compared by accident | 2026-12-29 |
| D261 | ZC: for the programmer, a `str` is a value. So reading one that was never set is an error, as for a number (D178). A global one is the empty text | 2026-12-29 |
| D262 | ZC: a warning if a text needs extra space because the target is also read behind the first piece, as in `a = $"x{a}"` (owner) | 2026-12-29 |
| D263 | ZC: if the size of a hidden place for a text is not known, as in `save(prefix + name)` with two `const str`, it is an error. A cast gives the size and makes a local variable without a name (owner): `save((str[20])(prefix + name))`. Not chosen: 255 bytes on the stack without notice | 2026-12-29 |
| D264 | Replaced by D277. ZC: a number that does not fit into the rest of a buffer is replaced by stars, `<***`, as in Fortran (owner). A number that was cut off would look right and be wrong. Texts are cut off (D252) | 2026-12-29 |
| D265 | ZC: `$"..."` has the syntax of C#: `{n}`, `{n,5}`, `{n,-5}`, `{n:D5}`, `{n:X4}`, `{n,8:X4}`, `{{` and `}}`. Width and format are constants, so the compiler knows the size and nothing reads a format when the program runs (owner). Decimal and exponential formats follow together with `f5` | 2026-12-29 |
| D266 | ZC: a text can be passed in pieces, without a buffer, through a callback that the compiler makes (idea of the owner). It does so where a text is the argument for a parameter whose type is a function pointer with the signature for pieces; no attribute, no `foreach`. The signature itself is being discussed (S8) | 2026-12-29 |
| D267 | ZC: there is one `print` for finished texts and for `$"..."`, not two (owner). All constant texts share one producer | 2026-12-29 |
| D268 | Signature replaced by D270. ZC: the callback for the pieces of a text is `function bool Piece(u8 number, out const str text)`. The function counts, so the callback needs no memory. `out const str` means that a constant text has to be delivered, so only its address comes back. Not chosen: `out str` with a buffer, which copies each piece and cuts off long ones; `out const char*` | 2026-12-29 |
| D269 | ZC: `const str` without a start value is no declaration of a variable (owner): it has no size, and nothing from which to take one. It belongs to parameters and results, and to constants with a start value (D258) | 2026-12-29 |
| D270 | ZC: the callback for the pieces of a text is `function bool Piece(u8 number, out const char* text)` (owner). So the type of the variable for `out` can stay exactly the same, without an exception. `out const str` does not exist: there is no variable that could receive it (D269). Everything else in D268 stays | 2026-12-29 |
| D271 | ZC: the result type `str[10]` is a promise: from this function come at most 9 characters, wherever they go (S9). So the caller passes the smaller size, that of the place or that of the type. Otherwise `line = wrap(name)` and `line = "" + wrap(name)` could give different texts. It costs a comparison only where the running program alone knows the size of the place | 2026-12-29 |
| D272 | ZC: a value becomes a text through a function with a fixed name, whose result type gives the maximum: `str[6] format_u16(u16 value)` (S7). Confirmed by the owner for integers. How a format such as `F2` or `X4` gets there is being discussed (S10) | 2026-12-29 |
| D273 | ZC: in a format, *the letter chooses the function and the number is an argument*: `{x:F2}` is `format_f5_F(x, 2)`, `{n:X4}` is `format_u16_X(n, 4)` (S10, owner). No format is read while the program runs, only the functions that are used are in it, and own types can have own letters. Not chosen: one function that gets the format as a text, as `printf` and C# have it | 2026-12-29 |
| D274 | ZC: a fraction without a format, `{x}`, changes to the exponential form by itself if it is very large or very small (owner). The exponent of an `f5` has two digits, `1.23E+04`, as it ends at 38. In C# it has three | 2026-12-29 |
| D275 | ZC: a number that is shorter than expected is filled up on the left: with zeros by `{n:D5}` and `{n:X4}`, with spaces by the width, `{n,5}` and `{x,8:F2}` (owner). So numbers stand in columns | 2026-12-29 |
| D276 | Replaced by D277. ZC: stars also replace a number that does not fit when it has a format, so that no wrong value is ever displayed (owner; extends D264) | 2026-12-29 |
| D277 | ZC: a value in `$"{n}"` that does not fit is cut off, as any other text. Stars, `<***`, only come after `#pragma stroverflow(stars)`, which counts to the end of the file or to `#pragma stroverflow(truncate)` (owner). Reason: to see whether the whole value fits, it needs a hidden place and a second copy, about 20% more bytes and time. The compiler decides it, so without the pragma nothing of it is in the program. The programmer takes care that there is enough space; the warning `C1012`, off by default, finds the places where there may be too little. Not chosen as a name: `stars` (says what one sees, not what it is about), `overflow` alone (sounds like calculations) | 2026-12-30 |
| D278 | ZC: the pieces of a text are calculated and written one after the other, from left to right, directly into the target (owner). The exception for a piece that reads the target is replaced by D284. So a function that changes a global variable needs no analysis: each piece uses what is true at its turn. Not built yet | 2026-12-30 |
| D279 | ZC: the pragmas for `str` are named after the type, `strbuffer` and `stroverflow` (owner). `stroverflow` was `format_overflow` for a day (D277) | 2026-12-30 |
| D280 | ZC: stars for an own type are the business of its `format_...` function, with a helper of the library (owner). `#pragma stroverflow(stars)` only concerns the numbers of the library, which write their stars themselves, without a second buffer. Not built yet | 2026-12-30 |
| D281 | ZC: a second buffer can come from a library, with `reserve_str` and `release_str`, chosen with `#pragma strbuffer` (owner). How the library does it, as a stack or a heap, is its own business. If the pragma asks for the library and it has no such functions, it is an error. See D282 | 2026-12-30 |
| D282 | Replaced by D288: there is no `unsafe`, `stack` and `library` stay. ZC: `#pragma strbuffer(stack)` or `(library)` says where second buffers are. A second word, `unsafe`, says that there is none where the compiler is not sure that it is needed, only a warning (owner). Where it is certainly needed, as in `line = "a" + wrap(line)`, there always is one. Not built yet | 2026-12-30 |
| D283 | ZC: the longest `str` and the type of its size belong to the description of the platform, not to the compiler (owner). On the Z80 it stays one byte. Longer strings there will be strings on a heap, which are compatible with `char*`. Neither is built yet | 2026-12-30 |
| D284 | Replaced by D288. ZC: the meaning of a string expression does not depend on how the compiler does it: each piece gets its value at its turn, from left to right, and the target keeps its old text until the string is finished (owner, after a review by another AI). If a piece reads the target, it is calculated before anything is written, and pieces with effects in front of it are, too. Reason: with the exception in D278, `$"{step()}{wrap(line)}"` would have called `wrap` before `step`. A called function that changes the target itself has no defined result. Not built yet | 2026-12-30 |
| D285 | ZC: a warning, `C1014`, if a call gets the same buffer twice and the function can change it, as in `modify(line, line)` (owner). Only the caller can see it. No second buffer; inside of the function, two parameters count as different. Not built yet | 2026-12-30 |
| D286 | ZC: a buffer without a name ends with its statement, not with its function (owner; changes D263). So several can share their memory. The address must not be kept, which gives the warning `C1011` where the compiler sees it. **Built** | 2026-12-30 |
| D287 | A paper about string interpolation without a heap goes on the to-do list (owner). First the literature is analyzed more deeply, above all C#, Rust and the optimizations of GCC. If every piece is known but their combination in a compiler is new, that is enough for a paper. The compiler itself does not have to contain everything that the paper describes | 2026-12-30 |
| D288 | ZC: only the line itself decides how a string is written (owner). **Case 1:** the target is not named on the right side, or is the very first piece: the pieces are calculated and written directly into the target, one after the other. **Case 2:** it is named anywhere else, also as in `$"{len(line)}"`: everything goes to a second buffer first and is copied. The compiler looks for nothing else. Functions that read the target in a hidden way, or have side effects, are up to the programmer, and the documentation says so. The only pragma for this says whether second buffers come from the stack or from a library. Replaces D282 (`unsafe`), D284 (the guarantee for the old text of the target) and the search of D262. All other optimizations are examined in theory, for the paper (D287) | 2026-12-30 |
| D289 | ZC: what happens when a library has no space for a second buffer is up to the library (owner). `reserve_str(size)` returns the address of at least `size` bytes, or it does not return; the compiler checks nothing. A smaller buffer would be the same error, out of memory. ZC gets no exceptions, as the stack of the Z80 is too slow for them; at most, a library has error vectors, addresses of functions that it calls. With the original ROM of the Spectrum, the library can use the errors of the ROM. Where there is nothing better, it jumps to address 0 and restarts the machine, which is safer for embedded systems than an endless loop. Completes D281. Built on 2026-12-30 | 2026-12-30 |
| D290 | ZC: `override` in front of a function replaces one function of a library and leaves the rest (owner). Only one `override` for each function, so there is never a question who wins, and the signatures must match. **Built** 2027-01-01, see [zc_implementation](zc_implementation.md) | 2026-12-30 |
| D291 | What a program can say about the reason of an error, such as the address of the caller, waits until zedex has its own ROM (owner) | 2026-12-30 |
| D292 | ZC: the width of a value in a string is also its maximum (owner): `{n,3}` with 12345 is `123`, or `***` after `#pragma stroverflow(stars)`. So columns never move, and the size of a string depends only on the width. Not chosen: a minimum as in C#, where it is `12345` | 2026-12-30 |
| D293 | ZC: a format that wants more digits than the result type of its function has space for is an error when compiling (owner), such as `{score:D6}` for a `u16`. `0{score:D5}` gives the same. Not chosen: larger result types for all, or cutting off without notice | 2026-12-30 |
| D294 | ZC: a field with a width that certainly does not fit is an error when compiling (owner), such as `str[8] line = $"n = {n,5}";`: 4 + 5 characters and the 0 need 10 bytes. The compiler adds up what each piece needs at least: constants, characters and widths are known exactly | 2026-12-30 |
| D295 | ZC: if there is less space than the width of a field, and only the running program knows it, the field is handled as any other value (owner): stars after `#pragma stroverflow(stars)`, otherwise it is cut off, so `{n,5}` with 42 and 3 characters left becomes three spaces. Not chosen: a narrower field, ` 42` | 2026-12-30 |
| D296 | ZC: in `print($"{wrap(name)}!")`, where the string is given in pieces, functions in it are called once, before `print` begins, from left to right (owner). Not chosen: calling them when their piece is asked for, which needs less memory, but a `print` that goes through the string twice would call them twice | 2026-12-30 |
| D297 | *(Replaced by D300)* ZC: a short string in pieces is treated like a long one. Whether a buffer would be shorter or faster is for the optimizer, step 11 (owner). `print` does not see the difference, so it can be added later | 2026-12-30 |
| D298 | ZC: in a string in pieces, a `const str` stays an address, also if a function behind it could change its characters: `print($"{name}: {read_score()}")`. They are shown as they are when they are asked for. Proposed by the agent, confirmed by the owner. Not chosen: the error `C0602`, as its length is unknown and there can be no buffer | 2026-12-30 |
| D299 | ZC: a string in pieces takes less memory rather than less time (owner: "Memory is more precious than time"). So `format_u16` runs each time its piece is asked for, twice if `print` goes through the string twice, and all numbers share one place. D296 is about the functions that the program calls in `{}`. Running it only once is an idea for the optimizer. Not chosen: a place for the characters of each number, up to 7 bytes instead of 2 | 2026-12-30 |
| D300 | ZC: a string for a function that asks for pieces goes to a buffer if this is better, and the checker chooses it now, not the optimizer (owner: "Let's do this now, I'd like to see better numbers for strings"). Replaces D297. The rule, proposed by the agent and confirmed by the owner: bytes on the stack and bytes in the program count the same, and the smaller sum is taken; the program is estimated | 2026-12-30 |
| D301 | `zcc`: numbers that are only true for one processor belong to its part of the compiler, `target/z80`, also if they are only estimates (owner). The general part counts what is the same everywhere, and asks the target which way is better | 2026-12-30 |
| D302 | Debugger: `set planet "Too long text"` is an error if the string has not enough space, and nothing is changed (owner). Proposed by the agent, confirmed by the owner. Not chosen: cutting it off, as a program does (D277). **Built** | 2026-12-30 |
| D303 | The crates of the assembler and the emulator are called `zasm` and `zemu`, as `zcc` (owner). What only the Z80 needs in `zasm` is in `target/z80`, the same way as in `zcc`. General and platform-specific parts are separated as far as it is worth it; the plan for the other crates is in [crates](crates.md) | 2026-12-30 |
| D304 | The emulator stays for the Z80 only, but the debugger is general as far as possible (owner). The Z80 is in `zemu/src/target/z80`, also the one list of registers with their groups and flags; the console and VS Code show what it says. The crate `debug_console` is called `zdb`, as its program. Not chosen: a trait for processors, see [crates](crates.md). **Built** | 2026-12-30 |
| D305 | The crate `debug_protocol` becomes the module `debug` of a crate `vscode`, with `answers.rs` as `responses.rs`; the crate `terminal` is called `shell`, and its `shell.rs` is `system.rs` (owner). **Built** | 2026-12-31 |
| D306 | New structure of the Rust crates, see [structure](../../structure.md): what the programs share is in one crate `zedex` with the modules `shell` and `vscode`, later also facts about platforms (owner). It uses none of our other crates. `machine_driver` and `web_display` are the modules `debug` and `host` of `zemu` (owner). Built in steps; `shell`, `vscode`, `debug` and `host` are **built**, also the Spectrum in `target/platform` and the Z80 in `target/cpu` of `zemu`, and in `zedex` the format of tapes, the character for `\n` and the characters after `\` | 2026-12-31 |
| D307 | Integration tests mirror the directories of `src`, too (owner). Proposed by the agent, built after the owner had seen it: they are in `tests/integration`, with one `main.rs` for each crate. Changes D156. **Built** in all crates | 2026-12-31 |
| D308 | A 16K Spectrum is emulated, too, as a test of the new structure (owner). D10 is about our ROM and stays. How it is built was the agent's choice: the options of all models are in `target/platform/spectrum/program.rs`; for the rest see D310. **Built** | 2026-12-31 |
| D309 | 128, +2 and +3 will be emulated, too, and the ROMs of the interfaces 1 and 2 (owner). Not yet, because memory banks cannot be switched yet. Changes D20 for the +3 | 2026-12-31 |
| D310 | Board, ROM and plugged-in hardware of the Spectrum are separate: `model`, `rom` and `extension`, see [structure](../../structure.md#larger-models-and-interfaces). Proposed by the agent, agreed by the owner. 16K and 48K are both in `model/spectrum48.rs`, `rom/original` is `rom/basic48`, and the tape drive asks whether an address is writable. Not chosen: empty files for the later models. **Built** as far as it concerns 16K and 48K | 2026-12-31 |
| D311 | ZC: names of types, such as structs, have small letters, as in C and not as in C#: `struct point` (owner). A type and a variable share one set of names, so `ball ball` is not possible; one of them needs a longer name, such as `ball_state`. The type of a function pointer ends in `_callback`, after `str_callback`, which was `Piece` (owner) | 2026-12-31 |
| D312 | ZC: function names may contain the keywords of types, `str`, `char` and `const`, although they are abbreviations, and `ptr` (owner): `store_str`, `get_str_ptr` (was `produce_str`), `get_const_str_ptr` (was `produce_constant`), `append_str_or_stars` (was `append_value`), `find_str_end`, `align_str_left`, `align_str_right` | 2026-12-31 |
| D313 | The library and the examples are in `z80/spectrum` for the hardware, and in `basic48` below it for the original ROM, no longer in `z80/spectrum48/original` (proposed by the agent, agreed by the owner). Changes D244. Further names of functions and constants in the library were changed at the same time. **Built**, machine code unchanged | 2026-12-31 |
| D314 | American spelling in the code, its comments, the messages and all documents, because programmers are used to it: `color`, `center`, `behavior` (owner). Even the Spectrum has `RANDOMIZE`. **Built** | 2026-12-31 |
| D315 | Before the ZC compiler goes on (step 9d), the emulator gets more hardware: contention, memory banks for 128, +2 and +3, and the ROMs of the interfaces (owner). First the plans, [contention](contention.md) and [memory banks](memory_banks.md). No sound, Microdrives or disk drives yet; TAP files are enough. Changes D64 and the order in D309 | 2026-12-31 |
| D316 | The CPU waits for the ULA by default, as on the real machine (owner). `--contention off` is for measuring: the same code then always takes the same time. **Built** for 16K and 48K, see [contention](contention.md) | 2026-12-31 |
| D317 | `--rom` takes several files behind one another, `--rom 128-0.rom 128-1.rom` (owner). Not chosen: the option once for each file. **Built** with the 128; the 16K and 48K have one ROM | 2026-12-31 |
| D318 | Addresses in the debugger with memory banks (owner): `C123` is a CPU address in every bank, `3:C123` the same with bank 3 there, `3@0123` an address in bank 3, wherever it is visible. ROMs are `rom0` to `rom3`, Interface 1 is `if1`, a cartridge `cart`. A digit from 0 to 7 in front of the colon is a bank, not a source file. Not chosen: `C123 in bank3`, `C123@3`, `3$0123` (`$` is for registers), `3+C123` (`+` is an offset), and one number for the 128K. **Built** for the 128 and +2, `if1` and `cart`, with conditions. See [memory banks](memory_banks.md#addresses-and-breakpoints) | 2026-12-31 |
| D319 | The machine owns all memories, and the devices have none (proposed by the agent, agreed by the owner). A device only says which memory is visible where; the ULA gets the handle of the one it draws from. Changes D33. Hidden memory can be shown with `dump rom0@0556`, which replaces `dump rom.contents`. **Built** for 16K and 48K, see [memory banks](memory_banks.md) | 2026-12-31 |
| D320 | Devices can have registers in memory, because this is common in other hardware (owner). A device names the addresses, is asked before the memory, and can say that an address is not its own; the byte then goes to the memory below. The Spectrum does not use it. **Built** | 2026-12-31 |
| D321 | The debugger lists, reads and writes ports (owner): `devices`, `in PORT` and `out PORT BYTE`. No emulated time passes. The names are the agent's choice, after the instructions of the Z80. **Built** | 2026-12-31 |
| D322 | To-do list (owner): the web page shows the status of the devices, such as the visible banks. The platform supplies the data through an interface that a later local front end can use, too; the page asks for them from time to time, and not with every picture. Sound is to be planned as well. The drafts, [device status](device_status.md) and [sound](sound.md), are to be reviewed before anything is built | 2026-12-31 |
| D323 | The debugger shows the current state of the machine and does not anticipate what the hardware will do (owner). Reasons: there are too many kinds of hardware, a switch can depend on anything, such as a button that the user holds, and after the step everything is visible anyway. Built first and removed: devices that declared which fetches switch which memory, so that the debugger showed `if1:0008` before the step. With the original ROMs, the instructions at `0008` and `1708` are the same in both, so this gained only the name. The consequences are in the [manual](../../debugger.md#quirks) | 2027-01-01 |
| D324 | The front end of the emulator is a milestone of its own, after the ZC compiler (owner): better transport of the picture, sound, the status of the devices, typing that loses no keys, and the question of a local program such as Electron. Collected in [front_end](front_end.md) | 2027-01-01 |
| D325 | ZC: `print_str` prints a string that exists already (owner, also the name). ZC has no overloading and will not get it (owner), so the compiler never calls another function because of an argument; at most, a warning names the better one. `print_str` is **built** | 2027-01-01 |
| D326 | ZC: the library of a ROM says where a program can be, so that programs need no section of their own (owner). The details are open, see [zc_implementation](zc_implementation.md) | 2027-01-01 |
| D327 | ZC: `import <strings.zc> use section SLOW;` puts a file into a section (owner). To be built together with the banks. Changes D112, where only the file itself could say it | 2027-01-01 |
| D328 | ZC: `[changes]` of a function with `override` does not have to match that of the old one (owner). Changes D290 in this point. The agent added the warning `C1013` for functions that assembly calls. **Built** | 2027-01-01 |
| D329 | ZC: `[section(FAST)] override print_at;` moves a function of a library without repeating it (owner agreed to the proposal). What else can be changed in this way is open. **Built** | 2027-01-01 |
| D330 | ZC: the section `PROGRAM` is in `rom.zc`, and `override section PROGRAM { size = 0x4000; }` changes only the entries that it names (owner). Answers the open point of D326. **Built** | 2027-01-01 |
| D331 | ZC: an `override` with only a name also works for variables and tables, and only changes the attributes that it gives (owner). That only `[section]` and `[at]` are possible is the choice of the agent. One word for everything: override (owner). **Built** | 2027-01-01 |
| D332 | ZC has nothing of its own for `RST`: who uses the Z80 in this way writes assembly (owner), because ZC should fit more modern processors later | 2027-01-01 |
| D333 | ZC: `print_at_str` and `set_cursor` in `rom.zc` (owner, also the names). **Built** | 2027-01-01 |
| D334 | ZC: a section is declared with attributes, `[at(0x8000), size(0x4000), default] section PROGRAM;`, and not with `{ start = ...; }` (owner). Replaces the form in D107 and D330; what is in `{ }` there is an attribute now. **Built** | 2027-01-01 |
| D335 | ZC: `[!default]` at an `override` takes an attribute away, without brackets behind it, also if the attribute has values (owner). **Built** | 2027-01-01 |
| D336 | ZC: in `asm`, a local variable is written `(IX+pause)`, and the compiler puts its distance there. `RET` is an error except in `[naked]` functions (owner agreed to both proposals). All other rules in [zc_implementation](zc_implementation.md) are choices of the agent. **Built** | 2027-01-01 |
| D337 | ZC: an `inline` function, also a `naked` one, is inserted where it is called, without `CALL` and `RET`. `zcc` never rewrites assembly: `RET`, `JP` and similar in a `naked inline` function are a mistake of the programmer and give a warning at most (owner). Changed by D340: a normal `inline` function may also be compiled as a regular one. **Built** for `naked inline` | 2027-01-01 |
| D338 | ZC: which local variables are in registers is left to the optimizer, without a new attribute for it. Parameters of `extern` and `[naked]` functions are always where `[register]` says. A variable at a fixed address is for a whole function (owner). Who needs a value in a certain register inside of a function writes a `[naked] inline` function | 2027-01-01 |
| D339 | ZC: the address of an `inline` function cannot be taken, `naked` or not (owner). So it never needs a normal copy. Each inserted copy has its own labels, by a scope in `zasm` as for macros, and the text stays as it is (owner agreed to the proposal). **Built** | 2027-01-01 |
| D340 | ZC: `naked` is a word in front of the type, as `inline`, and no attribute any more: `naked inline void wait(...)` (owner). Older decisions still say `[naked]`. The compiler can ignore `inline` at a normal function and compile it as a regular one, but its address can never be taken (owner). **Built** | 2027-01-01 |
| D341 | ZC: `[at]` at a function or variable without `extern` is only possible inside of a section (owner agreed to the proposal), because only sections are stored. Outside, it is an error that suggests `extern`. That the rest of the section goes into the first gap that is large enough, in the order of the source, and the statement `place` in `zasm` are choices of the agent. **Built** | 2027-01-01 |
| D342 | ZC: the address of a normal `inline` function can be taken: calls by name are inserted, and a regular copy exists if something needs its address. The address of a `naked inline` function still cannot be taken (owner). Changes D339 and D340 for normal `inline` functions. Not built yet, step 10.5 | 2027-01-01 |
| D343 | ZC: `[destroys(...)]` and `[restores(...)]` instead of `[changes(...)]` (owner). Without both, no register is valid after the call, for every kind of function and pointer. Only `destroys`: all others are valid. With `restores`, alone or together with `destroys`, only what it names is valid. A register in both is an error. `[destroys]` without a list means all registers, as without any attribute, and `[restores]` without a list means that all are valid. Replaces `[changes]` in D130, D210, D213, D214, D230, D241 and D328, whose rules stay. Not chosen: `[changes(nothing)]`, which is not the style of C; `[nodestroy]`; only `restores`, where routines of the ROM need long lists. **Built** | 2027-01-01 |
| D344 | ZC: registers that do not take part in `[destroys]` and `[restores]` depend on the platform, are documented, and are an error if they are named (owner). That these are `IX`, `IY` and `SP` on the Z80 is the choice of the agent, and so is the error for a result in `[restores]`. A ROM routine that changes `IX` gets a `naked inline` function around it that saves `IX`, as `beep`. **Built** | 2027-01-01 |
| D345 | `zcc`: everything about registers, also what `[destroys]` and `[restores]` mean, belongs to the processor in `target/z80`, and the general part only asks through an interface (owner). That the interface is `target.rs` with types that hide their content, and not a trait, is the choice of the agent: there is one processor, and a trait can follow with the second one. **Built** | 2027-01-01 |
| D346 | ZC: `[at(0xC000), size(0x400)] extern section ROM_VARIABLES;` instead of the attribute `noload` (owner). The assembler gives addresses to the variables in it and writes them into the image, but the section is not stored. For every image, not only ROMs. Global and `static` variables are treated in the same way there. An `extern` variable with `[at]` is different only in that something else has chosen its address. `zasm` has the same word behind a comma. Replaces `noload` in D201, D222, D223 and D225. That an `override` can make a section `extern`, but not the other way round, is the choice of the agent. **Built**, see [zc_implementation](zc_implementation.md) | 2027-01-01 |
| D347 | ZC: in a ROM, `boot()` is a function of the program and sets the variables itself, by calling a function that the compiler supplies, because it may have to look for RAM or switch banks before (owner). What is at 0x0000 is provided by the part for the processor (owner). Its name is probably `init()` (owner): short, and no programs exist yet that use it. Not chosen: `reset`, which is misleading, because variables loaded from tape are not set again; `initialize_variables`, which is too long. Changes D224. replaced by a table and a library function, see D352; `boot()` is step 10.4b | 2027-01-01 |
| D348 | ZC: a function with `override` and a block keeps `[at]` and `[section]` of the other one, unless it gives others; `[!at]` takes the address away, for example to replace a routine of the original ROM (owner). That nothing else is kept is the choice of the agent, because all other attributes describe the code. Changes D290. **Built** | 2027-01-01 |
| D349 | ZC: `readonly` stays, although `variables(NAME)` alone would be enough to send the variables of a ROM away (owner): it says openly what the section is, and may get another use | 2027-01-01 |
| D350 | `zcc`: files end behind the last byte that is used, and `--no-truncate` fills them with 0 to the end of the last section; `--truncate` is the default (owner). The owner proposed `--truncate-tap`. That it is called `--truncate` and counts for `--output`, too, is the choice of the agent, because a ROM is written with `--output`. The last one on the command line counts. **Built** | 2027-01-01 |
| D351 | ZC: `init()` is possible in every program, not only in a ROM, and never means the `init` of a ROM whose header is imported. A program may have an `extern` section and not call it, because another tape can set the variables later; otherwise it is a mistake of the programmer. The compiler warns, and uses what it knows about whether the program is a ROM (owner). Choices of the agent: nobody else can declare the name; `override` can replace the function; a ROM is recognized by a stored section that contains the address 0; the warning is `C1016` and stands at the section; the values are stored in the section of the function with the call. Changes D347 and refines D225. **Replaced by D352** | 2027-01-01 |
| D352 | ZC: `zcc` supplies a table, `MEMORY_TABLE`, with rows of the type `memory_block`, and the library the function `set_memory` that clears and copies what is in it; the program calls `set_memory(MEMORY_TABLE)` itself (owner). There is no `init()` any more, and no warning `C1016`: more to write is acceptable for a ROM, but not for programs in RAM (owner). Setting the variables of several ROMs is a task of the programmer (owner). The Rust code that writes instructions instead is kept with its tests (owner). Choices of the agent: the table is an argument and not hidden in a function; the compiler declares the type, too, so that it cannot differ from the library; one table for both kinds, with the source 0 for clearing and a last row with the size 0; nobody else can have the two names; the table and the values are in the section of what uses them first, and only if something does. Replaces D351, changes D347. **Built** | 2027-01-02 |
| D353 | Compression is put aside and stays on the long-term to-do list (owner). Start values are too few, and constants are better used directly in the ROM. A routine in the ROM that unpacks loaded images for user programs may come later (owner) | 2027-01-02 |
| D354 | ZC: `memory_block` and `MEMORY_TABLE` are declared in the library and not by the compiler, so that only programs with the import have them: this is for ROMs (owner). If somebody changes the struct so that it does not fit `zcc`, that is their responsibility; there is no check (owner). Whoever writes a ROM has to know more than other programmers, and gets examples instead of warnings (owner). A ROM has a function `boot` and no `main` (owner). Choices of the agent: `zcc` fills the table if it is `extern` and has no address, so the one of a ROM can be declared with `[at]`; the declarations are in `<memory_table.zc>`, which both versions of `<memory.zc>` import. Changes D352. **Built** | 2027-01-02 |
