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

- Unit tests are in a file of their own: `lexer.rs` ends with `#[cfg(test)] mod tests;`, and the tests are in
  `lexer/tests.rs`. Older files still have them at their end.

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
