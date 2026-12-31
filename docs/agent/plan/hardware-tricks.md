# Special hardware behavior

Status: draft for discussion.

Things that Z80 machines do outside the CPU, and how the device interface in
[emulator](emulator.md) supports them. "First session" means the interface has it from the
start. "Prepared" means the interface must not rule it out, but nothing is written until a
device needs it.

| Behavior | Example | Support |
|---|---|---|
| Swap a ROM when an instruction is fetched from a certain address | Interface 1; Beta 128 and DivMMC disk interfaces | First session |
| Different memories for reading and writing the same address | RAM hidden under a ROM | First session |
| Registers of a device placed in memory | Keyboard of the TRS-80; not on the Spectrum | Built (D320), tested with an invented device |
| Several devices on one port, incomplete address decoding | ULA answers every even port | First session |
| Data byte supplied during an interrupt | IM 2 hardware | First session |
| Memory paging by port write, with a lock until reset | Spectrum 128K | Prepared |
| Display taken from another memory page | Spectrum 128K second screen | Built into the ULA; needs paging |
| Signals between devices that bypass the CPU | Tape to the ULA's EAR input; 128K paging to the ULA | Prepared; needed with tape |
| CPU slowed down or held during an access | ULA contention; Interface 1 waiting for a Microdrive | Prepared; needed with contention |
| Non-maskable interrupt from a button, with its own ROM and RAM | Multiface | Prepared |
| Device stops another device from answering a port | Expansion hardware that blocks the ULA | Prepared |
| Unanswered port read returns what the ULA is fetching | "Floating bus", used by a few games | Prepared |
| Device notices the end of an interrupt routine (`RETI`) | Z80 CTC, PIO and SIO chips in CP/M machines | Prepared, through instruction fetch |
| Device takes over the bus and moves memory itself (DMA) | Z80 DMA chip; some disk interfaces | Prepared; wanted later |
| Clock speed changes while running | Turbo add-ons | Only if needed |
| Picture disturbed when register I points to contended RAM | 48K "snow" | Not planned |

## Consequences for the design

- **Memory belongs to the machine** (D319). A device only decides which memory is visible at an address.
  The CPU never knows about paging. Registers in memory are not memory: the device answers each access itself, because
  reading can change it, too.
- **Swapping has exact timing.** A device can act before the byte is fetched (the new ROM
  supplies this instruction) or after it (the next one). Interface 1 needs both.
- **DMA goes through the bus.** A device asks for the bus, the CPU pauses, and the device
  reads and writes memory and ports by the same route as the CPU. ROM swaps, paging and
  contention then apply to it too, and its accesses cost T-states. The bus must therefore
  not assume that every access comes from the CPU. The real CPU gives way after the current
  machine cycle; giving way after the current instruction is accurate enough to start with.
- **Signals are wired by the machine.** Devices do not hold references to each other. The
  machine definition connects a named output of one device to an input of another.
