# Implementation of ZC

How `zcc` is built. The language is in [zc_compiler](zc_compiler.md), open questions in [zc_discussion](zc_discussion.md).
Rules for the code of all stages are in "Compiler internals" of [toolchain](toolchain.md). Status: steps 1 to 4 (lexer, parser, lines with `#`, `import`) and 5a to 5e (names, types, constants, expressions, statements) and 5f-1 to 5f-4 (attributes, sections, registers) and 6a to 6e-3 (checked statements, simple steps for calculations, conditions, loops, pointers, arrays, structs, calls, `asm` and function pointers) are written. So lowering is complete, and of the generator the frame, calculations and jumps (7a, 7b), and the writer that makes a program of it (7c) (2026-12-28).

## Way of working

Wish of the owner, 2026-12-27: they want to learn from this. So:

- One step at a time. After each: a short explanation, the code and its tests, then wait until the owner has read it.
- What a stage does can be printed with `--show`.
- Ideas taken from elsewhere are named here and in [sources](../../sources.md).

## Structure

The Z80 is isolated, so that another small processor could be added (owner). The general part knows no register,
no instruction and no address.

    crates/zcc/src/
        lexer, words, parser    text -> tokens -> tree
        directives              lines with #: which names are numbers, which parts are used
        constants               calculates numbers: for #define and #if; the checker uses its operations
        checker                 names and types, see below
        lowering                tree -> simple steps (intermediate code)
        liveness                which values are needed at the same time?
        optimizer/              rules for every processor, on the intermediate code
        target                  the door: what the general part can ask a processor
        target/z80/registers    the registers, and what fits into them
        target/z80/promise      what [destroys] and [restores] mean
        target/z80/assembly     names and labels in asm blocks
        target/z80/generator    simple steps -> Z80 instructions
        target/z80/verifier     are the registers used correctly?
        target/z80/writer       instructions -> text for zasm
        target/z80/optimizer/   registers, and rules on instructions

- `[register(HL)]` is only a name for the parser. The target says whether it exists and what fits.
- `asm` blocks are only text for the general part. The target reads them.
- No layer is made more general than the Z80 needs until there is a second processor. It would be a guess.

## Parser

- **Recursive descent**: one function for each rule of the language. They call each other as the rules contain each other.
- **Precedence climbing** for operators: each has a strength, and the right side of an operator may only take stronger ones. One table and one loop
  for all 18 operators. Explained with an example in `parser/expressions.rs`. Both methods are textbook knowledge; precedence climbing is
  attributed to Martin Richards and Keith Clarke. No source was read for it.
- The order was compared with GCC: 3000 random expressions, each calculated as written and with the brackets of `zcc`, with 4 sets of values. No difference.
  The same with 3000 expressions with `=`, `++` and pointers (D146), comparing all variables afterwards. The order of side effects cannot be
  compared like this, because C++ does not define it; it has to be tested when programs run (step 7).
- **Assignments** work from right to left: the parser reads one value with its signs in front; if `=` follows, everything behind it is the right side.
- Not more than 64 levels inside each other, so that no source can use up the stack of the compiler.
- The rules are in [zc-grammar](../../zc-grammar.md). A test builds random expressions from that text, and the parser has to accept them. Not generated from it (question of the
  owner): messages are better by hand, and casts need a look ahead.
- **Declaration or action?** `ball* b;` and `b->x = 1;` both begin with a name, and types are not known yet. The parser looks ahead over `*`, `const` and
  `[...]`; if a second name follows, it is a declaration. C compilers need a list of all types for this, because `a * b;` is a valid statement there.
- **`else`** belongs to the nearest `if`, because the inner `if` is read first and takes it. A chain of `else if` is one node with several branches, read in a loop, so it
  can be longer than 64.
- **Function or variable?** Both begin with attributes, a type and a name. The token behind the name decides: `(` makes a function.
- **Attributes** are a name with expressions, `AF` in `changes(AF)` is a name like any other. So the parser knows no register, and a new attribute needs no change in it.
- **After a mistake** the parser goes on (*panic mode*, textbook knowledge; no source was read): it gives up the statement, skips to a safe place such as the next `;`, and
  reads on. Missing `;` at the end of a line, missing `}` and a `}` too many are treated on their own. The last two are found by looking at how lines are indented, but only
  after a mistake; a correct program can be indented in any way. All in `parser/recovery.rs`.
- **Measured** (2026-12-27): each token of the samples left out once gives 3009 wrong files; 99 % of them get exactly one message. Before the special cases it were 95 %.
  A test keeps this above 98 %.
- After a mistake there is no tree, so the checker never sees a program with holes. A language server will need one later: `parse_file` would have to return both.
- **Imports** are only noted. The parser sees one file and opens no other, see "Files" below.
- Left to the checker (step 5): which entries a section can have, which attributes exist and where, the same one twice, one address for several variables, `break` and `continue` outside of a loop, `goto case` outside of a `switch` or without its target, a missing `default`, a case that runs into the
  next one, a last case without statements, the same value twice, `static` in `for`, a condition that is not a `bool`.
- Names are not looked up. What the parser cannot know, it leaves to the checker: whether `sizeof(line)` measures a type or a variable.

## Lines with `#`

- **Read before the parser** (`directives.rs`), from top to bottom. No token is changed. The result is a table: for each token its *branch*, and
  for each branch whether it is used. The parser asks this table. So going on after a mistake cannot confuse the conditions.
- **Open conditions are a stack**, textbook knowledge; no source was read. `#endif` removes the one on top.
- The parser reads every branch, and drops what is not used. Lines with `#` are only accepted where a list goes on, so an `#if` is always around whole
  things. `{` and `}` have to be in the same branch.
- A name from `#define` is replaced by its number while parsing, so later stages do not know that there was a name.
- **In the grammar**, `{# A }` is a list with lines with `#` between its items. The test builds random conditions in every kind of list. It found a mistake in the
  parser at once: a `case` that ended with several lines with `#`.
- `#pragma warning` is only kept in the tree. It gets its effect together with the rules for warnings.
- **Compared with GCC** (2026-12-27): 2498 random calculations with `g++`, and 2000 random programs with 12523 `#if` lines with what `gcc -E` leaves of
  them. No difference.

## Files

- `program.rs` reads the main file and all that it imports, with a *worklist*: a list that grows while it is read. A file that is on it already is not added
  again, so circles come to an end. Textbook knowledge; no source was read.
- The real path decides whether two files are the same (`fs::canonicalize`), so `b.zc`, `lib/../b.zc` and a link to it are one file.
- `"file.zc"` is searched beside the file with the import, also inside of a library. `<file.zc>` is searched in the directories of `-L`, the first hit counts. If a file is only
  found the other way, the message says so.
- A file with mistakes does not stop the others, and its imports are followed all the same. There is only a tree if no file has an error.

## Checker

Three rounds over the whole program, only if it has no syntax error:

| Round | Module | Result |
|---|---|---|
| 1 | `checker/names.rs` | one list of everything outside of functions, from all files |
| 2 | `checker/types.rs`, `checker/values.rs` | types, places of fields, sizes, values of constants |
| 3 | `checker/statements.rs`, `checker/expressions.rs`, `checker/scopes.rs` | local variables, whether every name is known, and the type of every expression |

- **Any order of declarations (D82):** in round 2, an answer is worked out when somebody asks for it, and kept. What is being worked out is on a path; if it is asked for
  again, that is a circle. This is a *depth-first search*, textbook knowledge; no source was read.
- **Type, value and layout** are three separate questions about a name. So a struct can have a pointer to itself, and `const u16 A = sizeof(A);` is no circle.
- At most 100 names can wait for each other, so that no source uses up the stack. Only constants in reverse order need many. A single expression has no
  limit, but the compiler has a stack of 256 MB for it: 10000 operators are possible, 100000 end it without a useful message.
- **Local names are a stack**: at the end of a block, all that came since its beginning are taken away. Textbook knowledge. Only braces, the head of a
  `for` and functions begin a block (D166).
- **One mistake, one message:** what could not be worked out is noted as "no answer", and all that needs it stays silent.
- The operations of `constants` are shared with `#define`. What needs types, such as `sizeof` and casts, only exists in the checker.
- **Compared with GCC** (2026-12-27): sizes of structs and values of constants of about 80 random programs with `g++` (structs without gaps), and with `gcc` which names are unknown in
  700 random programs with blocks and loops, 37764 names. No difference.

### Expressions

`checker/expressions.rs` goes from the leaves up and builds a second tree, `checker/typed.rs`. The first says what was written, the second what happens: every part has a
type, both sides of an operator have the same one, each conversion is a part of its own, `ball->x` is `(*ball).x`, and an operator between structs is a call. Lowering
(step 6) only needs this tree. `--show types` draws it.

| Module | Content |
|---|---|
| `operators.rs` | which type a calculation has, and where bits are lost |
| `conversions.rs` | what is silent, what needs a cast, lists for arrays and structs |
| `functions.rs` | signatures, calls, the functions behind operators of structs |
| `evaluation.rs` | constant functions, start values that are stored with the program |

- **Common type (D162, D170):** the list `u8, i8, i16, u16` is gone through until one has all values of both sides; behind `#pragma wide on` it is `i16, u16`. If none has, as for `u16` with `i8`, it is `u16` (D175). A number only counts with its value, a named constant with its type (D185).
- **Lost bits (D163):** each expression has the *range* of its values, as `b & 7` has 0 to 7, and a note whether it was *cut*: whether it can differ from the same
  calculation with 16 bits. `+ - * << & | ^ ~` pass the note on, since their lower 8 bits are right in any case; `& 7` and a cast remove it. A warning comes where the
  upper bits matter: widening, `/ % >>`, comparisons (a warning of their own, D187), an index with more than 8 bits. Calculating with ranges is known as *interval arithmetic*; no source was read.
- The two warnings are found while the types are built, not by a rule in a directory of its own (D121): a rule would have to do the same work again. Their levels are applied in one
  place, at the end.
- **Parts that never run**, as behind `false &&`, are checked for names and types, but a division by 0 is no mistake there.
- **Constant functions (D99):** the typed tree of the `return` is calculated with the values of the arguments. Each step has the type of the running program and loses the same bits.
  At most 64 calls inside of each other and 100000 in all, so that it always ends. A mistake is reported at the first call: `f: g: this divides by 0`.
- **Compared with GCC** (2026-12-28): random constant functions with 6 parameters, 16 calls for each, against templates in C++ that calculate like C with an `int` of 16 bits.
  3920 functions: 3131 without a warning had the same results as C, 631 with a warning had others, 158 had a warning and the same results. None was refused, and none
  differed without a warning. Half of the programs had `#pragma wide on`; there, everything was as in C. 9000 samples with exchanged words did not make the compiler crash.

### Statements

| Module | Content |
|---|---|
| `statements.rs` | goes through a function in the order in which it runs |
| `jumps.rs` | `switch`, `break`, `continue`, `goto`: a stack of open loops and `switch` statements |
| `flow.rs` | whether a place is reached, and which variables surely have a value there |

- **Flow:** the checker carries one record along: is this place reached, and which variables have a value on *every* way to it? Where two ways meet, only what both
  have stays. A way that ends in `return`, `break`, `continue` or `goto` does not count. The rules are those of C#, *reachability* and *definite assignment*; the
  method is textbook knowledge (*data-flow analysis*), no source was read.
- **One pass is enough**, also for loops: a second round has at least the values of the first, so it can find nothing new. This works because ZC has no
  free `goto`. `goto case` goes to a case that begins with what is known in front of all cases, and the jump knows at least as much.
- **Conditions have two ends**: behind `a && read(out x)`, `x` has a value only if the whole is true.
- The steps of a `for` are checked behind its body, since a `continue` in the body leads to them. They do not see the names of the body.
- **One mistake, one message:** a variable is reported once and then counts as set. One warning for each region that is never reached. After an error in an
  expression, all variables count as set.
- **Compared with a second method** (2026-12-28): 8000 random functions, each also as a graph of single steps, solved by repeating until nothing changes. About 9600 open cases,
  4300 missing returns, 21900 variables and 34000 unreachable places. No difference. With a deliberate mistake in the graph, the comparison found it.

### Checked statements

`checker/checked.rs` is what the next stage gets (step 6a): the statements of each function with their typed expressions. Some things are simpler than in the tree of the parser: all loops
are one kind, the values of cases are numbers, and constant numbers have no declaration. Each name of a local variable has its number among the locals of the function, because two blocks can have
variables with the same name and different types. A statement with a mistake is left out; there was a message, so no later stage sees such a program. A test counts the statements of all samples, so none can get lost without a message.

### Attributes

`checker/attributes.rs` has one table: name, what the attribute can stand at, which values it needs. One loop compares every attribute with it, so a new one is a new
entry (R46). The parser takes any name. Names of registers and sections are only checked for their form there.

### Sections

`checker/sections.rs` first checks the entries of each section, then every pair for common memory. Two that have different `file` may overlap. Then each function and global variable
gets a *placement*: an address or a section. The strongest wins: `[at]`, `[section]`, `use section`, `default`. For the last two, variables go on to `[variables(NAME)]`. Without a placement,
nothing is reported yet (D192). `--show names` writes it behind each name.

A call of a `[noreturn]` function ends the flow like a `return`. For `[interrupt]`, only the general part is checked; saving registers and the last instruction belong to the target (D200).

### Registers

`target/z80.rs` has a table of all registers: name, width, who can use it, and the *parts* it consists of as bits. `H` has one bit, `HL` those of `H` and `L`, `F` those of all flags. So "do they
overlap?" is one `&`, and nobody has to write down which pairs do. `checker/registers.rs` knows no names: it asks for the width that a type needs, and compares the parts of all that go in, and of all that come out.

### Rules between attributes

`checker/combinations.rs` looks at a whole function: one place for each parameter, what a `naked` function may contain (D197), where `[atreturnaddress]` (D209) and `[destroys]` (D210) are possible.
Whether an argument for `[atreturnaddress]` is constant is asked at each call, in `functions.rs`, with the same calculation as for start values of variables: both are bytes in the program. `u8[]` puts the
content there, `u8*` an address.

**Variables shared with an interrupt (D205)** are not looked for yet. The typed trees have every call and every name, so going through them is a small step. Names in `asm` blocks are known, too (9e-1). Needed in
step 11, by the first optimization that keeps a variable in a register.

**Not yet:** the bytes of a constant such as `0.5` for `f5` (phase 5b).

## Lowering

`lowering.rs` turns the checked statements into *intermediate code* (`intermediate.rs`): steps with at most one operation, in blocks. Known as three-address code, textbook
knowledge; no source was read. The output of GCC for one function (`-fdump-tree-gimple`) was looked at. Written so far: calculations, assignments, `return` (6b), conditions, loops, `switch` (6c), global and `static` variables, pointers, arrays (6d-1), structs (6d-2), calls (6e-1). Everything else is reported as a gap, never guessed.

- **The left side, the right side, then the operation.** Each side does the same with its own parts, so the order is that of D147.
- **Saved values:** in `i + i++`, the left side is only the name `i`. If the right side changes a variable that the left side is, the old value is copied first. The same for `x += x--`.
- **Where a value goes** is passed down: `x = a + b` is one step. The target is written last, so its old value can still be read on the way.
- **Four types** are left: `char` and `bool` are `u8`. A comparison gives 0 or 1.
- Each variable has a name of its own: the second `i` of a function is `i.2`. Temporary variables are `t1`, `t2`, except for names that the program uses.
- `interpreter.rs` runs the steps, `zcc --run "mix(1, 6)" examples/steps.zc` (D217). It reports a division by 0, a variable without a value, and a missing result.
- **Compared with GCC** (2026-12-28): 2880 random functions full of `x++`, `+=` and assignments inside of expressions, 12 calls each, half of them with `#pragma wide on`. In the C++ version, each
  part gets a variable of its own, so that the order is fixed. No difference. With the copies of old values left out on purpose, the comparison found it.

