# Writing a ROM in ZC

Ideas of the owner from 2027-01-01, put in order by the agent. Only what has a number (D...) is decided. What is built is said.

## What works today

Code, constants and texts go to the ROM, and `[at]` puts routines at the addresses that the Z80 wants (D341). This program compiles, and `boot` goes into the gap behind `start`:

    [at(0x0000), size(0x4000), readonly, default]
    section ROM;

    [at(0x0000)]
    naked void start() {
        asm {
            DI
            LD SP,0             ; the first PUSH goes to 0xFFFE
            JP boot
        }
    }

    [noreturn]
    void boot() { ... }

Variables in a section that is not in the image work since step 10.3, and `set_memory(MEMORY_TABLE)` sets them since 10.4a. `line_editor.zc` runs as a ROM and does this at the beginning of `boot`. Its own characters are a constant with `[at(0x3D00)]`.

## 1. A section that is not in the image: `extern section`

Decided (owner, D346) and built. The keyword replaces the attribute `noload`.

    [at(0xC000), size(0x0400)]
    extern section ROM_VARIABLES;

- **Meaning:** the assembler gives addresses to the variables in it and writes them into the instructions, but nothing of the section is stored in the image.
- **For every image,** not only for a ROM: a program on tape can have a second screen or a large buffer in this way.
- **Nobody owns a variable** (owner): every program can change every address. What differs is who chose the address and who sets the start value:

| | Address from | Start value from |
|---|---|---|
| Variable in a stored section | the assembler | the image: it is loaded with it |
| Variable in an `extern section`, global or `static` | the assembler | `MEMORY_TABLE` |
| `[at(...)] extern` variable | the source: something else has chosen it | something else |

- **Global and `static` variables** are treated in the same way there. The name of a `static` one is only known in its function, so other programs cannot learn its address, but its memory is taken all the same.
- **How they get there:** `[variables(ROM_VARIABLES)]` at the section of the ROM sends all variables there. `[section(ROM_VARIABLES)]` does it for one variable, `use section` for a file. `readonly` alone sends nothing anywhere: it only makes a variable in this section an error (`C0807`).
- **Rules:** no functions, no constants, no `[file(...)]`.
- **An `override`** can make a section `extern`, but not the other way round. Nobody has needed it.
- **`zasm`** has the same word, `section work, start = 0xC000, size = 0x400, extern`.

## 2. Setting the variables

Decided (owner, D347, D352) and built: `boot()` is a function of the program and sets the variables itself. `zcc` supplies a table of what has to be done, and the library a function that does it. This does not happen automatically, because `boot()` may have to do other things before, such as finding out how much RAM there is, or switching banks.

    import <memory.zc>;             // has set_memory

    [noreturn]
    void boot() {
        ...                         // find the RAM, switch banks
        set_memory(MEMORY_TABLE);   // the table is from zcc
        ...                         // hardware, screen, then the endless loop
    }

The library declares the table and its type in `<memory_table.zc>` (owner, D354), and `zcc` fills it:

    struct memory_block {
        u8* target;
        const u8* source;           // 0: clear the block
        u16 size;                   // 0: the end of the table
    }
    extern const memory_block[] MEMORY_TABLE;

- **Why a table and no instructions** (owner): the routine can be read, replaced, and written in ZC. The table needs no processor. Before, `zcc` wrote the instructions itself, as `init()` (D351); they are kept in `target/z80/initialization` for the optimizer, as they are shorter for a few blocks.
- **The table is an argument,** so a header of a ROM does no harm: the routine of the ROM sets the variables of the program if it gets the table of the program.
- **Several ROMs:** each has its own table, and setting all of them is a task of the programmer (owner). Proposed by the agent: each ROM has a function at a fixed address that uses its own table, and `boot()` switches the banks and calls them.
- **No warning** if nobody uses the table: whoever writes a ROM can be expected to know (owner). Programs in RAM without an `extern` section need nothing of this.
- **Until it is done,** the variables have random values.
- **It can be done again,** for example to start a game anew.
- If a program on tape is started twice without loading it, its variables have their old values. Open whether anything should be done.
- **No circular dependency:** `zcc` knows the number of rows and all sizes before the assembler runs, and a row always has 6 bytes. So the addresses in it change nothing about where things are. `zasm` fills them in like every other address. It would become circular if the number of rows depended on addresses.
- **The number of rows is not a constant of the program:** it is known after the checker. So the table has an end mark, and no `sizeof`.
- **Each image has its own table,** so each ROM sets its own variables. With the table as an argument, the routine of one image can work for another.
- *Measured* with 1000 bytes to clear and 32 to copy, all with the same result:

