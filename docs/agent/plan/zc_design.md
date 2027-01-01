# Design of the ZC language

What was decided about ZC, **and why**. The numbers belong to [decisions](decisions.md); options that were compared are in
[zc_discussion](zc_discussion.md). Decided by the owner on 2026-12-26 and 2026-12-27. A decision that changes is corrected here, with the
reason for the change.

## Principles

| Principle | Reason |
|---|---|
| Close to assembly, simpler than C (D44) | One should be able to see in the source what code comes out |
| Syntax of C, stricter meaning as in C# (D104, D109, D122) | C is known to everyone; the strict rules of C# find typical mistakes |
| Not compatible with C, but **never different without notice** (D109) | No existing C library fits such small machines. But C code that is taken over must not change its meaning silently: there is an error or a warning |
| Cross-compiler only (D79) | A compiler that runs on the Z80 would need short names, one pass and declarations in advance. Without it the language can be modern |
| `#` for what decides which text is compiled, keywords for what is in the program, `[...]` for remarks on the next thing (D107, D108) | One rule that says for every new feature where it belongs |

## Types and names

| Decision | Reason | Not chosen |
|---|---|---|
| `u8`, `i8`, `u16`, `i16` (D81) | Short, the size is visible, and it matters on this processor | `char`, `int`: long for unsigned types, unclear sign. `byte`, `int` as in C#: the most familiar name would be the slowest type |
| A value of an `enum` becomes a `char` silently (D183) | Names for keys are common: `enum { LEFT = 'o' }` and `case LEFT:`. Whoever writes the name does not confuse it with a number | A cast for each; an `enum` with a type |
| `char` as in C#, with 1 byte (D159) | A character is not a number: `print_char(5)` and `print_char('5')` cannot be confused. Costs nothing when the program runs | `char` as a small number, as in C; only `u8` |
| The whole type in front: `u8[32] line` (D74) | Type and name are not mixed; as in C# | `u8 line[32]` of C |
| No `union`, bit fields, comma operator | Bitwise operators do the work of bit fields | |
| `typedef` as in C (D135) | `typedef f5 float;` lets the library choose the type behind `float` | A new type that does not mix with the old one |
| No namespaces and no private global names (D83, D116) | Simple. Two things with the same name are an error, never a silent choice | `static` for private names as in C |
| Any order of declarations (D82) | The compiler reads everything first, so nothing has to be declared in advance and files can import each other | |
| Strings: `str`, a text with a 0 at the end in a buffer of the caller, whose size travels hidden (D250 to D270) | Without a heap, somebody has to provide the place, and the caller knows how much there is. See [zc_strings](zc_strings.md) | Size and length in front of the characters: an address inside of a text would be no text |

Exceptions from any order: `#define` and `#if`, which are read from top to bottom in each file, and local variables. A circle, such as two constants that
need each other, is an error.

## Expressions and conditions

| Decision | Reason | Not chosen |
|---|---|---|
| `=`, `+=`, `x++`, `++x` have a value, as in C# (D146) | One rule that is known: `*target++ = *source++;` works. `x = *p++;` is directly `LD A,(HL)` and `INC HL`. `if (a = b)` with numbers is still an error, because a condition is a comparison or a `bool` (D104) | Only as statements (D73, until step 3a): then `*p++;` either meant something else than in C, or needed an error of its own |
| Only assignments, steps and calls are statements (D146) | As in C#; finds `x == 5;`, `*p++;` and `f;` | As in C, where every value can be a statement |
| Order from left to right (D147) | As in C#. Calls change things, so the order matters in any case: `f() + g()`. In `i + i++`, the first `i` has to be saved, which costs only where it is used | Not defined, as in C |
| A condition is a comparison or a `bool` (D104) | As in C#; says what is meant | `if (count)` |
| Comparison before `&`, `^`, `\|`, as in C (D105) | Do not break a rule that C programmers know. `x & 1 == 0` cannot be a hidden mistake: it mixes a number and a `bool`, which is an error | The other order, as in Python and in `zasm`. `zasm` keeps it, because bits and comparisons are mixed more often in assembly |
| A conversion is silent if every value fits, otherwise it needs a cast (D136): `u8` to `i16`, `f4` to `f5`, but not `i8` to `u16` or `f5` to `f4` | Nothing is lost without notice. Each type describes itself, so new types need no new rules | As in C: silent in all directions. One height for each type: `i8` to `u16` would be upwards |
| 8 bits for `u8` and `i8`, a cast for more (D160) | Most values are bytes, and 8 bits are much faster: `CP B` has 4 T, comparing 16 bits 19 T and more. The operands alone decide, so an expression means the same everywhere | 16 bits by default, as in C: slower without notice, and 8 bits would need a new notation. The target decides: `x + y` would differ between `u16 sum = x + y` and `if (x + y > 250)`. A second type `byte` with 8 bits beside `u8` |
| Results wrap around (D160) | What the processor does; nothing is undefined, as signed numbers are in C | `checked` as in C#: too slow |
| Mixed types: the smallest type that holds all values of both (D162), and `u16` for `u16` with a signed number (D175) | The rule of C, only that it begins at 8 bits instead of 16. C programmers know it, and `large + step` needs no cast | An error for `u16` with `i16`, as C# has for `ulong`: finds `large > -1`, which is never true. A rule for each operator |
| Widened to signed first (D170) | As in C and C#: a small number minus a large one is negative, not 64595 | `u16` first: good for addresses, `u16 offset = b + 300`, but silently wrong for differences |
| A constant becomes an address silently (D171), and a `char` changes with `+=` and `-=` (D172) | Fixed addresses are common on the Spectrum. `c -= 32` is as clear as `c--` | A cast, as in C#: finds `p = 5` for `*p = 5` |
| Bits may be lost: a warning, on by default (D163). Widened without a cast: a warning, off by default (D161) | The first finds the places where C code means something else (D109). The second is for code that has to be fast | |
| `#pragma wide on` for a whole file (D164) | C code can be taken over and is right first, then made fast where it matters. The line belongs to the file, so the same source always means the same, and fast libraries stay fast. Casts of the result, as in `(u8)(x + y)`, cost nothing, because the upper byte is not needed | An option on the command line: it would also change all imported files, and the meaning of a file would depend on how it is compiled |
| `condition ? a : b` (D111) | Also makes constant functions useful, as they have only one `return` | Not in `#if` and `#define`, to keep these simple |
| `010` is an error | It is 8 in C and looks like 10 | |

