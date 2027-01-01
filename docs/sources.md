# Sources

What this project was built with and what it was built on: documents, test data and software. Add every new
source here when it is used.

## Documents

Read for this project:

| Document | Used for |
|---|---|
| [HiSoft C user manual](https://worldofspectrum.org/pub/sinclair/games-info/h/HiSoftC.pdf) (PDF), parts on language differences, preprocessor and error messages | What a C compiler on the Spectrum can do; rules for Small ZC |
| [Disassembly of HiSoft C 1.3](https://github.com/oldcompcz/HiSoft-C), README and parts of the comments | Size, memory layout, names with 8 characters |
| [Magazine reviews of HiSoft C](https://spectrumcomputing.co.uk/zxsr.php?id=8252), 1980s | Background |
| [Oral history panel on the Z80](https://archive.computerhistory.org/resources/text/Oral_History/Zilog_Z80/102658073.05.01.pdf), Computer History Museum, excerpts | How the Z80 was designed |
| [Oral history of Federico Faggin](https://archive.computerhistory.org/resources/text/Oral_History/Faggin_Federico/Faggin_Federico_1_2_3.oral_history.2004.102658025.pdf), Computer History Museum, excerpts | The same |
| Ken Shirriff, [The Z-80 has a 4-bit ALU](https://www.righto.com/2013/09/the-z-80-has-4-bit-alu-heres-how-it.html), excerpts | The same |
| READMEs of [DivTIESUS](https://github.com/mcleod-ideafix/divtiesus), [ZXTeensyIF1](https://github.com/MoSPDude/ZXTeensyIF1), [ZX PicoIF2Lite](https://github.com/TomDDG/ZXPicoIF2Lite) and [zx-spectrum-pico-rom](https://github.com/aldolo69/zx-spectrum-pico-rom) | Running our ROM on a real Spectrum |
| Sinclair wiki, [Contended I/O](https://sinclair.wiki.zxnet.co.uk/wiki/Contended_I/O) and [Contended memory](https://sinclair.wiki.zxnet.co.uk/wiki/Contended_memory) | Ports of the 128 that are slow with a slow bank; delays of the +3: [contention](agent/plan/contention.md) |
| Source of the emulator Fuse, GPL: [specplus3.c](https://github.com/fuse-emulator/fuse/blob/master/machines/specplus3.c), `spectrum.c`, `ula.c` and [timings.c](https://github.com/fuse-emulator/libspectrum/blob/master/timings.c) of libspectrum, parts | Facts about the +3 that the FAQ leaves open: [contention](agent/plan/contention.md), [memory banks](agent/plan/memory_banks.md); no code was taken |
| FAQ of comp.sys.sinclair, [48K ZX Spectrum reference](https://worldofspectrum.org/faq/reference/48kreference.htm) and the 128K reference below | Contention, ports of the 128 and +3, Interface 1: [contention](agent/plan/contention.md), [memory banks](agent/plan/memory_banks.md) |
| [128K ZX Spectrum reference](https://worldofspectrum.org/faq/reference/128kreference.htm), [+3 oddities](https://www.cs.ox.ac.uk/people/ian.collier/Spectrum/+3_oddities.txt) and the [character set](https://en.wikipedia.org/wiki/ZX_Spectrum_character_set), read as search results | What the Spectrum models have in common, in [structure](structure.md) |
| [Installation notes of sjasmplus](https://github.com/z00m128/sjasmplus/blob/master/INSTALL.md) | How to build it; not used in the end |
| Ian Logan and Frank O'Hara, *The Complete Spectrum ROM Disassembly*, Melbourne House 1983, in the [version by Richard Dymond](https://github.com/skoolkid/rom), © 1982 Amstrad, © 1983 Logan and O'Hara, © 2013-2026 Dymond; parts | Names, addresses and registers of ROM routines and system variables in [basic48.inc](../examples/z80/spectrum/basic48/basic48.inc); names of the ROM in the debugger |
| [z88dk](https://github.com/z88dk/z88dk): [spectrum.h](https://github.com/z88dk/z88dk/blob/master/include/arch/zx/spectrum.h), `zxinterface1.h`, parts of `zx_input.h`, `esxdos.h`, `currah.h`, parts of the library for the Spectrum in assembly, parts of its [floating-point library for the ROM](https://github.com/z88dk/z88dk/tree/master/libsrc/math/float/zxmath) by Stefano Bodrato, and the wiki page [CallingConventions](https://github.com/z88dk/z88dk/wiki/CallingConventions) | Comparison with ZC in [zc_discussion](agent/plan/zc_discussion.md); no code was taken |
| Amir Shaikhha, Andrew Fitzgibbon, Simon Peyton Jones and Dimitrios Vytiniotis, [Destination-passing style for efficient memory management](https://simon.peytonjones.org/assets/pdfs/destination-passing-style.pdf) (PDF), FHPC 2017, [doi:10.1145/3122948.3122949](https://doi.org/10.1145/3122948.3122949) | Comparison for [strings in ZC](zc-strings.md): the caller provides the memory for a result, and its size is known before the call |

Known only from the summary of a web search:

| Document | Used for |
|---|---|
| [Open string parameters](https://docwiki.embarcadero.com/RADStudio/Athens/en/Open_String_Parameters_(Delphi)) of Delphi, [argument passing](https://gcc.gnu.org/onlinedocs/gfortran/Argument-passing-conventions.html) of gfortran, [interpolated string handlers](https://learn.microsoft.com/dotnet/csharp/whats-new/tutorials/interpolated-string-handler) of C#, [`fmt::Write`](https://doc.rust-lang.org/alloc/string/../fmt/trait.Write.html) of Rust | Comparison for [strings in ZC](agent/plan/zc_strings.md) |
| [`TryWrite`](https://learn.microsoft.com/dotnet/api/system.memoryextensions.trywriteinterpolatedstringhandler) of C#, [`STRING`](https://www.ibm.com/docs/en/SS6SG3_6.4.0/lr/ref/rlpsstri.html) of COBOL, [`seprint`](https://9fans.github.io/plan9port/man/man3/print.html) of Plan 9, [μfmt](https://github.com/japaric/ufmt) for Rust, [`bufPrint`](https://jlucaso1.github.io/zig-docs-astro/modules/std/fmt/bufPrint) of Zig | Earlier work: strings written piece by piece into a given buffer. See [strings_paper](agent/plan/strings_paper.md) |
| Munksgaard, Henriksen and others, [Memory optimizations in an array language](https://www.futhark-lang.org/publications/sc22-mem.pdf), SC 2022, and the [article about it](https://futhark-lang.org/blog/2022-11-03-short-circuiting.html) | The same: the parts of a joined array are built directly at their final place |
| Character assignment in [g77](https://gcc.gnu.org/onlinedocs/g77/News.html), [discussion about PL/I](https://groups.google.com/g/comp.lang.pl1/c/mkwtUQ8ft4s), [discussion about Zig](https://ziggit.dev/t/what-output-do-you-think-this-has-and-what-do-you-think-it-should-have-wish-it-had/6877), [array temporaries](https://gcc.gnu.org/pipermail/fortran/2008-January/023269.html) of gfortran, [bug 109945](https://gcc.gnu.org/bugzilla/show_bug.cgi?id=109945) of GCC | The same: a target that is also read |
| [Bounded strings](https://www.adaic.org/resources/add_content/standards/05aarm/html/AA-A-4-4.html) of Ada, [string parameters in S7-SCL](https://support.industry.siemens.com/cs/attachments/22506480/S7_SCL_String_Parameterzuweisung_e.pdf) of Siemens, [C++ proposal P1228](https://www.open-std.org/jtc1/sc22/wg21/docs/papers/2019/p1228r1.html), [`-Wformat-truncation`](https://gnu.googlesource.com/gcc/+/refs/heads/releases/gcc-9/gcc/gimple-ssa-sprintf.c) of GCC | The same: strings with a longest size, and what happens to the rest |
| [Trampolines](https://gcc.gnu.org/onlinedocs/gccint/Trampolines.html) in GCC | Code that is written to the stack and passes a hidden value to a function, for `show(name)` with a parameter `str_callback`. Only the idea |
| [JDK-8273914](https://bugs.openjdk.org/browse/JDK-8273914) of Java, [changed order in `StringBuilder.Append`](https://learn.microsoft.com/dotnet/core/compatibility/core-libraries/6.0/stringbuilder-append-evaluation-order) of .NET 6 | The same: when each value of a string is calculated |
| Bagrel and Spiwack, [Destination calculus](https://arxiv.org/abs/2503.07489), OOPSLA 2025; Dybvig, Hieb and Butler, *Destination-driven code generation*, Indiana University, 1990 | The same: theory of destinations |
| Cooper and Kennedy, [Interprocedural side-effect analysis in linear time](https://doi.org/10.1145/53990.53996), PLDI 1988; [`ipa-modref`](https://gnu.googlesource.com/gcc/+/refs/heads/trunk/gcc/ipa-modref.cc) of GCC | The same: which variables a function reads and changes |
| [Overlaying in Keil C51](https://www.keil.com/support/docs/1149.htm) | Local variables at fixed addresses, shared by functions that are never active together; the same idea as [`pinned`](agent/plan/optimizations.md#variables-at-fixed-addresses) |
| Philipp Klaus Krause, [Optimal register allocation in polynomial time](https://link.springer.com/10.1007/978-3-642-37051-9_1), 2013, and its use in [SDCC](https://grok.dragonflybsd.org/source/xref/dports/lang/sdcc/sdcc-4.0.0/src/z80/ralloc2.cc) | Plan for the registers in `zcc` |
| Poletto and Sarkar, [Linear scan register allocation](https://www.cse.iitm.ac.in/~krishna/cs3300/linearscan.pdf), 1999; it cites Chaitin and others, 1981 | The same |
| Steele, Lea and Flood, [Fast splittable pseudorandom number generators](https://doi.org/10.1145/2660193.2660195), OOPSLA 2014 | `SplitMix64`, the random numbers of the tests of `zcc` |
| Chow and Hennessy, *The priority-based coloring approach to register allocation*, 1990, from [lecture notes](https://pages.cs.wisc.edu/~fischer/cs701.f08/lectures/Lecture07.pdf) | The same |
| Fraser, Hanson and Proebsting, [Engineering a simple, efficient code-generator generator](https://www.microsoft.com/en-us/research/?p=150874), 1992 | Plan for choosing instructions in `zcc` |
| Massalin, [Superoptimizer: a look at the smallest program](https://courses.cs.washington.edu/courses/cse501/15sp/papers/massalin.pdf), 1987 | The same |
| [Code in RAM on the STM32](https://community.st.com/s/article/How-to-place-and-execute-STM32-code-in-SRAM-memory-with-STM32CubeIDE), [`ramfunc` of Microchip](https://onlinedocs.microchip.com/oxy/GUID-BE362C91-6400-481F-9D86-10A1C40CA77C-en-US-8/GUID-4B9AE92B-C43D-4D9F-B53C-47501EE4C45B.html) | Placement in compilers for microcontrollers |
| Ken Shirriff, [Why the Z-80's data pins are scrambled](https://www.righto.com/2014/09/why-z-80s-data-pins-are-scrambled.html) | Instruction decoder of the Z80 |
| [Small-C](https://en.wikipedia.org/wiki/Small-C), Wikipedia | Limits of small C compilers |
| [Fonts of the TRS-80](https://kreativekorp.com/software/fonts/trs80), [character ROM of the Kaypro](https://retrocmp.de/kaypro/kay-p13_micro-c.htm) | Later machines with character generators |
| [`PROC` in MASM](https://learn.microsoft.com/en-ie/cpp/assembler/masm/local-masm?view=msvc-170) and [`.proc` in Intel's assembler](https://bh0.physics.ubc.ca/Doc/intel50/ref/proc_dir.htm) | The word `proc` in our assembler |
| [xterm.js from a CDN](https://www.cssscript.com/terminal-emulator-xterm/) | Later machines with a terminal |
| [Amstrad's permission for the ROMs](https://www.github.com/maziac/DeZog/blob/main/documentation/amstrad-rom-permissions.txt) | Use of the original ROM |
| [Zest by Jamie Brandon](https://github.com/jamii/zest), [Zest of ZAP](https://github.com/zaproxy/zest) | Whether the name of our language is taken |

**No other books were read.** Instruction set, timing of the ULA and our description of the original ROM apart
from the names come from the general knowledge of Claude, the AI model that writes the code, and not from a document that could be
named here. They were checked where possible: the CPU with the test data below, and the
registers of ROM routines by calling them in the emulator. Timing of contention is from the FAQ of comp.sys.sinclair, see the table above.

## Test data

Details, versions, licenses and checksums are in [third_party/README.md](../third_party/README.md).

| What | From | Used for |
|---|---|---|
| ZEXDOC and ZEXALL | [agn453/ZEXALL](https://github.com/agn453/ZEXALL) | Tests of the CPU |
| Test cases for each instruction | [SingleStepTests/z80](https://github.com/SingleStepTests/z80) | Tests of the CPU; times in [z80.md](z80.md) |
| ROM of the ZX Spectrum 48K | [Debian package `spectrum-roms`](https://tracker.debian.org/pkg/spectrum-roms) | Tests of the machine |
| ROMs of the 128, +2, +3 and Interface 1 | The same package | The larger models, see [memory banks](agent/plan/memory_banks.md) |
| Games as TAP files | the owner | Trying the emulator |

## Software in our programs

Rust libraries. `Cargo.lock` has all versions, including the libraries that these use themselves.

| Library | Version | License | Used for |
|---|---|---|---|
| [png](https://github.com/image-rs/image-png) | 0.18.1 | MIT or Apache 2.0 | Screenshots |
| [rustyline](https://github.com/kkawakam/rustyline) | 19.0.0 | MIT | Line editing and history in the debugger |
| [serde_json](https://github.com/serde-rs/json) | 1.0.157 | MIT or Apache 2.0 | Messages between VS Code and the debugger |
| [ctrlc](https://github.com/Detegr/rust-ctrlc) | 3.5.4 | MIT or Apache 2.0 | Pausing with Ctrl+C |

The [Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol) is how editors and debuggers talk to each other.

## Software for development

| Program | Used for |
|---|---|
| [Rust](https://www.rust-lang.org) 1.99.1 with Cargo, rustfmt and Clippy, from conda | Building, testing, layout and checks |
| Python 3.15, from conda | Scripts in `scripts/` |
| GCC, from Ubuntu | Linker for Rust |
| Node.js 26 with npm, from conda | Building and testing the VS Code extension |
| [TypeScript](https://www.typescriptlang.org), [esbuild](https://esbuild.github.io), [ESLint](https://eslint.org) with typescript-eslint, [Prettier](https://prettier.io) | Types, one file from all sources, rules and layout of the extension |
| [vsce](https://github.com/microsoft/vscode-vsce) | Packs the extension |
| [vscode-textmate](https://github.com/microsoft/vscode-textmate), [vscode-oniguruma](https://github.com/microsoft/vscode-oniguruma) | Test the colors without VS Code |
| [jsdom](https://github.com/jsdom/jsdom) | Tests the page of the screen viewer without a browser |
| Git | Versions |
| VS Code with rust-analyzer and CodeLLDB | Editor of the owner |
| Claude Code | Wrote the code and the documents, as instructed by the owner |
