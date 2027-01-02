# Grammar of ZC

The syntax of the language in one place, for reference. Which program *makes sense*, such as that types fit, is not part of it. The reasons for all
rules are in [zc_design](agent/plan/zc_design.md).

| Part | State |
|---|---|
| All rules below | `zcc` knows them; a test compares its parser with this text |
| Which names exist, whether types fit | not part of the grammar, checked later |

## How to read it

| Notation | Meaning |
|---|---|
| `name = ... ;` | a rule |
| `"if"` | exactly this word or sign |
| `A \| B` | A or B |
| `[ A ]` | A or nothing |
| `{ A }` | A any number of times, also none |
| `{# A }` | the same, and lines with `#` can stand in front of each A and behind the last one |
| `NAME` | a token of the lexer, in capitals, see below |

`multiplication = unary { "*" unary } ;` means: a value, and then as often as wanted a `*` and another value.

## Tokens

| Token | Examples | Rule |
|---|---|---|
| `NAME` | `ball`, `_x1` | letters, digits, `_`, not a digit in front. Upper and lower case differ |
| `NUMBER` | `25`, `0xFF`, `0b1010` | `010` is an error, because it means 8 in C |
| `FRACTION` | `1.5`, `1.5e-3`, `1e6` | digits on both sides of the point |
| `CHARACTER` | `'A'`, `'\n'` | exactly one |
| `STRING` | `"Hello\n"` | ends in its line. `\n`, `\"`, `\'`, `\\` and `\x41` are possible. A 0 is added at the end |
| `STRING` | `$"Hello"` | the same, but `{{` and `}}` stand for `{` and `}` |
| `STRING_START` | `$"n = {` | the start of a string with values |
| `STRING_MIDDLE` | `}, m = {` | what stands between two of its values |
| `STRING_END` | `}!"` | what stands behind the last one. The whole string ends in its line |
| `FORMAT` | `X4`, `T` | only behind a `:` in a string: one letter, and a number up to 255 if it needs one. Upper and lower case differ |
| `LIBRARY_PATH` | `<rom/text.zc>` | only behind `import` |
| `ASSEMBLY` | `{ LD A,5 }` | only behind `asm`; the inside is for `zasm` |
| `CONSTANT` | `SIZE` | a `NAME` that is a number, from `#define` or `-D` |
| `WARNING` | `C1001` | the number of a warning |
| `LEVEL` | `off` | `error`, `on`, `off` or `default` |
| `LINE_END` | | the end of a line with `#`. With a `\` in front of it, the line goes on in the next one |

Between tokens, there can be spaces, line ends, `// comments` to the end of the line and `/* comments */`.

## Expressions

The weakest operators come first: `a || b && c` is `a || (b && c)`. The order is that of C.

```ebnf
value          = list | expression ;
list           = "{" [ value { "," value } [ "," ] ] "}" ;

expression     = assignment | conditional ;
assignment     = unary ( "=" | "+=" | "-=" | "*=" | "/=" | "%="
                       | "<<=" | ">>=" | "&=" | "|=" | "^=" ) value ;
conditional    = logical_or [ "?" expression ":" expression ] ;
logical_or     = logical_and { "||" logical_and } ;
logical_and    = bit_or { "&&" bit_or } ;
bit_or         = exclusive_or { "|" exclusive_or } ;
exclusive_or   = bit_and { "^" bit_and } ;
bit_and        = equality { "&" equality } ;
equality       = comparison { ( "==" | "!=" ) comparison } ;
comparison     = shift { ( "<" | "<=" | ">" | ">=" ) shift } ;
shift          = sum { ( "<<" | ">>" ) sum } ;
sum            = multiplication { ( "+" | "-" ) multiplication } ;
multiplication = unary { ( "*" | "/" | "%" ) unary } ;

unary          = ( "-" | "~" | "!" | "*" | "&" | "++" | "--" ) unary
               | "(" cast_type ")" unary
               | postfix ;
postfix        = primary { "[" expression "]"
                         | "." NAME
                         | "->" NAME
                         | arguments
                         | "++" | "--" } ;
arguments      = "(" [ argument { "," argument } ] ")" ;
argument       = value
               | "out" [ unary ] ;
primary        = NUMBER | FRACTION | CHARACTER | STRING | interpolated_string | "true" | "false"
               | NAME
               | "(" expression ")"
               | "sizeof" "(" ( type | expression ) ")" ;
interpolated_string
               = STRING_START string_value { STRING_MIDDLE string_value } STRING_END ;
string_value   = expression [ "," expression ] [ ":" FORMAT ] ;
```

