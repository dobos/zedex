//! What a line adds to the program: bytes, and values that become bytes when
//! all names are known.

use crate::expression::Expression;
use crate::messages::{MessageKind, Problem};
use crate::target::TargetValue;

/// A part of an instruction or of data is one or more bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// A byte that is already known.
    Code(u8),
    /// A byte or word that is calculated when all names are known.
    Value(ValueKind, Expression),
}

/// A value kind tells how a value becomes bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueKind {
    /// One byte, with or without a sign.
    Byte,
    /// Two bytes, low byte first.
    Word,
    /// One byte, in a way that only the processor needs.
    Target(TargetValue),
}

/// A jump has a short and a long form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jump {
    /// The code of the short one, if it exists with this condition.
    pub near: Option<Vec<Part>>,
    /// The code of the long one.
    pub far: Vec<Part>,
    /// Where it goes.
    pub target: Expression,
}

impl Part {
    /// Get the size.
    ///
    /// # Returns
    /// The number of bytes.
    pub fn get_size(&self) -> usize {
        match self {
            Self::Value(ValueKind::Word, _) => 2,
            _ => 1,
        }
    }
}

impl From<TargetValue> for ValueKind {
    fn from(kind: TargetValue) -> Self {
        Self::Target(kind)
    }
}

impl ValueKind {
    /// Turn a value into bytes.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `address` - Address of the instruction.
    ///
    /// # Returns
    /// The bytes.
    ///
    /// # Errors
    /// Fails if the value does not fit.
    pub fn encode_value(
        self,
        value: i32,
        address: i32,
    ) -> Result<Vec<u8>, Problem> {
        Ok(match self {
            Self::Byte => {
                vec![check_range(value, -0x80, 0xFF, "a byte")? as u8]
            }
            Self::Word => {
                let word = check_range(value, -0x8000, 0xFFFF, "a word")?;
                (word as u16).to_le_bytes().to_vec()
            }
            Self::Target(kind) => vec![kind.encode_value(value, address)?],
        })
    }
}

/// Check that a value is inside of a range.
///
/// # Arguments
/// * `value` - The value.
/// * `first` - The smallest possible value.
/// * `last` - The largest possible value.
/// * `what` - What it has to be, for the message.
///
/// # Returns
/// The same value.
///
/// # Errors
/// Fails if it is outside.
pub fn check_range(
    value: i32,
    first: i32,
    last: i32,
    what: &str,
) -> Result<i32, Problem> {
    if (first..=last).contains(&value) {
        return Ok(value);
    }
    Err(MessageKind::ValueOutOfRange
        .describe(format!("{value} is not {what}, {first} to {last}")))
}
