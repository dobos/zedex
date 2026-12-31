# Memory banks and the ROMs of the interfaces

Status: plan, not built. Wanted by the owner on 2026-12-31 (D309, D315). Without sound, Microdrives and disk drives; programs come from TAP files.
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
A15 to A12 = 0001 and A1 = 0.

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
- **`tape play` refuses at the menu**, because it looks for the tape routines in the visible ROM only.
- **The debugger shows wrong names:** in the menu of the 128 it says `dec_jr_nz+B`, a name that belongs to the ROM of the 48K.

## How it is built

**Banks** (D33). `device/paging.rs` is one device with all banks, the ROMs and the ports `7FFD` and `1FFD`. The picture, the keyboard and the interrupt stay in
`device/ula.rs`, but this part no longer owns the memory: it gets the bytes of the screen that is shown. The 48K uses it with one bank. The machine already renews
its page lists when a device says that something changed, so the CPU needs nothing new. Slow banks are marked for [contention](contention.md).

**Models.** `model/spectrum128.rs` and `model/spectrum_plus3.rs`; the programs are `spectrum128`, `spectrum_plus2` and `spectrum_plus3`. 128 and +2 have the same board and
differ only in the ROM. The clock is 3.5469 MHz.

**ROM files.** `--rom` takes one file with 32K or 64K, or several files of 16K in order: `--rom 128-0.rom 128-1.rom` (D317).
The original ROMs come in this form. So an option may have several values; one that takes a single value reports the second as a mistake.

**Interfaces.** `extension/interface1.rs` is a device that watches instruction fetches; a test of today has such a device. Its ports stay unanswered. It fits 16K and 48K
first. To check before the 128 gets it: what it does while ROM 0 is visible. The interfaces do not fit the +2A and +3, as far as known: these lack the signal that switches the
ROM off (not looked up).

**Debugger.** What the CPU sees at an address gets a name, such as `rom0`, `rom1`, `bank4` or `interface1`:

- Breakpoints: see [below](#breakpoints-and-names-proposal).
- A debug file belongs to one memory. `48.dbg` is used for ROM 1 of the 128 and ROM 3 of the +3, except in the part that is different. The other ROMs show plain addresses,
  because we have no names for them.
- The registers of the paging device show both ports and what is in each window. Memory that is not visible can already be shown as a memory area of a device.

**Tape.** The drive accepts a tape if *any* ROM of the machine has the routines. `tape run` presses ENTER at the menu, where the 48K gets `LOAD ""`. `basic LINE` works in 48 BASIC
only, and says so elsewhere: 128 BASIC takes letters instead of keywords.

## Breakpoints and names: proposal

Not decided yet. The problem: with banks, an address no longer says which code is meant. `C123` can be in 8 banks, and `0556` in 2 to 4 ROMs.

1. **A name or a source line means its own memory.** `break LD_BYTES` and `break game.zc:57` know where they belong, because the debug file belongs to one memory. They never
   stop in another bank. This is the usual way, also in VS Code, and needs no new notation.
2. **A plain address means every memory:** `break 0556` stops in each ROM. The other choice, only the memory that is visible now, looks practical but fails without notice: who types
   `break 0556` in the menu of the 128 (ROM 0) wants the tape routine of ROM 1, and would wait forever. One stop too many is seen at once, a missing one is not.
3. **A certain memory is written behind the address:** `break 0556 in rom1`, `break C123 in bank4`. Not `rom1:0556`, because `demo.asm:84` already means a file and a line. The same
   words work for `dump`, `disassemble`, `until` and `symbols FILE in rom1`.

Every stop names the memory if there is more than one possibility: `0556 in rom1`.

- **A breakpoint is an address of the CPU plus a memory,** not a place in a bank. Bank 2 is always at `8000` and can be at `C000`, too; a program made for `8000` runs only there.
- **Speed:** the memory is only looked up when the address fits, so a run without breakpoints is as fast as now.
- **`next` and `finish`** count calls, not addresses, so they keep working when a called routine switches banks. The list of calls and the history have to note the memory of each address,
  because it can be hidden when they are shown.
- **Step by line** has to compare the memory, too: after an `OUT` that switches the bank, the same address is other code.
- **Not solved by this:** in which bank a ZC program above `C000` is. As long as ZC has no banks, it counts as the bank that is visible when the tape is loaded.

## Steps

1. **The debugger knows which memory is visible**, and Interface 1 with it as the smallest example; `--cartridge`.
   *Exit:* `CAT 1` answers as above; a breakpoint in the ROM of the interface does not stop in the ROM of the 48K; no wrong names; a ZC program loads and runs.
2. **The ULA without its own memory**, for 16K and 48K. *Exit:* nothing changes, all tests pass.
3. **128 and +2:** port `7FFD`, screen in bank 7, lock, several `--rom`, contention with their numbers.
   *Exit:* a program writes a different byte into each of the 8 banks and reads all back; both menus appear; a ZC program loads from the menu; the lock holds until a reset.
4. **+2A and +3:** port `1FFD`, four ROMs, the four layouts without ROM, their contention. *Exit:* the same, for each layout.
5. **Studio and documents:** list of machines, tapes started from the menu.

Each step ends with a test by the owner. Contention for the 48K is done, see [contention](contention.md).

## Left for later

- How a ZC program uses more than 64K, and how it chooses board and ROM (D22).
- Sound chip, Microdrives, network and serial port of Interface 1, disk drives, the joysticks of Interface 2.
- Names for the other ROMs. They would need a disassembly.
- The faulty circuit of the 128 where *reading* port `7FFD` changes the banks.