- **`(name)`** can be a cast or a value in brackets. It is a cast if a name, a number, a character, a string, `true`, `false`, `sizeof`, `(`, `!` or `~` follows, as in
  C#. So `(f5)-x` subtracts, and `(f5)(-x)` is a cast. `(name)(x)` is always a cast, never a call: a function is called without brackets around its name.
- **Order:** everything is calculated from left to right, as in C#. In `i + i++`, the first `i` is the old value. In C, that is not defined.
- `a = b = c` is `a = (b = c)`. The value of an assignment is what was stored, after it was fitted to the type of the target.
- `x++` has the old value of `x`, `++x` the new one. `*p++` is `*(p++)`: it reads what is at the address, and moves the pointer.
- `$"n = {n}!"` is a string with values, as in C#. Each value is a whole `expression`, which can also have a string in it: `$"{(is_on ? "on" : "off")}"`. `{{` and `}}` stand for braces.
- `{n,8:X4}` has a *width*, 8, and a *format*, `X4`. The width is a constant, negative for the left side. A `:` always belongs to the `?` in front of it, so `{a ? b : c:X4}` needs no brackets, unlike in C#. The letter is a part of the name of a function, see [zc-strings](zc-strings.md#formats). The width is also the maximum, see [there](zc-strings.md#width).
- `out key` stores a result in a variable that exists already, `out` alone drops it. A call cannot declare a variable, unlike in C#.
- `a + b = c` is an error: only a `unary` can stand in front of `=`.

## Types

```ebnf
type           = [ "const" ] type_name { "*" [ "const" ] | "[" [ expression ] "]" } ;
cast_type      = [ "const" ] type_name { "*" } | "str" "[" expression "]" ;
type_name      = "void" | "bool" | "char" | "str" | "u8" | "i8" | "u16" | "i16" | NAME ;
```

- The type is read from left to right: `u8*[4]` are four pointers, `u8[4]*` is a pointer to four bytes.
- `str[20]` is a buffer for a string with 19 characters and a 0, `str[4][20]` are four of them: the last size is that of the string. `str a = "hello"` takes its size from the string, 6. `const str` is no buffer, but the address of a string, so `const str[12]` are twelve addresses. See [zc-strings](zc-strings.md).
- `(str[20])p` says that a buffer of 20 bytes is at the address `p`.
- `u32`, `i32` and `f4` are reserved for later. They are neither types nor possible names.
- `u8[2][3]` are two arrays of three bytes, and `table[1][2]` has its indexes in the same order.
- `u8[]` without a size is only possible for a variable whose start value gives it, `const u8[] LIST = { 1, 2 };`, for an `extern` variable, and for a parameter with `[atreturnaddress]` (D248). This is checked later.

## Files and declarations

