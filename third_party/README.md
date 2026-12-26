# Third-party files

Not our code. One directory per item. Files are unmodified unless noted. Used for testing only;
nothing here goes into our ROM.

| Directory | What | Source | Licence |
|---|---|---|---|
| `zexall/` | Z80 instruction exercisers: `zexdoc.com` (documented flags), `zexall.com` (all flags), with sources | <https://github.com/agn453/ZEXALL>, branch `main` | GPL v2, see `LICENSE` |
| `spectrum-roms/` | Original ZX Spectrum 48K ROM, `48.rom` | Debian package `spectrum-roms` 20081224-5 (non-free) | Copyright Amstrad, see `copyright`. Not committed to git |
| `spectrum-rom-disassembly/` | *The Complete Spectrum ROM Disassembly* by Ian Logan and Frank O'Hara as a file for SkoolKit, `rom.skool`, edited by Richard Dymond. `rom.asm` is made from it by `scripts/build_rom_names.py`, which also writes `spectrum-roms/48.dbg` | <https://github.com/skoolkid/rom>, commit `704a61c`, directory `sources` | None stated; copyright Amstrad, Logan and O'Hara, Dymond. Not committed to git |
| `spectrum-games/` | Games as TAP files, to try the emulator | Added by the owner | Copyrighted. Not committed to git |
| `z80-tests/` | 10 test cases for each of 1604 opcodes, `instruction-tests.txt`. Shortened and converted, not the original files | <https://github.com/SingleStepTests/z80>, by `scripts/fetch_instruction_tests.py` | MIT, see `LICENSE` |

Each line of `instruction-tests.txt` is one case, with fields separated by `;`: name,
registers before, memory before, registers after, memory after, bus address in each T-state,
port accesses (`port:value:direction`). The script lists the order of the registers.

Downloaded 2026-12-25, the disassembly 2026-12-26. SHA-256:

```
6e2da55147a04f28d303d5da6a1e6b771557ac244653590a0f24a2d39c8537e8  zexall/zexall.com
34923a7ed82285d3038b2d54bd64899e12173eebb61f9d07b4fc72e78af2ae8f  zexall/zexdoc.com
d55daa439b673b0e3f5897f99ac37ecb45f974d1862b4dadb85dec34af99cb42  spectrum-roms/48.rom
0dfcf5482eb4e2e196dc263b864e20805393b9dd42e9bf3141106eb8a023231f  spectrum-rom-disassembly/rom.skool
```