### Conditions and loops

`lowering/conditions.rs`, with the blocks in `lowering/blocks.rs`. Known as jumping code, textbook knowledge; no source was read.

- **A condition has two targets instead of a value:** where to go if it is true, and where if it is false. `!a` exchanges them. For `a && b`, `a` goes to `b` or to the false target; for `a || b`, to the true target or to `b`.
  So the second side is only calculated if it is needed, and none of the three needs an operation.
- **A value is only made where one is needed:** `bool c = a && b;` ends in one block that writes 1 and one that writes 0.
- **Loops** have the condition behind the body (D215): a jump to `test` first, then `body`, `next` (the steps of a `for`, where `continue` leads), `test`. `break` leads behind it.
- **`switch`** is one step with a list of values and blocks (D216). `goto case` is a jump to the block of that case.
- **Labels before blocks:** a jump forward needs a block that does not exist yet. It gets a label first; when the function is finished, the labels become places. Blocks that nothing leads to are left out.
- Jumps to blocks that only jump again (`then: go to next`) stay. Removing them is for the optimizer.
- The interpreter stops after 10,000,000 steps, so an endless loop ends with a message.
- **Compared with GCC** (2026-12-28): 3120 random functions with all kinds of loops, `break`, `continue`, `switch`, `goto case`, `&&`, `||` and `?:`, 12 calls each. No difference. With `continue` led past the
  steps of a `for` on purpose, the comparison found it.

### Addresses

`lowering/addresses.rs`, and `lowering/data.rs` for start values. Textbook knowledge; no source was read.

- **Two steps for memory:** `x = load u8 at p` and `store u8 5 at p`. Arrays and pointers become calculations with addresses, which are `u16`. `&table + 6` is a constant, since the assembler can calculate it.
- **An index** is multiplied by the size of what it counts: `u16[2][3] table` has rows of 6 bytes, so `table[y][x]` is `&table + y * 6 + x * 2`. A constant index needs no step at a constant address. The
  multiplication is written as it is (D218).
- **Small arrays:** up to 256 bytes, the distance is calculated with 8 bits, and only the last sum with 16 (D220). Lost bits on the way do no harm: `t[1][k]` with `k` = -1 is `6 + 254`, cut to 4. But for that reason, a
  constant can only go to the address (`&t + 6`) if no index has a sign. For `balls[i].speed[1]`, the largest array or struct around it that is small enough counts; of a larger array, never only one row. The address behind the last element is needed for loops with pointers, so `&s[16][0]` in an array of 256 bytes is calculated with 16 bits.
- **Array parameters** are variables with the address of the array (D221).
- **In memory** are global and `static` variables, arrays, and local numbers whose address is taken with `&`. A parameter of this kind is stored first. All others can be in registers later.
- **Read at once:** what is in memory can change through a pointer, so it is loaded when its turn has come. In `a[i++] += 2`, the address is calculated once. In `*p = *(p = a)`, the old `p` is copied first (D147).
- **The distance of two pointers** is an `i16`, as in C. With more than 32767 bytes between them, it is wrong.
- **Start values** become a list of numbers, texts and addresses, with 0 for what is missing. For an address, the same functions as in a program are used: with constant indexes, no step is left.
- **The interpreter** has bytes only where something was stored (D219), so it reports reading what has no value (global variables are 0 at the start, D222), and also behind the end of an array. Its addresses are not those of the real program, except with `[at]`.
  All calls of one `--run` after the other use the same global variables. At the end stands how many bytes the variables use: the global ones, and the most that functions needed at the same time. Those that are not in memory
  do not count.
- **Compared with GCC** (2026-12-28): 12,000 random functions with global, `static` and local arrays of one to three dimensions, start values, and pointers that also change inside of expressions, 6 calls each. After
  each call, all global arrays were compared, too. No difference. Three breaks on purpose were found: the address or the start of an array not saved, and an index not multiplied by 2.

### Structs

`lowering/structures.rs`. Textbook knowledge; no source was read.

- **A field** is an address and a distance: `ball->points` is `ball + 4`.
- **A whole struct** never is a value of a variable. It is always in memory, and its address stands for it: `a = b` is `copy 6 bytes from &b to &a`, `c ? a : b` is one of two addresses. Copying is one step, so the
  target can choose, for example between `LDIR` and single instructions.
- **Start values of arrays and structs in a function:** if all is known, they are data (`value.1`) and are copied each time the function comes by. If the variable is `const`, even the copy is left out: it is data itself, as if
  it were `static`. If something has to be calculated, each part is stored on its own. What is missing is cleared, `clear 5 bytes at &a + 3`.
- **Read first, then write:** in `a = { a.y, a.x }`, all parts are calculated before the first one is stored. If a part is a struct, the whole is put together at another place and copied. This was wrong in 6d-2 (found in 6e-1; the
  random programs had no lists in assignments).
- **Compared with GCC** (2026-12-28): 9000 random functions with nested structs, arrays of them, pointers to them, copies inside of expressions, `? :` between them, and start values with calculated parts, 6 calls each. After each
  call, all global variables were compared, too. No difference. Four breaks on purpose were found.

### Calls

`lowering/calls.rs`. Textbook knowledge; no source was read.

- **One step:** `value, rest = call divide(value, 10)`. It names the function, the values that go in, and the variables for the results: first that of the function, then those of `out`. A `-` stands for one that is not needed. Registers and
  the stack come later.
- **Arguments** are calculated from left to right. In `f(i, i++)`, the first `i` is saved. The same for a struct that is passed as a copy, if a later argument has an assignment, a step or a call in it.
- **Results** that go to memory are stored behind the call; the address is calculated before it. In `f(out p, out *p)`, it is the old `p`. If two results go to the same variable, the last one counts, and `x = f(out x)` stores the result of the
  function last.
- **`return`** gives back all results at once: `return t2, rest`.
- **Structs that go in:** a copy is `2 bytes at &s`, with `in` only the address travels. If the argument of `in` is no variable, it gets a place of its own. A constant list is data, and is not copied for `in` or `const`.
- **Structs that come back:** the caller passes the address, `call turn(&cursor, &cursor)`. The function writes there when it has read all, so the same struct can be an argument (question G6). A second place is only needed for
  `[careful]` functions, and if an `out` value is stored in memory behind the call.
- **`[noreturn]`:** the block ends behind the call, so no code follows.
- **The interpreter** starts a new machine for each call. Up to 500 can be inside of each other. The memory for variables is the most that all running functions had together. `--run "divide_by_ten(57, out)"` prints all results.
- **Compared with GCC** (2026-12-28): 11,000 random functions, which call 13 others with all kinds of parameters from inside of expressions. In half of them, one variable or struct is argument, `out` and target of the same call.
  It found one mistake while writing: `s = f(out s.x)` stored the result before `s.x`. No difference afterwards. All six breaks on purpose were found; a seventh, the old `p` above, is in a unit test.
- **Size of a list or text:** the parameter says it. Only behind a call, `[atreturnaddress] u8[] bytes`, the argument does (D248): `send({ 1, 2, 3 })` has 3 bytes, `show("abc")` has 4 with the 0 at the end.

### Operators, bytes behind a call, `asm`

- **Operators of structs** are calls: `a + b` is `add_Point(a, b)`. `a > b` is `is_less_Point(b, a)`, but `a` is still calculated first (D147). So the typed tree says which form a call has, and the check for variables without a value follows the
  same order. Both sides are values: in `first > (first = second)`, the old `first` is saved. A named call with `in` passes the variable itself.
- **`[atreturnaddress]`:** `call calculate(), then u8 49, 4, 56`. These bytes are a part of the program, so they are written like start values, with the same code.
- **`asm`** is one step with its text and the registers that it changes: from `[destroys]` at the block, otherwise from that at the function. Without both, all can change. Names in it are known since 9e-1. The interpreter stops there.
- **`naked`:** nothing is added, so the function ends with `never comes here`, not with a `return`.
- **Compared with GCC** (2026-12-28): the random functions for calls got operators, 5760 of them. No difference. Two breaks on purpose were found: the order of the sides, and a side that is not saved.

**The warning for shared places (C1009, D228).** `checker/results.rs`. In `a = turn(a)`, an `extern` or `naked` function writes its result over its argument. The warning comes only if this is possible. Each place in memory has an *origin*
(a variable, or some address) and *turns* on the way from there (fields, elements):

| Result | Argument | Warning |
|---|---|---|
| `a` | `a` | yes |
| `a` | `b` | no, two variables |
| `t.one` | `t.two` | no, the ways part |
| `l[0]` | `l[i]` | yes, `i` can be 0 |
| `a`, global | `*p` | yes, `p` can point to it |
| `c`, local | `*p` | only if the function takes the address of `c` somewhere |
| `return` | `in` parameter | yes, the caller can have written `a = outer(a)` |

Two addresses only meet if one type contains the other. This is a small part of what books call alias analysis: nothing is followed through the program. Two cases have no warning: a function that reads a global variable by its name, and an address
that travels as a `u16`.

### Function pointers

`checker/function_types.rs`, `lowering/calls.rs`. Textbook knowledge; no source was read.

- **The type** `function u8 operation_callback(u8, u8);` is kept like a function without code. A variable of this type is an address with 2 bytes. The name of a function is a constant address, so a `const` table of functions is data: `constant OPERATIONS, 6 bytes: &add, &subtract, ...`.
- **Does a function fit?** The content is compared, not the name: result, number of parameters, and for each its type, `in` or `out`, and its place. Two types with the same content fit each other.
- **As in C** (D231), `&on_key` is the same as `on_key`, and `*handler` the same as `handler`, but only a value. The checker drops both, so lowering never sees them.
- **Promises** can only get stronger. `[destroys(AF, BC)]` in the type: the function may change less, not more. A function without `[destroys]` does not fit, since nobody promised anything. The same with `[noreturn]`: a type that has it needs a function that has it.
- **The call** is `t5 = call *t4(left, right)`: `call` as before, with a value instead of a name.
- **Order:** the pointer is calculated before the arguments, as in C#. In `p(1, (p = same) == same ? 1 : 2)`, the old `p` is called, so it is saved: `t1 = p`, and later `call *t1(1, t2)`.
- **Structs that come back** always go to a place of their own and are copied. Nobody knows whether the function behind the pointer is `[careful]`. So there is no warning C1009 either.
- **The interpreter** gives each function an address. A call of 0 stops with `this calls the address 0`; at any other address without a function, it says so.
- **Compared with GCC** (2026-12-28): the random functions for calls also got tables, arguments, fields and variables with pointers. No difference in 11,760 functions. A break on purpose, the pointer that is not saved, was not found at first: all pointers that
  changed were global, and those are loaded before the arguments anyway. With a local pointer, it is found in every run.

## Generator

`target/z80`: `instructions` (what an instruction is), `convention` (which argument travels in which register), `frame` (where the variables are), `generator` (steps become instructions). Textbook knowledge; no source was read.

- **One step at a time:** load the values, calculate, store the result. Nothing stays in a register between two steps, so no step has to know the others. With 8 bits, the values are in `A` and `B`, with 16 in `HL` and `DE`.
- **The frame** is on the stack, and `IX` has its address. A function first pushes the registers with its arguments, so these are the first variables, then it reserves the rest. `LD SP,IX` drops all at once. A function without variables has no frame.
- **Structure:** an instruction is kept as an operation with operands, not as text, for the verifier and the optimizer later. Notes between them show the step.
- **Addresses in the frame** are calculated: `IX` goes to `HL` through the stack, and `BC` has the distance. This needs `HL`, so in a pair of values the second one is loaded first.
- **Shifts** by a constant are written out, by a variable they are a loop with `DJNZ`. A 16-bit number of bits above 255 counts as 255.
- **Comparisons** subtract, `CP B` or `SBC HL,DE`, and a jump asks the flags: `Z`, `NZ`, `C` (smaller) or `NC`. The flags do not know "larger", so `a > b` is `b < a`. The carry only knows numbers without a sign. With a sign, the upper bit of both is
  inverted first, so -128 to 127 become 0 to 255 in the same order. Not chosen: the flags for sign and overflow, which need two jumps.
- **A comparison as a value:** `LD A,1`, a jump over `LD A,0` if it is true. `LD` does not change the flags.
- **Blocks** follow each other in the order of the intermediate code, each with a label if something jumps there. A condition is two jumps, `JP C,.then` and `JP .end`. Leaving out a jump to the next line is the optimizer's work.
- **Missing** is reported as a gap: `[atreturnaddress]`, halves of `IX` and `IY` in attributes, more results than registers.
- **Places are shared (7d).** `(IX+d)` only reaches 128 bytes, and with a place for each temporary value, 77 of 480 random functions needed more. Now values that are never needed at the same time share a place. All 800 functions of the same kind fit. An access costs the same as before.
  - *Which are needed at the same time?* `liveness.rs` goes backwards through each block. Reading a value begins its need, writing it ends it. What the next blocks need at their start is needed at the end of this one; because of loops, this is repeated until nothing changes. Whatever is needed while a value is written is in conflict with it. Registers need the same answer (step 11).
  - *Who gets which place?* In the order of the list, each value takes the highest place without a conflict. This is simple, not always the best.
  - *Example*, `(first + second) ^ (second + third)`: `t1` is still needed when `t2` is written, so `t2` lies elsewhere. `t3 = t1 ^ t2` reads both for the last time, so `t3` lies where `t1` was. That is safe because a step reads everything before it writes.
  - Variables of the source and parameters keep places of their own, so that the debugger can show them until the end of the function.
- **Open:** a function with more than 128 bytes of its own variables is still reported.
- **Random programs as a test of the project (7d):** `crates/zcc/tests/integration/random` writes each function in ZC and in C++. `verify_emulator` compares the emulator with the interpreter: result, global variables, `SP`, `IX`, `IY`, the stack of the caller, and that the program did not change itself. `verify_interpreter` compares the interpreter with GCC, also `*`, `/`, `%` and `switch`; without `g++` it is skipped. So the first finds mistakes of the generator, the second those before it.
  `cargo test` runs 160 and 80 functions, always the same ones, with 10 calls each. `ZEDEX_RANDOM_PROGRAMS` and `ZEDEX_RANDOM_SEED` select more or others. Run once with 5000 functions on the emulator and 1200 against GCC (2026-12-28): no difference. `verify_mistakes` changes three instructions and expects to see it; a frame that ignores one conflict of each value was found in the first program. Not in it yet: calls, structs, function pointers. They follow with steps 9 and 10. Calls came with 9a, see below.
- **Compared with the interpreter** (2026-12-28): 10,240 random functions with 102,400 calls on the emulator, with up to 7 parameters, pointers to variables and arrays in the frame. They also check that `SP`, `IX`, `IY` and other memory stay the same. No
  difference. All five breaks on purpose were found, one of them only by a unit test: the order of two addresses matters for a pointer to a pointer.
  With comparisons and jumps, 4333 more functions with 51,996 calls: no difference, and three breaks on purpose were found (sides not swapped, a wrong flag, a sign that is not moved).

### Calls (9a)

`generator.rs::generate_call`; the rule is in `convention.rs`, which the caller and the called function both ask (D38, D123, D125, D139). Textbook knowledge; no source was read.

