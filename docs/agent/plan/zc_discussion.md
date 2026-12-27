# Discussion of ZC

The questions to settle before `zc` is written, for [zc_compiler](zc_compiler.md), the description by the owner. We
go through them in this order, because later ones depend on earlier ones. The owner decides; `*` marks the
recommendation. A settled question gets its answer here and a number in [decisions](decisions.md).

**Settled already:** cross-compiler only; one program without a linker; no macros, `union`, bit fields or nested
functions; assignment and `x++` are statements, no `++x`; `switch` without fall-through and with a `default`; whole
type in front, `u8[32] line`; order of registers for arguments (D38); arithmetic routines from the ROM where they
exist (D76).

| Round | Subject | Questions |
|---|---|---|
| 1 | Basis of the language | 1-4 |
| 2 | Variables and expressions | 5-10 |
| 3 | Numbers beyond 8 bits | 11-14 |
| 4 | Functions and registers | 15-19 |
| 5 | Placement in memory | 20-24 |
| 6 | Inline assembly | 25-26 |
| 7 | Library, streams, ROM and BASIC | 27-32 |
| 8 | Command line and first version | 33-34 |

## Round 1: basis of the language

**1. Names of the types.** **C (D81)**
- A: as in C: `char`, `int` (16 bits), `unsigned int`. Familiar, but long for the unsigned types that a Z80 needs most,
  and it must be defined whether `char` has a sign.
- B: as in C#: `byte`, `sbyte`, `short`, `ushort`; `int` has 32 bits. One word each, but `int` is the slow one.
- C*: `u8`, `i8`, `u16`, `i16`. Short, and the size is visible, which matters on this CPU.

**2. Order of declarations.** **B (D82)**
- A: declare before use, with a declaration in advance where needed, as in C. It was needed only for a compiler on the
  Spectrum.
- B*: any order. The compiler reads everything first. No declarations in advance, and files can include each other.

**3. What `include` does.** **B (D83)**
- A: inserts the text, as in C. Settings of the outer file apply inside, and those of the inner file go on after it.
- B*: adds a file to the program, once, however often it is named. Each file is read by itself, and its settings,
  such as the current section, end with it.
- C: like B, but names are used with their file: `keyboard.read_key()`. No name collisions, more to write.

**4. Conditional compilation.** **B, with `#define` (D84)**
- A: `#if` on lines of text, as in C. Can cut anywhere, even inside a statement; the part left out is not checked.
- B*: `if` around whole declarations or statements, with constants that `-D NAME=VALUE` can set. The part left out must
  still have correct syntax, but its names need not exist.
- C: none; a different main file for each ROM includes the right files.

### Questions that came out of round 1

**R1. `include` and the current section.** **B (D87)**. Wish of the owner: a file can load another one into slow memory
on purpose. A file is read only once, but several files may include it, each in another section.
- A: the included file starts in the section that is current at the `include`. Short, but if two files include it from
  different sections, the first one wins, and the order of the lines decides without notice.
- B*: the `include` says it: `#include "help.zc" in slow`. A plain one says nothing about placement, and the file goes
  to the default section. Two that name different sections are an error.
- C: placement only inside the file itself. Then a general file cannot be placed by the program that uses it.
- In all of them: a `section` line inside the file is stronger, and ends with the file. Files that the included
  file includes are not affected by B.

**R2. Notation of placement, registers and similar hints** (replaces question 20). **B (D88)**
- A: own words, as in the samples: `u16 pitch in HL`, `at 0x03B5`, `changes AF`. Easiest to read, farthest from C.
- B*: attributes of C23, `[[at(0x03B5), changes(AF, BC)]]`, and the old keyword `register(HL) u16 pitch`. A new hint needs
  no new keyword. Compilers for C23 ignore attributes that they do not know, but not `register(HL)`.
- C: words like those of SDCC: `__at(0x03B5)`, `__naked`. Known to people who write C for the Z80.
- In all of them, `section slow;` is a statement that switches for all that follows.

