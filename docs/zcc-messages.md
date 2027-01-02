# Errors and warnings of `zcc`

Every message has a number that never changes, even if its text does:

    demo.zc:12:9: error C0401: 010 would have the base 8 in C; write it without 0 in front

- The form is `FILE:LINE:COLUMN: error NUMBER: TEXT`, or `warning` instead of `error`.
- The numbers of `zasm` are in [messages.md](messages.md). They begin with `Z`.
- The first two digits stand for a topic. Numbers from `C1001` on are warnings.

## Characters and syntax

| Number | Meaning |
|---|---|
| `C0101` | A character that has no meaning, or is only allowed in comments. Often a quote or space copied from a web page. |
| `C0102` | Single quotes need exactly one character. A string has double quotes. |
| `C0103` | A string has no `"` at its end, or a value in it, `$"{n}"`, has no `}`. Both cannot go on in the next line. |
| `C0104` | A `\` in a string with something unknown behind it, or a single `}` in a string with `$`, which is written as `}}`. |
| `C0105` | A comment that begins with `/*` has no `*/`. |
| `C0106` | A `#` is not the first sign of its line, or there is no word behind it. |
| `C0107` | An `asm` block has no `}`. A `}` in a comment or text of the assembler does not count. |
| `C0108` | The path of a library file in `import <...>` has no `>`. |
| `C0109` | Something else is expected at this place, such as a value, a name or a `)`. |
| `C0110` | A `;` is missing at the end of a line. The place is that of the last word or sign in front of it. |
| `C0111` | A `{` has no `}`. If several are open, `zcc` takes the one whose `}` stands too far to the left. |
| `C0112` | There is no such word behind `#`. ZC has no `#include` (write `import "file.zc";`) and no `#ifndef` (write `#ifdef` with `#else`). |
| `C0113` | `#else`, `#elif` or `#endif` has no `#if` in front of it, or stands behind an `#else`. |
| `C0114` | `#if` or `#ifdef` has no `#endif`. |
| `C0115` | A condition is around half of something, such as the `{` of a block without its `}`. It has to be around the whole. |

## Numbers and expressions

| Number | Meaning |
|---|---|
| `C0401` | A number has wrong digits or letters at its end, as in `1.5f`, or a 0 in front, which would mean the base 8 in C. |
| `C0402` | A number does not fit into 64 bits. |
| `C0403` | `=` or `+=` behind a calculation, as `a + b = c`. For a comparison write `==`. |
| `C0404` | Brackets, signs or blocks are nested more than 64 times, or more than 100 constants in reverse order need each other. |
| `C0405` | A statement only calculates a value, as `x == 5;`, `x;` or `*p++;`. For an assignment write `=`, for a call `f();`. |
| `C0406` | A number has to be known when compiling, but something in its calculation is not: a variable, a call, an array. For `#define`, `#if` and `#elif`, also `? :`, `sizeof` and casts are not possible. |
| `C0407` | A calculation has no result: it divides by 0, shifts by less than 0 or too many bits (more than 15 for a variable, 63 between constants), or does not fit into 64 bits. Or a constant function does not come to an end. |
| `C0408` | A constant does not fit into its type, as in `const u8 SIZE = 300;` or `lives = -1;`. |
| `C0409` | A `const` has no start value, or an `extern` variable has one. |

## Names

| Number | Meaning |
|---|---|
| `C0501` | A name is unknown: nothing in the program has it, it is used in front of its declaration, or the block of a local variable has ended. A `#define` only counts in its own file. In a function, each unknown name is reported once. |
| `C0502` | A new name is taken: by something else in the program, also in another file, by a variable around it, or by a `#define` or `-D`. Each function, variable and section can have only one `override`, and a function can only override a function. `init` is taken by the compiler: it always sets the variables of *this* program. So a file that describes a ROM cannot declare the `init` of the ROM. |
| `C0503` | A name stands for something else than needed here, such as a function where a type is expected, or something is called that is neither a function nor a function pointer. |
| `C0504` | Things need each other in a circle, so none can be worked out: `const u8 A = B;` with `const u8 B = A;`, or a struct that contains itself. |
| `C0505` | There is nothing to override: a function, a section or a name alone as in `[section(FAST)] override print_at;` has `override`, but the program has no other declaration with this name. Often the import of the library is missing, or the name is written differently. Also an attribute such as `[!default]`, if there is none to take away. |