| | First byte | The others, in this order | The rest |
|---|---|---|---|
| Arguments | `A` | `HL`, `DE`, `BC`; a byte in the lower half | stack, a word each, the last one pushed first |
| Results | `A` | the same | reported as a gap |

*Example:* `u16 add_five(u16 a, u16 b, u16 c, u16 d, u16 e)`, called as `sum = add_five(a, b, c, d, e)`:

    push e, push d              the rest, so that d lies directly behind the return address
    HL = a, DE = b, BC = c      loads from the frame do not change the other registers
    CALL add_five
    INC SP, 4 times             the caller takes its arguments away
    sum = HL                    stored in the frame

- **Before a call, all arguments have a place in memory,** because lowering calculated them in steps of their own. So nothing is calculated while registers are loaded, except addresses in the frame (`&a`). These need `HL` and `BC`, so they are calculated first, wait on the stack, and are popped last.
- **Nothing has to be saved around a call,** because nothing is in a register between two steps. This changes with step 11.
- **Recursion** needs nothing special: each call has its own frame.
- **Routines of the ROM** without special attributes, such as `clear_screen()`, are called the same way.
- **The verifier** forgets what the called function changes. The generator says it in a claim before each `CALL`.
- **Tested** (2026-12-28): the random programs have six more functions that call each other, with up to 7 arguments and 2 further results. Five runs with 60 programs each on the emulator and two against GCC: no difference. Breaks on purpose: a wrong order on the stack was found as a difference, arguments that stay on the stack and a result that is lost by the verifier. The random calls pass no pointers, so addresses in the wrong registers were only found by a unit test.
- **The program** `examples/z80/spectrum/basic48/triangles.zc` draws triangles in triangles by recursion. `crates/zcc/tests/integration/spectrum.rs` compares its points with another rule for the same picture.

### Registers from the source (9b)

`[register]`, `[returns]`, `[stack]` and `[destroys]`, for `extern` functions and for our own. The checker finds the *route* of each value (`Convention` in `intermediate.rs`), and `convention.rs` makes a *slot* of it: a register, a flag or the stack.

- **Named ones first,** then the usual rule for all others with what is left. With `u16 x, [register(L)] u8 c`, `x` cannot be in `HL`, so it is in `DE`. Nobody gets the other half of a named register.
- **The order of loading.** Each value has to survive until the `CALL`:

| | What | Why here |
|---|---|---|
| 1 | save `IX` and `IY` if the function changes them, returns or takes something in them | our variables are at `IX`, those of the ROM at `IY` |
| 2 | arguments on the stack | they need `HL` |
| 3 | addresses in the frame | they need `HL` and `BC`; they wait on the stack until all are there |
| 4 | a flag, such as `CARRY` | it goes through `A`, and nothing behind it changes a flag |
| 5 | all simple values, with `LD` | each needs only its own register |
| 6 | `IX`, `IY` | from here, the frame is out of reach |

- **After the call,** the same backwards, and first only instructions that change nothing but their target. A result in `IX` changes places with the saved one, `EX (SP),IX`, and is taken from the stack later. Flags come last: `LD A,1`, a jump, `LD A,0`.
- **A `bool` in a flag:** true sets it. `ZERO` is `Z`, `SIGN` is `M`, `PARITY` is `PE`.

*Example:* `is_loaded = load_block(0xFF, true, address, size)`, with `A`, `CARRY`, `IX`, `DE` and `[returns(CARRY)]`:

    PUSH IX
    HL = address, PUSH HL
    LD A,1 / SRL A              the carry is set
    LD A,255
    DE = size
    POP IX
    CALL load_block
    POP IX
    LD A,1 / JR C,.known / LD A,0
    is_loaded = A

- **`[destroys]` and `[restores]`** only matter for the verifier now. With step 11, they also say which variables can stay in their registers.
- **`IY` and interrupts:** the interrupt routine of the ROM expects its own `IY`. A routine that gets another one needs `DI` in the program.
- **Tested** (2026-12-28): half of the called functions in the random programs have registers at random. Three runs with 60 programs each on the emulator and one against GCC: no difference. Routines written by hand in assembly check that the values are really in these registers, and `examples/z80/spectrum/basic48/text.zc` uses the ROM. Six breaks on purpose: five are found, two of them only with new tests. The sixth, the lower byte of an address in the upper half of a pair, is in code that lowering never needs at present.

### Calls through function pointers (9c-2)

`generate_call` and `add_jumps` in `generator.rs`. Textbook knowledge; no source was read.

The Z80 has no `CALL (HL)`. So the address of the function travels like one more argument, in the first of `HL`, `DE`, `BC` and `IX` that no argument needs, and the code calls a *jump* at the end of the same function:

    LD A,1                      the argument
    LD L,(IX-2) / LD H,(IX-1)   the address
    CALL .jump_HL               the place to come back to is on the stack now
    ...
    .jump_HL:
    JP (HL)                     the function returns behind the CALL

| Address in | When | Jump | More than a direct call |
|---|---|---|---|
| `HL` | no argument with 16 bits, at most one with 8 | `JP (HL)` | 42 T |
| `DE`, `BC` | up to two in pairs | `PUSH DE`, `RET` | 59 T |
| `IX` | three in pairs | `JP (IX)` | 100 T, as `IX` is saved and comes over the stack |

- **Each jump** is there once in a function that needs it, 1 or 2 bytes. It changes no register and no flag.
- **`IY` is never used:** the interrupt routine of the original ROM expects its own value there. If arguments are also in `IX`, it is a gap.
- **Both sides agree,** because the function and the type of the pointer have the same places for all values; the checker compares them.
- **`IX` and `IY`** cannot be named in `[destroys]` since D344. The caller relies on `IX`, which has the address of its frame.
- **An empty pointer** calls the address 0, which restarts the machine (D229).
- **Tested** (2026-12-29): in the random programs, about every fourth call goes through a pointer, some of them to one of two functions. Four runs with 60 programs each on the emulator and two against GCC: no difference. Four breaks on purpose were all found.
- **In the debugger,** see "Call frames" in [debugger](debugger.md).

### Strings (9c-6)

`checker/strings.rs`, and small changes where types are compared. The design is in [zc_strings](zc_strings.md), its reasons in [zc-strings](../../zc-strings.md). **Steps 1 to 3 of 5 are done: the types, texts on their way, and copying, joining and comparing.**

| Written | Known type | In memory |
|---|---|---|
| `str[20] name` | `String(20)` | the same as `char[20]` |
| `str name`, a parameter | `String` without a size | an address, and a byte with the size |
| `const str name` | `StringAddress` | the same as `const char*` |

- **The parser** knows `str` as the name of a type, and `[20]` behind it as for an array. The checker makes a size of the last brackets, except for `const str`, which has none.
- **Behind the checker, little is new.** A `str[20]` is an array of characters whose address stands for it, a `const str` is a pointer. A test translates one program with `str` and one with `char`, and both give the same steps.
- **Has it a value?** A `str` is asked, as a number is (D261), an array never is. It has one after a start value, after `out`, after a single character was stored in it, and if it became a `char*`, since a function could fill it. For that, a text that becomes a `const char*` is told apart: it is only read.
- **`(str[20])p`** is `*q` for a pointer `str[20]* q` with the same address. So it copies nothing, and can be read, changed and passed like a variable.
- **`t ? "on" : "off"`** is a `const str` now, not a `const char*`, because both sides surely have a 0 at the end.
- **Not possible in step 1** was all that copies a text, and it was reported as a gap. At first, `str[9] a = line;` and `show(line = "a")` gave wrong code without a message, because the value of a text is an address and was taken for the text itself. A test had a list of all such places until step 3.

**Step 2, the hidden size.** Lowering makes two arguments of one, the address and a byte. The generator sees two normal arguments and is unchanged:

| Source | Steps | Registers |
|---|---|---|
| `ask(out line)` | `call ask(&line, 20)` | `HL`, `A` |
| `line = describe(5)` | `call describe(&line, 20, 5)` | `HL`, `A`, `DE` |
| `return describe(n - 1)` | `call describe(result, result.size, t1)` | the same |
| `sizeof(text)` | the variable `text.size` | |

- **`sizeof` of a parameter** is a kind of expression of its own (`StringSize`), a `u8` from 1 to 255. It is no constant, so `u8[sizeof(text)] list;` is an error. `&text` is one, too: its type would need the size.
- **`out str`** goes *in*, unlike all other `out`: its address does. So it cannot share a register with another argument.
- **The hidden place for `a = f(a)`** (D262): `checker/results.rs` searched for structs that share a place with an argument already (C1009). The same search now covers texts, for all functions and not only foreign ones. It notes the call for lowering, and gives the warning C1010. New in it, also for structs: an address from the caller cannot lead to a local variable that is not `static`.
- **Tested** (2026-12-29): one program with `str`, and one in which address and size are passed by hand, have the same steps. On the emulator, results from assembly code that fills exactly the size it gets: into variables, fields, hidden places, through function pointers and two functions, and a function that reads its argument while it writes. 25 cases for the warning. Six breaks on purpose, all found.
- **Corrected in the random programs:** two tests wrote files with the same names at the same time. If one read a file that the other had just emptied, that program had no functions and was silently not compared.

**Step 3, copying, joining, comparing.** `checker/strings/concatenation.rs`, `lowering/strings.rs`, `library/generic/strings.zc` and `library/z80/strings.zc`. Textbook knowledge; no source was read. There is one new kind of step, for four operations. For `str[20] line; const str name;`:

| Source | Steps |
|---|---|
| `line = name;` | `append_str(&line, 20, name)` |
| `line = "* " + name + '!';` | `copy 2 bytes from &string.1 to &line`, `t1, t2 = append_str(&line + 2, 18, name)`, `append_char(t1, t2, 33)` |
| `line += name;` | `t1, t2 = find_str_end(&line, 20)`, `append_str(t1, t2, name)` |
| `line == name` | `t1 = is_equal_str(&line, name)` |

- **Each step returns where the 0 is and how many bytes are left from there.** The next one begins there, so nothing is searched twice. On the Z80, these are `HL` and `A` before and behind each call.
- **A step and not a call:** as for `*` and `/`, `operators` makes the call just before the generator, and `C0815` says what to import. The interpreter carries out the step itself, so it is a second opinion about the library.
- **`a + b + c` is one list of pieces** in the checker. Constant pieces beside each other become one, and empty ones disappear. The largest length is the sum, if all are known.
- **The first piece is special:** the length of a constant is known, so its characters are copied without looking for the 0. If it is the target itself, only its end is needed.
- **Hidden places** (D262, replaced by D288): the search of step 2 also looks at all pieces behind the first one, and for `+=` at all. New: it knows that a `const str` with a constant text as its start value leads nowhere else.
- **`return "x" + b;`** (replaced by D288) writes to a place that only the caller knows. The caller has checked its arguments, so only what the function finds elsewhere counts, such as a global variable.
- **`C1011`** (D256) uses the same search: the address in a `return` leads to a local variable. It also covers `return &number;`, which has nothing to do with texts.
- **Corrected from step 2:** the search took a `str[8]` and a `str[9]` for different places. But the caller can put the result of a function `str[9]` into a `str[8]`. So `return make(other);` with a global `other` could destroy `other` while it was read.
- **Corrected from 9c-5:** `a += b` with structs copied `b` to `a`, without a message. Lowering forgot the operator. Now the checker makes the call `add_P(a, b)` of it. In `l[i++] += b`, the place would be calculated twice, so this is an error.
- **Tested** (2026-12-29): `crates/zcc/tests/integration/strings.rs` writes random programs and calculates each text in Rust at the same time. The interpreter and the emulator, with both versions of the library, give the same texts: about 7000 programs. They found two flaws: `"a" == "a"` compared addresses, and S9 in [zc_strings](zc_strings.md). Eight breaks on purpose in the compiler and in both libraries: the random programs find all of them.
- **Afterwards (2026-12-29):** the smaller size travels (D271), `find_passed_size` in `lowering/strings.rs`. From a hidden place, a joined text is copied only up to its 0, with a step of its own: the last piece says how many bytes are left, so `LDIR` gets `size - left + 1`. For 10 characters in a `str[255]`, the statement `mine = "* " + name + '!'` needs 1472 T instead of 6483 T. The `verifier` cannot know this number, so the generator claims the largest one. The text of a function is still copied with its whole place, because it does not say where it ends. It will with S7. Seven more breaks, all found; 3500 more random programs without a difference.
- **Speed of the two libraries**, for each character: `append_str` 50 T in assembly, 525 T in ZC (865 T with `text[i]`, before it used a pointer); `find_str_end` 33 and 300; `is_equal_str` 49 and 498. The compiler keeps all variables in the frame. With registers, the loop in ZC would need about 71 T, counted by hand. A good measure for the optimizer.

**Values in texts, `$"n = {n}!"`** (first part of step 4, 2026-12-29). Lexer, `parser/expressions.rs`, `checker/strings/interpolation.rs`, `lowering/strings.rs`. The syntax is that of C#; no source was read.

- **The lexer cuts the text into parts:** `$"n = {n}!"` gives *start* `n = `, the word `n`, and *end* `!`. With more values, there is a *middle* between them. What stands in `{}` are normal tokens, so it can be any expression, also with another text in it. The lexer keeps a list of the texts that are open, with the number of braces that are open in each value, to know which `}` is the last one.
- **The checker makes the same list of pieces as for `+`.** A constant becomes characters at once. For any other value, it looks for `format_` and the name of the type, and marks the piece with `FormattedValue`.
- **One step for a value:** `t1, t2 = call format_u16(&line + 4, 16, n)`. Each function with a text as its result gives back where the 0 is and how many bytes are left. So it writes directly where the text goes on.
- **Each piece at its turn (D288, 2026-12-30).** `write_string` in `lowering/strings.rs` calculates a piece and writes it before it looks at the next one. So a function that changes something needs no special care. `checker/strings/buffers.rs` compares the *names* in the source: if the target is named, other than as the first piece of a `=`, the whole text goes to a second buffer (C1010). It replaces `checker/direct.rs`, which looked for functions that could run late, and the search for texts in `checker/results.rs`. What a line does not show, such as a function that reads the global target, is up to the programmer.
- **Short functions** never write more than their type allows, such as `format_u16`. They get all the space that is left. Others get at most the size of their type (D271), and the difference is added afterwards: `t3 = t2 + 10`. If only the running program knows the space, a comparison finds the smaller size. One trap: a short function can itself get more than its type says, so it must not take its own type for the limit. The first try limited the size inside of each function, but this made `join` in `people.zc` larger by 68 bytes.
- **Without a `return`** (`#pragma unreturned on`), such a function now gives back an empty text. The caller goes on at the end, so there has to be one.
- **Stars** (`#pragma stroverflow(stars)`, D277): a hidden place, `call format_u16(&t1, 6, n)`, `append_str_or_stars(&line + 4, 16, &t1)`. `append_str_or_stars` goes on as `append_str` does, but if the 0 has not been reached at the end of the place, it begins again and writes stars. Where a value always fits, this is not needed, and the direct way is taken.
- **`C1012`** compares the largest length of all pieces with the size of the place. If this is not known, it warns, too, so it is off by default.
- **Found by the random programs:** `line += $"{n}"` with a hidden place wrote the number into a place as large as all of `line`, and the copy cut it off afterwards: `10` for 100. Now the pieces get the size that is really left.
- **Speed** of `mine = $"n = {n}!"`: 1005 T with n = 5, 1487 T with 12345, 2081 T with 59999, of these 551, 1033 and 1627 T in `format_u16`. Through a hidden place, it was 1257, 1939 and 2533 T. With the library in ZC, 5868, 18,038 and 37,904 T. A program with only `line = $"n = {n}!"` has 185 bytes instead of 232.
- **Tested** (2026-12-30): random programs with numbers, structs and functions that change something in their texts, every second one with stars; all 65,536 numbers with 16 bits, also in places that are too small or larger than needed. About 5000 programs without a difference. Twelve breaks on purpose, all found: ten by the random programs, two only by unit tests (a struct that travels as a copy while a part of it is written, and a function without a `return`).
- **Corrected:** a struct with a `str[6]` in it and a `str[9]` were taken for different places, although a pointer can lead from one to the other.

