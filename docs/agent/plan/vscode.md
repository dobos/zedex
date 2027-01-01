# VS Code extension

Phase 4. The main decisions and the layout are agreed (D69 to D71). 4a is done; 4b and 4c, too; 4d is written and committed; 4e is written and waits for the test of the owner. One extension for everything in this project: colors for our files, a viewer for
screens, building, and the debugger. ZC joins in phase 5.

## Wishes of the owner

- A full extension, not only the connection to the debugger. Written in TypeScript.
- Syntax highlighting for all files that we write or generate: `.asm`, `.inc`, `.dbg`; later ZC.
- A view for `.scr` files.
- Settings in `settings.json` and `launch.json`.
- It works locally and through remote connections, including SSH.
- Highlighting comes first, because it is easy to test and shows how to install and update.

## Decisions

| Question | Answer |
|---|---|
| Repository | this one, directory `studio/` |
| Name | *Zedex Studio*; in code and file names only `zedex`: identifier `dobos.zedex`, file `zedex.vsix`, settings `zedex.*` |
| Debugger protocol | the emulator speaks the Debug Adapter Protocol itself, in Rust. The text of `zdb` is not used, because it will change with ZC |
| JSON in Rust | the library `serde_json`, only in the crate that speaks this protocol |
| Style of TypeScript | that of Rust where it fits; draft in `coding-style-typescript.md` for the owner to review |

The name was free in the VS Code Marketplace and in Open VSX on 2026-12-26, and so was the publisher `dobos`. Nothing is reserved.

### Why one repository
Assembler, debug file, debugger protocol and extension change together. In one repository, one commit has a consistent
state of all of them, and a test can compare the colored words with those that `zasm` knows. The extension is built from
its own directory and has its own version. It can become a repository of its own later, with its history, if others
want to use it without the rest.

### Why the protocol in Rust
The core already returns data instead of text. In Rust, the adapter calls the same functions as `zdb`, can be tested with the other
crates, and works with other editors, too. The alternative is TypeScript that sends `zdb` commands and reads the
text of the replies; every change of a text could break it.

## Where the parts run

    PC of the owner                    Server
    VS Code window    <--- SSH --->    extension (Node.js in the VS Code server)
      colors, screen view                zasm, emulator, sources, files

- `extensionKind` is `workspace`: the extension runs where the files are. Locally, both sides are the same computer.
- The extension reads files only through `vscode.workspace.fs`, and connects only to ports of its own computer.
- Pages such as the display go through `asExternalUri`, which forwards the port when it is remote.
- The extension contains no programs. The setting `zedex.toolsDirectory` tells where `zasm` and the emulator are.

## Layout

Like the usual scaffolding of the generator of Microsoft (`yo code`), without its sample texts:

    studio/
      package.json                 what the extension offers: languages, commands, settings, later the debugger
      package-lock.json            exact versions of the packages
      tsconfig.json                options of TypeScript, strict
      eslint.config.mjs            rules for the code
      .prettierrc.json             layout of the code, 80 columns
      .npmrc                       cache inside of this directory
      .vscodeignore                what does not go into the .vsix
      esbuild.mjs                  makes one file from all sources
      README.md, CHANGELOG.md      shown in the Extensions panel
      LICENSE                      copy of that of the project
      icon.png                     drawn by us
      rules/                       our own rules for eslint: names and documentation
      languages/                   comments, brackets, folding for each language
      syntaxes/                    colors for each language (TextMate grammars)
      snippets/                    texts to insert, such as proc ... end proc
      src/extension.ts             start of the extension
      src/screen/                  4b: viewer; page/ is the part that runs in the window
      pages/                       HTML and styles of the pages
      src/building/                4c: tasks and messages
      src/debugging/               4d: starts the emulator and connects
      tests/                       tests that run without VS Code: unit, extension, languages; support has helpers
      node_modules/, .npm-cache/   packages, not in git
      build/                       extension.cjs, screen.js and zedex.vsix, not in git

The generator puts tests into `src/test/` and the result into `dist/`; we use the names of the rest of the project. It
also makes a `.vscode/` of its own, which only counts if this directory is opened alone. The owner opens the whole project,
so `launch.json` and `tasks.json` for developing the extension belong to the `.vscode/` of the project.

## Development

