# Zedex Studio

Work on Z80 programs for the ZX Spectrum with the tools of the
[zedex](https://github.com/dobos/zedex) project.

## What it does

- **Colors** for assembly sources of `zasm` (`.asm`, `.inc`), for its debug
  files (`.dbg`) and for its listings (`.lst`), and for ZC sources (`.zc`).
- **Editing** of assembly sources: comments with `Ctrl+/`, and folding and indentation of
  blocks such as `proc` ... `end proc`.
- **Snippets** for blocks: type `proc`, `macro`, `if`, `repeat`, `struct` or
  `section`, and take the suggestion. `Tab` goes to the next gap.
- **Screens:** `.scr` files open as a picture. For a tape with a screen on it,
  right-click the `.tap` file and choose `Open With...`, then _Zedex Screen_.
- **Building** with `zasm` and `zcc`, with their errors at their lines.
- **Debugging** of assembly and ZC in the emulator with `F5`.
- **`Zedex: Show Version`** in the command palette tells which version is
  installed and on which side it runs, here or on a remote computer.

## Building

First tell the extension where `zasm` and `zcc` are, in the settings of the project:

```json
"zedex.toolsDirectory": "target/release"
```

The button with the tools above a source, or `Zedex: Build Program`, saves all
files and builds. It takes the first of these that exists:

1. the program in the setting `zedex.build.program`
2. the open file, if it is an `.asm` or `.zc` file
3. the program that was built last, for example while an `.inc` file is open

| Setting                       | Meaning                                                               | Without it             |
| ----------------------------- | --------------------------------------------------------------------- | ---------------------- |
| `zedex.toolsDirectory`        | where the tools are                                                   | searched in `PATH`     |
| `zedex.build.program`         | main file of the project                                              | the open file          |
| `zedex.build.outputDirectory` | where the results go; it is made if necessary                         | `build`                |
| `zedex.build.results`         | any of `tape`, `binary`, `debugFile`, `listing`, `header`, `assembly` | `tape` and `debugFile` |
| `zedex.assembler.arguments`   | more options for `zasm`, such as `--sizes`                            | none                   |
| `zedex.compiler.arguments`    | more options for `zcc`, such as `-D DEBUG` or `-L lib`                | none                   |

`header` exists only for assembly, and `assembly` only for ZC: it is what the
compiler makes of the source, as `build/game.zc.asm`.

`Ctrl+Shift+B` shows the same build as a task. To start it without a question,
or to have several builds, describe them in `.vscode/tasks.json`. What is left
out comes from the settings:

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "type": "zedex",
      "program": "examples/z80/spectrum/basic48/demo.asm",
      "results": ["tape", "debugFile", "listing"],
      "label": "Build the demo",
      "group": { "kind": "build", "isDefault": true }
    }
  ]
}
```

## Debugging

The settings have to say where the tools are:

```json
"zedex.toolsDirectory": "target/release"
```

The ROM is named in `.vscode/launch.json`, see below. The setting `zedex.rom` is
only for configurations that name none, and for `F5` without `launch.json`.

Open the main file of a program, click left of a line number to set a
breakpoint, and press `F5`. This builds the program, starts the emulator, loads
the tape and runs until the breakpoint. The screen opens in a tab
next to the source. Click on it to type on the Spectrum, and click on the source
before you use the keys of the debugger again. The tab can stay open for the next
start; `Zedex: Open Display of the Emulator` opens it again.

| Key             | What it does                                    |
| --------------- | ----------------------------------------------- |
| `F5`            | start, or run on                                |
| `F10`           | next line; a call or a macro counts as one line |
| `F11`           | next line, also in calls and macros             |
| `Shift+F11`     | run until the routine returns                   |
| `F6`            | pause                                           |
| `Shift+F5`      | end the emulator                                |
| `Ctrl+Shift+F5` | build again and start again                     |

- **Call Stack** shows every routine that has not returned. A macro has an entry
  of its own above the line that uses it.
- **Variables** shows the registers of the selected routine. For a caller, these
  are the values just before the call. Unfold `F` for the flags, and `BC`, `DE`
  and `HL` for their halves.
- **Stack** in the same place shows the values on the stack from the selected
  routine on, with names and return addresses. `<- sp` marks where a register
  points to.
- **T-states** below the registers of the current routine tells how long the
  machine has run since the last stop. After `F10`, this is the time of the line.
- **Changing values:** double-click a register, a flag or a value on the stack.
  Enter a name such as `main` or a number. Numbers are hexadecimal, as in `zdb`;
  `#100` is decimal. Only the registers of the current routine can be changed.
