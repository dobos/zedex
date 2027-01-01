# Front end: the window to the emulator

Status: **a milestone of its own, for later** (owner, 2027-01-01, D324). First the ZC compiler. Nothing here is built or decided. Related: [display](display.md), [sound](sound.md), [device status](device_status.md).

## What belongs to it

| | What | State |
|---|---|---|
| 1 | Typing loses keys | cause found, see below |
| 2 | Better transport of the picture | ideas below |
| 3 | Status of the devices, the "lamps" | [draft](device_status.md), to be reviewed |
| 4 | Sound | [draft](sound.md), to be reviewed |
| 5 | A local program instead of the browser | question, see below |
| 6 | Look of an old television, more colors | depends on 5 |

Sound into a WAV file, step 1 of the draft, needs no front end. The ROM kernel only needs this part.

## Typing loses keys

**Double letters disappear.** Measured on 2027-01-01 with the 48K and its ROM: key events sent to the page's address, and the text read from the screen.

| Letters | Each held | `REM hello all good boys too` arrives as |
|---|---|---|
| every 0.30 s | 0.10 s | complete |
| every 0.10 s | 0.07 s | `REM helo al god boys to` |
| every 0.10 s | 0.13 s, so they overlap | the same |
| every 0.06 s | 0.04 s | the same |

Different letters always arrived. The ROM has to see a key released for some frames before it takes the same key again. `key_player.rs` only makes sure that a key is *held* for 2 frames.

**Idea:** it also keeps a key released for some frames before the same key is pressed again. How many depends on the ROM, so the keyboard of the machine should say it. Typed text then arrives a little later, but complete.
Not tested: a real browser, symbols that need several strokes, and other ROMs.

## The picture

Today, the pictures are not PNG files. `/frames` is one response that never ends, with packed pixels: at most 38 KB for a picture, 2 MB per second. Pictures that do not change are not sent. PNG is only for `screenshot`.

- **Weak point:** over a slow connection, old pictures wait in the buffers of the network, so the delay grows.
- **Only what changed:** the rows that differ from the last picture. Most pictures of a Spectrum differ in few rows.
- **The page confirms each picture,** and the emulator sends the next one only then, always the newest. So nothing can pile up.
- Video formats such as H.264 blur single pixels and need a large library. Not proposed.

## Browser or local program

The question of the owner: Electron or something similar, and is it good enough for hardware acceleration, effects of a television tube and modern color modes?

| | Page in the browser | Electron | Program with the GPU, in Rust |
|---|---|---|---|
| Graphics card | yes, WebGL | the same: it contains Chrome | yes |
| Tube effects as shaders | yes | the same | yes |
| Works over SSH and in the tab of VS Code | yes | no, or with the same transport as now | no, or as now |
| Delay of keys, picture and sound | largest | smaller only if it does not use the network | smallest |
| Size, parts from others | none | very large; npm | some libraries |

- **Electron shows nothing that the browser cannot show.** It adds a window of its own.
- **Proposal:** write the effects as shaders for the page first. They then work in the browser, in VS Code, and in Electron if it comes. A program in Rust is worth it only if the delay or the colors turn out to be a problem.
- **To look up before deciding:** what browsers can do with more than 8 bits per color and with brightness above white (HDR). This is the only point where a program of our own may be necessary.
- Modern color modes also need other frames: today a picture has a palette of up to 256 colors.
