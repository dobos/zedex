# The `zc` compiler

## Purpose

Lightweight compiler for Z80 that generated assembly source with sufficient
annotations for debug symbol generation. It also aims to implement optimization
rules. It should be able to provide headers for the existing ROMs including some
BASIC hooks.

## User-facing Features

Runs on x86_64 and generated Z80 assembly only. Standard C with a few simplifications:
- reduced type system
- full pointer support with pointer arithmetic
- function pointers also supported for fast dispatch
- very limited standard library
- has structs but no unions and bitfields
- no typedefs, although it's an open question, see non-integer arithmetic
- supports fixed-size arrays
- no linker, no header files, only extern declarations
- no macros but conditional compilation will be necessary (to support different
  ROMs and configurations)
- only global and function-scope variables
- no variables declared inside blocks
- no nested functions
- #include includes another zc file, no header files
- allow circular imports, report over-declarations

Simplified switch statement
- no fall-through
- require default case

Safety considerations
- assignment is not allowed inside expressions
- increment is a statement, doesn't return a value
- only post-increment is allowed

Prefer register-based operations over memory accesses where possible.
- stack of Z80 is very slow to access
- functions must use registers for parameter passing and return values where possible
- existing ROMs do this extensively
- header files for existing ROMs and BASIC hooks require argument annotations
- new code should follow a convention of register order

GCC-like command-line interface

Support inline assembly
- asm keyword for inline assembly blocks
- same syntax as in our zasm assembler inside a single proc block
- can use variables declared outside
- can use pointers declared outside
- can call C functions declared outside?

## Memory management

Declarative memory placement
- Video RAM is as known location
- Spectrum memory contention causes slow access to certain areas
- Allow declaring memory placement hints for variables and functions
- The assembler already supports this, the compiler should simply rely on the
  assembler, we just need a keyword.

Dynamic memory
- The `zc` compile itself does not care. Additional library or a custom ROM can
  provide the necessary routines.

## Open questions to discuss

Variable scope and lifetime
- local statics sound attractive for small memory and modularity
- for loop variable declarations and their scope

Arithmetics beyond 8-bit integers
- Spectrum ROM has its calculator stacks
- How to efficiently implement 16-bit or 32-bit arithmetic on Z80?
- How to transparently support it from `zc` without macros and magic

## Optimization ideas

Automatic inlining of small functions
- We are very limited in memory
- Maybe allow user to inline small functions by hand
- Compile into asm macro instead of proc?

Prefer registers over the stack
- For ROM extern routines, use hints to specify register for parameters
- Allow the same for compiler-generated functions
- Compiling based on hints might be harder because register might need to be
  shuffled according to instruction availability
- Give feedback on wrong register hints or conflicts to user

Optimize stack usage
- Before function calls, try to minimize stack usage by keeping values in registers
- Identify which registers the current function will still need after a call
- Can we identify what a downstream functions will destroy?
- Reorder instructions to free up registers before a call
- Reuse registers that are no longer needed to reduce stack usage

Memory access is slow but memory is also limited
- Inline small constants
- Evaluate constant expressions at compile time
- Keep strings at one place and tidy

Remove unused variables and functions to save memory

Full pointer arithmetic requires 16 bit addition and subtraction
- what about near pointers?
- can we avoid overflow with near pointers where only 8-bit offsets are used?

# Standard library

## Reusing the spectrum ROM routines

Existing routines from the BASIC ROM that are worth reusing
- print
- graphics? DRAW, CIRCLE
- calculator stack routines
- what do we do with streams?

Can ports be handled as streams of just byte sources/sinks?

## New ROMs

We need some minimal runtime
- print with simplified formatting options
- streams (support tape, microdrive, floppy)

More advanced ideas
- smaller fonts, proportional fonts
- better graphics routines