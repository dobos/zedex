# Discussion of ZC

The questions to settle before `zcc` is written, for [zc_compiler](zc_compiler.md), the description by the owner. We
go through them in this order, because later ones depend on earlier ones. The owner decides; `*` marks the
recommendation. A settled question gets its answer here and a number in [decisions](decisions.md).

**Settled already:** cross-compiler only; one program without a linker; no macros, `union`, bit fields or nested
functions; assignment and `x++` are statements, no `++x` (changed later, D146); `switch` without fall-through and with a `default`; whole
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

**R1. `include` and the current section.** **Replaced by R6**. Wish of the owner: a file can load another one into slow memory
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
- B*: also calls of `inline` functions that only return an expression: `const u8 PAPER = mix_colors(BLACK, WHITE);`. This
  replaces macros with parameters.
- C: any function, run by the compiler. It could fill tables, but the compiler then needs an interpreter for ZC.

**R5. Order for `#if`.** Follows from D82. Constants used by an `#if` have to be defined before it, or by `-D`. Otherwise the compiler would need
the answer before it can read the question. Everything else can be in any order.

**R6. Where functions and variables go.** **Settled (D94, D97, D98).**
- Definition: `#section rom, start = 0x0000, size = 0x4000, readonly, variables = ram`.
- *Choosing* it, strongest first: `[[at(ADDRESS)]]`, `[[section(NAME)]]`, the one section marked `default`.
- `variables = NAME` is possible for every section. Without it, variables go where the functions go.
- No `#include ... in NAME`. This replaces R1.

**R7. `#` or keyword.** **Settled (D107):** `#` is for what decides which text is compiled; keywords are for what is in the program.
A section is defined with a keyword, see `line_editor.zc`:

    section ROM {
        start = 0x0000;
        size = 0x4000;
        readonly;
        default;
        variables = RAM;
    }

**R9. A section that is not defined** is an error. **Settled (D107).** There are no guards.

**R14. Notation of hints.** **B, `[at(0x1A1B), changes(AF, BC)]` as in C# (D108).** No declaration or statement begins with `[` otherwise; array sizes and
indexes have it behind a type or a name.

**R15. Compatible with C?** **No, but never different without notice (D109).** Where C code means something else in ZC, there is an error or
a warning: `010`, an empty `case`, `#define A 2 + 3`, sums of `u8` that lose bits.

**R16. Variables in every block.** **B (D110).** A name that hides an outer one is an error, as in C#.

**R17. Using a section for a whole file.** **`use section HELP;` at the top (D112).** A definition only describes memory. `use` may get
other meanings later, such as `use section LOW_RAM for variables;`.

**R18. How to add another file.** **`import "keyboard.zc";` (D112).** Each file is read once, the order does not matter, files can import
each other, and what is set for one file ends with it.

**R19. Is `in NAME` needed when adding a file?** **No (D112)**, changed by D327: `import "help.zc" use section SLOW;` will be possible. A file without `use section` goes to the `default` section. If no
section is marked `default`, a function without a section is an error.

**R20. How far does `#define` reach?** **To the end of its file (D113).** `-D` on the command line is for all files. A `const` is known in the whole
program, and a second one with its name is an error.

**R21. Files of the project and of a library.** **A. `<...>` works as soon as `-L` is used; no default directory yet (D114)**. Proposal: as in C, but without its search in both places.
- A*: `import "ball.zc";` is a file of the project, relative to the importing file. `import <text.zc>;` is a file of a library, from the
  directories of `-I` and that of `zcc`. Neither looks in the place of the other.
- B: `import text;` without quotes for a library, as in C#.
- C: only `"..."`, first beside the file, then in the libraries. A file of the project can then hide one of the library.

**R22. One source for several machines.** **`-L lib/spectrum48` chooses the machine for now. A short `--machine NAME` with a default may follow (D114)**. The directory of the machine is searched
first, then the common one: `-L lib/spectrum48 -L lib/common`. A portable program says `import <hardware.zc>;` and gets the file of its machine, with constants,
ports and sections. No `#if` is needed in the program.

    lib/common/text.zc
    lib/spectrum48/hardware.zc, original_rom.zc
    lib/cpm/hardware.zc

A machine is hardware *and* ROM: the same Spectrum with an interface that brings its own ROM is another machine. Its directory only needs what
is different, and `-L` lists it in front of `lib/spectrum48`.

**R23. Who defines sections?** **B (D115)**.
- A: only the main file.
- B*: any file, but each section once in the whole program, like a `const`. So the layout of a machine is a file
  that is imported. The values are constant expressions, so a layout can use `const u16 RAM_START` from another file. This
  needs no `#define`, because sections are not needed while the text is read.

**R24. Names of sections.** **a convention of the libraries, not of the language (D115)**, in capitals (D167). Files of a library use only these names. A file of the
machine, `import <machine.zc>;`, defines all of them; the compiler has none built in. Where there is
no difference, one is another name for the other: `section SLOW { same_as = CODE; }`. Programs can add their own.

| Name | For |
|---|---|
| `CODE` | functions and constants |
| `VARIABLES` | variables |
| `FAST` | code that has to be fast, such as drawing |
| `SLOW` | what is rarely needed; the contended memory of the Spectrum |
| `STACK`, `HEAP` | only reserved |
| `SCREEN` | memory of the display, only reserved |

The program asks for their places with `start(STACK)`, `end(STACK)` and `sizeof(STACK)`, also in `asm`: `LD SP,end(STACK)`. The compiler does
nothing special with them.

**R25. Private names.** **B. The same name twice is an error (D116)**. Without namespaces, all files share their names.
- A*: as in C, `static` in front of a function or global variable: only known in this file. Two files can use the same name.
- B: no private names.

**R26. Where `import` can stand.** **A (D117)**
- A*: only at the top of a file, before the first declaration, as `using` in C#; `#if` around it is possible.
- B: anywhere.