## Types

| Number | Meaning |
|---|---|
| `C0601` | A type is not possible here, such as a variable of type `void`, a number as a condition, or `*` in front of a number. Also a function that does not fit the type of a function pointer; the message says why. The same for a function with `override` that does not fit the one it overrides. The name of a function without brackets is its address, not a call. Also a value in `$"{p}"` for which there is no function such as `format_Point`, or an address there. |
| `C0602` | The size of an array is missing or impossible, a struct has no fields, something is larger than the memory, or a list has more values than there is room for. Also for strings: a `str` needs a size from 1 to 255, a constant string or a value with a width, as in `{n,5}`, does not fit, a width is not a constant from 1 to 254, or a string made of pieces, or a copy of one, needs a hidden place and nobody knows how large. A cast says it, as in `show((str[20])(prefix + name))`. |
| `C0603` | A value would only fit with a cast: `u8 a = b;` with a `u16`, a number where a `char` or `bool` is needed (a value of an `enum` can be a `char`), `const u8*` as `u8*`, a `u16` as a function pointer. |
| `C0604` | No type has all values of both sides, because a constant needs more than 16 bits, as in `a + 0x10000`, or for constants such as `-1` and `40000` in `? :`. A `u16` with a signed number is no error: it is calculated with `u16`, as in C. |
| `C0605` | Something is changed that can only be read: a constant, what is behind a `const u8*`, or an `in` parameter. |
| `C0606` | The arguments of a call do not fit: too many or too few, or `out` is missing, too much, or at a variable of another type. Also a function such as `format_Point` that has other types than `$"{p}"` needs. |

## Statements

| Number | Meaning |
|---|---|
| `C0701` | A `switch` has two cases for the same value, or two `default`. |
| `C0702` | A `switch` has no `default` and no cases for all values, or `goto case 9` has no `case 9`. `#pragma fallthrough on` allows a `switch` without a `default`, as in C. |
| `C0703` | `break` without a loop or `switch` around it, `continue` without a loop, or `goto` without a `switch`. Also a `return` in a `[noreturn]` function. |
| `C0704` | A `case` runs into the next one. It has to end with `break`, `continue`, `return` or `goto case`. `#pragma fallthrough on` allows it, as in C. |
| `C0705` | A function with a result can come to its end without a `return`. An `asm` block does not count as one, except in a `naked` function. The same number if a `[noreturn]` function can come to its end at all. `#pragma unreturned on` allows it; the result has no meaning then. |
| `C0706` | A variable is read, or an `out` parameter is left, but on some way to this place it got no value. Arrays and structs are not checked. `#pragma unassigned on` allows it. |

## Attributes and sections

