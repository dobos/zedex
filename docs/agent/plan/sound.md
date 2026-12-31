# Sound

Status: **on the to-do list, draft not reviewed.** Wanted by the owner on 2026-12-31 (D322). Nothing is built. Related: [display](display.md#later-a-device-sets-the-pace), [media](media.md), [device status](device_status.md).

## What makes sound

| Source | Machines | How |
|---|---|---|
| Speaker | all | bit 4 of port `FE`. The program switches it on and off; the times between make the tone |
| Tape output | all | bit 3 of port `FE`, much quieter |
| Tape input | all | the signal of a playing tape. It needs [pulses](media.md), which are not built |
| AY-3-8912 | 128, +2, +2A, +3 | a chip with three tones, noise and an envelope; it goes on playing without the CPU |

**The chip** has 16 registers. `OUT` to `FFFD` selects one, `OUT` to `BFFD` writes it, `IN` from `FFFD` reads it. It only looks at some address lines:
FUSE answers `FFFD` for all ports with A15 = 1, A14 = 1, A1 = 0, and `BFFD` for A15 = 1, A14 = 0, A1 = 0
([source](https://sources.debian.org/src/fuse-emulator/1.5.7%2Bdfsg1-4/peripherals/ay.c)). Its clock is half of that of the CPU
([source](https://scratchpad.fandom.com/wiki/AY-3-8912(a))), so 1.7734 MHz. The volume steps are not even; a table has to be found.

## From the machine to the ear

    device --> samples of one frame --> mixer --> WAV file
                                             --> GET /sound --> browser

- **Exact times are there already:** every device gets the T-state of each `OUT`. The speaker is a list of changes; a sample is the average over its time, some 73 T-states at 48 kHz.
  Taking only the state at one moment would give wrong tones.
- **A generic interface:** a device fills samples for a span of time. The mixer adds them. It knows no Spectrum.
- **Amount:** 48,000 samples of 16 bits per second are 96 KB/s, little compared with the pictures.
- **Not by polling.** Sound must not have gaps, so it needs a stream like `/frames`. This differs from the [device status](device_status.md).
- **A local front end** takes the samples from the mixer directly.

### In the browser

- The browser only starts sound after a click or a key ([Chrome](https://developer.chrome.com/blog/web-audio-autoplay)). The page needs a button for the sound, which also switches it off.
- `AudioWorklet` plays samples in a thread of its own. It works only in secure pages ([MDN](https://developer.mozilla.org/docs/Web/API/AudioWorklet)). `localhost` should count as one; to be tried, also with the tab in VS Code.
- **The tab in VS Code** shows our page in a frame. Such a frame needs `allow="autoplay"`. Nothing was found about VS Code itself, so this is the largest unknown.

### Speed

- Sound makes sense only with `--speed real`. At full speed, only the WAV file is useful.
- The clocks of the machine and of the sound card differ a little. A buffer of about 0.1 s hides short delays; if it slowly fills or empties, single samples are left out or repeated.
- So the sound comes a little later than the picture. Over SSH, the buffer has to be larger.
- The pace stays with the video device at first. A device that sets the pace is an idea of its own, see [display](display.md#later-a-device-sets-the-pace).

## To discuss

1. What happens when the debugger stops the machine? Proposal: silence at once, because a tone that goes on is annoying.
2. Is sound on or off at the beginning?
3. The sound of loading: wanted, once pulses exist?
4. One channel or stereo? The 128 has one; the owners of some clones and modified machines know stereo.
5. Is a library allowed for a local front end? Rust has no sound in its standard library.

## Steps

Each can be tested without the next.

1. **Speaker into a WAV file**, with a command such as `sound record FILE`. *Exit:* `BEEP 1,0` gives 261.6 Hz, measured by a test.
2. **Speaker in the browser**, then in the tab of VS Code. *Exit:* the owner hears `BEEP 1,0`, also over SSH.
3. **Sound chip**, first into the WAV file. *Exit:* `PLAY "cde"` in 128 BASIC; a test for tone, noise and envelope each.
4. Volume of the sources against each other, and the tape output.

**First:** step 1 needs no browser, so mistakes in the sound cannot be confused with those of the transport.