| | Code and table | T-states |
|---|---|---|
| Instructions, `init()` before D352 | 24 bytes | 21,759 |
| Table, routine in assembly | 63 bytes: 39 routine, 18 table, 6 call | 22,220 |
| Table, routine in ZC, without optimizer | 328 bytes: 304 routine, 18 table, 6 call | 460,321 |

- *Each further section:* 24 bytes with instructions, 12 with a table. If the routine is in a ROM already, a program with one section needs 24 bytes both ways.
- *Others:* CMSIS for ARM has [such tables](https://sourcevu.sysprogs.com/stm32/CMSIS/symbols/__cmsis_start), one for copying and one for clearing. SDCC for the Z80 lets the linker [collect code](https://sourceforge.net/p/sdcc/mailman/message/21189227) for it.

## 3. What is at 0x0000?

Neither `boot` nor `main`, but a few bytes of assembly. After a reset, `SP` has no defined value, and a ZC function needs the stack at once. And there are only 8 bytes up to `RST 0x08`, if the restarts are used.

| | Tape | ROM |
|---|---|---|
| Entered by | BASIC, with `CALL` | the Z80 at 0x0000 |
| First | nothing | `start`: `DI`, `LD SP`, `JP boot`: 7 bytes |
| Then | `main()`, may return | `boot()`, never returns: there is nobody to return to |
| Variables | loaded with the tape | `boot` calls `set_memory(MEMORY_TABLE)` |

- **The part for the processor provides it** (owner, D347). Proposed by the agent: as a library file, `import <start.zc>;`, so that a program can read it and `override` it. The instructions belong to the Z80, but the top of the stack to the platform: a 16K Spectrum has no RAM at 0xFFFE. This is what others call crt0: here it is a ZC file and not a part of the compiler. Later, the routines for `RST` and the interrupt could be there, too.
- The compiler does not have to know the names `start` and `boot`. If `boot` is missing, `JP boot` is an error anyway.

**Which addresses must stay free? (Question of the owner, 2027-01-01.)** Neither `zasm` nor `zcc` knows any: without an `[at(0x0038)]` function, normal code goes across 0x0038 without a message. But everything with `[at]` stays where it is, and the rest goes around it. So the file of the library is enough, if it has a small routine for each address that the hardware jumps to:

| Address | When | In `start.zc` |
|---|---|---|
| 0x0000 | reset | `start`: `DI`, `LD SP`, `JP boot` |
| 0x0008 to 0x0030 | only if the program has `RST` | nothing, so that other code can use the space |
| 0x0038 | 50 times a second, after `EI` in `IM 1`; also `RST 0x38`, which is the byte 0xFF | `handle_interrupt`: `EI`, `RET` |
| 0x0066 | NMI, also after `DI` | `handle_nmi`: `RETN` |

- **Built (10.4c):** `library/z80/boot.zc`. The names below are from before; `start` is called `reboot` now (owner, D356).
  - *The stack* belongs to the machine, so `STACK_TOP` is in `library/z80/spectrum/stack.zc` (owner). A file of its own, so that a platform for 16K or 128K only needs another one of this.
  - *`reboot();` from ZC* is `CALL 0`. The address on the stack is useless, but `reboot` sets `SP` anyway. So no inline function with `JP` is needed, and `[noreturn] override void handle_nmi() { reboot(); }` has 3 bytes and no assembly.
  - *Devices* keep their state. Setting them is the task of the hardware or of `boot` (owner).
  - *Interrupts:* `reboot` switches them off, and `boot` on, when everything is ready: `enable_interrupts();` from `<interrupts.zc>`.
  - *A trap:* `zcc` leaves out functions of a library that nobody uses, and nobody calls these. The ROM had no `start`, without a message. Now a function with an address and a block is always kept.
  - *Without `boot`:* the error `Z0301: boot is not defined`, in `boot.zc`.
- *Tried:* such a file compiles today, and the other functions go into the gaps: 0x0007, and from 0x0068 on.
- *An `override` keeps the address* (D348, built): `override naked void handle_interrupt() { ... }` is enough.
- *With a block or `extern`?* (Question of the owner.) Both work. But an `extern` function that nobody overrides keeps nothing free: other code can be at 0x0038 then, without a message. So `start.zc` should have real routines, 2 bytes each.
- *How much space is there?* (Question of the owner.) Up to the next thing with an address, and nobody has to write it down. A routine of 62 bytes at 0x0038 fits if nothing is at 0x0066, and the rest of the program goes behind it. With `handle_nmi` there, it is the error `Z0607`, which names both lines. A longer routine only has a `JP` there.

### Interrupt functions: `[interrupt]`

Status: **built in `zasm` and `zcc` (2027-01-02), not yet used in `<boot.zc>`.** The owner wants the attribute instead of a function `handle_frame` in the library, because it can be used for more later. The rules from before are D200, D205, D206 and D243.

    // <boot.zc>
    [at(0x0038), interrupt] void handle_interrupt() { }
    [at(0x0066), interrupt] void handle_nmi() { }

    // a ROM
    [interrupt] override void handle_interrupt() { frames++; }

**Who does what:**

| Part | What it knows |
|---|---|
| Checker (general) | no parameters, no result, no call |
| `inheritance` (general) | an override has the attribute without repeating it (D357, D361) |
| `target/z80/interrupts` | which registers are saved |
| `target/z80/generator` | the end: `EI`, `RETI`, or `RETN` at 0x0066 |
| `target/z80/verifier` | that every register is as before at the end |
| `target/z80/writer` | what stands at the address if the routine does not fit: `JP` |
| `zasm` | whether it fits. It knows no reason for this |
| `library/z80/boot.zc` | which addresses there are |

No new function in `target.rs` is needed: the target already gets `is_interrupt` and the address with each function.

**If the routine does not fit.** Only `zasm` knows the length of the code and where the next fixed piece is. So `zcc` only says that a jump is allowed. The owner chose this syntax (D360) and did not want a second block with `otherwise`, as it hides the condition and is wordy. The statement `jump NAME` already lets the assembler choose between `JR` and `JP`.

    place 0x0038, jump              ; `jump` is new here
    proc handle_interrupt
        ...
    end proc
    end place

- If it fits, it stands at 0x0038, and nothing is lost. If not, there is only the `JP`, and the routine goes wherever there is space. The bytes behind the `JP` are not lost, as the rest of the section fills such gaps already. It is always a `JP`, never a `JR`.
- The space is not a constant: it ends at the next thing with an address. Without `handle_nmi`, it is longer.
- A routine that has moved never comes back, so the assembler always finishes.
- Only for `[interrupt]` with an address. Any other function with `[at]` that does not fit stays an error.
- *Example:* `frames++` with a `u8` has 49 bytes without the optimizer, so it moves. Written by hand, it has 11. So with the optimizer, it stays at 0x0038 without a change in the source.

**Details:**

- *Registers (D362):* those that the function changes, and those of the functions that it calls. The compiler looks into its own functions; for `extern` and `naked` ones it needs `[destroys]`, and without it saves everything, both sets, in 20 bytes. With `[noreturn]`, nothing is saved.
- *`[interrupt] naked`:* the assembly saves everything itself, as `naked` adds nothing.
- *Without `[at]`:* possible (D358), for `IM 2`, where a table has the address. So programs in RAM can have a routine, too. `(u16)handle_interrupt` already gives the address.
- *Not solved by it:* a function that is used by the program and by an interrupt must not have `static` variables, and `score += 5` in both loses changes. What the optimizer has to know about shared variables is D205.

**What an override inherits (D361, built).** All attributes, unless `[!name]` takes one away, but not those that describe the code instead of how it is called (owner). The reasons:

| Attribute | If it was inherited |
|---|---|
| `at`, `section` | inherited (D348) |
| `interrupt` | inherited (D357); `[!interrupt]` is possible |
| `noreturn`, `returns` | inherited: the new function has to agree anyway (`C0601`) |
| `register`, `stack` at a parameter | the same |
| `destroys`, `restores` | not inherited, as it would be wrong code without a message: a `naked` function that uses more registers than the old one would promise too much. In a function without assembly they are an error (`C0802`), so each override of such a function of the library would need `[!destroys]` |
| `careful` | not inherited, for the same reason |

`naked` is a word and not an attribute, and is not inherited either. Without `destroys`, the compiler expects that all registers change, which is always safe.

### Example: `IM 2` in a program in RAM

Built, and tested from a tape on the original ROM (`verify_interrupt_table`). `use_interrupt_table` is not in the library yet, so the program has to declare it itself.

    import <rom.zc>;
    import <interrupts.zc>;

    struct jump_code {
        u8 code;
        u16 target;
    }

    [at(0xFE00)] extern u8[257] interrupt_table;
    [at(0xFDFD)] extern jump_code interrupt_jump;

    u16 frames;

    [interrupt] void count_frame() {
        frames++;
    }

    void main() {
        disable_interrupts();
        for (u16 i = 0; i < 257; i++) {
            interrupt_table[i] = 0xFD;
        }
        interrupt_jump.code = 0xC3;             // JP
        interrupt_jump.target = (u16)count_frame;
        use_interrupt_table(0xFE);              // LD I,A and IM 2
        enable_interrupts();
        while (true) { }
    }

- `use_interrupt_table` does not exist yet. It would be a `naked inline` function in `<interrupts.zc>`.
- The table has 257 equal bytes, because the low byte of the address comes from the data bus, and nobody knows its value.
- The ROM does not read the keyboard any more, as its routine at 0x0038 is not called.

## 4. A file for programs that use the ROM

Question of the owner: if a ROM has a global variable that programs can use, how do they learn its address? The assembler chooses it, so it is only known when the ROM is ready. Then `zcc` can write a ZC file, as `zasm` does for assembly with `--header` and `export`. Proposal: `zcc --interface rom.zc`.

    // in the ROM                       // in the file for programs
    // The last key that was typed.     // The last key that was typed.
    char last_key;                      [at(0xC004)] extern char last_key;

    // Draws a line.                    // Draws a line.
    void draw_line(in point start,      [at(0x0213)]
                   in point end)        extern void draw_line(in point start,
    { ... }                                                   in point end);

**Investigated (2027-01-01): can `zcc` write its tree as ZC?** Yes, this exists.

- `tree/display.rs` and the three files below it write every declaration, statement and expression as ZC. Tests write all samples and many random texts in this way, parse the result and compare.
- For the file, a function loses its body, `naked` and `inline`, and gets `[at(...)]`. The `extern` in front is already written if there is no body.
- *Blanks:* the lexer drops them. The result is correct, but each declaration is one line, and each operation has brackets. A function with a body, which is only needed for `inline`, is hard to read.
- *Comments:* the lexer drops them, too. It does not have to change: each declaration knows its line, so the `//` lines directly above it can be taken from the source. Comments inside of a `struct` or behind a field would be lost.
- *`#define` and `#if`* are already worked out in the tree: numbers are there instead of names. `const` keeps its name.
- **Proposal of the agent:** what changes (functions, variables) is written from the tree; what stays the same (`struct`, `enum`, `typedef`, constants, `inline` functions) is copied from the source, with its comments and layout. For this, the parser has to remember where a declaration ends; today it only knows where the name is.

**Other way round** (idea of the owner): the file is written by hand, the ROM imports it, too, and overrides every function. This works for functions since D348: the ROM takes the address from the file, and the compiler verifies that the types are the same. Nothing has to be generated. The price: somebody chooses all addresses by hand, or a table of jumps. For variables it does not work yet, because their `override` only has a name.

**Open:**

- **What is in it?** ZC has no private names (D116), so all or what is marked. Proposal: a keyword `export`, as in `zasm`. With it come the types and constants that it needs.
- **The memory of the ROM is taken,** also by its `static` variables, and the compiler should report a program that uses the same addresses. An `extern section` in the file is not enough: in the program it would mean that the assembler may put variables there. It needs something that says "full".
- **Addresses change with each version of the ROM.** A variable can be pinned inside its section, `[at(0xC004)] char last_key;`, and a function, too (D341). Otherwise programs are compiled for one version, or the ROM has a table of jumps. The same question as for [banks](zc_banks.md).
- **Calls need a fixed convention.** Today every function has one. As soon as the optimizer chooses registers itself (9d, 11), an exported function has to keep the usual one, as one whose address is taken.
- **`[destroys]`:** without it, a caller expects that nothing is valid. The compiler could write what it knows.

## 5. Compression

**Put aside for a long time (owner, 2027-01-02, D353).** A ROM will not have so many start values that packing them is worth it, and constants are better used directly in the ROM, as otherwise they take space twice. What may come is a routine in the ROM that unpacks images which user programs load.

The owner wants a small and efficient method, perhaps with its routine in the ROM. Then a program pays nothing for it. Without that, it is too much for the start values of variables alone, and is worth it for pictures, levels, and code that runs in RAM.

- **Known methods,** with the size of their smallest usual routine for the Z80. From search results, not verified yet: [ZX0](https://github.com/einar-saukas/ZX0) 68 bytes, [ZX7](https://worldofspectrum.org/pub/sinclair/games-info/z/ZX7.txt) 69 bytes, [LZSA1](https://github.com/emmanuel-marty/lzsa) 67 bytes. [ZX1](https://github.com/einar-saukas/ZX1) packs about 1.5 % worse than ZX0 and unpacks about 15 % faster. To do before choosing: licenses, and a measurement with our own pictures and code.
- **Who packs:** `zasm`. Only there, all bytes are known, with their addresses. The optimizer of `zcc` works before that.
- **What it needs first:** a section that is *stored* in one place and *used* in another. `zasm` has planned this as `relocate`; ZC has nothing for it. The same is needed for programs that move their own code (to-do list).
- **The difficulty:** the packed size depends on the bytes, and these contain addresses, which depend on the packed size. Packed sections behind everything else avoid this.
- **Then** an attribute such as `[packed]` at the section, and a library routine that unpacks it when the program asks.

- **Packed values** (question of the owner, 2027-01-02) are not circular by themselves. Numbers and text can be packed before anything has an address. Only values that contain addresses are a problem, such as a `const char*` with a start value: the packed size depends on the address, and the address can depend on the packed size. Two ways out: such values stay unpacked in a row of their own, or the packed block stands behind everything else, so that its size moves nothing. The row needs a mark for "packed", and keeps its 6 bytes if the packed data have their own end mark.

## Order

| Step | What | Needs |
|---|---|---|
| 10.3a | `extern section` in `zcc` and `zasm` instead of `noload`; Studio, examples, documents. **Done** | D346 |
| 10.3b | **Done.** Variables in it get addresses. Example: a second screen on tape | 10.3a |
| 10.4a | **Done.** `MEMORY_TABLE` and `<memory.zc>` with `set_memory` (D352), instead of `init()` (D351) | 10.3b |
| 10.4b | **Done.** `line_editor.zc` as a ROM with `start` and `boot` and without `main`, tested on the emulator | 10.4a |
| 10.4c | **Done.** `<boot.zc>` in the library for the Z80, with `reboot` and the routines for 0x0038 and 0x0066 (D355, D356) | 10.4b |
| 10.5 | Normal `inline` functions are inserted (D342) | |
| own step | Handwritten headers, in several rounds (owner, on the to-do list in [zc_implementation](zc_implementation.md)) | D348 |
| perhaps | `export` and `--interface`; the parser remembers where a declaration ends | discussion; before the optimizer changes conventions |
| later | Stored here, used there; then compression | `relocate` in `zasm` |