**Formats, `{n:D5}` and `{n:X4}`** (D273, D293, 2026-12-30).

- **For the lexer, `X4` is a name.** `parse_format` takes it apart. A `:` belongs to the `?` in front of it, so there is no question which one begins a format.
- **The checker** adds the letter to the name, and the number becomes a second argument. Nothing else is new: in lowering, it is a call as before.
- **Constants** are written by the compiler, `{42:X4}`, with any number of digits. This is the only place where it knows what `D` and `X` mean. In front of a negative number in `X`, there are only more ones, so `{-42:X4}` is `FFD6`, although -42 is an `i8`.
- **Library:** eight functions, in ZC and for the Z80. `format_u16_D` in assembly counts the digits by subtracting 10, 90, 900 and 9000, writes the missing zeros and jumps to `format_u16`. `format_u16_X` moves the first zeros out to the left with `ADD HL,HL`. In ZC, `format_u16` calls `format_u16_D` now.
- **Speed** of `mine = $"{n:D5}"` with n = 42: 1280 T, without format 961 T; `{n:X4}` 881 T. In ZC 12,193, 10,274 and 7903 T.
- **Tested:** all 65,536 numbers in all formats, with different numbers of digits, also in places that are too small; 2000 random programs; eight breaks on purpose, all found. Tapes of existing programs are the same, byte for byte.

**Width, `{n,5}` and `{n,-5}`** (D292, D294, D295, 2026-12-30).

- **Checker:** `apply_width` in `checker/strings/interpolation.rs` puts an `AlignedString` around the value, with the type `str[width + 1]`. A constant and a `char` get their spaces here. `find_least_length` in `concatenation.rs` adds up what is certain, for the error of D294; a `char` counts there now, too, so `"abc" + c` in a `str[4]` is an error.
- **Lowering:** `write_aligned` in `lowering/strings.rs` writes the value into a field of width + 1 bytes and moves it, and the next piece begins at a known distance. Where the field may not fit, `add_aligned` makes it in a buffer without a name first, and `append_str` or `append_str_or_stars` (stars) copies it.
- **Two new steps,** `align_str_right(position, size, width)` and `align_str_left(position, size)`. What the value left says how many spaces are missing, so no length is calculated. The Z80 moves the characters with `LDDR`.
- **Speed** of `mine = $"{n,5}"` with n = 42: 1376 T, `{n,-5}` 1227 T, `{n,8:X4}` 1367 T; without a width 961 T. In ZC 13,449, 11,483, 12,244 and 10,274 T.
- **Tested:** all lengths and widths with both libraries, 4000 random programs, eight breaks on purpose, all found. Tapes of existing programs are the same, byte for byte.
- **Values further inside,** as in `{$"{n}!",5}` and `{is_on ? $"{n}" : "x"}`: `find_overflow` and `find_cut_value` look for them, so stars and `C1012` see them, too. Such a piece becomes stars as a whole. A `[careful]` function gets a place of its own with a width, too.
- **Not covered:** `C1012` says nothing about a constant number that is cut off, `{name}{12345}`, because it is an ordinary piece of the string by then.
- **Idea for step 11:** `{n:X4}` always has 4 characters, so `{n,8:X4}` could have constant spaces.

**Strings in pieces, part 1** (D266 to D270, 2026-12-30): `show("hello")` and `show(name)` for a parameter `str_callback`.

- **Checker:** `checker/strings/pieces.rs`. `is_piece_type` looks at the types of the parameter's function; attributes such as `[register]` are not possible there. A string argument becomes `StringPieces` around a `const str`. So everything that can be a `const str` works, also `$"..."` through its buffer. Only arguments, as the callback ends with the statement.
- **Lowering:** a constant is data with `DataPart::Callback` in front, 3 bytes, if the library has `get_const_str_ptr`. Everything else is a new step, `callback get_str_ptr(&name, ...) at &t1`, which writes 6 bytes into a place without a name.
- **Interpreter:** it notes which address is a callback and for which string, and forgets it when the function ends.
- **Generator:** `write_callback`. The library has `get_str_ptr` in both versions, and `get_const_str_ptr` only for the Z80.
- **Costs** with the string `hello`: 742 T more than a parameter `const char*` for a constant, 1003 T for a variable. Most of it is the function that asks: it calls through the pointer twice, for piece 0 and for the end.
- **Tested:** strings of all kinds in 4000 random programs, with both libraries and in the interpreter; eight breaks on purpose, all found. Tapes of existing programs are the same, byte for byte, with the same library.
- **Ideas for step 11:** for a global `str`, the 6 bytes could be in the program, too, and the code that writes them would be gone. The address of `&t1` is calculated twice.

**Strings in pieces, part 2** (2026-12-30): `show($"{name}: {n}!")` without a buffer.

- **Checker:** `is_split` in `checker/strings/pieces.rs`. All pieces have to be simple: constants, characters, numbers, strings in memory. `StringPieces` then has the concatenated string itself and no `const str`, so its length does not matter. When all arguments are known, `verify_string_pieces` looks at them once more.
- **What must not change:** only the address of a string variable is stored. A call, or an assignment that can store a character, behind it in the string or in a later argument, leads to a buffer; so does a parameter that can write to it. The search for this is that of D288, `is_named`. A `const str` is left out on purpose: its length is unknown, so the only other choice would be an error.
- **Not found**, as with D288: a function that asks for pieces and changes a global variable in the string before that.
- **Lowering:** `lowering/pieces.rs` fills the block and builds the hidden function directly in intermediate code, `print_line.1.pieces`. `translate_function` returns it with the function. It goes where the constants of the function go.
- **Interpreter:** a callback has the name of a function and its first value. Only `get_str_ptr` and `get_const_str_ptr` are carried out by the interpreter itself.
- **Generator:** nothing new. The hidden function is one like any other.
- **Costs:** 500 to 700 T more for each piece than with a buffer. Most of it is the frame of the hidden function, the `switch` with one comparison after the other, and values that go through the frame.
- **Tested:** `gather` in the random programs, with functions that change a string at the wrong moment; twelve breaks on purpose, all found. Tapes of programs without such strings are the same, byte for byte.
- **Ideas for step 11:** making the characters of a number only once if the string is gone through twice, where the stack has space for it (D299); one hidden function for equal strings; a table instead of comparisons.

**Strings in pieces, part 3** (2026-12-30): everything in `{}`, and copies only of what can change. This replaces some of part 2.

- **Checker:** each `$"..."` and `a + b` for such a parameter is given in pieces; `is_split` is gone. `copy_changed` goes through the pieces from the last one to the first, collects what is calculated behind each, and puts a `Copy` around a string or struct that this can change. It also looks into widths and behind `? :`. `TypedKind::Copy` was `StringCopy`; it can have a struct now.
- **Strings and structs are different:** `entry.n++` changes a struct, but no string. For a struct, each assignment to anything but a plain variable counts.
- **Lowering:** `store_piece` stores the values of a piece in the block, and builds the same piece again with pointers into the block instead of the values. The hidden function is a `Translator` like any other that gets these pieces. So widths, stars, formats and strings inside of strings need no code of their own, and the separate writer of part 2 is gone.
- **Found by the random programs:** in `{(is_on ? $"{n}" : "x"),1}`, the block only has an address, so the stars were forgotten. The piece keeps its `FormattedValue` now.
- **Costs:** see [zc-strings](../../zc-strings.md). Against the expectation, pieces do not save stack for short strings: what makes the characters runs below the function that asks for them. The first measurements, with a small function that asks, made this look worse than it is with `print` of the ROM. What pieces really cost is program, 17 to 230 bytes for each string.
- **Tested:** the random programs have all kinds of pieces now, and what changes them directly behind them; twelve breaks on purpose. A second list of them was needed, as the first random programs were too tame.

**A buffer or pieces** (D300, 2026-12-30): `checker/strings/costs.rs` counts, `target/z80/costs.rs` decides (D301).

- **The rule:** a buffer if the length is known, at most 255 bytes, and `size - values - longest written piece <= 35 + 45 * values + 25 * written pieces`, but pieces if there is neither a value nor a written piece. On the left is the stack that pieces save, on the right the program that they cost. The numbers come from about 30 measured strings, and were measured again after the callbacks became shorter; the 35 was 20 before.
- **In the checker,** because a buffer needs no copies of what can change. `verify_string_pieces` makes the pieces with their copies first, compares, and takes the original string for the buffer.
- **Without `get_str_ptr`** in the library, it stays pieces, so the rule causes no new error.
- **Measured** before and after, with `print` of the ROM: `$"Score {n}"` 20640 and 19343 T, 64 and 68 bytes of stack, 814 and 711 bytes of program.
- **Tested:** the limit of 16 kinds of pieces to the character; the stack against what lowering makes; random programs, more than half of the strings with a piece of unknown length, so that pieces are still tested; ten breaks on purpose. One was only found after another test: an address with a changing index that counted as fixed.
- **An idea:** a table for each string and one function in the library that goes through it, instead of a hidden function for each string.

**Strings in pieces, part 4** (2026-12-30): `print` and `print_at` in `library/z80/spectrum/basic48/rom.zc` take a `str_callback` (D267).

- **In assembly,** 26 and 12 bytes. In ZC, a `print` with pieces would need about 150. `rom.zc` imports `<strings.zc>` now, so `str_callback` and the other names there are taken in each program that prints.
- **Examples:** `print_centered` passes its `get_piece` on to `print_at`. In `scores.zc`, `name` was a `char[8]` and is a `str[8]`, as a `char*` is no string without a cast.
- **Size of the examples,** before and after: `centered` 1054 and 908 bytes, `game` 3910 and 3843, `months` 568 and 537, `numbers` 920 and 880, `scores` 1148 and 1096, `text` 595 and 534. Only `people` is larger, 1917 and 2233: it prints ten strings from memory, and each one needs 31 bytes more. The next step improves this.
- **Tested** on the Spectrum: `verify_print` with all kinds of strings, a function of the program as a `str_callback`, and one that passes its `str_callback` on; `verify_centered`; six breaks on purpose, all found.

**Shorter callbacks** (2026-12-30), agreed with the owner after part 4.

- **A string that is always at the same address** has its callback in the program: `add_fixed_callback` in `lowering/addresses.rs`, a new `DataPart::Jump`. Two calls with the same string share it, unless their constants go to different sections. `print(name)` twice: 551 and 497 bytes, 42 and 36 bytes of stack.
- **A string in pieces with nothing in its block** needs no block. The hidden function gets only the number, so it is an ordinary `str_callback`, and its address is passed directly. `$"{name}!"` with a `name` outside of functions: 560 and 541 bytes, 58 and 36 bytes of stack.
- **All others:** `store_str` in `library/z80/strings.zc` writes the 6 bytes. `operators` makes a call of the step if the program has the function and at least two such steps. Ten bytes less for each one, 17 once. `print(l)` three times: 602 and 589 bytes. The interpreter still sees the step.
- **Size of the examples:** `people` 2233 and 2126 bytes, `centered` 908 and 873; the others are the same.
- **Tested:** 4000 random programs; the routine with all registers; ten breaks on purpose. Three were only found after more tests, and one is harmless.

**`#pragma strbuffer(library)`** (D281, D289, 2026-12-30). Only second buffers, not those without a name.

- **Two more string steps,** `reserve_str` and `release_str`, around the ones that were there. As for all string steps, `operators` makes the calls, and `C0815` names the file to import. The interpreter has its own memory for them, so it is a second opinion.
- **One place in lowering:** `write_whole_string`. The address of the buffer is a variable now and not a place in the frame.
- **A size that only the running program knows** is possible, so `text = "[" + text + ']'` with a parameter `str text` is no error there.
- **`release_str` gets the address,** not the size: a stack only has to store it, and a heap could not do anything with a size.
- **Library:** `strbuffer.zc` for all processors and for the Z80; `errors.zc` with `stop_out_of_memory`, found by the search for platforms: `RST 8` with the original ROM, address 0 otherwise.
- **A gap found:** `zasm` does not know an `extern` function that only `asm` mentions, as the writer leaves it out. So `z80/errors.zc` has a function with `JP 0`. The same was true for `#define` and for numbers in a `const`. Closed with 9e-1; the function in `errors.zc` is still as it was.
- **Measured** (stack: the deepest point of the whole program):

| Statement | Stack | Library |
|---|---|---|
| `mine = "a" + wrap(mine);` | 1499 T, 40 bytes | 1808 T, 23 bytes |
| `mine += mine;` | 1001 T, 29 bytes | 1221 T, 11 bytes |
| `mine = "a" + mine; big = "a" + big; mine = "a" + mine;` with a `str[100] big` | 1901 T, 107 bytes (147 before D286) | 2827 T, 10 bytes |

**Buffers that end with their statement** (D286, 2026-12-30).

- **Lowering** knows the order, so it only writes down two facts for an `Item`: `is_temporary`, and `previous`, the one before it in the same statement. `begin_statement` forgets the last one, also for the condition of an `if`, `else if` or loop. Nothing has to be found out afterwards, as with `liveness`: an address can travel anywhere, but not longer than the statement.
- **The frame** puts each one below its `previous`, or at the common top. All steps are the same as before, only the places are different.
- **The interpreter** still gives each buffer memory of its own. So the comparison with the emulator shows buffers that share a place by mistake.
- **`C1011`** for a variable, an element or a field of the type `const str` or a pointer that gets the address of a string or struct that was calculated. Not found: an address that goes through a cast to a number, or that a called function stores.
- **Tested:** 2000 random programs without a difference; a program with conditions, both kinds of loops, `switch` and several buffers in a statement; six breaks on purpose, all found, two of them only by the test of the frame, because they only waste memory.

**The simple rule (D288, 2026-12-30), measured.** T-states with today's compiler and the one before it, texts of 3 characters:

| | Before | Now |
|---|---|---|
| `line = "a" + wrap(other)` | 1004 | 1004 |
| `line = "a" + hello()`, where `hello` reads a global text | 2349 | 1030 |
| `line = $"{next()}{next()}"`, where `next` changes a global number | 2900 | 2388 |
| `goal = "I am " + wrap(text) + "."` with a parameter `goal` | 2307 | 2049 |
| `line = "a" + wrap(line)` | 1555 | 1499 |
| `line = $"Length {measure(line)}"` | 2474 | 2871 |

Only the last one is slower and 34 bytes longer: a byte for the number would be enough, but it gets a second buffer like all others. An idea for the optimizer.

**Tested:** about 2300 random programs with both libraries, on the emulator and in the interpreter, without a difference. They leave out functions that read the target in a hidden way. Eight breaks on purpose, all found: six by the random programs, two only by unit tests (an index that names the target, and the trap with short functions).

### Structs and lists (9c-5)

`target/z80/copies.rs`; the steps were there since 6d-2. Textbook knowledge; no source was read. Three things need several bytes at once:

| | Few bytes | More |
|---|---|---|
| Copy, `HL` to `DE` | up to 5: `LDI` for each, 16 T | `LD BC,n`, `LDIR`: 5 T, and 21 T for each |
| Clear | up to 9: `LD (HL),A`, `INC HL`, 13 T for each | store one 0, and `LDIR` copies it to its neighbor, that one to the next |
| To the stack | up to 8: `LD D,(HL)`, `DEC HL`, `LD E,(HL)`, `DEC HL`, `PUSH DE`, 37 T for 2 bytes | move `SP` down, `LDIR` |

The first way is faster but grows with each byte. As with `switch`, it is used while it is at most about twice as large.

- **By value (D124):** the bytes are on the stack in the same order as in memory, among the other arguments that did not fit into registers, the first one of the source at the lowest address. The function uses them there, so they are copied once. The stack has only words, so an odd size gets one more byte at the end, with any value.
- **They take no register,** so all other arguments travel as if they were not there.
- **As a result:** the caller passes an address as the first argument, usually in `HL`, and the function copies the result there. With `in`, only the address travels, too.
- **After the call,** the caller takes everything away: with `POP` up to 4 words, else with `ADD HL,SP` and `LD SP,HL`. If `HL` has the result, it waits in `DE`. If a flag has it, `ADD` would change it, so `POP` is used.
- **The verifier** follows `LDI` and `LDIR` into the frame. All that was known about the bytes there is gone, also the return address if a copy is too long.
- **Limit:** a value on the stack behind more than about 120 bytes of structs is out of reach of `IX`, which is reported as a gap. The structs themselves can have any size.
- **Corrected:** a `const` list in a function, `const u8[3] DAYS = { ... };`, was reported as having no section (`C0813`). Now it goes to the section of its function.
- **Tested** (2026-12-29): the random programs have structs now, with 1 to 34 bytes: copies, lists, pointers, parameters by value and with `in`, results. No difference in 1229 functions on the emulator and in 60 programs against GCC. Six breaks on purpose: the random programs find five, a unit test the sixth. At first they found only three, because the global structs were 0 at the start; now each byte has a random value.

### `switch` (9c-4)

`target/z80/switch.rs`. Textbook knowledge; no source was read. The step has a list of values and blocks (D216), and the generator has two ways:

| | Comparisons | Table |
|---|---|---|
| How | `CP 4`, `JP Z,.case_4` for each case, in the order of the source | `SUB` the smallest case, compare once with the number of addresses, read the address from the table, `JP (HL)` |
| Time, 8 bits | 17 T for each case before the right one and for itself | 71 to 95 T, always |
| Time, 16 bits | 23 T for a case with another lower byte, 39 T for the right one | 82 to 120 T |
| Bytes | 5 for each case, with 16 bits 11 | 13 to 25, and 2 for each value from the smallest to the largest case |

- **Which one?** The table, if it is faster on average and at most twice as large. For the average, all cases are equally frequent, and all other values together count as one more. Without gaps, that is from 9 cases with 8 bits (10 if the smallest is not 0), and from 6 with 16 bits (8).
- **Values below the smallest case** are very large after `SUB`, so one comparison finds both ends. That is also why numbers with a sign need nothing special.
- **At most 256 addresses,** so that the place in the table fits into 8 bits. With exactly 256, no comparison is needed.
- **The table** is right behind the jump, inside the function, as `word .case_1, .case_2, ...`. Gaps have the address of `default`.
- **The verifier** goes on at each label of a table, and reports code that runs into one.
- **Tested** (2026-12-29): the random programs now have `switch` on the emulator, too, with all four types, cases side by side and far from each other. Three runs with 60 programs each: no difference in 1130 functions. They found two mistakes of the first version: `case -3` gave a label that is not allowed, and a label had the same name as a block of a `for` loop. Of five breaks on purpose, they found four; a unit test finds the fifth.
- **Ideas for later:** begin the table at 0 if the smallest case is 1 or 2, which saves `SUB`; a tree of comparisons for many cases with large gaps; several cases side by side with the same block as one comparison of a range.

### Libraries for platforms (9c-3)

`libraries.rs`, `program.rs`, `checker/names.rs`. A library can have several versions of a file. Each directory has what works for everything below it:

| Directory | For |
|---|---|
| `library/generic` | every processor |
| `library/z80` | every Z80 |
| `library/z80/spectrum` | the machine, with any ROM |
| `library/z80/spectrum/basic48` | the original ROM |

`--platform z80/spectrum/basic48` begins at the last one and goes up to `generic`; the first hit counts. The `-L` directory itself is searched last. With several `-L`, all this is done for one after the other. Without `--platform`, only `generic` and the directory itself are searched. A platform that no library has is a mistake on the command line.

- **Short name,** `<multiply.zc>`: the version for the platform. **Full path,** `<generic/multiply.zc>`: always this one.
- **The file is what a platform replaces,** never a single function. So libraries consist of small files: `arithmetic.zc` only imports `multiply.zc` and `divide.zc`, and a platform can have only one of them.
- **Files of our library** import others only by short names. So every file of a program gets the same version. All versions of a file offer the same functions with the same types; registers can differ. More functions belong in another file. `crates/zcc/tests/integration/library.rs` checks all this.
- **Two versions in one program** are one message, `C0903`, if they have a name in common. It says who imports them.
- **Another version for the whole program:** a file `multiply.zc` with the line `import <generic/multiply.zc>;` in a directory of its own, and `-L` with this directory first.
- **Files in `"..."`** are searched beside the file with the import, as before (D114).

### `*`, `/` and `%` (9c-1)

The Z80 has no instruction for them. `operators.rs` replaces them by calls of functions with fixed names (D128), after lowering and before the generator:

| Step | Call |
|---|---|
| `t = a * b` | `multiply_u8` or `multiply_u16`, also for `i8` and `i16`: the lower bits of a product are the same with and without a sign |
| `t = a / b` | `t, - = call divide_u16(a, b)`; the rest is not needed |
| `t = a % b` | `-, t = call divide_u16(a, b)`; the quotient is not needed |

- **Why there?** The interpreter still sees the operators, and is the measure for everything behind it. The generator only sees calls, which it can do already.
- **Where do the functions come from?** `import <arithmetic.zc>;` with `-L library`. For the Z80, these are `naked` functions. A program can have its own instead. Without one, `C0815` says what to import.
- **Only what is used:** functions of a library are written as `optional proc`, and `zasm` leaves out those that nobody names, also in `asm`. A file is one of a library if it was found with `<...>`, or if a file of a library imports it.
- **A product with a constant** needs no function. `a * 10` is `((a * 2) * 2 + a) * 2`, four additions with 8 bits. Indexes of arrays are such products. The difference of two pointers is a shift if the size is a power of 2.
- **`naked` functions:** the text of their `asm` goes to `zasm` line by line, with the number of each line for the debugger. The verifier leaves them out.

**The algorithms** are explained in the file. Both are what one does on paper, with bits; textbook knowledge, no source was read. The loops with 8 bits are written out, because `DJNZ` would cost 13 T in each round.

| Function | Average | Bytes |
|---|---|---|
| `multiply_u8` | 206 T | 51 |
| `multiply_u16` | 443 T | 90 |
| `divide_u8` | 308 T | 85 |
| `divide_i8` | 437 T | 35, and `divide_u8` |
| `divide_u16` | 1127 T | 40 |
| `divide_i16` | 1282 T | 47, and `divide_u16` |

Measured with all pairs of bytes, and with 60,000 pairs of words of which two thirds have a small value on one side.

**The same without assembly** (asked by the owner, 2026-12-28): `library/generic` has the same algorithms in plain ZC. Without `--platform`, they are taken instead. This is a measure for the optimizer:

| Function | Pure ZC | By hand | Factor | Bytes, pure / by hand |
|---|---|---|---|---|
| `multiply_u8` | 2838 T | 206 T | 13.8 | 111 / 51 |
| `multiply_u16` | 7667 T | 443 T | 17.3 | 203 / 90 |
| `divide_u8` | 5026 T | 308 T | 16.3 | 187 / 85 |
| `divide_i8` | 6105 T | 437 T | 14.0 | 257 / 35 |
| `divide_u16` | 13224 T | 1127 T | 11.7 | 333 / 40 |
| `divide_i16` | 14830 T | 1282 T | 11.6 | 387 / 47 |

One round of `multiply_u8` takes 322 T on average, of which 218 T are `LD` with `(IX+d)`. With all four variables in registers, the same loop could be `ADD A,A`, `BIT 7,C`, `JR Z`, `ADD A,L`, `SLA C`, `DJNZ`: 45 T, so about 400 T in total. What is left then is the carry, which ZC does not know, and the loop that is written out by hand.

The owner keeps both versions, to see what the optimizer makes of the pure one (2026-12-28). Proposed order, not confirmed yet, with `multiply_u8` measured after each step:

1. Small repairs: no jump to the next line, no value that is stored and loaded again at once, `SUB 1` instead of loading `B` first.
2. Variables in registers.
3. Instructions of the Z80 for special cases: `DJNZ`, `BIT`.

- **Division by 0** is not noticed: the quotient has 1 in all bits, and the rest is the first value.
- **Tested** (2026-12-28): `crates/zcc/tests/integration/arithmetic.rs` compares all functions with Rust, for all 65,536 pairs with 8 bits. The random programs now use `*`, `/` and `%` on the emulator, too.

Questions for the owner:

1. One function for `/` and `%`, called `divide_u16`, with the rest as `out`? It is my choice, because the division finds both anyway. The other way: `remainder_u16` as a function of its own.
2. What should a division by 0 do? C# throws an exception. A check costs about 11 T for each division with 8 bits.
3. For the optimizer (step 11): `x / 8` and `x % 8` of numbers without a sign as shift and `AND`; `a / b` and `a % b` together with one call; `(u16)a * b` of two bytes with 8 rounds instead of 16.

## Registers

**1. Basic path (`-O0`), always correct.** Every variable has its place in memory. A step loads its values into
`A`, `HL` or `DE`, calculates, and stores the result. Between two statements nothing is in a register, so nothing can be
destroyed, and nothing has to be saved around a call or an `asm` block.

**2. One table of effects.** Done (8a), `crates/zasm/src/target/z80/effects.rs`. For each instruction: which parts of the processor it reads and which it
changes. A part is a register with 8 bits or one flag, also memory, ports and the state of the interrupts, so a set of parts is a number. `find_effects("ADD HL,DE")`
takes a text, so it works for the instructions of `zcc` and for those in `asm` blocks. The encoder of `zasm` decides what exists, and the table has only the effects.

- *Reads* means that the result depends on it. `XOR A` reads nothing. *Changes* means that it can be different afterwards. `OR A` does not change `A`.
- `crates/zasm/tests/integration/target/z80/effects.rs` measures the same with the emulator, for all 1144 instructions: 300 random states each, and then each part gets another value. If the outcome differs, the part was read. The table is exact, and the test
  found one mistake in it: `SBC A,A` does not change the carry.
- Without a documented meaning, bits 3 and 5 of `F` are left out. `R` counts all instructions, which is not listed.
- The parts are the same as in `target/z80.rs`, which takes them from here.

**3. The verifier.** Done (8b), `target/z80/verifier.rs`. It changes nothing and always runs before the text for `zasm` is written. The generator puts *claims* between the
instructions: "here `HL` must hold `t1`", "now `HL` has the new `t3`". The verifier follows what each register and each byte of the frame holds:

- `LD`, `EX`, `PUSH`, `POP` move contents, and sums of known numbers are calculated, so that addresses in the frame are known. For all others, the table says what is lost.
- If a variable gets a new value, all copies of the old one are gone.
- Behind a label, only that is known which is the same on all ways to it. Repeated until nothing changes, as with liveness, but forwards.
- Without a claim, it also reports: something below the stack, `SP`, `IX`, `IY` or the return address not as they were at `RET`, and code that runs on behind its end.
- *Example:* with a frame that ignores a conflict, `(a + b) ^ ((a - b) ^ (a & b))` gives "A should hold t1, but it holds t4", without running the program.
- It does not find wrong calculations, such as `ADD` instead of `SUB`. The random programs do. A claim behind a calculation is believed.
- It also believes that no pointer leads to a variable: one whose address is taken has a place in memory of its own.
- `zcc --show contents` writes the contents behind each instruction. It also shows what the optimizer can leave out: values that are loaded although they are still there.
- **Tested** (2026-12-28): 5000 random functions without a false alarm. Mistakes on purpose: left out loads and stores, wrong places, a changed flag, `SP` and `IX` not restored, a value that is lost only in the second round of a loop.

**4. Which values are still needed?** (liveness analysis) Go through the function backwards. A value is needed from
its last reading back to the place where it is written. Loops need several rounds until nothing changes. This
answers "what must survive this call?".

**5. Who gets a register?** Two values that are needed at the same time cannot share one. Values are taken in the order of
their gain: accesses x T-states saved, x 10 for each loop around them, divided by the length of the time they are
needed. Each gets the free register that is cheapest for it, `B` for `DJNZ` for example. The rest stays in memory. A hint is
taken first. The factor 10 is a common rule of thumb, to be measured.

**6. Around calls and `asm`.** Only what is needed afterwards *and* is changed there is saved. For ZC functions the changed
registers are known, from the called ones upwards; with recursion or a call through a pointer, all count.

First only `BC` for variables, while `A`, `HL` and `DE` calculate. That is easy to follow, and we see what it brings before
all registers take part.

| Way to keep 16 bits | Save | Restore | Bytes |
|---|---|---|---|
| `PUSH BC`, `POP BC` | 11 T | 10 T | 2 |
| stack frame, `(IX+d)` | 38 T | 38 T | 12 |
| fixed address, `(nn)`, `HL` | 16 T | 16 T | 6 |
| `(nn)`, `BC` | 20 T | 20 T | 8 |
| another pair, `LD D,B` and `LD E,C` | 8 T | 8 T | 4 |

**Where the ideas come from**

| Idea | Source |
|---|---|
| Registers as colors of a graph, values that meet get different ones | Chaitin and others, 1981 |
| Order by gain, divided by the length | Chow and Hennessy, *The priority-based coloring approach to register allocation*, 1990 |
| Simpler alternative: go through the function once from start to end | Poletto and Sarkar, *Linear scan register allocation*, 1999. Built for fast compiling, which we do not need |
| Best possible result for few, irregular registers such as those of the Z80 | Krause, *Optimal register allocation in polynomial time*, 2013, used in SDCC. A later alternative for 5 |
| Liveness, going backwards | textbook knowledge |
| One table for `zcc` and `asm` blocks, comparison with the emulator | our plan; such checks are not new, but no source was used |
| Following contents forwards, and only keeping what all ways agree on | textbook knowledge (data-flow analysis, abstract interpretation) |

Only summaries of web searches were read so far, not the papers. No code is copied from SDCC.

### What each function changes

Found from the bottom of the call tree upwards: what the function changes itself, plus what its called functions change, minus
what it saves and restores.

- **Recursion:** begin with "nothing" for each function of the circle, add up, and repeat until nothing changes. A recursive
  function changes the registers of its own variables, so these are saved around the inner call if they are still needed.
  A value that no level writes, such as a parameter passed on unchanged in its register, needs no saving.
- **Function pointers:** `zcc` sees the whole program. Only functions whose address is taken somewhere, with the same
  parameters and result, can be behind the pointer; the sum of their changes counts. If the address can come from
  elsewhere (`extern`, a number, `asm`), all registers count.
- **Interrupt routines** are not called by anyone, so they have to save everything they change.

### Description of a target

A target is mainly a table. For each simple step, it lists the ways to do it:

