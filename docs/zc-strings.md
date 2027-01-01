# Strings in ZC

The type `str` of the language ZC, and strings with values in them, such as `$"Score {n}"`. ZC runs on computers with little memory, such as the ZX Spectrum with 48 KB and a Z80 at 3.5 MHz.

- [Part 1](#part-1-for-the-programmer) is for people who write programs in ZC. It needs some knowledge of C.
- [Part 2](#part-2-what-the-compiler-does) shows what the compiler makes of it.

Everything here works, except for what is in [Not built yet](#not-built-yet). A larger design, with an analysis of the whole program, is in [zc-strings-proposal](zc-strings-proposal.md). It is kept for later and for a possible paper, and is **not** how the compiler works.

---

# Part 1: For the programmer

```c
import <strings.zc>;                    // for =, +, +=, == and $"..."

str[20] name = "Ada";                   // a buffer: 19 characters and the 0
name += " L.";                          // goes on behind the characters
u16 points = 120;
str line = $"{name} has {points}";      // the compiler finds the size, 30 bytes
if (name == "Ada L.") { ... }           // compares the characters
print_at(0, 0, $"Score {points}");      // no variable is needed
```

1. A `str[20]` is a **buffer in memory**, for 19 characters and a 0 at the end. It never grows, and nothing is allocated while the program runs.
2. What does not fit is **cut off**. No string operation writes outside of its buffer.
3. A `const str` is the **address** of a string that is somewhere else. It is only for reading.
4. `$"..."` is taken apart **when the program is compiled**. No format is read while it runs.

## A buffer or an address

```c
str[20] name = "Ada";        // 20 bytes. The characters are IN the variable
const str text = name;       // an address, 2 bytes. The characters are somewhere else
```

| Written | In C | What it is |
|---|---|---|
| `str[20] a;` | `char a[20];` | a buffer for 19 characters and the 0 |
| `str a = "hello";` | `char a[] = "hello";` | a buffer of 6 bytes; the size comes from the start value |
| `str[3][10] names;` | `char names[3][10];` | three buffers of 10 bytes. The last size is that of the string |
| `const str a` | `const char* a` | the address of a string to read |

- **`a = b`** with a `str` on the left copies the characters. With a `const str` on the left, it copies the address.
- **A buffer has 1 to 255 bytes.** `sizeof(a)` is this size, not the length of the string, which is not stored anywhere.
- **A `const char*`** becomes a string with a cast, `(const str)p`. You promise that there is a 0 at its end. `(str[20])p` says that there are 20 bytes to write to.
- **Single characters** are used as in an array, `name[0]`, see [below](#single-characters).

## Single characters

`line[i]` is one `char`, a number of one byte. **Nothing in the rest of this document about writing strings applies to it**, no matter what is on the right side:

```c
str[20] line = "Ada";

line[0] = 'E';                          // Eda
line[i] = line[j];                      // reads one byte, writes one byte
line[0] = find_last(line);              // a function that returns a char
```

The value is calculated first, is then in a register, and is stored. There is no second buffer, no copy of the string and no warning, also if `line` is on both sides.

The program does not check the index, and does not protect the 0: after `line[3] = '!'`, the string `Ada` has no end where it was.

## Values in strings

In `{}` can be any expression with a value of one of these types:

| Value | Becomes | Longest |
|---|---|---|
| `u8`, `i8` | a number | 3 and 4 characters |
| `u16`, `i16` | a number | 5 and 6 |
| `char` | the character | 1 |
| `str`, `const str`, `"..."` | its characters | the size without the 0; unknown for a `const str` |
| a struct `point` | what your function `format_point` makes of it | from its result type |

`{{` and `}}` are the characters `{` and `}`. A `bool` needs a decision: `{is_done ? "yes" : "no"}`.

```c
struct point { u8 x; u8 y; }

str[10] format_point(in point value) {
    return $"({value.x},{value.y})";    // at most (255,255)
}

str line = $"at {p}!";                  // at (12,134)!
```

`+` means the same: `a + b + c` is `$"{a}{b}{c}"`. But a number has to stand in `$"{}"`: `line + 5` is an error.

**A number that does not fit is cut off**, as everything else. `12345` can become `123`, which looks right and is wrong. So make the buffer large enough, or let the compiler find the size.

| Help | What it does |
|---|---|
| `#pragma warning(C1012, on)` | shows all places where a value may not fit |
| `#pragma stroverflow(stars)` | from here on, a number that does not fit becomes stars, `n = ***` |
| `#pragma stroverflow(truncate)` | from here on, it is cut off again. This is the default |

### Formats

A letter behind a `:` says how a number is written. The number behind it says how many digits there are **at least**; zeros fill the rest.

| Written | n = 42 | n = -42 | n = 4660 |
|---|---|---|---|
| `{n}` or `{n:D}` | `42` | `-42` | `4660` |
| `{n:D5}` | `00042` | `-00042` | `04660` |
| `{n:X}` | `2A` | `FFD6` | `1234` |
| `{n:X4}` | `002A` | `FFD6` | `1234` |
| `{n:X2}` | `2A` | `FFD6` | `1234` |

- **`X` is hexadecimal.** A negative number appears as its bits, so `FFD6` for an `i16` and `D6` for an `i8`.
- **The number is constant,** so the compiler checks it. `{n:D6}` for a `u16` is the error `C0602`, because it never has more than 5 digits. `0{n:D5}` gives six.
- **Only numbers and your own types have formats.** For a `char c`, write `{(u8)c:X2}`.
- **`{a ? b : c:X4}`** needs no brackets, unlike in C#.

**Your own letters:** `{t:T}` calls `format_time_T`. The number is an argument, or 0 if there is none.

```c
struct time { u8 hour; u8 minute; }

str[6] format_time_T(in time value, u8 digits) {
    return $"{value.hour:D2}:{value.minute:D2}";    // 09:05
}
```

### Width

A number behind a `,` says how many characters a value gets, **exactly**. Spaces fill the rest, so columns stand below each other.

| Written | Becomes | |
|---|---|---|
| `[{n,5}]` with n = 42 | `[   42]` | on the right side |
| `[{n,-5}]` | `[42   ]` | on the left side |
| `[{n,8:X4}]` | `[    002A]` | with a format. The width comes first |
| `[{name,6}]` with `"Ada"` | `[   Ada]` | strings and characters have a width, too |
| `[{n,3}]` with n = 12345 | `[123]` | too long, so it is cut off |
| the same after `#pragma stroverflow(stars)` | `[***]` | a number becomes stars, a string is still cut off |

- **The width is also the maximum,** unlike in C#, where `{n,3}` becomes `12345`. So the size of the string does not depend on the number.
- **It is a constant,** from 1 to 254, such as `{n,WIDTH}`.
- **`line = $"{line,8}"`** needs a [second buffer](#making-a-string-from-itself), because `line` is not written as it is.

**If there is too little space for the whole field,** it depends on who can know it:

```c
str[8] line = $"n = {n,5}";             // error C0602: this needs 10 bytes

const str name = "Grace";               // only the running program knows its length
str[11] line = $"{name}: {n,5}";        // 3 characters are left for "   42"
```

The second one is cut off as always, which leaves `Grace:    `, only spaces. With `#pragma stroverflow(stars)`, it is `Grace: ***`. The warning `C1012` finds such places.

**A string with a number in it** counts as a number. If `{$"{n}!",5}` or `{is_known ? $"{n}" : "?"}` does not fit, all of it becomes stars. The result of a function such as `wrap(name)` and a cast such as `(str[9])$"{n}"` are finished strings, and are cut off.

**A constant number,** such as `{12345}`, becomes stars, too. But `C1012` does not mention it.

## Strings and functions

A function never provides the memory for a string that its caller gets. The caller does.

| Written | The function |
|---|---|
| `void show(const str text)` | reads a string |
| `void shorten(str text)` | reads and changes your buffer |
| `void read_line(out str text)` | fills your buffer. What was in it does not matter |
| `str[12] describe(u8 age)` | makes a string of at most 11 characters, in a buffer of the caller |
| `const str find_name()` | tells you where a string is that exists already |

- **The size of the buffer travels with a `str`, without being visible.** So a parameter is written `str text`, without a size, accepts buffers of all sizes, and `sizeof(text)` is the size of the one that was passed.
- **The result is written directly where it is needed.** In `line = describe(36)`, that is `line`. In `$"<{describe(36)}>"`, it is the middle of the string that is being made.
- **An address of a buffer in the function itself** must not be returned, because the buffer is gone afterwards. The warning `C1011` shows it.

### Functions that ask for pieces

A function that prints or measures a string does not need it as a whole. It can take a function as its parameter, and ask it for one piece after the other:

```c
import <strings.zc>;                    // has: function bool str_callback(u8 number, out const char* text);

void show(str_callback get_piece) {
    const char* text;

    for (u8 i = 0; get_piece(i, out text); i++) {   // false: there are no more
        print((const str)text);
    }
}

show("hello");                          // the caller only writes the string
show(name);
show(wrap(name));
```

**`print` and `print_at` of the Spectrum are such functions,** so all of this works with them. They are in `<rom.zc>`. A function that gets a `str_callback` can also pass it on, as `print_centered` in [centered.zc](../examples/z80/spectrum/basic48/centered.zc): it measures the string, and then calls `print_at(row, column, get_piece)`.

**For a string that exists already, `print_str` is better:** `print_str("hello")`, `print_str(name)`. It takes a `const str`, so the compiler makes no callback: a program that prints one `"hello"` has 20 bytes instead of 51, and a function that prints its parameter `const str text` 23 instead of 58. For a string with values, use `print`: `print_str($"{n}!")` works, but always needs a buffer. In the same way, `print_at_str(row, column, "hello")` belongs to `print_at`. For a place without a string, there is `set_cursor(row, column)`.

A `const char*` is not a string for the compiler, as it can also lead to a single character. The cast `(const str)` says that there is a 0 at the end.

The compiler sees that a string is given where such a function is expected, and makes the function itself, a *callback*. A function can go through the string as often as it wants, for example to measure it first and then print it in the middle.

- **Only the types count,** not the name `str_callback` and not the name of the function. Your own type can have any name.
- **It ends with the call.** So a string can only be an argument here: `str_callback p = "hello";` is an error. Do not keep the callback, nor the address of a piece.
- **A string with values can come in one piece or in several.** The compiler decides, and the function sees no difference. For `show($"{name}: {n}")`, it either makes the whole string in a buffer before the call, or `show` asks for `name`, `": "` and the characters of `n` one after the other. Everything that is possible in `{}` can be a piece.

**A buffer or pieces?** The compiler takes what needs less memory, the bytes on the stack and those in the program together:

| | On the stack | In the program |
|---|---|---|
| Buffer | the whole string | little |
| Pieces | the values, and a place for the longest number | about 35 bytes more for each string, 45 for each value, and 25 for each piece that has to be made, such as a number |
| Pieces that are all constants or strings outside of functions | nothing | the same as a buffer |

- **Most strings with numbers go to a buffer,** such as `$"Score {n}"`.
- **Strings without a value always come in pieces,** such as `$"{name}: and then a long sentence"` with a `name` outside of functions. All its characters are somewhere in memory anyway, so nothing is needed on the stack. The same is true for long constants with few values.
- **If nobody knows the length, it is always pieces,** for example with a parameter `const str name`. The same is true for more than 254 characters. So there is no limit for the length.
- **To decide it yourself,** a cast makes a buffer: `show((str[40])$"...")`.

**When does each part of a string in pieces get its value?** All is calculated before the call, from left to right, so `{n}{n++}` shows the old number twice. What becomes a string by itself does so only when somebody asks for it:

| In `{}` | Kept until then | Bytes |
|---|---|---|
| `{n}`, `{is_on}`, `{c}`, also with a format or a width | the value | 1 or 2 |
| `{name}`, `{entry}`: a string or a struct in a variable | its address; nothing for a variable outside of functions | 2 or 0 |
| `{wrap(name)}`: a function that makes a string | all its characters, as it is called only once | the size of its result |

- **A string or struct that can change is copied,** and only this one. In `show($"{name}: {read_score()}")`, `read_score` could change `name`, and in `add_to(name, $"{name}!")`, the function writes to it. `n++` cannot change a string, so nothing is copied for it.
- **A copy needs a size.** With a parameter `str name`, nobody knows it, and this is the error `C0602`. A cast gives it one: `{(str[20])name}`. Or calculate the number before, `u16 score = read_score();`.
- **A `const str name` is only an address** and is never copied. You see the characters as they are when they are shown.
- **`format_u16`, `format_Entry` and the like run when somebody asks for the piece.** If the string is gone through twice, they run twice. They should only look at their value and change nothing.

In a buffer, everything is written before the call, so nothing of this matters.

## How a string is written

**The pieces are looked at from left to right. Each one gets its value and is written before the next one is looked at.**

```c
u8 turn = 1;
u8 step() { turn++; return turn; }

line = $"{turn}{step()}{turn}";         // 122
```

## Making a string from itself

What if the variable on the left is also on the right? There are two cases.

**Case 1: it is not there, or it is the very first piece.** The string is written directly into the variable. No other memory is needed.

```c
line = $"{n}: " + wrap(name);           // line is not on the right
line = line + '!';                      // line is there already. The program
line = $"{line}!";                      // goes on behind it, and these
line += '!';                            // three are the same
```

**Case 2: it is anywhere else on the right.** The whole string goes to a **second buffer** first, and is copied from there.

```c
line = name + line;
line = "a" + wrap(line);
line = $"{length(line)} letters";
line += line;
```

This is always right. But it needs memory and time, so there is the warning `C1010`. The buffer is as large as `line`, and on the stack if you do not say something else, see [below](#where-a-second-buffer-is). If you use another variable on the left, there is none: `other = "a" + wrap(line)`.

Both cases are only about a **whole string** on the left. For a [single character](#single-characters) such as `line[0] = line[1]`, there is never a second buffer.

**Several strings in one variable.** An array of strings or a struct can have more than one. Two of them are different strings, if one can see it in the line:

```c
str[3][10] names;                       // three strings, so names[0] is a string
struct person { str[8] first; str[8] last; }
person entry;

names[0] = "a" + names[1];              // case 1: two different strings
entry.first = "a" + entry.last;         // case 1
names[i] = "a" + names[j];              // case 2: i and j can be equal
```

### Where a second buffer is

```c
import <strings.zc>;
import <strbuffer.zc>;

#pragma strbuffer(library)              // from here on, to the end of the file
line = "a" + wrap(line);
#pragma strbuffer(stack)                // from here on, as usual
```

| | `stack` (default) | `library` |
|---|---|---|
| The memory | a part of the stack, which the second buffers of all statements in the function share | a block of 256 bytes that all functions share, only **while the string is written** |
| Three second buffers in one function, 20, 100 and 20 bytes | 107 bytes of stack | 10 bytes of stack |
| Time for each buffer | none | about 220 to 310 T-states |
| Code | none | about 40 bytes, once, and some for each buffer |
| A parameter `str text` as the target, `text = "[" + text + ']'` | error `C0602`, needs a cast | possible, as the size is only needed while the program runs |
| No space left | nobody notices | the program stops |

- **The size of the block** is `zcc -D STRBUFFER_SIZE=512`. It needs as much as all second buffers that exist *at the same time*. That is usually one: a second one only exists if a function that is called in the string needs one, too.
- **If there is no space**, the library decides what happens. With the original ROM of the Spectrum, the program ends with `4 Out of memory`. Without a platform, the machine restarts.
- **Your own memory:** instead of importing `<strbuffer.zc>`, write two functions. What was reserved last is always released first.

```c
char* reserve_str(u8 size) { ... }      // returns at least so many bytes, or does not return
void release_str(char* place) { ... }   // gets the address that reserve_str has returned
```

Both words are only about *second* buffers. A [buffer without a name](#buffers-without-a-name), as in `print($"n = {n}")`, is always on the stack.

### What you have to look after

> **The compiler only looks at the line itself. If the right side reads the variable in a way that you cannot see there, the string is wrong, and there is no warning.**

With `str[20] line = "Ada"`:

| | Should be | Is |
|---|---|---|
| `line = greet();` where `greet` returns `"I am " + line` | `I am Ada` | `I am I am I am I am` |
| `line = $"Letters: {count()}";` where `count` counts those in `line` | `Letters: 3` | `Letters: 9` |
| `line = "a" + (const str)p;` where `p` leads to `line` | `aAda` | `aaaaaaaaaaaaaaaaaaa` |
| `modify(line, line);` where `modify(str a, const str b)` does `a = "X" + b;` | `XAda` | `XXXXXXXXXXXXXXXXXXX` |

The program then reads what it has just written. It still writes nothing outside of `line`, and `line` still ends with a 0 when it is finished. But **while** it is written, the 0 can be missing, and a function that looks for it then may read on behind `line`.

So be careful with functions in a string that use global variables, or change something. **Make a copy first**, in one of two ways:

```c
str[20] copy = greet();                 // a variable of your own
line = copy;

line = (str[20])greet();                // the same, without a name
```

## Buffers without a name

In `print_at(0, 0, $"n = {n}!")`, there is no variable for the string, so the compiler makes a buffer, or gives it [in pieces](#functions-that-ask-for-pieces) if this needs less memory. There are three ways to write the same:

```c
str[10] line = $"n = {n}!";                 // 1. a buffer with a name
print_at(0, 0, line);

print_at(0, 0, (str[10])$"n = {n}!");       // 2. without a name, 10 bytes
print_at(0, 0, $"n = {n}!");                // 3. the compiler finds the size: 11
```

- **The third is usually the best.** It is the shortest, and everything fits.
- **The first** is for a string that is needed again, or changed later.
- **The second** is for a string whose length only the running program knows, such as `$"I am {name}"` with a `const str name`. `print_at` does not need it, because this comes in pieces. But for a parameter `const str`, the third is the error `C0602`.

**Such a buffer ends with its statement.** The next statement uses the same memory again, so ten lines with `print_at(..., $"...")` need no more of it than the longest one:

```c
print_at(0, 0, $"Score {points}");          // 12 bytes on the stack
print_at(1, 0, $"Lives {lives}");           // the same bytes again
if (wrap(name) == $"<{n}>") { ... }         // two at the same time, side by side
```

So **do not keep its address**. The warning `C1011` shows where a variable gets it:

```c
const str p = $"n = {n}";                   // C1011: p leads to memory that is used again
str line = $"n = {n}";                      // right: line has the characters itself
```

A function that gets the address as an argument can store it, too. The compiler does not notice that.

## Messages

| | |
|---|---|
| `C0601` | types that do not fit, such as `line + 5`; a value in `{}` without a function such as `format_point`; or a string where a function is expected that does not give pieces |
| `C0602` | a size is missing or impossible: a constant or a field with a width does not fit, a format wants too many digits, or the length is unknown. The message says how to write a cast |
| `C1010` | a second buffer is made |
| `C1011` | an address is kept longer than its buffer exists: a function returns the address of its own buffer, or a variable gets the address of a buffer without a name |
| `C1012` | a value may be cut off. Off by default |

All are explained in [zcc-messages](zcc-messages.md). A warning is switched off with `#pragma warning(C1010, off)`.

---

# Part 2: What the compiler does

`zcc FILE --show intermediate` shows the steps of a program as they are written here.

## The rule

`=`, `+`, `+=` and `$"..."` all become *a list of pieces* and *a target*. Constant pieces beside each other are joined, so `"a" + "b"` is one piece.

```text
if the target is named in a piece, other than as the very first piece of a `=`:
    make a second buffer
    write all pieces into it (for +=, the old string is the first piece)
    copy it to the target
else:
    write all pieces into the target
```

*Named* means that the variable stands in the source text of the piece, at any depth. The checker compares the way to both: the variable, then each field and index. If two fields or two constant indexes are different, the target is not named. This needs no knowledge about other functions.

This is only done if the target is a string. `line[i] = ...` has the type `char`, so it is an ordinary assignment of a number: `t = load u8 at ...`, `store u8 t at ...`.

A piece that is a cast such as `(str[20])(...)` is a buffer of its own. If it comes first, everything in it is finished before the target is touched, so it does not count.

A `return` writes into a buffer that only the caller knows, always directly. The caller decides about a second buffer.

| Part of the compiler, in `crates/zcc/src` | What it does |
|---|---|
| `checker/strings.rs` | the type `str`: sizes, casts, `const str` |
| `checker/strings/concatenation.rs` | `+`, `+=`, `==`, and the list of pieces |
| `checker/strings/interpolation.rs` | `$"..."`, which finds a function such as `format_u16` for each value |
| `checker/strings/buffers.rs` | the rule above |
| `lowering/strings.rs` | makes the steps below from the pieces, and reserves the second buffer |

## The agreement between two pieces

Each piece gets two values, and leaves two for the next one:

| | Z80 | |
|---|---|---|
| position | `HL` | where to write. When a piece has ended, its 0 is there |
| left | `A` | how many bytes there are from the position on, with the 0. Never less than 1 |

```text
str[8] line = $"Ada{c}{n}";     position         left
                                . . . . . . . .    8
"Ada"                           A d a . . . . .    5
c = '!'                         A d a ! 0 . . .    4
n = 12345                       A d a ! 1 2 3 0    1      the rest is cut off
```

So nothing is searched twice, and no piece has to know what comes before or after it. `HL` + `A` is always the first address behind the buffer. When 1 byte is left, a piece writes nothing more.

| Piece | Step |
|---|---|
| a constant at the beginning, that fits | the bytes are copied |
| another constant, a `str`, a `const str` | `append_str(position, size, text)` |
| a `char` | `append_char(position, size, character)` |
| a number | `format_u16` and its relatives; `{n:X4}` is `format_u16_X(position, size, n, 4)` |
| a function with the result `str[N]` | the function itself |
| a value with a width | the step of the value, then `align_str_right` or `align_str_left`, see [below](#a-width) |
| the target, as the first piece | `find_str_end(position, size)` |

Every function that writes a piece keeps to this, also your own `[naked]` ones. They are in `<strings.zc>`, once in assembly for the Z80 and once in ZC for all others.

## Where the buffers on the stack are

Each buffer that the compiler makes, a second one or one without a name, belongs to one statement. In the frame of the function, all statements begin at the same place. Within a statement, the buffers lie one below the other:

```text
show($"n = {n}");           t1, 8 bytes      top - 8
both($"{n}", $"{n}!");      t2, 4 bytes      top - 4
                            t3, 5 bytes      top - 9
```

So the frame has as much space as the largest statement needs, here 9 bytes. The condition of an `if` or a loop counts as a statement of its own: it has been decided when the statements inside begin. Variables with a name always keep their own place.

`lowering/calls.rs` writes down for each buffer which one was there before it in the same statement, and `target/z80/frame.rs` gives out the places.

## A function as a piece

`str[10] wrap(...)` promises at most 9 characters. So it gets the smaller number of the bytes that are left and 10:

| Bytes left | What the compiler does |
|---|---|
| known, `line = "a" + wrap(name)` | passes 10. What the function did not get is added to `left` afterwards |
| not known, `line = name + wrap(name)` | compares while the program runs |
| the function can never write more, such as `format_u16` | passes all that is left |

## A width

Nobody knows how long a number is before it is written. So it is written to the left side first, and then moved. For `{n,5}`, the number gets a place of its own with 6 bytes, and what it leaves tells how many spaces are missing:

```text
format_u16(position, 6, 42)       4 2 0 . . .     4 bytes are left, so 3 characters are missing
align_str_right(position, 4, 5)   . . . 4 2 0     the 3 bytes move, the last one first
                                  _ _ _ 4 2 0     3 spaces
```

`{n,-5}` only needs the spaces behind the number, `align_str_left(position, 4)`. A number that is too long has been cut off by its own function already, because there were only 6 bytes. A constant and a `char` get their spaces from the compiler.

Afterwards the next piece begins exactly 5 characters further, whatever the number is.

| Is there space for the whole field? | What the compiler does |
|---|---|
| certainly | writes it into the target, as above |
| certainly not | reports `C0602` |
| only the running program knows | makes the field in a buffer without a name, then `append_str`; with stars, `append_str_or_stars` |

## A callback for a string

`show` calls an address, and only passes the number of the piece. So at this address, there has to be code that knows which string is meant. There are these kinds:

| String | Code | Where |
|---|---|---|
| a constant | `CALL get_const_str_ptr`, then the characters | in the program, 3 bytes more than the string |
| one that is always at the same address | `LD HL,name` and `JP get_str_ptr` | in the program, 6 bytes, once for all calls with it |
| any other in one piece, also a buffer | the same | on the stack, 6 bytes, written before the call |
| one with values, in pieces | `LD HL,block` and `JP main.1.pieces` | on the stack, 6 bytes at the beginning of the block |
| one in pieces that needs no block | the function `main.1.pieces` itself | in the program |

```text
show("hello")

    show            LD A,0                     piece 0
                    CALL .jump_HL              to the address in HL, which is that of string_1
    string_1        CALL get_const_str_ptr     now the address behind it is on the stack ...
                    "hello", 0                 ... and that is the string
    get_const_str_ptr
                    POP HL                     so HL is the string, and the RET below goes to show
                    OR A
                    LD A,1                     true for piece 0
                    RET Z
                    DEC A                      false for all others
                    RET
```

For a variable outside of functions, the same without the `POP`: the 6 bytes load `HL` and jump.

```text
show(name);

    call show(&callback.1)

    callback_1      LD HL,name
                    JP get_str_ptr
```

If only the running program knows the address, the caller writes them for each call. For the Z80, a routine in the library does it, `store_str`, from the second callback in a program on:

```text
void greet(const str name) { show(name); }

    callback get_str_ptr(name, ...) at &t1     t1 are the 6 bytes
    call show(&t1)
```

`get_const_str_ptr` and `get_str_ptr` are in `<strings.zc>`. The version without assembly only has `get_str_ptr`, so constants need the 6 bytes there, too.

**A string with values** has two parts. In the *block*, the caller stores all that is not known when compiling. The *hidden function* is made by the compiler, one for each string. For `show($"{name}: {n}!")` in `print_line(const str name, u16 n)`:

```text
the block, 16 bytes on the stack            the hidden function print_line.1.pieces(block, number)

+0   LD HL,block                            switch number
     JP print_line.1.pieces                     0: return true, the address at block + 6
+6   the address of name                        1: return true, ": "
+8   n                                          2: format_u16(block + 10, 6, the number at block + 8)
+10  6 bytes for what is written                   return true, block + 10
                                                3: return true, "!"
                                                else: return false
```

- `LD HL,block` gives the hidden function the address of its block, in front of the number that `show` passes. So it is a normal function with two parameters.
- **All that is written shares one place:** numbers, structs, and strings with a width. It is as large as the longest of them, so all fit. It is valid until somebody asks for the next piece.
- **The hidden function is the usual translation of the pieces.** Only the values come from the block: `{n,5}` becomes `{*(u16*)(block + 8),5}`. So formats, widths and stars work in the same way as in a buffer.
- A character has a 0 behind it in the block, 2 bytes. Constants, and strings in variables outside of functions, have addresses that never change, so they need nothing there.

`zcc --show intermediate` shows both parts. In the debugger, the hidden function has the line of the string.

| Part of the compiler, in `crates/zcc/src` | What it does |
|---|---|
| `checker/strings/pieces.rs` | finds the parameters that want pieces, and copies what can change |
| `checker/strings/costs.rs` | counts what a buffer and what pieces need |
| `target/z80/costs.rs` | chooses between them |
| `lowering/strings.rs`, `translate_string_pieces` | chooses one of these kinds |
| `lowering/pieces.rs` | makes the block and the hidden function |
| `target/z80/generator.rs`, `write_callback` | writes the 6 bytes |

## Two examples

With `str[20] line` and `str[6] name`:

```text
line = "a" + wrap(name);

    store u8 97 at &line
    call wrap(&line + 1, 10, &name)
```

```text
line = "a" + wrap(line);

    store u8 97 at &t1                            t1 is the second buffer, 20 bytes
    -, t2 = call wrap(&t1 + 1, 10, &line)
    t3 = t2 + 9
    copy string of 20 bytes, t3 left, from &t1 to &line
```

The last step copies only the characters and the 0, not all 20 bytes.

The same after `#pragma strbuffer(library)`. The buffer is no variable any more, only its address is:

```text
line = "a" + wrap(line);

    t1 = call reserve_str(20)                     does not come back without space
    store u8 97 at t1
    t2 = t1 + 1
    -, t3 = call wrap(t2, 10, &line)
    t4 = t3 + 9
    copy string of 20 bytes, t4 left, from t1 to &line
    call release_str(t1)
```

In `library/z80/strbuffer.zc`, `strbuffer_top` is the address of the first free byte. `reserve_str` returns it and moves it up, `release_str` puts it back. So a buffer is never searched, and there can be no gaps.

## What it costs

Measured on the emulated Z80, with strings of 3 characters:

| | T-states |
|---|---|
| `line = "a" + wrap(name);` | 1004 |
| `line = "a" + wrap(line);` with the second buffer | 1499, from the library 1808 |
| `line = wrap(line);` with the second buffer | 1369, from the library 1588 |
| `line += '!';` | 461 |
| `line = $"{n}";` with n = 42 | 961 |
| `line = $"{n:D5}";` | 1280 |
| `line = $"{n:X4}";` | 881 |
| `line = $"{n,5}";` | 1376 |
| `line = $"{n,-5}";` | 1227 |
| `line = $"{n,8:X4}";` | 1367 |

For a function that asks for pieces, compared with the same work with a parameter `const char*`, with the string `hello`:

| | T-states | Stack |
|---|---|---|
| `take("hello");` with `const char*` | 1832 | 9 bytes |
| `show("hello");` with `str_callback` | 2574 | 19 bytes |
| `take(name);` | 1832 | 9 bytes |
| `show(name);` | 2835 | 27 bytes |

And `print` of the Spectrum, which prints with the ROM. The first four have no values. Before, `print` had a parameter `const char*` and was written in ZC; now it takes pieces and is written in assembly, 26 bytes:

| | Before: T-states | Stack | Now: T-states | Stack |
|---|---|---|---|---|
| `print("hello");` | 9993 | 37 | 8751 | 36 |
| `print(name);` | 9993 | 37 | 8737 | 36 |
| `print(wrap(name));` | 14774 | 47 | 13174 | 52 |
| `print_at(1, 2, "hello");` | 11245 | 45 | 9820 | 34 |

Since then, `print` leaves the characters to `print_str`. It has 21 bytes and `print_str` 7. With `hello`, this takes 6 T-states more than in the table and 2 bytes more of the stack. `print_str("hello")` itself takes 300 T-states less than `print("hello")` in the table. `print_at` sets the place with `set_cursor`, which takes 44 T-states more than in the table.

In the program, a string needs a few bytes more than before: a constant 3, and a `name` outside of functions 6, once for all calls with it. A `name` in the function needs 21 for each call, as its callback is written to the stack, and 17 once for the routine that does this.

With values, both ways with `print`. `name` and `entry` are outside of functions. The stack is the deepest point below the caller, and the program is the whole one:

| | Buffer: T-states | Stack | Program | Pieces: T-states | Stack | Program | Chosen |
|---|---|---|---|---|---|---|---|
| `$"{n}"` | 6682 | 38 | 522 | 7397 | 44 | 626 | buffer |
| `$"Score {n}"` | 16153 | 44 | 545 | 17030 | 44 | 648 | buffer |
| `$"{entry}"` | 10557 | 42 | 506 | 10971 | 59 | 562 | buffer |
| `$"{name}!"` | | | | 10641 | 22 | 493 | pieces |
| `$"{n} of {k} points"` | 30303 | 57 | 623 | 31557 | 46 | 781 | buffer |
| `$"{name}: {n} of {k} points today"` | 51436 | 76 | 680 | 52487 | 46 | 820 | buffer |
| `$"{name,-10}{n,6}{entry} {wrap(name)}"` | 51250 | 72 | 717 | 54359 | 95 | 949 | buffer |
| `$"{name}: this is a long text with a constant!!"` | | | | 69918 | 22 | 531 | pieces |
| `$"{name}: {n} points, this is a long text with a constant in it, two lines"` | 116823 | 115 | 659 | 114681 | 44 | 736 | buffer |
| `$"{n}{n}{n}{n}{n}{n}{n}{n}{n}{n}{n}"` | 63309 | 91 | 922 | 71555 | 64 | 1728 | buffer |

- **Pieces with values need more program:** 56 to 232 bytes for each string here, and over 800 for one with eleven numbers.
- **Pieces need less stack only for longer strings.** For a short one, it is about the same: the functions that make the characters run while `print` is active, so their stack comes on top of its own.
- **The next string uses the same stack again,** but each string has its own code in the program.

The rule is in `target/z80/costs.rs`, as another processor has other numbers. It estimates the program, mostly less than 20 bytes wrong.

## Not built yet

- **The warning `C1014`** if a call gets the same buffer twice and the function can change it, as in `modify(line, line)`. The plan for it is in the [proposal](zc-strings-proposal.md).

How to look at strings and change them in a running program is in [debugger](debugger.md#zc-programs).
