//! The Z80.
//!
//! `operand` reads registers, conditions and memory, `instruction` has the
//! machine code, and `timing` the T-states. `effects` says what each
//! instruction reads and changes; the compiler `zcc` needs it to know what is
//! still in a register.

pub mod effects;
pub(super) mod instruction;
pub(super) mod operand;
pub(super) mod timing;

use std::ops::RangeInclusive;

use crate::expression::Expression;
use crate::lexer::{Token, split_list};
use crate::messages::{MessageKind, Problem};
use crate::part::{Jump, Part, ValueKind};
use instruction::encode;
use operand::Operand;

/// How many addresses there are.
pub const MEMORY_SIZE: i32 = 0x10000;

/// How far `JR` reaches, counted from the instruction behind it.
pub const NEAR_DISTANCES: RangeInclusive<i32> = -128..=127;

/// How many bytes `JR` has.
pub const NEAR_JUMP_SIZE: i32 = 2;

/// What the user reads if a `jump` cannot be a short one.
pub const FAR_JUMP_WARNING: &str = "the target is too far for JR, so this \
                                    jump is a JP; write JP if that is \
                                    intended";

/// Parse an instruction.
///
/// # Arguments
/// * `name` - Its name in upper case.
/// * `tokens` - Tokens of its operands.
///
/// # Returns
/// The instructions, more than one for `PUSH BC,HL`.
///
/// # Errors
/// Fails if an operand is wrong or the Z80 has no such instruction.
pub(crate) fn parse_instruction(
    name: &str,
    tokens: &[Token],
) -> Result<Vec<Vec<Part>>, Problem> {
    let operands = parse_operands(tokens)?;
    let is_stack = matches!(name, "PUSH" | "POP");
    let instructions = if is_stack && operands.len() > 1 {
        operands
            .chunks(1)
            .map(|operand| encode(name, operand))
            .collect()
    } else {
        encode(name, &operands).map(|parts| vec![parts])
    };
    let instructions: Vec<Vec<Part>> = instructions.ok_or_else(|| {
        MessageKind::UnknownInstruction
            .describe(format!("the Z80 has no {name} with these operands"))
    })?;
    let is_text = |operand: &Operand| {
        matches!(operand, Operand::Value(Expression::Text(..)))
    };
    let is_address = |part: &Part| {
        matches!(part, Part::Value(ValueKind::Word, Expression::Text(..)))
    };
    if operands.iter().any(is_text)
        && !(name == "LD" && instructions.iter().flatten().any(is_address))
    {
        return Err(MessageKind::WrongTextOperand.describe(
            "a text is only possible with LD and 16 bits, as in \
             LD HL,\"text\"; a character has single quotes",
        ));
    }
    Ok(instructions)
}

/// Parse the operands of `jump`, which becomes `JR` or `JP`.
///
/// # Arguments
/// * `tokens` - Tokens behind the word: a target, perhaps with a condition
///   before it.
///
/// # Returns
/// The jump.
///
/// # Errors
/// Fails if an operand is wrong or there is no such jump.
pub(crate) fn parse_jump(tokens: &[Token]) -> Result<Jump, Problem> {
    let operands = parse_operands(tokens)?;
    match (operands.last(), encode("JP", &operands)) {
        (Some(Operand::Value(target)), Some(far)) => Ok(Jump {
            near: encode("JR", &operands),
            far,
            target: target.clone(),
        }),
        _ => Err(MessageKind::IncompleteStatement.describe(
            "jump needs a target, and can have a condition before it, \
             as in jump NZ,loop",
        )),
    }
}

/// Build a jump that reaches the whole memory.
///
/// # Arguments
/// * `target` - The address where it goes.
///
/// # Returns
/// The code of `JP`.
pub(crate) fn build_jump(target: i32) -> Vec<Part> {
    let target = Expression::Number(target);
    vec![Part::Code(0xC3), Part::Value(ValueKind::Word, target)]
}

/// Parse a list of operands.
///
/// # Arguments
/// * `tokens` - Tokens of the list.
///
/// # Returns
/// The operands.
///
/// # Errors
/// Fails if an operand is wrong.
fn parse_operands(tokens: &[Token]) -> Result<Vec<Operand>, Problem> {
    split_list(tokens).into_iter().map(Operand::parse).collect()
}