**R27. Memory banks** (D22; idea of the owner: also cooperative multitasking on a machine of our own, for fun). Several sections at the same
address, of which only one is visible: `section task1 { start = 0xC000; size = 0x4000; bank = 1; }`. Status: open, being discussed in [zc_banks](zc_banks.md). It does not change
`import`.
- Step 1: `bank` in the definition. Sections may overlap if their banks differ. Each is written to a file of its own, which `zasm`
  can do already. The program switches with its own `asm`.
- Step 2: the compiler knows the bank of each function and variable, and reports a direct use from another bank. This finds the typical mistake.
- Step 3: `[banked]` functions are called through a small routine in common memory that switches, calls and switches back.
- A pointer has 16 bits and does not say to which bank it belongs. Pointers with a bank need 3 bytes and are slow; not planned.
- Multitasking needs only step 1: each task has its own bank with code, variables and stack, all compiled for the same addresses. So no
  relocatable code is needed either. The scheduler is in common memory and changes `SP` and the bank.

**R12. Code that is stored at one address and runs at another.** Two different things:

| | Code knows its address | Who changes it |
|---|---|---|
| *Copied* code | yes, one, fixed when compiling | nobody; the program copies the bytes with `LDIR` |
| *Relocatable* code | no, any | a loader adds the address to each pointer, with a list of their places |

- Settled by the owner: `zcc` compiles copied code as if it were in RAM already. Copying is done by the program.
- Then only one question is left: how do the bytes get into the ROM image? `zasm` can already write a section to a file of
  its own (`file = "fast.bin"`). To put them into the same image, `relocate` of `zasm` is planned. Notation when we get there.
- The word `relocatable` stays free for the second kind. Wanted later, as well as banks (owner, 2026-12-27).

**Addresses inside relocatable code** (owner, 2026-12-27: must not be forgotten). Moving a section changes the address of everything in it. So its list has to name each
place with such an address:

| Where the address is | Can the loader correct it? |
|---|---|
| in an instruction: calls and jumps, global variables, constants passed by address (`in`, `&`, texts) | yes, one entry each |
| in start values: tables of pointers or functions | yes, one entry each |
| in bytes behind a call (`[atreturnaddress]`) | the bytes move along and need nothing; an address among them needs an entry |
| only one half, `LD A,address / 256` | only with a special entry |
| stored by the running program in a variable | **no**. Move the code before it runs, never afterwards |

- An address *outside* of the moved section must not be changed. So the compiler has to know for each address to which section it belongs, also in `asm` blocks.
- Constants should go into the section of the code that uses them. Otherwise code and constant can move apart.
- `in` is safer than a pointer: it cannot be stored, so it is gone when the function returns.
- The same with banks (R27): a constant in the bank of the caller is not visible in a function of another bank. Passing its address there has to be an error, or it needs a copy
  in common memory.

**R13. Memory that is not ours.** A `section system` with `reserve` and without contents is enough, *if* overlapping
sections are an error. `zasm` does not report this today (tested 2026-12-27): only bytes at the same address
are found, not reserved memory. To be added to `zasm`. Sections with a `file` of their own may still overlap.

**R10. Functions where a constant is required**, such as `u8[area(4, 8)] map;`. **B (D99)**
- A: never. Array sizes, `case` and start values of `const` use operators and constants only.
- B*: allowed if the function is constant: one `return` with parameters, constants and other constant functions.
  The checker finds out, otherwise it is an error. `condition ? a : b` is allowed there (D111), and only the chosen side is
  calculated. So a constant function can call itself, and needs a limit for the depth. Not in `#if`, which is decided before functions are known.
- C: like B, also with variables and loops. Needs an interpreter with a limit for endless loops.
- In all of them this belongs to the general part, and what is allowed never depends on `-O`. Where no constant is
  required, `-O0` really calls the function, and an optimization may use the same calculation.

**R11. `static` variables.** **Settled with R6.** With `variables = RAM` of R6 they need no attribute of their own; `[section]` can still
place a single one.

**R28. `switch` as in C#.** **Settled (D122).**
- `break` ends the `switch`. `continue` goes on with the loop around it.
- Each case ends with `break`, `continue`, `return` or `goto`. Otherwise it is an error. So `zcc` finds every place where C code runs into the next case.
- `goto case 2;` and `goto default;` go on with that case, without a test. Other uses of `goto` do not exist.
- A `default` is required, as decided before (D80). C# does not require it.
- Several values: `case 1, 2:`, or `case 1:` directly in front of `case 2:`. A repeated value is an error.
- To leave the loop around a `switch`: change the condition of the loop, or `return`.

**R32. `else if` and `#elif`.** As in C and C#: `else if` is no word of its own, only an `else` whose statement is another `if`. For directives,
where this does not work, there is `#elif`.

**R33. Type of a function pointer.** **B with the word `function` (D226).** In C it is `void (*handler)(u8 key)`, with the name in the middle.
The owner (2026-12-28): B or C, as A looks strange. B is preferred, but not with the word `delegate`: in C#, a delegate can have variables of its surroundings with it
(a closure), and ours never will. So `function void Handler(u8 key);`, then `Handler handler = on_key;` and `handler(5);`. The names of the parameters are optional there (D227).
A pointer can be empty (D229), and its type can have the attributes of a function (D230). Written in step 6e-3.
As in C, `handler = &on_key;` and `(*handler)(5);` are possible, too (D231).
With the whole type in front:
- A: `void(u8)* handler;`, the declaration of the function without its name, and `*`. An array of them: `void(u8)*[8] handlers;`.
- B*: `delegate void Handler(u8 key);` as in C#: a type with a name, then `Handler handler;`. Its parameters can have attributes such as
  `[register(HL)]`, which would be hard to read in A.
- C: as in C.

**R34. Bytes behind a call.** **C, for `extern` functions (D127).** The owner sees it as a calling convention of its own. The return address on the stack
is the address of the bytes. The routine decides where it goes on:

| Kind | Example | Goes on |
|---|---|---|
| never comes back | `RST 8` in the ROM: number of an error | where `ERR_SP` says |
| fixed number of bytes | hook codes of the Interface 1 and esxDOS: `RST 8` and a code | behind the bytes |
| the bytes say where they end | `RST 0x28`: commands up to `0x38`; a text up to 0 | behind the last byte |

- A: only with `asm`.
- B: an attribute of the function with fixed bytes, `[at(0x0008), data(0x32)]`. One declaration for each code.
- C*: a **place for a parameter**, next to register and stack: `[atreturnaddress] u8 code`. The argument has to be constant, because it is part of the
  program. An array, `[atreturnaddress] u8[] commands`, covers the third kind; its end mark is written by the caller. Execution goes on behind
  the bytes, or never with `[no_return]`.
- Types for C: everything with a known size and a constant value: numbers, addresses, structs, arrays. For `u8[]`, the size is that of the argument, and the
  *content* stands behind the call; a `u8*` would put the 2 bytes of an address there.
- The bytes belong to the code of the *caller* and go into its section. They are never written, so `readonly` is no problem.
- For the compiler, a call and its bytes are **one step** that nothing can separate. A last `CALL` with `RET` behind it must not become `JP`:
  the routine would find the wrong return address. An `extern` function is never inlined; in an own one the parameter becomes a constant.
- Own functions with a list of any length would need a pointer that begins at the return address, and return to where it points at the end.
- Own functions could use C too: the compiler begins them with `POP HL`, `LD A,(HL)`, `INC HL`, `PUSH HL`. For one byte this
  saves 1 byte for each call and costs 27 T more than a register. Not needed for the first version.

**R35. Functions that never return.** Put off by the owner. `RST 8` with an error, or a jump into BASIC.
- A: nothing. The compiler wants a `return` behind the call, and keeps registers for code that never runs.
- B*: `[no_return]`. Code behind such a call gives the warning for code that is never reached.

**R40. Using the calculator of the ROM.** **D (D128, D129).** The owner rejected: expressions turned into commands of the calculator by the compiler (a compiler
within the compiler), functions such as `push_number` and `multiply` in the order of the stack, and lists built by macros or constant functions.
- How z88dk does it: `double` is a normal type. For `a * b` its compiler calls the function `dmul`, one of a fixed set. Its library for the ROM has a small
  assembly function for each: put both numbers on the calculator stack, `RST 0x28` with one command and the end, take the result back. Another library with the same names
  calculates without the ROM.
- D*: the same in ZC, which is B of question 14: `a * b` with `f5` calls `multiply_f5`, as `a * b` with `u16` calls `multiply_u16`. The compiler knows only the name.
  Left side, right side and result are addresses in registers. The functions are written once, in ZC, with `calculate` (R34). Changes D78: `f5` gets operators.
- Tried in the emulator, `7.5 * 10.25 + 1.125` with the result stored:

| Way | T | Bytes in the program |
|---|---|---|
| one list of commands | 10035 | 9 |
| D, addresses in registers | 9966 | 24, and about 20 for each operator, once |
| like z88dk, first number on the machine stack, second in a fixed place (its functions rebuilt, loading and storing are ours) | 12306 | 36, and the functions |

**R41. Operators for types that the Z80 does not know.** **Settled in principle (D128, D129).** Integers mixed with `f5`, constants and the form of the functions are a proposal, needed in step 5:
- For each operator and type, the compiler asks the description of the target: is there an instruction? If not, it calls a function with a fixed name. For `u16`: `+` is
  an instruction, `*` is `multiply_u16`. For `f5`, all are functions. An `inline` function is inserted instead of called.
- `f5` is a type of its own: `struct f5 { u8[5] bytes; }`. A `typedef` would only be another name for `u8[5]`, and all arrays of 5 bytes would get the operators.
- Names: `add_ subtract_ multiply_ divide_ negate_ is_equal_ is_less_` and the name of the struct. The other comparisons follow from the last two.
  A missing function is an error where the operator is used.
- Form: `void add_f5(f5* left, f5* right, f5* result)`, addresses, registers as declared. `result` can be the same address as `left` or `right`.
- Integers: if one side is `f5`, the other one is converted by `convert_u8_to_f5`, or first to `u16`, whatever exists. Back only with a cast: `(u8)x`.
  As in C, each operator looks only at its own two sides: `i / 2 * x` divides integers first.
- Mathematical functions such as `sin_f5` are plain functions of the library, no matter for the compiler. Inside, one list for the calculator is enough.
- Open: whether a function can return a struct in an expression, `y = sin_f5(x) * z`. The compiler could pass the address for the result, as for operators.
- Constants, `x * 1.5` and `x * 2`: the bytes are calculated by the compiler, and stored once. It needs a description of the format for that, such as
  `[float(exponent = 8, bias = 128, mantissa = 32)]` at the struct. Details in phase 5b.

**R42. Numbers with a fraction, and conversions.** Status: open, idea of the owner: the platform says what a number in the source is, and which conversions happen silently.
- The lexer keeps `1.5` as text (done). The checker knows the wanted type from the other side of the operator or from the variable. The text alone is not enough
  if a program has both `f4` and `f5`. Without any hint, as in `print(1.5)`, it is an error, unless one type is marked as the usual one.
- Then the format of the type turns text into bytes: described at the struct, or a function in the target. The first keeps new formats in the library.
- Conversions are functions of the library, `convert_u16_to_f5`. A whole number becomes a struct
  silently if the function exists; back, or between two structs, only with a cast (replaced, see below). So no attribute is needed, and the name says it all. As in C#; C converts silently both ways.
