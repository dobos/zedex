//! Calculations in the source, such as `table + 2 * 8`.

use crate::lexer::Token;
use crate::messages::{MessageKind, Problem};
use crate::operand::is_reserved;
use crate::text::TextForm;

/// An expression is a calculation that the assembler carries out.
///
/// It is kept as a tree, because its names may get their values later.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expression {
    /// A number.
    Number(i32),
    /// The address of the current statement, `$`.
    CurrentAddress,
    /// The value of a label or constant.
    Name(String),
    /// The size of a structure, routine or section.
    Size(String),
    /// The address of a text that the assembler stores somewhere. After the
    /// first pass, the form is `Plain` and the bytes are those in memory.
    Text(Option<TextForm>, Vec<u8>),
    /// An operation on one value.
    Unary(UnaryOperation, Box<Expression>),
    /// An operation on two values.
    Binary(BinaryOperation, Box<Expression>, Box<Expression>),
}

/// A unary operation has one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOperation {
    /// `-x`
    Negate,
    /// `~x`, all bits inverted.
    Invert,
    /// `!x`, 1 if the value is 0.
    Not,
    /// `low(x)`
    LowByte,
    /// `high(x)`
    HighByte,
}

/// A binary operation has two values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOperation {
    /// `*`
    Multiply,
    /// `/`, without the fraction.
    Divide,
    /// `%`
    Remainder,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `<<`
    ShiftLeft,
    /// `>>`
    ShiftRight,
    /// `&`
    And,
    /// `^`
    ExclusiveOr,
    /// `|`
    Or,
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
    /// `&&`
    LogicalAnd,
    /// `||`
    LogicalOr,
}

/// All operations with two values. Each inner list has the same rank, and the
/// first list is calculated last.
const BINARY_OPERATIONS: [&[(&str, BinaryOperation)]; 9] = [
    &[("||", BinaryOperation::LogicalOr)],
    &[("&&", BinaryOperation::LogicalAnd)],
    &[
        ("==", BinaryOperation::Equal),
        ("!=", BinaryOperation::NotEqual),
        ("<", BinaryOperation::Less),
        ("<=", BinaryOperation::LessOrEqual),
        (">", BinaryOperation::Greater),
        (">=", BinaryOperation::GreaterOrEqual),
    ],
    &[("|", BinaryOperation::Or)],
    &[("^", BinaryOperation::ExclusiveOr)],
    &[("&", BinaryOperation::And)],
    &[
        ("<<", BinaryOperation::ShiftLeft),
        (">>", BinaryOperation::ShiftRight),
    ],
    &[
        ("+", BinaryOperation::Add),
        ("-", BinaryOperation::Subtract),
    ],
    &[
        ("*", BinaryOperation::Multiply),
        ("/", BinaryOperation::Divide),
        ("%", BinaryOperation::Remainder),
    ],
];

/// Index of the comparisons in `BINARY_OPERATIONS`.
const COMPARISON_RANK: usize = 2;

/// A name source gives the assembler's names their values.
pub trait NameSource {
    /// Find the value of a name.
    ///
    /// # Arguments
    /// * `name` - The name as it was written.
    ///
    /// # Returns
    /// The value.
    ///
    /// # Errors
    /// Fails if the name has no value.
    fn find_value(&self, name: &str) -> Result<i32, Problem>;

    /// Find the size of a structure, routine or section.
    ///
    /// # Arguments
    /// * `name` - The name as it was written.
    ///
    /// # Returns
    /// The number of bytes.
    ///
    /// # Errors
    /// Fails if the name has no size.
    fn find_size(&self, name: &str) -> Result<i32, Problem>;

    /// Find the address of a text.
    ///
    /// # Arguments
    /// * `bytes` - Its bytes in memory.
    ///
    /// # Returns
    /// The address.
    ///
    /// # Errors
    /// Fails if it was not stored.
    fn find_text(&self, bytes: &[u8]) -> Result<i32, Problem>;
}

