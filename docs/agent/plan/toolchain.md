# Assembler and ZC compiler

Status: draft for discussion. Syntax here is illustrative, not final.

Both tools are written in Rust.

## Pipeline

    .zc files -> zcc -> one .asm file -> zxasm -> .bin + .sym + .lst

- The compiler emits readable assembly with source lines as comments.
- **No linker or object files.** The ROM is one small program, so it is compiled whole.
  This also lets the compiler drop unused functions and share variable storage.

## Assembler

- Standard Zilog mnemonics plus the common undocumented ones (`IXH`, `SLL`).
- Labels, local labels, constant expressions, `ORG`, `DB`/`DW`/`DS`, `INCLUDE`,
  `INCBIN`, conditionals, simple macros.
- Separate ROM and RAM sections. The RAM section only reserves addresses.
- Errors on overflow of a section, a byte value or a relative jump.
- A relaxed jump form that becomes `JR` when in range and `JP` otherwise.
- The symbol file carries source lines, so the debugger can show ZC source.

## ZC language

What it keeps from C: functions, `if`/`while`/`for`/`switch`, structs, arrays,
pointers, the usual operators, declarations and comments.

| Area | Proposal | Why |
|---|---|---|
| Types | `u8 i8 u16 i16`, pointers, arrays, structs; no float or 32-bit | Matches the CPU |
| Arithmetic | `u8 + u8` stays 8-bit unless widened by a cast or the target type | C's promotion to `int` is costly on a Z80. A deliberate difference from C |
| Locals | Static addresses, not stack frames | `LD HL,(nn)` is 16 T-states and 3 bytes; the same load through IX is 38 and 6 |
| Recursion | Rejected unless the function is marked `recursive` | Follows from static locals. Marked functions save their locals on the stack |
| Storage sharing | Functions that are never active together share local storage | Whole-program call graph makes this safe; interrupt code is kept separate |
| Arguments | First few in registers (`A`/`HL`, `DE`, `BC`), result in `A` or `HL` | Small, fast calls |
| Data | `const` goes to ROM. Initialised RAM variables are an error | ROM code must set up RAM explicitly |
| Placement | A variable or function can be fixed at an address | Reset vectors, display file, system variables |
| Preprocessor | `include`, constants, `if` on constants; no macros | Keeps the compiler small |

Calls through function pointers hide the call graph. A function whose address is taken
is therefore treated as callable from any indirect call site of the same type.

## Inline assembly

- `asm { ... }` blocks use normal assembler syntax and can name ZC variables,
  constants, functions and struct offsets directly. Static locals make this simple:
  every variable is a label.
- A block is assumed to destroy all registers unless it declares what it changes.
- `naked` functions have no generated entry or exit code.
- Parameters can be bound to registers, so an assembly routine is called like any
  other function.
- `RST` instructions can be assigned to chosen functions: one byte per call, not three.

## Compiler internals

Lexer, parser to syntax tree, type check, simple intermediate code, code generation,
peephole pass. Optimise for size first. Better register use comes after the tests pass
and only where the size report shows a gain.

## Testing

- Assembler: opcode table against an independent assembler; expected-error cases.
- Compiler: small programs run in the emulator in flat memory mode, with results
  checked in memory; expected-error cases.
- Size: record the size of a fixed set of programs, to notice regressions.
