# Optimizations: ideas for later

Status: a list of candidates, collected on request of the owner. Nothing here is decided or scheduled.

T are T-states. See [z80.md](../../z80.md) for the instructions.

## Who does it

There is no linker: all sources are compiled and assembled together. So the work is divided between:

- **ZC compiler:** everything that changes instructions. It sees the whole program, as an optimizing
  linker would.
- **Assembler:** only what is asked for in the source, such as `jump`. Hand-written code stays exactly as
  written.

The Z80 has no cache, no pipeline and no prediction. The time of a piece of code is simply the sum of
its T-states, apart from contention in `4000-7FFF` on the Spectrum. So every change can be judged exactly.
The hard part is another one: few registers, each with its own abilities.

**Not on finished machine code.** There, code and data look the same, addresses are already fixed, and
nobody knows which registers or flags are still needed, or which loop is slow on purpose for its timing.
The compiler knows all this, so it works on instructions with labels, before they become bytes.

For hand-written code, the assembler could give **hints** without changing anything (`--hints`), such as
"`CALL` and `RET` could be `JP`". Not decided.

Because times are exact, a program on the PC could also search all short instruction sequences for the
fastest one that does the same, and check it in our emulator. Its results would become fixed rules of
the compiler.

## Levels

Names as in other compilers; a proposal.

| Option | Goal | For |
|---|---|---|
| `-O0` | none, easy to follow in the debugger | debugging |
| `-Os` | small code | the ROM |
| `-O2` | fast code, without techniques that need RAM | programs |
| `-O3` | also code that is larger or modifies itself | programs in RAM |

One routine should be able to choose its own level, for example a busy loop in an otherwise small ROM.

## Work in ROM and RAM

| Technique | Gain | Mind |
|---|---|---|
| Keep variables in registers | 4 T instead of 19 for a byte | the most important one |
| Leave out unused routines | size | |
| `JP x` instead of `CALL x` and `RET` | 17 T, 1 byte | the call must be the last action, with no frame left |
| `RST` for the most used routines | 6 T, 2 bytes for each call | only 8 addresses, and the ROM owns them |
| `XOR A` instead of `LD A,0` | 3 T, 1 byte | changes the flags |
| `JR` or `JP` | `JR` saves 1 byte; `JP` saves 2 T if it jumps | choose by level |
| Multiply by constants with shifts and additions | no call of a multiplication routine | |
| Put short routines in place of their call | 27 T for `CALL` and `RET` | can make code larger |
| Share equal pieces of code | size | costs a jump or call |
| Repeat the body of a loop | fewer `DJNZ`, 13 T each | larger code |
| `LDI` many times instead of `LDIR` | 16 T for each byte instead of 21 | 2 bytes of code for each byte copied |
| Fill memory with `PUSH` | 11 T for 2 bytes; `LDIR` needs 42 | `SP` is in use: no interrupts meanwhile |
| Second register set (`EXX`) | 4 T to swap three pairs | must not be used by the interrupt routine |
| Tables aligned to 256 bytes | `INC L` instead of `INC HL`, 2 T; simple index | gaps in memory |

## Only in RAM: code that modifies itself

| Technique | Gain | Who |
|---|---|---|
| Keep a value inside the instruction that reads it | `LD A,n` takes 7 T, `LD A,(nn)` 13 | compiler, or marked in the source |
| Change the target of a jump or call instead of testing the same condition again | the test and one jump each time | compiler, or marked in the source |
| Change an instruction, such as `OR (HL)` to `XOR (HL)`, to select a mode | the test each time | marked in the source |
| Generate a special routine at run time, such as one for each sprite | large | library, or a language feature |

Conditions that the compiler has to check:

- The code runs from RAM: a program, or a ROM routine copied there with `relocate`.
- It is never active twice at once, neither through recursion nor through an interrupt.
- Setting the value costs time, too (13 T for a byte), so it must be read more often than it is set.

## Variables at fixed addresses

**Wanted by the owner (D239), before any optimizer:** `--locals stack|pinned|register` chooses where parameters, local variables and temporary values are. All three ways stay, side by side. Nothing is built yet. Local `static` variables are not meant: they keep their values and have a place of their own already.

A function that is never active twice at the same time does not need a new frame for each call. Its variables can always be at the same place, they are *pinned*:

| 16 bits | Load or store | Bytes |
|---|---|---|
| in the frame, `(IX+d)` | 38 T | 6 |
| pinned, `LD HL,(nn)` | 16 T | 3 |

The frame itself goes, too, with its instructions at the start and the end.

Proposed, not confirmed by the owner:

- **Falling back** is never an error. `pinned`: a function that cannot be pinned has a frame. `register`: each variable that finds no register is pinned, or in the frame if the function cannot be pinned. The compiler can show the choice and its reason.
- **The call graph** tells who is active together. It does not exist yet, but the steps contain what it needs:
  - A call by name leads to that function.
  - A call through a pointer leads to every function of this type whose address is taken.
  - A call of an `extern` function leads to every function whose address is known outside: taken, named in `asm`, or given by `[at]`. So `extern` functions need no promise. One like "does not call back" would only give better code.
- **Not pinned:** functions on a circle of the graph, as they can be active twice.
- **Shared memory:** the variables of a function begin behind those of its deepest caller. Functions that are never active together get the same bytes.
- **Interrupts:** each `[interrupt]` function is a root like `main`, with memory of its own. A function that is reached from two roots has a frame at first.
- **Several versions of a function** (idea of the owner): one for each root that reaches it, each calling the versions of its own root. It costs code. Later.
- **Saving instead** (idea of the owner): an interrupt could save pinned variables as it saves registers. This is correct, but costs about as much as a frame, or more.
- **Not without RAM:** the variables need a section where something can be stored.
- **The same calling convention** in all three ways, so that functions of each kind can call each other.

**The default stays the stack (D240),** the safest and the easiest to debug. Better code only comes on request, with `-O1`, `-O2` and so on.

### The placement pass (D242)

    steps -> [general optimizer, later] -> steps -> [placement] -> steps + table of places -> generator -> Z80

1. Build the call graph and find the circles.
2. Give out registers, from the called functions up to their callers: a caller must know what a call changes.
3. Pin what is left, from the callers down. Variables in registers need no bytes.
4. Use the frame for the rest.

`--locals` only says which of these the pass may use. The graph and the pinning need only the steps and the sizes. For registers, the Z80 part has to say which ones each step needs for its own work.

The generator must be right for any valid table, so tests can also use random places. Proposed: `--show places` prints the table with the reasons.

### Pinned variables, step by step

Nothing is built yet. The sizes are those of today's frames, without the byte that `PUSH` wastes for each parameter of one byte.

**1. Collect the calls.** `numbers.zc` with the library in pure ZC, `library/generic`. Routines of the ROM are left out: no address of ours is known outside, so they cannot call back.

| Function | Calls | Needs |
|---|---|---|
| `main` | `print_table`, `is_prime`, `print`, `print_digits`, `divide_i16` | 5 |
| `print_table` | `multiply_u8` | 5 |
| `is_prime` | `multiply_u8`, `divide_u8` | 3 |
| `print` | - | 3 |
| `print_digits` | `print_digits`, `divide_i16` | 4 |
| `divide_i16` | `divide_u16` | 16 |
| `multiply_u8` | - | 5 |
| `divide_u8` | - | 8 |
| `divide_u16` | - | 12 |

**2. Find the circles.** Only `print_digits` calls itself. It keeps its frame and needs 0 pinned bytes. `divide_i16` can be pinned although `print_digits` calls it: it has always returned before `print_digits` goes on. What counts is whether the function *itself* is on a circle.

**3. Assign the memory,** callers before the functions that they call. A function begins at the largest end of its callers:

| Function | Ends of its callers | Bytes |
|---|---|---|
| `main` | - | 0-4 |
| `print_table` | 5 | 5-9 |
| `is_prime` | 5 | 5-7 |
| `print` | 5 | 5-7 |
| `print_digits` | 5 | frame, ends at 5 |
| `divide_i16` | `main` 5, `print_digits` 5 | 5-20 |
| `multiply_u8` | `print_table` 10, `is_prime` 8 | 10-14 |
| `divide_u8` | `is_prime` 8 | 8-15 |
| `divide_u16` | `divide_i16` 21 | 21-32 |

33 bytes in all, and 57 if nothing were shared.