impl Expression {
    /// Parse an expression.
    ///
    /// # Arguments
    /// * `tokens` - Its tokens, and nothing else.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails if the tokens are not a complete expression.
    pub fn parse(tokens: &[Token]) -> Result<Self, Problem> {
        let mut parser = Parser { rest: tokens };
        let expression = parser.parse_rank(0)?;
        match parser.rest.first() {
            None => Ok(expression),
            Some(token) => Err(MessageKind::UnexpectedToken.describe(format!(
                "{} is not expected here",
                describe_token(token)
            ))),
        }
    }

    /// Calculate the value.
    ///
    /// # Arguments
    /// * `names` - Where names get their values.
    /// * `address` - Address of the current statement.
    ///
    /// # Returns
    /// The value.
    ///
    /// # Errors
    /// Fails if a name has no value or the calculation is impossible.
    pub fn calculate(
        &self,
        names: &dyn NameSource,
        address: i32,
    ) -> Result<i32, Problem> {
        match self {
            Self::Number(value) => Ok(*value),
            Self::CurrentAddress => Ok(address),
            Self::Name(name) => names.find_value(name),
            Self::Size(name) => names.find_size(name),
            Self::Text(_, bytes) => names.find_text(bytes),
            Self::Unary(operation, operand) => {
                let value = operand.calculate(names, address)?;
                calculate_unary(*operation, value)
            }
            Self::Binary(operation, left, right) => {
                let left = left.calculate(names, address)?;
                let right = right.calculate(names, address)?;
                calculate_binary(*operation, left, right)
            }
        }
    }

    /// Describe a comparison with the values of both sides.
    ///
    /// # Arguments
    /// * `names` - Where names get their values.
    /// * `address` - Address of the current statement.
    ///
    /// # Returns
    /// A text such as `5 <= 3`, or nothing if this is no comparison.
    pub fn describe_comparison(
        &self,
        names: &dyn NameSource,
        address: i32,
    ) -> Option<String> {
        let Self::Binary(operation, left, right) = self else {
            return None;
        };
        let mut comparisons = BINARY_OPERATIONS[COMPARISON_RANK].iter();
        let (sign, _) = comparisons.find(|(_, other)| other == operation)?;
        let left = left.calculate(names, address).ok()?;
        let right = right.calculate(names, address).ok()?;
        Some(format!("{left} {sign} {right}"))
    }
}

/// Carry out an operation with one value.
///
/// # Arguments
/// * `operation` - The operation.
/// * `value` - The value.
///
/// # Returns
/// The result.
///
/// # Errors
/// Fails if the result has more than 32 bits.
fn calculate_unary(
    operation: UnaryOperation,
    value: i32,
) -> Result<i32, Problem> {
    let result = match operation {
        UnaryOperation::Negate => value.checked_neg(),
        UnaryOperation::Invert => Some(!value),
        UnaryOperation::Not => Some(i32::from(value == 0)),
        UnaryOperation::LowByte => Some(value & 0xFF),
        UnaryOperation::HighByte => Some((value >> 8) & 0xFF),
    };
    result.ok_or_else(describe_overflow)
}