| Step | Inputs | Result | Changes | T | Bytes |
|---|---|---|---|---|---|
| add 8 bits | `A`, and one of `B C D E H L` | `A` | flags | 4 | 1 |
| add 8 bits | `A`, `(HL)` | `A` | flags | 7 | 1 |
| add 1 to 8 bits | one of `A B C D E H L` | the same | flags | 4 | 1 |
| add 16 bits | `HL`, and `BC` or `DE` | `HL` | flags | 11 | 1 |
| count down and jump | `B` | `B` | nothing | 13 or 8 | 2 |

- Also: registers with their size and what they overlap (`H` and `L` are `HL`), and the cost of moving a value between two places.
- This answers "what can be done with a register" without rules in the program: the optimizer adds up the cost of
  the ways and moves, and takes the cheapest.
- No simulator is needed for straight code: `target/z80/timing.rs` of `zasm` already gives the T-states of each instruction, and they
  just add up. Loops need the number of rounds, which is known or estimated.
- Trying all variants is possible for short sequences, on the PC and in advance; the results become fixed rules. See
  [optimizations](optimizations.md).
- Ideas: tables of patterns with costs, and the cheapest cover of an expression: Fraser, Hanson and Proebsting, *Engineering
  a simple, efficient code-generator generator*, 1992. Trying all sequences: Massalin, *Superoptimizer*, 1987, for the 68020.

### A target without registers

Possible: the intermediate code has variables and values, no registers. For `a = b + c`, a stack machine gets
`push b`, `push c`, `add`, `pop a`. Its generator is the simplest of all, and the register steps are left out.

Idea: a small interpreter for the intermediate code as a first "target". Then steps 1 to 6 can be tested with running
programs before there is any Z80 code, and later both must give the same results.

## Inline assembly

Names are built (9e-1, see below). The registers are for step 11:

- `zcc` reads a block with the parser of `zasm`, to find the registers it changes. It takes the sum over all
  instructions and does not follow jumps. Only names are changed in the text.
- `CALL` of a known function counts with its `changes`; an unknown one, a macro or `JP (HL)` counts as everything.
- `PUSH BC` ... `POP BC` inside a block still counts as changed. `[destroys(A)] asm { ... }` corrects this.
- Whether the code is right is not checked.

## Constants

Settled: `#define NAME EXPRESSION` is a number, not text.

- The value is calculated once: after `#define SIZE 2 * 3` and `#define BIG SIZE * 2`, `BIG` is 12. No `;` at the end.
- Without a value it is 1, for `#ifdef DEBUG`, as with `-D DEBUG`.
- The name is taken: a variable, function or second `#define` with this name is an error.
- Calculated with 64 bits and a sign. It is an error if the value does not fit where it is used. `zasm`
  has 32 bits, which is not enough for an unsigned 32-bit number.
- Floating-point constants come with phase 5b. They would be calculated as `f64` and rounded once, when used.
- The calculation is the same as in `expression.rs` of `zasm`; the tree is a different one, as ZC has types.

What *must* be known when compiling, such as array sizes, `#if`, `case` and start values of `const`, uses only operators,
constants, `sizeof` and constant functions (D99), at every level. Everything else is calculated by the program at `-O0`.

## Warnings and pragmas

| Where | Example | Valid for |
|---|---|---|
| Command line | `-Werror=C1103`, `-Wno-C1103`, `-Werror` for all | everything |
| `#pragma` | `#pragma warning(C1103, error)`; also `on`, `off`, `default` | from here to the end of the file, like `section` |
| Attribute | `[warning(C1103, off)]` | one function |

- The nearest one wins: attribute, then pragma, then command line.
- An error cannot be switched off. An unknown pragma gets a warning.
- A register hint for a local variable that cannot be fulfilled is a warning by default.
- `#pragma optimize(size)` could follow the same rules later.

### Rules

All warnings come from rules (D121). A rule is a file in `rules/` with

- its number, name, default level and explanation, from which the manual is checked,
- the result it reads: tree, checked program, intermediate code or instructions,
- a function that goes through this result and returns what it finds.

One list has all rules. After each stage, one loop runs those that read its result:

    for each rule of this stage:
        if it is off everywhere: skip it
        for each finding:
            level = attribute, pragma or command line, for the place of the finding
            report it as error or warning, or drop it

- A pragma holds for places, so a rule may have to run even if it is off in one file.
- Rules change nothing. Leaving one out never changes the program.
- *Errors* stay in the stages: with a wrong type or an unknown name, the stage itself cannot go on.
- A stage that knows something, such as a register hint it could not fulfill, only records it as a fact. The rule makes the warning.

| First rules | Reads |
|---|---|
| Global variable that never changes: could be `const`. Not if its address is taken or `asm` names it | checked program |
| Variable, function or `import` that is not used | checked program |
| Bits may be lost in a calculation | checked program |
| Register hint not fulfilled | instructions |
| Slow code (`-Wslow`) | instructions |

This is how checkers such as Clippy for Rust are built: many small rules, each with a level.

## Writer

`target/z80/writer`: a whole program becomes one text, and `zasm` makes the machine code, a tape or a listing from it. `results` calls it as a library (D232); the part that writes files is shared with the command line of `zasm`.

- **Order:** what is used from outside as `extern NAME = 0x5800`, then each section with its functions and its data. An empty section is left out, since the output would reach to its start.
- **Places** come from the checker: each function, variable and text has its section. A text goes with its function. For a text in the start value of a variable, it is the section for the functions of the file, because the variable may be where nothing can be stored.
- **Names (D235):** first all names that can stay are given, then the others get a `_` until they are free: `a` becomes `a_`, `f.count` becomes `f_count`. Sections are included, because `zasm` has one list for all names. `equ` is also renamed, since `proc equ` would be a constant called `proc`.
- **Lines:** `line "PATH", N` in front of the code of each source line, with the whole path. The debugger goes through these lines.
- **Variables:** with `--debug-file`, `debug_type` and `debug_variable` tell the debugger types and places, see "Local variables of ZC" in [debugger](debugger.md).
- **Mistakes** that only matter now: no section (D192) and an `extern` without an address (D208), both `C0813`, and a tape without `main`, `C0814`. All are reported at once, also gaps. If `zasm` rejects the text, `--assembly` still writes it. A full section is found by `zasm`, too.
- **Start values in `extern` sections (10.4a, D352):** the writer only keeps the order of the table, as the variables of a block have to be directly behind each other. What is in the table is found in `lowering/memory_table`, which knows nothing about the processor: in each `extern` section, the variables that are 0 are one block, and those with values another one. Without a use of the table, the order of the source stays.
  - *Declared in the library* (D354), `<memory_table.zc>`. `zcc` only knows the name and the order of the fields. The checker knows nothing about it: for it, this is an `extern` constant without an address.
  - *Interpreter:* all variables have their start values from the beginning, so that a single function can be tried with `--run`. The version of `set_memory` in ZC runs there, too.
  - *Kept, but not used:* `target/z80/initialization` writes instructions for the same blocks. The optimizer could take them if they are shorter than the table.
  - *Not done:* variables with fixed addresses directly behind each other could be one block.
- **Tested** (2026-12-28): 36 random programs with 28,800 calls, with start values of all kinds, went through writer and assembler to the emulator. No difference to the interpreter; a wrong start value on purpose was found. `crates/zcc/tests/integration/spectrum.rs` loads `colors.zc` from a tape
  in the emulated Spectrum, compares the colors and waits for the `0 OK` of BASIC.
- **Measured:** `colors.zc` has 236 bytes and needs 415,000 T-states to draw the 768 places once, so 540 T for each.

## Placement

See R6 to R8 in [zc_discussion](zc_discussion.md). A static value inside an instruction (`LD A,n`, 7 T instead of 13) is an
optimization, only for code in RAM. Other code that modifies itself is written in `asm`; optimizations may use it later.

## Steps