## Statements

| Decision | Reason | Not chosen |
|---|---|---|
| `switch` as in C#: `break` ends it, `continue` belongs to the loop around it (D122) | Same meaning as in C and C#, so nothing changes silently | `break` for the loop around: useful, but a trap for C code. A case that ends by itself: would hide places where C code runs into the next case |
| Every case has to end with `break`, `continue`, `return` or `goto` (D122) | The compiler then finds each place where C code runs into the next case | |
| `goto case 2;`, `goto default;`, without a test (D122) | Names its target, so the order of cases does not matter. Does what C does when it runs into the next case | `fallthrough;`, `continue`; other uses of `goto` |
| Empty `case 1:` shares the code of the next one (D118) | As in C and C# | An empty case that does nothing: needs `{}` |
| `default` is required (D80), except behind `#pragma fallthrough on` (D182) | One has to think about all other values. C code often has none | A pragma of its own |
| A missing `return` and a variable without a value are errors, as in C# (D178). Code that never runs: a warning (D180) | Such mistakes show up late and far from their cause, above all without a debugger. The compiler can follow all ways through a function | Warnings, as in C |
| `#pragma fallthrough on`, `unreturned on`, `unassigned on` for a whole file (D179) | C code can be taken over without changing it, while our own files stay strict | One pragma for all; `off`, to switch within a file |
| An `asm` block counts as setting everything (D181), but not as a `return`, except in a `naked` function (D207) | The compiler does not know what it does. A false error could not be avoided there | Reading the block, once there is the table of effects |
| Variables anywhere in a block and in `for`; no hiding of outer names (D103, D110, D142) | Modern, and little work: the compiler reads the whole function before it gives out registers and stack | Only at the start of functions or blocks |
| A name ends with the braces in which it is declared; one from the head of a `for` with the loop, a parameter with its function (D166) | One rule without exceptions, also for `switch`, as in C and C# | Each `case` as a block of its own |
| `out key` only with a variable that exists (D168) | Otherwise a call could declare names in the middle of a condition, and each statement would need a rule for how long they live | `out u8 key` as in C# |
| `u8 a = 1, b;` (D141) | Short. No comma operator is needed: the `,` separates names, as it separates arguments. The type is complete in front, so the trap of C (`u8* a, b` is one pointer) is gone. C code that relies on it gets a type error where `b` is used as a number | One name for each declaration |
| `for (i = 0, j = 7; i < j; i++, j--)` (D145) | Two pointers that move together are common. At the end of the body, `continue` would skip the second step | Only one statement; the comma operator of C |
| No lone `;` (D143) | `while (x);` is nearly always a mistake; `{}` shows the intention. C# only warns there | As in C |
| Several `[...]` in front of a declaration (D144) | As in C#; long lists can be split by topic | Only one |

## Functions