- Node.js 26 and npm 11 from `/opt/miniconda3/envs/node/bin`. Packages go to `studio/node_modules/`, and the cache of npm to
  `studio/.npm-cache/` through `studio/.npmrc`. Both are ignored by git; `package-lock.json` is committed.
- Packages for development only: `typescript`, `esbuild` (one file from all sources), `@types/vscode`, `@types/node`, `@vscode/vsce`
  (packs the extension), `eslint`, `prettier`, `vscode-textmate` and `vscode-oniguruma` (test the colors without VS Code), `jsdom`
  (tests the page of the viewer without a browser).
  The finished extension contains none of them.
- Tests run with the test runner of Node.js. What needs a window is kept thin and tested by the owner.
- `npm run package` checks, tests, builds and writes `studio/build/zedex.vsix`.

- `npm test` checks the colors of every word that `zasm` knows, of the examples, and of debug files and listings; also folding,
  the snippets, the list of files in the package, and that the extension starts with a replacement for VS Code.
- With a new version: change it in `package.json`, run `npm install --package-lock-only`, and describe it in `CHANGELOG.md`.
- A new word in `zasm` also needs a place in `syntaxes/assembly.tmLanguage.json`; the tests tell.

## Installing and updating

In the terminal of VS Code, connected to the server:

    code --install-extension studio/build/zedex.vsix --force

Then run `Developer: Reload Window`. The same two steps install an update. In the terminal of VS Code, `code` belongs to
the server, so the extension is installed there. The owner installs it, because that writes outside of the project.
Each step below gets a new version number, which the Extensions panel shows.

## Publishing, if the owner wants to

- The Marketplace wants only the `.vsix`, which can be uploaded by hand on its page for publishers. It needs a Microsoft account
  and a publisher, here `dobos`. The repository is not checked and can be private.
- With a public repository, links and pictures in `README.md` can come from it. A repository on GitHub can also publish by itself.
- Rules for the package: icon as PNG, no SVG pictures in `README.md`, pictures only through `https`, at most 30 keywords,
  a new version number each time. MIT is fine; the license is in `LICENSE`.
- The package must not contain ROM, games or the disassembly. A test checks the list of its files.
- Users also need `zasm` and the emulator for all but colors and screens. How they get them is open.

## Settings and launch configurations

Sketch; each step adds only what it needs.

| Setting | Meaning |
|---|---|
| `zedex.toolsDirectory` | directory of `zasm` and the emulators, for example `target/release` |
| `zedex.rom` | ROM for configurations in `launch.json` without `rom` |
| `zedex.build.program`, `.outputDirectory`, `.results` | what is built, where it goes, and what is written |
| `zedex.assembler.arguments` | more options for `zasm`; ZC gets `zedex.compiler.arguments` |
| `zedex.screen.scale` | size of the pictures in the viewer |

`.asm` and `.inc` are also claimed by other extensions. `files.associations` in the settings of the project makes the
choice clear.

    {
        "type": "zedex",
        "request": "launch",
        "name": "Debug the demo",
        "program": "${workspaceFolder}/examples/z80/spectrum/basic48/demo.asm",
        "rom": "${workspaceFolder}/third_party/spectrum-roms/48.rom",
        "machine": "spectrum48",
        "stopOnEntry": true,
        "display": true
    }

- A `program` that is a source is assembled first; a tape is only loaded.
- `"request": "attach"` with a `port` connects to an emulator that is running.
- The names belong to the extension, not to the Spectrum: `machine` selects the emulator.

## Steps

Each step ends with a version that the owner installs and tests.

### 4a. Extension, colors, installing
- Directory, build, tests, `.vsix`. A command `Zedex: Show Version` tells whether an update has arrived.
- Colors for `.asm` and `.inc`: instructions, registers, statements, numbers, texts, comments, labels, macros. Then
  `.dbg` files and listings.
- Comments with `Ctrl+/`, brackets, folding and indentation of blocks such as `proc` ... `end proc`.
- A test takes the words from the sources of `zasm`, so that no instruction or statement is forgotten.
- Version 0.1.0 has the colors. 0.1.1 adds snippets and is there to practice an update.
- **Done 2026-12-26:** the owner has seen the colors over SSH.
- **Exit:** the owner has installed it over SSH, sees `demo.asm` in colors, and has installed one update.

### 4b. Screen viewer
- Opens `.scr` files as a picture with 256 x 192 points: zoom, FLASH, grid of the character cells, attributes under
  the mouse. Follows changes of the file.
