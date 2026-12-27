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
| `C0102` | Single quotes need exactly one character. A text has double quotes. |
| `C0103` | A text has no `"` at its end. It cannot go on in the next line. |
| `C0104` | A `\` in a text with something unknown behind it. |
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
| `C0407` | A calculation has no result: it divides by 0, shifts by less than 0 or more than 63 bits, or does not fit into 64 bits. |
| `C0408` | A constant does not fit into its type, as in `const u8 SIZE = 300;`. |
| `C0409` | A `const` has no start value, or an `extern` variable has one. |

## Names

| Number | Meaning |
|---|---|
| `C0501` | A name is unknown: nothing in the program has it, it is used in front of its declaration, or the block of a local variable has ended. A `#define` only counts in its own file. In a function, each unknown name is reported once. |
| `C0502` | A new name is taken: by something else in the program, also in another file, by a variable around it, or by a `#define` or `-D`. |
| `C0503` | A name stands for something else than needed here, such as a function where a type is expected. |
| `C0504` | Things need each other in a circle, so none can be worked out: `const u8 A = B;` with `const u8 B = A;`, or a struct that contains itself. |

## Types

| Number | Meaning |
|---|---|
| `C0601` | A type is not possible here, such as a variable of type `void`. |
| `C0602` | The size of an array is missing or impossible, a struct has no fields, or something is larger than the memory. |

## Files

| Number | Meaning |
|---|---|
| `C0901` | The file cannot be read. |
| `C0902` | An imported file does not exist. `"file.zc"` is searched beside the file with the import, `<file.zc>` in the directories of `-L`. |

## Warnings

| Number | Meaning |
|---|---|
| `C1001` | A `#pragma` means nothing: it is unknown, or names a warning that does not exist. |
