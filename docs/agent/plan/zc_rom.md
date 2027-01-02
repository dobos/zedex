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

Variables in a section that is not in the image work since step 10.3, and `init()` sets them since 10.4a. `line_editor.zc` runs as a ROM and calls it at the beginning of `main`. Its own characters are a constant with `[at(0x3D00)]`.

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
| Variable in an `extern section`, global or `static` | the assembler | `init()` |
| `[at(...)] extern` variable | the source: something else has chosen it | something else |

- **Global and `static` variables** are treated in the same way there. The name of a `static` one is only known in its function, so other programs cannot learn its address, but its memory is taken all the same.
- **How they get there:** `[variables(ROM_VARIABLES)]` at the section of the ROM sends all variables there. `[section(ROM_VARIABLES)]` does it for one variable, `use section` for a file. `readonly` alone sends nothing anywhere: it only makes a variable in this section an error (`C0807`).
- **Rules:** no functions, no constants, no `[file(...)]`.
- **An `override`** can make a section `extern`, but not the other way round. Nobody has needed it.
- **`zasm`** has the same word, `section work, start = 0xC000, size = 0x400, extern`.

## 2. Setting the variables

Decided (owner, D347): `boot()` is a function of the program and sets the variables itself, with an inline function from the compiler. This does not happen automatically, because `boot()` may have to do other things before, such as finding out how much RAM there is, or switching banks. Changes D224, where `boot()` was the routine of the compiler.

    [noreturn]
    void boot() {
        ...                         // find the RAM, switch banks
        init();                     // from the compiler, no CALL
        ...                         // hardware, screen, then the endless loop
    }

- **What it does** for each `extern section`: clears one block, copies another (D225). About 13 and 11 bytes, `LDIR` both times. It needs no variables and no stack.
- **Name:** `init()` (owner). `reset` is misleading, because variables that were loaded from tape are not set again, and `initialize_variables` is too long.
- **Names with a meaning:** `main` for a tape, and `init` for every program. `boot` needs none, see below.
- **Every program can use it** (owner, D351), and it always means the variables of this program. If a program imports the "header" of a ROM that has an `init`, this must not be taken for it. So nobody else can have the name: such a header is refused (`C0502`). The `init` of a ROM stands inside of its `boot()` and has no address that others could call.
- **Without a call** (owner): allowed, because another tape can set the variables later. If not, this is a mistake of the programmer, so there is a warning. Its text depends on whether the program is a ROM: it is one if it stores a section that contains the address 0.
- **Until it is called,** the variables have random values. The compiler cannot verify what `boot()` uses before; it only warns if nobody calls the function at all (`C1016`, G5).
- **It can be called again,** for example to start a game anew.
- If a program on tape is started twice without loading it, its variables have their old values. Open whether anything should be done.

## 3. What is at 0x0000?

Neither `boot` nor `main`, but a few bytes of assembly. After a reset, `SP` has no defined value, and a ZC function needs the stack at once. And there are only 8 bytes up to `RST 0x08`, if the restarts are used.

| | Tape | ROM |
|---|---|---|
| Entered by | BASIC, with `CALL` | the Z80 at 0x0000 |
| First | nothing | `start`: `DI`, `LD SP`, `JP boot`: 7 bytes |
| Then | `main()`, may return | `boot()`, never returns: there is nobody to return to |
| Variables | loaded with the tape | `boot` calls `init()` |

- **The part for the processor provides it** (owner, D347). Proposed by the agent: as a library file, `import <start.zc>;`, so that a program can read it and `override` it. The instructions belong to the Z80, but the top of the stack to the platform: a 16K Spectrum has no RAM at 0xFFFE. This is what others call crt0: here it is a ZC file and not a part of the compiler. Later, the routines for `RST` and the interrupt could be there, too.
- The compiler does not have to know the names `start` and `boot`. If `boot` is missing, `JP boot` is an error anyway.