/// Carry out an operation with two values.
///
/// # Arguments
/// * `operation` - The operation.
/// * `left` - The first value.
/// * `right` - The second value.
///
/// # Returns
/// The result. Comparisons give 1 or 0.
///
/// # Errors
/// Fails if the result has more than 32 bits or the divisor is 0.
fn calculate_binary(
    operation: BinaryOperation,
    left: i32,
    right: i32,
) -> Result<i32, Problem> {
    use BinaryOperation as B;
    if right == 0 && matches!(operation, B::Divide | B::Remainder) {
        return Err(MessageKind::DivisionByZero.describe("division by 0"));
    }
    let is_shift = matches!(operation, B::ShiftLeft | B::ShiftRight);
    if is_shift && !(0..32).contains(&right) {
        return Err(MessageKind::WrongShift
            .describe(format!("a shift by {right} bits is not possible")));
    }
    let result = match operation {
        B::Multiply => left.checked_mul(right),
        B::Divide => left.checked_div(right),
        B::Remainder => left.checked_rem(right),
        B::Add => left.checked_add(right),
        B::Subtract => left.checked_sub(right),
        B::ShiftLeft => i32::try_from(i64::from(left) << right).ok(),
        B::ShiftRight => Some(left >> right),
        B::And => Some(left & right),
        B::ExclusiveOr => Some(left ^ right),
        B::Or => Some(left | right),
        B::Equal => Some(i32::from(left == right)),
        B::NotEqual => Some(i32::from(left != right)),
        B::Less => Some(i32::from(left < right)),
        B::LessOrEqual => Some(i32::from(left <= right)),
        B::Greater => Some(i32::from(left > right)),
        B::GreaterOrEqual => Some(i32::from(left >= right)),
        B::LogicalAnd => Some(i32::from(left != 0 && right != 0)),
        B::LogicalOr => Some(i32::from(left != 0 || right != 0)),
    };
    result.ok_or_else(describe_overflow)
}

/// Describe a result that is too large.
///
/// # Returns
/// The message.
fn describe_overflow() -> Problem {
    MessageKind::NumberTooLarge
        .describe("the result of the calculation has more than 32 bits")
}

/// A parser builds the tree of an expression from its tokens.
struct Parser<'a> {
    rest: &'a [Token],
}