| Number | Meaning |
|---|---|
| `C0801` | There is no attribute with this name. The message lists all of them. |
| `C0802` | An attribute stands at something that cannot have it, such as `[noreturn]` at a variable. `[atreturnaddress]` is only possible at `extern` functions. A `naked inline` function has no address, so `[at]`, `[section]` and `[interrupt]` are not possible there. `[destroys]` and `[restores]` need an `extern` or `naked` function, or one with an `asm` block: for all others, the compiler knows itself what they destroy. `[careful]` is only possible at `extern` and `naked` functions: in all others, the compiler takes care itself. The type of a function pointer can only have `[destroys]`, `[restores]`, `[noreturn]`, `[returns]` and `[banana]`, and the places of its parameters. An `override` with only a name can only have `[section]` and `[at]`. `[size]`, `[default]`, `[readonly]`, `[variables]` and `[file]` belong to sections. |
| `C0803` | The same attribute stands twice at one declaration. |
| `C0804` | What an attribute needs in its brackets is missing or wrong, a section has no `[at(...)]` or `[size(...)]`, `[!name]` stands where no `override` is, or `[at(...)]` stands at several variables. A `[noreturn]` function cannot have a result, an `[interrupt]` function neither result nor parameters. A parameter has only one of `[register]`, `[stack]` and `[atreturnaddress]`, and with `[atreturnaddress]` it cannot be `out`. |
| `C0806` | A section is not possible: it ends behind the memory, needs the same memory as another one, is a second `default`, or is `extern` and has a `file`. Sections with different `file` can be at the same place. |
| `C0807` | Something is in a section that cannot have it: a variable in a `readonly` one, or code and constants in an `extern` one, which is not stored. Or `[at(...)]` does not fit: the address is not in the section that `[section(...)]` names, or it is in several sections, and `[section(...)]` has to say which one is meant. Or a function with `override` keeps the address of a routine of the ROM, where the program has no section; `[!at]` takes it away. |
| `C0808` | The program calls an `[interrupt]` function. Only the hardware does that. |
| `C0809` | There is no register with this name. The names are those of the Z80 in capitals, the second set with an underscore (`BC_`), and the flags `CARRY`, `ZERO`, `SIGN` and `PARITY`. |
| `C0810` | A register cannot have the value: it is too small or too large, a struct is copied in memory, or the compiler needs the register itself. `IX`, `IY`, the second set and flags are only possible at `extern` and `naked` functions, and `SP` never. `IX`, `IY` and `SP` are not possible in `[destroys]` and `[restores]`, because every function has to keep them. A function that needs one saves it, with `PUSH IX` and `POP IX`. |
| `C0811` | Two values that go in, or two that come out, need the same register or a part of it. The result of a function counts, too: without `[returns]` it is in `A` or `HL`. |
| `C0812` | A `naked` function has something that needs code from the compiler: a statement or variable outside of `asm` blocks, or a parameter without `[register]`. |
| `C0813` | Something needs a place in memory, but nothing says where it is: there is no section for a function, a variable or a string, a function or variable that is `extern` has no `[at(0x...)]`, or one that is not `extern` has an address outside of every section, so nobody would store it there. Or a string would be in an `extern` section. This is only reported when `zcc` writes a program, not when it checks a file. |
| `C0814` | A tape needs a function `main`, where the program starts. |
| `C0815` | The Z80 has no instruction for `*`, `/` and `%`, and the program has no function for it, such as `multiply_u16`. `import <arithmetic.zc>;` has all of them, with `-L library`, and faster ones with `--platform z80`. The same for strings: `=`, `+`, `+=`, `==` and `$"..."` need functions such as `append_str`, which are in `import <strings.zc>;`, and `#pragma strbuffer(library)` needs `reserve_str` and `release_str` from `import <strbuffer.zc>;`. This is only reported when `zcc` writes a program. |
| `C0816` | An `asm` block has something that is not possible there. A variable of the function has no fixed address, so it is written `(IX+count)`, directly behind a `+`; `(count)` is only right for global and `static` variables. In a `naked` function, parameters are only in their registers. `RET`, `RETI` and `RETN` are only possible in `naked` functions: in all others, variables are on the stack, and the block ends at its `}`. |
| `C0817` | The address of an `inline` function is used: its name without a call, as in `handler = wait;`, or in assembly, as in `CALL wait`. `zcc` may insert its code instead of calling it, so nobody can rely on an address. Call it by its name, or leave `inline` out. Also if `zcc` itself needs the address of a `naked inline` function, for values in strings. |
| `C0818` | A register is in `[destroys]` and in `[restores]`, or in `[restores]` although a result comes back in it. Parts count, too: `[destroys(B), restores(BC)]`. Without a list, each of them means all registers. |

## Files

| Number | Meaning |
|---|---|
| `C0901` | The file cannot be read. |
| `C0902` | An imported file does not exist. `"file.zc"` is searched beside the file with the import, `<file.zc>` in the directories of `-L`, first in those for the `--platform`. |
| `C0903` | Two versions of a file of a library have the same functions, such as `generic/multiply.zc` and `z80/multiply.zc`. The message says who imports them. All files of a program have to use the same one: `<multiply.zc>` takes that of the platform, a full path always the same. |

## Warnings

