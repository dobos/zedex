# Errors and warnings of `zasm`

Every message has a number that never changes, even if its text does:

    demo.asm:12: error Z0203: the jump is too far: 140 bytes, possible are -128 to 127

- The form is `FILE:LINE: error NUMBER: TEXT`, or `warning` instead of `error`.
- The line is left out if the message is about the whole file. It begins with `zasm:` instead of a file if it is
  about a result, such as a tape.
- An error means that no files are written. After a warning, they are.
- The messages go to standard error. The exit status is 0 without errors, even if there are warnings.
- The first two digits stand for a topic. Numbers from `Z1001` on are warnings.

## Lines, characters and statements

| Number | Meaning |
|---|---|
| `Z0101` | A character that is only allowed in comments. Often a quote or space copied from a web page. |
| `Z0102` | Single quotes need exactly one character. A text has double quotes. |
| `Z0103` | A text has no `"` at its end. |
| `Z0104` | A `\` in a text with something unknown behind it. |
| `Z0105` | A line begins with a number or a sign. |
| `Z0106` | Something is not expected at this place, for example a second value without a comma. |
| `Z0107` | The word is no instruction, statement or macro. A label needs a colon, and a macro must be defined above its first use. |
| `Z0108` | The statement is in the manual but does not exist yet. |
| `Z0109` | The statement needs something that is missing, such as the value of a constant. |

## Instructions

| Number | Meaning |
|---|---|
| `Z0201` | The Z80 has no such instruction. [z80.md](z80.md) lists all. |
| `Z0202` | The Z80 cannot calculate this address, as in `LD A,(HL+1)`. |
| `Z0203` | The target is too far for `JR` or `DJNZ`. Use `JP` or `jump`. |
| `Z0204` | The value does not fit: into a byte or word, as offset of `IX` or `IY`, as number of a bit or interrupt mode. |
| `Z0205` | `RST` can only call 0, 8, 0x10 to 0x38. |
| `Z0206` | `OUT (C)` with a number can only send 0. |
| `Z0207` | Only `LD` with 16 bits can use a text, as in `LD HL,"text"`. |

## Names

| Number | Meaning |
|---|---|
| `Z0301` | The name does not exist. Upper and lower case are different. |
| `Z0302` | The name exists already. |
| `Z0303` | The name has a meaning, such as `HL` or `low`. |
| `Z0304` | A new name can only have a dot at its beginning, and some names none at all. |
| `Z0305` | The statement needs a name. |
| `Z0306` | A local name is used outside of its routine. |
| `Z0307` | The value of a name depends on itself. |
| `Z0308` | The name has no value, for example a structure. |
| `Z0309` | The name has no size. Only structures, routines and sections have one. |
| `Z0310` | The size is not known yet at this place. |

## Numbers and expressions

| Number | Meaning |
|---|---|
| `Z0401` | A value is missing. |
| `Z0402` | There is something else where a value should be. |
| `Z0403` | A bracket is missing. |
| `Z0404` | The number has wrong digits. |
| `Z0405` | The number or result does not fit into 32 bits. |
| `Z0406` | Division by 0. |
| `Z0407` | A shift is only possible by 0 to 31 bits. |

## Blocks, routines and structures

| Number | Meaning |
|---|---|
| `Z0501` | A block has no end. The line is that of its beginning. |
| `Z0502` | There is no block that could end here. |
| `Z0503` | `end` names another block than the innermost one. |
| `Z0504` | An `else` has no `if`, or it is the second one. |
| `Z0505` | A routine begins inside of another one. |
| `Z0506` | A routine must end in its section, behind its beginning. |
| `Z0507` | A structure can only have fields. |
| `Z0508` | The registers of a routine are written in a wrong way. |
| `Z0509` | The condition of `assert` is not true. |
| `Z0510` | `place` is not possible here: it needs a section in front of it, and cannot be in a `proc` or in another `place`. Or `org` or `section` is in a `place`. |

## Addresses and sections

| Number | Meaning |
|---|---|
| `Z0601` | The number is not an address, 0 to 0xFFFF. |
| `Z0602` | The address is outside of the section. |
| `Z0603` | `pad_to` has an address that is already behind. |
| `Z0604` | `align` cannot use this number. |
| `Z0605` | The size is not possible. |
| `Z0606` | The section or the memory is full. |
| `Z0607` | Two lines need the same memory. |
| `Z0608` | A setting of a section is wrong or missing. |
| `Z0609` | The section is `extern`: it only gives addresses and cannot have bytes. |
| `Z0610` | The addresses are different after each calculation, because an `if` depends on them. |

## Macros and repetitions

| Number | Meaning |
|---|---|
| `Z0701` | A macro cannot have the name of an instruction or statement. |
| `Z0702` | Two parameters have the same name. |
| `Z0703` | The macro needs a value for each of its parameters. |
| `Z0704` | The number of repetitions is not possible. |
| `Z0705` | Macros and repetitions are too deep inside each other. Often a macro uses itself. |
| `Z0706` | The program has too many lines, usually because of repetitions inside each other. |

## Texts and data

| Number | Meaning |
|---|---|
| `Z0801` | A text consists of bytes and cannot be in a list of words. |
| `Z0802` | The text has a 0 inside and would end there. |
| `Z0803` | A counted text can have at most 255 characters. |
| `Z0804` | A marked text cannot have characters above 0x7F. |
| `Z0805` | A marked text cannot be empty. |
| `Z0806` | The statement accepts only texts, without a prefix. |
| `Z0807` | `strings` can be used only once. |
| `Z0808` | A line number cannot be negative. |

## Files and results

| Number | Meaning |
|---|---|
| `Z0901` | The file cannot be read. |
| `Z0902` | The file cannot be written. |
| `Z0903` | Too many files include each other. Often a file includes itself. |
| `Z0904` | A tape needs a program with machine code. |
| `Z0905` | A tape needs the label `main`. |
| `Z0906` | The program begins too low in memory for a tape. |
| `Z0907` | `main` is outside of the program on the tape. |
| `Z0908` | A header needs at least one `export`. |
| `Z0909` | A result would overwrite a source file. |
| `Z0910` | Two results have the same file. |

## Warnings

| Number | Meaning |
|---|---|
| `Z1001` | A `jump` is a `JP`, because its target is too far for `JR`. Write `JP` if that is intended. |
| `Z1002` | A text is stored in a section with a file of its own, but also used from elsewhere. It may not be loaded then. `strings` puts all texts into another section. |
