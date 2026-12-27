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
| `C0404` | Brackets, signs or blocks are nested more than 64 times. |
| `C0405` | A statement only calculates a value, as `x == 5;`, `x;` or `*p++;`. For an assignment write `=`, for a call `f();`. |
| `C0406` | Something in a calculation for `#define`, `#if` or `#elif` that is not possible there: a call, `? :`, `sizeof`, a cast, a fraction or a text. |
| `C0407` | A calculation has no result: it divides by 0, shifts by less than 0 or more than 63 bits, or does not fit into 64 bits. |

## Names

| Number | Meaning |
|---|---|
| `C0501` | A name is unknown in a calculation for `#define` or `#if`, or used in front of its `#define`. |
| `C0502` | A new name is taken: a `#define` in this file or `-D` has it already. |

## Files

| Number | Meaning |
|---|---|
| `C0901` | The file cannot be read. |
| `C0902` | An imported file does not exist. `"file.zc"` is searched beside the file with the import, `<file.zc>` in the directories of `-L`. |

## Warnings

| Number | Meaning |
|---|---|
| `C1001` | A `#pragma` means nothing: it is unknown, or names a warning that does not exist. |
