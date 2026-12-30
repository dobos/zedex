# Strings without a heap

How the language ZC handles text on a computer with 48 KB of memory, and why. The first half explains the idea and needs only some knowledge of C.
The second half shows what the compiler makes of `$"Score {n}"`.

**State, 2026-12-29:** the compiler knows the types `str` and `const str`, and passes `str` to functions and back, with the hidden size. It also copies, joins and compares them, with `=`, `+`, `+=` and `==`; for this, a program needs `import <strings.zc>;`. It puts values into texts, `$"n = {n}"`. Still missing are the width and format of a value, `{n,5}` and `{n:X4}`, and printing in pieces. The main parts of these were written by hand in the ZC of today, in the way the
compiler would translate it, and ran on an emulated ZX Spectrum. Decisions and open points are in [zc_strings](agent/plan/zc_strings.md).

## The problem

Most modern languages let us write this without a thought:

```c
print($"Score {n} of {name}");
```

They ask the *heap* for memory, build the text there, and a garbage collector or the end of a scope gives the memory back. On a machine with 48 KB and a processor with 3.5 MHz, that is too much: the heap itself needs code, it needs time, and
it gets holes.

C has no such comfort. There, one provides a buffer and calls `sprintf(buffer, "Score %d of %s", n, name)`. That has two weaknesses. The function reads `%d` and `%s` while the program runs, so the code for *every* format is in the program. And
nobody checks whether the buffer is large enough.

ZC is compiled on a PC, for the small machine. This is the special case that makes a third way possible: **the compiler can be large and clever, although the program must be small.** It can take a text apart, add up lengths and write helper functions.
None of this has to exist on the Spectrum. A compiler that ran on the small machine itself could hardly afford it, and a large machine does not need it, because it has a heap.

## Two different things: a box and an address

Everything below follows from one distinction. In C:

```c
char name[20] = "Ada";       // 20 bytes. The characters are IN the variable
const char* text = name;     // an address. The characters are somewhere else
```

```text
name    at 9000:  'A' 'd' 'a'  0   .   .   .  ...    20 bytes
text    at 9100:  9000                               2 bytes
```

`name` is a **box** with characters in it. `text` is a **note that says where to look**. In ZC, the box is a type of its own, `str`:

| ZC | In C | What it is |
|---|---|---|
| `str[20] name;` | `char name[20];` | a box for 19 characters and the 0 at the end |
| `const char* text;` | the same | the address of a text that is somewhere else, only for reading |

### What can change

```c
str[20] name = "Ada";
const char* text = "Hello ";

text = name;        // 1. fine: text now says "look at name"
text[0] = 'X';      // 2. error: through text, characters are only read
name[0] = 'I';      // 3. fine: name is our own box
```

After line 3, `text` shows `Ida`. It never had characters of its own, it looks at `name`. So `const` is a promise about *this way to the characters*, not about the characters themselves.

An assignment therefore does different things:

| | Does | Costs |
|---|---|---|
| `name = other;` with a box on the left | copies the characters into the box | time for each character |
| `text = other;` with an address on the left | copies the address | the same for each text, 2 bytes |

### `const str` is a word for the head of a function

A function rarely wants *a box of 20 bytes*. It wants to say what happens to a text: do I read yours, do I change it, do I give you one? `const str` belongs to these agreements between a function and its caller:

```c
void show(const str text);              // give me a text, I only read it
const str find_name();                  // you get a text, only for reading
```

In both cases, only an address travels, as with `const char*`. The word adds that it leads to a *text*, with a 0 at the end. So in `show`, `text == "Ada"` compares characters and not addresses, and a `const char*` needs a cast to be passed: with it, the programmer promises the 0.

**It is not a way to declare a variable without a value.** `const str text;` is an error. It is no box, because it has no size, and no start value from which the size could be taken. And there is nothing yet that could be constant. Who needs a variable that looks at one text after the
other takes `const char*`.

## The box has a size, and it travels

The 0 shows where the *text* ends, not where the *box* ends. A function that writes has to know the second. So for each box that is passed to be written, the compiler adds a hidden argument, its size:

```c
void add_ending(str name) {
    name += ".tap";
}

add_ending(file);       // file is a str[20]
```