- **Watch** shows registers, names and numbers, also with an offset: `hl`,
  `main+3`. In parentheses, it shows the byte and the word at this address:
  `(hl)`, `(ix+5)`.
- A breakpoint on a line without code moves to the next line with code.
- **Breakpoints without a source line:** see [below](#breakpoints-at-an-address).
- Code without source, such as that of the ROM, is passed over by `F10` and
  `F11`. In the call stack it is gray.
- If the program needs a tape, it stops, and a window for the file opens. The
  program goes on when you have chosen one. The same happens when it saves. If you
  close the window, `F5` goes on without a tape.
- If something starts or stops without a visible reason, look into the _Output_
  panel under _Zedex_: it lists what VS Code has asked for.

### ZC programs

`F5` works for `.zc` files in the same way. In `launch.json`, only the program is
another one:

```json
{
  "type": "zedex",
  "request": "launch",
  "name": "Debug colors.zc",
  "program": "${workspaceFolder}/examples/z80/spectrum/colors.zc",
  "rom": "${workspaceFolder}/third_party/spectrum-roms/48.rom",
  "stopOnEntry": true
}
```

- `stopOnEntry` stops at the first statement of `main`.
- **Variables** begins with the local variables of the selected function and the
  global ones. Structs, arrays and pointers unfold.
- **Under the mouse,** a variable shows its value, also a part of one such as
  `balls[2].x`.
- **Watch** takes the same expressions: `*place`, `ball->next->x`,
  `row[round]`. It does not calculate. `$a` and `$hl` are registers.
- **Changing values:** double-click a value in _Variables_. Numbers are written as
  in ZC here: `10` is decimal, `0x10` hexadecimal. Also `'A'`, `true`, and for a
  pointer the name of a variable or function.
- A breakpoint at a `for` stops once, when the loop begins. Set one inside of the
  loop to stop in each round.
- **Assembly:** the button with the two arrows in the toolbar of the debugger
  shows the same place in the assembly, and `F10` then goes through its lines.
  This needs `"assembly"` in the setting `zedex.build.results`:

```json
"zedex.build.results": ["tape", "debugFile", "assembly"]
```

### Building and debugging a ROM

Without `"program"`, the machine starts with its ROM only. `F5` builds tapes, so
a ROM needs a task of its own. In `.vscode/tasks.json`:

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "type": "zedex",
      "program": "examples/z80/spectrum/line_editor.zc",
      "results": ["binary", "debugFile"],
      "arguments": [
        "-L",
        "library",
        "--platform",
        "z80/spectrum",
        "--no-truncate"
      ],
      "label": "Build the line editor"
    }
  ]
}
```

In `.vscode/launch.json`, `preLaunchTask` names this task:

```json
{
  "type": "zedex",
  "request": "launch",
  "name": "Debug the line editor",
  "preLaunchTask": "Build the line editor",
  "rom": "${workspaceFolder}/build/line_editor.bin",
  "stopOnEntry": true
}
```

- The results are in the directory of the setting `zedex.build.outputDirectory`.
  If you have changed it, `rom` has to name the same directory.
- **The debug file** has to be next to the ROM and have the same name:
  `line_editor.dbg` for `line_editor.bin`. The emulator finds it there, and
  breakpoints, variables and the call stack work as in any other program.
- `stopOnEntry` stops at address 0.
- **`--no-truncate`** fills the ROM up to the end of its section. The emulator
  takes only ROMs of full size, 16384 bytes for a 48K Spectrum. For `zasm`,
  end the source with `pad_to 0x4000`.
- `arguments` takes the place of `zedex.compiler.arguments`, so it has to be
  complete. Without it, the setting counts.

### Breakpoints at an address

Click `+` at the top of the _Breakpoints_ view (_Add Function Breakpoint_) and
enter the same text as after the command `break`:

| Text                   | Where the machine stops                                |
| ---------------------- | ------------------------------------------------------ |
| `print_text`           | at this function or label                              |
| `0C0A`                 | at this address                                        |
| `3:C123`               | at `C123` while memory bank 3 is there                 |
| `3@0123`               | at byte `0123` of bank 3, wherever the program sees it |
| `rom1:0556`            | at this address of ROM 1                               |
| `8100 if 3:C000`       | at `8100`, but only while bank 3 is at `C000`          |
| `8100 if 3@0123 == 05` | at `8100`, but only if this byte of bank 3 is `05`     |

- Numbers are hexadecimal.
- A gray breakpoint has no effect. The reason appears under the mouse, for example
  that the name is unknown. After you load another program, it is tried again.
- VS Code keeps these breakpoints for the next start. That is why registers such
  as `$hl` do not work here.

### Spectrum 128, +2 and +3

The 128 and +2 need both ROMs, in this order:

```json
{
  "type": "zedex",
  "request": "launch",
  "name": "Debug on the 128",
  "machine": "spectrum128",
  "program": "${workspaceFolder}/examples/z80/spectrum/basic48/demo.asm",
  "rom": [
    "${workspaceFolder}/third_party/spectrum-roms/128-0.rom",
    "${workspaceFolder}/third_party/spectrum-roms/128-1.rom"
  ],
  "stopOnEntry": true
}
```

- The +3 is called `spectrum_plus3` and needs four ROMs, `plus3-0.rom` to
  `plus3-3.rom`. It has no disk drive, so its ROM calls it a +2A.
- **Visible memory** in the _Variables_ view shows the memory at each part of the
  addresses: `0000: rom1`, `4000: 5`, `8000: 2`, `C000: 0`. For a caller, it is what
  the caller saw. To switch, enter `set paging.bank 3` in the debug console.
- A breakpoint at a source line stops only in the bank of the program.
- For `F5` without `launch.json`, the machine is always a Spectrum with 48K.

### Interface 1 and cartridges

For `spectrum48` and `spectrum16`, add one of these lines to a configuration:

```json
"interface1": "${workspaceFolder}/third_party/spectrum-roms/if1-2.rom"
```

```json
"cartridge": "${workspaceFolder}/target/my.rom"
```

- The Interface 1 only has its ROM: no Microdrives, network or serial port. To
  stop when it takes over after an error in BASIC, use the breakpoint `0008`.
  `if1:0008` does not stop there, because the ROM appears only when the
  instruction is executed.
- A cartridge hides the ROM of the machine, so `rom` can be left out.

### Debug console

The debug console takes [the commands of `zdb`](https://github.com/dobos/zedex/blob/master/docs/debugger.md). They also
work while the program runs. Some examples:

| Command                 | What it does                      |
| ----------------------- | --------------------------------- |
| `help`                  | list all commands                 |
| `dump $hl 40`           | show memory                       |
| `tape run game.tap`     | load and start another program    |
| `tape record saved.tap` | the next `SAVE` goes to this file |
| `basic LIST`            | enter a line of BASIC             |
| `until main`            | run until this address            |
| `screenshot a.png`      | save the screen as a picture      |

- Files are those on the computer of the emulator, starting at the directory of
  the project.
- The commands use the routine that is selected in the call stack. This replaces
  `up`, `down` and `frame`.
- `break` sets breakpoints here, too. The editor does not
  show them; `break` alone lists all, and `delete` removes them.
- `!` for commands of the shell does not work here, because the debugger has no
  password. Use the terminal.

### Configurations

`.vscode/launch.json` describes the ways to start. With one for each ROM, you
choose the ROM in the list at the top of the _Run and Debug_ view:

```json
{
  "version": "0.2.0",
  "configurations": [
    {
      "type": "zedex",
      "request": "launch",
      "name": "Demo, original ROM",
      "program": "${workspaceFolder}/examples/z80/spectrum/basic48/demo.asm",
      "rom": "${workspaceFolder}/third_party/spectrum-roms/48.rom",
      "stopOnEntry": true
    },
    {
      "type": "zedex",
      "request": "launch",
      "name": "Demo, my ROM",
      "program": "${workspaceFolder}/examples/z80/spectrum/basic48/demo.asm",
      "rom": "${workspaceFolder}/target/my.rom",
      "stopOnEntry": true
    },
    {
      "type": "zedex",
      "request": "attach",
      "name": "Attach to the emulator",
      "port": 4848
    }
  ]
}
```

| Attribute           | Meaning                                                                                       | Without it        |
| ------------------- | --------------------------------------------------------------------------------------------- | ----------------- |
| `program`           | a main source (`.asm`, `.zc`), which is built first, or a tape                                | only the ROM runs |
| `stopOnEntry`       | stop at the label `main`, in ZC at its first statement                                        | `false`           |
| `machine`           | the emulator: `spectrum48`, `spectrum16`, `spectrum128`, `spectrum_plus2` or `spectrum_plus3` | `spectrum48`      |
| `rom`               | the ROM, or a list of ROMs                                                                    | `zedex.rom`       |
| `interface1`        | the ROM of an Interface 1, which is plugged in then                                           | none              |
| `cartridge`         | a ROM cartridge, used instead of `rom`                                                        | none              |
| `display`           | show the screen and run at the speed of the real machine                                      | `true`            |
| `displayPort`       | port of the page with the screen                                                              | `8048`            |
| `contention`        | the ULA makes the CPU wait, as on the real machine                                            | `true`            |
| `emulatorArguments` | more options for the emulator                                                                 | none              |

Programs start from a tape. This needs a ROM with the tape routines of the
original one at the same addresses. Other ROMs can be debugged without `program`.

To attach, start the emulator with `--debug wait` or `--debug listen` first. It
stays paused after connecting, unless `stopOnEntry` is `false`. `Shift+F5` then
only disconnects, and the emulator runs on.

## The screen viewer

| Button  | Key                       | What it does                        |
| ------- | ------------------------- | ----------------------------------- |
| − and + | `-` and `+`, `Ctrl`+wheel | zoom, from 1x to 32x                |
| Fit     | `0`                       | largest size that fits into the tab |
| Grid    | `G`                       | lines around the character cells    |
| Flash   | `F`                       | flashing characters flash, or not   |

- The line at the bottom describes the pixel under the mouse: its place, the
  addresses and values of its two bytes, and its colors.
- The picture follows changes of the file.
- The debugger of zedex makes such a file with `save title.scr 4000 1B00`. Its
  `dumpscreen` makes a PNG picture instead, which VS Code shows by itself.
- A file is a screen if it has 6912 bytes. On a tape, every block of this size
  counts, also those without a header, as many games have them.
- The setting `zedex.screen.scale` is the size at the beginning.

## If the colors are missing

Another extension may use `.asm` or `.inc`, too. The name of the language is at
the lower right of the window and should be _Zedex Assembly_. This setting
decides for one project:

```json
"files.associations": {
  "*.asm": "zedex-asm",
  "*.inc": "zedex-asm"
}
```

## Building it

In this directory, with Node.js 22.18 or newer:

```sh
npm ci            # get the packages for development
npm run check     # types, rules, layout
npm test
npm run package   # all of the above, then build/zedex.vsix
```