- **Which way is up?** **B (D136).** Only the notation of the description is open. The owner: each number type gets a height from the platform; upwards silently, downwards with a cast. This also covers `f4` to `f5`.
  - A: one number for each type, `u8` 1, `u16` 2, `f4` 3, `f5` 4. Simple. Two gaps: `i8` to `u16` goes up, but -1 becomes 65535; and a fixed-point number of 16 bits to `i16`
    or `f4` has no place in the order that is right for both.
  - B*: silent if **every value fits**. Each type is described by sign, bits before and behind the point; the height follows from that. `u8` to `i16`: yes. `i8` to `u16`,
    `u16` to `i16`: no. `f4` to `f5`: yes. An exotic type describes itself and needs no rule of its own.
  - The description of `f5` is needed for constants anyway. It changes the meaning of a program, so by R46 it should not be an attribute. Perhaps
    `struct f5 : number(signed, exponent = 8, mantissa = 32) { u8[5] bytes; }`. 
- At most one of them in a row, after widening an integer: `u8` to `u16` to `f5`.
- Whole numbers need no type of their own: the calculator of the ROM keeps those from -65535 to 65535 in a short form inside the same 5 bytes.

**R43. Cast or brackets?** **A (D131).** In `(f5)-x` the parser cannot know whether `f5` is a type, because declarations have any order.
- A*: as in C#. `(u8)` and other keywords are always a cast. `(name)` is one if a name, a number, a text, `(`, `!` or `~` follows; before `-`, `*`, `&` and other operators it is a value in
  brackets. `(f5)(-x)` is a cast. If `f5` is a type, `(f5)-x` is an error with this hint, so nothing changes silently.
- C code with `(name)-x` as a cast has to be changed when it is converted: `(name)(-x)`.
- B: collect the names of all structs first, then parse. As in C, but the parser needs all files before the first expression.

**R44. Structs as arguments and results.** **A (D137).** Wish of the owner: `f5 y = sin(12);`. By value (D124), the 5 bytes would be copied to the stack.
- A*: `f5 sin(in f5 angle)`. `in` as in C#: the compiler passes the address, the function can only read. At the call nothing is written, and constants and
  results are possible, too: the compiler keeps them in memory for the time of the call. For a result that is a struct, the caller passes the address where it goes, unseen. If the
  same variable is also an argument, it goes to a temporary place first.
- B: by value, and the compiler passes the address on its own if the function does not change it. No new word, but one does not see what happens.
- C: pointers, `sin(&x, &y)`. Not possible inside an expression.
- With A, the operators get the same form: `f5 add_f5(in f5 left, in f5 right)`.
- No overloading: `sin` exists once, for the one type with a fraction. Two libraries that both define `sin` are an error.

Details of `in`, proposal:
- What the caller passes: a variable: its address. A constant: the address of its bytes, stored once in the program. An expression or a converted number: the address of a
  temporary place.
- In the function, the parameter is used like a value, without `*`. Assigning to it, passing it as `out` and `&` are errors. Passing it on as `in` costs nothing.
- Result in the same place as an argument, `x = x * y`: the function could write the result before it has read everything. So the compiler takes a temporary place and copies.
  To be avoided later where the function is known to read first.
- **What travels with `in` for numbers and pointers?** The value (D139), because it is not larger than its address. So `in` means "only read", and the compiler takes the
  cheaper way. No warning is needed, and `in float` stays right whatever `float` is.
- `in` and `const` protect different things:

| | the pointer itself, `p = q;` | the data, `*p = 1;` |
|---|---|---|
| `u8* p` | may change (own copy) | may change |
| `in u8* p` | fixed | may change |
| `const u8* p` | may change (own copy) | fixed |
| `in const u8* p` | fixed | fixed |

- `const` belongs to what the pointer points to, as in C, also for globals: `const u8* NEXT = "Hi";` is a variable that can point elsewhere. A fixed pointer is `const u8* const TITLE`.
- A text and the address of a constant are `const u8*`. So nobody writes into the ROM by mistake.
- If the function changes a global variable that was also passed as `in`, it sees the change. As in C#.
- `f5 y = sin(12) * x;` becomes `HL` = constant 12, `DE` = temporary, call `sin`; `HL` = temporary, `DE` = `x`, `BC` = `y`, call `multiply_f5`.

**R46. One framework for parameters.** **Settled (D140)**, wish of the owner. Each parameter answers three questions:

| Question | Said by | Values |
|---|---|---|
| What does it mean? | a keyword; the same on every platform, checked by the general part | nothing: a copy; `in`: only to read; `out`: a result |
| What travels? | follows from type and keyword | a number or pointer: its value. A struct: a copy on the stack, or with `in` and `out` its address |
| Where does it travel? | an attribute; the target knows the possible places and chooses if there is none | `[register(HL)]`, `[stack]`, `[atreturnaddress]` |

- The result of a function is an `out` parameter without a name, and `[returns(DE)]` is its place.
- **Keywords change what a program means. Attributes only change how it is translated.** Without attributes, our own functions still do the same.
- Pointers are values like any other and need nothing special: a copy of an address travels.
- No references as in C++, `int& i`: at the call `f(x)` nobody sees that `x` changes. A variable that is read and changed is passed as a pointer, `f(&x)`. `ref` of C# would be the other
  way, but does nothing that a pointer cannot do.
- Possible combinations, one table in the target:

| | register | stack | behind the call |
|---|---|---|---|
| copy or `in` of a number or pointer | yes | yes | only constants |
| copy of a struct | no | yes | only constants |
| `in` of a struct | the address | the address | the address of a constant |
| `out` of a number | yes, comes back there | no | no |
| `out` of a struct | the address | the address | no |

- Attributes for places are the same for a copy, `in` and `out`. `[register(HL)]` always says where the thing that travels is: with `in f5 x`, the address is in `HL`.
- Rules, checked by the target:
  - What travels has to fit: 1 byte into `A B C D E H L`, 2 bytes into `BC DE HL IX IY`, a flag only for `bool`.
  - Two parameters that go in cannot share a register. One that goes in and one that comes out can.
  - `[atreturnaddress]`: only constants, never `out`, for now only `extern`. Several stand in the order of the declaration.
  - Parameters without an attribute get the registers that are left, in the usual order, then the stack.