impl Parser<'_> {
    /// Parse everything that is calculated before a certain rank.
    ///
    /// # Arguments
    /// * `rank` - Index in `BINARY_OPERATIONS`.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails if a value is missing or wrong.
    ///
    /// # Details
    /// For `1 + 2 * 3`, the rank of `+` first asks the next rank for its left
    /// side, which is `1`, and then for its right side, which is `2 * 3`.
    fn parse_rank(&mut self, rank: usize) -> Result<Expression, Problem> {
        let Some(operations) = BINARY_OPERATIONS.get(rank) else {
            return self.parse_value();
        };
        let mut left = self.parse_rank(rank + 1)?;
        while let Some(Token::Sign(sign)) = self.rest.first() {
            let found = operations.iter().find(|(text, _)| text == sign);
            let Some((_, operation)) = found else {
                break;
            };
            self.rest = &self.rest[1..];
            let right = self.parse_rank(rank + 1)?;
            left =
                Expression::Binary(*operation, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// Parse a single value with the signs in front of it.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails if a value is missing or wrong.
    fn parse_value(&mut self) -> Result<Expression, Problem> {
        let Some((token, rest)) = self.rest.split_first() else {
            return Err(
                MessageKind::MissingValue.describe("a value is missing")
            );
        };
        self.rest = rest;
        match token {
            Token::Number(text) => parse_number(text).map(Expression::Number),
            Token::HexadecimalNumber(text) => {
                parse_digits(text, 16).map(Expression::Number)
            }
            Token::Character(byte) => Ok(Expression::Number((*byte).into())),
            Token::CurrentAddress => Ok(Expression::CurrentAddress),
            Token::Sign("%") => self.parse_binary_number(),
            Token::Sign("+") => self.parse_value(),
            Token::Sign("-") => self.parse_unary(UnaryOperation::Negate),
            Token::Sign("~") => self.parse_unary(UnaryOperation::Invert),
            Token::Sign("!") => self.parse_unary(UnaryOperation::Not),
            Token::Sign("(") => self.parse_brackets(),
            Token::Name(name) => self.parse_name(name),
            _ => Err(MessageKind::NotValue.describe(format!(
                "a value is expected instead of {}",
                describe_token(token)
            ))),
        }
    }

    /// Parse the value behind a sign.
    ///
    /// # Arguments
    /// * `operation` - Meaning of the sign.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails if the value is missing or wrong.
    fn parse_unary(
        &mut self,
        operation: UnaryOperation,
    ) -> Result<Expression, Problem> {
        let operand = self.parse_value()?;
        Ok(Expression::Unary(operation, Box::new(operand)))
    }

    /// Parse the digits behind a `%`.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails if these are not binary digits.
    fn parse_binary_number(&mut self) -> Result<Expression, Problem> {
        let Some((Token::Number(text), rest)) = self.rest.split_first() else {
            return Err(MessageKind::MissingValue
                .describe("binary digits are missing behind %"));
        };
        self.rest = rest;
        parse_digits(text, 2).map(Expression::Number)
    }

    /// Parse the rest of an expression in brackets.
    ///
    /// # Returns
    /// The expression inside.
    ///
    /// # Errors
    /// Fails if it is wrong or the closing bracket is missing.
    fn parse_brackets(&mut self) -> Result<Expression, Problem> {
        let expression = self.parse_rank(0)?;
        let Some((Token::Sign(")"), rest)) = self.rest.split_first() else {
            return Err(MessageKind::MissingBracket
                .describe("a closing bracket is missing"));
        };
        self.rest = rest;
        Ok(expression)
    }

    /// Parse the brackets behind `sizeof`.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails if there is anything but a name in brackets.
    fn parse_size(&mut self) -> Result<Expression, Problem> {
        let [
            Token::Sign("("),
            Token::Name(name),
            Token::Sign(")"),
            rest @ ..,
        ] = self.rest
        else {
            return Err(MessageKind::MissingBracket
                .describe("sizeof needs a name in brackets"));
        };
        self.rest = rest;
        Ok(Expression::Size(name.clone()))
    }

    /// Parse a name or one of the functions `low`, `high` and `sizeof`.
    ///
    /// # Arguments
    /// * `name` - The name.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails if the name has another meaning.
    fn parse_name(&mut self, name: &str) -> Result<Expression, Problem> {
        let operation = match name.to_ascii_lowercase().as_str() {
            "low" => UnaryOperation::LowByte,
            "high" => UnaryOperation::HighByte,
            "sizeof" => return self.parse_size(),
            _ if is_reserved(name) => {
                return Err(MessageKind::NotValue
                    .describe(format!("{name} is not a value")));
            }
            _ => return Ok(Expression::Name(name.to_string())),
        };
        let Some((Token::Sign("("), rest)) = self.rest.split_first() else {
            return Err(MessageKind::MissingBracket
                .describe(format!("{name} needs a value in brackets")));
        };
        self.rest = rest;
        let operand = self.parse_brackets()?;
        Ok(Expression::Unary(operation, Box::new(operand)))
    }
}

/// Parse a number in any notation that begins with a digit.
///
/// # Arguments
/// * `text` - The number, such as `12`, `0xFF`, `0FFh` or `0b1010`.
///
/// # Returns
/// The value.
///
/// # Errors
/// Fails if a digit is wrong or the number is too large.
fn parse_number(text: &str) -> Result<i32, Problem> {
    let lower = text.to_ascii_lowercase();
    if let Some(digits) = lower.strip_prefix("0x") {
        parse_digits(digits, 16)
    } else if let Some(digits) = lower.strip_suffix('h') {
        parse_digits(digits, 16)
    } else if let Some(digits) = lower.strip_prefix("0b") {
        parse_digits(digits, 2)
    } else {
        parse_digits(&lower, 10)
    }
}

/// Parse digits.
///
/// # Arguments
/// * `digits` - The digits.
/// * `base` - 2, 10 or 16.
///
/// # Returns
/// The value.
///
/// # Errors
/// Fails if a digit is wrong or the number is too large.
fn parse_digits(digits: &str, base: u32) -> Result<i32, Problem> {
    let kind = match base {
        2 => "binary",
        16 => "hexadecimal",
        _ => "decimal",
    };
    let is_valid = !digits.is_empty()
        && digits.chars().all(|character| character.is_digit(base));
    if !is_valid {
        return Err(MessageKind::WrongNumber
            .describe(format!("{digits} is not a {kind} number")));
    }
    i32::from_str_radix(digits, base).map_err(|_| {
        MessageKind::NumberTooLarge
            .describe(format!("the number {digits} is too large"))
    })
}

/// Describe a token for a message.
///
/// # Arguments
/// * `token` - The token.
///
/// # Returns
/// The token as it was written, or what it is.
pub fn describe_token(token: &Token) -> String {
    match token {
        Token::Name(text) | Token::Number(text) => text.clone(),
        Token::HexadecimalNumber(text) => format!("${text}"),
        Token::CurrentAddress => "$".to_string(),
        Token::Character(_) => "a character".to_string(),
        Token::Text(..) => "a text".to_string(),
        Token::Sign(sign) => (*sign).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::read_tokens;

    /// A test name source knows a single name.
    struct TestNames;

    impl NameSource for TestNames {
        fn find_value(&self, name: &str) -> Result<i32, Problem> {
            match name {
                "table" => Ok(0x1234),
                _ => Err(MessageKind::UndefinedName
                    .describe(format!("{name} is not defined"))),
            }
        }

        fn find_size(&self, name: &str) -> Result<i32, Problem> {
            Err(MessageKind::NameWithoutSize
                .describe(format!("{name} has no size")))
        }

        fn find_text(&self, _bytes: &[u8]) -> Result<i32, Problem> {
            Err(MessageKind::UnsettledAddresses.describe("there are no texts"))
        }
    }

    /// Calculate an expression at address 0x8000.
    ///
    /// # Arguments
    /// * `text` - The expression.
    ///
    /// # Returns
    /// The value.
    ///
    /// # Errors
    /// Fails if the expression is wrong.
    fn calculate(text: &str) -> Result<i32, Problem> {
        let tokens = read_tokens(text.as_bytes())?;
        Expression::parse(&tokens)?.calculate(&TestNames, 0x8000)
    }

    /// Verify all notations of numbers.
    #[test]
    fn verify_numbers() {
        for text in ["26", "0x1A", "$1a", "1Ah", "01AH", "0b11010", "%11010"] {
            assert_eq!(calculate(text), Ok(26), "{text}");
        }
        assert_eq!(calculate("0b1h"), Ok(0xB1));
        assert_eq!(calculate("'A'"), Ok(65));
        for text in ["12a", "0x", "0xG", "%12", "0b2", "4294967296", "1010b"] {
            assert!(calculate(text).is_err(), "{text}");
        }
    }

    /// Verify the order of calculation.
    #[test]
    fn verify_order() {
        for (text, value) in [
            ("1 + 2 * 3", 7),
            ("(1 + 2) * 3", 9),
            ("10 - 3 - 2", 5),
            ("-2 + 1", -1),
            ("- - 2", 2),
            ("7 % 4", 3),
            ("207 %101", 207 % 101),
            ("7 + %101", 12),
            ("1 << 2 + 1", 8),
            ("6 & 3 | 8 ^ 1", 11),
            ("20 & 15 == 4", 1),
            ("1 < 2 && 3 >= 4", 0),
            ("0 || 2 != 1", 1),
            ("~0 & 0xFF", 255),
            ("!5 + !0", 1),
            ("low(table) + high(table)", 0x34 + 0x12),
            ("$ + 1", 0x8001),
            ("$-table", 0x8000 - 0x1234),
            ("437500 / 440 - 30", 964),
            ("low(-2)", 0xFE),
        ] {
            assert_eq!(calculate(text), Ok(value), "{text}");
        }
    }

    /// Verify that wrong expressions are refused.
    #[test]
    fn verify_wrong_expressions() {
        for text in [
            "",
            "1 +",
            "(1",
            "1)",
            "1 2",
            "HL + 1",
            "low 5",
            "1 / 0",
            "1 << 40",
            "0x7FFFFFFF + 1",
            "unknown",
            "\"a\"",
        ] {
            assert!(calculate(text).is_err(), "{text}");
        }
    }
}
