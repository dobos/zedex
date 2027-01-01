# Banks, several ROMs and movable code in ZC

Status: **proposal, for discussion** (asked by the owner, 2027-01-01). Nothing is decided. Continues R12 and R27 of [zc_discussion](zc_discussion.md) and the open question D22. Related: [memory banks](memory_banks.md).

## Three different things

| | Address is known | Example | What it needs |
|---|---|---|---|
| **Banked** | when compiling; several parts share it | level 1 and level 2, both at `C000`; ROM 0 and ROM 1, both at `0000` | sections that know their bank |
| **Copied** | when compiling; stored elsewhere | a fast routine in the ROM that runs in RAM | a section that says where it is stored |
| **Relocatable** | only when it is loaded | a command from tape, put where memory is free | a list of all addresses inside, and a loader |

**Banks do not need relocatable code,** as long as a page always appears in the same window.

## What works today (tried 2027-01-01)

Two sections with the same `start` and a `file` each:

    section LEVEL_1 { start = 0xC000; size = 0x4000; file = "level1.bin"; }
    section LEVEL_2 { start = 0xC000; size = 0x4000; file = "level2.bin"; }

- `zasm` and `zcc` accept this and write both files. So the same address can be used more than once already.
- **Missing:** `--tap` leaves these files out without saying so.
- **Missing:** a function in `LEVEL_1` can call one in `LEVEL_2`. There is no message, and the program would crash.
- **Missing:** the debug file does not say which bank an area belongs to, so the debugger cannot tell the names apart.

## One address space of 128K?

Not proposed. The CPU only has 16 address bits. An address with a bank would need 3 bytes, and each access could need a switch: about 42 T, while reading a byte takes 7. Such addresses are useful in the tools: the debugger already has them, `3:C123`.

## Proposal: the bank belongs to the section

    section LEVEL_1 { start = 0xC000; size = 0x4000; bank = 1; }
    section LEVEL_2 { start = 0xC000; size = 0x4000; bank = 3; }

Memory without `bank` is *common*: always visible. The compiler only knows that two banks at the same addresses are never visible together. How to switch is a function of the platform library, so the compiler knows no port.

**Step 1: output.** Each bank gets its own file or its own block on the tape with a loader, and the debug file names the bank. The program switches by itself.

**Step 2: checks.** A direct call or access from one bank to another is an error.

**Step 3: switching for some statements.**

    bank (LEVEL_1) {
        draw_map();         // visible here, a normal call
        move_enemies();
    }                       // the previous bank is back

The programmer decides where the time goes: one switch there and one back, however many calls are between them. The compiler checks that the code around it is in common memory. The notation is open.

**Step 4: functions that can be called from everywhere.** `[banked] void draw_map();` gets a small entry in common memory. It switches, calls, and switches back. Roughly 200 to 300 T for each call, compared with 27 T; calculated, not measured.
The address of such a function is that of its entry, so **function pointers keep 2 bytes**.

**What the compiler can do beyond that:** with the graph of calls from 9d, it can show how often calls cross banks, and later propose which functions should share one.

**The hole that stays:** a pointer to data does not know its bank. Taking the address of something in a bank could be allowed only where this bank is visible. A pointer stored in a variable can still be wrong.

## Several ROMs

The same with `start = 0x0000` and the number of the ROM as the bank. Two more points:

- **Common code must be in every ROM at the same address:** the entries of `RST`, the interrupt at `0038`, the routine that switches. Proposal: a section that is written into several banks. The assembler checks that it fits at the same place.
- **The port `7FFD` cannot be read.** A copy of its value must be in RAM, and it is written before the port. An interrupt between the two can then restore the right bank.

## Rules for programs with banks

- The stack is never in a window that is switched, and neither is the interrupt routine.
- Variables of a banked function may be in its bank, as they are only used while it is visible. Everything that others get by address must be in common memory.

## Copied code and start values: the same mechanism

A variable in RAM with a start value, in a program in ROM, is also stored at one place and used at another (D223). So one property can serve both, for example `stored_in = ROM`. This belongs to step 10 of the compiler and replaces `relocate` in ZC.

## Relocatable code

Only needed if the place is chosen while the program runs. `zasm` sees every address that it writes, so it can make the list. **A check for free:** assemble the same source for two places and compare the bytes; exactly the places in the list may differ.
Proposal: later, when our language wants to load parts from tape. Nothing in the steps above makes it harder.

## Agenda: the block `bank (NAME) { }`

**To discuss in detail with the owner before anything of step 3 is built** (wish of the owner, 2027-01-01). Nothing here is decided.

1. **What stands in the brackets?** The name of a section, `LEVEL_1`; a number, `3`; or also a variable, as in `bank (level) { }`? With a variable, the compiler does not know what is visible, so it cannot check calls.
2. **Leaving early.** `return`, `break`, `continue` and `goto` out of the block have to bring the old bank back. Does the compiler do that, or are they errors? What about a `[noreturn]` function that is called inside?
3. **Which bank comes back?** The one that was there before, which has to be remembered, 2 bytes on the stack; or a fixed one, which is faster.
4. **Blocks inside of blocks,** also through calls: a function in common memory that is called in the block can have a block of its own.
5. **Who switches?** A function of the platform library with a fixed name, as for operators (D128)? Which registers may it change? `7FFD` needs a copy in RAM. The +2A and +3 have a second port and layouts without ROM, so "which bank in which window" may not be enough.
6. **What is allowed inside?** Only calls, or also data: `bank (LEVEL_1) { u8 tile = map[i]; }`. May the address of something in the bank leave the block?
7. **Where may the code with the block be?** In common memory only. Is code in one bank that wants another one an error, or does it go through an entry?
8. **Does a function say what it needs?** With `[needs(LEVEL_1)]` or the like, a helper in common memory could use the bank of its caller without switching again.
9. **Interrupts:** the routine can come between writing the copy and writing the port. Is it part of the library function, or a rule for the programmer?
10. **ROMs:** is `bank (ROM_1) { }` the right way to call the 48K ROM from a program in the ROM of the 128?
11. **Syntax:** a new keyword, or something that exists, such as an attribute in front of a block, `[bank(LEVEL_1)] { }`? Attributes in front of `asm` exist already.
12. **Is the block needed at all,** or are `[banked]` functions of step 4 enough? The block saves switches if several calls follow each other.

13. **Or function pointers?** (owner, 2027-01-01) Each bank begins with the same table of function pointers, see "switching banks with function pointers" in [zc_implementation](zc_implementation.md). A step of its own.

## Questions

1. Steps 1 and 2 with step 10 of the compiler, steps 3 and 4 afterwards?
2. Is a block such as `bank (NAME) { }` right, or only functions? **On the agenda,** see above.
3. May common code call a function in a bank without such a block, if the program has switched by itself? Proposal: an error, except with a cast or an attribute that says so.
4. Should our own ROM have a version with more than 16K for the 128, or is it only about programs in RAM?
