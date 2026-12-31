# Strings in ZC

The design of the type `str`. [zc-strings](../../zc-strings.md) explains it from the beginning, with examples, as it works since 2026-12-30 (D288); **where this one says something else, that one counts.** The detailed design with an analysis of the whole program is only a [proposal](../../zc-strings-proposal.md). Agreed with the owner on 2026-12-29 (D250 to D270). Steps 1 to 3 of the order below are built, and the first part of step 4. What is still open is at the end. Whether parts of it are new, compared with earlier work, is in [strings_paper](strings_paper.md).

## The idea

There is no heap, so **every text needs a place, and somebody has to provide it**. A function never does: it writes into a buffer of its caller.

A `str` is a text of C: characters, then a 0. `str[20]` is a buffer of 20 bytes, for 19 characters and the 0. Nothing is stored in front of it. So
each address inside of a text is a text, too, and a routine of a ROM can use it as it is.

A buffer does not show where it ends. The 0 marks the end of the *text*, and a new buffer has no 0 at all. So who writes gets the size as well, as a **hidden argument**.

## The types

| Written | Is | `sizeof` |
|---|---|---|
| `str[20] a;` | a buffer of 20 bytes | 20 |
| `str a = "hello";` | the same, the size comes from the start value | 6 |
| `str a = create_name();` | the same, from the result type `str[20]` | 20 |
| `str a = $"{n}";` | the same, calculated: the longest `u16` and the 0 | 6 |
| parameter `str a`, `out str a` | address and size of a buffer | the hidden size, known when the program runs |
| `const str a` | only the address of a text to read | an error, no size travels with it |

- A buffer has 1 to 255 bytes, so its size fits into one register.
- `a[0]` is a `char`, as with an array.
- A field of a struct can be a `str[20]`. It is copied together with the struct, all 20 bytes.
- `sizeof` of a parameter cannot stand where a constant is needed, such as the size of an array. `sizeof` of a parameter `u8[4] a` stays a constant (D249).
- As a parameter, `str[20] a` is an error that suggests `str a`. As a result, `str` without a size is an error: the caller has to know how much space to provide.

## Passing them

| Parameter | At the call | Travels | The old text |
|---|---|---|---|
| `const str a` | `show(name)`, `show("hello")` | address | is only read |
| `str a` | `add_ending(name)` | address, size | can be read and changed |
| `out str a` | `create_name(out name)` | address, size | does not matter |

The size is a normal byte directly behind its address, so the calling convention (D38) needs no new rule:

| Function | Registers |
|---|---|
| `show(const str a)` | `HL` |
| `add_ending(str a)` | `HL`, `A` |
| `join(out str target, const str a, const str b)` | `HL`, `A`, `DE`, `BC` |
| `split(const str text, out str a, out str b)` | `HL`, `DE`, `A`, `BC`, and the size of `b` on the stack |

- A result `str[20] describe(u16 n)` is called exactly like `void describe(out str result, u16 n)`. The 20 is only used where the call has no target: `show(describe(5))` gets a
  hidden place of 20 bytes in the frame of the caller. In `line = describe(5)`, the function writes directly into `line` and gets the size of `line`, or 20 if that is smaller.
- `const str get_name()` returns an address, which is right for a constant text.
- `out` alone (D125) passes a hidden place of one byte. Only the 0 fits. Built the same way for a call whose result nobody uses, `describe(5);`.
- Where the caller needs a hidden place because the target is also read (see below), that place has the size of the target, or that of the result type if it is smaller. So the text is cut off at the same character as without it.
- **The result type is a promise** (D271): from `str[10] wrap()` come at most 9 characters. So the smaller size travels, that of the place or 10. If both are known, the compiler chooses. For a parameter `str text`, the program compares: `text = wrap()`. In `return wrap();`, no comparison is needed if the own result type is not larger, because the own size has been limited already.
- `out str` is an exception from "`out` is always a value" (D124): a text does not fit into registers. An `out` parameter has to be set before the function returns, as always. Passing it on, as `out` or
  as a `char*`, counts as setting it.