- Also tape files with screens in them, as written by `SAVE "" SCREEN$`: a header of type CODE with start 16384 and
  length 6912, and the block behind it. The content decides, not the ending: `test.scr` is such a tape.
- A `.tap` with several screens shows a list. `.tap` files open in the viewer only on request (`Open With`), because most
  of them are programs.
- On a tape, only the size of a block counts, not its header or address: games often store their picture without a header.
- `dumpscreen` writes PNG, which VS Code shows by itself. The debugger makes an `.scr` with `save FILE 4000 1B00`.
- **Written 2026-12-26** as 0.2.0. The pictures of `test.scr` and of the running demo are equal to those of the emulator, pixel
  by pixel. The look of the page was not tested, because the server has no browser.
- **Exit:** `test.scr` and a file made with `save` are shown correctly.

The owner may want a full editor for screens later. The code has room for it:

- `screen.ts` knows where pixels and attributes are, `screenFile.ts` where each screen is in its file (`start`), so that
  a changed screen can go back into its tape. Neither knows VS Code or the page.
- `document.ts` owns the contents and tells all views when they change. An editor changes them there.
- `viewer.ts` becomes a `CustomEditorProvider`, which adds saving, undo and redo. The page sends its changes as new kinds of
  messages in `messages.ts`.
- To write: tools on the page, checksums of tapes, and what happens when the file changes while it is edited.

### 4c. Building
- **Written 2026-12-26** as 0.3.0, tested with the real `zasm`, but not in a window of VS Code. Manual: `studio/README.md`.
- A task runs the tool itself (`CustomExecution`), so that it can make the directory and explain a missing tool. `F5` in 4d
  can start the same task first.
- **Room for ZC:** `src/building/tools.ts` has one entry per tool: name, endings of main files, results with their options,
  and the setting for more options. `zcc` needs a second entry there, its language and the button in `package.json`, and that setting.
  The matchers already accept messages with columns and numbers with other letters, so `zcc` should write
  `FILE:LINE:COLUMN: error NUMBER: TEXT`.
- `zasm` has no columns in its messages, so that the whole line is marked. Columns could come with 4h.
- In workspaces that are not trusted, colors and screens work, but not building.
- Settings, a task that runs `zasm`, and its errors and warnings at their lines and in the Problems panel.
- **Exit:** `Ctrl+Shift+B` assembles the demo, and an error can be clicked.

### 4d. Debugger, basics
- **Written 2026-12-26** as 0.4.0. Tested with the real emulator, but not in a window of VS Code. Manual: `studio/README.md`.
- **One port for both.** The emulator recognizes the protocol by its first bytes (`zemu/src/host/client.rs`), so that `--debug wait` and
  `listen` serve `zdb` and editors without an option.
- `crates/zedex/src/vscode/debug/`: messages as Rust types, the only place with `serde_json`; it knows no emulator. `editor.rs` and
  `editor/views.rs` in `zemu/src/debug`: what the requests do.
- **Requests while the machine runs** interrupt it for a moment; `Run` remembers how to go on, also for a step over a call.
- **Macros** appear as with inlined functions in C debuggers: the machine first stands at the line that uses the macro, and
  `F11` enters it without executing anything.
- **Starting a program** is up to the tools of a machine: `Tool::start_program`. The adapter knows no tapes.
- The registers of callers are in the call frames, also for `registers` in `zdb`. The debugger is some 11 % slower for it at full
  speed, which is still more than five times as fast as the real machine.
- **Wishes of the owner, 2026-12-26:** the ROM belongs into `launch.json`, to debug a program with several ROMs; the display in a
  tab (`display.ts`, a page with the one of the emulator inside); the stack as a group below the registers (`stack.rs`, shared
  with `zdb`).
- To solve for our own ROM: starting a program needs the tape routines of the original ROM (`RomProfile`).
- For ROM code of our own: a configuration without `program` starts only the ROM, with its debug file next to it.
- First, the registers of callers in the call frames, see "Local variables of ZC" in [debugger](debugger.md).
- The protocol in Rust (`serde_json`), with tests that talk to it like VS Code.
- `launch.json`, starting with `F5`, attaching; breakpoints in the editor; stepping by line, into and over; continue, pause;
  call stack with the uses of macros; registers and flags.
- **Exit:** the owner steps through the demo in the editor, also over SSH.

