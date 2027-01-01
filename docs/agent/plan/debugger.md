# Debugger

Status: the first version is done. See the [manual](../../debugger.md) for its use.

## Structure

    text console (TCP, script file) --+
                                      +--> debugger core --> machine --> CPU, devices
    VS Code (later) ------------------+

- The core offers operations such as "step" or "read memory" and returns data, not text.
- The text console turns commands into operations and results into text. VS Code later
  uses the same core through the Debug Adapter Protocol, the standard way to connect a
  debugger to it.
- Looking at the machine never changes it. Memory is read by a separate route with no side
  effects and no T-states.

## Starting and attaching

| Way to start | What happens |
|---|---|
| `spectrum48 --debug wait` | Opens the TCP port and stops before the first instruction until a debugger attaches |
| `spectrum48 --debug listen` | Opens the TCP port and runs at once; a debugger can attach at any time, which pauses the machine |
| `spectrum48 --debug console` | Starts with the debugger already attached, in the same terminal and without TCP |

- `--debug-port N` sets the port. Port 0 picks a free one. The port in use is printed.
- `detach` leaves the machine running and the port open, so one can attach again. `quit`
  ends the emulator. A lost connection counts as `detach`, but the machine is paused.
- VS Code can use both ways later: "launch" starts `spectrum48 --debug wait` and connects,
  "attach" connects to one that is running.
- A run limit cannot be combined with `--debug`.

## Call frames

The return addresses need no agreed calling convention. The debugger watches the CPU:

- `CALL`, `RST` and interrupts add a frame: address of the call, target, return address and
  the place of the return address on the stack.
- A frame ends when SP moves above that place, no matter how: by `RET`, by `POP`, or by
  setting SP. Code that drops return addresses, as the original ROM does, is therefore
  handled. `PUSH` followed by `RET`, used as a jump, adds no frame.
- Code that switches between several stacks can confuse this.
- **Calls through a register** (2027-01-01): the Z80 has no `CALL (HL)`, so `zcc` calls a `JP (HL)`, and the original ROM does,
  too. If a routine is only such a jump, or `PUSH DE` and `RET`, its frame belongs to the routine that it reaches, as soon as it is
  there. Before, `calls` showed `main.jump_HL`. `line` does not stop at the jump, whose place in the source is the last
  statement of the function; in the lines of an assembly it does. Breakpoints there always count. What these
  instructions are is in `zemu/src/target/cpu/z80/conventions.rs`.
- Recording is always on under `--debug`, so calls are known even if someone attaches late.

Arguments and local variables do depend on the ZC calling convention. They come with the
debug file of the compiler. Locals are on the stack at fixed offsets from `IX`, or in registers; see
[assembler](assembler.md).

## First version

| Group | Commands |
|---|---|
| Run | step one or N instructions, step over a call, run, run to address, run for N T-states, pause, reset |
| Registers | show and set all registers, flags by name, interrupt mode and state, halted, T-state count |
| Memory | peek, poke, dump as hex and text, fill, load a binary file at an address, save a range to a file |
| Code | disassemble at an address or at PC |
| Stop | set, list and remove breakpoints; every stop reports its reason |
| History | list the last instructions executed |
| Calls | list the call frames, run until the current routine returns |
| Devices | list devices, show and set their registers, dump their memory |
| Screen | write PNG |
| Keys | type a text, press and release keys; `basic` for lines in the original Spectrum ROM |

One command per line, plain text, usable with `nc`. Every reply ends with the prompt `> ` at
the start of a line, so that a program can find its end. It listens on `127.0.0.1` only,
because there is no authentication. One client at a time.

In a terminal, `rustyline` reads the commands and nothing reads the keyboard while the machine
runs; Ctrl+C sets a flag that the machine checks. Scripts and connections are read by a thread.

`zdb` knows no commands except `pause` and `detach`. For it, a reply ends at a prompt with nothing
behind it. If the machine stops just before `pause` arrives, there is one reply too many; `zdb`
discards it before it sends the next command.

## Code

All paths are below `crates/`.

