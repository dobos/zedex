//! Operands of instructions: registers, conditions, memory and values.

use crate::expression::Expression;
use crate::lexer::Token;
use crate::messages::{MessageKind, Problem};

/// A byte register is one of the usual 8-bit registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteRegister {
    B,
    C,
    D,
    E,
    H,
    L,
    A,
}

/// A register pair has 16 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterPair {
    Bc,
    De,
    Hl,
    Sp,
    Af,
}

/// An index register is `IX` or `IY`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexRegister {
    Ix,
    Iy,
}

/// A condition decides whether a jump, call or return happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    NotZero,
    Zero,
    NoCarry,
    Carry,
    ParityOdd,
    ParityEven,
    Positive,
    Negative,
}

/// An operand is one of the parts behind the name of an instruction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    /// An 8-bit register. `C` can also be the condition.
    Byte(ByteRegister),
    /// `IXH`, `IXL`, `IYH` or `IYL`; the register is `H` or `L`.
    IndexHalf(IndexRegister, ByteRegister),
    /// `BC`, `DE`, `HL`, `SP` or `AF`.
    Pair(RegisterPair),
    /// `IX` or `IY`.
    Index(IndexRegister),
    /// `AF'`
    SecondAccumulator,
    /// `I`
    InterruptRegister,
    /// `R`
    RefreshRegister,
    /// `F`
    Flags,
    /// Any condition except `C`.
    Condition(Condition),
    /// `(BC)`, `(DE)`, `(HL)` or `(SP)`.
    PairMemory(RegisterPair),
    /// `(C)`, a port.
    PortC,
    /// `(IX)` or `(IX+5)`, with the offset.
    IndexMemory(IndexRegister, Option<Expression>),
    /// `(address)`
    Memory(Expression),
    /// A number.
    Value(Expression),
}

/// Names that have a fixed meaning as an operand.
const NAMED_OPERANDS: [(&str, Operand); 29] = [
    ("A", Operand::Byte(ByteRegister::A)),
    ("B", Operand::Byte(ByteRegister::B)),
    ("C", Operand::Byte(ByteRegister::C)),
    ("D", Operand::Byte(ByteRegister::D)),
    ("E", Operand::Byte(ByteRegister::E)),
    ("H", Operand::Byte(ByteRegister::H)),
    ("L", Operand::Byte(ByteRegister::L)),
    ("F", Operand::Flags),
    ("I", Operand::InterruptRegister),
    ("R", Operand::RefreshRegister),
    ("BC", Operand::Pair(RegisterPair::Bc)),
    ("DE", Operand::Pair(RegisterPair::De)),
    ("HL", Operand::Pair(RegisterPair::Hl)),
    ("SP", Operand::Pair(RegisterPair::Sp)),
    ("AF", Operand::Pair(RegisterPair::Af)),
    ("AF'", Operand::SecondAccumulator),
    ("IX", Operand::Index(IndexRegister::Ix)),
    ("IY", Operand::Index(IndexRegister::Iy)),
    (
        "IXH",
        Operand::IndexHalf(IndexRegister::Ix, ByteRegister::H),
    ),
    (
        "IXL",
        Operand::IndexHalf(IndexRegister::Ix, ByteRegister::L),
    ),
    (
        "IYH",
        Operand::IndexHalf(IndexRegister::Iy, ByteRegister::H),
    ),
    (
        "IYL",
        Operand::IndexHalf(IndexRegister::Iy, ByteRegister::L),
    ),
    ("NZ", Operand::Condition(Condition::NotZero)),
    ("Z", Operand::Condition(Condition::Zero)),
    ("NC", Operand::Condition(Condition::NoCarry)),
    ("PO", Operand::Condition(Condition::ParityOdd)),
    ("PE", Operand::Condition(Condition::ParityEven)),
    ("P", Operand::Condition(Condition::Positive)),
    ("M", Operand::Condition(Condition::Negative)),
];

/// Find the operand with a fixed name.
///
/// # Arguments
/// * `name` - The name, in upper or lower case.
///
/// # Returns
/// The operand, or nothing if the name is free.
fn find_named_operand(name: &str) -> Option<Operand> {
    NAMED_OPERANDS
        .iter()
        .find(|(text, _)| text.eq_ignore_ascii_case(name))
        .map(|(_, operand)| operand.clone())
}

/// Check whether a name is a register.
///
/// # Arguments
/// * `name` - The name.
///
/// # Returns
/// True for all registers, also those with 16 bits.
pub fn is_register(name: &str) -> bool {
    !matches!(find_named_operand(name), None | Some(Operand::Condition(_)))
}