| Step | Content | To look at |
|---|---|---|
| 1 | Lexer, for the complete language | `--show tokens`, unit tests |
| 2 | Parser for expressions: order of operators | `zcc --expression "a + b * c"` |
| 2a | Colors for `.zc` in the VS Code extension (order set by the owner). Done, see [vscode](vscode.md) | a sample in the editor |
| 3a | Simple statements: assignments, `x++`, calls, variables, `return`, blocks. Done | `zcc --statement "x += 2;"` |
| 3b | `if`, loops, `switch`, `asm`. Done | `zcc --statement` with the loop of `game.zc` |
| 3c | Functions, parameters, attributes, `extern`, global variables. Done | `zcc --show tree library/z80/spectrum/basic48/rom.zc -L library` |
| 3d | `struct`, `enum`, `typedef`, `section`, `import`, `use section`. Done | `zcc --show tree`, the samples as trees |
| 3e | Going on after a mistake. Done | `zcc examples/messages.zc` |
| 4a | Calculating constants. Done | `zcc -D SIZE=4 --value "SIZE * 2 + 1"` |
| 4b | `#define`, `#pragma warning`. Done | `zcc --show tree examples/conditions.zc` |
| 4c | `#if`, `#elif`, `#ifdef`, `#else`, `#endif`. Done | the same with `-D LIVES=9 -D DEBUG` |
| 4d | `import`. Done | `zcc --show tree -L examples/circle/library examples/circle/ping.zc` |
| 4e | `#` lines in the grammar and its test, colors. Done | [zc-grammar](../../zc-grammar.md), `cargo test -p zcc grammar:: -- --nocapture` |
| 5a | Names of the whole program; `char` and the reserved words. Done | `zcc --show names examples/z80/spectrum/basic48/game.zc` |
| 5b | Types, sizes, constants. Done | the same, and `examples/names.zc` |
| 5c | Local names. Done | the same |
| 5d | Types of expressions, conversions, warnings, `#pragma wide`, constant functions; also conditions, arguments and values of `return`. Done | `zcc --show types examples/types.zc` |
| 5e | Statements: `switch`, places of jumps, code that is never reached, missing `return`, variables without a value; three pragmas. Done | `zcc examples/statements.zc` |
| 5f-1 | A list of all attributes. Done | `zcc examples/z80/attributes.zc` |
| 5f-2 | Sections, `[noreturn]`, general rules of `[interrupt]`. Done | `zcc --show names examples/z80/spectrum/sections.zc` |
| 5f-3 | Registers of the target. Done | `zcc examples/z80/registers.zc` |
| 5f-4 | Rules between attributes. Done | `zcc examples/z80/combinations.zc` |
| 6a | The checker keeps the statements with their typed expressions. Done | `zcc --show types examples/z80/spectrum/basic48/game.zc` |
| 6b | Lowering of assignments, calculations, `return`; the interpreter. Done | `zcc --show intermediate examples/steps.zc`, `--run "mix(1, 6)"` |
| 6c | Conditions, loops, `switch`. Done | the same, `--run "count_bits(5)"` |
| 6d-1 | Addresses: global and `static` variables, pointers, arrays, start values. Done | `zcc --show intermediate examples/memory.zc`, `--run "find_largest()"` |
| 6d-2 | Structs, copying them, start values of arrays and structs in functions. Done | `zcc --show intermediate examples/structures.zc`, `--run "move_all(3)"` |
| 6e-1 | Calls: arguments, results, structs. Done | `zcc --show intermediate examples/calls.zc`, `--run "add_digits(1234)"` |
| 6e-2 | Operators of structs, `[atreturnaddress]`, `asm`, `[careful]`. Done | `zcc --show intermediate examples/z80/foreign.zc`, `--run "is_in_front()"` |
| 6e-3 | Function pointers. Done | `zcc --show intermediate examples/z80/spectrum/basic48/pointers.zc`, `--run "calculate(1, 9, 5)"`; `zcc examples/z80/function_types.zc` |
| 7a | Z80 generator: stack frame, parameters, calculations, memory. Done | `zcc --show instructions examples/z80/spectrum/instructions.zc` |
| 7b | Comparisons and jumps. Done | the same: `count_bits`, `is_between` |
| 7c | The writer: text for `zasm`, sections, a tape file. Done | `zcc examples/z80/spectrum/colors.zc --tap FILE`, then `tape run FILE` in the debugger |
| 7c+ | Debugging in `zdb`: lines of the source, `variables`, `print`. Done | [debugger](../../debugger.md#zc-programs) |
| 4j | The same in VS Code: building, breakpoints, variables. Written | `F5` on `colors.zc`, see [vscode](vscode.md) |
| 7d | Random programs as a test; values share places in the frame. Done | `cargo test -p zcc random::`; `combine` in `zcc --show instructions examples/z80/spectrum/instructions.zc` |
| 8a | Table of effects, compared with the emulator. Done | `cargo test -p zasm effects::` |
| 8b | The verifier. Done | `zcc --show contents examples/z80/spectrum/instructions.zc` |
| 9a | Calls between functions: arguments, several results, recursion. Done | `zcc examples/z80/spectrum/basic48/triangles.zc --tap FILE`; `draw_triangle` with `--show instructions` |
| 9b | `[register]`, `[returns]`, `[stack]`, `[destroys]`: routines of the ROM. Done | `zcc examples/z80/spectrum/basic48/text.zc -L library --platform z80/spectrum/basic48 --tap FILE`: text on the screen |
| 9c-1 | `*`, `/`, `%`, with `import <arithmetic.zc>`; `naked` functions. Done | `zcc examples/z80/spectrum/basic48/numbers.zc -L library --platform z80/spectrum/basic48 --tap FILE` |
| 9c-2 | Calls through function pointers. Done | `zcc examples/z80/spectrum/basic48/curves.zc -L library --platform z80/spectrum/basic48 --tap FILE` |
| 9c-3 | Libraries for platforms. Done | `zcc examples/z80/spectrum/basic48/numbers.zc -L library --sizes`, then the same with `--platform z80/spectrum/basic48` |
| 9c-4 | `switch`: comparisons or a table (D216). Done | `zcc examples/z80/spectrum/basic48/months.zc -L library --platform z80/spectrum/basic48 --show instructions`; the same with `--tap FILE`; `game.zc` can be played |
| 9c-5 | Structs and lists: copying, by value, as results. Done | `zcc examples/z80/spectrum/basic48/scores.zc -L library --platform z80/spectrum/basic48 --show instructions`; the same with `--tap FILE` |
| 9c-6 | Texts: `str`, in five steps (see [zc_strings](zc_strings.md)). Steps 1 to 3, the types, the hidden sizes, and copying, joining and comparing, step 4, values in strings and `print` in pieces, and step 5, strings in the debugger. Done | `zcc examples/z80/spectrum/basic48/people.zc -L library --platform z80/spectrum/basic48 --tap FILE` |
| 9d | The table of places for variables, `pinned`, `register` (D239, D242), one after the other | the same programs with `--locals` |
| 9e-1 | `asm` in normal functions, see below. Done | `zcc examples/z80/spectrum/speaker.zc --tap FILE`; the same with `--show instructions` |
| 9e-2 | The second set of registers in attributes of `extern` and `naked` functions, see below. Done | `zcc examples/z80/spectrum/bars.zc --show contents`; the same with `--tap FILE` |
| 9e-3 | `naked inline` functions, and `naked` as a word instead of an attribute, see below. Done | `zcc examples/z80/spectrum/stripes.zc --show contents`; the same with `--tap` |
| later | `[atreturnaddress]`: put off by the owner (2027-01-01) | `calls.zc`, `pointers.zc`, `line_editor.zc` |
| 10.1 | `[destroys]` and `[restores]` instead of `[changes]`, see below. Done | `zcc examples/z80/registers.zc`, `zcc examples/z80/function_types.zc` for the messages; `zcc examples/z80/spectrum/stripes.zc --show contents` |
| 10.2 | `[at]` without `extern`, see below. Done | `zcc examples/z80/spectrum/basic48/ticks.zc -L library --platform z80/spectrum/basic48 --listing FILE`; the same with `--tap` |
| 10.3 | `extern section` instead of `noload` (D346): variables in it get addresses, nothing is stored. Done | `zcc examples/z80/spectrum/second_screen.zc -L library --platform z80/spectrum --tap FILE` |
| 10.4a | `MEMORY_TABLE` and `set_memory` for variables in `extern` sections (D352). Done | `zcc examples/z80/spectrum/line_editor.zc -L library --platform z80/spectrum --assembly FILE`, and there the end of the section `ROM` |
| 10.4b | A ROM begins with `reboot` (then `start`) and goes on with `boot`, see [zc_rom](zc_rom.md). Done | `zcc examples/z80/spectrum/line_editor.zc -L library --platform z80/spectrum --output target/editor.rom`, then `spectrum48 --rom target/editor.rom --display web` |
| 10.4c | `<boot.zc>` in the library: what the hardware jumps to (D355, D356). Done | the same as 10.4b; `--listing FILE` shows the addresses |
| 10.4d | `[interrupt]` in three steps (D357 to D362): `place ..., jump` in `zasm`, done; registers, the end and inherited attributes in `zcc`, done; the library and an example, open | `zcc FILE --assembly FILE` with the example in [zc_rom](zc_rom.md#interrupt-functions-interrupt) |
| 10.5 | Normal `inline` functions are inserted, and their address can be taken (D342) | code before and after |
| after 10.5 | Banks: first discuss the block `bank (NAME) { }` with the owner, see [zc_banks](zc_banks.md#agenda-the-block-bank-name--) | the samples run |
| after 10 | Switching banks with function pointers, see below | an example for the 128 |
| 11 | Optimizations one by one, registers first | code before and after |

`game.zc` and other programs in `examples/z80/spectrum` also need `-L library --platform z80/spectrum/basic48`.

**Before step 11: three places for local variables (D239).** `--locals stack|pinned|register`; see [optimizations](optimizations.md#variables-at-fixed-addresses). The default is the stack (D240).

**Done: `print_str` (owner, 2027-01-01, D325).** Prints a string that exists already, without a callback. `print` calls it for each piece, so an `override` of `print_str` changes all output. It has no `[destroys]`, as otherwise only a naked function could be an override.

**Done: printing at a place (owner, 2027-01-01, D333).** `print_at_str(row, column, text)` for strings that exist already, and `set_cursor(row, column)` for everything else, in front of any `print_*` function. So there is no second version of each.

- *Measured, whole program:* three times `"hello"` at a place, 110 bytes with `print_at` and 73 with `print_at_str`; a `u16`, 223 with `print_at` and `$"{n}"`, 84 with `set_cursor` and `print_u16`.
- `print_at` and `print_at_str` call `set_cursor`. They keep the address of the text on the stack and not in `DE`, which costs one byte more: then an `override` of `set_cursor` can change every register.
- *Examples:* `months` 500 and 455 bytes, `text` 533 and 498, `game` 3845 and 3813. `centered`, which only has `print_at`, 875 and 880.

**To do, low priority: a hint that `print_str` is better (owner, 2027-01-01).** `print("hello")` could give a warning. It changes no code. The compiler must not know the library, so `print` gets an attribute that names the better function. The name of the attribute is open; not `single`, which may be needed for numbers with single precision (owner). Until then, the comment in `rom.zc` says which function prints what.

**Done: less to write in each program (owner, 2027-01-01, D326, D330).** `rom.zc` has `section PROGRAM` with `default`, so a simple program has no section at all. `[size(0x4000)] override section PROGRAM;` changes the attributes that it names, the others stay. `apply_section_overrides` runs behind the attributes of all sections and before they are compared. If a section of the program collides with one of a library, the message is at the one of the program and says how to change the other. Not chosen: a `default` of the program wins silently; a file of its own, `<program.zc>`; only constants in the library.

**To do: `import <strings.zc> use section SLOW;` (owner, 2027-01-01, D327),** together with the [banks](zc_banks.md). Proposed, not decided: an import without it says nothing; two that name different sections are an error; `use section` and `[section]` in the file are stronger; `[at]` always is; files that the imported one imports are not affected.

**Done: an override with only a name (owner, 2027-01-01, D329, D331).** `[section(FAST)] override print_at;` or `[at(0x1234)] override plot;`, without types and without a block, for functions, variables and tables. What is not given stays as it was. In the tree, it is an `Override`; `apply_attribute_overrides` finds what it belongs to, and `find_placement` looks at both attributes one after the other: what the override says, or what was there.

- `[section]` and `[at]` are possible, for `extern` only `[at]`. With a block or without `extern`, both together are possible, too (10.2). `inline` can follow when it is real. Not possible are `[destroys]`, `[register]`, `[returns]`, `naked`, `[noreturn]` and `[interrupt]`: they describe the code, so they belong to it.
- *One word (owner, 2027-01-01):* all of this is called *override*, in the source, in the messages, in the code and in the documentation. Before, there were also "adjustment", "replacement" and "moving".

**Decided: routines behind `RST` are written in assembly (owner, 2027-01-01, D332).** They only exist on the Z80, and ZC should fit other processors later. No attribute for a jump at an address. What is needed is `[at(0x0010)] naked`, which works since step 10.2.

**To discuss: overrides that assembly calls (owner, 2027-01-01).** The owner wants more insight first. The facts:

- `divide_i8` has the signs in `D` and `E` while it calls `divide_u8`. Two versions of `divide_u8` in ZC were tried, both right when called alone. One only uses `u8` variables and leaves `DE` alone: `-9 / 2` is -4, by luck. The other one uses a `u16`: `-9 / 2` is 4.
- There is a second effect: `[destroys]` of `divide_i8` itself is not true any more, so its callers in ZC can go wrong, too. The same for all functions of the library that end with a jump to another one, as `format_u8` does with `format_u16`.
- Today, there is only the warning `C1013`.
- *Ways out:* the compiler saves in the new function what the old one kept, about 21 T and 2 bytes for each pair. Not trivial: with the rest in `L` and a promise for `H`, `PUSH HL` and `POP HL` are wrong. Best with the registers of step 11. Or the assembly of the library relies on nothing, as `print_at` does since D333; that does not help with the second effect. Or such an override is an error again.

**To do as a step of its own: switching banks with function pointers (owner, 2027-01-01).** Each bank begins with the same table of function pointers, in a struct, so that the types are checked. The program calls through the table, whichever bank is visible. The sizes of the functions do not matter, unlike with functions at fixed addresses.

    struct level_entries { draw_callback draw; count_callback count; }
    [section(TABLE_1)] const level_entries LEVEL_1_ENTRIES = { draw_1, count_1 };
    [at(0xC000)] extern const level_entries entries;        // entries.draw(3);

- Compiles today (tried 2027-01-01), but never ran with real banks. The table needs a section of 4 bytes of its own, with the same `file`, because constants stand behind the code of a section. `[at]` without `extern` (10.2) makes this simpler: the table can be at the start of the section.
- To do: an example for the 128 that switches and calls, measure a call, and compare it with the block `bank (NAME) { }`, see [zc_banks](zc_banks.md#agenda-the-block-bank-name--).

**Functions at fixed addresses that collide:** only `zasm` knows the sizes, and it reports bytes at the same address (`Z0607`, tried 2027-01-01). The rest of the section goes around them since step 10.2.

**Done: sections with attributes, and `[!name]` (owner, 2027-01-01, D334, D335).** `[at(0x8000), size(0x4000), default] section PROGRAM;` instead of `section PROGRAM { start = 0x8000; ... }`, which is gone. `[at(0x8100), !default] override section PROGRAM;` changes the address, takes `default` away, and leaves the rest.

- *Attributes:* `at`, `size`, `default`, `readonly`, `variables(RAM)` and `file("level.bin")`, later `bank(3)`. They are in `RULES` in `checker/attributes.rs` as all others. `check_area` in `sections.rs` reads what they say. The message `C0805` is gone; its number stays free.
- *`[!name]`* has no values. It works for every attribute of a section, and for `[at]` and `[section]` at an `override` with only a name. In the tree, an attribute has `is_removed`. `find_attribute` does not see these, `find_removed_attribute` only these.
- *Choices of the agent:* `[!name]` is an error if there is nothing to take away, as an `override` without anything to override. `[section(FAST)] override f;` is an error if `f` has `[at]`, which is stronger: it needs `[!at, section(FAST)]`. Before, `[at]` was dropped without saying so. An `override` without any attribute is an error for sections, too.
- *Lost:* `#if` could be between the entries of a section. It cannot be between attributes, but around the whole declaration.
- *Not a reason:* in `zasm`, `section NAME` alone switches to a section. In ZC, declaring one and using it are different things (owner).

**To do before the work on the compiler ends: capitals (owner, 2027-01-01).** Check what has capitals and what small letters: names of sections, registers, constants, attributes, words behind `#pragma`.

**Found: `pointers.zc` is no whole program (owner, 2027-01-01).** It was written for `--run`, before programs could be translated. It has no `main`, does not import `rom.zc`, so it has no section, and declares `print_char` itself, which collides with that of `rom.zc`. `[atreturnaddress]` in `add_numbers` cannot be translated before 9e. Without this part, a copy with a `main` runs on the emulator (tried). What to do is a question to the owner.

**`asm` in normal functions (9e-1, D336, 2027-01-01).** Built. Answers question 25 of [zc_discussion](zc_discussion.md). The rules are in [zc-grammar](../../zc-grammar.md#asm), the example is `speaker.zc`.

    asm {                                   the target finds the names       target/z80/assembly.rs
        LD   B,(IX+pause)                   the checker says what they are   checker/assembly.rs
    .high:                                  -> text, number, local, name
        DJNZ .high                          lowering finds the variable
    }                                       the generator writes (IX-4)      target/z80/generator.rs

- *Local variables and parameters* are written `(IX+pause)` (owner). `zcc` puts the distance there, `(IX-4)`. Not as a constant for `zasm`: constants are global there, so a second function with `pause` is an error (tried).
- *`(pause)` without `IX`* is an error, `C0816`. Tried with a constant: `zasm` takes -1 for the address 0xFFFF and says nothing.
- *Not chosen:* `(pause)`, for which `zcc` finds the right instruction. `LD B,(nn)` and `INC (nn)` do not exist, so a block could stop working if the variable gets another place.
- *`RET`, `RETI`, `RETN`* are errors except in `naked` functions (owner), as they would take a variable for the return address. A subroutine inside the block is not possible either.
- *`#define`, `const` with numbers, `extern`* can be used by name, which also closes the gap in `naked` functions. The parser takes the numbers of `#define`, because nothing is left of them in the tree.
- *A name that nobody knows* stays. It can be a label of another function. Otherwise `zasm` reports it.
- *Labels:* if a block has `.end`, that of the compiler becomes `.end_`. So the text of the block never changes.
- *Registers:* nothing is kept in a register between statements, so a block can change all but `SP`, `IX` and `IY`. That it leaves these is not checked.
- *The verifier* forgets all other registers and the arrays in the frame. Each variable that the block names has to be at its place before, and has a new value behind it. A test found that a copy (`a = b;`) still counted as equal afterwards.
- *Liveness* asks the block for its variables. Before, all of the function counted.
- *Messages of `zasm`* about a block have the file and line of the ZC source now, also for `naked` functions. Before, they had those of the assembly. The lines were also wrong if the `{` was not in the line of `asm` or its attributes.
- *`C1013`* also finds blocks inside of loops and conditions.
- *Measured* by hand with the speaker, 100 clicks: 537,272 T-states with `asm`, 539,119 with a call of a `naked` function, so 18 for each click. The program has 158 and 156 bytes.
- *Checked:* the tapes of all 11 programs that could be compiled before are the same.
- *A variable that `asm` names* stays in the frame, also with `--locals pinned` and `register` of 9d. No attribute changes that (D338); see 9e-3.
- *Possible, not done:* with the names known, a block could count as setting only the variables that it names, instead of all (D181).

**The second set of registers (9e-2, D130, D132, D213, 2027-01-01).** Built, for arguments and results. The example is `bars.zc`. For `BC' = a`, `A' = b` and `HL = c`:

    EXX
    LD C,(IX-2)      a
    LD B,(IX-1)
    LD A,(IX-3)      b
    EX AF,AF'
    EXX
    LD L,(IX-6)      c
    LD H,(IX-5)
    CALL f

- *`EXX` comes twice* (choice of the agent): 8 T-states and 2 bytes for each call, and the same for results. With one, `HL'` would be lost in every call that has only `BC_`. Now only what an attribute names changes in the second set. `EX AF,AF'` comes once, as nobody needs `A'`.
- *BASIC needs `HL'`.* Tried with `bars.zc`: without the two blocks that save it, the machine hangs when the program returns. `zcc` does not warn about `HL_`.
- *Addresses in the frame* need `HL` and `BC`, so all of them are calculated and pushed first, for both sets.
- *The verifier* follows both sets, and `--show contents` shows them: `BC' = a`.
- *`zasm`* accepts `EX AF,AF_`, and `BC_` and others in lists of registers. In other places, these names are still free.
- *Still missing:* halves of `IX` and `IY` as arguments, and two flags of the same set.

**`naked inline` functions, and the word `naked` (9e-3, D337 to D340, 2027-01-01).** Built. The idea of the owner, instead of attributes for local variables. The rules are in [zc-grammar](../../zc-grammar.md#naked-inline), the example is `stripes.zc`.

- *How:* each used function becomes a macro in front of the sections, `macro inline_wait`, and a call becomes its name. So `zasm` already gives each copy labels of its own, and its messages say where the macro was used. `zcc` puts the line of the ZC source there.
- *In the steps,* it is `insert wait(5)` instead of `call`. The verifier treats both the same: behind it, what `[destroys]` names is gone.
- *Addresses:* `C0817`, for every `inline` function, also by its name in `asm`. It also comes if `zcc` itself needs the address, as for a function that `print` calls through a pointer.
- *`RET` and jumps out of the function:* the warning `C1015`. Jumps are fine with `[noreturn]`.
- *A normal `inline` function that calls itself* is no error (choice of the agent), as it is a regular function. A `naked inline` one can only do so by its name in `asm`, which is `C0817`.
- *Not checked:* the assembly of a `naked inline` function that nobody uses, because it is not in the text for `zasm`.
- *A function of a library* with `RET` cannot become `inline` by an `override` with only a name.
- *Measured* with `stripes.zc`, compared to the same program without `inline`: 136 bytes instead of 152, and 21,560 T-states instead of 22,081 for the 17 calls of one picture. That is 27 for each call (`CALL` and `RET`), and the rest is waiting for the ULA, as the stack is in the slow memory.
- *The debugger* shows an inserted function as a frame, `inserted in main`. `F10` passes the whole line, with the arguments and the result. For this, `used` in the debug file has the line of the compiler, if there is one (`debug_file.rs`).
- *Found on the way:* a breakpoint behind `HALT` stopped every 4 T-states during the wait, because `PC` is already there. Now it stops once, after the interrupt.
- *Open:* `[changes()]` needs at least one register, so a function cannot say that it changes nothing (`wait_frame`). Solved by `[restores]`, see the next block.

**Done: what a function does to the registers (10.1, owner, D343, D344).** `[destroys(...)]` and `[restores(...)]` instead of `[changes(...)]`, see the table in [zc-grammar](../../zc-grammar.md).

- *One place:* `target/z80/promise.rs` has the meaning of both lists, because registers belong to the processor (owner, D345). The general part only hands over the names and keeps the `Promise`; see [crates](crates.md#done-zcc). Which registers do not take part is `KEPT_PARTS` in `target/z80/registers.rs`.
- *Function pointers and overrides* are compared by this result, not by the words. So a function with `[destroys(AF)]` fits a type with `[restores(BC)]`.
- *`asm` blocks:* without an attribute of their own, those of the function count, as before (D214).
- *`IX`:* a call saves it only if an argument or a result is in it. `beep` is `naked inline` with `PUSH IX` and `POP IX`, which are the same bytes as before.
- *Library:* `read_port` and `write_port` are `naked inline` (agreed by the owner), so `game.zc` has 4 bytes less. `load_block` also destroys `AF_`, since the routine begins with `INC D` and `EX AF,AF'`; its list did not say so.
- *Not built:* a warning if the assembly contradicts the promise (D241: an idea for later).

**Done: `extern section` (10.3, owner, D346).** `[at(0xC000), size(0x1800)] extern section SECOND_SCREEN;` instead of `[noload]`, which is gone. In `zasm`, the word behind the comma is `extern`, too. What comes next is in [zc_rom](zc_rom.md#order).

- *Parser:* `override` and `extern` can stand in front of `section`, in any order. In the tree, a section has `is_external`.
- *Writer:* each variable is a name and `space SIZE`, also with `place` around it. `zasm` takes no bytes there, not even zeros. Without a variable, the section is left out, as all others.
- *Start values:* built with the table in 10.4a. Before, only 0 was accepted.
- *A string in it* is `C0813`. This happens with `use section RAM;` for a whole file, where the strings of its variables go to the same section.
- *Measured:* a second screen of 6144 bytes: the tape has 635 bytes.
- *Known:* if a section with bytes lies behind an `extern` one, the tape or ROM file goes through and has zeros there.
- *Not built, on purpose:* a warning that nobody sets the variables (D352).

**Done: `[interrupt]` in `zcc` (D357, D358, D360 to D362).**

- *Inherited attributes:* `inheritance.rs` copies them when all files are read, before the checker. So nothing else has to know about it. Only `[at]` and `[section]` are still handled by `checker/sections.rs`, as their values can use names of the other file.
- *Registers:* `target/z80/interrupts.rs` generates all other functions first, as their code shows what they change. Then it follows the calls from each interrupt function, also in circles, and puts a `PUSH` in front of everything and a `POP` at the end.
- *The second set* is reached by `PUSH` only after an exchange. So `EX AF,AF'` and `EXX` stand between the two rows of `PUSH`, and the sets stay exchanged while the function runs.
- *The verifier* has one more fact for each register: "as it was when the interrupt came". All have to be there again at the end.
- *Tests:* the handlers run on the emulated Z80 with a value in every register, also as a real NMI. Two whole programs run on the emulated Spectrum: a ROM with a short and a long handler, and `IM 2` from a tape.
- *Found by a deliberate mistake:* `[destroys(E)] void g() { small = 5; asm { LD E,1 } }` also changes `A` and `HL`, and the interrupt function only saved `DE`. Now the code around the block counts, too. *Open:* the same function behind a pointer with `[destroys(E)]`, where nobody can look into it.
- *Not built:* `[reserves(IY)]` (D243), and D205, which only matters with an optimizer.

**Done: an `override` with a block keeps the place (owner, D348).** `[at]` and `[section]` stay, as in an `override` with only a name. Found with an interrupt routine: without this, it moved away from 0x0038 without a message.

- *How:* `overridden_functions` has the old function for each new one. `select_places` in `checker/sections.rs` is used for both kinds of `override`.
- *A routine of the original ROM* keeps its address as well, where the program has no section. This is `C0807`, with the advice `[!at]`. Before, no `[!at]` was needed.
- *`naked inline`* functions have no place, so they keep nothing.
- *Not kept:* all other attributes, as they describe the code. An old `[destroys]` could be wrong for the new one (D328).

**To do: handwritten headers (owner, 2027-01-01).** The functions of a ROM are declared in a file that is written by hand, with `[at]` and `extern`. Programs import it, and so does the ROM, which overrides every function. To be worked out in several rounds with the owner. The facts are in [zc_rom](zc_rom.md#4-a-file-for-programs-that-use-the-rom).

- *Works today:* functions. The `override` takes the address from the header (D348), and types that do not fit are an error.
- *Open:* variables, because their `override` only has a name; a function of the header that the ROM forgets to override, which gives no message yet; who chooses the addresses, or a table of jumps; a way to say that the memory of the ROM is taken.

**To do, long term: compression (owner, 2027-01-02, D353).** Put aside. Perhaps a routine in the ROM that unpacks images for user programs. The facts are in [zc_rom](zc_rom.md#5-compression).

**To do, not now: integration tests in a tree of targets (owner, 2027-01-02).** Some tests in `crates/zcc/tests/integration` are for the Spectrum alone. They get a tree like that of the targets, for example `target/z80/spectrum.rs`. Not every test has to exist for every platform, as the main goal is coverage.

- Today: `spectrum` needs the whole machine. `arithmetic`, `random` and `strings` only need the processor. The rest needs neither, except for single samples.
- [structure](../../structure.md#tests) says that tests of a whole program are at the top, and has to change, too.

**To discuss: a block in which no interrupt comes (owner, 2027-01-02).** Something like `lock` in C#, to protect variables that an interrupt function changes, too (D359). Questions:

- Are interrupts always on afterwards, or as they were before? The second is right in a block inside of a block and in a function that is called with interrupts off, but needs `LD A,I`, `PUSH AF` and more bytes.
- What do `return`, `break`, `continue` and `goto` out of the block do? They have to switch interrupts on again.
- What is it called? `lock` has an object in C#, and here there is none.
- The general part only knows the block. How it is done belongs to the target.

**To do: the best tiling of a section (owner, 2027-01-01).** If some functions have fixed addresses, the rest goes into the first gap that is large enough, in the order of the source. Find out whether a smarter order leaves fewer gaps. See [optimizations](optimizations.md#the-best-tiling-of-a-section).

**Done: fixed addresses, `[at]` without `extern` (10.2, D341).** The checker finds the section around the address (`find_section_around` in `checker/sections.rs`) and gives a `Placement::Fixed` with section and address. The writer puts it into `place ADDRESS ... end place`, and `zasm` does the rest, because only `zasm` knows the sizes.

- *`place` in `zasm`:* with an address, exactly there; without, in the first gap that is large enough, in the order of the source. If a section has nothing at a fixed address, `zcc` writes no `place`, and its programs are the same as before, byte for byte.
- *Sizes that depend on addresses* (`JR` or `JP`, `align`): `zasm` repeats its passes until nothing moves. After 20 passes, a piece keeps its largest size, so this always ends.
- *Messages:* two things at the same address are `Z0607`, and a full section is `Z0606`. `zcc` names the line of the ZC source.
- *Mistakes:* `C0807` if the address is not in the named section or in several, `C0813` if it is in none.

**To do, not now: all example programs have to compile and run (owner, 2027-01-01).** Tried 2027-01-01 with the library and the platform `basic48`: 11 of 34 files become a tape.

- *No `main`, otherwise not known to be wrong:* `calls`, `conditions`, `memory`, `steps`, `structures`, `z80/foreign`, `z80/spectrum/instructions`. They are for `--run` and `--show`. `pointers` needs more, see above.
- *Only parts of programs:* `z80/spectrum/sprite`, `circle/library/counter`. `circle/ping` and `circle/pong` need `-L` with their own library.
- *Wait for a step:* `curve` (numbers with a fraction), `pointers` (`[atreturnaddress]`, put off).
- *Mistakes on purpose, to show messages:* `messages`, `names`, `statements`, `types`, `z80/attributes`, `z80/combinations`, `z80/function_types`, `z80/registers`, `z80/spectrum/sections`. They cannot compile; a place of their own would make this clear.
- A test should compile and start every program, so that this stays so.

**To do: names in the library (owner, 2026-12-30).** Go through all names in `library/` and free those that programs typically want for themselves.

- *Global names* are taken as soon as the file is imported. Candidates: `display`, `colors`, `plot`, `beep`, `BRIGHT`, `FLASH`.
- *Parameters and local variables* are in the way, too: a program with a global `value`, `position`, `row` or (generic library) `count` gets `C0502` in a file of the library. Renaming them one by one does not end, as every library has such names.
- **Done (2026-12-31, D311 to D313):** the first list of new names, such as `str_callback`, `find_str_end`, `key_rows` and `F5_ADD`. Still taken by the library: `display`, `colors`, `plot`, `beep`, `BRIGHT` and `FLASH`.
Proposed, not decided: a local name only collides with global names of its own file and of the files that this one imports.

**Done: names in the Rust code for `str` (owner, 2026-12-30).** "Text" can also be the text of a message or of a source file, so everything about `str` is called *string* now, also in the messages, in `--show`, and in the grammar (`STRING`, `interpolated_string`). The files are `checker/strings.rs` with `concatenation`, `interpolation` and `buffers` below it, and `lowering/strings.rs`; the unit tests follow. "Text" stays for messages, source files and assembly. The programs that the compiler makes are the same, byte for byte. The library still says `text` in its comments and parameters; that belongs to the names in the library, above.

**To do: a paper about strings without a heap (owner, 2026-12-30, D287).** First a deeper look at the literature, above all C#, Rust and GCC: is the combination new? Plan and notes: [strings_paper](strings_paper.md).

**To do: what is still specific in the general part of the debugger (owner, 2026-12-30).** Small things that were left when the Z80 got its own place (D304, [crates](crates.md)):

- *`\n` is 13.* **Done:** the debugger asks the machine (`Machine::get_line_end`), and the function that builds the machine sets it.
- *"T-states"* in the help of the command `cycles` (`commands.rs`) and of the option `--cycles` (`zemu/src/host.rs`). Everywhere else, the name comes from `TIME_UNIT` in `target`.
- *Addresses have 16 bits, and words have the low byte first,* in `stack.rs`, `views.rs`, `variables.rs`, `evaluation.rs` and `zemu/src/debug/calls.rs`. All planned machines have a Z80, so this only matters if another processor comes; the byte order could then move to `target`.

**Done: `override` (owner, 2026-12-30, D290; built 2027-01-01).** A program replaces one function of a library and uses the rest: `override void print([register(HL)] str_callback get_piece) { ... }`. Example: `override.zc`.

- The other function with this name is gone, for the whole program, also for calls inside of the library, from its assembly, and for operators (`multiply_u8`).
- Exactly one function with `override` and exactly one without it. Anything else is an error, so the order of the files never matters. This keeps the reason for D116: never a silent choice. None without: `C0505`. Two with: `C0502`.
- The new function has to fit the calls of the old one: types, registers of the parameters and of the result, `[noreturn]`, otherwise it is `C0601` (`find_call_difference` in `function_types.rs`). `[interrupt]` is inherited, and `[!interrupt]` takes it away; `[interrupt]` over a normal function is `C0601`, because the program may call it (D361).
- *`[destroys]` does not have to match* (owner, 2027-01-01, D328): for direct calls from ZC, the compiler looks at the new function. Assembly relies on the old registers: `divide_i8` has the signs in `D` and `E` while it calls `divide_u8`. Tried: a `divide_u8` in ZC that uses a `u16` changes `DE`, and `-9 / 2` is 4. Besides, the `[destroys]` of `divide_i8` itself is not true any more, so its callers in ZC can go wrong, too. So there is the warning `C1013` if the new function changes more and the name is in the assembly of a function that is left. It looks for the name as a word, outside of comments, and only in blocks directly in the function; with `asm` in other functions (9e), nested ones have to be added.
- What to do about it is open, see "To discuss: overrides that assembly calls" above.
- *How:* `checker/overrides.rs`, right behind round 1, before any name is looked up. First all names move to the new functions, then each is compared with its old one: a type such as `u8[get_size()]` can depend on a function that is replaced. Later parts of the compiler know nothing about it.
- The old function is as if it were not there: no code, and mistakes inside of it are not reported. `--show names` calls it *replaced*.
- `override`, `extern` and `inline` can stand in any order.

**What the general part knows about the Z80 (looked through for the owner, 2026-12-30, D301).** Everything outside of `target/` was searched for registers, instructions and numbers.

Moved to `target/z80`: the estimates for strings in a buffer or in pieces (`costs.rs`; the checker only counts, `StringNeeds`), from which number of callbacks on a function writes them, the sizes of the code of callbacks, the size and the type of an address.

Still there, each one a question for the owner:

| What | Where | On another processor |
|---|---|---|
| A `str` has at most 255 bytes, and its size is a `u8` | `checker/strings.rs`, the steps for strings | known, D283 |
| `\n` is 13, as on the Spectrum | `TEXT_LINE_END` in `target.rs`, from `zedex/src/platform/spectrum/rom.rs` | belongs to the ROM (owner), not to the processor: the last part of `--platform z80/spectrum/basic48` |
| Fields of a struct have no gaps | `checker/types.rs` | wrong where 2 bytes have to be at an even address, as on the 68000 |
| Distances in arrays of at most 256 bytes are calculated with 8 bits (D220) | `lowering/addresses.rs`, `SMALL_SIZE` | right everywhere, but only better with 8 bits |
| An address has 16 bits: `[at(...)]`, the values of an `enum` | `checker/sections.rs`, `attributes.rs`, `values.rs` | wrong with larger addresses |
| A callback is code that is written to memory | `lowering/pieces.rs`, `strings.rs` | needs memory that can be both written and run |
| Examples in messages: `[at(0x8000)]` | `checker/sections.rs` | an address that may not exist there. Those with registers come from the target now (D345) |
| "asm only runs on the Z80", and `--tap` | `interpreter.rs`, `results.rs` | only words, and a file for the Spectrum |

Comments that show Z80 code as an example say so now.

**To do: notice a full stack (owner, 2026-12-30).** The Z80 checks nothing. A program at 0x8000 with the original ROM has 8919 bytes of stack (measured in `main`); below are the data of BASIC, the system variables and the screen. Two parts, neither is built:

- *`zcc --sizes` shows the largest stack need.* The compiler adds up the frames along all calls, at no cost for the program. Not possible with recursion and behind function pointers; ROM routines and `asm` need an estimate. It uses the same graph of calls as the pinned variables (D239).
- *`--check-stack`, off by default,* for test versions. In `open_frame`, the new `SP` is in `HL` already, so `LD A,H`, `CP limit`, `JP C,stop_out_of_memory` is enough: 21 T and 6 bytes, or 42 T if the function reserves nothing and has to load `SP` first. The library decides what happens then, as in D289. ROM routines, `asm` and interrupts are not checked, so the limit needs a reserve.

**To discuss later (owner, 2026-12-30):**

- *What a program can say about an error* before it stops, with our own ROM (D291): the address of the caller, or all calls, by following `IX` from frame to frame.
- *A heap*, in the long run. It would relax what is possible with strings.
- *Second buffers for strings at a fixed address* instead of in the frame, perhaps at a place that the platform names, such as the printer buffer of the Spectrum 48K. They need the same call graph as `pinned` (9d), because a function that is called meanwhile may need such a buffer, too.

Steps 1 to 6 do not know the Z80. Before each step with an algorithm, it is explained with an example (wish of the owner).

Needed for step 1: nothing more. For step 2: nothing. For step 3: nothing.

For step 9: a call through a pointer does not know which function it reaches. So the registers for parameters without `[register]` have to follow a fixed rule in every function whose address is taken, and such a call changes all registers unless
its type has `[destroys]`.
