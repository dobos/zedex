# Memory contention

Status: **built** for all models. Wanted by the owner on 2026-12-31 (D315); on by default (D316). Related: [memory banks](memory_banks.md), [emulator](emulator.md),
[hardware tricks](hardware-tricks.md).

## What it is

The ULA reads the screen from the same memory chips as the CPU, `4000-7FFF`. While it draws, it stops the clock of the CPU whenever the CPU wants this
memory. The CPU loses 0 to 6 T-states per access, depending on the exact moment.

**Example:** `LD (HL),A` with the program at `61A8` and `HL` = `6590`, started 14,335 T-states after the interrupt. The table says 7 T-states.

| Moment | What happens | T-states |
|---|---|---|
| 14335 | wait for the ULA | 6 |
| 14341 | fetch the instruction | 4 |
| 14345 | wait again | 4 |
| 14349 | write the byte | 3 |
| 14352 | end | **17 instead of 7** |

With the program at `9C40`, only the write has to wait: 9 instead of 7. In the border, or with everything above `8000`, it is always 7.

## The rules

| | 16K, 48K | 128, +2 | +2A, +3 |
|---|---|---|---|
| T-states per line, lines, T-states per frame | 224, 312, 69,888 | 228, 311, 70,908 | as 128 |
| First wait after the interrupt | 14,335 | 14,361 | 14,361 |
| Waits, repeated every 8 T-states | 6 5 4 3 2 1 0 0 | the same | 1 0 7 6 5 4 3 2 |
| Part of a line with waits | 128 T-states | 128 | 130 |
| Slow memory | `4000-7FFF` | banks 1, 3, 5, 7, wherever they are visible | banks 4 to 7 |
| Waits during internal work of the CPU | yes, once per T-state | yes | no |
| Waits at ports | yes, see below | yes | no |

Waits happen in 192 lines of each frame. A port access takes 4 T-states. The ULA can stop the CPU before some of them:

| High byte of the port | Even port (ULA) | Odd port |
|---|---|---|
| `40` to `7F`; on the 128 also `C0` to `FF` while a slow bank is at `C000` | before the 1st and the 2nd | before each of the 4 |
| any other | before the 2nd | never |

The numbers are from the FAQ of comp.sys.sinclair, see [sources](../../sources.md), except for the first wait of the +3. Not certain: some real machines do everything 1 T-state later (the FAQ
says so itself).

**The sources disagree about the first wait of the +2A and +3.** The FAQ says 14,365, but the [Sinclair wiki](https://sinclair.wiki.zxnet.co.uk/wiki/Contended_memory) and the code of the emulator Fuse say 14,361. We follow these two.
Not checked on a real machine. It matters only to programs that count T-states while the picture is drawn.

**The sources disagree about ports from `C000` on the 128.** The FAQ makes only `40` to `7F` slow. The [Sinclair wiki](https://sinclair.wiki.zxnet.co.uk/wiki/Contended_I/O) adds `C0` to `FF`
while a slow bank is visible there. We follow the wiki, because it describes this case and the FAQ does not mention it. Not checked on a real machine. It matters
for example to programs that write to the sound chip at port `FFFD`.

## How it is built

**The CPU does not change.** It tells the bus the address for every access and also for its internal work, and `instructions.rs` compares these
addresses with independent data for each T-state. Only the bus has to add the waits.

- `device.rs`, `device/contention.rs`: a memory range says whether it is slow (`is_contended`). A device can supply a **delay table**: one number for each T-state of a frame, and the
  rule for ports. It also says whether internal work waits, which it does not on the +2A and +3. This names no computer, so it may be in the general part.
- `machine.rs`: the bus keeps a list of slow pages, renewed together with the list of readers and writers. So a slow bank at `C000` works without extra code.
  Before each access to a slow page, it adds `table[clock % frame length]`.
- `device/ula.rs` of the Spectrum builds the table from the numbers of the model, `ULA_48`, `ULA_128` or `ULA_PLUS3`. It belongs to the ULA (owner).
- Option `--contention on|off` for all models, and in Studio. `--ula off` has no contention, because there is no ULA.

## What it changes

Measured, first in an experiment, and the same in the final version:

| | T-states now | With contention | |
|---|---|---|---|
| Original ROM, from the start to the first wait for a key | 5,930,145 | 6,050,490 | +2 % |
| `triangles.zc`, `main` | 5,724,679 | 6,111,284 | +7 % |
| `curves.zc`, `main` | 1,434,575 | 1,535,236 | +7 % |
| `text.zc`, `main` | 895,286 | 957,694 | +7 % |
| `months.zc`, `main` | 412,465 | 473,732 | +15 % |

- **T-states depend on the moment.** The same line can cost 11 one time and 17 the next, if it uses memory below `8000`. The listing still shows the time
  without waits. To compare two versions of a routine, `--contention off` is the better measure.
- **The stack of our ZC programs is slow memory:** `SP` is `7FEE` when `main` of `triangles.zc` returns, just below the program. Every call and every variable on the stack may have to wait. How
  much a stack above `8000` would save is not measured; it is an idea for [optimizations](optimizations.md).
- **The emulator** became about 9 % slower, measured with `--contention off`, where the CPU does the same work as before: from 342 to 313 times the speed of the real machine. With contention
  it is 327 times, because some of the T-states are only waiting.

## Steps (all done)

1. **Delay table and slow pages**, for memory and internal work, 16K and 48K.
   *Exit:* both examples above give 14,352 and 14,344. A test compares 59 kinds of instructions with the table of the FAQ, at all 8 positions of the pattern, with program and data each in slow and in fast memory.
2. **Ports.** *Exit:* the four cases of the table, at all 8 positions.
3. **Option, Studio, documents.** *Exit:* `--contention off` gives exactly the T-states of today; the emulator is at most 15 % slower than now.

The 128 and the +3 were added later: the same test runs with their numbers and with fast and slow banks at `C000`.

## Not part of it

- **Drawing in step with the beam** (stripes in the border, colors that change within a character). It needs the same clock, so it can follow at any time.
- **Floating bus:** reading a port that nobody answers gives what the ULA reads at this moment. A few games use it. Easy after step 1.
- **Length of the interrupt:** 32 T-states in all models. Fuse has 36 for the 128 and +2; the FAQ does not say.
- **Snow** on the screen if `I` points to slow memory.