```asm
        LD HL,file      ; where the box is
        LD A,20         ; how large it is
        CALL add_ending
```

`sizeof(name)` inside of the function is this hidden size, a `u8` that is only known while the program runs. So it can be passed on to a routine that wants both, such as one of a ROM. With a `const str`, nothing is written, so no size travels: only `HL`.

If a text does not fit, it is cut off, and there is still a 0 at the end. If the compiler already sees that it does not fit, it is an error.

Not chosen: a size in front of the characters, as in Pascal. Then an address in the middle of a text would not be a text any more, and no routine that expects C strings could use it.

## `out str` and `out const char*`

**The important word is `out`.** It means: this function has to deliver a value. The type behind it only says *what* it has to deliver:

| Read it as | The function has to deliver |
|---|---|
| `out u8 key` | a number |
| `out str name` | characters, into the box that I give you |
| `out const char* name` | an address: tell me where the text is |

One can remember it by the question whether anything has to be *filled*. A box can be filled. A constant text cannot: it exists already, so all that can be delivered is the place where it is.

```c
void make_name(out str name);           // fill my box
void find_name(out const char* name);   // tell me where it is
```

There is no `out const str`. The caller would need a variable of this type without a value, and there is none.

### `out str`: fill my box

```c
void make_name(out str name) {
    name = "Ada";
}

str[20] mine;
make_name(out mine);
```

```text
before   mine   at 9000:   .   .   .   .   .  ...
call     HL = 9000, A = 20
after    mine   at 9000:  'A' 'd' 'a'  0   .  ...      the characters were copied
```

The caller owns the text now. It can change it, and it stays as long as `mine`. In return, the caller needs 20 bytes, each character is copied, and a long text is cut off at 19.

### `out const char*`: tell me where it is

```c
void find_name(out const char* name) {
    name = "Ada";
}

const char* theirs;
find_name(out theirs);
```

```text
         "Ada"  at 8123:  'A' 'd' 'a'  0               it is in the program and stays there
call     no argument
after    HL = 8123, so theirs = 8123                   only the address came back
```

The caller has a `const char*`, 2 bytes for the address. Nothing is copied and nothing is cut off, whether the text has 3 characters or 3000. In return, the caller may only read, and the text lives only as long as its owner lets it.

In C, the two would be `void make_name(char* name, unsigned char size)` and `void find_name(const char** name)`. ZC needs no address of an address, because the result comes back in a register.

### Which one?

| Question | `out str` | `out const char*` |
|---|---|---|
| Does the text exist already? | not needed | it must |
| Who has the memory? | the caller | somebody else |
| Can it be cut off? | yes | no |
| May the caller change it? | yes | no |
| How long is it valid? | as long as the box | as long as its owner keeps it |

One mistake is only possible with the second: giving the address of a box of the function itself, which is gone when the function returns. The compiler warns where it can see this. But an address can always be wrong, and that is the business of the programmer.

A returned value has the same two forms. `str[20] make_name()` fills a box of the caller, and `const str find_name()` returns an address.

Which box does `str[20] make_name()` fill? The one that waits for the text:

| Call | Box | Size that travels |
|---|---|---|
| `line = make_name();` | `line` itself, nothing is copied | that of `line`, or 20 if that is smaller |
| `return make_name();` | the box that this function got from its own caller | the one that it got, or 20 |
| `show(make_name());` | a hidden one | 20, from the result type |
| `make_name();` | a hidden one with 1 byte, for the 0 | 1 |
| `line = change(line);` | a hidden one, then it is copied, with a warning | that of `line` or of the result type |

In the last case, the function would destroy the text that it is still reading.

The result type is a promise: `str[20] make_name()` never gives more than 19 characters, also if the box is larger. So the text is the same wherever it goes.

## Copying, joining, comparing

```c
import <strings.zc>;

str[20] line = first + " " + last;      // one text of three pieces
line += '!';                            // goes on behind the text
if (line == "Ada Lovelace!") { ... }    // compares the characters
```

`a + b + c` is not two sums but one text, so nothing in between needs a box. The pieces are texts and single characters. A number has to become a text first: `line + 5` is an error, `$"{line}{5}"` is right.