- An `extern` function has no hidden arguments. It has `char*` and `u8`, each with its register, and one writes what one means:

```c
extern void read_line(char* buffer, u8 size);

void ask(out str answer) {
    read_line(answer, sizeof(answer));
}
```

## Conversions

| From | To | |
|---|---|---|
| `str` | `const str`, `char*`, `const char*` | silent |
| `const str` | `const char*` | silent |
| `"hello"` | `const str` | silent |
| `const char*` | `const str` | cast: the programmer promises a 0 |
| `char*` | `str` | cast with the size: `(str[20])p`. `(str)p` is an error |
| `char[8]` | `str`, `const str` | cast; the array may be full and have no 0 |

## Writing

`a = b` copies the characters, never the address. So do `return` and a start value.

**Too long:** if the size and the text are both known, it is an error when compiling. Otherwise the text is cut off without notice when the program runs. There is always a 0 at the end.

**`a + b`** is the same as `$"{a}{b}"`, and `a + b + c` is one text of three pieces, without results in between. **`a += b`** goes to the end of `a` and writes on from there.

A text is written piece by piece. Each piece gets the *position* and the *size*, the number of bytes from there, and returns both for the next one. For
`str[20] line = $"n = {n}!"` with n = 123:

| Step | Position | Size |
|---|---|---|
| start | `line` | 20 |
| `append_str("n = ")` | `line + 4` | 16 |
| the number | `line + 7` | 13 |
| `append_str("!")` | `line + 8` | 12 |

The size counts the 0, as everywhere, and each piece leaves one at its end. So nothing has to be done behind the last piece. If the size is 1, a piece writes only the 0. So a text that was cut off never goes on with a later piece. (The first plan was a *room* without the 0, and a last step that writes it.)

The functions are part of the library and have fixed names, as for the operators of structs (D128):

```c
char* append_str(char* position, u8 size, const str text, out u8 left);
char* append_char(char* position, u8 size, char character, out u8 left);
char* find_str_end(char* position, u8 size, out u8 left);
bool is_equal_str(const str left, const str right);
```

They are in `import <strings.zc>`. With the usual calling convention, position and size arrive in `HL` and `A` and come back in `HL` and `A`. So they go from one piece to the next without being moved.

## Comparing

`a == b` and `a != b` compare the characters, if both sides are texts: a `str`, a `const str` or a text in quotes. Between two `const char*`, `==` compares addresses, as in C.

## Reading and writing the same text

| Written | What happens |
|---|---|
| `a = $"{a}!"` | `a` is the first piece and not used again, so its text stays where it is, as in `a += "!"` |
| `a = $"{b}{a}"`, `a += a` | the text is put together in a second buffer first, then copied. A warning says so (D262) |
| `a = describe(a)`, `*p` as an argument while `a` is global | the same. Whether the two can meet is found out as for the warning C1009 |
| two parameters that are the same buffer | not noticed. The programmer has to know |
| a parameter and a local variable | never the same: the variable did not exist yet when the caller passed the address |
| `return "x" + b;` with a global `b` | written directly (D288). If the caller wants the result in `b`, the text is wrong; it is up to the programmer |
| a function that writes its result character by character and reads a global text meanwhile | not noticed |
| `a = b + 'x'`, where `b` leads into the middle of `a` | right, as copying goes from the front to the back. If `a` lies in the middle of `b`, it is wrong, but never longer than `a`. Not noticed |

The compiler looks for the place of the target in all pieces behind the first one, also inside of `{f(a)}`.

Returning the address of a text in the own frame, `const str f() { str a = "x"; return a; }`, is a **warning** where the compiler sees it. A pointer can always be wrong, so there is no more than that.

## Tried out

On 2026-12-29, these functions were written by hand in today's ZC, in the way in which the compiler would translate them, and ran on the Spectrum in the emulator. For example:

```c
// str[20] describe(u16 n) { return $"{n} points"; }
void describe(char* result, u8 result_size, u16 n) {
    u8 room;
    char* position = append_u16(result, result_size - 1, n, out room);

    position = append_str(position, room, " points", out room);
    *position = '\x00';
}
```

| Tried | Shown |
|---|---|
| `line = describe(65535)` into 20 bytes | `65535 points` |
| the same with 12345 into 8 bytes | `12345 p` |
| `join(out line, "left ", "right")`, registers `HL`, `A`, `DE`, `BC` | `left right` |
| `add_ending(line)` twice | `left right.tap.tap` |
| `show(describe(5))` with a hidden place | `5 points` |
| `split` with a size on the stack, into 20 and 8 bytes | `twelve chars`, `twelve ` |
| `is_equal_str` with the same and with a cut-off text | equal, different |
| `out` alone: a size of 1 | nothing |

A call such as `line = describe(65535)` is `LD HL,line`, `LD A,20`, `LD DE,65535`, `CALL describe`. In ZC, `append_str` has 161 bytes and `append_u16` 235, so both should be written in assembly for the Z80.

Noticed while writing it, not tried: `find_str_end` has to stop when the room is used up, which the version by hand does not do. Otherwise, a buffer without a 0 is read far beyond its end, and the room becomes wrong.

## Open

`*` marks the recommendation.

**Settled by the owner on 2026-12-29:** the last brackets are the length of the text, `str[4][20]`, and all texts of an array have the same one (S1, D257). `const str` is always an address (S2, D258). A number behind `+` is an error (S3, D259).
`str == char*` is an error (S4, D260). A `str` is checked like a value (S6, D261). A hidden place for the text of the target gives a warning (D262).

**Also settled:** a hidden place of unknown size is an error, and a cast such as `(str[20])(prefix + name)` makes a local variable without a name (S5, D263). A number that does not fit is cut off, with a pragma for stars (D277). The syntax of `$"..."` (D265):

| Written | Result for 42 |
|---|---|
| `{n}` | `42` |
| `{n,5}`, `{n,-5}` | right or left in 5 places |
| `{n:D5}` | `00042` |
| `{n:X4}` | `002A` |
| `{n,8:X4}` | both |
| `{{`, `}}` | `{` and `}` |

**S7. How a value becomes a text.** Settled for integers (D272) and built: a function with a fixed name, whose result type gives the maximum: `str[6] format_u16(u16 value)`, `str[14] format_point(in Point value)`.

- Each function with a result `str` also returns the place of its 0 in `HL` and the bytes that are left in `A`. So it can write directly into the text, and the next piece goes on there. `[naked]` functions have to do the same.
- Directly, each piece at its turn (D288). See `checker/strings/buffers.rs`.
- With `#pragma stroverflow(stars)` (D277), a value that may not fit goes to a hidden place of the size of its type, and `append_str_or_stars` copies it from there or writes stars.
- `line = change(line)` also copies only the text now, not the whole place.

**S9. How long is the text of a function?** Settled (D271): never longer than its result type says.

**S10. Formats for `f5` and hexadecimal numbers.** Settled (D273 to D275, D277): *the letter chooses the function, the number is an argument.*

| Written | Call |
|---|---|
| `{n}` | `format_u16(n)` |
| `{n:X4}` | `format_u16_X(n, 4)` |
| `{n:D5}` | `format_u16_D(n, 5)` |
| `{x:F2}` | `format_f5_F(x, 2)`, decimal, `3.14` |
| `{x:E3}` | `format_f5_E(x, 3)`, exponential, `3.142E+00` |
| `{time:T}` with an own struct | `format_Time_T(time, 0)`: own letters are possible |

