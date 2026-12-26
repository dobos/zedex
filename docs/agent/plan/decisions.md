# Decisions

Status: mostly open. Recommendations are proposals until the owner agrees.
Move each item to "Settled", with the date, once agreed.

## Blocks phase 1

| # | Question | Recommendation |
|---|---|---|
| D2b | Debugger transport | TCP on `127.0.0.1`, from the standard library, which also works on Windows |

## Blocks phase 3 (assembler)

| # | Question | Recommendation |
|---|---|---|
| D39 | Names of the modern statements, as in [assembler](assembler.md) | As proposed |
| D40 | `LD HL,"text"` stores the text, ending with 0, and loads its address | Yes |
| D41 | Assembler support for calls | Names, scopes and `PUSH` of several registers; no hidden code |

## Blocks phase 4 (hardware)

| # | Question | Recommendation |
|---|---|---|
| D33 | Who holds the memory of the screen? | The video device; on the 48K, the ULA has `4000-7FFF`; on the 128K, one device for ULA and paging has all banks |
| D34 | Characters or pixels for machines with a character generator? | Pixels, drawn with the character ROM |

## Blocks phase 5 (compiler)

| # | Question | Recommendation |
|---|---|---|
| D6 | 8-bit arithmetic without C's promotion to `int` | Yes, with a warning where a result may be cut off |
| D7 | Whole-program compilation, no linker | Yes |
| D38 | Calling convention of ZC | First byte argument in `A`, others in `HL`, `DE`, `BC`, then on the stack; see [assembler](assembler.md) |
| D22 | How ZC handles the paged memory of the 128K | Open; decide with the ZC design |

## Blocks phase 6 (ROM kernel)

| # | Question | Recommendation |
|---|---|---|
| D8 | Must existing Spectrum software that calls the original ROM work? | No. Compatible with the hardware, not with ROM entry points |
| D9 | Original tape encoding | Yes |
| D10 | Support 16K machines | No, but detect them and report clearly |

## Blocks phase 8 (language)

| # | Question | Recommendation |
|---|---|---|
| D11 | What is the language for: games, learning, general use? | Owner's choice; it drives D12-D15 |
| D12 | Style: structured BASIC-like, C-like, Forth-like, Lisp-like | Structured BASIC-like, no line numbers |
| D13 | Numbers: 16-bit integer, 32-bit, fixed point, floating point | 16-bit integer first; reconsider when real ROM sizes are known |
| D14 | Execution: bytecode or direct token interpretation | Bytecode |
| D15 | Program editing: full-screen editor or line editor | Full-screen if the budget allows; the line editor comes first |

## Settled

| # | Decision | Date |
|---|---|---|
| D1 | Order of work: emulator, then assembler and cross compiler, then ROM | 2026-12-25 |
| D2 | The emulator, assembler and cross compiler are written in Rust. Replaces the earlier choices of C and C++20 | 2026-12-25 |
| D3 | Cargo builds and tests the host tools | 2026-12-25 |
| D21 | The emulator design allows for other Z80 machines, including CP/M with a terminal; the 48K Spectrum comes first | 2026-12-25 |
| D4 | Rust coding style as in [coding-style-rust](../coding-style-rust.md); new-line rules still to come from the owner | 2026-12-25 |
| D18 | Cargo and rustup may use `~/.cargo` and `~/.rustup` | 2026-12-25 |
| D19 | As few external libraries as possible: `png`, and for the debugger terminal `rustyline` (editing, history) and `ctrlc` (pausing) | 2026-12-25 |
| D2c | Exact T-state counting in virtual time, following the timing documentation. Real-time running comes later | 2026-12-25 |
| D20 | Spectrum 16K and up, plain Z80 only: no ZX80, ZX81 or Spectrum Next. +2A and +3 are put aside | 2026-12-25 |
| D23 | All hardware, built-in or added later, plugs in through one device interface: interrupts, ports, and memory that can cover ROM or RAM | 2026-12-25 |
| D25 | A machine is defined in a Rust file; changing hardware means recompiling | 2026-12-25 |
| D26 | Devices show their registers and memory to the debugger. The debugger is designed for later use with ZC symbols and VS Code | 2026-12-25 |
| D27 | The bus leaves room for DMA devices, to be added later | 2026-12-25 |
| D24 | The first session ends with the 48K ROM booted and its copyright screen saved as PNG | 2026-12-25 |
| D28 | The debugger comes before the ULA | 2026-12-25 |
| D17 | The emulator and cross compiler have unit tests that run from VS Code's Testing panel | 2026-12-25 |
| D29 | Every machine is a program of its own; `machine_driver` holds what they share | 2026-12-25 |
| D30 | Debugger tools run inside the emulator. The console program `zdb` is independent of the machines; it sends lines as typed | 2026-12-25 |
| D31 | Live display in a web browser, served by a small HTTP server of our own without external libraries. Any video device can use it. A GPU window comes later | 2026-12-25 |
| D32 | Terminal machines have an emulated UART; the user's own terminal program does the display. `xterm.js` from a CDN is optional | 2026-12-25 |
| D35 | Two kinds of screenshot: the frame of the video device, for every machine, and Spectrum memory decoded as a screen. The 48K also runs without a ULA | 2026-12-25 |
| D36 | `--speed real` or `full`, for all commands. Real is the default with a display. The ROM is developed at full speed without any pictures | 2026-12-25 |
| D16 | Replaced by D31. No user interface now. The paused machine can write its screen to a PNG file. The design leaves room for a separate real-time display tool, possibly over TCP | 2026-12-25 |
| D5 | ZC has locals on the stack, and arguments by value and by reference. Replaces the proposal of locals at fixed addresses | 2026-12-26 |
| D37 | The assembler comes next, before VS Code | 2026-12-26 |
| D42 | The assembler has classic and modern names for data, and string literals | 2026-12-26 |
| D43 | Assembler and ZC compiler run on the PC. Porting them to the Z80 is possible later, if they stay simple enough | 2026-12-26 |
| D44 | ZC stays close to assembly, like an early C compiler but simpler. Features that hide the layout or cost of data belong in the new language | 2026-12-26 |
| D45 | In the ZC compiler, plain compilation is complete without optimizations, and these are in separate files; the code should teach how a compiler works | 2026-12-26 |
| D46 | The syntax of ZC allows a compiler that runs on a 48K Spectrum on top of the original ROM. A subset, Small ZC, may have more restrictions, such as short names | 2026-12-26 |