**`triangles.zc`:** `main` 0-1, `draw_triangle` has a frame, `draw_point` 2-7, `find_point` 8-16. The function that calls itself is slow as before, but those that do the work for each point are pinned.

**4. Write the instructions.** Only `A`, `HL`, `BC`, `DE` (also `IX`, `IY`, `SP`) can be loaded from an address directly. `LD B,(IX-4)` has no counterpart `LD B,(nn)`:

| | Frame | Pinned |
|---|---|---|
| byte into `A` | 19 T, 3 bytes | 13 T, 3 bytes |
| byte into `B` | 19 T, 3 bytes | 17 T, 4 bytes, through `A` or `HL` |
| 16 bits into `HL` | 38 T, 6 bytes | 16 T, 3 bytes |
| 16 bits into `BC`, `DE` | 38 T, 6 bytes | 20 T, 4 bytes |

So the order matters: what goes through `A` has to be loaded before `A` gets its own value.

**Expected** for `multiply_u8` in pure ZC, calculated and not measured: about 2200 T instead of 2838. A register version needs about 400. Bytes gain only a third for each access, 16 bits more than half. So `pinned` is a middle way, best for 16 bits and for what does not fit into registers.

**Proposed for the first version:**

- A function that takes arguments or returns results on the stack keeps its frame.
- The pinned bytes are in the section that global variables without `[section]` go to.
- The debugger needs little: it knows variables at addresses already. It must show them only while their function is active, as the bytes are shared.

### Promises about registers

`[destroys]` and `[restores]` (D343) are right by definition (D241): the compiler relies on them and does not look into the function. A function without them may destroy every register but `IX`, `IY` and `SP`.

An idea for later, of the owner: a tool that checks these promises.

- **`naked` and `asm`:** from the text, with the table of effects that the verifier has.
- **`extern`:** `zcc` does not see the code. But the debugger already copies all registers at each call. It could compare them at the return, and report a register that changed without being listed. This finds only what really happens in a run.

## Access to arrays: the plan

Asked by the owner (2026-12-28). A plan for step 11 of [zc_implementation](zc_implementation.md), nothing is built.

There are two optimizers, and both run before the assembler:

    lowering -> steps -> [general optimizer] -> steps -> Z80 generator -> instructions -> [Z80 optimizer] -> text for zasm

- The **general** one changes steps, and knows no processor. It removes work.
- The one for the **Z80** changes instructions that still have labels and notes about their registers. It chooses how the work is done.

After the general one, the program is still in steps. So the interpreter can run it before and after, and random functions must give the same results.

Example, with `u8[4][10] table`:

    for (u8 y = 0; y < 4; y++) { sum += table[y][2]; }

    body:   t1 = y * 10                 8 bits, since the array is small (D220)
            t2 = (u16)t1
            t3 = &table + 2 + t2
            t4 = load u8 at t3

| | Rule | What happens here | Who |
|---|---|---|---|
| 1 | **Put constants together** | Lowering has done it here. For large arrays, `t = &big + i; u = t + 2` becomes `&big + 2 + i` | general |
| 2 | **Do nothing twice** | In `if (a[i] > m) { m = a[i]; }`, the second address is the first one. The value is only used again if nothing was stored in between that could have changed it | general |
| 3 | **Move on instead of multiplying** | If an index grows by a fixed number in each round, its address does, too: `p = &table + 2` before the loop, `p = p + 10` behind the body | general |
| 4 | **Leave out what nobody uses** | If `y` was only needed for the address, the loop can count down, or compare `p` with the end | general |
| 5 | **Multiply cheaply** | What is left: `* 10` with shifts and additions, `* 256` by moving a byte | Z80 |
| 6 | **Good instructions** | `p` in `HL`, `INC HL` for elements of one byte, `DJNZ` for the counter | Z80 |

The loop then only needs this for the address:

    before: p = &table + 2
    body:   t4 = load u8 at p
            p = p + 10

T-states to find the address in each round, with the index in `A`, calculated from the times of the instructions:

| How | T | Code |
|---|---|---|
| Rule 5 alone, 8 bits | 52 | 20 for `* 10` in `A`, then `LD L,A`, `LD H,0`, `LD DE,table + 2`, `ADD HL,DE` |
| Rule 5 alone, 16 bits, for large arrays | 84 | `LD L,A`, `LD H,0`, 52 for `* 10` in `HL`, then as above |
| Rule 3, step of 10 | 11 | `ADD HL,DE`, with 10 in `DE` all the time |
| Rule 3, step of 1 | 6 | `INC HL` |

