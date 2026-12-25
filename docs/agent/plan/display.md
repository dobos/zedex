# Display, keyboard and terminals

Status: agreed in outline on 2026-12-25; the steps at the end wait for the owner's go-ahead.

## Two kinds of output

| Machine | Output | Shown by |
|---|---|---|
| Graphics (Spectrum) | frames | web browser; PNG; later a GPU window |
| Character generator chip (TRS-80, Kaypro II) | frames | the same |
| Serial terminal (CP/M machine) | bytes from a UART | the user's own terminal program over TCP |

No terminal emulator is written. A browser terminal is optional: a page that loads `xterm.js`
from a CDN. It needs no npm, but an internet connection. Its licence is to be checked then.

### Characters or pixels

Machines with a character generator are drawn in the emulator, with their character ROM:

- Their graphics symbols are missing from most browser fonts.
- The browser needs no code for a particular machine.
- Sending characters would save little. A TRS-80 screen has 1 KB of characters and 9 KB of
  one-bit pixels, and nothing is sent while the screen does not change.

Such a device can offer its text as well, for tests and for copying.

Character ROMs are not part of our repository. The owner supplies them, as with the 48K ROM.
No direct source has been found yet; fonts that copy the TRS-80 characters exist.

## Interfaces in `emulator`

They name no machine.

| Interface | Contents |
|---|---|
| Frame, from any video device | width, height, shape of a pixel, palette of up to 256 colours, one palette index per pixel |
| Key event, to any keyboard device | key of a modern keyboard, pressed or released |
| Bytes, both ways | Designed together with the UART, not before |

- The device chooses size, colours and frame rate, and may change them while running.
- Each keyboard device translates modern keys to its own, such as Shift to CAPS SHIFT.
- **A video device owns the memory it displays.** On the 48K Spectrum the ULA has the RAM at
  `4000-7FFF`, as in the real circuit. It then sees each access with its time. That is what
  contention and exact drawing need later, and no other device needs access to its memory.
- Key events take effect at a T-state, so a run can be repeated exactly.

## Web display

A crate `web_display` with a small HTTP server on the TCP sockets of the standard library.
No external library. `machine_driver` connects it to the machine, so every machine has it.

    browser <-- GET /        the page: a canvas and a little JavaScript
            <-- GET /frames  a response that never ends, one frame after another
            --> POST /keys   key events

- `--display web` starts it, `--display-port N` sets the port (default 8048).
- Listens on `127.0.0.1` only. From another computer: port forwarding of VS Code, or
  `ssh -L 8048:127.0.0.1:8048 SERVER`.
- Requests with a foreign `Host` or `Origin` are refused, so that other web pages cannot press
  keys.
- Pixels are packed to the fewest bits that the palette allows. A Spectrum frame of 320 x 240
  has 38 KB, so 50 per second need at most 2 MB/s. Unchanged frames are not sent. Sending only
  changed rows can follow if needed.
- The server keeps only the newest frame. A slow browser misses frames; the machine never waits.
- The page releases all keys when it loses the focus.
- While the debugger has paused the machine, the page shows the current screen.

A later GPU window can use the frames in the same process, or read `/frames` from another
computer.

## Speed

With a display, the machine runs at real speed: after each frame it waits until the time of the
host has caught up. Without one, it runs as fast as possible, as before. Waiting never changes
the results, only how long they take.

## Limits at first

- The picture is drawn once per frame. Effects that change colours or the border while the
  picture is drawn come with contention.
- Over a network the picture is not perfectly smooth, and keys have a small delay.

## Steps

Each step ends with something the owner can try.

1. **Frames and the ULA.** Frame interface; ULA with its RAM, frame interrupt and border.
   Screenshots show the border: 320 x 240 instead of 256 x 192.
   *Test:* the ROM counts frames in `5C78`; `BORDER` colour appears in the PNG.
2. **Keyboard.** Key events, the keyboard port, and the debugger tools `press KEY...` and
   `type TEXT`. They run the machine for as long as the keys take.
   *Test:* the original ROM executes a typed BASIC line.
3. **Web display**, picture only, with real speed.
   *Test:* the copyright screen in the browser, together with `zdb`.
4. **Keyboard in the browser.**
   *Test:* typing BASIC in the browser.
5. **Contention**, and drawing in step with the beam. Then sound and tape.