**R3. Meaning of `#define`.** **B, always a number (D89)**. Read by the parser, not by a preprocessor before it. With parameters it is an error.
- A: replaces text, as in C: after `#define SIZE 2 + 3`, `SIZE * 2` is 8.
- B*: a constant with a value: `SIZE * 2` is 10. A warning where C would give another result, so bracketed ones are
  the same in both.

**R4. What can be calculated at compile time.** **A for now (D90), taken up again in R10**
- A: operators, constants and `sizeof`.
- B*: also calls of `inline` functions that only return an expression: `const u8 PAPER = mix_colours(BLACK, WHITE);`. This
  replaces macros with parameters.
- C: any function, run by the compiler. It could fill tables, but the compiler then needs an interpreter for ZC.

**R5. Order for `#if`.** Follows from D82. Constants used by an `#if` have to be defined before it, or by `-D`. Otherwise the compiler would need
the answer before it can read the question. Everything else can be in any order.

**R6. Where functions and variables go.** Status: open. Settled by the owner: no `section` line that switches for all that
follows; placement is an attribute of a function or variable (D94). Wish: put functions into a ROM without changing
their files. Proposal:
- *Defining* a section, only in the main file: `#pragma section(rom, start = 0x0000, size = 0x4000, read_only, variables = ram)`.
- *Choosing* it, strongest first: `[[at(ADDRESS)]]`, `[[section(NAME)]]`, `#include "help.zc" in NAME`, the section
  marked `default`.
- *Variables*, global and `static`, go where the functions of their file go, unless this section says `variables = ram`.
  This one word is enough to compile any file for a ROM.
- *Names for a purpose:* a general file may say `[[section(fast)]]`. The main file decides what this is, also as another
  name: `#pragma section(fast, same_as = rom)`.
- *Copied code* (`relocate`): `#pragma section(fast, start = 0xF000, size = 0x0400, stored_in = rom)`. It is stored in the ROM
  and runs in RAM. The program copies it at its start.

**R7. Should `in NAME` be stronger than an attribute in the file?** Status: open
- A*: no. `[[section(fast)]]` has a reason, such as timing. The main file can still give `fast` another meaning.
- B: yes, everything in the file moves.

**R8. A section marked `default`.** Everything without any placement goes there. Status: open
- A*: exactly one. One can always tell where something is.
- B: several, filled in their order: "anywhere, up to the compiler". Needs the feature of question 22 B in `zasm`.

**R9. `#`, keyword or attribute?** Status: open. Proposal:

| Form | Is for | Ends | Example |
|---|---|---|---|
| `#...` | how to read and build the source; from here on, or for the whole program | with the line, no `;` | `#include`, `#define`, `#if`, `#pragma section`, `#pragma warning` |
| keyword | what is in the program | with `;` or a block | `struct`, `const`, `extern`, `static`, `asm` |
| `[[...]]` | a remark on the next thing only | | `[[at]]`, `[[section]]`, `[[register]]`, `[[naked]]`, `[[warning]]` |

- A C compiler ignores unknown pragmas and attributes, so this stays close to C. Only `#include ... in` differs.
- No `[[pragma]]` and no `#section`: each thing has one form. `warning` has both, because its reach differs.

**R10. Functions where a constant is required**, such as `u8[area(4, 8)] map;`. Status: open
- A: never. Array sizes, `case` and start values of `const` use operators and constants only.
- B*: allowed if the function is constant: one `return` with parameters, constants and other constant functions.
  The checker finds out, otherwise it is an error. Not in `#if`, which is decided before functions are known.
- C: like B, also with variables and loops. Needs an interpreter with a limit for endless loops.
- In all of them this belongs to the general part, and what is allowed never depends on `-O`. Where no constant is
  required, `-O0` really calls the function, and an optimization may use the same calculation.

**R11. `static` variables.** Status: open. With `variables = ram` of R6 they need no attribute of their own; `[[section]]` can still
place a single one.

## Round 2: variables and expressions

**5. Where local variables are declared.** Status: open
- A: only at the start of the function.
- B*: at the start, and in `for (u8 i = 0; ...)`, where the variable ends with the loop and frees its register.
- C: anywhere in the function, valid from there to its end.

