# Coding style: Rust (host tools)

Applies to the emulator, assembler and cross compiler.

## Naming

- Types (structs, enums, traits) are nouns: `Machine`, `TapePlayer`. Verbs are allowed
  only in rare cases where the thing is itself an action, such as the commands of a
  network protocol: `Step`, `Reset`.
- Our own functions start with a verb: `read_memory`, not `memory_read`.
- Standard Rust names follow the Rust standard: `new`, `from_...`, `to_...`, `as_...`,
  `into_...`, and methods required by standard traits. Any other exception needs the
  owner's agreement first.
- Functions and variables use `snake_case`, types `PascalCase`, constants `UPPER_CASE`.
- Avoid abbreviations: `address`, not `addr`. Hardware names count as words: `cpu`, `ula`,
  `rom`, `ram`, `pc`, `hl`. The style checker keeps the list.

## Documentation comments

Written with `///` in Markdown, in this order:

1. **Summary**: one short sentence. For a function it is imperative and says what the
   function does: "Read one byte from memory." For a type it is a statement: "A tape
   player drives the EAR input from a tape image."
2. **`# Arguments`**: one line per argument, if there are any.
3. **`# Returns`**: if the function returns a value. **`# Errors`**: if it can fail.
4. **`# Details`**: only if needed. Brief, in plain words, without internal jargon.

The headings are fixed so that scripts can check them.

## Layout

- `rustfmt` decides the layout, with a line width of 80, so that files fit side by
  side on screen. Lines it cannot break, such as long strings, may run slightly over. It
  indents with 4 spaces, puts
  opening brackets on the same line and writes `} else {` on one line.
- Use of new lines and blank lines: to be specified by the owner.

## Code

- Prefer simple code: no `unsafe`, no macros of our own, and advanced generics or
  lifetimes only when there is no simpler way.
- Intended wraparound is written out (`wrapping_add`), never left to build settings.

## Tests

    src/parser/files.rs             code only
    tests/unit/parser/test_files.rs its unit tests
    tests/grammar.rs                an integration test

- **Unit tests** test one module, also its private functions. They are in `tests/unit`, with the same directories as in `src` and `test_` in
  front of the file name. For `lib.rs` it is `test_lib.rs`, for `debugging/mod.rs` it is `test_debugging.rs`.
- The source file ends with the path to its tests, which makes them a part of the module:

      #[cfg(test)]
      #[path = "../../tests/unit/parser/test_files.rs"]
      mod tests;

- **Integration tests** use a crate from outside, only what is `pub`. They are directly in `tests` and named after their topic, without `test_`.
- Unit tests must not be directly in `tests`: Cargo builds each file there as a program of its own, which cannot use private functions.
- `scripts/check_style.py` finds tests in `src`, wrong paths, and files in `tests/unit` that no source file names. Cargo would leave those out silently.

## Example

    /// A memory map holds the ROM and RAM of a 48K Spectrum.
    pub struct MemoryMap {
        rom: [u8; ROM_SIZE],
        ram: [u8; RAM_SIZE],
    }

    impl MemoryMap {
        /// Write one byte to memory.
        ///
        /// # Arguments
        /// * `address` - Address to write, 0x0000 to 0xFFFF.
        /// * `value` - Byte to store.
        ///
        /// # Returns
        /// True if the byte was stored, false if the address is in ROM.
        ///
        /// # Details
        /// Writing to ROM changes nothing, as on the real machine.
        pub fn write_memory(&mut self, address: u16, value: u8) -> bool {
            let index = usize::from(address);
            if index < ROM_SIZE {
                return false;
            }
            self.ram[index - ROM_SIZE] = value;
            true
        }
    }

## Checking

- `cargo fmt --check`: layout.
- The Rust compiler and `clippy`: naming case, missing documentation.
- Python scripts in `scripts/`: verb first, abbreviations, and the order and completeness
  of documentation sections. Whether a type name is a noun is checked in review.
