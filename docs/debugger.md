# Using the debugger

Prepare a terminal and start the emulator with the debugger in it:

    source /opt/miniconda3/bin/activate rust
    cargo build --release
    target/release/spectrum48 --rom third_party/spectrum-roms/48.rom --debug console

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
| `delete all`, `run`, wait, `Ctrl+C` | runs freely, then pauses |
| `screenshot boot.png` | saves the screen |
| `quit` | ends the emulator |

## Keys and command history

| Key | What it does |
|---|---|
| Up, Down | recalls earlier commands |
| `Ctrl+R` | searches the history |
| `Ctrl+C` | pauses the running machine; at the prompt, discards the line |
| `Ctrl+D` | ends the emulator, like `quit`; in `zdb`, leaves like `detach` |

The history is kept in `.zxemu_history` in the current directory, up to 1000 commands. Use
`--debug-history FILE` for another file.

## Running your own code

    load program.bin 8000
    set pc 8000
    step

`poke 8000 3E 05 76` enters a few bytes by hand. The debugger can also change ROM, which the
Z80 cannot. File names must not contain spaces.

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
- The commands are carried out in the emulator, so **file names are relative to the directory in
  which the emulator was started**.
- `--port N` connects to another port, chosen with `--debug-port N` in the emulator. `--history
  FILE` selects another history file.
- `zdb < script.txt` executes a script. At its end the machine runs on.
- `zdb` works with every machine; `help` also lists the commands that only this machine has.

If the connection is lost, the machine pauses. The port stays open for the next connection. One
debugger can be attached at a time, only from the same computer; a second `zdb` waits for its
turn, and `Ctrl+C` gives up.

`nc 127.0.0.1 4848` works too, without the keys. There, enter `pause` to stop the machine.

## Limits

- Without the ULA there are no interrupts and no keyboard, so the ROM waits forever for a key.
- `calls` knows only calls made since the emulator started or was reset.