- What travels depends only on type and keyword. Otherwise the caller and an `extern` routine could disagree.
- All attributes stand in one list of the compiler: name, what it can stand at (function, parameter, variable, section, statement), its arguments, and whether the general part or
  the target handles it. An unknown name or a wrong place is an error. The parser needs no code for a single one.

**R45. `typedef`.** **Yes (D135)**, idea of the owner. `typedef f5 float;` in the library: programs write `float`, and another library can make it `f4`. Only another
name; operators look for the name of the struct, `add_f5`. As in C, which also fits question 7.

**R39. Other unusual calls in the ROM.** Looked up in the ROM on 2026-12-27.

| What | Where | For ZC |
|---|---|---|
| Results in flags | `SYNTAX_Z`, `LD_BYTES` | exists |
| Values in `A'` and `F'` | `LD_BYTES` behind its start | R38 |
| Calls through a pointer in memory: `RST 0x10` prints where `CURCHL` points | `PRINT_A_2` | own output routine: `[register(A)]`. Calling it: the changed registers depend on it |
| Returns to the caller of the caller | `UNSTACK_Z`, `CHECK_END` | only for new BASIC statements; `asm` |
| Leaves values on the stack, below the return address | `GO_SUB` | the same |
| Moves the whole stack | `CLEAR` | with R35 and R37 |
| Pushes an address that a later `RET` jumps to | `LD_BYTES`, `STMT_LOOP`, `ED_KEYS` | inside the routine; the caller sees nothing |

**R36. Interrupt routines.** B follows from D126; the notation is to be confirmed. They save every register they use, and end with `EI` and `RETI`.
- A: only `[naked]` with `asm`.
- B*: `[interrupt]`, and the compiler does it. z88dk has `__interrupt`.

**R37. Catching errors of the ROM.** Put off by the owner. `RST 8` stores the number in `ERR_NR`, loads `SP` from `ERR_SP` and executes `RET`. So whoever
puts an own address on the stack and lets `ERR_SP` point to it gets control. Tried in the emulator with `PLOT` outside the screen.
- A: a function in the library, with `asm`, that gets a pointer to the function to try.
- B*: `try { ... } catch (u8 error) { ... }`. The machine file names the two variables, so the language does not know the Spectrum.
- Cost of B: 104 T if there is no error, and nothing for code without `try`. After an error, the ROM needs 210 T to reach the `catch`.
- The registers are lost after an error. Variables needed in or after the `catch` have to be in memory during the `try`.
- `return`, `break`, `continue` and `goto` out of a `try` have to restore `ERR_SP` as well.

**R38. Second set of registers in declarations.** **`AF_`, `BC_`, `DE_`, `HL_` (D130)**, single ones as `A_`, flags as `CARRY_`. The calculator changes `BC_` and
`DE_`; `LD_BYTES`, entered behind its start, expects `A_` and flags in `F_`. The usual `BC'` would begin a character such as `'x'`: the lexer reports
an error, and editors would color the rest of the line wrongly. `zasm` will accept both forms (D132).

**R30. An empty case** shares the code of the next one, as in C and C#. A case that does nothing is `case 1: {}`. **Settled (D118).** A `switch`
of C without `default` gets an empty one when it is converted.

**R31. Order of declarations.** **None matters (D82)**, except:
- `#define` and `#if`, from top to bottom in each file.
- Local variables, which are declared before they are used.
- A circle has no solution and is an error: `const u8 A = B;` with `const u8 B = A;`, or a struct that contains itself.
- Steps: read all files into one list, collect all names, then check and compile each function. The order in memory is that of the
  source, so that the result is always the same (D119); an optimization may change it. Short distances matter there: `JR` reaches
  -128 to 127 bytes, and `(IX+d)` as well.

## What is still open, and when it is needed

| Step | Questions |
|---|---|
| 2, expressions | none |
| 6, lowering | none |
| 7 to 9, Z80 | 19 (`inline`), 22 (full section), 23 (stack on tape), 25 and 26 (`asm`) |
| any step | 12 (32 bits) |
| later | 13, R42 and phase 5b (floating point), R12 (relocation), R27 (banks), 27 to 34 (library, streams, command line) |

Put off on purpose, without a step:

| What | See |
|---|---|
| Errors of the ROM with `try` (D202) | R37 |
| Values inside texts for printing, `$"x = {x}"` | 29 |
| `[atreturnaddress]` in our own functions | R34 |
| `f4` as a value in two pairs of registers | R46 |
| Constant functions that return arrays, one array inside another with `..` | R40 |
| `use section NAME for variables;` | R17 |
| `_` in long numbers | L4 |
| `--machine NAME` | R22 |
| Standard C as input; casts such as `(name)-x` need a change then | Later, R43 |
| Code that modifies itself, layout of arrays | [optimizations](optimizations.md) |

## Round 2: variables and expressions

**5. Where local variables are declared.** **B (D103)**
- A: only at the start of the function.
- B*: at the start, and in `for (u8 i = 0; ...)`, where the variable ends with the loop and frees its register.
- C: anywhere in the function, valid from there to its end.

Later the owner chose C, for every block (D110, D142).

**6. `static` variables in functions.** **B, see R11**
- A: none; a global variable does the same.
- B*: yes. Fixed address, seen only inside the function, keeps its value. Faster than the stack, but not for recursion.
- C: *all* locals have fixed addresses unless the function is marked `recursive`. Fastest, and unused space can be shared
  between functions, but it reverses D5.

**7. Names for types (`typedef`).** Status: later, for standard C
- A*: none. Structs have names, and numbers have their built-in types.
- B: `typedef`, only as another name for the same type.
- C: new types that do not mix, so that a row is never passed as a column.

**8. Conditions.** **B (D104)**
- A: any number, as in C: `if (count)`.
- B*: only comparisons and `bool`: `if (count != 0)`. Fits the rule against assignments in expressions.

