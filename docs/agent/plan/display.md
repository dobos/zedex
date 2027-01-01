# Display, keyboard and terminals

Status: steps 1 to 4 are done, and contention of step 5. What comes next is collected in [front_end](front_end.md).

## Two kinds of output

| Machine | Output | Shown by |
|---|---|---|
| Graphics (Spectrum) | frames | web browser; PNG; later a GPU window |
| Character generator chip (TRS-80, Kaypro II) | frames | the same |
| Serial terminal (CP/M machine) | bytes from a UART | the user's own terminal program over TCP |

No terminal emulator is written. A browser terminal is optional: a page that loads `xterm.js`
from a CDN. It needs no npm, but an internet connection. Its license is to be checked then.

### Characters or pixels

Machines with a character generator are drawn in the emulator, with their character ROM:

- Their graphics symbols are missing from most browser fonts.
- The browser needs no code for a particular machine.
- Sending characters would save little. A TRS-80 screen has 1 KB of characters and 9 KB of
  one-bit pixels, and nothing is sent while the screen does not change.

Such a device can offer its text as well, for tests and for copying.

Character ROMs are not part of our repository. The owner supplies them, as with the 48K ROM.
No direct source has been found yet; fonts that copy the TRS-80 characters exist.

## Interfaces in `zemu`

They name no machine.

| Interface | Contents |
|---|---|
| Frame, from any video device | width, height, shape of a pixel, palette of up to 256 colors, one palette index per pixel |
| Key event, to any keyboard device | key of a modern keyboard, or the character it enters, pressed or released |
| Bytes, both ways | Designed together with the UART, not before |

- The device chooses size, colors and frame rate, and may change them while running.
- Each keyboard device translates modern keys to its own, such as Shift to CAPS SHIFT.
- **A video device owns the memory it displays.** On the 48K Spectrum the ULA has the RAM at
  `4000-7FFF`, as in the real circuit. It then sees each access with its time. That is what
  contention and exact drawing need later, and no other device needs access to its memory.
- The ULA copies its display memory at the end of each frame and draws the picture only when
  someone asks for it. Drawing every frame would slow down fast runs.
- Key events take effect at a T-state, so a run can be repeated exactly.

## Screenshots

| Command | Shows | Belongs to |
|---|---|---|
| `screenshot FILE` | last frame of the video device, with border: 320 x 240 on the Spectrum | `zemu`, for every machine |
| `dumpscreen FILE [ADDRESS]` | memory decoded as a Spectrum screen, without border: 256 x 192. Default address `4000` | tool in `target/platform/spectrum` |

Only the finished frame is generic. The layout of video memory stays in the crate of the machine.
Both commands use the same Spectrum decoder.

`dumpscreen` works without a ULA and shows pictures that are not on display. On the 128K it will
also take a RAM bank, because that machine has two screens, in banks 5 and 7, and the ULA shows
only the one selected through port `7FFD`.

## Running without the ULA

`spectrum48 --ula off` builds the machine as it was before the ULA: one RAM block at
`4000-FFFF`, no interrupts, no keyboard. `screenshot` then reports that there is no video device,
and the option `--screenshot` saves the memory as `dumpscreen` does. The default is `--ula on`.

## Spectrum 128K, later

Any RAM bank can also appear at `C000`, so the ULA cannot own a fixed address range. There, the
ULA and the memory paging are one device that holds all banks.

## Web display

A module `zemu/src/host/display/web.rs` with a small HTTP server on the TCP sockets of the standard library.
No external library. `host/display.rs` connects it to the machine, so every machine has it.

    browser <-- GET /        the page: a canvas and a little JavaScript
            <-- GET /frames  a response that never ends, one frame after another
            --> POST /keys   key events

- `--display web` starts it, `--display-port N` sets the port (default 8048).
- Listens on `127.0.0.1` only. From another computer: port forwarding of VS Code, or
  `ssh -L 8048:127.0.0.1:8048 SERVER`.
- Requests under a name other than `localhost`, `127.0.0.1` or `[::1]` are refused, so that a
  foreign web site cannot read the picture. If a request has an `Origin`, it must be the page
  itself, so that no other page can press keys.
- Pixels are packed to the fewest bits that the palette allows. A Spectrum frame of 320 x 240
  has 38 KB, so 50 per second need at most 2 MB/s. Unchanged frames are not sent, except every
  5 seconds to find out whether the browser is still there. Sending only changed rows can follow
  if needed. The format is described in `frame_format.rs`.
- The server keeps only the newest frame. A slow browser misses frames; the machine never waits.
  Frames already in the buffers of the network still arrive, so a slow connection adds a delay.