- No format is read while the program runs, and only the functions that are used are in it. `f5` is a struct of a library (D129), so the compiler needs to know nothing about it.
- The width, `{x,8:F2}`, is the same work for all types: a step behind the call, `align_str_right`, moves the number to the right and puts spaces in front. The function knows nothing of it. Built.
- Without a format, `{x}` becomes exponential by itself if the number is very large or small. The exponent has two digits.
- Step 4 builds the rule with `D` and `X`. `F` and `E` come together with `f5`, as two functions in its library.

- **The width is also a maximum** (D292): `{n,3}` with 12345 is `123`, or `***` with the pragma. Columns never move, and the size of the text is known from the width alone. In C# it is `12345`: the width is only a minimum.
- **How many digits a number can have** is not known by the compiler. The result type of the function in the library says it: `str[5] format_u16_X(u16 value, u8 digits)`. Numbers have the same size on every platform, a `u16` always has 16 bits. **Addresses depend on the platform** (reminder of the owner): `{(u16)p:X4}` is only right where they have 16 bits. So such numbers belong into the library, never into the compiler.
- **More digits than the type of the result has space for** are an error when compiling (D293): `{score:D6}` for a `u16`. `0{score:D5}` gives the same.

- **Less space than the width, and only the running program knows it** (D295), as behind a `const str` or in a parameter `str text`: the field is handled as any other value. So `{n,5}` with 42 and only 3 characters left becomes three spaces, or `***` with the pragma. If the compiler knows it, it is an error (D294).

Not confirmed yet, `*` marks the recommendation:

- * An explicit `{x:F2}` keeps its form. A number with more than 10 digits in front of the point does not fit; only `{x}` changes to the exponential form. So `str[22]` is enough for up to 9 decimals: sign, 10 digits, point, 9 decimals and the 0.
- * Without a number behind the letter: `F` is `F2` and `E` is `E6`, as in C#; for all others, 0 arrives, which means as many as needed.

**S8. Printing without a buffer.** From an idea of the owner: a function takes a callback that gives the pieces.

```c
function bool str_callback(u8 number, out const char* text);

void print(str_callback get_piece) {
    const char* text;

    for (u8 i = 0; get_piece(i, out text); i++) {
        write_text(text);
    }
}
```

- **Trigger (agreed, D266):** a text (`$"..."`, `a + b`, a `str` or a constant) is the argument for a parameter whose type is a function pointer with exactly this signature. The name of the type does not matter.
- **One `print` for all texts (agreed, D267)**, not one for finished texts and one for pieces.
- **The callback (agreed, D268, D270)** gets the number of the piece, from 0, and returns false behind the last one. So it needs no memory of its own, and a function can go through a text as often as it wants.
- It returns the address of the piece, `out const char*`. With `out str` and a buffer, each piece would be copied, and a longer one cut off. A number is valid until the next call of the callback, because all numbers share one place.
- `const str text;` without a start value is an error (D269), so nobody could call a function with `out const str`. That is an error, too, and the message suggests `out const char*` (D270).

What the compiler passes:

| Text | Callback | Producer |
|---|---|---|
| a constant | `CALL get_const_str_ptr` in front of the characters, 3 bytes in the program | one for all constants, an idea of the owner |
| a finished `str` or `const str` | 6 bytes in the frame: `LD HL,text`, `JP get_str_ptr` | one for all; it is `get_const_str_ptr` without its first instruction |
| `$"..."` with values, `a + b` | 6 bytes in the frame: `LD HL,hidden`, `JP produce` | a hidden function for this text, `bool produce(hidden_values* hidden, u8 number, out const char* text)` with a `switch` |

```asm
get_const_str_ptr:
        POP HL              ; the text behind the CALL
get_str_ptr:                ; HL = text, A = number of the piece
        OR A
        LD A,1
        RET Z               ; piece 0: this is it
        DEC A
        RET                 ; there is no other one
```

The `hidden_values` struct is in the frame of the caller. It has the 6 bytes of code, the values from `{...}`, calculated once before the call, and space for the longest number. GCC does the same for nested functions and calls the code a *trampoline*. Everything else is normal ZC.
The callback is only valid until the call ends.

