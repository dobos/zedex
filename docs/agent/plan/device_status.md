# Device status in the display

Status: **on the to-do list, draft not reviewed.** Idea of the owner, 2026-12-31 (D322). Nothing is built. Related: [display](display.md), [memory banks](memory_banks.md), [sound](sound.md).

## The wish

The page of `--display web` also shows what the devices are doing, for example which bank is in which part of the memory.

- The platform supplies the data through an interface of its own, so that the page does not have to know any machine.
- The page **asks** for the data from time to time (polling). It does not need them with every picture.
- A local front end with hardware acceleration may come later and should use the same data.

## What could be shown

| Device | Status |
|---|---|
| Paging of the 128 | memory in each of the four windows; screen 5 or 7; port locked or not |
| ULA | border, speaker |
| Tape | file, block, playing or recording |
| Sound chip, later | tone, volume and noise of the three channels |
| Interface 1, +3, later | whether its ROM is visible; all four windows without ROM |
| CPU | running or paused, speed compared with the real machine |

## Proposal: devices say *what*, the front end decides *how*

A device returns groups of entries. Each entry has a name and one of a few kinds:

| Kind | Example | Could look like |
|---|---|---|
| Text | `C000`: `3` | a line |
| Choice | bank 3 of 0 to 7 | eight boxes, one of them lit |
| Lamp | port locked | a dot, on or off |
| Bar | block 3 of 12 on the tape | a bar |
| Color | border | a patch of this color |

- The front end knows these five kinds and no machine. A new device needs no change in the page.
- **Much exists already.** `Device::list_registers` gives names and numbers (`paging.bank`), and the layout says which memory is where. A first version can show both for every machine,
  without any code for a platform. The kinds come second, as a new method of `Device` with an empty default.
- The group *Visible memory* in VS Code uses the same layout.

## How it gets into the page

    page  --> GET /status, about twice per second
          <-- JSON: the groups, and a number that grows with each change

- **Only if somebody looks:** the page asks only while its panel is open and the tab is visible. The machine collects the data only if the last question is less than a few seconds old.
  So the emulator stays as fast as now when nobody looks.
- **Between two threads:** the web server must not touch the machine. The machine puts a copy into the `Exchange` at the end of a frame, as it does with the picture.
- **While the debugger has paused the machine**, no frames end. The copy is made at the stop and after each command, as with the picture.
- `/status` gets the same check as `/frames`, so that a foreign web site cannot read it.
- **A local front end** calls the Rust function directly and needs no JSON.

## To discuss

1. Is the panel beside or below the picture, and is it open at the beginning?
2. Only showing, or also changing, such as a click on another bank? Proposal: only showing at first.
3. Does the panel also belong into the tab in VS Code, or is the group in *Variables* enough there?
4. JSON: `serde_json` is allowed only in `zedex`, which speaks with VS Code. Use it from there, or write these few lines by hand?
5. Is twice per second right?

## Steps

1. `GET /status` with memories and registers, a plain table in the page. *Exit:* `out 7FFD 14` in the console changes the table.
2. The kinds of entries, for paging, ULA and tape. *Exit:* a test machine without a Spectrum shows its device, too.