### 4e. Debugger, commands and time
- **Written 2026-12-26** as 0.5.0; not tested in a window of VS Code yet.
- The debug console uses the same `Session` as `zdb` (`debug/editor/evaluation.rs`), with a `Console` that sends its text as events.
- **Running on:** `run` and `tape run` do not wait in the debug console; the adapter runs the machine as after `F5`. For this, a tool
  only prepares the machine if `Tool::is_endless` is true. Other commands that take long can be paused.
- After each command, breakpoints of the editor are looked up again, because the command may have loaded another program.
- A request for a tape is an event of our own, `zedex.mediumWanted`. The extension opens the dialog of VS Code for the file
  (`medium.ts`) and then enters the command with `run`.
- `log.ts` writes what VS Code asks for into the output, to find out why a machine has started or stopped. A restart that the owner
  saw was probably a game loaded over the running demo; the emulator did not do it with the same requests.
- Not done: conditions at breakpoints (the owner has not asked for them); breakpoints of the console in the editor.
- Every command of `zdb` in the debug console, with completion: `tape run`, `basic`, `stack` and so on.
- T-states of the last step, changing registers, conditions at breakpoints if wanted.
- Requests for a tape as a message; the dialog for the file followed at once (D72).
- **Exit:** a game loads and saves without leaving VS Code.

### 4f. Memory and disassembly
- The memory view and the disassembly view of VS Code, stepping by instruction there, breakpoints at addresses, for example
  in the ROM. The stack is done in 4d.
- **Exit:** the owner steps through a routine of the ROM.

### 4g. Screen of the machine in a tab
- **Written with 4d**, as the owner wished; not tested in a window of VS Code yet.
- The web display with its keyboard next to the source.
- **Exit:** the demo runs and takes keys in a tab of VS Code, also over SSH.

### 4h. Help while writing (to discuss)
- Going to the definition of a name, its value and the T-states of an instruction under the mouse, outline of a file.
- **Wish of the owner, 2026-12-26: a language server** that runs behind VS Code and lets the user navigate in the code. It has to be
  kept in mind from the beginning of ZC, and may come for the assembly files, too.
- For ZC this means: the parser goes on after errors, keeps the place of every name, and is a library that `zcc` and the server share.
- On the roadmap since 2026-12-28 (D193), once names and types of ZC are complete. The hard part: today there is no tree after a syntax error. A damaged statement has to become a
  part of the tree that the checker skips, so that everything around it keeps its names and types.
- To discuss: one server for both languages, since ZC contains inline assembly; the protocol in Rust, with the framing of
  `vscode/src/debug`, which is the same; whether assembly comes first as a small trial.

### 4i. Viewer for tapes
Wish of the owner, 2026-12-26; no date yet. It needs no other step and can come before or after ZC.
- A page for `.tap` files with a list of what is on the tape: type, name, length, start address or line, and whether the checksum
  is right. Blocks without a header and damaged files are shown, too.
- What is inside of a file: a BASIC program as a listing, a screen as a picture, all other bytes in hexadecimal.
- **Specific to the original ROM:** the headers, the four types of files, the keywords of BASIC and the numbers hidden in its lines.
  They get a module of their own, like `RomProfile` in Rust, so that the format of our ROM can be added.
- **BASIC as a listing.** The program on the tape is not text, but every byte has a known meaning:
  - Each line: number (2 bytes, high byte first), length (2 bytes, low byte first), contents, `0D`.
  - `A5` to `FF` are keywords, `80` to `8F` block graphics, `90` to `A4` user-defined graphics; `60` is the pound sign.
  - `0E` and 5 bytes behind each number are its value. `LIST` hides them. The value counts, not the digits.
  - `10` to `15` with one byte are colors (INK, PAPER, FLASH, BRIGHT, INVERSE, OVER), `16` (AT) and `17` (TAB) have two bytes.
    `06` to `0D` move the cursor.
  - The header tells where the program ends and the variables begin.
- Proposal: codes that are no characters appear as marks such as `{INK 2}`, in another color, and can be hidden. A number whose value
  differs from its digits gets a mark, too. Machine code in a `REM` is shown in hexadecimal. Protected programs use all of this to
  hide something, for example with INK and PAPER of the same color; then the listing shows more than `LIST` on the Spectrum.