| Written | What the program does |
|---|---|
| `line = "abc";` | copies 4 bytes, the length is known |
| `line = name;` | copies up to the 0, or until `line` is full |
| `line = line + name;`, `line += name;` | looks for the end of `line` and goes on there |
| `line = make() + '!';` | `make` fills a hidden box, which is then copied |

All pieces are calculated first, from left to right. Then their characters are copied.

**The text has to go somewhere.** In `line = a + b`, that is `line`. In `show(a + b)`, the compiler needs a hidden box, and has to know how large. For two `str[20]`, 19 + 19 characters and the 0 are 39 bytes. For a `const str`, only the running program knows the length, so one has to say it: `show((str[30])(prefix + name))`.
Such a cast copies the text into a box without a name, which stays until the function has ended.

**A text made from itself:** in `line = name + line`, the first piece would destroy `line` before it is read. The compiler sees that, uses a hidden box, and warns, because this costs memory. Only the text is copied back, not the whole box.

## Putting a text together in a box

```c
str[20] line = $"n = {n}!";
```

The compiler takes this apart when it compiles. `"n = "`, the number, `"!"`: three *pieces*. The program only contains one call for each. No format is read while it runs, and only the functions that are used are in the program.

Each piece gets the place where it begins and the room that is left. It returns both for the next one. With n = 123:

| Piece | Begins at | Bytes left, with the 0 |
|---|---|---|
| `"n = "` | `line` | 20 |
| `n` | `line + 4` | 16 |
| `"!"` | `line + 7` | 13 |
| finished | `line + 8` | 12 |

A value has a step of its own. How does the compiler make a text of it? It looks for a function whose name fits the type:

```c
str[6] format_u16(u16 value)            // in <strings.zc>

str[14] format_Point(in Point value) {  // your own
    return $"({value.x},{value.y})";
}
```

So `{n}` calls `format_u16`, which writes into a small hidden box of 6 bytes. From there, the characters go to `line + 4`. With `format_Point`, `$"at {p}"` works for your own struct, too. A constant such as `{5}` needs none of this: the compiler writes the digits itself.

Place and room are in `HL` and `A` before each call, and again after it. So they usually need not be moved.

**The size is known before the program runs.** A `u16` has at most 5 digits, so `str line = $"n = {n}!";` can leave out the 20: 4 + 5 + 1 characters and the 0 are 11 bytes. Only a `const str` or a `str` parameter in the text has an unknown length. Then somebody has to write a size.

**Numbers are never cut off.** `12345` cut to `123` would look right and be wrong. Instead, the rest of the box is filled with stars, `<***`, as Fortran does it. That is why a number first goes to a hidden box: only the whole number shows whether it fits.

**Reading and writing the same box:** in `a = $"x{a}"`, the first piece would destroy `a` before it is read. The compiler sees that, uses a second box, and warns, because this costs memory. `a = $"{a}x"` is no problem: `a` stays where it is, and the rest follows.

## Printing without a box

A text for the screen or for a file need not exist as a whole. It is enough if its pieces come one after the other. So a function can ask for them. For this, it gets a *callback*, a function that it calls to get piece 0, piece 1 and so on:

```c
function bool Piece(u8 number, out const char* text);

void print(Piece get_piece) {
    const char* text;

    for (u8 i = 0; get_piece(i, out text); i++) {
        write_text(text);
    }
}
```

The caller sees nothing of this and writes `print($"<{n} of {name}>")`. The compiler sees that a text is given where a function of this kind is expected, and makes the callback.

This is where the difference between the two kinds of `out` counts. The pieces exist already: `"<"` is in the program, and `name` is somewhere in memory. So the callback only has to say where:

```text
get_piece(0)   ->  true,  text = address of "<"
get_piece(1)   ->  true,  text = address of "1234", which was just written
get_piece(2)   ->  true,  text = address of " of "
get_piece(3)   ->  true,  text = address of name
get_piece(4)   ->  true,  text = address of ">"
get_piece(5)   ->  false, there are no more
```

The variable `text` is a `const char*`, because it looks at five different places, one after the other. With `out str`, `print` would need a box, each piece would be copied into it, and a name longer than the box would be cut off.

