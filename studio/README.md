# Zedex Studio

Work on Z80 programs for the ZX Spectrum with the tools of the
[zedex](https://github.com/dobos/zedex) project.

## What it does

- **Colours** for assembly sources of `zasm` (`.asm`, `.inc`), for its debug
  files (`.dbg`) and for its listings (`.lst`).
- **Editing** of sources: comments with `Ctrl+/`, and folding and indentation of
  blocks such as `proc` ... `end proc`.
- **Snippets** for blocks: type `proc`, `macro`, `if`, `repeat`, `struct` or
  `section`, and take the suggestion. `Tab` goes to the next gap.
- **Screens:** `.scr` files open as a picture. For a tape with a screen on it,
  right-click the `.tap` file and choose `Open With...`, then _Zedex Screen_.
- **Building** with `zasm`, with its errors at their lines.
- **`Zedex: Show Version`** in the command palette tells which version is
  installed and on which side it runs, here or on a remote computer.

A viewer for screens, building and a debugger will follow.

## Building

First tell the extension where `zasm` is, in the settings of the project:

```json
"zedex.toolsDirectory": "target/release"
```

The button with the tools above a source, or `Zedex: Build Program`, saves all
files and builds. It takes the first of these that exists:

1. the program in the setting `zedex.build.program`
2. the open file, if it is an `.asm` file
3. the program that was built last, for example while an `.inc` file is open

| Setting                       | Meaning                                                   | Without it             |
| ----------------------------- | --------------------------------------------------------- | ---------------------- |
| `zedex.toolsDirectory`        | where the tools are                                       | searched in `PATH`     |
| `zedex.build.program`         | main file of the project                                  | the open file          |
| `zedex.build.outputDirectory` | where the results go; it is made if necessary             | `build`                |
| `zedex.build.results`         | any of `tape`, `binary`, `debugFile`, `listing`, `header` | `tape` and `debugFile` |
| `zedex.assembler.arguments`   | more options for `zasm`, such as `--sizes`                | none                   |

`Ctrl+Shift+B` shows the same build as a task. To start it without a question,
or to have several builds, describe them in `.vscode/tasks.json`. What is left
out comes from the settings:

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "type": "zedex",
      "program": "examples/assembler/demo.asm",
      "results": ["tape", "debugFile", "listing"],
      "label": "Build the demo",
      "group": { "kind": "build", "isDefault": true }
    }
  ]
}
```

## The screen viewer

| Button  | Key                       | What it does                        |
| ------- | ------------------------- | ----------------------------------- |
| − and + | `-` and `+`, `Ctrl`+wheel | zoom, from 1x to 32x                |
| Fit     | `0`                       | largest size that fits into the tab |
| Grid    | `G`                       | lines around the character cells    |
| Flash   | `F`                       | flashing characters flash, or not   |

- The line at the bottom describes the pixel under the mouse: its place, the
  addresses and values of its two bytes, and its colours.
- The picture follows changes of the file.
- The debugger of zedex makes such a file with `save title.scr 4000 1B00`. Its
  `dumpscreen` makes a PNG picture instead, which VS Code shows by itself.
- A file is a screen if it has 6912 bytes. On a tape, every block of this size
  counts, also those without a header, as many games have them.
- The setting `zedex.screen.scale` is the size at the beginning.

## If the colours are missing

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
