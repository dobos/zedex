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
- **`Zedex: Show Version`** in the command palette tells which version is
  installed and on which side it runs, here or on a remote computer.

A viewer for screens, building and a debugger will follow.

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