**9. Order of `&`, `^`, `|`.** **A (D105)**
- A: as in C, after comparisons: `x & 1 == 0` means `x & (1 == 0)`.
- B*: before comparisons, as in `zasm`.
- C: brackets are required when they are mixed.

**10. Constants.** **B, also with start values: `enum { A = 5, B }` (D106)**
- A: only `const u8 NAME = 5;`, a number without memory.
- B*: also `enum { A, B }` as a list of such constants.
- C: `enum` as a type of its own, so that `switch` can check that all values are there.

## Round 3: numbers beyond 8 bits

**11. Width of a calculation (D6).** **C (D160)**. Mixed types as in C#, but from 8 bits on (D162). C code can use `#pragma wide on` (D164)
- A: everything in 16 bits, as in C. Safe, but slow and large.
- B*: in the width of the operands, or of the target if it is wider; a warning where bits may be lost.
- C: always the width of the operands; wider only with a cast.

**12. 32-bit integers.** Names `u32` and `i32` are reserved (D158); whether they are built is open
- A: none.
- B*: reserved now, built after 8 and 16 bits work. In `HL` and `DE` together, by calls of routines.
- C: from the start.

**13. Floating point.** Status: open; the format itself is phase 5b
- A: the format of the ROM in use, 5 bytes on the original one. Uses its calculator, but a program behaves differently on
  each ROM.
- B*: one type of 4 bytes everywhere; the 5 bytes of the original ROM are a struct with functions, without operators.
- C: no operators, only functions, for both.
- With B: is it called `f4` or `f32`? **`f4`, reserved now (D158)**

**14. How operators find their routines.** **B, also for structs (D128); see R41**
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

**17. What a called function destroys.** **B, see [zc_implementation](zc_implementation.md)**
- A: always everything except `IX` and `IY`. Simple; values that are still needed go to the stack.
- B*: `zcc` sees the whole program and finds out for each function, as an optimization. A is the rule wherever it
  cannot know, such as for calls through pointers.
- C: called functions save what they use. Safe, but often for nothing.

**18. Several results.** **C, `out` as in C# (D123).** Structs are only in memory. The original ROM needs it for a dozen routines that we list, most often as a value and a flag:

| Routine | Results |
|---|---|
| `KEY_INPUT`, `K_TEST` | `A` code, carry valid |
| `HL_HLxDE` | `HL` product, carry overflow |
| `FP_TO_BC` | `BC` value, carry error |
| `PIXEL_ADD` | `HL` address, `A` position |
| `NEXT_ONE` | `DE` next, `BC` size |
| `LINE_ADDR` | `HL` line, `DE` previous, zero found |

- A: a pointer for each further result, with a `[naked]` function around the ROM routine. Nothing new, but slow, and one such function by hand
  for each routine.
- B*: a struct as result, whose fields are in registers:

      struct KeyCode {
          u8 code;
          bool is_valid;
      }

      [at(0x031E), returns(code = A, is_valid = CARRY)]
      extern KeyCode test_key(...);

      KeyCode key = test_key(shift, number);
      if (key.is_valid) { ... }

- C: `out` parameters as in C#: `if (test_key(shift, number, out code)) { ... }`. Good for a value and a flag, but a second kind of
  parameter.
- D: a list of variables, `u8 code, bool is_valid = test_key(shift, number);`. No type to define, but new syntax, and results
  cannot be passed on together.

Details of `out`, settled:
- It stands in the declaration and at the call, as in C#: `test_key(shift, number, out code)`. So one sees at the call what changes.
- It is **not an address**. The value comes back in a register, and the caller stores it after the call. `&` is for addresses.
- Any place that can be assigned is possible: `out code`, `out key.code`, `out table[i]`. The place is found before the call.
- `out` alone, before `,` or `)`, drops a result (D125). A call cannot declare the variable (D168).
- The function has to assign each `out` parameter before each `return`, otherwise it is an error. It cannot read it before.
- Registers without `[register]`: the return value first (`A` or `HL`), then the free ones in the order of D38. If they are not enough, it is an error.
- A register can be used by one parameter going in and by one coming out, as `HL` in `LINE_ADDR`.
- Not in constant functions.

**Structs by value.** **B (D124)**. The first plan had a copy on the stack for arguments (D38).
- A*: structs are passed and returned only by address. `a = b;` copies one, which is a plain `LDIR`.
- B: also by value, with a hidden copy.

**19. Short functions instead of macros.** Status: open
- A: none; calls everywhere.
- B*: `inline`, obeyed.
- C: the compiler decides by itself.

## Round 5: placement in memory

**20. Notation.** See R2. Every section is named explicitly, also for variables (D85).

**21. Included files with their own placement.** **Replaced by R23**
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

**24. Start values of global variables.** **B (D120)**
- A: none; the program sets everything.
- B*: loaded with the program; an error in a ROM. Not set again at a second start.
- C: a copy is kept and copied at each start. Works in a ROM too, costs the bytes twice.

## Round 6: inline assembly

**25. What `asm` can use.** Settled: B, without offsets of structs (D336). Local variables are written `(IX+name)`.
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
- Tried in the emulator: a struct with the addresses of a write and a read function has the layout of a channel in the ROM. With its address in `CURCHL`,
  `RST 0x10` calls our function with the character in `A`. So B and the ROM can share one struct, and it needs R33.

**28. Tape and disks as streams.** Status: open
- A: everything is a stream of single bytes, with a buffer. A tape cannot stop inside a block.
- B*: two kinds: streams of bytes (screen, keyboard, printer), and blocks (tape, Microdrive, floppy). A stream on top of
  blocks can be added by the library.

**29. Printing with a format.** Status: strings are decided (D250 to D270), see [zc_strings](zc_strings.md) with the open questions S7 and S8. The owner wants texts with values inside, put together by the compiler, as `$"x = {x}"` in C#, and no `printf`. Later.
- A: `print_text`, `print_number`, one call for each part.
- B: `printf` that reads its text while the program runs. Needs a variable number of arguments, and code for every format.
- C*: written like B, but the compiler turns it into the calls of A. Only what is used gets into the program.