| Number | Meaning |
|---|---|
| `C1001` | A `#pragma` means nothing: it is unknown, or names a warning that does not exist. |
| `C1002` | Bits may be lost. `u16 sum = x + y;` with two `u8` is calculated with 8 bits, so 200 + 100 is 44. In C it is 300. `(u16)x + y` keeps all bits, `(u8)(x + y)` says that 8 are enough. The same for `/`, `%` and `>>` behind such a calculation. |
| `C1003` | Off by default. A value with 8 bits is widened to 16 for a calculation, which is slower. `#pragma warning(C1003, on)` finds these places. A cast says that it is wanted. |
| `C1004` | Off by default, as `-Wsign-compare` of GCC. A `u16` is compared with a number that can be negative. As in C, both are taken as `u16`, so -1 counts as 65535 and `large > -1` is never true. `#pragma warning(C1004, on)` finds these places. `(u16)step` or `(i16)large` says what is meant. |
| `C1005` | The program never comes to a statement, because it stands behind a `return`, `break` or an endless loop, or because its condition is a constant. |
| `C1006` | Off by default. The same as `C1002` for comparisons and `switch`: with `b` = 255, `b + 1 > 9` is false, because `b + 1` is 0. In C it is true. `#pragma warning(C1006, on)` finds these places. |
| `C1007` | A constant index is not in its array: `list[9]` with `u8[4] list`. The program never checks an index, it would read or write what is behind the array. `&list[4]`, the address behind the last element, is possible. |
| `C1008` | `[banana]` has no effect. |
| `C1009` | An `extern` or `naked` function has a struct as its result, and writes it, or can write it, to the place of one of its arguments, as in `a = turn(a)`. This is right if the function reads all that it needs before it writes. If it does not, write `[careful]` in front of it: then the result goes to another place first and is copied. If it does, `#pragma warning(C1009, off)` in front of the function and `#pragma warning(C1009, on)` behind it switch the warning off for all calls. Unlike for other warnings, the pragma counts where the function is declared, not where it is called. |
| `C1010` | The target of a string is also on its right side, and not only at the very beginning: `line = "a" + wrap(line)`, `line = name + line`, `line += line` or `line = $"{length(line)}"`. So the string goes to a second buffer first and is copied. This is always right, but it needs the memory twice. The buffer is as large as `line`, or as the result type if there is only a call, whichever is smaller. There is no second buffer in `line = line + name`, for another field as in `entry.first = "a" + entry.last`, and for another constant index. Another variable avoids it: `other = "a" + wrap(line)`. `#pragma strbuffer(library)` takes its memory from the library instead of the stack. `#pragma warning(C1010, off)` switches the warning off, and the buffer stays. **There is no warning and no buffer** if the line does not show that the target is read: see [the rule](zc-strings.md#making-a-string-from-itself). |
| `C1011` | A function returns an address in one of its own variables, as in `return line;` with the result `const str`, or `return &number;`. When it has ended, this memory is free, and the next call writes something else there. A result such as `str[20]` gives the characters back instead of their address, and a `static` variable stays. The same goes for a buffer without a name, as in `return first + last;`. Such a buffer already ends with its statement, so there is also a warning if a variable gets its address: `const str p = $"n = {n}";` or `p = first + last;`. Write `str p = $"n = {n}";` to get the characters. |
| `C1012` | Off by default. A value in a string, as in `$"{n}"`, may not fit: a `u16` can have 5 characters, and `str[4]` has space for 3. Then it is cut off, and `12345` becomes `123`. The same with a width that is too small, `{n,3}`, and if only the running program knows how much space is left, such as behind a `const str`, in a parameter `str` or with `+=`. `#pragma warning(C1012, on)` finds these places. With `#pragma stroverflow(stars)`, stars appear instead of a wrong number, and there is no warning. |
| `C1013` | A function with `override` destroys more registers than the one that it overrides, and assembly calls it. Such code may rely on a register that kept its value so far: `divide_i8` of the library has the signs in `D` and `E` while it calls `divide_u8`. Direct calls from ZC are right, as the compiler looks at the new function. But calls of `divide_i8` can go wrong as well: its own `[destroys]` is not true any more. `naked` with `[destroys(...)]` says which registers change. If the assembly does not need them, `#pragma warning(C1013, off)` in front of the function switches the warning off. |
| `C1015` | The assembly of a `naked inline` function goes somewhere else: with `RET`, or with a jump to something other than a local label. It stands in the function that calls it, so it leaves this function, whose variables are still on the stack. At the end, nothing is needed. Only a subroutine inside of the assembly, called with `CALL .name`, needs its `RET`: `#pragma warning(C1015, off)` in front of the function switches the warning off. With `[noreturn]`, jumps are right. |
| `C1016` | An `extern` section has variables, and the program never calls `init()`. The section is not stored, so they have random values at the start, also those with a start value such as `u8 lives = 3;`. `init();` sets all of them. In a ROM, which is a program with a section at 0x0000, its first function in ZC should do that. The warning stands at the section. If the program writes everything there before it reads it, or if another program sets it later, `#pragma warning(C1016, off)` in front of the section switches the warning off. Nobody finds out whether something reads a variable *before* `init()`. |