- **Order:** 1 and 2 first, since they are simple. 3 needs to know the loops and which variables grow evenly. 5 is needed in any case: an index such as `table[get_random()][2]` has no pattern.
- **What stops rule 3:** something else changes `y` in the loop, or there are more pointers than registers. Two arrays with the same index can need two pointers, so the cost has to be compared, not only assumed.
- **The programmer can do rule 3 by hand** with a pointer, today already.
- Rule 1 is known as constant folding, 2 as common subexpression elimination, 3 as strength reduction, 4 as dead code elimination. All are textbook knowledge; no source was read. Before building them, the
  literature has to be looked up and noted here.

## Layout of arrays

A topic for the new language, not for ZC: ZC stores arrays and structs exactly as written, without
padding. To discuss when the language is designed.

To find element `i`, the index has to be multiplied by the size of an element:

| Layout | Finding an element, index in `HL` or `A` | Mind |
|---|---|---|
| 5 bytes each | about 41 T for the multiplication, then add the start | no gaps |
| Padded to 8 bytes | 33 T, then add the start | 3 of 8 bytes are lost |
| One array for each field, each aligned to 256 bytes | 11 T in total for a byte: `LD H,high(table)`, `LD L,A` | at most 256 elements; gaps between the arrays |
| Any size, visited in order | one addition for each step, no multiplication | only for loops |

- Padding gains little for a size such as 5, more for sizes such as 7 or 13, and costs memory for every
  element. Of 41K RAM, that can be the worse deal.
- One array for each field gains most. A language that hides the layout can choose it by itself.
- The programmer should be able to ask for a layout, since only they know what matters.

## Possible constructs

    ; Assembler: a name for the number inside an instruction.
    ; An error if the instruction is in a section that goes to ROM.
    LD A,{limit: 0}
    LD (limit),A

    // ZC: a variable stored inside the instruction that reads it.
    patched u8 limit;

- The assembler form is small and comes in step 5 of the [assembler](assembler.md), after a
  discussion of self-modifying code with the owner.
- The compiler must know which code goes to ROM. Sections already say that, but not yet whether a
  section with code can be changed at run time.
- The debugger disassembles memory as it is, so it shows modified instructions correctly. A source view
  would still show the original number.

## Compile to machine code on the Spectrum

If the new language compiled to machine code in RAM instead of bytecode, it could use all of this. The
compiler would have to fit into the ROM, and programs would need more memory (D14).

## Easy ones: to do

Small, well understood, and each one independent of the others. Built when the owner says so.

| What | Today | Better |
|---|---|---|
| `line = $"Length {measure(line)}"` (owner, 2026-12-30: "leave it as it is for now") | `line` is named, so the whole string goes to a second buffer as large as `line`, and is copied: 2871 T | The piece is a number. Calculate it before anything is written and keep it, 1 or 2 bytes instead of 20. Then write directly: 2474 T and 34 bytes less code, as measured with the version before D288 |
| `print(name)` with a `name` in the function | Its address is calculated from `IX` twice, 7 bytes each: for the 6 bytes of the callback, and for `print`. Each call needs 21 bytes more than with a `const char*` | Calculate it once. The same helps everywhere with addresses in the frame |

The same is true for all pieces that are numbers or single characters and come from the target: `line = other + line[1]`, `line = $"{line[0]}: {n}"`. Two things to mind: a number that is calculated early must not overtake a function in front of it that changes something (each piece at its turn, D288), so this is only for pieces with nothing but constants or simple reads in front. And a piece that is a string itself still needs the second buffer.

## The best tiling of a section

To do, asked by the owner (2027-01-01). If some functions or variables of a section have fixed addresses (`[at]`, D341), `zasm` puts everything else into the first gap that is large enough, in the order of the source. A smarter order could leave fewer bytes unused between the fixed addresses.

