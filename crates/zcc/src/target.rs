//! What the general part of the compiler has to know about the processor.
//!
//! Sizes, which registers there are, what is shorter, and how a function
//! becomes code. All that belongs to a certain processor is in a module of its
//! own, `z80`. The general part only uses the names from here, never a number
//! or an instruction that it knows itself (D301).

/// How many bytes one thing can have at most. With one more, it would fill the
/// whole memory.
pub const MAXIMUM_SIZE: i64 = MEMORY_SIZE - 1;

/// How many addresses there are.
pub const MEMORY_SIZE: i64 = 1 << (8 * POINTER_SIZE);

mod z80;

/// The character for `\n` in a string of the program.
pub use zedex::platform::spectrum::rom::LINE_END as TEXT_LINE_END;

pub use z80::assembly::{
    AssemblyReading, describe_frame_operand, read_assembly,
};
pub use z80::costs::{is_buffer_smaller, is_callback_function_shorter};
pub use z80::generator::{generate_function, is_function_needed};
pub use z80::instructions::Code;
pub use z80::verifier::{CodeMistake, describe_contents, verify_code};
pub use z80::writer::{
    Fault, find_assembly_source, find_insertion_source, find_start,
    write_program,
};
pub use z80::{
    ADDRESS_TYPE, CALLBACK_HEAD_SIZE, CALLBACK_SIZE, KEPT_REGISTERS,
    POINTER_SIZE, RESULT_REGISTERS, find_register, list_registers,
};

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

/// A register is a place in the processor that can have a value.
#[derive(Debug, PartialEq, Eq)]
pub struct Register {
    /// How the source writes it.
    pub name: &'static str,
    /// How much it holds. Nothing if no value of ZC fits.
    pub width: Option<Width>,
    /// Who can use it.
    pub usage: Usage,
    /// The parts of the processor that it consists of, one bit for each.
    /// Registers with a common part cannot be used at the same time.
    pub parts: u64,
}

impl Register {
    /// Check whether another register shares something with this one.
    ///
    /// # Arguments
    /// * `other` - The other one.
    ///
    /// # Returns
    /// True for `H` and `HL`, and for a register with itself.
    pub fn has_common_part(&self, other: &Self) -> bool {
        self.parts & other.parts != 0
    }
}

/// A width is how much a register holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// True or false.
    Flag,
    /// 8 bits.
    Byte,
    /// 16 bits.
    Word,
}

/// A usage says who can use a register for a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    /// Every function.
    Free,
    /// Only functions whose code is not from the compiler: `extern` and
    /// `naked`. The compiler needs these itself, or they are slow.
    Special,
    /// Nobody. It can only be on the list of `[changes]`.
    Listed,
    /// Nobody, and it can never change.
    Fixed,
}
