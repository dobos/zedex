# Memory banks and the ROMs of the interfaces

Status: steps 1 to 6 are built (128, +2 and +3, their addresses in the debugger, VS Code, Interface 1 and cartridges); step 7 is planned. Wanted by the owner on 2026-12-31 (D309, D315). Without sound, Microdrives and disk drives; programs come from TAP files.
The directories are agreed, see [structure](../../structure.md#larger-models-and-interfaces). Related: [contention](contention.md),
[hardware tricks](hardware-tricks.md).

## What the hardware does

**128 and +2.** The memory has four windows of 16K. Writing to port `7FFD` chooses what is behind two of them:

| Window | Shows |
|---|---|
| `0000` | ROM 0 (menu and editor) or ROM 1 (BASIC of the 48K): bit 4 |
| `4000` | always bank 5, the normal screen |
| `8000` | always bank 2 |
| `C000` | bank 0 to 7: bits 0 to 2 |

Bit 3 shows the screen of bank 7 instead of bank 5, wherever the CPU sees it. Bit 5 locks the port until a reset. The board only looks at two address lines,
so every port with A15 = 0 and A1 = 0 is meant.

**Example:** `LD BC,0x7FFD`, `LD A,0x14`, `OUT (C),A` shows bank 4 at `C000` and ROM 1 at `0000`.

**+2A and +3.** Four ROMs, and a second port `1FFD`. Its bit 2 is the high bit of the ROM number. With bit 0 set, there is no ROM at all, and bits 1 and 2 choose
the banks of all four windows: 0 1 2 3, 4 5 6 7, 4 5 6 3 or 4 7 6 3. The ports are decoded more strictly: `7FFD` needs A15, A14, A1 = 0, 1, 0, and `1FFD` needs
A15 to A12 = 0001 and A1 = 0. Bit 5 of `7FFD` locks both ports, and its bit 3 chooses the screen in every layout; for these two points, the source is the emulator
Fuse. Bits 3 and 4 of `1FFD` are for the motor of the disk drive and the printer. We ignore them. Bit 6 of port `FE`, the tape input, is always 0 without a tape.

**Interface 1** has 8K of ROM, visible twice in `0000-3FFF`. It appears with the fetch from `0008` (an error, `RST 8`) or `1708` (closing a stream) and
disappears after the `RET` at `0700`. So it sees every error of BASIC first, and gives commands such as `CAT` a meaning.

**Interface 2** has no ROM. Its cartridge has 16K and hides the ROM of the computer completely. On a 48K, `--cartridge FILE` therefore does the same as
`--rom FILE`; on a 128, it hides both ROMs.

## What an experiment showed

A quick version outside of the project, with the original ROMs:

- 128, +2 and +3 show their menus. The first line of the menu loads `text.zc` from a TAP file, and it runs.
- **The +3 ROM calls itself "128 +2A"** and offers `Drive M:`, because it finds no disk controller. So a +3 without a drive *is* a +2A, and needs no change of the ROM.
- **Interface 1 works without a Microdrive.** `CAT 1` answers `Microdrive not present`. The first error moves the BASIC program from 23755 to 23813, as on
  the real machine: the interface needs 58 bytes for its variables.
- **The tape routines are at the same addresses** in ROM 1 of the 128 and +2 and in ROM 3 of the +3: `0556`, `04C2`, `053F`. This answers an open question
  of [structure](../../structure.md). These ROMs differ from `48.rom` mainly in the free space from `386E` to `3CFF`.
- `tape play` refused at the menu, because it looked for the tape routines in the visible ROM only. Solved in step 2.
- The debugger showed wrong names: in the menu of the 128 it said `dec_jr_nz+B`, a name that belongs to the ROM of the 48K. Since step 3, names
  belong to one memory, so `48.dbg` is used only for ROM 1.

## How it is built

**Banks** (D319). The machine owns all ROMs and banks, in `memory.rs`; each has a name, such as `rom1` or `3`, and a mark if it is slow. `device/paging.rs` has only the port `7FFD`, later also
`1FFD`, and says which memory is visible where and which one is displayed. The ULA has no memory: it gets the handle of the one it draws from, no matter where the CPU sees it. The machine builds its
table again when a device says that something changed. A slow bank is slow wherever it is visible, see [contention](contention.md).

**Models.** `model/spectrum128.rs` and `model/spectrum_plus3.rs`; the programs are `spectrum128`, `spectrum_plus2` and `spectrum_plus3`. 128 and +2 have the same board and
differ only in the ROM. The +3 differs in the number of ROMs, the slow banks and the ULA (`Board`); four ROMs also mean the second port. The clock is 3.5469 MHz. The banks are called `0` to `7`, the ROMs `rom0` and `rom1`.

**ROM files.** `--rom` takes one file with 32K or 64K, or several files of 16K in order: `--rom 128-0.rom 128-1.rom` (D317).
The original ROMs come in this form. So an option may have several values; one that takes a single value reports the second as a mistake.

**Interfaces.** `extension/interface1.rs` is a device that watches instruction fetches. Its ports stay unanswered. A cartridge needs no device: it is the ROM at `0000` under
the name `cart`. Both together are refused, because it is not known what the hardware does then. Interface 1 fits 16K and 48K
first. To check before the 128 gets it: what it does while ROM 0 is visible. The interfaces do not fit the +2A and +3, as far as known: these lack the signal that switches the
ROM off (not looked up).

**Debugger.** What the CPU sees at an address gets a name, such as `rom0`, `rom1`, `4` or `if1`:

- Breakpoints: see [below](#addresses-and-breakpoints).
- A debug file belongs to one memory. `48.dbg` is used for ROM 1 of the 128 and ROM 3 of the +3, except in the part that is different. The other ROMs show plain addresses,
  because we have no names for them.
- The device `paging` has the registers `rom`, `bank`, `screen` (5 or 7) and `locked`. `set paging.bank 3` works even if the port is locked. `dump 3@0123` shows memory that is not visible.

**Tape.** The drive accepts a tape if *any* ROM of the machine has the routines, but works only while this ROM is visible. `tape run` holds ENTER from the reset on: the first line of the
menu loads from tape. The 48K gets `LOAD ""` instead. `basic LINE` works in 48 BASIC
only, and says so elsewhere: 128 BASIC takes letters instead of keywords.

## Addresses and breakpoints

The problem: with banks, an address no longer says which code is meant. `C123` can be in 8 banks, and `0556` in 2 to 4 ROMs. It is virtual memory with a small
page table: four entries, set by an `OUT`. So there are two kinds of address, and the debugger knows both (D318):

| Written | Meaning | As a breakpoint |
|---|---|---|
| `C123` | CPU address, in whatever is visible | stops in every bank |
| `3:C123` | the same CPU address, with bank 3 there | stops only if bank 3 is there |
| `3@0123` | address in the bank: byte `0123` of bank 3 | stops wherever this byte is executed |

So `:` is always followed by a CPU address, `@` by an address in the bank, `0000` to `3FFF`.

- **ROMs** are `rom0` to `rom3`: `rom1:0556`, `rom1@0556`. The 48K has only `rom0`. Interface 1 is `if1`, a cartridge `cart`.
- **Hidden banks:** `dump 3:C123` and `dump 3@0123` show the same bytes, even if bank 3 is not visible. A breakpoint there can only stop
  while the bank is visible.
- **`:` and `@` differ** as breakpoints only if a bank can appear in two places: `5:C123` stops only at `C123`, `5@0123` also at `4123`.
- **Impossible addresses are refused:** `0:4123` on a 128, `3@4000`, `8:C000`.
- **Source lines:** `demo.asm:84` stays. If a digit from 0 to 7 or a name such as `rom1` is in front of the colon, it is a bank. A source file with such a name has to be written with its
  directory, `./3:84`.
- **Registers:** `3:$hl` is bank 3 at the address in `HL`.
- **Conditions** (wanted by the owner): `break 8100 if 3:C000` stops only while bank 3 is at `C000`, for code outside of the bank that works on its data.
  `break 8100 if 3@0123 == 05` compares a byte, even in a hidden bank (this form was proposed by the agent). They are checked only when the CPU reaches the address.
- **A name or a source line means its own memory:** `break LD_BYTES` never stops in another ROM, because a debug file belongs to one memory. `symbols FILE rom1` says to which.
- **On a 48K**, nothing changes. On larger models, every stop shows the memory: `3:C123`.
- **Speed:** the memory is only looked up when the address fits, so a run without breakpoints is as fast as before. A program that does nothing but
  switch banks runs 15 % slower in the emulator, because the layouts are noted, see [below](#how-it-works).
- **`next` and `finish`** count calls, not addresses, so they keep working when a called routine switches banks. The list of calls and the history have to note the memory of each address,
  because it can be hidden when they are shown.
- **Step by line** has to compare the memory, too: after an `OUT` that switches the bank, the same address is other code.
- **Not solved by this:** in which bank a ZC program above `C000` is. As long as ZC has no banks, it counts as bank 0.

### How it works

- **Layouts.** A layout says which memory is behind each CPU address (`memory/layout.rs`). The machine keeps every layout that has occurred and gives it a number. There are few:
  2 ROMs and 8 banks make 16, and the +3 has 36. An entry of the history or of the call list only stores this number, and can still say later which bank was there.
- **Places.** The three written forms are the three cases of `Place` in `debug/places.rs`. A breakpoint is a place, perhaps with a condition. The memory of a place is
  compared only after the address has fit.
- **Names** have a layout for each program: the memories that are visible if a program switches nothing (ROM 1, banks 5, 2 and 0). The model says which these are. `symbols FILE 3`
  puts another bank in, and `load` takes the memories that received the bytes.
- **Impossible addresses:** a device lists every way in which it can make its memories visible, so the debugger can refuse `0:4123` without knowing the 128.
- **Without banks** (16K, 48K), no memory is shown and everything is as before.

- **ROMs that appear during a fetch** (Interface 1). The debugger shows what the CPU sees now and does not anticipate what the hardware will do (D323). At `0008` this is `rom0`, and
  after the step `if1`. What this means for the user is in the [manual](../../debugger.md#quirks). A call stores both layouts, before it and after it.

**Tests:** `tests/integration/debug/places.rs` covers the exit of step 3, unit tests cover layouts and places. Parts of the code were broken on purpose to see whether
the tests notice; two gaps found in this way are closed. The Interface 1 has tests of its own, with invented and with the
original ROMs.

### In VS Code

Read in [its source](https://github.com/microsoft/vscode/tree/main/src/vs/workbench/contrib/debug) and the [protocol](https://microsoft.github.io/debug-adapter-protocol/specification), only the first and the last point are built:

- **Debug Console and function breakpoints** (`+` in the Breakpoints panel) send text, so all three forms work, with names and conditions as after `break`. **Built** in step 4. Registers are refused, because VS Code
  keeps the text for the next start. The debugger has one condition for each address: without one, the machine always stops there; two different ones are reported as a mistake.
- **Memory view:** the start is a text, too, but the view counts from 0 at this start. So it has to begin at `3@0000` for a bank or `0000` for the CPU; then the numbers are right.
  It needs the extension Hex Editor, which VS Code offers to install.
- **Disassembly view:** each line needs a number, by which VS Code finds breakpoints; lines with text are left out. So the bank goes in front of the CPU address: `0x3C123` for `3:C123`,
  `0x110556` for `rom1:0556`, `0x200008` for `if1:0008`. A breakpoint there always means one bank, and the view ends at the edge of a bank.
- **Visible banks:** a group in the Variables panel, `0000: rom1`, `4000: 5`, `8000: 2`, `C000: 3`. **Built** as *Visible memory*, for the selected frame: a caller shows what it saw.

## Steps

The 128 comes before the debugger. Only the 128 has hidden RAM and a bank that can be seen twice, so only there the new addresses can be tested.

1. **Preparation:** the ULA without its own memory, and each device can say which memory is behind an address and which memories exist.
   *Exit:* on 16K and 48K nothing changes, all tests pass. **Built.** The memories of the 48K are `rom0`, `low` (slow, with the screen) and `high`.
2. **128 and +2:** port `7FFD`, screen in bank 7, lock, several files after `--rom`, contention with their numbers, tapes from the menu.
   *Exit:* a program writes a different byte into each of the 8 banks and reads all back; both menus appear; a ZC program loads from the menu; the lock holds until a reset. **Built.**
3. **Addresses in the debugger:** `:` and `@` in all commands that take an address, breakpoints, debug files that belong to one memory, call list, history and step by line.
   *Exit:* `break 3:C123` does not stop in bank 4; `break 5@0123` stops at both addresses; `dump 3@0123` shows a hidden bank; no names of the 48K in ROM 0; `next` works when
   an interrupt switches banks. **Built.**
4. **VS Code:** 128 and +2 in the list of machines, function breakpoints, the group with the visible banks.
   *Exit:* a program for the 128 started with `F5`; all three kinds of address in the Breakpoints panel. **Built** as version 0.8.0, tested with the real emulator, but not in a window of VS Code.
5. **Interface 1 and `--cartridge`**, for 16K and 48K. *Exit:* `CAT 1` answers as above; `break if1:000B` stops after the interface has taken over; a ZC program loads and runs. **Built**, as version 0.9.0 in VS Code.
6. **+2A and +3:** port `1FFD`, four ROMs, the four layouts without ROM, their contention. *Exit:* as in step 2, for each layout. **Built**, as version 0.10.0 in VS Code.
7. **Memory view and disassembly view** in VS Code.

Each step ends with a test by the owner. Contention for the 48K is done, see [contention](contention.md).

## Left for later

- How a ZC program uses more than 64K, and how it chooses board and ROM (D22).
- Sound chip, Microdrives, network and serial port of Interface 1, disk drives, the joysticks of Interface 2.
- Names for the other ROMs. They would need a disassembly.
- The faulty circuit of the 128 where *reading* port `7FFD` changes the banks. The FAQ does not mention it.

**Not verified for the 128:** the length of the interrupt. The FAQ gives none, so it stays at 32 T-states as on the 48K. Also not stated is what the port holds after switching on;
0 fits, because the ROMs start with it.