**6. `static` variables in functions.** Status: open
- A: none; a global variable does the same.
- B*: yes. Fixed address, seen only inside the function, keeps its value. Faster than the stack, but not for recursion.
- C: *all* locals have fixed addresses unless the function is marked `recursive`. Fastest, and unused space can be shared
  between functions, but it reverses D5.

**7. Names for types (`typedef`).** Status: later, for standard C
- A*: none. Structs have names, and numbers have their built-in types.
- B: `typedef`, only as another name for the same type.
- C: new types that do not mix, so that a row is never passed as a column.

**8. Conditions.** Status: open
- A: any number, as in C: `if (count)`.
- B*: only comparisons and `bool`: `if (count != 0)`. Fits the rule against assignments in expressions.

**9. Order of `&`, `^`, `|`.** Status: open
- A: as in C, after comparisons: `x & 1 == 0` means `x & (1 == 0)`.
- B*: before comparisons, as in `zasm`.
- C: brackets are required when they are mixed.

**10. Constants.** Status: open
- A: only `const u8 NAME = 5;`, a number without memory.
- B*: also `enum { A, B }` as a list of such constants.
- C: `enum` as a type of its own, so that `switch` can check that all values are there.

## Round 3: numbers beyond 8 bits

**11. Width of a calculation (D6).** Status: open
- A: everything in 16 bits, as in C. Safe, but slow and large.
- B*: in the width of the operands, or of the target if it is wider; a warning where bits may be lost.
- C: always the width of the operands; wider only with a cast.

**12. 32-bit integers.** Status: open
- A: none.
- B*: reserved now, built after 8 and 16 bits work. In `HL` and `DE` together, by calls of routines.
- C: from the start.

**13. Floating point.** Status: open; the format itself is phase 5b
- A: the format of the ROM in use, 5 bytes on the original one. Uses its calculator, but a program behaves differently on
  each ROM.
- B*: one type of 4 bytes everywhere; the 5 bytes of the original ROM are a struct with functions, without operators.
- C: no operators, only functions, for both.
- With B: is it called `f4` or `f32`?

**14. How operators find their routines.** Status: open
- A: built into the compiler for each ROM.
- B*: fixed names such as `multiply_u16`. A library has them all; the header of a ROM can replace any.
- C: operators can be defined in ZC for any struct. Most general, but hides costs.

## Round 4: functions and registers

**15. Registers given for our own functions.** **B (D91)**
- A: only for `extern` and `naked` functions. Others follow the convention.
- B*: for all, and always obeyed. This is simple to check: `in HL` says where the value *arrives*. Any value can be moved
  there, so it is only an error if a register is used twice, has the wrong size, or is `IX`, `IY` or `SP`. Moves that
  cost extra time are reported with `-Wslow`.
- C: only a wish; the compiler may choose another one and reports it.

**16. Registers for local variables**, such as `u8 count in B`. **B, a warning that can be made an error (D86, D91)**
- A: none; the compiler chooses. Ruled out.
- B*: a wish, with a warning if it is not fulfilled.
- C: obeyed or an error. Here it can really fail: `B` may be needed for something else.
- Idea for the first version: generated code calculates only in `A`, `HL` and `DE`. Then `BC` is free for one `u16` or two
  `u8`, and hints and loop variables can use it without an optimizer. Around calls it is saved with `PUSH BC`.

**17. What a called function destroys.** Status: open
- A: always everything except `IX` and `IY`. Simple; values that are still needed go to the stack.
- B*: `zc` sees the whole program and finds out for each function, as an optimization. A is the rule wherever it
  cannot know, such as for calls through pointers.
- C: called functions save what they use. Safe, but often for nothing.

**18. Several results.** Status: open
- A*: one result; more through pointers, or a `naked` function for a ROM routine.
- B: `u8 key, bool valid = read_key();` with a register for each. Fits ROM routines such as `KEY_SCAN`.
- C: a small struct as result, in registers.

**19. Short functions instead of macros.** Status: open
- A: none; calls everywhere.
- B*: `inline`, obeyed.
- C: the compiler decides by itself.

## Round 5: placement in memory

