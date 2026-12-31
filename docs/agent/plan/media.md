# Tapes and other media

Status: steps 1 and 2 are done (D53 to D56, D64). Dialogs (steps 3 and 4) come after ZC. The code: `zemu/src/device/drive.rs`,
`zemu/src/target/platform/spectrum/device/tape/` and `zemu/src/debug/console/session.rs`. For users, see [the manual](../../debugger.md#loading-and-saving-with-tape-files).

Related: [emulator](emulator.md) (hardware), [debugger](debugger.md), [display](display.md),
[rom](rom.md) (tape format of our ROM).

## Goal

When the program in the machine wants to load or save, the emulator notices it and can

1. serve it at once, by copying the bytes between memory and a TAP file, or
2. stop and ask for a tape: in the debugger now, in a window with a file dialog later.

This must work with and without a debugger. The debugger and the driver must not know anything about
the Spectrum.

## What existed before

The debugger command `tape FILE` (now `device/tape.rs`) stopped at the ROM routine `0556`, copied a block and
continued at the end of the routine. The transfer itself was right and stayed. What was missing:

- It worked only while this command ran. After `run` or `step`, or without a debugger, nobody served the ROM.
- The program could not ask. The user had to know in advance that a tape is needed.
- It could not save.

**Scope:** only the standard way to load and save, through the routines of the ROM. Games with a loader of
their own are not part of this; they need the tape signal of phase 6.

## The idea: the ROM is patched, but from outside

Loading and saving go through two routines of the ROM. When the CPU arrives at one of them, the emulator does
the work instead, and the program goes on at the end of the routine. The registers say what to do: kind
of block, address, length, load or compare.

A small **profile** for each ROM says where these routines are. Everything else is the same for all ROMs.

The bytes of the ROM are not changed, although that would also work, with an instruction that the Z80 does
not have. Intercepting the address has the same effect, and

- the debugger shows the true code of the ROM, and a comparison with the file still fits;
- the ROM in the emulator is the one that goes into the real machine;
- it can be switched off at any time, to test the tape code of our own ROM.

## Parts

```
 emulator (any machine)      spectrum                    zemu::host, debug (any machine)
 Machine -- asks --> Drive <== TapeDrive, RomProfile     who answers: command line,
    |                                                    debugger, web page
    +-- Request --------------------------------------->  shows it, inserts a file
```

### Drive: interface in `zemu`, like `Device`

A drive holds one medium: a tape, later perhaps a disk. It can

- list the addresses at which the CPU is to be intercepted;
- handle such an address, with access to the machine.

Inserting and ejecting are not part of the interface, because media differ: `TapeDrive` has methods of its own for them.
It is a handle that can be cloned, one for the machine and one for the debugger command.

The answer of a drive at an address is one of three:

| Answer | Meaning | The machine |
|---|---|---|
| Not mine | other code is at this address | executes the instruction as usual |
| Served | the bytes are copied, registers are set, `PC` is at the end of the routine | goes on there |
| Waiting | a medium is needed | stops **before** the instruction, with a request |

`TapeDrive` reads and writes files through `FileAccess` of `zemu::host`, so they can also be on the computer of `zdb`. The
page of step 4 can become a further place there.

### Request: a description for the user, in `zemu`

- Drive: `tape`.
- Action: load, compare or save.
- Reason: no medium, end of the medium, or nowhere to save.
- Text from the drive, such as `Bytes: level2, 6912 bytes`.

A disk controller of another machine could make the same request without any address, when its drive is
empty.

### Machine

- `step` checks before each instruction whether a drive watches this address. One lookup in a table
  with an entry for each 256 bytes; it is empty for machines without drives. Comparing with a list of addresses was 11% slower.
- While a request is open, the machine stands still: no instruction, no time, no interrupt. So the result
  is the same however long the user takes. `step` says so, and every loop that waits for the clock, such
  as `run_cycles`, has to end then.
- The request is closed by inserting a medium, or by *going on without*.
- **Going on without** asks the drive once more, and executes the real code if the request is the same. A new problem,
  such as a file that cannot be written, is a new request. The ROM then waits for a signal, as on a real machine
  without a tape, and BREAK ends that. Without this choice, the user could never leave.

### TapeDrive and RomProfile, in `target/platform/spectrum`

A profile holds what depends on the ROM. The transfer is the same for all. It is Rust code, not a text file: a
trait with one small type for each ROM. Finding the name needs logic, and a text file would end up as a
language of its own.

| Field | Original ROM |
|---|---|
| Routine that loads a block | `LD_BYTES`, `0556` |
| Routine that saves a block | `SA_BYTES`, `04C2` |
| Where both end | `SA_LD_RET`, `053F`: border, interrupts on, return |
| First bytes of the routines | compared each time, so another ROM is never touched |
| How to find the name that is wanted | see below |

Both routines take the kind of block in `A`, the address in `IX` and the length in `DE`. For loading, carry
means load, otherwise compare.

**Name.** `LD_BYTES` does not know it. But if the return address on the stack is `0771`, BASIC is looking for
a header, and the one it wants is in memory: kind at `IX-17`, name at `IX-16`, 10 characters, the first
one `FF` if any name will do. When saving, a block of kind 0 with 17 bytes is the header itself, with the
name at `IX+1`. In all other cases the request shows kind, address and length.

**Our own ROM** uses the same mechanism with a profile of its own. To keep it small:

- Its two routines take the same registers as the original ones. Then the code that copies is the same.
- Three labels are proposed: `tape_load`, `tape_save` and `tape_end`. The addresses change with every build, so they
  are read from the debug file next to the ROM. This file holds only addresses, no logic. No table has to be kept up to date by hand.
- Its header may have another layout. The profile then says where kind and name are.

So a new version of our ROM needs no change of the emulator. The original ROM has no such debug file in
every installation; its profile is fixed in the code.

## Loading

1. The CPU arrives at `0556` and the bytes there match the profile.
2. The tape has a block left: copy it as `load_block` does now, set the registers, go on at `053F`.
3. There is no tape, or it is at its end: request. The user inserts a tape, and the same step is repeated.

A game with several parts then simply stops at the end of the first tape and asks for the next one.

- As now, a wrong block or checksum is an error of the ROM, not of the emulator.
- The TAP files of the user are never changed.

## Saving

1. The CPU arrives at `04C2`. The ROM has already shown `Start tape, then press any key`, and the key was
   pressed.
2. If the block is a header, a new file begins: request, with a **suggested name**. The user accepts or
   changes it.
3. The data block that belongs to the header follows a second later. It goes to the same file without
   another question, because its length is the one in the header.

One `SAVE` is one file. The block is stored as kind, bytes and checksum, as TAP files have it. The driver writes
the file after every block, so nothing is lost if the emulator ends.

**Suggested name**

| Case | Suggestion |
|---|---|
| `SAVE "level2"` | `level2.tap`; characters that do not suit a file name become `_` |
| A block without a header, saved by a program | `block-8000.tap`, with its address |
| The file exists | `level2-2.tap`, then `level2-3.tap` |

The directory is the one of the last file, or else the current directory of the emulator.

**Existing files** are never overwritten by accident. `tape record` refuses, and `tape record --replace FILE` or
`tape record --append FILE` say what is wanted.

**One tape for everything:** `tape record --all FILE`, or the option `--record FILE`, puts all blocks into one file and
never asks. This suits scripts, tests, and programs with several parts.

## Who answers

| Situation | What happens |
|---|---|
| Files given with `--tape FILE` and `--record FILE` | served without any request, until the tape ends |
| VS Code attached | a message with a file dialog, see below |
| Debugger attached | the machine stops like at a breakpoint and prints the request |
| `--debug listen`, nobody attached | it waits, as at a breakpoint; the emulator prints the request |
| Web page open, no debugger | later: a window with the request, a file dialog and *Go on without* |
| Nobody can answer (batch run) | a message, then the machine goes on without, up to its limit |

If a debugger and a web page are both there, both show the request, and the first answer counts.

### In the debugger

Loading:

    > run
    the program wants to load from tape: Bytes: level2, no tape inserted
    LD_BYTES:
    0556  14           INC D
    suggestion: tape play level2.tap
    > tape play level2.tap

Saving:

    > run
    the program wants to save to tape: Bytes: level2, 6912 bytes (decimal)
    SA_BYTES:
    04C2  21 3F 05     LD HL,0x053F
    suggestion: tape record level2.tap
    > tape record level2.tap
    level2.tap is written, enter run to go on

**The suggested command is already in the input line.** The user presses Enter, edits the name first, or deletes
the line and enters something else. It is an ordinary command, so there is no special prompt, and scripts
can do the same.

- For loading, the file is only suggested if it exists. Otherwise the line has `tape play ` and waits for the name.
- The emulator sends the suggestion as a visible line of text. `zdb` recognizes it and fills the input line.
  `rustyline` can do this. With a simple program such as `nc`, the user still sees what to type.
- Files are on the side of `zdb` by default, as in all commands. Existing names are checked there too.

The commands follow a tape recorder. `tape` stays a tool that the program `spectrum48` plugs into the debugger, so
the debugger itself has no command for tapes:

| Command | Purpose |
|---|---|
| `tape` | show the files, the position and what is switched on |
| `tape play FILE` | insert a tape for loading, with the names from its debug file; the program reads it when it wants |
| `tape record FILE` | the next `SAVE` goes to this file; `--replace`, `--append` and `--all` as above |
| `tape eject` | take out the tape and end the recording |
| `tape run [--stop] FILE` | reset, insert, enter `LOAD ""` and run: what `tape FILE` does now |
| `tape off`, `tape on` | leave the ROM alone, for testing its own tape code; serve it again (default) |

- `rec` is short for `record`.
- `load` and `save` stay as they are: they copy between memory and plain files. (In gdb, these are `restore` and
  `dump`; its `load` loads a program and its `save` keeps breakpoints.)
- The suggested command comes from the tool too, because only the tool knows its commands.

**Other media** are other tools with commands that suit them, for example `microdrive insert 1 FILE` or
`disk insert a FILE`. A machine has only the commands of the hardware it has. See "Microdrive and floppy" below.

- `run`, `step` and all others go on without a tape if none was inserted, as they go on from a breakpoint.
- A breakpoint at `LD_BYTES` still comes first. `step` there carries out the whole transfer at once and says
  so. Use `tape off` to step through the code of the ROM.
- To see each block before it is copied, set a breakpoint at `LD_BYTES`.
- `Debugger::run` gets a new reason to stop, with the request and the suggested name.

### In VS Code

The request reaches the extension as data, not as text to be parsed: action, description, suggested name.
The extension opens the usual dialog of VS Code:

| Request | Dialog | Buttons of the message before it |
|---|---|---|
| Load | open file, only `*.tap` | *Choose file*, *Go on without*, *Stop here* |
| Save | save file, with the suggested name and directory | *Choose file*, *Go on without*, *Stop here* |

- After a file was chosen, the program goes on by itself. In the console, the user enters `run`, because
  the machine is paused in the debugger there.
- *Stop here* leaves the program paused at the request, for looking at registers and memory. *Continue* asks
  again.
- The save dialog of VS Code itself asks before it replaces a file, so the answer then means `--replace`.
- Closing the dialog without a file goes back to the message.
- With VS Code connected to another computer, dialog, extension and emulator are all on that computer, so
  paths fit.
- `launch.json` can name `tape` and `record`, for a program that should start without questions.

*Go on without* warns when saving: the ROM then plays its signal to nobody and reports success, but nothing is
stored.

The web page gets the same data. A browser cannot write to a path, so it offers the saved file as a download.

## Limits

- **Time stands still during a transfer.** Loading takes no emulated time, and there are no border stripes.
- **Games with loaders of their own** are not served. They read EAR themselves and wait for ever, as now.
- TZX files need pulses too.

## Microdrive and floppy

Not planned; this only checks that the design leaves room. These are different from a tape:

| | Tape | Microdrive, floppy |
|---|---|---|
| Order | from start to end | any sector at any time |
| Direction | a file to load, another to save | the same medium is read and written |
| Drives | one | several, with a number or letter |
| Handled by | the ROM of the Spectrum | a controller with ports, often with a ROM of its own |

A tape is always one file on the PC, with blocks in a fixed order. A disk can come from the PC in two ways:

| | Disk image | Directory of the PC |
|---|---|---|
| On the PC | one file with all sectors | ordinary files, one for each file on the disk |
| Emulated | the controller, as a `Device`; the true disk software runs | the calls of the disk software, such as open, read, write, close |
| Depends on | the hardware | the disk software: it needs a profile, like the ROM for tapes |
| Works for | everything, also copy protection if the image format has it | programs that use the official calls |
| Good for | existing disks | our own work: `zasm` writes a file, and the program can open it at once |

A third way lies between them: build an image in memory from a directory when the disk is inserted. It needs no
profile, but knowledge of the disk format, and writing changes back is harder.

For both ways the commands could be `disk insert a game.dsk` and `disk insert a my_directory/`. A drive must
therefore not assume that a medium is a single file. The interface of step 1 is only for one file; it is extended when
the first disk is built, not before.

For images, no profile is needed. The Interface 1 brings its own ROM, which appears when the CPU fetches from certain addresses; the
bus already supports this (see [emulator](emulator.md)).

- Shared with the tape: inserting and ejecting a file, saving changes, the request, and so the dialogs in VS Code
  and in the browser.
- Not shared: the commands. Interception is shared only with directories.
- An empty drive is an ordinary error for such programs. A request there is a choice of the user, not the rule.

## Later: pulses

The same drive then has a second way out: it plays the blocks as a signal on EAR, and reads MIC while
recording. The commands and the requests stay the same. Many reads of EAR while the drive is empty could
then raise a request too; that is a guess, because the keyboard is read from the same port. Our ROM is tested this way, with `tape off`.

Loading at full speed while the signal is played has to be discussed first, see "no waiting while a tape loads" in
[display](display.md).

## Steps

Each step ends with something the owner can try.

1. **Loading (done).** Interface, request, `TapeDrive` with the profile of the original ROM, commands `tape play`,
   `run`, `eject`, `on` and `off`, option `--tape`.
   *Test:* type `LOAD ""` without a tape; the debugger stops with the request; insert, run, the program starts.
   A game whose tape is cut into two files asks for the second one.
2. **Saving (done).** `tape record`, `--record`, suggested names in the input line.
   *Test:* save a BASIC program under the suggested name, reset, load it again. The registers after serving equal those after the
   real code of the ROM has run.
3. **VS Code**, after ZC.
4. **Web page.** Window with the request and file dialog. The page may only send a file while a request is
   open, with the same checks as for keys.
5. **Our own ROM**: its profile from the debug file, in phase 7.
6. **Pulses**, together with the rest of phase 6.

The speed was measured before and after step 1: the additional lookup costs about 2%; the limit was 3%.
