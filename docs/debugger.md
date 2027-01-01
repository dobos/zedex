# Using the debugger

Prepare a terminal and start the emulator with the debugger in it:

    source /opt/miniconda3/bin/activate rust
    cargo build --release
    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --debug console

`spectrum16` instead of `spectrum48` starts a 16K Spectrum, with the same options and the same ROM. It has no memory from
`8000` on: these addresses read as `FF`. `spectrum128` and `spectrum_plus2` need two ROMs, `spectrum_plus3` four, see [memory banks](#memory-banks).

`help` lists all commands. The most common ones have short forms.

**All numbers are hexadecimal**, including counts and sizes: `step 10` executes 16
instructions. Write `#10` for decimal, and `$hl` for the value of a register.

## A first tour

The addresses belong to the original 48K ROM.

| Enter | What it does |
|---|---|
| `disassemble 0` | shows the first instructions of the ROM |
| `step`, then `s 5` | executes one instruction, then five |
| `break 0C0A`, `run` | stops in the routine that prints a message |
| `calls` | shows where it was called from |
| `finish` | runs until that routine returns |
| `history 20` | shows the last 32 instructions |
| `dump 1539 20` | shows the copyright text in the ROM |
| `dump rom0@1539 20` | the same, read from the ROM itself, no matter what the CPU sees; `devices` lists all memories |
| `delete all`, `run`, wait, `Ctrl+C` | runs freely, then pauses |
| `screenshot boot.png` | saves the screen with its border |
| `quit` | ends the emulator |

## Keys and command history

| Key | What it does |
|---|---|
| `Tab` | completes the word before the cursor |
| Up, Down | recalls earlier commands |
| `Ctrl+R` | searches the history |
| `Ctrl+C` | pauses the running machine; at the prompt, discards the line |
| `Ctrl+D` | ends the emulator, like `quit`; in `zdb`, leaves like `detach` |

**Completion with `Tab`** works for commands, options, registers, keys, files and the names of a program: `br`, `Tab`,
`print_`, `Tab` gives `break print_text`. If there are several possibilities, the first `Tab` enters what they have in
common, and the second one lists them.

- Local labels such as `main.next` appear once you have typed the dot: `main.`, `Tab`.
- `$`, `Tab` lists the registers whose value can be used as a number.
- Upper and lower case only matter if a name fits exactly: `break cls_l`, `Tab` finds `CLS_LOWER`.
- After `!`, `Tab` completes files. Files with `remote:` are not completed.

The history is kept in `.zdb_history` in the current directory, up to 1000 commands. Use
`--debug-history FILE` for another file.

## Keys of the Spectrum

After the ROM has booted (`cycles #10500000`), enter BASIC as a listing shows it:

    basic BORDER 1: PRINT "Hello": PLOT 50,50: DRAW 80,80
    cycles #1000000
    screenshot hello.png

`basic LINE` finds the keys for the whole line and presses ENTER at the end.

- Keywords are in upper case. `print` is a variable name. `GOTO` and `GO TO` are the same.
- It watches the cursor of the ROM. If a part of the line is not possible, it stops and shows
  what it did not enter. It also reports a syntax error.
- What was left in the editor is deleted first, and CAPS LOCK is switched off.
- It needs the original ROM. For any other program, use `type`.
- After `REM`, the ROM expects a command behind a `:`, as on the real machine.

`type` and `press` only press keys, without knowing what the ROM makes of them:

- `type TEXT` presses one key after another, with the shift keys that a character needs. `\n` is
  ENTER, and `\\` is a backslash. In the original ROM, the first letter of a command gives a
  keyword: `type p"Hello"\n` is `PRINT "Hello"`.
- `press KEY...` presses several keys together, for example `press shift 1`. The names are single
  characters and `enter`, `space`, `shift`, `control`, `backspace`, `tab`, `escape`, `left`,
  `right`, `up`, `down`.
- Each key takes 0.2 s of emulated time, and the machine runs for as long as that takes.
- At a breakpoint, the key stays pressed, so you can follow how the program reads it. `release`
  lets go of it.

| Key | On the Spectrum |
|---|---|
| `shift` | CAPS SHIFT |
| `control` | SYMBOL SHIFT |
| `backspace` | DELETE |
| `escape` | BREAK |
| `tab` | CAPS SHIFT and SYMBOL SHIFT (extended mode) |

## Ports

`devices` lists the ports of each device. `x` is an address line that the device does not look at, so the ULA answers every even port:

    port 00FE (every xxxxxxxx xxxxxxx0): in: keyboard and tape; out: border, speaker and tape

| Command | What it does |
|---|---|
| `in BFFE` | reads a port; bit 0 is 0 if `ENTER` is pressed |
| `out FE 2` | writes to a port: red border |

The devices cannot tell this from the instructions `IN` and `OUT`, but no emulated time passes. A device that changes when it is read does so here, too.
The ULA does not. `press` releases its keys at the end; use a breakpoint to see them in `in`.

`poke` works in the same way if a device has registers in memory. `peek` and `dump` never change anything.

## Memory banks

The 128 and the +2 have two ROMs and 8 banks of 16K. Give `--rom` both files, in this order:

    target/release/spectrum128 --rom third_party/spectrum-roms/128-0.rom third_party/spectrum-roms/128-1.rom --debug console

| Addresses | What the CPU sees |
|---|---|
| `0000` | `rom0`, the menu, or `rom1`, the BASIC of the 48K |
| `4000` | always bank 5, the normal screen |
| `8000` | always bank 2 |
| `C000` | any bank, 0 to 7 |

Programs choose with port `7FFD`. You can do the same:

| Enter | What it does |
|---|---|
| `devices` | lists all memories, and shows what `paging` has chosen |
| `out 7FFD 14` | bank 4 to `C000`, `rom1` to `0000` |
| `set paging.bank 3` | bank 3 to `C000`; this also works after a program has locked the port |
| `set paging.screen 7` | shows the second screen, at the start of bank 7 |
| `dump 3@0123` | bytes from address `0123` of bank 3, even if the CPU does not see it |

- `tape run FILE` works as on the 48K. It chooses the first line of the menu, which loads from tape.
- `basic LINE` needs `48 BASIC` from the menu, because `128 BASIC` takes letters instead of keywords. `type` works in both.
- There is no sound chip yet: what programs write to its ports has no effect.

### The +3 and +2A

    target/release/spectrum_plus3 --rom third_party/spectrum-roms/plus3-{0,1,2,3}.rom --debug console

There is no disk drive. The ROM notices this, calls the machine a +2A and offers the RAM disk `M:`. So the program is right for both models. What is different from the 128:

- **Four ROMs:** `rom0` the menu, `rom1` the commands of `+3 BASIC`, `rom2` the disk routines, `rom3` the BASIC of the 48K.
- **A second port, `1FFD`.** Bit 2 is the high bit of the ROM number: `out 7FFD 10` and `out 1FFD 4` choose `rom3`.
- **Only RAM.** With bit 0 of `1FFD`, there is no ROM at all. `set paging.ram_only` does the same:

| `paging.ram_only` | `1FFD` | `0000` | `4000` | `8000` | `C000` |
|---|---|---|---|---|---|
| 0 | `00`, `04` | a ROM | bank 5 | bank 2 | any bank |
| 1 | `01` | bank 0 | bank 1 | bank 2 | bank 3 |
| 2 | `03` | bank 4 | bank 5 | bank 6 | bank 7 |
| 3 | `05` | bank 4 | bank 5 | bank 6 | bank 3 |
| 4 | `07` | bank 4 | bank 7 | bank 6 | bank 3 |

- **Banks 4 to 7 are slow**, not 1, 3, 5 and 7. Ports are never slow.
- A lock stops both ports until a reset, but `set` still works.

### Which bank is meant

`C123` can be in 8 banks. So there are three ways to write an address:

| Written | Meaning | `break` stops |
|---|---|---|
| `C123` | whatever the CPU sees there | in every bank |
| `3:C123` | the same address, with bank 3 there | only if bank 3 is there |
| `3@0123` | byte `0123` of bank 3 | wherever this byte is executed |

Behind `:` is always an address of the CPU, behind `@` always one inside of the bank, `0000` to `3FFF`. ROMs work in the same way: `rom1:0556`.

- **Every command that takes an address takes all three:** `dump`, `poke`, `fill`, `disassemble`, `load`, `save`, `until` and the others.
  They also reach memory that is hidden.
- `:` and `@` differ only for a bank that can be in two places. Bank 5 is always at `4000`, and can be at `C000`, too: `break 5:C123` stops only at `C123`,
  `break 5@0123` also at `4123`.
- The debugger always shows the memory: `rom1:0556`, `3:C123`. `calls` and `history` show the one that was there at that time.
- Impossible addresses are refused: `0 is never at 4123, only at C000-FFFF`.
- A source file that is called like a memory needs its directory: `break ./3:84` is line 84 of the file `3`.

**Conditions.** A routine outside of the banks can work on the data of any of them. To stop only for one:

    break 8100 if 3:C000
    break 8200 if 3@0123 == 05

The first stops at `8100` only while bank 3 is at `C000`. The second stops at `8200` only if byte `0123` of bank 3 is `05`, even while that bank is hidden.
`==` works on every machine, for example `break 9000 if 9001 == 05` on a 48K. `break` without an address also lists the conditions. A new `break` at the same
address replaces the old one.

### Names in banks

A name or a source line means the memory of its program. `break draw` does not stop at the same address in another bank.

| How the names came | Where they belong |
|---|---|
| `tape run`, `tape play`, `symbols FILE` | `rom1` (`rom3` on the +3), bank 5, bank 2 and, from `C000` on, bank 0: what a program finds if it switches nothing |
| `symbols FILE 3` | bank 3; the same for `rom0` and the others |
| `load FILE 3:C000` | bank 3, into which the file was loaded |
| `load FILE C000` | the bank that is visible at this moment |

The names of the 48K ROM also fit ROM 1 of the 128 and the +2, and ROM 3 of the +3:

    symbols third_party/spectrum-roms/48.dbg
    break LD_BYTES

This stops at `rom1:0556`, and the menu in `rom0` shows no wrong names. **Do not trust names between `386E` and `3CFF`:** that part of the ROM is different.

## Interface 1 and cartridges

Both can be plugged into the 16K and the 48K Spectrum:

    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --interface1 third_party/spectrum-roms/if1-2.rom --debug console

**The Interface 1** has a ROM of its own, `if1`. It replaces the ROM of the Spectrum when the CPU executes `0008` (an error in BASIC) or `1708` (closing a stream), and
goes away after the `RET` at `0700`. To see this happen:

    cycles #6000000
    break 0008
    basic CAT 1
    calls
    step
    devices

- There are no Microdrives, no network and no serial port. `CAT 1` therefore answers `Microdrive not present`.
- The debugger stops at `rom0:0008`. After `step` it is at `if1:000B`, and `devices` shows that `if1` is visible. `break if1:0008` would never stop, see [Quirks](#quirks).
- **The first error moves the BASIC program** from 23755 to 23813, as on the real machine, because the interface needs memory for its variables. BASIC programs that
  contain machine code for a fixed address can fail then.
- Addresses show the memory now, `rom0:0010`, as on the 128. See [which bank is meant](#which-bank-is-meant).
- A debug file next to the ROM of the interface gives it names, as for any [ROM](#names-instead-of-addresses).

**A cartridge** hides the ROM of the Spectrum completely, so `--rom` is not needed:

    target/release/spectrum48 --cartridge my.rom --debug console

Its memory is called `cart`. Everything else is as with `--rom my.rom`. An Interface 1 and a cartridge cannot be used together yet.

## Two kinds of pictures

| Command | What it saves |
|---|---|
| `screenshot FILE` | the last complete frame of the ULA, with border |
| `dumpscreen FILE [ADDRESS]` | memory with the layout of the screen, at `4000` or elsewhere |

`--ula off` starts the emulator without the ULA: no interrupts, no keyboard and no `screenshot`,
but `dumpscreen` works.

## The CPU waits for the ULA

While the ULA draws the picture, the CPU has to wait for the memory from `4000` to `7FFF`, as on the real machine. So the T-states that the
debugger shows for a program depend on the moment:

| `LD (HL),A`, normally 7 T-states | |
|---|---|
| while the border is drawn, or with program and `HL` above `8000` | 7 |
| program above `8000`, `HL` on the screen, at the worst moment | up to 13 |
| both below `8000`, at the worst moment | up to 17 |

- The listing of the assembler and of `zcc` always shows the time without waiting.
- **To compare two versions of a routine,** start the emulator with `--contention off`, in VS Code with `"contention": false`. Then the CPU never waits,
  and the same code always takes the same time.
- The stack counts, too. If it is below `8000`, every `CALL` and `PUSH` may have to wait.

## The screen in a web browser

Add `--display web`, with or without a debugger:

    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --display web --debug wait

Open `http://localhost:8048/`. If the emulator runs on another computer, forward the port first:
VS Code does this in its Ports panel, or use

    ssh -L 8048:127.0.0.1:8048 SERVER

- While the machine is paused, the page shows the memory as it is now. You can watch a routine
  draw with `step`, or change the screen with `poke`.
- After a restart of the emulator, the page connects again by itself.
- `--display-port N` selects another port. Without a debugger, `Ctrl+C` ends the emulator.

### Keyboard in the browser

Click on the page and type. Each character gives the same character on the Spectrum, with the
shift keys that it needs there. In the original ROM, the first letter of a command gives a
keyword, as on the real machine.

| Key | On the Spectrum |
|---|---|
| `Shift` | CAPS SHIFT; together with a character, only the character counts |
| `Control` or `Alt` with a key | SYMBOL SHIFT with this key: `Alt`+`G` is `THEN` |
| `Backspace`, arrows | DELETE, cursor keys |
| `Escape` | BREAK |
| `Tab` | extended mode |
| `F1`, `F2`, `F3`, `F4`, `F9` | EDIT, CAPS LOCK, TRUE VIDEO, INV. VIDEO, GRAPHICS |

- Browsers keep some combinations for themselves, such as `Ctrl+W`, `Ctrl+T` and `Ctrl+N`. Use
  `Alt` for these.
- All keys are released when the page loses the focus.
- Use it at real speed. At full speed, a short press lasts for many seconds of emulated time.

## Loading and saving with tape files

Start the emulator with the display, and connect with `zdb` from another terminal:

    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --display web --debug wait
    target/release/zdb

Then enter:

    tape run third_party/spectrum-games/FRED.TAP

This resets the machine, enters `LOAD ""` and runs. The blocks go into memory at once, without a tape
signal. The game runs until `Ctrl+C`; `run` lets it go on, and it still gets the rest of the tape.

| Command | Purpose |
|---|---|
| `tape` | show the files and the position |
| `tape run FILE` | reset, load and run; `--stop` before the file stops at the first instruction, see [names](#names-instead-of-addresses) |
| `tape play FILE` | insert a tape; the program reads it when it wants |
| `tape record FILE` | the next `SAVE` goes to this new file; short: `tape rec` |
| `tape eject` | take out the tape and end the recording |
| `tape off`, `tape on` | let the ROM read and write the signal itself; serve it again |

### When the program needs a tape

If no tape is inserted, or it is at its end, the machine stands still and the debugger tells what the
program wants. A game on two tapes asks for the second one in this way:

    the program wants to load from tape: Bytes: level2; no tape is inserted
    run goes on without
    suggestion: tape play level2.tap

**The suggested command is already in the input line.** Press Enter, or edit it first; `Ctrl+C` clears it. Then
enter `run`. A file is suggested if one with this name exists; otherwise only the name is missing.

If you enter `run` without a tape, the ROM waits for a signal that never comes. `Escape` in the browser
ends that.

### Saving

    basic SAVE "level2"
    press enter

The second line answers `Start tape, then press any key`. The debugger then suggests `tape record level2.tap`.
After this command, `run` saves the file.

- Each `SAVE` goes to a file of its own, and the next one asks again.
- An existing file is safe: another name is suggested, such as `level2-2.tap`. `tape record --replace FILE`
  overwrites a file, and `tape record --append FILE` adds to it.
- `tape record --all FILE` puts everything into one file and does not ask again.
- `run` without a file goes on, but **nothing is stored**, although the ROM reports success.

### Without questions

    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --display web --tape game.tap --record saved.tap

`--tape` inserts a tape; enter `LOAD ""` yourself. `--record` is like `tape record --all`; the file must not exist
yet. Both also work without a debugger. If a program needs a tape then, the emulator prints a message
and goes on without.

### Good to know

- Only TAP files work, and their names may contain spaces.
- It needs the original ROM. Games that read the tape with a routine of their own do not load: they
  wait for a signal.
- Loading and saving take no emulated time.
- `step` at `LD_BYTES` or `SA_BYTES` transfers the whole block. Use `tape off` to step through the code of the ROM.

## Speed

| Option | Speed |
|---|---|
| `--speed real` | that of the real machine; the default with `--display` |
| `--speed full` | no delays; the default without `--display` |

The speed applies to every command. At real speed, `cycles #10500000` takes 3 seconds, and `type`
and `basic` take 0.2 seconds for each key. `Ctrl+C` stops them; `release` then lets go of keys.

The results are the same at both speeds. For developing a ROM, leave out `--display` and
`--speed`: there are no delays then, and a picture is drawn only for `screenshot` or `dumpscreen`.

## Running your own code

    load program.bin 8000
    set pc 8000
    step

`poke 8000 3E 05 76` enters a few bytes by hand. The debugger can also change ROM, which the
Z80 cannot. File names must not contain spaces, except for `tape`.

## Names instead of addresses

`zasm` writes the names of a program to a debug file:

    target/release/zasm examples/z80/spectrum/basic48/messages.asm --tap target/messages.tap --debug-file target/messages.dbg

**`tape run`, `tape play` and `load` load the names by themselves** if the debug file is next to the program and has the same
name with the ending `.dbg`. To set breakpoints before the program starts:

    tape run --stop target/messages.tap
    break print_text
    run

`--stop` loads the program and stops at its first instruction, the label `main`. `run` then lets it go on.
A debug file with another name is loaded with `symbols FILE`. With memory banks, see [names in banks](#names-in-banks).

**The ROM can have names too.** The emulator looks for them next to the ROM file, in the same way:
`48.dbg` for `48.rom`. Then `calls` and `disassemble` also show names inside of the ROM, such as
`CHAN_OPEN`, and `break BEEPER` works. For the original ROM, this file is made from a disassembly:

    python -I scripts/build_rom_names.py

It needs [the disassembly](../third_party/README.md) and `target/release/zasm`. The names are those of
[basic48.inc](../examples/z80/spectrum/basic48/basic48.inc). If a program has another name for the same address, that
one is shown. The source of the ROM is not shown, because the disassembly says no more than the instructions.

- `tape run` with another tape forgets the names of the previous one; `tape play` keeps them, because a program can be on
  several tapes. After `load`, names are used only if the
  program was assembled for this address.
- A message warns if the debug file is older than the program: you may have assembled without `--debug-file`.
- Names work wherever an address is expected: `break print_text`, `dump printed`, `set pc main`. They are
  the same as in the source, with upper and lower case. A local label needs its routine:
  `print_text.next`.
- `main+5` is 5 bytes behind `main`. The number is hexadecimal, as everywhere.
- `disassemble`, `history`, `calls` and every stop show names: `CALL print_text`, or `print_text+4:` for the
  place where the machine stopped.
- **A name can look like a number**, for example `add`. The name is used then; write `0xadd` for the number.
- In `LD HL,0x0010`, numbers below `0100` stay numbers, because they are rarely addresses.
- `calls --raw`, `disassemble main 10 --raw` and `history --raw` show only numbers.
- `symbols` shows from which files the names come. `symbols --list` lists all names, and `symbols --list text`
  those that contain `text`. `symbols clear` forgets all, also those of the ROM. After assembling again, load the program or
  the file again; it replaces the old names. Files of several programs can be loaded together. Breakpoints
  stay at their addresses.
- Where several parts of a program use the same memory in turn, addresses are shown without names, because
  the debugger does not know which part is loaded.

## Stepping through your source

Assemble with a debug file:

    target/release/zasm examples/z80/spectrum/basic48/demo.asm --tap target/demo.tap --debug-file target/demo.dbg

Then load the program in the debugger, and stop at the first instruction:

    tape run --stop target/demo.tap

Every stop then shows the line of the source above the instruction:

    > nextline
    +85 T-states
    AF 0F0C  BC 1753  DE 0012  HL 5C91  IX 83F4  IY 5C3A  SP 7FE8
    main+D:
    demo.asm:48      LD A,CONTROL_AT
    used in demo.asm:77      print_at 1, 8
    800D  3E 16        LD A,0x16

| Command | Purpose |
|---|---|
| `line`, short `l` | go to the next source line, also inside a called routine or a macro |
| `nextline`, short `nl` | the same, but pass over calls and whole macros |
| `break demo.asm:84` | stop at a line; also for `until` and `delete` |
| `list` | show the source around the current line, which is marked with `>` |
| `list print_text`, `list demo.asm:84` | show the source of a routine or around a line; a number behind it is the count of lines |

- `step` and `next` still execute single instructions.
- **Line numbers are decimal**, as in every editor. `Tab` completes the name of the file: `break dem`, `Tab`.
- Code without source, such as the ROM, is passed over. After the program has returned to BASIC, `line` runs until
  the program is started again or you press `Ctrl+C`.
- An interrupt and the wait at `HALT` belong to the line. A loop within one line, such as `DJNZ $`, stops each time.
- If a line has no code, `break` takes the next one that has some. The reply tells which.
- **Macros:** `used in` shows where the macro is used. `nextline` passes the whole macro if the machine is at its first
  instruction; further inside, it goes line by line. `break` at a line inside of a macro stops at every use, and `break`
  at a line that uses the macro stops only there.
- **Inserted functions:** a `naked inline` function of ZC is shown in the same way. `nextline` passes the whole line with
  the call, also its arguments and its result.
- A breakpoint at the instruction behind `HALT` stops after the interrupt, not during the wait.
- If two files have the same name, their directories are shown, too, and you have to enter them.

### ZC programs

Compile with a debug file. `--assembly` is only needed if you want to see the assembly, too:

    target/release/zcc examples/z80/spectrum/colors.zc --tap target/colors.tap --debug-file target/colors.dbg
    tape run --stop target/colors.tap

All commands above then use the lines of the ZC source:

    > break colors.zc:35
    > run
    colors.zc:35                   place++;
    8065  11 01 00     LD DE,0x0001
    > variables
    u8 round = 0 (0x00)
    u8* place = 0x5800 colors
    u8 line = 0 (0x00)
    u8 column = 0 (0x00)
    > print *place
    0 (0x00)

| Command | Purpose |
|---|---|
| `variables`, short `v` | show the variables that the current line knows |
| `variables global` | show those that the whole program knows |
| `print ball->speed`, short `p` | show a variable or a part of it |
| `level assembly`, `level source` | go through the lines of the assembly or of ZC; `level` shows which |

- `print` takes a variable with `*`, `[...]`, `.`, `->` and round brackets as in ZC, such as `*place`,
  `balls[round].x` or `(*ball).x`. It cannot calculate.
- **Numbers in `print` are those of ZC:** `row[10]` is decimal, `row[0x10]` hexadecimal. Everywhere else in the
  debugger, addresses are hexadecimal.
- A variable is known from the line behind its declaration to the end of its block. At the first line of a function,
  its frame does not exist yet, so `variables` shows nothing.
- `variables` and `print` belong to the routine that you have chosen with `up` or `frame`.
- An array shows its first 16 elements, a string its first 32 characters. `char*` shows the characters at its address up
  to a 0.
- **Strings** are shown as `str[6] planet = "Mars"`. A parameter `str line` also shows the size that it has in this call,
  `str[15] line = "Rear admiral G"`, 14 characters and the 0. A `const str` is an address, so this comes first:
  `const str NAME = 0x8260 string_1 "x"`.
- **`set planet "Moon"` changes a whole string,** `set planet[0] 'W'` one character. The quotes are needed, and `\n`, `\"`,
  `\\` and `\x7F` work as in ZC. A string that is too long is an error and changes nothing. In VS Code, edit the value under
  "Local variables" or "Global variables". For a `const str`, only the address can be changed.
- A `for` has code at several places, but it stays one line: `break` stops only when the loop begins. To stop
  in each round, use a line inside of it.
- `level assembly` needs the file of `--assembly`. Without it, there are only the lines of ZC.
- `level switch` goes to the other one.
- **`set round 5` changes a variable,** also a part of one: `set ball->speed -300`. Values are written as in ZC: `10`, `0x0A`,
  `'A'`, `true`, `"Moon"`, and for a pointer also a name. What does not fit is refused.
- In ZC code, a variable comes before a register with the same name: `set a 5` means the variable `a`, `set $a 5` the register.

### Where the sources are looked for

The debug file has the paths that `zasm` was given. The debugger reads the sources together with the names, first from
the directory where `zdb` or the console was started, then from that of the debug file.

- `source not loaded` tells which file is missing. Stops still show file and line, but `line` passes over its code.
- `careful, demo.asm is newer than the debug file` means: assemble again, or the lines may be wrong. Later changes
  to a source do not matter until you load the program again.
- `zdb` sends a source to the emulator only if it is listed in a debug file (`.dbg`) that was sent, and is below the
  directory of `zdb` or of the debug file.

## Callers and the stack

At a stop inside a routine, look at the routines that have called it:

| Command | Purpose |
|---|---|
| `calls` | list all frames; `>` marks the selected one |
| `up`, `down` | select the caller, or go back towards the current routine |
| `frame 2` | select a frame by its number in `calls`; 0 is the current routine |
| `registers` | show the registers; in an outer frame those just before its call |
| `stack` | show the stack from the selected frame on; `stack 40` shows more, `--raw` hides the names |

`list` and `disassemble` without an address show the selected frame. Nothing is executed, and as soon as the
machine runs or you change PC or SP, frame 0 is selected again.

    > stack 5
    frame 0, at 8097 draw_row.next, demo.asm:156
      7FE1  18    <- sp
      7FE2  83F4  <- ix
      7FE4  803E  returns to 803E main+3E, demo.asm:93
    frame 1, at 803B main+3B, demo.asm:92
      7FE6  002A
      7FE8  2D2B  STACK_BC

- Each line is a 16-bit value, with the name if it is exactly that of an address. `sp`, `ix` and `iy` are marked.
- A single byte stands alone if the number of bytes before a return address is odd, as after `DEC SP`.
- **Registers of a caller:** `up`, then `registers` shows what it had just before the call. The called routine may have
  changed them since. `$hl` and `set` always mean the registers of now.
- `dump $sp 40` shows the same memory as bytes.
- **Calls through a register,** such as through a function pointer in ZC: `calls` shows the routine that was reached, and not the
  `JP (HL)` in between. `line` passes over this jump in ZC and stops at it in assembly.
- Return addresses are known only for recorded calls. A return address that a program pushes itself is shown as a value.
- `changed from` means that the program has overwritten the return address of a call, as the calculator of the ROM does.

## What does the code cost?

Every stop shows the time since the machine stopped before. The numbers are decimal:

    > next
    +167035 T-states, 1825 of them in interrupts

- `next` or `nextline` on a `CALL` shows what the whole routine costs, and `finish` what is left of it.
- The time that interrupts take is part of the first number. Subtract the second one to get your own code.
- To measure a part of the program, set breakpoints at its start and end, and enter `run` twice.
- On a real 48K Spectrum, code and data in `4000`-`7FFF` take longer, because the ULA stops the CPU there. The
  emulator does not do this yet.

## Scripts

`source FILE` executes the commands in a file. A script can also be the input of the whole
program; the emulator ends with the script:

    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --debug console < script.txt

Lines that begin with `;` are comments. A script that uses `run` needs a breakpoint, or it
never ends. `cycles` always ends.

## Over TCP

In one terminal, start the emulator with `--debug wait` (stops before the first instruction)
or `--debug listen` (runs at once). In another one, connect:

    target/release/zdb

`zdb` works like the console in the emulator, with the same keys and the same history file.

- `Ctrl+D` or `detach` leaves the machine running. `quit` ends the emulator.
- Files in commands are on the computer of `zdb`; see the next section.
- `--port N` connects to another port, chosen with `--debug-port N` in the emulator. `--history
  FILE` selects another history file.
- `zdb < script.txt` executes a script. At its end the machine runs on.
- `zdb` works with every machine; `help` also lists the commands that only this machine has.

If the connection is lost, the machine pauses. The port stays open for the next connection. One
debugger can be attached at a time, only from the same computer; a second `zdb` waits for its
turn, and `Ctrl+C` gives up.

`nc 127.0.0.1 4848` works too, without the keys. There, enter `pause` to stop the machine. `nc` cannot transfer
files, so all files need `remote:`.

### Files here and there

The emulator and `zdb` can run on different computers or in different directories. A prefix tells where a file is:

| Name | The file is |
|---|---|
| `game.tap` or `local:game.tap` | on the computer of `zdb`, relative to the directory in which `zdb` was started |
| `remote:game.tap` | on the computer of the emulator, relative to the directory in which the emulator was started |

- Both work in every command that uses files: `load`, `save`, `symbols`, `source`, `screenshot`, `dumpscreen` and `tape`.
  A debug file is looked for next to its program.
- With `--debug console` there is only one computer, and both prefixes mean the same.
- Options of the emulator, such as `--tape FILE`, always name files of the emulator. The debugger shows them with
  `remote:`.
- If `zdb` leaves while a program saves to a local file, the machine waits. Connect again and enter `tape record` with
  a new name; nothing is lost.
- **`zdb` protects your files:** the emulator can only use files that you have named in a command, and the debug
  files next to them. It can also ask whether a file exists, for its suggestions.

For another computer, forward the port first, then start `zdb` as usual:

    ssh -L 4848:127.0.0.1:4848 SERVER

## In VS Code

The extension *Zedex Studio* starts the emulator by itself, see [its manual](../studio/README.md#debugging). It can also connect
to an emulator that is waiting or running:

    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --debug wait --tape target/demo.tap

- The port is the same as for `zdb`. The emulator recognizes VS Code by its first message, so no option is needed.
- The debug console of VS Code takes the same commands. Files are those on the computer of the emulator there.
- Only one of them can be connected at a time. When one leaves, the other can come; the breakpoints of `zdb` stay.
- Other editors with the Debug Adapter Protocol can connect in the same way. They have to run on the computer of the
  emulator, because files are named by their paths.

## Commands of the shell

A line that begins with `!` is a command of the shell, as in gdb. So you can assemble without leaving the debugger:

    !target/release/zasm hello.asm --tap hello.tap --debug-file hello.dbg
    tape run --stop hello.tap

- It runs on the computer of `zdb`, in the directory in which `zdb` was started; with `--debug console`, in that of
  the emulator. `Ctrl+C` ends it.
- Each command has a shell of its own, so `!cd` has no lasting effect.
- It also works in scripts. In a script on the other side, `source remote:FILE`, it is refused, because the port of
  the debugger has no password.

## Quirks

These are not mistakes, but they can be surprising.

- **Hardware that switches memory during a fetch.** The debugger shows what the CPU sees now. It does not guess what the hardware will do next. The Interface 1 puts its ROM in
  place only while the CPU fetches the instruction at `0008` or `1708`. Before this step, the debugger still shows `rom0`; after it, `if1`. This has two effects:
  - For this one instruction, the debugger shows the one in `rom0`, also in `calls` and `history`, although the CPU executes the one in `if1`. With the original ROMs both are the same.
  - `break if1:0008` and `break if1:1708` are accepted but do not stop when the interface takes over. Use `break 0008`, or the instructions behind them: `break if1:000B` and `break if1:1709`.

## Limits

- The picture is taken once per frame, so changes made while it is drawn do not show.
- Sound and the tape signal are missing.
- Tape requests appear only in the debugger. The web page and VS Code will get dialogs later.
- `calls` knows only calls made since the emulator started or was reset.
- Names of a program on tape from `C000` on always mean bank 0, even if the program copies itself into another bank.