/// Check whether a name cannot be used for a label or constant.
///
/// # Arguments
/// * `name` - The name.
///
/// # Returns
/// True for registers, conditions and functions.
pub fn is_reserved(name: &str) -> bool {
    let is_function = ["low", "high", "sizeof"]
        .iter()
        .any(|function| function.eq_ignore_ascii_case(name));
    is_function || find_named_operand(name).is_some()
}

impl Operand {
    /// Parse an operand.
    ///
    /// # Arguments
    /// * `tokens` - Its tokens, and nothing else.
    ///
    /// # Returns
    /// The operand.
    ///
    /// # Errors
    /// Fails if it is neither a register nor a value.
    pub fn parse(tokens: &[Token]) -> Result<Self, Problem> {
        if let [Token::Name(name)] = tokens
            && let Some(operand) = find_named_operand(name)
        {
            return Ok(operand);
        }
        if let [Token::Text(form, text)] = tokens {
            let text = Expression::Text(*form, text.clone());
            return Ok(Self::Value(text));
        }
        match strip_brackets(tokens) {
            Some(inside) => Self::parse_memory(inside),
            None => Expression::parse(tokens).map(Self::Value),
        }
    }

    /// Parse an operand in brackets.
    ///
    /// # Arguments
    /// * `tokens` - The tokens between the brackets.
    ///
    /// # Returns
    /// The operand.
    ///
    /// # Errors
    /// Fails if this is not possible in brackets.
    fn parse_memory(tokens: &[Token]) -> Result<Self, Problem> {
        let named = match tokens.first() {
            Some(Token::Name(name)) => find_named_operand(name),
            _ => None,
        };
        let has_offset =
            matches!(tokens.get(1), Some(Token::Sign("+") | Token::Sign("-")));
        match named {
            None => Expression::parse(tokens).map(Self::Memory),
            Some(Self::Index(register)) if has_offset => {
                let offset = Expression::parse(&tokens[1..])?;
                Ok(Self::IndexMemory(register, Some(offset)))
            }
            Some(Self::Index(register)) if tokens.len() == 1 => {
                Ok(Self::IndexMemory(register, None))
            }
            Some(Self::Pair(pair))
                if tokens.len() == 1 && pair != RegisterPair::Af =>
            {
                Ok(Self::PairMemory(pair))
            }
            Some(Self::Byte(ByteRegister::C)) if tokens.len() == 1 => {
                Ok(Self::PortC)
            }
            Some(_) => Err(MessageKind::WrongMemoryOperand
                .describe("the Z80 cannot calculate this address")),
        }
    }

    /// Get the condition that the operand stands for.
    ///
    /// # Returns
    /// The condition, or nothing if it is something else.
    pub fn get_condition(&self) -> Option<Condition> {
        match self {
            Self::Condition(condition) => Some(*condition),
            Self::Byte(ByteRegister::C) => Some(Condition::Carry),
            _ => None,
        }
    }
}

/// Remove the brackets around a whole operand.
///
/// # Arguments
/// * `tokens` - Tokens of the operand.
///
/// # Returns
/// The tokens inside, or nothing if the first bracket closes earlier, as in
/// `(1+2)*3`.
fn strip_brackets(tokens: &[Token]) -> Option<&[Token]> {
    let [Token::Sign("("), inside @ .., Token::Sign(")")] = tokens else {
        return None;
    };
    let mut depth = 1;
    for token in inside {
        match token {
            Token::Sign("(") => depth += 1,
            Token::Sign(")") => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return None;
        }
    }
    Some(inside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::read_tokens;

    /// Parse an operand.
    ///
    /// # Arguments
    /// * `text` - The operand.
    ///
    /// # Returns
    /// The operand.
    ///
    /// # Errors
    /// Fails if it is wrong.
    fn parse(text: &str) -> Result<Operand, Problem> {
        Operand::parse(&read_tokens(text.as_bytes()).unwrap())
    }

    /// Verify the difference between memory and values.
    #[test]
    fn verify_brackets() {
        assert!(matches!(parse("(5+3)"), Ok(Operand::Memory(_))));
        assert!(matches!(parse("((5+3))"), Ok(Operand::Memory(_))));
        assert!(matches!(parse("(5+3)*2"), Ok(Operand::Value(_))));
        assert!(matches!(parse("(5)+(3)"), Ok(Operand::Value(_))));
        assert_eq!(parse("( hl )"), Ok(Operand::PairMemory(RegisterPair::Hl)));
        assert_eq!(parse("(c)"), Ok(Operand::PortC));
        for text in ["(HL+1)", "(A)", "(AF)", "(IX*2)", "()", "HL+1"] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    /// Verify reserved names.
    #[test]
    fn verify_reserved_names() {
        for name in ["hl", "NZ", "c", "Low", "ixh"] {
            assert!(is_reserved(name), "{name}");
        }
        for name in ["byte", "text", "hlx", "pc", "set"] {
            assert!(!is_reserved(name), "{name}");
        }
    }
}