| Where | What |
|---|---|
| `zemu/src/debug.rs`, `debug/` | Core: running, breakpoints, calls, history, registers |
| `zemu/src/debug/places.rs` | Addresses with a memory bank, and conditions, see [memory banks](memory_banks.md#how-it-works) |
| `zemu/src/debug/registers.rs` | What the debugger can know about a register: name, kind, flags, how to read and write it |
| `zemu/src/target/cpu/z80/conventions.rs` | How programs call an address in a register, and where `zcc` has the variables of a function |
| `zemu/src/target/cpu/z80/register_list.rs` | The list of the Z80 registers, their groups and lines. Console and VS Code show what it says |
| `zemu/src/target/cpu/z80/disassembler.rs` | Disassembler; uses the instruction decoder of the CPU |
| `zemu/src/debug/console.rs`, `console/` | Console, commands |
| `zemu/src/debug/editor.rs`, `editor/` | What VS Code sees: carries out the messages of its protocol |
| `zemu/src/debug/mode.rs` | `--debug console`, `wait` and `listen`; TCP |
| `zemu/src/debug/text.rs`, `stack.rs` | Texts and the stack, for the console and for VS Code |
| `zedex/src/shell/` | Line editing, history and Ctrl+C |
| `zemu/src/host/client.rs` | Connection to a client, with commands and files |
| `zedex/src/vscode/debug/` | Messages of the Debug Adapter Protocol for VS Code |
| `zdb` | The program `zdb`: sends lines, prints replies, sends `pause` on Ctrl+C, serves files |
| `zemu/src/target/platform/spectrum/screenshot.rs`, `rom/basic48/basic.rs`, `device/tape/tool.rs` | Tools of the Spectrum |

**Tools** are commands that only some machines have. A tool implements the trait
`debug::Tool` (name, arguments, summary, run) and is passed to `RunSettings::run` by the program
of the machine. It then appears in `help`. The first one is `ScreenDumpTool` in
`zemu/src/target/platform/spectrum/screenshot.rs`. VS Code can offer the same tools later.

## Files and shell

- All files of the user go through `FileAccess` (`zemu/src/host/files.rs`). `locate` turns a name with or without
  prefix into a `UserFile`, which remembers its side. Commands, tools and drives share one access; a new tool must not
  use `std::fs`.
- Over TCP, `zdb` first sends the line `\x01files`. Then the debugger may send lines `check NAME`, `read NAME` and `write HEX
  NAME`, each after `\x01`, while it carries out a command or runs the machine. `zdb` answers each with one line. The format is
  in `shell/src/transfer.rs`.
- `zdb` does not know the commands. It allows a file if its name is made of whole words of a command that was sent
  (`zdb/src/file_server.rs`).
- `zdb` carries out `!` and local `source` itself. So the names in a local script count as entered by the user.
- The emulator refuses `!` over TCP.

## How `basic` waits for the ROM

`basic` never guesses how long the ROM needs. It runs the machine until the ROM itself has
nothing left to do. Code: `zemu/src/target/platform/spectrum/rom/basic48/basic.rs`, function `run_until_idle`.

While the original ROM waits for a key, it goes round this loop:

    15DE  CALL 15E6      look for a key; draws the edited line first if it has changed
    15E1  RET C          a key was found: leave the loop
    15E2  JR Z,15DE      no key: try again

The CPU reaches `15E2` only if the line has been drawn and no key is left to process. The steps:

1. **Before each key**, run until PC is `15E2`. The ROM has then also chosen the cursor, so its
   variables `FLAGS` and `MODE` are valid.
2. **Press the key** for 60 ms and wait for 140 ms, so that the ROM can tell two equal keys apart.
3. **After ENTER**, run until PC is `15E2` again. The line was then rejected, or stored, or
   executed to its end, or the program waits at an `INPUT`.
4. **Run one more frame**, 69888 T-states. `screenshot` shows the picture as it was at the end of
   the last frame, and that may have been before the ROM finished drawing. Any stretch of this
   length contains the end of a frame, so the picture is now up to date.

- **Timeout:** the search for `15E2` ends after about 2 million instructions, some seconds of
  emulated time. Before a key this is an error. After ENTER it means that the program still runs;
  step 4 is then left out, and a screenshot can show a half-drawn screen.
- **Breakpoints and pauses** stop the search and are reported.
- **Only the original ROM** has this loop. `basic` compares the bytes at `15DE` first and refuses
  any other ROM.
- `type` knows nothing about the ROM and only does step 2. With long lines, the ROM may still be
  drawing when it returns.

## Devices take part

Each device can offer the debugger:

- **Registers**: name, size and value; some can be changed. Example: `ula.border`.
- **Events** to stop on, later. Example: a ROM swap or the start of a frame.

The memories belong to the machine. The debugger shows them also when the CPU does not see them: `dump rom0@0556`.

A device only describes these; the debugger does the display. New hardware therefore needs
no new debugger code. The functions exist from the first session, so that no device has to
be changed later.

## Second version

- Stop on memory read or write, on port access, and on conditions.
- Checks for ROM development: write to ROM, read of RAM never written, stack outside a
  given range.
- Key input, tape control, screen as text, snapshots.
- Symbols from our assembler (done: command `symbols`; `tape` and `load` find the debug file by its name).
  Every later command that loads a program does the same with `load_matching_symbols`.
  The program of a machine passes the files it starts with, such as the ROM, to `RunSettings::run`, which
  does the same with them. So the debugger itself knows nothing about a certain machine.

## Source lines

Phase 3b, done. The debug file has a `code` record for each instruction and a `used` record for each use of a macro. Its
paths are as given to `zasm`, so sources are looked for from the directory of `zdb`, then from that of the debug file,
there with fewer and fewer directories of their own (`list_source_places` in `shell/src/transfer.rs`).

- **Core:** `zemu/src/debug/lines.rs` has the lines, `Symbols` answers questions about them, and
  `Debugger::step_line` steps. The driver gives it the texts when it loads a debug file, so they fit the program even
  if the user goes on with writing.
- **Origin** (done, 2026-12-28): `origin` gives the line of the ZC source for each instruction. The table has two layers, and
  `Symbols::level` says which one comes first. Code without an origin falls back to the assembly.
  - Neighboring instructions of the same line and routine become one range, so that a breakpoint is set once.
  - A `for` has its start, its step and its test at different places. For ZC, a line is therefore only new if its *number*
    changes. For assembly it is new if its *address* does, so that `DJNZ $` still stops each time.
  - `break` takes the first address of a line in each routine. Otherwise it would stop three times at each `for`.
- **Without `--assembly`,** the debug file has no lines of the assembly, so nobody misses a file that was never written.
- **ROM:** `scripts/build_rom_names.py` leaves out the source lines. For our own ROM they are welcome.

- **Completion** (done): on Tab, `zdb` sends the line so far, and the emulator answers with possible words
  (`zemu/src/debug/console/completion.rs`). They come from the arguments in the help text of each command, so
  a new command needs nothing else; a tool with subcommands lists them in `Tool::list_usages`. The program at the terminal
  adds local files (`shell/src/completion.rs`). `remote:` files are left out.
- **At each stop:** file, line and text of the source above the instruction, if a debug file knows the address.
- **`break FILE:LINE`**, and `list` for the source around PC, a label or a line.
- **`line` and `nextline`** step to the next source line, into or over calls. `step` and `next` stay with instructions. Code
  without source, such as the ROM, is passed over.
- **Macros:** `used` gives the code and the line of each use, also for nested macros. `nextline` passes a macro as one
  line from its first instruction; further inside, it goes line by line, as in a routine.
- **Permission:** `zdb` sends sources that are listed in a debug file it has sent, if they are below its own
  directory or that of the debug file. A debug file that the emulator has written does not count.
- A warning is shown if a source is newer than the debug file.

## Frames and the stack

Done after phase 3b. `Debugger::list_frames` gives each routine that has not ended with its place, its part of the stack
and the call that began it; VS Code needs the same for its call stack. The commands `up`, `down`, `frame` and
`stack` are in `zemu/src/debug/console/frames.rs`.

## Local variables of ZC

**Built 2026-12-28, for variables in the frame and at fixed addresses.** Since 7a, every variable has its place in the frame
(`IX+n`), so an outer frame needs only its `IX`. The records are described in "Debug
information of ZC" in [assembler](assembler.md).

1. `zcc/src/lowering/variables.rs` gives each type a number and finds the scope of each variable: from the statement
   behind its declaration to the end of its block.
2. `writer.rs` compares, before each instruction, which variables are known with those that the debugger knows, and writes a
   `debug_variable` for each difference.
3. `zemu/src/debug/variables.rs` reads types and variables. It knows no memory, so it can be tested alone.
4. `zemu/src/debug/console/variables.rs` reads `balls[2].x` from left to right. Each part goes from an address with a type to
   another one. The type at the end says how to show the bytes. The views of VS Code can use the same `ObjectReader`.

**`IX` can have something else during a call** (corrected 2027-01-01): the address of a function, or a value for a routine of the ROM.
`zcc` saves it before and gets it back afterwards. Until then, the variables of the caller were read at a wrong place. So
the debugger does not look at `IX` any more, but remembers in the call frame what `ADD IX,SP` at the beginning of
the function gave. If it has not seen one, as after loading a state or if no call is known, it takes `IX` as before, and
also after the user has changed `IX`, `SP` or `PC` (`Debugger::write_register`). Where
the return address is does not help: `USR` starts a program without a `CALL`, so `main` has none of its own.

The notes below are for step 11, when variables move into registers.

**Variables that survive a call are on the stack** (note of the owner). In the convention of ZC, a routine may change every
register except `IX`, `IY` and `SP`. So the caller has to push each variable that it still needs before the `CALL`,
and `zcc` knows where it is. With a record of this, the debugger can show these variables in outer frames.

- **A variable moves:** from a register to the stack at `PUSH`, and back at `POP`. Each place is valid for a range of
  addresses. An outer frame stands at its `CALL`, so the range on the stack has to include the `CALL`.
- **It can be in two places at once,** between `PUSH` and `CALL`. The current frame can use either, an outer frame only
  the one on the stack. A command that changes a variable has to change all places.
- **Places on the stack** are best given relative to the return address of the routine. The debugger knows it from
  the call frame (`StackFrame::entry`), also for routines that do not use `IX`.
- **Bytes:** after `PUSH BC`, `B` is in the high byte, one address above `C`. After `PUSH AF`, `A` is in the high byte.
- **A variable that is not needed after the call is not saved.** The debugger says `not available`. It must never show
  what is in the register now, because that belongs to the called routine.

**Exchanged registers.** A variable can move without being copied:

| Instruction | What changes places |
|---|---|
| `EX AF,AF'` | `A` and the flags with `A'` and `F'` |
| `EXX` | `BC`, `DE`, `HL` with `BC'`, `DE'`, `HL'` |
| `EX DE,HL` | `DE` with `HL` |
| `EX (SP),HL`, also with `IX`, `IY` | the register with the top of the stack |

- The Z80 does not tell which set is in use, so the debugger cannot find out either. `zcc` has to end the old places and
  begin new ones at each exchange. Places therefore need the names `a'`, `bc'` and so on, which the debugger already
  uses for registers.
- Where two paths of the program meet, both must have exchanged the same sets. This is a rule for `zcc` itself.
- The second set does not survive a call either: "everything else may change" includes it. It must also be left alone
  by interrupts, and `HL'` has to be unchanged on return to BASIC.

**Cases in which the stack does not help:**

- **Interrupts** come between any two instructions, so the interrupted routine has saved nothing.
- **Routines that change few registers.** If `zcc` uses the lists behind `changes`, it can keep a variable in a register
  during a call. It is then in that register or where an inner routine has saved it.
- **`IX` of an outer frame**, if an inner routine has a frame of its own.

**Done in 4d: all registers are copied into each call frame** when the call or interrupt begins. The debugger sees every call, so this
needs no help from `zcc` and also works for assembly.
- It solves all three cases, and exchanged registers need nothing extra in outer frames: the copy has both sets.
- For a variable that was pushed, the place on the stack still counts, because it may have been changed since.
- A register that was not saved can be shown as `at the call`, since the called routine may change it.
- Cost: some 30 bytes for each frame that has not returned, so at most 30 KB. No option is needed. Time does not matter at
  real speed: the pacer waits less.
- **Rule for all recordings:** what is always recorded has a small fixed limit. What grows with time, such as a
  trace of all instructions, is an option, and has a limit, too.

## Measuring time

Phase 3b, points 1 and 2 are done.

1. **T-states since the last stop**, shown at every stop: breakpoint, `step`, `next`, `finish`, pause.
   `next` on a `CALL` then shows what the whole routine costs. `Debugger::get_run_time` gives the time with the part
   of the interrupts; the console and later VS Code subtract that of the last stop.
2. **Where a macro is used.** `code` in the debug file names the line inside the macro, the same for all
   uses. `used` gives the line of the use, also for macros in macros. The debugger shows both, and steps over
   a whole macro.
   VS Code can show the uses like callers.

Candidate for later, not agreed:

3. **`measure START END`** counts between two addresses while the machine runs: number of passes,
   shortest, longest and average time. With symbols also `measure print_text`.

Time spent in interrupts is part of the count. The core knows interrupts from the call frames and shows
their time separately. Code or data in `4000-7FFF` takes a different time at each pass, because the ULA stops the CPU, see
[contention](contention.md); `--contention off` prevents this.

## Later

- Calculations in `print`.
- VS Code integration (phase 4): breakpoints in the editor, stepping by source line.
- Execution profile and coverage by function.
- **Programs that copy their code** (owner): afterwards, the names and source lines of the debug file no longer fit the addresses. With
  [memory banks](memory_banks.md), this becomes common: a loader at `8000` copies parts into other banks.

What this asks of the assembler and compiler: a debug file that maps addresses to source
lines and names, with the type and location of each variable.