| Decision | Reason | Not chosen |
|---|---|---|
| Arguments in registers: first byte in `A`, others in `HL`, `DE`, `BC`, then on the stack (D38) | The stack of the Z80 is slow, and the routines of the ROM work with registers, too | |
| Every function can name its registers, and this is obeyed (D91) | It says where a value *arrives*. A value can always be moved there, so it cannot fail, only cost time | A mere wish |
| Registers for local variables are a wish; a warning if it fails (D86, D91) | Here it can fail: the register may be needed for something else | An error by default |
| Further results are `out` parameters, as in C# (D123) | Each result has a place of its own in the declaration, where its register can be written. Structs stay in memory only, so the compiler never has to follow parts of a struct in registers | **Several return values:** no good place to describe each; attributes at the return type would collide with those of the whole function. **A struct in registers:** the compiler has to follow each field. **Pointers:** slow, and a function by hand for each ROM routine |
| Structs can be passed by value, on the stack (D124) | Makes sense, and programmers know that it is slow. Can be optimized later | Only by address |
| `inline` functions, no macros with parameters (D84) | Types are checked | |
| `override` changes one function of a library, everywhere (D290) | The rest of the library stays usable. Exactly one of each kind, so the order of the files never decides; the calls have to fit, as assembly can call the old one. `[destroys]` can be different (D328). With only the name, `[section(FAST)] override print_at;`, a function or variable gets another place (D329, D331), and `override section` changes single attributes (D330). `[!default]` takes one away (D335) | A silent choice by the order of the files, as with libraries in C |
| A constant function can stand where a constant is needed: one `return` with constant parts (D99) | Replaces macros. The general part checks it, so what is allowed never depends on the optimization | An interpreter for any function |
| An operator without an instruction calls a function with a fixed name, also between structs (D128) | Usual in C compilers. The compiler needs no knowledge of number formats, and each ROM can have its own functions | Functions in the order of a stack, written by hand. Macros that build a list |
| `f5` is a struct of a library (D129) | A type of its own without new syntax. The library decides who calculates | `typedef`: only another name for `u8[5]`. Expressions turned into commands of the calculator: a compiler within the compiler, and measured not faster |
| `in` parameters can only be read, for every type (D137) | Constants and expressions can be passed without a copy on the stack. A pointer would need `&`, and could be kept | `int& i` of C++: at the call, nobody sees a change |
| `const u8*`: data that can only be read (D138) | Finds writing into ROM and constants when compiling | |
| `u8[]` as a parameter only with `[atreturnaddress]` (D248) | There, the bytes themselves travel, and each call can have another number of them. `u8*` would put an address there | `u8[]` for all parameters: another way to write `u8*` |
| `u8[4] a` as a parameter takes only arrays of this size, and `sizeof(a)` is 4 (D221, D249) | It is what one expects. For `u8 a[4]` from C, the message suggests `u8* a`, which means the same as in C | `sizeof` as in C, the size of a pointer |

### Results

A single result needs no attribute if it is in `A` (8 bits) or `HL` (16 bits):

    [at(0x15D4)]
    extern u8 wait_for_rom_key();

In another register, `returns` names it. It stands with the attributes of the function and does not collide with them:

    [at(0x1F1A), returns(BC), destroys(AF, DE, HL)]
    extern i16 get_negative_free_memory();

A second result is an `out` parameter:

    [at(0x19B8), returns(DE), destroys(AF)]
    extern u8* find_next_basic_line(
        [register(HL)]
        u8* line,
        [register(BC)]
        out u16 size
    );

If both results are equal in rank, the function can also be `void` with two `out` parameters. A flag is best the returned value, since it can
then be tested directly: `if (read_rom_key(out key))`.

Rules for `out`:

- It is always a **value**, never the address of the variable, except for `out str` (D251). `out u8* place` gives an address, not a pointer to a pointer.
- At the call, `out` is written again: `out key`, `out ball.x`, `out table[i]`. `out` alone ignores the result (D125). The variable has to exist (D168). C# writes `out _`; the `_` says nothing more, and here it is a normal name.
- Our own functions have to set each `out` parameter before they return.
- Without `[register]`, the return value comes first, then the free registers in the usual order. If there are not enough, it is an error.
- The same register can bring a value in and another one out.

## Files, constants, conditions

| Decision | Reason | Not chosen |
|---|---|---|
| `import` instead of `#include` (D112) | A file is read once, the order does not matter and its settings end with it. `#include` promises a copy of the text | |
| `"..."` for files of the project, `<...>` for libraries, each only searched in its own place (D114) | A file cannot hide one of the library | Searching both, as in C |
| `import` at the top of a file (D117) | Easy to find | |
| `-D`, `-L` without defaults, no environment variables (D114) | Nothing happens that is not on the command line | |
| `#define` is a number, calculated once (D89) | `SIZE * 2` does what it says, also after `#define SIZE 2 + 3` | Text, as in C |
| `#define` ends with its file (D113) | As in C#. A file is read once; otherwise the first one that imports it would decide its `#if` for all | |
| `#define NAME` without a value is 1 (D150) | The same as `-D NAME`, so `#if DEBUG` and `#ifdef DEBUG` both work | No value, as in C |
| No `#ifndef` (D151) | In C it mostly guards against reading a file twice, which `import` never does | |
| An unknown name in `#if` is an error (D152) | Finds typing mistakes. `#ifdef` asks whether a name exists | 0, as in C |
| `#if` only around whole things (D153) | Every part is a correct piece of program, so mistakes are found in all of them | Anywhere, as in C |
| `-D` and `#define` of the same name are an error (D154) | Nobody has to know which one wins | One of them wins |
| Names are looked up after the `#` lines (D155) | A part for another machine can use names that only exist there | |
| `const` is known everywhere, and only once (D113) | The way to share constants | |
| Lines with `#` have no `;` (D97) | As in C: they end with the line | |