```ebnf
file           = {# import } [ "use" "section" NAME ";" ] {# declaration } ;
import         = "import" ( STRING | LIBRARY_PATH ) ";" ;
declaration    = enumeration | alias
               | { attributes } ( section | structure | function_type | function | name_override | variable ) ;

section        = [ "override" ] [ "extern" ] "section" NAME ";" ;
enumeration    = "enum" "{" {# enum_value "," } enum_value [ "," {# enum_value "," } ] "}" ;
enum_value     = NAME [ "=" expression ] ;
alias          = "typedef" type NAME ";" ;
structure      = "struct" NAME "{" {# type NAME { "," NAME } ";" } "}" ;
variable       = [ "extern" ] type variable_name { "," variable_name } ";" ;
variable_name  = NAME [ "=" value ] ;

function       = [ "override" ] ( "extern" function_head ";" | [ "naked" ] [ "inline" ] function_head block ) ;
function_head  = type NAME "(" [ parameter { "," parameter } ] ")" ;
parameter      = { attributes } [ "in" | "out" ] type NAME ;

name_override  = "override" NAME ";" ;

function_type  = "function" type NAME
                 "(" [ type_parameter { "," type_parameter } ] ")" ";" ;
type_parameter = { attributes } [ "in" | "out" ] type [ NAME ] ;

attributes     = "[" attribute { "," attribute } "]" ;
attribute      = [ "!" ] ( NAME | "section" | "default" ) [ "(" expression { "," expression } ")" ] ;
```