**Functions in the string** are called once, before the call (D296), and their results have places of their own in the block. **A string of known length** goes to a buffer if this needs less memory (D300).

Not chosen so far: a marked parameter and `foreach`, with a loop body that the producer calls; one call of the function for each piece (wrong for `print_at`); a counter in the hidden struct instead of the number (then a constant needs a struct in RAM, too).

Tried in today's ZC on the Spectrum, with the hidden parts written by hand, for all three rows of the table: printed, printed at a position, and centered by going through the text twice.

## Later: strings on a heap

Only a plan (2026-12-30), nothing is decided. The owner wants to add a heap in the long run; the steps before must not stand in its way.

- **Written** `str[] name;`, a string of any length. `str[]` is an error everywhere today, so it is free. `str name = "abc";` cannot be used for it: this is a buffer of 4 bytes.
- **Is** an address, 2 bytes, of a block on the heap. The empty text is the address of a constant 0 and has no block.
- **Has one owner**, the variable, as with a `str[20]`: assigning copies the characters. At the end of its scope, the compiler releases the block. So no garbage collector and no counting of references.
- **Compatible with `char*`** (owner): it becomes a `char*`, `const char*` or `const str` by itself, as a `str[20]` does. So the address leads to the first character, there is a 0 at the end, and what the heap needs to know about the block is in front of the address.
- **Reading** needs nothing new: a `const str` is an address. A parameter `str a` gets address and size and can change the text, but not make it longer.
- **Assigning** builds the new text in a new block, then releases the old one. So the target is never read and written at the same time, and there is no second buffer to copy back.
- **From the library:** `reserve_str` and `release_str`, as for second buffers (D281), and one more to change the size of a block: write first, then keep only what was used.
- **Open:** texts over 255 bytes, as sizes travel in one byte; copying structs with such a field; arrays of them; what happens when the heap is full; releasing after an error that leaves several functions at once.

## Order of work

1. The type: declaring, `sizeof`, conversions, `const str`, reading single characters. **Done**, see [zc_implementation](zc_implementation.md).
2. Hidden sizes: parameters, `out`, results, hidden places. **Done.** A normal function can only return what another one returns, until step 3 copies texts. In `a = f(a)` with a parameter `str a`, the hidden place has no known size; this waits for the same copy.
3. Assigning, `==`, `+=` and `+`, with the library. **Done**, also the hidden place for `a = f(a)` with a parameter `str a`, and the warning for returned addresses (`C1011`).
4. `$"..."`, in three parts:
   1. Texts, characters and whole numbers, own types with `format_point`, stars with a pragma. **Done.**
   2. Width and format: `{n,5}`, `{n:D5}`, `{n:X4}`. In four steps: reading them (**done**), the formats `D` and `X` (**done**), the width (**done**), and then stars, warnings and second buffers together with both (**done**).
   3. `print($"...")` with a callback for the pieces (S8). In four parts:
      1. Constants and finished strings, `show("hello")`, `show(name)`. **Done.**
      2. `$"..."` with strings, characters and numbers, also with formats: the block on the stack and the hidden function. **Done.**
      3. Everything else in `{}`: widths, structs, `bool`, functions (D296). Only what can change is copied. **Done.**
      4. `print` and `print_at` of the Spectrum take pieces; measuring; documentation. **Done.**
5. The debugger knows `str`, in two steps. **Both done:**
   1. Types of their own in the debug file, `string` and `string_address`. So the names are those of the source, `str[20]` and `const str`, and a parameter `str line` shows its characters and the size that travels with it, `str[15] line = "Rear admiral G"`. Before, it was only `char[] line = at 0x7FB2`. The size is a variable `line.size` in the debug file, which the debugger hides.
   2. Changing a whole string, `set planet "Moon"`, in the console and in VS Code. A string that is too long is an error and changes nothing (D302).

The grammar has the first step: `str` is the name of a type and can no longer be the name of a variable, and a cast can have a size, `(str[20])p`.
