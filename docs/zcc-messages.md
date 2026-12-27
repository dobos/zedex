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

## Numbers and expressions

| Number | Meaning |
|---|---|
| `C0401` | A number has wrong digits or letters at its end, as in `1.5f`, or a 0 in front, which would mean the base 8 in C. |
| `C0402` | A number does not fit into 64 bits. |
| `C0403` | `=` or `+=` behind a calculation, as `a + b = c`. For a comparison write `==`. |
| `C0404` | Brackets, signs or blocks are nested more than 64 times. |
| `C0405` | A statement only calculates a value, as `x == 5;`, `x;` or `*p++;`. For an assignment write `=`, for a call `f();`. |

## Files

| Number | Meaning |
|---|---|
| `C0901` | The file cannot be read. |