Only the number has to be written somewhere. It has a place of 6 bytes with the caller, which all numbers of the text share. So the address of a piece is valid until the callback is called again.

### Why the function counts

The callback could remember by itself where it was. But then it needs memory that can change, even for a constant text. If the function counts, the callback remembers nothing. So a constant text can stay in a ROM, and a function can go through a text twice, for example to count
the characters first and then print them in the middle of the line.

### How the callback finds the values

A function pointer is only an address. `print` calls it and knows nothing of `n` and `name`. How does the callback find them? The compiler makes two things:

```c
struct Hidden {             // among the local variables of the caller
    u8[6] code;
    u16 n;                  // the values, calculated before the call
    const char* name;
    str[6] number;          // the place for the number as a text
}

bool produce(Hidden* hidden, u8 number, out const char* text) {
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

`produce` has one parameter more than `print` knows of: the address of the struct. The missing link are the 6 bytes at the beginning of the struct. The caller writes two instructions there:

```asm
        LD HL,hidden        ; the parameter that print does not know
        JP produce
```

The callback that `print` gets is the address of these 6 bytes. It calls them like any function. They add the parameter and jump on. Such a small piece of code that is made while the program runs is called a *trampoline*. GCC uses the same for functions inside of functions.

This is a *closure*, a function that brings its values with it. In other languages, closures are usually on the heap, because they can live longer than the function that made them. This one lives only during the call, so the stack is enough. Keeping the callback for later is a mistake.

### Constant texts share one producer

`print("hello")` is the most common call, and it should not become expensive. It has only one piece, and nothing in it can change. So all constant texts share one small function, and each has a `CALL` to it in front:

```asm
hello:  CALL produce_constant
        DEFB "hello",0

produce_constant:
        POP HL              ; what stands behind the CALL: the text
produce_text:               ; HL = text, A = number of the piece
        OR A
        LD A,1              ; true
        RET Z               ; piece 0 is the text
        DEC A               ; false
        RET                 ; there is no other piece
```

A `CALL` puts the address behind itself on the stack, so that the function can return there. Here, no code follows but the text. So the return address *is* the address of the text, and `POP HL` gets it. The call itself is `LD HL,hello` and `CALL print`, as it would be without any of this. The price is 3 bytes for each text
and 7 bytes for the function.

A finished text in a variable uses the same function from `produce_text` on: `LD HL,name` and `JP produce_text`, again 6 bytes with the caller.

## What it costs

Measured in the emulator with a function that only counts the characters, so without the time for drawing them. The text is `$"<{n} of {name}>"` with n = 1234 and a name of 32 characters, 42 characters together. The compiler does not optimize yet, so only the comparison matters.

| Way | T-states | Memory for the text | Characters that arrive |
|---|---|---|---|
| callback with `out const char*` | 39,500 | 6 bytes for the number | 42 |
| callback with `out str` and a box of 20 | 51,700 | 20 bytes | 29, the name is cut off |
| first the whole text in a box | 62,300 | 60 bytes | 42 |

For the constant text `"hello"`, the callback costs 3300 T instead of 2500 T for the function that gets the text directly. The difference, 800 T, is about half the time in which the ROM prints a single character.

## Where the ideas come from

| Language | The same | Different |
|---|---|---|
| Turbo Pascal, Delphi | `string[20]` with a fixed size; "open string" parameters with a hidden size | the length is in front, no 0 |
| Fortran | hidden length of an argument; the caller has the memory for a result; stars | texts are filled up with spaces |
| C# | the syntax of `$"..."`, which the compiler takes apart | the text is usually on the heap |
| Rust | writes the pieces into any target, without a heap | a text knows its length |
| GCC | trampolines for nested functions | |

We know of no other language with just this combination, but have not searched for one systematically.

## In short

| Written | Means | Travels as |
|---|---|---|
| `str[20] a` | a box of 20 bytes | |
| parameter `str a` | your box, to read and change | address and size |
| parameter `out str a` | your box, to fill | address and size |
| parameter `const str a` | a text to read | address |
| parameter `out const char* a` | **out**: has to deliver an address, so tells you where a text is | comes back as an address |
| result `str[20]` | fills a box of the caller | address and size of the box |
| result `const str` | says where a text is | comes back as an address |