- To decide: the notation for these marks, if programs shall be written as text one day and turned into a tape.
- The viewer for screens (4b) reads tapes already (`src/screen/screenFile.ts`). The reading of blocks moves out of it and is shared.
- To decide: is this the page that opens with a click on a `.tap` file; a button that starts the tape in the emulator;
  disassembly of machine code, which would better come from the emulator (4f).
- **Exit:** the owner opens a tape with a game and sees its loader as a listing and its loading screen.

### 4j. ZC programs
Wish of the owner, 2026-12-28: `.zc` files take breakpoints, and `launch.json` can start a ZC program in debug mode.
**Written 2026-12-28** as 0.7.0. Tested with the real compiler and emulator, but not in a window of VS Code.
Manual: `studio/README.md`. The adapter already used the same lines as `zdb`, so most was needed in the extension.

    F5 --> launch.json: "program": ".../colors.zc"
       --> tools.ts finds zcc by the ending .zc
       --> zcc colors.zc --tap build/colors.tap --debug-file build/colors.dbg
           mistakes go to the Problems panel, and the start is given up
       --> emulator starts; the adapter loads the tape, and the debug file next to it
       --> breakpoints in colors.zc become addresses

- **Building:** `tools.ts` has an entry for `zcc`. A result that a tool does not know is left out, so that one setting serves both.
  The assembly becomes `game.zc.asm`, because `game.asm` could be a source of the user (D236).
- **Beginning** (D237): the machine goes on until another line than that of `main` is reached (`Run::Enter`). A function
  that has only one line stops at its first instruction, because otherwise the program would run away.
- **Variables:** *Local variables* and *Global variables* stand in front of the registers. `ObjectReader` finds objects: an address with a
  type. An editor unfolds one with `list_parts`, which also gives what the source writes for each part, such as `ball->next`,
  so that the user can watch it. A pointer to a struct shows its fields at once. Long arrays come in pieces of 100.
- **Which `a`?** In ZC code, the variable comes before the register with the same name, and `$a` is the register. In assembly it is the
  other way round. Under the mouse, only variables count in ZC code: `b` is not the register `B`, and `32` not `0x32`.
- **Under the mouse:** VS Code would take `].x` out of `balls[2].x`, so `expressions.ts` finds the expression.
- **Source or assembly:** a button enters `level switch`. The adapter then reports a stop, because VS Code opens the other file
  only then.
- Not done: changing values in *Watch*; other than that, everything can be changed in *Variables* or with `set`.
- **Exit:** the owner stops in the loop of `colors.zc`, looks at a variable under the mouse and changes one.

### 4k. Memory banks
**Written 2026-12-31** as 0.8.0; not tested in a window of VS Code yet. Manual: `studio/README.md`. Design: [memory banks](memory_banks.md#in-vs-code).

- `machine` can be `spectrum128`, `spectrum_plus2` or, since 0.10.0, `spectrum_plus3`, and `rom` a list. The setting `zedex.rom` stays one file, for the 48K.
- **Breakpoints as text** (function breakpoints in the protocol) use the parser of `break`, `parse_breakpoint` in `zemu/src/debug/text.rs`. A name that is unknown at first is tried again after each command.
- *Visible memory* appears in the *Variables* view if the machine has banks.
- Not done: conditions at breakpoints in the source, through the menu of VS Code. For ZC, one would expect conditions with variables there.
- **Exit:** the owner starts a program on the 128 with `F5` and stops at each of the three kinds of address.

Since 0.9.0, `interface1` and `cartridge` in `launch.json` plug in the ROM of an Interface 1 or a cartridge.

## Highlighting for ZC

Wish of the owner, 2026-12-27: colors for `.zc` files, as soon as the syntax is settled. Like the words of `zasm`, the
keywords should come from the compiler (`words.rs`), so that both never differ. `asm` blocks use the colors for assembly.

**Done** in version 0.6.0: `syntaxes/zc.tmLanguage.json`, `languages/zc.json`, `tests/languages/zc.test.ts`.

- The tests take the keywords and signs from `words.rs`, so a new keyword without a color makes them fail. In the samples,
  every word must have a color, and all types must be found.
- Colors come from patterns for parts of a line, not from the parser. A type of our own is found by its place: in front of
  another name (`ball_state ball`), or in a cast by the rule of D131. The `*` must touch the type: `ball_state* ball` is a declaration,
  `a * b` a multiplication. Names in capitals count as constants.
- `sizeof(ball_state)` and `ball_state *ball` therefore stay without the color of a type. Only a language server could know better.
- Not included: snippets.