**20. Notation.** See R2. Every section is named explicitly, also for variables (D85).

**21. Included files with their own placement.** Status: open
- A: they may define sections with addresses. Two files can then disagree.
- B*: only the main file gives addresses. Included files can name purposes such as `fast` or `slow`, and it is an error
  if the main file does not define them. A file without any goes to the default section.
- C: included files cannot say anything about placement.

**22. A section is full.** Status: open. `zasm` already reports this as an error today, and only `zasm` knows the sizes.
- A*: an error that says how many bytes are too many and lists the largest functions. The programmer decides.
- B: the program names the way out: `section fast, ..., then = slow;`. `zasm` moves whole functions and reports each.
  Needs a new feature in `zasm`; it can be added to A later.
- C: automatic, wherever there is space. A small change can then make the program slower without notice.

**23. Place of the stack in programs for tape.** Status: open
- A: below the program, as now. In slow memory if the program starts there.
- B*: the main file can give a place; otherwise A.

**24. Start values of global variables.** Status: open
- A: none; the program sets everything.
- B*: loaded with the program; an error in a ROM. Not set again at a second start.
- C: a copy is kept and copied at each start. Works in a ROM too, costs the bytes twice.

## Round 6: inline assembly

**25. What `asm` can use.** Status: open
- A: only global names.
- B*: also local variables, parameters and struct offsets, and `CALL` of ZC functions. The block itself puts the
  arguments into their registers.
- C: also calls in ZC notation inside the block.

**26. What an `asm` block changes.** The code is trusted (owner, 2026-12-27). It has to leave `SP` and `IX` as they were.
Status: open
- A: everything, unless `changes` lists it.
- B*: found with the parser of `zasm` and a table of effects, see [zc_implementation](zc_implementation.md); `changes` is stronger.

## Round 7: library, streams, ROM and BASIC

**27. Streams.** Status: open
- A: only those of the original ROM: `open_stream(2)`, then everything printed goes there. Costs nothing, but there is
  one current stream, and it exists only on that ROM.
- B*: a stream is a struct with pointers to a read and a write function, and is passed along: `print(&screen, "Hi")`.
  Works on every ROM. The channels of the original ROM have such pointers, too, so they can be used through it.
- C: numbers with a table of our own, as in the original ROM, but passed along: `print(SCREEN, "Hi")`.
- D: no streams; each device has its own functions.

**28. Tape and disks as streams.** Status: open
- A: everything is a stream of single bytes, with a buffer. A tape cannot stop inside a block.
- B*: two kinds: streams of bytes (screen, keyboard, printer), and blocks (tape, Microdrive, floppy). A stream on top of
  blocks can be added by the library.

**29. Printing with a format.** Status: open
- A: `print_text`, `print_number`, one call for each part.
- B: `printf` that reads its text while the program runs. Needs a variable number of arguments, and code for every format.
- C*: written like B, but the compiler turns it into the calls of A. Only what is used gets into the program.

**30. Headers for the original ROM.** Status: open
- A: written by hand.
- B*: written by hand once, with types; a test compares registers and addresses with `spectrum48.inc`.
- C: generated from `spectrum48.inc`, which would need types.

**31. BASIC and ZC.** Status: open
- A*: `USR` starts `main`, whose `u16` result is what `USR` returns (in `BC`).
- B: also a library that reads and writes BASIC variables, for arguments.
- C: also new BASIC commands, through the error routine. Works only with tricks on the original ROM.

**32. Dynamic memory** is only a library, as the owner wrote. To choose with the library: none at first*, or a simple one.

## Round 8: command line and first version

**33. Command line.** Status: open
- A*: `zc game.zc -o game.tap` runs `zasm` itself; `-S` stops after the assembly. Options like GCC: `-O`, `-W`, `-D`, `-I`.
- B: `zc` only writes assembly; the user calls `zasm`.

**34. First version.** Status: open
- A*: the whole language without optimizations, then these one by one (D45).
- B: a small language with registers used well from the start.

## Later

- Standard C as input: `typedef` (names such as `int` for our types), `u8 line[32]` beside `u8[32] line`, and
  declarations in advance, which are read and ignored.
