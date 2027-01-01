# Changes

## 0.10.7

- Assembly: `extern` replaces `noload` in the first line of a section. ZC has `extern section RAM;`.

## 0.10.6

- ZC: the registers in `[destroys(AF)]` and `[restores(BC)]` have colors. Both replace `[changes(...)]`.

## 0.10.5

- Assembly: `place 0x0038` … `end place`, for a part of a section with an address of its own.

## 0.10.4

- ZC: `naked` has the color of a keyword, as `inline`. It is no attribute any more.
- Debugger: a `naked inline` function has an entry of its own in the _Call Stack_, and `F10` passes the whole line that calls it.
- Debugger: a breakpoint behind `HALT` stops once, after the interrupt, and not again and again during the wait.

## 0.10.3

- Assembly: `AF_` has the color of a register, as `AF'`.

## 0.10.2

- ZC: colors for sections with attributes, `[at(0x8000), size(0x4000)] section PROGRAM;`, and for `[!default]` at an `override`.

## 0.10.1

- ZC: a color for `override`, which replaces a function of a library.

## 0.10.0

- `"machine": "spectrum_plus3"` in `launch.json`, without the disk drive. It needs four ROMs: `plus3-0.rom` to `plus3-3.rom`.

## 0.9.0

- `"interface1"` in `launch.json` plugs in an Interface 1, and `"cartridge"` a ROM cartridge. Only for the Spectrum with 16K or 48K.

## 0.8.0

- `"machine": "spectrum128"` and `"spectrum_plus2"` in `launch.json`. They need two ROMs: `"rom": ["128-0.rom", "128-1.rom"]`.
- Breakpoints at any address: `+` in the _Breakpoints_ view takes a name, `C123`, `3:C123` for memory bank 3, `rom1:0556`, and conditions such as `8100 if 3:C000`.
- _Visible memory_ in the _Variables_ view shows which bank and ROM the program sees.

## 0.7.2

- `"machine": "spectrum16"` in `launch.json` debugs on a 16K Spectrum.

## 0.7.1

- ZC: in texts with values, `$"Score {n}"`, the values have the colors of expressions.
- ZC: a format in a text, such as `{n:X4}`, has a color of its own.
- ZC: colors for `#pragma stroverflow(stars)` and `#pragma strbuffer(library)`.

## 0.7.0

- ZC: `F5`, the build button and tasks compile `.zc` files with `zcc`. Mistakes appear at their lines and columns.
- ZC: breakpoints and stepping in the source. `stopOnEntry` stops at the first statement of `main`.
- ZC: local and global variables in the _Variables_ view, under the mouse and in _Watch_. Structs, arrays and pointers unfold, and values can be changed.
- ZC: a button in the toolbar of the debugger switches between the source and the assembly, if `zedex.build.results` has `assembly`.
- Assembly: registers and names show their value under the mouse while debugging.
- New setting `zedex.compiler.arguments`.

## 0.6.7

- Assembly: `debug_type` and `debug_variable`, which the ZC compiler writes, have the color of a statement.
- Debug files: colors for the lines `type` and `variable`.

## 0.6.6

- ZC: colors for the types of function pointers, `function void Handler(u8 key);`.

## 0.6.5

- Assembly: `noload` replaces `reserve` in the first line of a section.

## 0.6.4

- ZC: colors for `#pragma fallthrough on`, `unreturned on` and `unassigned on`.

## 0.6.3

- ZC: colors for `#pragma wide on`.

## 0.6.2

- ZC: `char` has the color of a type, and so have the reserved words `u32`, `i32` and `f4`.

## 0.6.1

- ZC: lines with `#` have their colors inside of `enum` and `section`, too.
- ZC: in `#define A B`, `A` is no longer shown as a type.

## 0.6.0

- Colors for ZC sources (`.zc`). `asm` blocks have those of assembly.
- Comments with `Ctrl+/` and pairs of brackets in ZC sources.

## 0.5.1

- When a program needs a tape, a window for the file opens.
- The output _Zedex_ tells what has started and stopped the machine.

## 0.5.0

- All commands of `zdb` in the debug console, with completion.
- Registers, flags and values on the stack can be changed.
- The T-states since the last stop, below the registers.
- Values to watch: registers, names, and memory such as `(hl)`.
- A message when a program needs a tape.

## 0.4.0

- Debugging in the emulator with `F5`: breakpoints, stepping by line, calls and
  macros in the call stack, registers and flags of every routine in it.
- Connecting to an emulator that is running.
- The values on the stack, below the registers.
- The screen of the machine in a tab: `Zedex: Open Display of the Emulator`.
- The ROM is chosen in `launch.json`, or for all in the setting `zedex.rom`.

## 0.3.0

- Building with `zasm`: a button above assembly sources, the command
  `Zedex: Build Program`, and tasks for `Ctrl+Shift+B`.
- Errors and warnings appear at their lines and in the Problems panel.
- Settings `zedex.toolsDirectory`, `zedex.build.*` and
  `zedex.assembler.arguments`.

## 0.2.0

- A viewer for screens of the Spectrum: `.scr` files, and tapes (`.tap`) with
  screens in them. With zoom, FLASH, a grid, and the bytes under the mouse.
- The setting `zedex.screen.scale`.

## 0.1.1

- Snippets for blocks: type `proc`, `macro`, `if`, `ifelse`, `repeat`, `struct` or
  `section` and take the suggestion.

## 0.1.0

- Colors for assembly sources (`.asm`, `.inc`), debug files (`.dbg`) and
  listings (`.lst`).
- Comments with `Ctrl+/`, folding and indentation of blocks.
- The command `Zedex: Show Version`.
