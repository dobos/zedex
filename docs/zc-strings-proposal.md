# Strings in ZC: a proposal

> **This is not how the compiler works.** It is the detailed design with an analysis of the whole program, kept for later and for a possible [paper](agent/plan/strings_paper.md). On 2026-12-30, the owner chose a simpler rule (D288), which [zc-strings](zc-strings.md) describes. Where this document says "today" or "next step", it means the time before that.

This document describes the type `str` of the language ZC and strings with values in them, such as `$"Score {n}"`. ZC runs on computers with little memory, such as the ZX Spectrum with 48 KB and a Z80 at 3.5 MHz.

- [Part 1](#part-1-for-the-programmer) is for people who write programs in ZC. It needs some knowledge of C.
- [Part 2](#part-2-what-the-compiler-does) shows what the compiler makes of it, for people who want to understand or change the compiler or a library.
- [Part 3](#part-3-later) is about what comes later. Nothing of it exists.

**State, 2026-12-30.** Most of this works. What is marked with **(new)** is the plan for the next step, and today's compiler does something else there. What is marked with **(later)** is not built. The [last section](#what-changes-with-the-next-step) lists all differences and what still has to be decided.

---

# Part 1: For the programmer

## In short

```c
import <strings.zc>;                    // for =, +, +=, == and $"..."

str[20] name = "Ada";                   // a buffer: 19 characters and the 0
name += " L.";                          // goes on behind the text
u16 points = 120;
str line = $"{name} has {points}";      // the compiler finds the size, 30 bytes
if (name == "Ada L.") { ... }           // compares the characters
print_at(0, 0, $"Score {points}");      // a buffer without a name
```

1. A `str[20]` is a **buffer in memory**, for 19 characters and a 0 at the end. It never grows, and nothing is ever allocated while the program runs.
2. What does not fit is **cut off**. No string operation writes outside of its buffer, and each one leaves a 0 at the end.
3. A `const str` is the **address** of a string that is somewhere else. It is only for reading.
4. `$"..."` is taken apart **when the program is compiled**. No format is read while it runs.

## The problem

Most modern languages take the memory for a new string from a *heap* and give it back later. On a small machine, the heap itself needs code and time, and it gets holes.

C has no such comfort. There, one provides a buffer and calls `sprintf(buffer, "Score %d of %s", n, name)`. That has two weaknesses. The function reads `%d` and `%s` while the program runs, so the code for *every* format is in the program. And nobody checks whether the buffer is large enough.

ZC is compiled on a PC, for the small machine. This makes a third way possible: **the compiler can be large and clever, although the program must be small.** It takes a string apart, adds up lengths, and passes the size of each buffer along.

## A buffer or an address

Everything else follows from this distinction:

```c
str[20] name = "Ada";        // 20 bytes. The characters are IN the variable
const char* text = name;     // an address. The characters are somewhere else
```

```text
name    at 9000:  'A' 'd' 'a'  0   .   .   .  ...    20 bytes
text    at 9100:  9000                               2 bytes
```

| Written | In C | What it is |
|---|---|---|
| `str[20] a;` | `char a[20];` | a buffer for 19 characters and the 0 |
| `str a = "hello";` | `char a[] = "hello";` | a buffer of 6 bytes; the size comes from the start value |
| `str[3][10] names;` | `char names[3][10];` | three buffers of 10 bytes. The last size is that of the string |
| parameter `const str a` | `const char* a` | the address of a string to read |
| `const str[3] TITLES = { "Countess", "Doctor", "Sir" };` | `const char* const TITLES[3] = ...` | three addresses. The strings can have any length |

A buffer can have 1 to 255 bytes. A `str[1]` is allowed: it has only space for the 0, so it is always the empty string. A string behind a `const str` can be longer.

A `const str name = "Ada";` looks like a constant buffer, but it is the constant *address* of a string.

An assignment does different things for the two:

| | Does | Costs |
|---|---|---|
| `name = other;` with a buffer on the left | copies the characters | time for each character |
| `text = other;` with a `const char*` on the left | copies the address | the same for each string, 2 bytes |

A variable `str[20]` **owns** its buffer, and is used as a **value**, like a number. `a = b` gives `a` its own copy, and changing `b` later does not change `a`. As with a number, reading a local `str` that was never set is an error. A global one is the empty string at the beginning. Parameters are different, see [below](#strings-and-functions).

Single characters are used as in an array: `name[0]` is a `char` that can be read and written. The program does not check the index, and it does not protect the 0:

```c
str[4] name = "abc";
name[3] = 'X';              // the 0 is gone. This is your responsibility
```

After this, the string operations still stay inside of the buffer, because they know its size. But a function that only gets the address, such as `print`, reads on until it finds a 0 somewhere.

### Where the size of a buffer comes from

| Declaration | Size | Why |
|---|---|---|
| `str[20] a = "Ada";` | 20 | as written |
| `str a = "Ada";` | 4 | 3 characters and the 0 |
| `str a = b;` with `str[20] b` | 20 | `b` can have 19 characters |
| `str a = $"n = {n}!";` with a `u16 n` | 11 | 4 + 5 + 1 characters and the 0, as a `u16` has at most 5 digits |
| `str a = describe(5);` with the result `str[12]` | 12 | from the type of the result |
| `str a = $"I am {name}";` with a `const str name` | error `C0602` | only the running program knows how long `name` is |

`sizeof(a)` is this size, not the length of the text. The length is not stored anywhere.

### What becomes what

| From | To | |
|---|---|---|
| `str` | `const str`, `char*`, `const char*` | by itself |
| `"hello"` | `const str` | by itself |
| `const str` | `const char*` | by itself |
| `const char*`, `char[8]` | `const str` | with a cast: the programmer promises that there is a 0 |
| `char*` | `str` | with a cast that says how large the buffer is: `(str[20])p` |

## Working with strings

| Written | What the program does |
|---|---|
| `line = "abc";` | copies 4 bytes, the length is known |
| `line = name;` | copies up to the 0, or until `line` is full |
| `line += name;`, `line = line + name;` | looks for the end of `line` and goes on there |
| `line = a + " " + b;` | writes three pieces, one behind the other. This is *one* string, not two sums |
| `line += '!';` | adds one character |
| `a == b`, `a != b` | compares the characters |

- A number has to become a string first: `line + 5` is an error, `line + $"{5}"` is right.
- `<` and `switch` do not work with strings.
- `==` compares the characters if one side is a `str`, a `const str` or a text in quotes. Between two `const char*`, it compares the **addresses**, as in C:

```c
str[4] a = "Ada";
str[4] b = "Ada";
const char* p = a;
const char* q = b;

a == b                          // true: the same characters
p == q                          // false: two different places
(const str)p == (const str)q    // true: the same characters
```

**What does not fit is cut off:** with `str[4] a;`, `a = name;` stores at most 3 characters. If the compiler already sees that a constant does not fit, as in `str[3] a = "abc";`, it is an error.

## Strings and functions

A function never provides the memory for a string that its caller gets. The caller does.

| Written | The function | What travels |
|---|---|---|
| `void show(const str text)` | reads a string | the address |
| `void shorten(str text)` | reads and changes your buffer | address and size |
| `void read_line(out str text)` | fills your buffer. What was in it does not matter | address and size |
| `str[12] describe(u8 age)` | fills a buffer of the caller with its result | address and size |
| `const str find_name()` | tells you where a string is that exists already | an address comes back |
| `void find_name(out const char* text)` | the same | an address comes back |

The size travels **without being visible**, because the 0 only shows where the *text* ends, not where the *buffer* ends:

```c
void add_ending(str name) {
    name += ".tap";             // knows the size of the buffer that it got
}

str[20] file = "game";
add_ending(file);
```

So a parameter is written `str name`, without a size, and accepts buffers of all sizes. It is **not a value of its own, but a view of the caller's buffer**: what the function changes, the caller sees. This is different from a variable `str[20] name`, which owns its buffer.

`sizeof(name)` in the function is the size of the buffer that was passed. **This is different from C:** it is only known while the program runs, so it cannot be the size of an array, for example.

A constant cannot be passed where the function wants to write: `add_ending("game")` is an error.

### Results

```c
str[12] describe(const str name, u8 age) {
    return $"{name}: {age}";
}
```

`str[12]` is a **promise**: from this function come at most 11 characters, wherever they go. If the place of the caller is smaller, it is even less. A `void describe(out str result, ...)` promises nothing like this: it can fill whatever it gets.

What is too long is treated as everywhere. In a function with the result `str[4]`, `return "abcdef";` is an error, because the compiler sees it. `return name;` is cut off when the program runs.

The result is written directly where it is needed:

| Call | Where the function writes |
|---|---|
| `line = describe(name, 36);` | into `line`. Nothing is copied |
| `$"<{describe(name, 36)}>"` | into the middle of the string that is being made |
| `return describe(name, 36);` | into the buffer of the function's own caller |
| `show(describe(name, 36));` | into a buffer without a name, 12 bytes |

### `out str` or `out const char*`?

| Question | `out str` | `out const char*` |
|---|---|---|
| Does the string exist already? | not needed | it must |
| Who has the memory? | the caller | somebody else |
| Can it be cut off? | yes | no |
| May the caller change it? | yes | no |
| How long is it valid? | as long as the buffer | as long as its owner keeps it |

An address must not lead to a buffer of the function itself, because this is gone when the function has ended. The compiler warns where it sees this, with `C1011`.

## Values in strings

```c
str[20] line = $"n = {n}!";
```

In `{}` can be any expression that has a value of one of these types:

| Value | Becomes | Longest |
|---|---|---|
| `u8` | `0` to `255` | 3 characters |
| `i8` | `-128` to `127` | 4 |
| `u16` | `0` to `65535` | 5 |
| `i16` | `-32768` to `32767` | 6 |
| `char` | the character | 1 |
| `str`, `const str`, `"..."` | its characters | the size without the 0; unknown for a `const str` |
| a struct `point` | what your function `format_point` makes of it | from its result type |

`{{` and `}}` are the characters `{` and `}`. A `bool` needs a decision: `{is_done ? "yes" : "no"}`. An address needs a cast: `{(u16)p}` for the number, `{(const str)p}` for the string there.

### Your own types

The compiler looks for a function whose name fits the type:

```c
struct point { u8 x; u8 y; }

str[10] format_point(in point value) {
    return $"({value.x},{value.y})";    // at most (255,255)
}

str line = $"at {p}!";                  // at (12,134)!
```

The size of the result says how long it can be, so `line` gets 3 + 9 + 1 characters and the 0, 14 bytes. The compiler takes the size that is written there, and does not look for a smaller one.

### Width and format (later)

| Written | Result for 42 | |
|---|---|---|
| `{n}` | `42` | |
| `{n,5}` | `   42` | 5 characters, to the right |
| `{n,-5}` | `42   ` | 5 characters, to the left |
| `{n:D5}` | `00042` | at least 5 digits |
| `{n:X4}` | `002A` | at least 4 hexadecimal digits |
| `{n,8:X4}` | `    002A` | both |

The width is the size of a **field**: the value gets exactly this many characters, never more. This is different from C#, where a longer value makes the field wider. So columns never move:

| Written | n | With `truncate` | With `stars` |
|---|---|---|---|
| `$"[{n,5}]"` | 42 | `[   42]` | `[   42]` |
| `$"[{n,3}]"` | 12345 | `[123]` | `[***]` |
| `$"[{n,3}]"` | -1234 | `[-12]` | `[***]` |

Width and format are constants, as in C#. The compiler knows them, so the size of the string is still known, and nothing reads a format while the program runs. The letter chooses a function, and only the functions that are used are in the program.

### A number that does not fit

It is cut off, as everything else. **`12345` can become `123`, which looks right and is wrong.** So make the buffer large enough, or let the compiler find the size: `str line = $"n = {n}!";`.

| Help | What it does |
|---|---|
| `#pragma warning(C1012, on)` | shows all places where a value may not fit |
| `#pragma stroverflow(stars)` | from here on, a number that does not fit becomes stars, `n = ***` |
| `#pragma stroverflow(truncate)` | from here on, it is cut off again. This is the default |

**Stars fill all the space that is left**, not only the place of the number. So nothing behind the number fits any more. With `str[8] line` and an `i16 n`:

```text
line = $"X={n}!"        n = 123         X=123!
                        n = -12345      X=*****         and not X=****!
```

It cannot be different without a width, because nobody knows how long the number should have been. With a width, the stars fill only the field.

> **Note.** With a `u16 n`, there would be no stars in this example: 5 digits always fit into the 5 characters behind `X=`. Only the `!` would be cut off.

The pragma is for the numbers of the library. A function for your own type decides itself what happens, and the pragma does not change it. If it wants stars, it uses a helper of the library **(new)**, which always writes stars if the string does not fit:

```c
str[10] format_point(in point value) {
    str[10] whole = $"({value.x},{value.y})";       // always fits

    return copy_or_stars(whole);                    // the string, or stars
}
```

### In which order? (new)

This is what a string expression means. It does not depend on how the compiler does it:

1. **Each piece gets its value at its turn, from left to right.** If `next()` adds 1 to the global variable `used`, `$"{next()} of {used}"` shows the new value of `used`.
2. **The target keeps its old text until the whole string is finished.** So in `line = $"{line[0]}{line}"` with `abc`, both pieces see `abc`, and the result is `aabc`.
3. **Then as much as fits is stored**, with a 0 behind it.

`+` means the same: `a + b + c` is `$"{a}{b}{c}"`.

In most cases, the compiler can write each piece directly into the target at its turn, and nobody can see a difference. If a piece reads the target, it needs more, as the next section explains.

There are three limits:

- With `unsafe`, you take care of rule 2 yourself in unsure cases.
- A function that is called in the string must not *change* the target. `line = $"{line}{clear_line()}"`, where `clear_line` empties the global variable `line`, has no defined text. It still ends with a 0 and stays in its buffer.
- Inside of a function, two parameters count as different buffers, see [below](#the-same-buffer-twice-new).

## Making a string from itself

Here, the string is read and written at the same time:

```c
str[20] line = "Ada";

line = "a" + wrap(line);        // wrap puts < and > around a text
```

If the program simply wrote each piece at its turn, it would first write `a` over the `A` of `Ada`, and `wrap` would find the wrong text. So `wrap(line)` is calculated first, into a **second buffer** that you do not see, and copied from there:

```text
line            'A' 'd' 'a'  0
second buffer   '<' 'A' 'd' 'a' '>'  0         1. wrap(line)
line            'a'  0                         2. "a"
line            'a' '<' 'A' 'd' 'a' '>'  0     3. a copy of the second buffer
```

It is exactly as if you had written it yourself, and gives a program of the same size:

```c
str other = wrap(line);
line = "a" + other;
```

This costs memory, so the compiler says it with the warning `C1010`. **You can avoid it** by assigning to another variable: `other = "a" + wrap(line);` needs no second buffer.

### When is it needed?

| | Examples | |
|---|---|---|
| **Certainly not** | `line = line + "x"`: `line` is at the beginning and stays where it is | no second buffer |
| | `line = $"Length {measure(line)}"`: the number is calculated first and kept in 1 byte | |
| | `names[0] = "a" + names[1]`: two different buffers | |
| **Certainly** | `line = "a" + wrap(line)` | a second buffer, warning `C1010` |
| | `line = name + line`, `line += line` | |
| | `names[i] = "a" + names[i]` | |
| **Unsure** | `names[i] = "a" + names[j]`: are `i` and `j` the same? | you decide, see below |
| | `line = "a" + (const str)p`: does the address `p` lead to `line`? | |
| | `line = "a" + find()`, where `line` is global and `find` reads it or is written in assembly | |

It is *certain* if you can see it in the line itself: the string on the left side is named again on the right side.

### `#pragma strbuffer` (new)

It says where second buffers are, and what happens in unsure cases:

| Written | Where the buffer is | In unsure cases |
|---|---|---|
| `#pragma strbuffer(stack)` | on the stack, with the other variables of the function | a second buffer. **Always right** |
| `#pragma strbuffer(stack, unsafe)` | the same | no second buffer, only a warning. **Up to you** |
| `#pragma strbuffer(library)` **(later)** | the library provides it | a second buffer |
| `#pragma strbuffer(library, unsafe)` **(later)** | the same | no second buffer, only a warning |

- It counts from its line to the end of the file, or to the next `#pragma strbuffer`. So it can be used for a few lines.
- `stack` is the default. A program without unsure cases is the same with and without `unsafe`.
- With `unsafe`, a string that is really read and written at the same time gets **wrong characters**, for example `aaaaaaaaa`. It still never leaves its buffer, and still ends with a 0.
- `library` is an error if the library has no functions for it. The compiler does not silently use the stack instead.

### The same buffer twice (new)

```c
void modify(str destination, const str source) {
    destination = "X" + source;
}

modify(line, line);             // warning C1014
```

`modify` cannot know that both are the same. It writes `X` over the first character, and then reads what it has just written: `XXXXXXXXXXXXXXXXXXX`. The caller can see it, so the warning comes there. There is no second buffer. Write `str[20] copy = line; modify(line, copy);`.

The warning only comes if the same variable is written twice in the call, and the function can change one of them. If this is right for a function, `#pragma warning(C1014, off)` switches it off.

## Buffers without a name

A string always needs a place. In `line = a + b`, that is `line`. In `print_at(0, 0, $"n = {n}!")`, there is none, so the compiler makes a buffer without a name. There are three ways to write the same:

```c
str[10] line = $"n = {n}!";                 // 1. a buffer with a name
print_at(0, 0, line);

print_at(0, 0, (str[10])$"n = {n}!");       // 2. without a name, 10 bytes
print_at(0, 0, $"n = {n}!");                // 3. the same, and the compiler finds the size
```

All three become the same instructions. Only the size differs:

| | Size | For n = 123 | For n = 12345 |
|---|---|---|---|
| 1. `str[10] line` | 10, as written | `n = 123!` | `n = 12345`, the `!` is cut off |
| 2. `(str[10])$"..."` | 10, as written | `n = 123!` | `n = 12345`, the `!` is cut off |
| 3. `$"..."` | 11, calculated | `n = 123!` | `n = 12345!` |

- **The third is usually the best.** It is the shortest, and everything fits.
- **The first** is for a string that is needed again, or changed later.
- **The second** is for a string whose length only the running program knows. There, the third is the error `C0602`:

```c
void greet(const str name) {
    print_at(0, 0, $"I am {name}");             // error: how long is name?
    print_at(0, 0, (str[20])$"I am {name}");    // at most 19 characters
}
```

**Such a buffer ends with its statement (new)**, or with the condition, if it is in an `if` or a loop. So its address must not be kept:

```c
print($"n = {n}");                      // fine: print has ended before the buffer
const char* p = $"n = {n}";             // warning C1011: p leads to nothing afterwards
str[12] line = $"n = {n}";              // fine: the characters are kept
```

Therefore several of them can use the same memory **(later)**: three lines with `print($"A {n}");` need 8 bytes on the stack, not 24. Today, each one has its own place until the function ends.

## What the compiler does not notice

- **Two parameters that are the same buffer in a hidden way:** `modify(names[i], names[j])`, or an address that leads to `line`. Only the same variable twice gives a warning.
- **A function that changes the target** while the string is made, as described [above](#in-which-order-new).
- **An address whose string is gone:** a `const char*` to a local buffer, used after the function has ended, or to a buffer without a name after its statement. Only simple cases give a warning.
- **A 0 that you have overwritten**, `name[3] = 'X'` with `str[4] name`.
- **A wrong promise:** `(const str)p`, where there is no 0, or `(str[20])p`, where there are fewer than 20 bytes.
- **An index outside of the buffer:** `line[30]` with `str[20] line`.

## Messages

| | |
|---|---|
| `C0601` | types that do not fit, such as `line + 5`; or a value in `{}` without a function such as `format_point` |
| `C0602` | a size is missing or impossible: a constant does not fit, or the length is unknown. The message says how to write a cast |
| `C1010` | a second buffer is made |
| `C1011` | an address is kept longer than its buffer lives: a function returns the address of its own buffer, or **(new)** a variable gets the address of a buffer without a name |
| `C1012` | a value may be cut off. Off by default |
| `C1013` **(new)** | with `unsafe`: this string may be read while it is written |
| `C1014` **(new)** | a call gets the same buffer twice, and the function can change it |

All are explained in [zcc-messages](zcc-messages.md). A warning is switched off with `#pragma warning(C1010, off)`.

---

# Part 2: What the compiler does

The examples show the steps that `zcc FILE --show intermediate` prints. `t1`, `t2` are temporary variables, and `&line + 4` is an address that is known when compiling.

## The types inside

| ZC | The compiler knows | At run time |
|---|---|---|
| `str[20] a` | a buffer and its size | 20 bytes |
| parameter `str a` | a buffer of unknown size | an address and a size: `a`, `a.size` |
| `const str a` | the address of a string | an address |

The size is one byte on the Z80. This belongs to the description of the platform, not to the language **(new)**: another platform can use 16 bits, and strings there can be longer. In the compiler, this is one number and one type, *the type of a string's size*. On the Z80, one byte is right: it fits into `A`, and `DJNZ` counts with `B`.

## What must stay true

The [three rules](#in-which-order-new) of Part 1 are the meaning of a string expression. Everything in this part is only a way to get the same result with less memory and time. An optimization is right if nobody can see a difference.

This is cheaper than it looks. If a piece is calculated *and written* at its turn, it has got its value at its turn: later pieces cannot change characters that have been copied already. So writing directly follows rule 1 by itself. Only rule 2 needs work, and only if a piece reads the target.

## The agreement between two pieces

This is the center of everything. A string is written piece by piece, and nobody calculates in advance where a piece begins. Each piece gets two values, and returns the same two for the next one:

| | Before a piece | After a piece |
|---|---|---|
| `HL` | where to write | where the 0 is now |
| `A` | how many bytes there are, with the one for the 0 | how many are left from there, with the one for the 0 |

For `str[20] line = $"n = {n}!";` with n = 123:

| Piece | Writes at | Bytes | Then the buffer is |
|---|---|---|---|
| `"n = "` | `line` | 20 | `n = ` |
| `{n}` | `line + 4` | 16 | `n = 123` |
| `"!"` | `line + 7` | 13 | `n = 123!` |
| | `line + 8` | 12 | |

```text
copy 4 bytes from \&string.1 to &line
t1, t2 = call format_u16(&line + 4, 16, n)
append_char(t1, t2, 33)
```

Behind a constant, the position is known when compiling. After the first value, only the running program knows it, and it is in the registers already.

Three rules make this safe:

1. **Each piece writes a 0 at its end.** The next one overwrites it. So the string is complete after each piece, and nothing has to be done at the end.
2. **`A` is never 0.** If it is 1, only the 0 fits, and a piece leaves nothing else. So a string that was cut off never goes on with a later piece.
3. **Each piece stops when `A` becomes 1**, and writes the 0 there. So nothing is written outside of the buffer.

### The exact contract

Every function that writes a piece has to follow it, also your own `[naked]` ones:

| | |
|---|---|
| Input | `HL`: position. `A`: bytes from there to the end of the buffer, 1 to 255 |
| | a third value: `DE` for the address of a string or 16 bits, `E` for a character or 8 bits. More arguments follow in the usual order |
| Output | `HL`: where the 0 is. `A`: bytes from there, 1 to 255 |
| Always true | `HL` + `A` is the same before and after: the first address behind the buffer |
| Kept | `IX`, `IY`, `SP` |
| May change | what stands in its `[changes]`: `AF`, `B`, `DE` for `append_str`, `AF` for `append_char`, `AF`, `BC`, `DE` for `format_u16` |
| Flags | mean nothing to the compiler |
| If `A` is 1 | a 0 is left at `HL`, and both values come back unchanged |
| A string without a 0 | `append_str` stops when the buffer is full. `find_str_end` takes the last byte of the buffer for the 0 |
| Overlapping | the characters are copied from the front to the back, each one is read before it is written. So it is right if the source begins at the position or behind it. If it begins in front, it can overwrite its own 0, and then the buffer is filled up. The compiler avoids this case |

> **Note.** `DJNZ` with `B` = 0 would run 256 times. This cannot happen here, because `A` is at least 1 and becomes the counter. So no function has to test for 0.

### Who does the writing

| Piece | Step | T-states on the Z80 |
|---|---|---|
| a constant at a known place, that fits | the bytes are copied, `LDI` | 16 for each character |
| a constant elsewhere, a `str`, a `const str` | `append_str(position, size, text, out left)` | 50 for each character |
| a `char` | `append_char(position, size, character, out left)` | |
| a number | `format_u16(value)` and its relatives | 615 for `5`, 1097 for `12345` |
| a function with a result `str[N]` | the function itself | |

These functions are in `<strings.zc>`. Their names are fixed, and the program can have its own instead. There is one version in assembly for the Z80 and one in ZC for all others.

## `=`, `+`, `+=` and `$"..."` are the same

All become *a list of pieces* and *a target*:

| Written | Target | Begins | Pieces |
|---|---|---|---|
| `line = a + b` | `line` | at its start | `a`, `b` |
| `line = $"{a}, {n}"` | `line` | at its start | `a`, `", "`, `n` |
| `line += a` | `line` | behind the text | `a` |
| `line = line + a` | `line` | behind the text | `a` |
| `return a + b` | what the caller has passed | at its start | `a`, `b` |
| `show(a + b)` | a buffer without a name | at its start | `a`, `b` |

"Behind the text" needs one more step, which looks for the 0 and returns the same two values: `t1, t2 = find_str_end(&line, 20)`.

### The algorithm (new)

1. Calculate the address of the target, once.
2. Find out for each piece whether it reads the target ([below](#does-a-piece-read-the-target)). Such a piece must get its value before anything is written, so it has to be *kept*.
3. Look at the pieces in front of a kept one. If somebody could notice that the kept one is calculated earlier, keep them, too.
4. Calculate all kept pieces, from left to right: a number goes to a temporary variable, a string to a second buffer.
5. Then for each piece from left to right: calculate it, if it is not kept, and write it.

Most strings have no kept piece, so only step 5 is left. For a piece such as `{measure(name)}`, it has two parts: the call that gives the number, and `format_u8` that writes it. In between, position and size stay in temporary variables.

**Step 3 keeps the order.** With a target `line`:

| Written | Kept | Because |
|---|---|---|
| `$"{n}{wrap(line)}"` | `wrap(line)` | nobody can notice that `n` is read later |
| `$"{step()}{wrap(line)}"` | `step()`, `wrap(line)` | `step` changes a global variable, and `wrap` could read it. So `step` has to be first. This costs 1 byte for its number |
| `$"{next_name()}{wrap(line)}"` | both, in two second buffers | the same, with a string. This is rare. With `unsafe`, `next_name` is not kept, and there is a warning |
| `$"{wrap(line)}{step()}"` | `wrap(line)` | it is first anyway |

Somebody can notice it if one of the two *has an effect*: it changes a variable outside of its own function, or contains `asm`, or has no body, or is called through a pointer. For two pieces without effects, the order does not matter.

## Functions with a string as their result

`str[12] describe(const str name, u8 age)` is called as if it were `void describe(out str result, const str name, u8 age)`, and returns the two values of the agreement. So a function call *is* a piece, and can write into the middle of a string:

```text
str[12] describe(const str name, u8 age) { return $"{name}: {age}"; }

u16, u8 describe(result, result.size, name, age)
  t1, t2 = append_str(result, result.size, name)
  t3, t4 = append_str(t1, t2, \&string.1)
  t5, t6 = call format_u8(t3, t4, age)
  return t5, t6
```

A `[naked]` function has to follow the [contract](#the-exact-contract) itself: `HL` and `A` at the beginning and at the end.

### The promise of the result type

A function with the result `str[N]` writes at most N - 1 characters, *and* never more than fits into the size that it gets. It keeps to the second part by itself, because every piece does. For the first part, **the caller passes the smaller size**, that of the place or 12. So nothing about the limit has to be in the function:

| Space | Passed |
|---|---|
| `str[20] line`, known | 12 |
| `str[8] line`, known | 8 |
| `$"{describe(name, 5)}!"`, 40 bytes left, known | 12, and 28 are added to what is left afterwards |
| only the running program knows | the program compares |

The last case, with a parameter `str line` and `line = "a" + wrap(name) + "c"` **(new)**. Today, this makes a second buffer:

```text
t1, t2 = append_char(line, line.size, 'a')
t3 = the smaller one of t2 and 10
t4 = t2 - t3                               what wrap does not get
t5, t6 = call wrap(t1, t3, name)
t7 = t6 + t4                               and what is left with it
append_char(t5, t7, 'c')
```

If nothing follows, `t4` and `t7` are not needed.

Many functions cannot write too much, whatever they get: `format_u16` has a `str[6]` and writes at most 5 digits. The compiler sees this from the lengths of what they return, and leaves the comparison out. `[naked]` functions with a name such as `format_u16` promise it.

If the compiler knows the body of a function, it could find out that it never writes as much as its type allows. It does not do this: the type is what the programmer promises, and a change inside of the function should not change the size of buffers elsewhere.

## Does a piece read the target?

This decides about second buffers. It costs nothing in the program, only work for the compiler.

There are three answers: *certainly*, *certainly not*, and *unsure* for everything else. *Unsure* is never taken for *certainly not* without `unsafe`. So if the compiler understands less, the program gets larger, but not wrong.

**First: what does a piece read?**

- All variables in it, also as arguments: `wrap(line)` reads `line`.
- What an address in it leads to. This can be a global variable, or a local one whose address was given away.
- Which global variables the called functions read, and those that they call. The compiler collects this for all functions, and repeats until nothing changes. A function with `asm`, one without a body, and a call through a pointer can read everything. `format_u16` and the other `format_...` functions of the library promise to read only their arguments.

**Then: is it the target?**

| Target | Read | Answer |
|---|---|---|
| `line` | `line`, or a character of it | certainly |
| `line` | `name` | certainly not |
| `names[0]` | `names[1]` | certainly not |
| `names[i]` | `names[i]` | certainly |
| `names[i]` | `names[j]`, `names[i + 1]` | unsure |
| `entry.name` | the struct `entry` as an argument | certainly |
| `entry.name` | `entry.title` | certainly not |
| a global variable | an address, or a function that reads this variable | unsure |
| a local variable whose address nobody else has | an address, any function | certainly not |
| a parameter `str text`, or `*p` | a local variable of this function | certainly not |
| a parameter `str text` | another parameter | certainly not, because [the caller looks after this](#the-same-buffer-twice-new) |
| a parameter `str text`, or `*p` | a global variable, an address from elsewhere | unsure |

**Then: what to do?**

| Piece | Certainly not | Certainly | Unsure | Unsure, with `unsafe` |
|---|---|---|---|---|
| the target itself, as the first piece | begin behind the text | | | |
| a number, a character | at its turn | first, kept in 1 or 2 bytes | first, kept in 1 or 2 bytes | the same |
| a string | at its turn | first, in a second buffer, `C1010` | the same | at its turn, `C1013` |

For numbers, being careful costs nothing, so `unsafe` makes no difference.

### The second buffer

`line = "a" + wrap(line)` with `str[20] line` and the result `str[10]`:

```text
call wrap(&t1, 10, &line)                  t1 is the second buffer, 10 bytes
store u8 97 at &line
append_str(&line + 1, 19, &t1)
```

It is only needed until the statement ends, so several second buffers of a function can use the same memory **(later)**.

Its size is that of the piece or that of the target, whichever is smaller, because more could not be used anyway. If neither is known, as in `line = "a" + line` with a parameter `str line`, it is the error `C0602`, and a cast says the size: `"a" + (str[20])line`.

### A function that reads the target of its caller (new)

```c
str[10] name = "Ada";                       // global

str[20] greet() { return "I am " + name; }

name = greet();                             // the function reads what it overwrites
line = greet();                             // no problem at all
```

`greet` cannot know where its result goes. Today, it is always careful: with a second buffer inside of `greet`, also for `line`. That is wrong, because all calls pay for a rare one. **The caller knows the target, so the caller decides:** `greet` always writes directly. In `name = greet()`, the compiler sees that `greet` reads `name`. This is an unsure case, and the second buffer is made there or not, as `strbuffer` says.

### From the end to the beginning?

`line = "a" + line` would work without a second buffer, by moving the characters one place to the right, beginning with the last one. But this needs the length of everything in front. And it does not help for `wrap(line)`, which writes from the front while it reads: its `<` would destroy the second character of `line` before it was read. So it is only an idea for the optimizer.

## A second buffer from the library (later)

> Built since 2026-12-30, without `unsafe`: see [zc-strings](zc-strings.md#where-a-second-buffer-is).

With `#pragma strbuffer(library)`, the compiler uses two functions with fixed names:

```c
char* reserve_str(u8 size);         // a place for this many bytes
void release_str(char* place);      // it is not needed any more
```

- `reserve_str` is called before the piece is calculated, and `release_str` when the whole string has been written.
- They are released in reverse order. So the library can use a stack or a heap, whichever it wants.
- The library decides what happens if there is no space, for example an error message. The compiler trusts it.
- The size can be one that only the running program knows. So `line = "a" + line` with a parameter `str line` needs no cast there.

On the Z80, this is not faster than the stack: the place on the stack is reserved together with the other variables of the function, at no extra cost. It is useful for a limit that is checked, and as a step to a heap.

## How a value becomes a string

`{n}` with a `u16` is a call of `format_u16`, `{p}` with a `point` is one of `format_point`. The compiler takes the name from the type, and from the result type the longest length. A constant such as `{5}` needs no call: the compiler writes the digits itself.

`format_u16` finds each digit by subtracting a power of ten as often as possible: 12345 - 10000 works once, so the first digit is 1, and so on. Zeros in front are left out.

### Stars (new)

Whether a number fits is only known at the end. Today, the whole number goes to a second buffer first, and then either the number or stars are copied. This is not necessary: the function knows where it has started, so it can go back and write stars over the digits.

With `#pragma stroverflow(stars)`, the compiler calls another function where a number may not fit, `format_u16_stars` instead of `format_u16`. It exists once in the program, and only if it is used:

```asm
format_u16_stars:               ; HL = position, A = size, DE = number
        PUSH HL
        PUSH AF
        CALL format_u16         ; carry: something was cut off
        POP DE                  ; D = size
        POP BC                  ; BC = position
        RET NC                  ; it fits
        LD H,B
        LD L,C
.next:  DEC D                   ; the last byte is for the 0
        JR Z,.end
        LD (HL),'*'
        INC HL
        JR .next
.end:   LD A,1                  ; the buffer is full
        RET
```

Tried by hand in the emulator:

| | Today | New |
|---|---|---|
| bytes in the library | 28 | 25 |
| bytes in each such statement | 23 | 0 |
| second buffer | 6 bytes | none |
| T-states if the number fits | about 280 to 380 | 78 |

Where the compiler sees that the number always fits, it calls `format_u16` and nothing is lost.

The carry flag is an agreement inside of the library, the compiler knows nothing of it. `format_u16` sets it if at least one digit had no space, also if there was only space for the 0. If the number fits exactly, it is not set. `POP DE` and `POP BC` do not change the flags. Tested with 0, 9, 10, 99, 100, 999, 1000, 9999, 10000, 12345 and 65535 in buffers of 1 to 7 bytes: the characters, `HL`, `A`, and that nothing is written behind the buffer.

For your own types, the compiler calls the same function with and without the pragma. The helper `copy_or_stars` is a function with a string as its result. It gets the same place and size as your function, so it knows how much space there is.

### Width (later)

The number is written to the left first, and then moved. The length does not have to be known in advance. The trick is the size: for `{n,5}`, `format_u16` gets at most 6 bytes. Then what is left tells how many spaces are missing:

```text
{n,5} with n = 42, position 9000

format_u16 gets 6 bytes     '4' '2'  0   .   .   .     returns 9002, 4 bytes left
missing: 4 - 1 = 3          move 3 bytes by 3 places, the 0 first
                             .   .   .  '4' '2'  0
write 3 spaces              ' ' ' ' ' ' '4' '2'  0     the next piece begins at 9005
```

This is one function for all types, `align_str_right`, with 30 bytes. For `{n,5}` with n = 5, it takes about 300 T-states, and 57 if nothing is missing. A number that is too long for its width is cut off, or becomes stars, without any more code: it has got only 6 bytes. With `{n,-5}`, the spaces come behind the number, and nothing is moved.

### Format (later)

The letter becomes a part of the name, and the number becomes an argument: `{n:X4}` is `format_u16_X(n, 4)`, `{n:D5}` is `format_u16_D(n, 5)`. Your own types can have their own letters: `{time:T}` is `format_Time_T(time, 0)`.

## An example from beginning to end (new)

```c
void show(const str name, u16 points) {
    str[24] line = $"{name}: {points}";

    line = "> " + line;
    print_at(0, 0, line);
}
```

| The compiler asks | Answer |
|---|---|
| Where does `$"..."` go? | into `line`, 24 bytes |
| Which pieces? | `name`, `": "`, `points` |
| Does one of them read `line`? | certainly not: `line` is a local variable |
| Does `points` always fit? | not known, as `name` can have any length. So `C1012`, if it is on |
| Where does `"> " + line` go? | into `line` |
| Does a piece read `line`? | certainly, and it is not the first one. So a second buffer of 24 bytes, and `C1010` |

```text
t1, t2 = append_str(&line, 24, name)
t3, t4 = append_str(t1, t2, \&string.1)       ": "
call format_u16(t3, t4, points)

append_str(&t5, 24, &line)                 the second buffer
copy 2 bytes from \&string.2 to &line         "> "
append_str(&line + 2, 22, &t5)

call print_at(0, 0, &line)
```

Better, without a second buffer: `str[24] line = $"> {name}: {points}";`.

---

# Part 3: Later

## Printing without a buffer

*This is a plan with a tested prototype. Whether it is built in this way is decided when it is its turn.*

A text for the screen need not exist as a whole. It is enough if its pieces come one after the other. So a function can ask for them. For this, it gets a *callback*, a function that it calls to get piece 0, piece 1 and so on:

```c
function bool str_callback(u8 number, out const char* text);

void print(str_callback get_piece) {
    const char* text;

    for (u8 i = 0; get_piece(i, out text); i++) {
        write_text(text);
    }
}
```

The caller writes `print($"<{n} of {name}>")`. The compiler sees that a string is given where a function of this kind is expected, and makes the callback. It only says where each piece is, so nothing is copied, and no length is limited:

```text
get_piece(0)   ->  true,  text = address of "<"
get_piece(1)   ->  true,  text = address of "1234", which was just written
get_piece(2)   ->  true,  text = address of " of "
get_piece(3)   ->  true,  text = address of name
get_piece(4)   ->  true,  text = address of ">"
get_piece(5)   ->  false, there are no more
```

> **Note.** A simpler way would be to call `print` once for each piece. For `print` this works. But the function decides what to do with the string: `print_at(5, 0, $"{a}{b}")` would print both pieces at the same position, and a function that prints in the middle of the line has to know the whole length first. So the function needs to see the string as one thing.

**All values are calculated once, before the call**, from left to right. So `next()` in the string runs once, however often the function asks for its piece. Of a `const str`, only the address is kept: if somebody changes the characters during the call, the new ones are printed. The result of a function such as `str[10] wrap()` is written to a buffer of the caller before the call.

Only the number has to be written somewhere. It has a place of 6 bytes with the caller, which all numbers of the string share. So the address of a piece is valid until the callback is called again. The function counts and not the callback, so the callback needs no memory for that, and a function can go through a string twice, for example to print it in the middle of the line.

### How the callback finds the values

A function pointer is only an address. `print` calls it and knows nothing of `n` and `name`. So the compiler makes a struct among the local variables of the caller, and a function that uses it:

```c
struct hidden_values {
    u8[6] code;
    u16 n;                  // the values, calculated before the call
    const char* name;
    str[6] number;          // the place for the number as a string
}

bool produce(hidden_values* hidden, u8 number, out const char* text) {
    switch (number) {
        case 0: text = "<"; return true;
        case 1:
            hidden->number = format_u16(hidden->n);
            text = hidden->number;
            return true;
        case 2: text = " of "; return true;
        case 3: text = hidden->name; return true;
        case 4: text = ">"; return true;
        default: text = ""; return false;
    }
}
```

`produce` has one parameter more than `print` knows of. The 6 bytes at the beginning of the struct add it:

```asm
        LD HL,hidden        ; the parameter that print does not know
        JP produce
```

The callback that `print` gets is the address of these 6 bytes. Such a small piece of code that is made while the program runs is called a *trampoline*. GCC uses the same for functions inside of functions. It is only valid until the call ends. A platform that cannot run code from the stack would need another way for this, but nothing in the language would change.

### Constant strings share one producer

`print("hello")` is the most common call, and it should not become expensive. All constant strings share one small function, and each has a `CALL` to it in front:

```asm
hello:  CALL get_const_str_ptr
        DEFB "hello",0

get_const_str_ptr:
        POP HL              ; what stands behind the CALL: the string
get_str_ptr:                ; HL = string, A = number of the piece
        OR A
        LD A,1              ; true
        RET Z               ; piece 0 is the string
        DEC A               ; false
        RET                 ; there is no other piece
```

The callback follows the usual convention: the number of the piece arrives in `A`, the result `true` or `false` returns in `A`, and the address of the string in `HL`.

A `CALL` puts the address behind itself on the stack. Here, no code follows but the characters, so the return address *is* the address of the string. `POP HL` takes it away. So the `RET` at the end does not return to `hello`, but to the function that has called the callback. The price is 3 bytes for each string and 7 bytes for the function. A string in a variable uses the same function from `get_str_ptr` on: `LD HL,name` and `JP get_str_ptr`.

### What it costs

Written by hand and measured in the emulator, with a function that only counts the characters. The string is `$"<{n} of {name}>"` with n = 1234 and a name of 32 characters:

| Way | T-states | Memory | Characters that arrive |
|---|---|---|---|
| callback with `out const char*` | 39,500 | 6 bytes for the number | 42 |
| callback with `out str` and a buffer of 20 | 51,700 | 20 bytes | 29, the name is cut off |
| first the whole string in a buffer | 62,300 | 60 bytes | 42 |

For the constant `"hello"`, the callback costs 3300 T instead of 2500 T for the function that gets the address directly.

## Strings on a heap

**Only an idea. Nothing is decided in detail, and nothing will be built soon.** Nothing in Parts 1 and 2 needs it. It is described here so that the steps before do not stand in its way.

```c
str[] name = "Ada";             // without a size: as long as needed
name += " Lovelace";            // gets a larger block
```

| | `str[20] name` | `str[] name` |
|---|---|---|
| The variable is | the 20 bytes | an address, 2 bytes |
| Too long | cut off | gets a larger block from the heap |
| `name = other;` | copies the characters | copies them into a new block |
| At the end of the scope | nothing to do | the compiler gives the block back |

- **`str[]` is free:** today it is an error everywhere. `str name = "Ada";` could not be used, as it is a buffer of 4 bytes already.
- **One owner:** each block belongs to exactly one variable. So there is no garbage collector, and references are not counted.
- **It is compatible with `char*`,** as a `str[20]` is: it becomes a `char*`, `const char*` or `const str` by itself. The address leads directly to the first character, and there is a 0 at the end. If the heap needs a size for each block, it is *in front of* this address. So each routine that expects a string of C can use it.
- **What a `char*` cannot do:** it can change characters, but not make the string longer. And it leads nowhere after the next assignment to the string, because this may use another block.
- **Reading needs nothing new.** A function with a `const str` does not care where the string is.
- **No second buffer:** `name = "a" + wrap(name)` makes the new string in a new block, then gives the old one back. Nothing is read and written at the same time, and nothing is unsure.
- **From the library:** `reserve_str` and `release_str`, as for second buffers, and a third function that changes the size of a block. So a string can be written first, and then only what was used is kept.

Open: structs with such a field, because a copy would give one block two owners; arrays; what happens when the heap is full; and errors that leave several functions at once.

## Strings with more than 255 characters

255 is the limit of the Z80, not of the language: the type of the size comes from the platform. On the Z80, one byte is right for `str[20]`. If longer strings are wanted there, they will be strings on the heap.

---

# Where the ideas come from

| Language | The same | Different |
|---|---|---|
| Turbo Pascal, Delphi | `string[20]` with a fixed size; "open string" parameters with a hidden size | the length is in front, no 0 |
| Fortran | hidden length of an argument; the caller has the memory for a result; stars, if one wants them | strings are filled up with spaces |
| C# | the syntax of `$"..."`, which the compiler takes apart | the string is usually on the heap |
| Rust | writes the pieces into any target, without a heap | a string knows its length |
| GCC | trampolines for nested functions | |
| Destination-passing style (Shaikhha and others, 2017) | every function gets the memory for its result from the caller, and the caller knows the size before | arrays, and the size is exact. Here it is only the longest size, and the real length is known when the string is finished |
| COBOL, `STRING ... INTO` | pieces go into a fixed field, with a position that moves on | written by the programmer, not used for functions |
| Plan 9, `seprint` | each call returns the position of the 0, where the next one goes on | the end of the buffer travels, not the number of bytes left |
| Futhark | the parts of a joined array are built at their final place | large arrays, usually on a graphics card |
| Zig | a result is written directly into the variable on the left | no second buffer: reading the variable at the same time is an error of the programmer |

All of them are in the list of [sources](sources.md), with what was read and what is only known from a search.

Not chosen: a size in front of the characters, as in Pascal. Then an address in the middle of a string would not be a string any more, and no routine that expects C strings could use it.

# What changes with the next step

| | Today | Next |
|---|---|---|
| Order | all values are calculated first, then everything is written | each piece is calculated and written at its turn |
| A function that changes something, `$"a{next()}b"` | a second buffer | written directly |
| Unknown space, `line = "a" + wrap(name) + "c"` with a parameter `line` | a second buffer | a comparison |
| `return "I am " + name;` with a global `name` | a second buffer in each call | the caller decides |
| `names[i] = "a" + names[j]` | a second buffer | the same, or not with `unsafe` |
| `line = "a" + wrap(line)` | a second buffer, without a warning | a second buffer and `C1010` |
| `modify(line, line)` | no message | the warning `C1014` |
| Buffers without a name | until the function ends | until the statement ends. That several share their memory comes later, together with the places of all variables |
| Stars | a second buffer | the function goes back and writes them |
| Limit of 255 | fixed in the compiler | in the description of the platform |

**Decided by the owner:** the meaning of a string expression and its order; second buffers where they are certainly needed; the promise of the result type; stars for own types are their function's business; the warning for the same buffer twice; buffers without a name end with their statement; the names `strbuffer` and `stroverflow`.

**Proposed, to be confirmed:**

1. `strbuffer(stack)` is the default, so unsure cases are safe unless one asks for `unsafe`.
2. For a function that reads a global variable, the caller decides (`name = greet()`), and it counts as unsure.
3. The names `format_u16_stars` and `copy_or_stars`, and the warnings `C1013` and `C1014`.
4. For the step after the next: the width is the size of a field, so it is also a maximum.

**Being discussed: how far `unsafe` reaches.** As a word in the pragma, it counts for everything below it in the file, also for lines that somebody adds later. It would be more precise at a single statement. The ways to write this that are considered:

```c
[unsafe]                                    // 1. an attribute of the statement
names[i] = "a" + names[j];

unsafe { names[i] = "a" + names[j]; }       // 2. a block, as in C# and Rust

names[i] = "a" + (unsafe)names[j];          // 3. at the piece itself
```