- *What it is:* packing pieces of given sizes into gaps of given sizes, known as the bin packing problem. The best solution is slow to find in general, but there are few gaps and a few hundred pieces at most.
- *To try first:* the largest piece first instead of the order of the source. It is known to be good and costs one sort. Then, for each gap, the set of pieces that fills it best, which is possible for gaps of this size (subset sum).
- *What makes it harder:* `JR` or `JP` depends on the distance, so sizes change with the places. Today, `zasm` repeats its passes until nothing moves. A shuffler has to end, too, and the same source must always give the same program.
- *What it gains:* only a full section needs it. In `ticks.zc`, `main` does not fit into the gap, and the rest does.
- *Together with:* near functions could call each other with `JR`, and on the 48K, code below `0x8000` is slower. So "best" is not only the number of bytes.

## String constants that repeat

Wanted by the owner (2026-12-30): find string constants that appear more than once, and long ones with equal parts, and store them once if this is worth it.

**Today,** each constant in the source has its own copy in the program. `people.zc` has `"Miles "` three times. There are three steps, from free to difficult:

1. **Equal constants share one copy.** This costs nothing: another address in the same instruction. A second `print("hello world")` needs 21 bytes today, and 6 with a shared copy.
2. **A constant that is the end of another one** needs no copy either, as both end with the same 0: `"admiral"` is 5 characters behind the start of `"Rear admiral"`. Linkers do this, too. Not for one that is printed alone, as it has a `CALL` in front of its characters.
3. **Equal parts inside of longer constants.** A string for a function that asks for pieces can be cut into a common part and the rest. Only here, there is a price.

**The price of a cut,** measured with today's compiler:

| | Bytes |
|---|---|
| one more piece in a hidden function | 13 to 15 |
| a constant that becomes a string in pieces, so that it needs a hidden function | about 45, and the pieces |
| one more piece in a buffer (`append_str`) | 24 |

A common part with `L` characters that is used `n` times saves about `(n - 1) * L` bytes, and each use costs one more piece, or two if the part is in the middle. So in a string that is in pieces anyway, a part has to have more than about 15 characters if it is used often, more than 30 if it is used twice, and twice as many in the middle. In a buffer, it has to be longer still.

**What changes the price:** a table for each string instead of a hidden function (the idea in [zc_implementation](zc_implementation.md)) would need a few bytes for each piece. Then even short words are worth it. So the table comes first.

**All these numbers come from code that is not optimized.** With an optimizer, a piece gets cheaper, so the third step stays on the list (owner, 2026-12-30). Measure again then, before deciding.

**To mind:** the constants have to be in the same section, or in one that is always there. Constants never change, but a cast can take the `const` away. `str a = "x";` is a buffer with its own characters; only its start value can be shared. More pieces take more time, 500 to 700 T-states each; that does not count against memory (D299), but should be shown.

**How to find the parts:** compare all constants of a section, take the part that saves most, cut, and start again. The best result of all is known to be hard to find; one that is good enough is not. The numbers of the price belong to the target (D301).

## A goal: ZC as good as assembly

**To test (owner, 2026-12-30):** can `print` and `print_at`, written in ZC, be optimized automatically so that they compete with the assembly in `rom.zc`? Both are short and have all that matters: a call through a pointer, two loops, a value that has to survive a call, and a routine of the ROM that keeps some registers.

```c
void print(str_callback get_piece) {
    const char* text;

    for (u8 i = 0; get_piece(i, out text); i++) {
        while (*text != '\x00') {
            print_char(*text);
            text++;
        }
    }
}

void print_at(u8 row, u8 column, str_callback get_piece) {
    print_char('\x16');
    print_char((char)row);
    print_char((char)column);
    print(get_piece);
}
```

| | ZC today | Assembly |
|---|---|---|
| `print` | about 150 bytes | 26 bytes; since 2027-01-01 21, and 7 for `print_str` |

What the assembly does, and the compiler would have to find: `text` stays in `HL` in the inner loop, as `[destroys(AF)]` allows it; `i` and `get_piece` only go to the stack around the inner loop, with `PUSH` and `POP` instead of a frame with `IX`; the comparison with 0 is an `OR A`; the call at the end is a jump. If the result is good enough, the version in ZC can replace the assembly.

## Suggested order

1. Registers, unused routines, `CALL` and `RET`, small replacements: with the first compiler.
2. A size report and T-states for each routine, so that every further step can be measured.
3. The rest one by one, where a measurement shows a gain. Self-modifying code comes last.
