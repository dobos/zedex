# Third-party files

Not our code. One directory per item. Files are unmodified unless noted. Used for testing only;
nothing here goes into our ROM.

| Directory | What | Source | License |
|---|---|---|---|
| `zexall/` | Z80 instruction exercisers: `zexdoc.com` (documented flags), `zexall.com` (all flags), with sources | <https://github.com/agn453/ZEXALL>, branch `main` | GPL v2, see `LICENSE` |
| `spectrum-roms/` | Original ROMs, 16K each: `48.rom` (16K and 48K), `128-0.rom` and `128-1.rom`, `plus2-0.rom` and `plus2-1.rom`, `plus3-0.rom` to `plus3-3.rom` (also +2A); and `if1-2.rom`, 8K, the second edition of the ROM of Interface 1. Interface 2 has no ROM | Debian package `spectrum-roms` 20081224-5 (non-free) | Copyright Amstrad, see `copyright`. Not committed to git |
| `spectrum-rom-disassembly/` | *The Complete Spectrum ROM Disassembly* by Ian Logan and Frank O'Hara as a file for SkoolKit, `rom.skool`, edited by Richard Dymond. `rom.asm` is made from it by `scripts/build_rom_names.py`, which also writes `spectrum-roms/48.dbg` | <https://github.com/skoolkid/rom>, commit `704a61c`, directory `sources` | None stated; copyright Amstrad, Logan and O'Hara, Dymond. Not committed to git |
| `spectrum-games/` | Games as TAP files, to try the emulator | Added by the owner | Copyrighted. Not committed to git |
| `z80-tests/` | 10 test cases for each of 1604 opcodes, `instruction-tests.txt`. Shortened and converted, not the original files | <https://github.com/SingleStepTests/z80>, by `scripts/fetch_instruction_tests.py` | MIT, see `LICENSE` |

Each line of `instruction-tests.txt` is one case, with fields separated by `;`: name,
registers before, memory before, registers after, memory after, bus address in each T-state,
port accesses (`port:value:direction`). The script lists the order of the registers.

Downloaded 2026-12-25, the disassembly 2026-12-26, all ROMs but `48.rom` 2026-12-31. SHA-256:

```
6e2da55147a04f28d303d5da6a1e6b771557ac244653590a0f24a2d39c8537e8  zexall/zexall.com
34923a7ed82285d3038b2d54bd64899e12173eebb61f9d07b4fc72e78af2ae8f  zexall/zexdoc.com
d55daa439b673b0e3f5897f99ac37ecb45f974d1862b4dadb85dec34af99cb42  spectrum-roms/48.rom
3ba308f23b9471d13d9ba30c23030059a9ce5d4b317b85b86274b132651d1425  spectrum-roms/128-0.rom
8d93c3342321e9d1e51d60afcd7d15f6a7afd978c231b43435a7c0757c60b9a3  spectrum-roms/128-1.rom
51dc881d1d3e8242972390224e7cfd8650987d9a620e086aca9dfdf6988fcbf1  spectrum-roms/plus2-0.rom
ae6d95f1e6d16c3d1c947b77e6087952f3204b7930c6cadae3769289a1f5a1b9  spectrum-roms/plus2-1.rom
841d54545c743a7202fb9b068534ed906a08cc657a19955ae20a8de5af8ab185  spectrum-roms/plus3-0.rom
6d6ccab28f255b01c8cd89ceab9e7b60247f4610471118092f290f6c7768b7e3  spectrum-roms/plus3-1.rom
c5590212a269117657ce611acbac582e41e9db87dc78db480da2615e413b2da6  spectrum-roms/plus3-2.rom
8ec5cb9fd7ec24a041800314bb5a2c99be02f7e50745194eb649ed6d9085bd1f  spectrum-roms/plus3-3.rom
ad392df2bd366a3412f186240a40dd6fd2750c96a1779ffae77cf10aa1faf7ee  spectrum-roms/if1-2.rom
0dfcf5482eb4e2e196dc263b864e20805393b9dd42e9bf3141106eb8a023231f  spectrum-rom-disassembly/rom.skool
```