- While the debugger has paused the machine, the page shows the memory at that moment
  (`draw_picture`), not the last complete frame, which `screenshot` saves.

How the machine reaches it: `Machine` calls a frame observer after each frame. The observer, in
`zemu/src/host.rs` (`observe_frames`), passes on the frame and then waits to keep real
speed. It passes on at most 100 frames per second of the host.

### Keys

- The page only passes on events: key down or up, its place on the keyboard, and its name. All
  translation is in Rust, where it can be tested.
- `zemu/src/host/display/web/browser_keys.rs` turns them into key events for any machine. While a character
  is held, Shift and Control are not passed on: `:` needs Shift in the browser but only SYMBOL
  SHIFT on the Spectrum.
- `zemu/src/host/display/key_player.rs` presses the keys at the end of a frame. Each stays pressed for
  at least 2 frames, because press and release can arrive together over a network.
- A paused machine gets the keys that are held when the next command starts.
- When a browser disconnects, its keys are released.
- A mapping by position, for games, is not built.

A later GPU window can use the frames in the same process, or read `/frames` from another
computer.

## Speed

`--speed real` keeps the speed of the real machine: after each frame, the machine waits until the
time of the host has caught up. After a delay of more than 100 ms, such as a pause, it does not
catch up. `--speed full` never waits. The default is real with a display and full without one.

- The speed applies to everything that runs, including `type`, `basic` and `cycles`. Tools get a
  function that tells them when the user wants to pause, because they can take long.
- Waiting never changes the results, only how long they take.
- At full speed without a display there is no observer, and no picture is drawn unless a command
  asks for one. The owner will develop the ROM this way.
- Real speed needs a video device, because the waiting happens between frames.

### Later: a device sets the pace

Idea of the owner, to be built with the second machine or with sound, whichever comes first. Today the video device sets
the pace without saying so: the machine waits when `Device::get_frame_count` has changed. In other machines it is not
always obvious which component should do it.

- **A device declares that it sets the pace,** and how often. The ULA does so once per frame.
- **The builder of a machine has to choose.** Without such a device, `--speed real` refuses to start and says what is
  missing. A dummy device, a plain timer, serves machines without anything suitable.
- *Proposal:* a method of `Device` with a default, "sets no pace", instead of a trait of its own. The machine keeps
  all devices as `dyn Device` and could not ask them for a second trait.
- *Open:* what happens with several such devices, such as video and sound? Proposal: the machine profile names one.
- Drawing and waiting then become separate: a picture is shown per frame, even if something else sets the pace.

### To discuss: no waiting while a tape loads

Wish of the owner: notice that a program is loading from tape, with the routine of the ROM or one of its own, and stop
waiting meanwhile. Only the real time gets shorter; the program sees the same T-states. **Discuss before building.**
It needs the tape signal of phase 6; blocks served through the ROM take no time already. Questions:

- How is loading recognized, and its end? For example by many reads of EAR while the tape is running.
- Which part belongs to the Spectrum, and what does the pacer offer to it?
- What happens to picture, sound and keys meanwhile, and can the user switch it off?

### Open: sound while the machine is stopped

See the draft in [sound](sound.md). Sound probably has to be silent when the debugger stops the machine, so that it does not make noise. Whether
this is a problem at all is not known yet. The owner thinks about it; to be settled when sound is built.

## Limits at first

- The picture is drawn once per frame. Effects that change colors or the border while the
  picture is drawn come with contention.
- Over a network the picture is not perfectly smooth, and keys have a small delay.

## Steps

Each step ends with something the owner can try.

1. **Frames and the ULA. Done.** Frame interface; ULA with its RAM, frame interrupt and border;
   `--ula off`; `screenshot` from the frame, `dumpscreen` from memory.
   *Test:* the ROM counts frames in `5C78`; a border color set by a program appears in
   `screenshot` but not in `dumpscreen`; with `--ula off` the ROM still boots.
2. **Keyboard. Done.** Key events, the keyboard port, and the debugger commands `press KEY...` and
   `type TEXT`, for every machine with a keyboard. They run the machine for as long as the keys take.
   *Test:* the original ROM executes a typed BASIC line.
   Added: the Spectrum tool `basic LINE`, which finds the keys for keywords. It reads the cursor
   from the variables of the ROM and runs in the emulator, not in `zdb`.
3. **Web display. Done.** Picture only, with real speed.
   *Test:* the copyright screen in the browser, together with `zdb`.
4. **Keyboard in the browser. Done.** By character, not by position.
   *Test:* typing BASIC in the browser.
5. **Contention**, and drawing in step with the beam. Then [sound](sound.md) and tape. Also on the list: [device status](device_status.md) in the page.
