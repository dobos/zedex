//! What the general part of the compiler has to know about the processor.
//!
//! Sizes, which registers there are, what is shorter, and how a function
//! becomes code. All that belongs to a certain processor is in a module of its
//! own, `z80`. The general part only uses the names from here, never a number
//! or an instruction that it knows itself (D301).
//!
//! # Registers
//!
//! The source names registers in attributes. The general part knows where a
//! name stands and what it is for, but not what it means. It asks:
//!
//! | Question | Who answers |
//! |---|---|
//! | Is this the name of a register? | `read_register` |
//! | Can this value be there? | `Register::check_cargo` |
//! | Do two of them collide? | `Register::has_common_part` |
//! | Where is a result without `[returns]`? | `find_usual_result` |
//! | Can `[destroys]` or `[restores]` name it? | `Register::check_promised` |
//! | What do these two say together? | `Promise` |
//!
//! `Register` and `Promise` show nothing of what is in them, so nobody outside
//! of a target can depend on it.

/// How many bytes one thing can have at most. With one more, it would fill the
/// whole memory.
pub const MAXIMUM_SIZE: i64 = MEMORY_SIZE - 1;

/// How many addresses there are.
pub const MEMORY_SIZE: i64 = 1 << (8 * POINTER_SIZE);

/// The name of the function that sets the variables in `extern` sections.
pub const INITIALIZER_NAME: &str = "init";

mod z80;

use crate::messages::MessageKind;

/// The character for `\n` in a string of the program.
pub use zedex::platform::spectrum::rom::LINE_END as TEXT_LINE_END;

pub use z80::assembly::{
    AssemblyReading, describe_frame_operand, read_assembly,
};
pub use z80::costs::{is_buffer_smaller, is_callback_function_shorter};
pub use z80::generator::{generate_function, is_function_needed};
pub use z80::instructions::Code;
pub use z80::promise::Promise;
pub use z80::registers::{
    REGISTER_EXAMPLES, Register, find_usual_result, read_register,
};
pub use z80::verifier::{CodeMistake, describe_contents, verify_code};
pub use z80::writer::{
    Fault, find_assembly_source, find_line_source, find_start, write_program,
};
pub use z80::{
    ADDRESS_TYPE, CALLBACK_HEAD_SIZE, CALLBACK_SIZE, INITIALIZER_SOURCE,
    POINTER_SIZE, RESET_ADDRESS,
};

/// A cargo is what a value needs on its way between a function and its caller.
/// Which registers are good for it is a question for the processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cargo {
    /// A place for true or false.
    Truth,
    /// A place for a number or character with so many bytes.
    Number(i64),
    /// A place for an address.
    Address,
    /// A copy of something large in memory.
    Copy,
}

/// A register fault is the reason why a register cannot be what the source
/// wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisterFault {
    /// Which kind of mistake it is.
    pub kind: MessageKind,
    /// What is wrong, for people.
    pub text: String,
}

/// Register examples are attributes with registers that exist, for messages.
#[derive(Debug)]
pub struct RegisterExamples {
    /// Where a parameter is.
    pub register: &'static str,
    /// Where a result is.
    pub returns: &'static str,
    /// What is not valid any more.
    pub destroys: &'static str,
    /// What is still valid.
    pub restores: &'static str,
}

/// String needs are what a string needs that a function asks for. The checker
/// counts them, and the target decides what is better: to write the whole
/// string to a buffer first, or to give it in pieces.
///
/// In pieces, there is a block with values on the stack, and with one place for
/// all pieces that are written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StringNeeds {
    /// How many bytes a buffer for the whole string has.
    pub size: i64,
    /// How many values are in the block.
    pub values: i64,
    /// How many bytes they have.
    pub stored: i64,
    /// How many pieces are written when somebody asks for them.
    pub written: i64,
    /// How many bytes the longest one of them has.
    pub longest: i64,
}

impl StringNeeds {
    /// Add a value in the block.
    ///
    /// # Arguments
    /// * `size` - How many bytes it has.
    pub fn add_value(&mut self, size: i64) {
        self.values += 1;
        self.stored += size;
    }
}

/// Split a number into bytes, in the order in which they are in memory.
///
/// # Arguments
/// * `value` - The number.
/// * `size` - How many bytes it has.
///
/// # Returns
/// The bytes. The lowest one is the first.
pub fn split_number(value: i64, size: i64) -> Vec<u8> {
    (0..size)
        .map(|index| (value >> (8 * index)) as u8)
        .collect()
}

/// Combine bytes from memory to a number.
///
/// # Arguments
/// * `bytes` - The bytes, as `split_number` gives them.
///
/// # Returns
/// The number, without a sign.
pub fn combine_bytes(bytes: &[u8]) -> i64 {
    let bytes = bytes.iter().rev();
    bytes.fold(0, |value, byte| value << 8 | i64::from(*byte))
}