**Which addresses must stay free? (Question of the owner, 2027-01-01.)** Neither `zasm` nor `zcc` knows any: without an `[at(0x0038)]` function, normal code goes across 0x0038 without a message. But everything with `[at]` stays where it is, and the rest goes around it. So the file of the library is enough, if it has a small routine for each address that the hardware jumps to:

| Address | When | In `start.zc` |
|---|---|---|
| 0x0000 | reset | `start`: `DI`, `LD SP`, `JP boot` |
| 0x0008 to 0x0030 | only if the program has `RST` | nothing, so that other code can use the space |
| 0x0038 | 50 times a second, after `EI` in `IM 1`; also `RST 0x38`, which is the byte 0xFF | `handle_interrupt`: `EI`, `RET` |
| 0x0066 | NMI, also after `DI` | `handle_nmi`: `RETN` |

- *Tried:* such a file compiles today, and the other functions go into the gaps: 0x0007, and from 0x0068 on.
- *An `override` keeps the address* (D348, built): `override naked void handle_interrupt() { ... }` is enough.
- *With a block or `extern`?* (Question of the owner.) Both work. But an `extern` function that nobody overrides keeps nothing free: other code can be at 0x0038 then, without a message. So `start.zc` should have real routines, 2 bytes each.
- *How much space is there?* (Question of the owner.) Up to the next thing with an address, and nobody has to write it down. A routine of 62 bytes at 0x0038 fits if nothing is at 0x0066, and the rest of the program goes behind it. With `handle_nmi` there, it is the error `Z0607`, which names both lines. A longer routine only has a `JP` there.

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

The owner wants a small and efficient method, perhaps with its routine in the ROM. Then a program pays nothing for it. Without that, it is too much for the start values of variables alone, and is worth it for pictures, levels, and code that runs in RAM.

- **Known methods,** with the size of their smallest usual routine for the Z80. From search results, not verified yet: [ZX0](https://github.com/einar-saukas/ZX0) 68 bytes, [ZX7](https://worldofspectrum.org/pub/sinclair/games-info/z/ZX7.txt) 69 bytes, [LZSA1](https://github.com/emmanuel-marty/lzsa) 67 bytes. [ZX1](https://github.com/einar-saukas/ZX1) packs about 1.5 % worse than ZX0 and unpacks about 15 % faster. To do before choosing: licenses, and a measurement with our own pictures and code.
- **Who packs:** `zasm`. Only there, all bytes are known, with their addresses. The optimizer of `zcc` works before that.
- **What it needs first:** a section that is *stored* in one place and *used* in another. `zasm` has planned this as `relocate`; ZC has nothing for it. The same is needed for programs that move their own code (to-do list).
- **The difficulty:** the packed size depends on the bytes, and these contain addresses, which depend on the packed size. Packed sections behind everything else avoid this.
- **Then** an attribute such as `[packed]` at the section, and a library routine that unpacks it when the program asks.

## Order

| Step | What | Needs |
|---|---|---|
| 10.3a | `extern section` in `zcc` and `zasm` instead of `noload`; Studio, examples, documents. **Done** | D346 |
| 10.3b | **Done.** Variables in it get addresses. Example: a second screen on tape | 10.3a |
| 10.4a | **Done.** `init()` clears and copies, for every program; the warning `C1016` if nobody calls it (D351) | 10.3b |
| 10.4b | `line_editor.zc` as a ROM with `start` and `boot`, tested on the emulator. Its own characters are **done** | 10.4a |
| 10.4c | `<start.zc>` in the library, with the routines for 0x0038 and 0x0066 | 10.4b |
| 10.5 | Normal `inline` functions are inserted (D342) | |
| own step | Handwritten headers, in several rounds (owner, on the to-do list in [zc_implementation](zc_implementation.md)) | D348 |
| perhaps | `export` and `--interface`; the parser remembers where a declaration ends | discussion; before the optimizer changes conventions |
| later | Stored here, used there; then compression | `relocate` in `zasm` |