## Placement

| Decision | Reason | Not chosen |
|---|---|---|
| `[at(...), size(...)] section NAME;` defines, `[section(NAME)]` and `use section NAME;` use it (D107, D112, D334) | Defining and using must not look the same. Attributes say where something is, for a section as for a function, so an `override` works in the same way for both | `#pragma section`, `#section`; `section NAME { start = ...; }`, the only place with `name = value;` in braces |
| `use section` only once at the top, no switching in between (D94, D112) | At each function one sees where it goes, without looking for the last switch | |
| No `import ... in` (D112) | It could only set a default and would be ignored for functions with an attribute | |
| Names of sections in capitals, `section SLOW` (D167) | A convention, as for constants; the compiler does not ask for it. The names are apart from all others, since they only stand where a section is meant | `.text` of GCC: no name in ZC. `__code`: looks like a part of the compiler |
| Any file can define a section, each once; an undefined one is an error (D107, D115) | The layout of a machine is a file that is imported. The compiler knows no machine | Sections built into the compiler; guards |
| One section is the `default`; without one, a function without a section is an error (D98, D112) | Each program chooses between comfortable and strict | |
| `extern section` for one that is not stored (D346) | A ROM cannot contain the RAM. The word exists already, and always means that the image does not have it | `noload` (D201), the word of the linker of GNU. `reserve`: means single variables elsewhere. `bss`: also promises 0 |
| `[at(...)]` is stronger than every section (D194) | Who gives an address means it | An error if both are there |
| `[variables(RAM)]` at a section (D98) | One word makes any file usable in a ROM | An attribute at each variable |
| Start values are loaded with the program (D120) | The program decides where its variables are, so their place is known. They are not set again at a second start | |
| Order in memory as in the source (D119) | The same source always gives the same program | |
| Copied code is compiled for its final address; the program copies it (D100) | Copying is no task of the compiler. *Relocatable* code, with changed pointers, is something else and comes later | |

- The stack of a program for tape is below its lowest address, because the loader does `CLEAR start-1`. If that is in slow memory, the stack is slow, too.
- `[at(ADDRESS)]` at an address of `RST` gives the short call.

## Attributes

| Decision | Reason | Not chosen |
|---|---|---|
| `[at(0x1A1B), destroys(AF, BC)]` (D108) | One sees where it begins and ends, and a new one needs no new keyword. No declaration or statement begins with `[` otherwise | `[[...]]` of C23: heavier. `__at(...)`: each becomes a reserved word. Own words behind the declaration: farthest from C |
| On a line of their own, also for parameters | Clear; short source is not a goal | |
| `[atreturnaddress]` at a parameter (D127) | A third place for arguments, beside register and stack: constant bytes in the program behind the call. The routine finds them through its return address. Works for every routine of this kind | Fixed bytes at the function: one declaration for each value. `asm` |

`naked`: the compiler adds nothing to the function, not even the `RET`.

`[noreturn]`: the function never comes back (D199). Nothing is needed behind a call, not even a `return`.

`[interrupt]`: the hardware calls the function (D200). The general part checks that it has no parameters, no result, and is never called. The rest belongs to the target. For the Z80:

| | Normal interrupt | NMI |
|---|---|---|
| Written as | `[interrupt, at(0x0038)]` with `IM 1` | `[interrupt, at(0x0066)]` (D206) |
| Can `DI` stop it? | yes | no |
| Registers | all that it uses are saved | the same |
| End | `EI`, `RETI` | `RETN`, which restores whether interrupts were on. No `EI`: they may have been off on purpose |

**Variables that an interrupt changes** need no `volatile` (D205). `while (frames == old) {}` would never end if the optimizer kept `frames` in a register. So `zcc` goes from each `[interrupt]` function through all calls,
also into `asm` blocks, and notes the variables on the way. These stay in memory, and so do `extern` variables, which a ROM may change. Not covered: `score += 5` in both places, where a change between reading and
writing is lost. That needs `DI` and `EI`.

## Open

[zc_discussion](zc_discussion.md) has a table that says which question is needed for which step.