**30. Headers for the original ROM.** Status: open. The owner wants the calculator, printing, streams, perhaps drawing, and little of BASIC. Proposal:
also numbers to text and back, clearing and scrolling, keys, sound, tape. Not: editor, lines and variables of BASIC, statements.
- A: written by hand.
- B*: written by hand once, with types; a test compares registers and addresses with `basic48.inc`.
- C: generated from `basic48.inc`, which would need types.

**31. BASIC and ZC.** Status: open
- A*: `USR` starts `main`, whose `u16` result is what `USR` returns (in `BC`).
- B: also a library that reads and writes BASIC variables, for arguments.
- C: also new BASIC commands, through the error routine. Works only with tricks on the original ROM.

**32. Dynamic memory** is only a library, as the owner wrote. To choose with the library: none at first*, or a simple one.

## Round 8: command line and first version

**33. Command line.** **A, `zcc` calls `zasm` itself (D232).**
- A*: `zcc game.zc -o game.tap` runs `zasm` itself; `-S` stops after the assembly. Options like GCC: `-O`, `-W`, `-D`, `-I`.
- B: `zcc` only writes assembly; the user calls `zasm`.

**34. First version.** Status: open
- A*: the whole language without optimizations, then these one by one (D45).
- B: a small language with registers used well from the start.

## Found while writing the lexer

- **L1. `010`** is 8 in C, but looks like 10. An error for now.
- **L2. `\n`** is 13 as in `zasm`, because the Spectrum needs it. Another machine may need another value: a matter for the target?
- **L3. `do ... while` and `condition ? a : b`:** both, but no `?` in `#if` and `#define` (D111).
- **L4. `_` in long numbers**, as in `0b1010_0101`: not possible yet.

## Later

- `switch` with cases that run into the next one. Without notice this would be the trap of C; an own word for it, such as
  `fallthrough;`, would be safe.
- Standard C as input: `typedef` (names such as `int` for our types), `u8 line[32]` beside `u8[32] line`, and
  declarations in advance, which are read and ignored.

## Compared with z88dk

Looked at on 2026-12-27: its headers for the Spectrum, the assembly behind them, and its page on calling conventions.

A header of z88dk declares a C function. Behind most of them is a function in assembly that takes the arguments from the stack
or from `HL`, puts them into the registers of the ROM routine and calls it. ZC declares the ROM routine itself.

| Case in z88dk | In ZC |
|---|---|
| Plain ROM calls: `BEEPER`, `CL_SC_ALL`, `CHAN_OPEN`, `MAKE_ROOM`, `LINE_ADDR`, `NEXT_ONE`, `RECLAIM_2` | Declaration with `[at]` and registers, no assembly |
| Constants, `REPORT_...` macros | `const`, `enum`, `inline` functions |
| `RST 8` with a code: errors, Interface 1, esxDOS; `RST 0x28` for the calculator | R34 |
| Numbers on the calculator stack | Putting and taking them are plain calls (`STACK_BC`, `FP_TO_BC`); the calculation needs R34 |
| Running a BASIC line and catching its error: own address in `ERR_SP`, then a jump into the ROM | R37 for the error, R35 for the jump |
| Tape without the check for BREAK: enters `SA_BYTES` and `LD_BYTES` behind their start, with `A'` prepared | R38 |
| New BASIC statements with `USR` and arguments behind it | Reading the arguments: plain calls. Going back into BASIC with another `SP`: still `asm` |
| Routines in the ROM of the Interface 1 | Hook codes with R34; other routines belong to the banks (R27) |

So no ROM address is out of reach. What we do not have is the content of their library: BASIC variables and lines, printer, joysticks, recognizing
the machine, Interface 1, esxDOS, other disk systems, ULAplus, sprites, `printf`. That is for the library (questions 27 to 32).

## Open after step 5d

Settled by the owner on 2026-12-28:

- **Signed or unsigned first?** Signed (D170). With `u16` first, `b - 1000` with a `u8` was 64595 instead of -941, without a warning. C and C# widen to unsigned only if the
  other side is unsigned and as large as `int`. The price: `b * 1000` does not fit into `i16` from `b` = 33 on, as in C with an `int` of 16 bits.
- **Addresses from constants?** Yes (D171). For: fixed addresses are common on the Spectrum, the type stands on the left already, and `p != 0` needs no `null`.
  Against: `p = 5` for `*p = 5` and swapped arguments are not found, and C# forbids it. The owner: this is no serious system programming.
- **`c += 1` for a `char`?** Yes (D172). For: `c++` is allowed, too, and `c` stays a character. Against: C# forbids it, and `c = c + 1` needs a cast all the same.
- **A calculation whose values are known to fit,** `u16 offset = b + 300;`? It needs a cast (D173). For accepting it: the checker knows that the value is 300 to 555, and the cast
  says nothing new. Against: a small change to a calculation could suddenly make a cast necessary. The owner: consistent rules, and if it is a cast, let it be a cast.
- **`u16` with `i8` or `i16`?** `u16`, as in C (D175). First it was an error (D174), because `large > -1` is never true and `/` and `>>` are wrong for negative numbers.
  For C's way: one rule that C programmers know, and `large + step` gives the right result without a cast. Only the 8 bits of D160 are different from C now.

Chosen while writing the types of expressions, answered by the owner on 2026-12-28:

- **Named constants count with their declared type** (D185), other than first written. Who writes `u16` means it.
- **`bool` and numbers** with a cast (D186). Who writes a cast knows what they want.
- **Comparisons** warn about lost bits only if asked (D187).
- **`sizeof` of a calculation** is an error, **`out`** needs exactly the same type (D188).
- **An index that is too large** gets a warning (D189).

## Open after step 5e

Settled by the owner on 2026-12-28:

- **C code without `default`?** Allowed by `#pragma fallthrough on` (D182), since this pragma is there to be more like C.
- **Values of an `enum` as `char`?** Yes, silently (D183).
- **`break` behind a `return`** in a case is code that is never reached, so it gets C1005 by default.
- **Constant conditions,** `if (DEBUG)`, get C1005, too, as in C# (D184). Java leaves this case out. Without a warning: `#if`.

- **`switch` on a `bool`** is possible (D203).
- **An `asm` block instead of a `return`:** only in `[naked]` functions (D207).

- **No `default` needed if there is a case for each value,** as `true` and `false` (D211).

## Plan and questions for step 5f

| Part | Content |
|---|---|
| 5f-1 | One list of all attributes: name, where it can stand, its arguments (R46). Errors: unknown, wrong place, twice, wrong arguments |
| 5f-2 | Sections: which entries exist, their values, one `default`, `variables = NAME`, `use section`, overlaps. Then each function and global variable gets its section |
| 5f-3 | Registers: the target gets a table with names, sizes and what overlaps. Checked: does the value fit, does nobody else use the register? |
| 5f-4 | Rules between them: `[atreturnaddress]` only with constants and `extern`, what `[naked]` needs, `[at]` together with sections |

Questions:

- **F1. A program without any section.** Settled: an error only when code is generated (D192).
- **F2. `[at(0x0038)]` at a function with a body.** Settled: it overrides every section (D194). `zasm` has to report overlaps.
- **F3. Entries of a section.** (Attributes since D334, with `at` instead of `start`.) Settled: `start`, `size` (both required), `default`, `readonly`, `noload` (D201, since D346 `extern` in front), `variables`, `file` (D198); `bank` and `same_as` later (D195).
- **F4. `IX` and `IY` for parameters.** Settled: only for `extern` and `[naked]` (D196).
- **F5. `[naked]` functions.** Settled (D197).
- **F6. `noreturn`** and **`interrupt`** (R35, R36). Settled (D199, D200).
- **F7. Variables that an interrupt function changes.** Settled: no `volatile`, `zcc` finds them (D205). Not written yet, needed for the optimizer (step 11).
- **F8. The second interrupt of the Z80.** Settled: `[interrupt, at(0x0066)]` (D206).

Sections are written (5f-2), with `[noreturn]` and the general rules of `[interrupt]`, and so are registers (5f-3) and the rules between attributes (5f-4, D208 to D210).

- **Flags and the second set of registers.** Settled: only at `extern` and `[naked]` functions (D213).
- **`[changes]` at a normal function with `asm`.** Settled: it stands for its `asm` blocks without a list of their own (D214).

## Plan and questions for step 6

Lowering turns the checked program into *blocks* of simple steps. A step has at most one operation; only the last one of a block jumps. Proposal, 2026-12-28:

| Part | Content |
|---|---|
| 6a | The checker keeps the statements of each function with their typed expressions. Done |
| 6b | Assignments, calculations, `return`; `--show intermediate`; the interpreter for these steps. Done |
| 6c | `if`, loops, `&&`, `||`, `?:`, `switch`, `goto case`. Done |
| 6d-1 | Addresses: pointers, arrays; `static` and global variables with their start values. Done |
| 6d-2 | Structs; start values of arrays and structs in functions. Done |
| 6e-1 | Calls: `in`, `out`, results, structs as arguments and results. Done |
| 6e-2 | Operators of structs, `[atreturnaddress]`, `asm`, `[careful]`. Done |
| 6e-3 | Function pointers (R33). Done |

Questions:

- **G1. An interpreter for the steps?** Settled: yes, a module of `zcc` with `--run` (D217). Calls of the ROM and `asm` cannot run in it.
- **G2. Where is the condition of a loop?** Settled: behind the body (D215).
- **G3. `switch`.** Settled: one step, the target chooses how (D216).
- **G4. A global variable without a start value.** Settled: 0 (D222).
- **G5. The routine for variables in `extern` sections** (D346, was `noload`). Settled: it clears those that are 0 and copies the start values of all others from the ROM (D223), with two blocks for each section (D225). It is `boot()`, and the program calls it (D224). A warning if the call **Built** as `MEMORY_TABLE`, which any function gives to `set_memory` of the library (D347, D352).
  is missing comes with the generator.
- **G6. When does a function write a result that is a struct?** Settled: at the very end, when it has read all that it needs. So `x = multiply(x, y)` needs no second place, although `x` is argument and result (R44 had a temporary place here).
  At each `return`, the compiler takes care of it. For `extern` and `[naked]` functions, it expects the same; `[careful]` makes a copy (D228).
  Independent of that, there is a copy if an `out` value of the call is stored in memory, `s = f(out s.x)`. The warning, C1009, only comes where argument and result can be at the same place, and the pragma counts where the function is declared, not where it is called.

## Plan and questions for step 7

The generator turns each simple step into Z80 instructions, one at a time: load the values from the stack frame, calculate, store the result. Nothing stays in a register between two steps. Proposal, 2026-12-28:

| Part | Content |
|---|---|
| 7a | Frame, parameters, results, calculations; `--show instructions`. Done |
| 7b | Comparisons and jumps: `if`, `while`, `for`. Done |
| 7c | The writer: text for `zasm`, sections, variables, a tape file. Done |
| 7d | Random programs on the emulator, compared with the interpreter and GCC. Done |

Measured with `count_bits` (parameter in `HL`, one loop), translated by hand with these rules: 115 bytes, and 7208 T for `0xFFFF`. Written by a person: 17 bytes, 905 T. Both are right for all 65,536 numbers.

Questions, all settled:

- **H1. Command line** (33). `zcc` calls `zasm` as a library, with the same options (D232).
- **H2. Addresses already in step 7?** Yes (D233).
- **H3. What happens at the end of `main`?** It returns to BASIC, whose memory has to stay intact (D234).
- **H4. Names that `zasm` does not allow.** The writer puts a `_` behind them (D235).