- No `;` stands behind the `}` of `struct` and `enum`.
- Attributes are words, not keywords: `[at(0x1601), register(HL)]`. Which ones exist, and where, is checked later.
- An `extern` function has no block, because it exists already. No other function can be declared without one: the order of declarations does not matter.
- `override` in front of a function means that it counts instead of the other one with the same name, usually one of a library (D290). The order of `override`, `extern`, `naked` and `inline` does not matter, as in C#.
- `naked`: the function has nothing but `asm` blocks, and `zcc` adds nothing, not even a `RET`. All its parameters have a `[register]`.
- `inline`: `zcc` may insert the code instead of calling it. So the address of the function can never be used, with or without `naked`: it can only be called by its name, and not from `asm`. Today, `zcc` inserts only `naked inline` functions.
- A `name_override` such as `[section(FAST)] override print_at;` gives other attributes to a function or variable that is declared somewhere else. Everything else about it stays.
- A section is declared with its attributes: `[at(0x8000), size(0x4000), default] section PROGRAM;`. `[size(0x2000)] override section PROGRAM;` changes those that are named there. The others stay.
- `[at(0x5C00), size(0x0100)] extern section RAM;` is a section that is not stored (D346). Only variables can be in it. They get their addresses as everywhere else, but no bytes in the file. This is for the variables of a ROM, and for large buffers such as a second screen.
  - **They have random values at the start,** also those with a start value, until the program sets them with [`MEMORY_TABLE`](#memory_table). `zcc` does not warn if it never does.
  - Variables go there with `[section(RAM)]`, with `use section RAM;`, or all of them with `[variables(RAM)]` at the section of the code.
  - At an `override`, `extern` makes a stored section one that is not stored. There is no way back.
- `[at(0x0038)]` at a function with a block, or at a variable without `extern`, gives it a fixed address. It has to be inside of a section, because only what is in a section is stored. The rest of the section goes around it.
  - The section is found by the address. If several have this address, `[section(NAME)]` beside `[at]` says which one is meant.
  - With `extern`, `[at]` only says where something is that exists already. This needs no section.
  - Functions of a library that nobody uses are left out, but not those with a fixed address and a block: the hardware may jump there (D355). So `import <boot.zc>;` is enough to get its routines.
- A function with `override` inherits the attributes of the other one, also those of the parameters, unless it gives others (D348, D361). So a routine for an interrupt stays at its address and stays an interrupt function. A function that overrides a routine of the original ROM needs `[!at]`, because nobody could store it there. Not inherited are `[destroys]`, `[restores]` and `[careful]`, because they describe the block of the other function.
- `[!default]` takes an attribute away, without brackets behind it. It is only possible at an `override`, which is checked later. At a function with a block, only `[!at]`, `[!section]` and `[!interrupt]` are possible. The other inherited attributes belong to the way in which the function is called, which has to stay.
- A `function_type` is the type of a function pointer: `function void key_callback(u8 key);`, then `key_callback handler = on_key;` and `handler(5);`. Its parameters need no names (D227).
- Without parameters, the brackets are empty: `void f()`. `(void)`, as in C, is an error, also in a `function_type`.
- `[destroys(AF)] [at(0)]` and `[destroys(AF), at(0)]` mean the same. The same attribute twice is an error, which is checked later.
- `[destroys(...)]` and `[restores(...)]` say which registers are valid after a call. They are possible at `extern` and `naked` functions, at functions with an `asm` block, at such a block, and at the type of a function pointer (D343):

  | Written as | Not valid any more |
  |---|---|
  | nothing | all registers |
  | `[destroys(AF, BC)]` | only `AF` and `BC` |
  | `[restores(BC, DE)]` | all but `BC` and `DE` |
  | `[destroys(AF), restores(BC)]` | all but `BC`, also those that neither of them names |
  | `[destroys]` | all registers, as with nothing |
  | `[restores]` | none |

  - A register in both of them is an error. So is one in `restores` that has a result. Results need not be named in `destroys`.
  - These registers do not take part, and it is an error to name them. On the Z80, they are `IX`, where the local variables are, `IY`, which belongs to the ROM, and `SP`. Every function has to keep them. Only if an argument or a result is in `IX` or `IY`, the function can change it, because the caller saves it.
- The type belongs to all names behind it: in `u8* a, b;`, both are pointers, as in C#. In C, `b` would be a `u8`.

## Statements

```ebnf
block          = "{" {# statement } "}" ;
statement      = local ";" | body ;
body           = block
               | action ";"
               | "if" "(" expression ")" body [ "else" body ]
               | "while" "(" expression ")" body
               | "do" body "while" "(" expression ")" ";"
               | "for" "(" [ local | actions ] ";" [ expression ] ";" [ actions ] ")"
                 body
               | "switch" "(" expression ")" "{" {# case } "}"
               | "break" ";" | "continue" ";"
               | "return" [ value ] ";"
               | "goto" ( "case" expression | "default" ) ";"
               | { attributes } "asm" ASSEMBLY ;

local          = { attributes } [ "static" ] type variable_name { "," variable_name } ;
actions        = action { "," action } ;
action         = assignment
               | ( "++" | "--" ) unary | postfix ( "++" | "--" )
               | postfix arguments ;
case           = ( "case" expression { "," expression } | "default" ) ":"
                 {# statement } ;
```

- A `local` can stand anywhere in a block. It is known from there to the end of the block. One in the head of a `for` is known in the whole loop.
  All cases of a `switch` are in the same block. A name cannot be the same as one that is known already.
- Several `actions` are only possible in `for`: `for (i = 0, j = 7; i < j; i++, j--)`. They run from left to right.
- A lone `;` is no statement. A loop without content is written `while (x) {}`.
- An `action` is an expression whose outermost operation does something, as in C#. `*p++;` is an error, because it reads a value for nothing:
  write `p++;`, or `(*p)++;` to change the value. `*p++ = 5;` is fine.
- `a * b;` declares a pointer `b`, as in C. As a multiplication it would do nothing.
- `else if` is no word of its own: the `body` behind `else` is another `if`. An `else` belongs to the nearest `if`.
- A `local` cannot be the `body` of an `if` or a loop, as in C#. It would end at once.
- Every `case` with statements ends with `break`, `continue`, `return` or `goto`. An empty one shares those of the next. A `default` is required, unless there is a case for each value, as with a `bool`. `#pragma fallthrough on` allows both.

### `asm`

The text in an `asm` block is for [zasm](assembler.md). `zcc` only changes names of the program in it:

```
void wait(u8 count) {
    while (count != 0) {
        asm {
            LD   B,(IX+count)
        .loop:
            DJNZ .loop
        }
        count--;
    }
}
```

| Name | Written as | What `zasm` gets |
|---|---|---|
| parameter, local variable | `LD B,(IX+count)` | its distance, `(IX-1)` |
| the same with 16 bits | `LD L,(IX+length)` and `LD H,(IX+length+1)` | |
| element of a local array | `LD A,(IX+line+3)` | |
| global or `static` variable | `LD A,(border)`, `LD HL,table` | its address |
| function, also `extern` | `CALL wait` | its address |
| `#define`, constant number | `LD A,SIZE` | the number |

- The distance has a sign of its own, so the name has to stand directly behind a `+`, in brackets that begin with `IX`. For a parameter that is an array, a `str` or an `in` struct, its address is in this place.
- Registers come first: a global variable `a` cannot be used in `asm`. A local one can, since `(IX+a)` has no other meaning.
- A name that the block defines itself, as a label or with `equ`, is left alone. So is one that `zcc` does not know.
- The block can change all registers except for `SP`, `IX` and `IY`. Nothing that the program needs is in the others.
- A program that returns to BASIC also has to leave `HL'` as it was, in the second set of registers.
- To give back a value, store it in a variable: `LD (IX+result),A`, and behind the block `return result;`.
- Labels with a point belong to the function. All its blocks share them.
- The block ends at its `}`. `RET` is an error, because variables are on the stack. Only in a `naked` function does `zcc` add nothing: there, `RET` is needed, parameters are in their registers, and there are no variables.

### `MEMORY_TABLE`

Nobody gives the variables in `extern` sections their start values. Whoever writes a ROM does this with a table, which `zcc` fills, and a function of the library (D352, D354):

```c
import <boot.zc>;               // begins at 0x0000 and goes on to boot
import <memory.zc>;

[at(0x0000), size(0x4000), readonly, default, variables(RAM)]
section ROM;

[at(0x5C00), size(0x1000)]
extern section RAM;

u8 lives = 3;
u8[1000] field;

[noreturn]
void boot() {
    set_memory(MEMORY_TABLE);   // lives is 3, and field has only zeros
    while (true) {}
}
```

`<memory.zc>` imports `<memory_table.zc>` with these declarations:

```c
struct memory_block {
    u8* target;
    const u8* source;           // 0: clear the block
    u16 size;                   // 0: the end of the table
}
extern const memory_block[] MEMORY_TABLE;
```

- **A program that is loaded into RAM does not need it:** its variables are loaded, too. Without the import, both names are free. Only if it has an `extern` section for more memory can it use the table in the same way.
- **`zcc` knows only the name `MEMORY_TABLE` and the order of the three fields.** It fills the table if the program declares it with `extern` and without an address. With `[at(...)]`, it is the table of something else, such as a ROM, and stays as it is.
- A program can have its own function instead, go through the table itself, or call `set_memory` with another table. `<memory.zc>` has a version in ZC and one in assembly for the Z80. `import <generic/memory.zc>;` takes the one in ZC, whatever `--platform` says.
- The table is only stored if something uses it, and the start values, too. They are in the section of the function that uses it first.
- `zcc` puts the variables that begin with 0 behind each other, and those with other values, too. So a section has two rows at most, with 6 bytes each. A variable with `[at]` has a row of its own.
- The number of rows is not known to the program, so `sizeof(MEMORY_TABLE)` is an error. The last row has the size 0.
- It can be used again, for example for a new game.

### `naked inline`

The assembly of such a function takes the place of each call, without `CALL` and `RET`. Its parameters are in their registers there, so nothing has to be taken from the stack by hand:

```c
[destroys(B)]
naked inline void wait([register(B)] u8 rounds) {
    asm {
    .next:
        DJNZ .next
    }
}
```

`wait(5); wait(count);` becomes:

```text
    LD B,5
.next:
    DJNZ .next
    LD B,(IX-1)
.next:
    DJNZ .next
```

- Each copy has labels of its own.
- `zcc` never changes the assembly. It has no `RET`, as this would go back from the function that calls it. There is a warning for it, and for a jump to something other than a local label. With `[noreturn]`, jumps are expected.
- It has no address, so `[at]`, `[section]` and `[interrupt]` are errors, and `main` cannot be one.
- `[destroys]` or `[restores]` is worth it: without one, `zcc` assumes that no register is valid afterwards.
- `zasm` gets it as a macro. Only those that are used are in the text, so mistakes in others are not found.

## Lines with `#`

They decide which text is compiled. Each begins and ends with its line, without `;`. There is no `#ifndef`.

```ebnf
define         = "#define" CONSTANT [ constant ] LINE_END ;
pragma         = "#pragma" ( "warning" "(" WARNING "," LEVEL ")"
                 | "stroverflow" "(" ( "truncate" | "stars" ) ")"
                 | "strbuffer" "(" ( "stack" | "library" ) ")"
                 | ( "wide" | "fallthrough" | "unreturned" | "unassigned" ) "on" ) LINE_END ;
condition      = ( "#if" constant | "#ifdef" CONSTANT ) LINE_END ITEMS
                 { "#elif" constant LINE_END ITEMS }
                 [ "#else" LINE_END ITEMS ]
                 "#endif" LINE_END ;

constant       = constant_value { ( "*" | "/" | "%" | "+" | "-" | "<<" | ">>"
                 | "<" | "<=" | ">" | ">=" | "==" | "!=" | "&" | "^" | "|"
                 | "&&" | "||" ) constant_value } ;
constant_value = { "-" | "~" | "!" } ( NUMBER | CHARACTER | "true" | "false"
                 | CONSTANT | "(" constant ")" ) ;
```

- `{# A }` is any number of `A`, `define`, `pragma` and `condition`, in any order.
- `ITEMS` is again `{# A }`, with the `A` of the list in which the condition stands: statements in a block, fields in a struct. So conditions can be inside of each
  other, and are always around whole things.
- In a `constant`, `*` is stronger than `+` and so on, as in any `expression`.

| Line | Meaning |
|---|---|
| `#define NAME expression` | a number, to the end of the file. Without an expression it is 1 |
| `#if expression`, `#elif expression` | what follows counts if the value is not 0 |
| `#ifdef NAME` | the same if the name is defined |
| `#else`, `#endif` | the other part, and the end |
| `#pragma warning(NUMBER, LEVEL)` | from here to the end of the file: `error`, `on`, `off` or `default` |
| `#pragma wide on` | from here to the end of the file, `u8` and `i8` are calculated with 16 bits, as in C |
| `#pragma fallthrough on` | the same for: a `case` can run into the next one, and the `default` can be missing |
| `#pragma unreturned on` | a function with a result can end without a `return` |
| `#pragma unassigned on` | a variable can be read before it has a value |
| `#pragma stroverflow(stars)` | from here on, a value in `$"{n}"` that does not fit into its string becomes stars. With `truncate`, it is cut off as any string, which is the default |
| `#pragma strbuffer(library)` | from here on, the library has the memory for second buffers of strings. With `stack`, they are on the stack, which is the default. See [zc-strings](zc-strings.md#where-a-second-buffer-is) |

- `#define` is a number, not a text: after `#define SIZE 2 + 3`, `SIZE * 2` is 10. It counts from its line to the end of the file. Nothing else in this file can have the name.
- A `constant` is calculated with 64 bits and a sign.
- An unknown name in `#if` is an error, in C it is 0. `#ifdef` asks whether a name exists.
- A condition can also be around `use section`, if only one of them is left. The rule for `file` does not show this.
- A condition cannot be between attributes and what they belong to. It has to be around both, or in a value: `size(IS_BIG ? 0x4000 : 0x2000)`.
- In a part that is left out, the syntax has to be right, but no names are looked up and nothing is calculated.
- A name from `-D` cannot be defined again. A default value looks like this:

```c
#ifdef SIZE
#else
#define SIZE 8
#endif
```

## Not agreed yet

- How a type like `f5` describes its format (R41, R42).
