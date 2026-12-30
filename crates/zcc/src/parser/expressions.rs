//! Rules for expressions.
//!
//! From the weakest to the strongest:
//!
//! | Function | Reads |
//! |---|---|
//! | `parse_value` | a list `{ 1, 2 }`, or an expression |
//! | `parse_expression` | `a = b`, `a ? b : c` |
//! | `parse_binary` | `a + b * c` |
//! | `parse_unary` | `-a`, `++a`, `(u8)a` |
//! | `parse_postfix` | `a[1].b(c)`, `a++` |
//! | `parse_primary` | `5`, `a`, `(a + b)` |
//!
//! `=` works from right to left: `a = b = c` is `a = (b = c)`. In front of it
//! only a `parse_unary` can stand, so `a + b = c` is a mistake.
//!
//! `parse_binary` decides what belongs together. Each operator has a
//! strength. The function gets the least strength that it may take. It reads
//! a value, and then as long as there is an operator that is strong enough:
//! the operator, and by calling itself the right side, which may only take
//! *stronger* ones. For `a + b * c`:
//!
//! 1. Read `a`, then `+` with strength 9. The right side takes 10 and more.
//! 2. It reads `b`, then `*` with strength 10, which it may take: `b * c`.
//! 3. So the right side of `+` is the product.
//!
//! In `a - b - c`, the right side of the first `-` must not take the second
//! one. It ends with `b`, and `a - b` becomes the left side of the next.

use super::Parser;
use crate::lexer::TokenKind;
use crate::messages::{MessageKind, Problem};
use crate::tree::{
    Argument, BinaryOperation, Expression, ExpressionKind, Format,
    StepOperation, StringPart, StringValue, UnaryOperation,
};
use crate::words::{Keyword, Sign};

/// The strength of the weakest operator.
const LEAST_STRENGTH: u8 = 1;

/// All operators between two values, with their strength. The order is that
/// of C.
const BINARY_OPERATORS: [(Sign, BinaryOperation, u8); 18] = [
    (Sign::Star, BinaryOperation::Multiply, 10),
    (Sign::Slash, BinaryOperation::Divide, 10),
    (Sign::Percent, BinaryOperation::Remainder, 10),
    (Sign::Plus, BinaryOperation::Add, 9),
    (Sign::Minus, BinaryOperation::Subtract, 9),
    (Sign::ShiftLeft, BinaryOperation::ShiftLeft, 8),
    (Sign::ShiftRight, BinaryOperation::ShiftRight, 8),
    (Sign::Less, BinaryOperation::Less, 7),
    (Sign::LessOrEqual, BinaryOperation::LessOrEqual, 7),
    (Sign::Greater, BinaryOperation::Greater, 7),
    (Sign::GreaterOrEqual, BinaryOperation::GreaterOrEqual, 7),
    (Sign::Equal, BinaryOperation::Equal, 6),
    (Sign::NotEqual, BinaryOperation::NotEqual, 6),
    (Sign::Ampersand, BinaryOperation::And, 5),
    (Sign::Caret, BinaryOperation::ExclusiveOr, 4),
    (Sign::Bar, BinaryOperation::Or, 3),
    (Sign::LogicalAnd, BinaryOperation::LogicalAnd, 2),
    (Sign::LogicalOr, BinaryOperation::LogicalOr, LEAST_STRENGTH),
];

/// All signs that assign, with the operation that comes before it.
const ASSIGNMENTS: [(Sign, Option<BinaryOperation>); 11] = [
    (Sign::Assign, None),
    (Sign::AddAssign, Some(BinaryOperation::Add)),
    (Sign::SubtractAssign, Some(BinaryOperation::Subtract)),
    (Sign::MultiplyAssign, Some(BinaryOperation::Multiply)),
    (Sign::DivideAssign, Some(BinaryOperation::Divide)),
    (Sign::RemainderAssign, Some(BinaryOperation::Remainder)),
    (Sign::ShiftLeftAssign, Some(BinaryOperation::ShiftLeft)),
    (Sign::ShiftRightAssign, Some(BinaryOperation::ShiftRight)),
    (Sign::AndAssign, Some(BinaryOperation::And)),
    (Sign::OrAssign, Some(BinaryOperation::Or)),
    (Sign::ExclusiveOrAssign, Some(BinaryOperation::ExclusiveOr)),
];

/// All operators in front of a value.
const UNARY_OPERATORS: [(Sign, UnaryOperation); 5] = [
    (Sign::Minus, UnaryOperation::Negate),
    (Sign::Tilde, UnaryOperation::Invert),
    (Sign::Exclamation, UnaryOperation::Not),
    (Sign::Star, UnaryOperation::Follow),
    (Sign::Ampersand, UnaryOperation::Locate),
];

/// The steps in front of a value.
const EARLY_STEPS: [(Sign, StepOperation); 2] = [
    (Sign::Increment, StepOperation::IncrementBefore),
    (Sign::Decrement, StepOperation::DecrementBefore),
];

/// The steps behind a value.
const LATE_STEPS: [(Sign, StepOperation); 2] = [
    (Sign::Increment, StepOperation::IncrementAfter),
    (Sign::Decrement, StepOperation::DecrementAfter),
];

impl Parser<'_> {
    /// Find the next token in a table of operators.
    ///
    /// # Arguments
    /// * `table` - Signs with their operations.
    ///
    /// # Returns
    /// The operation, or nothing if there is another token.
    fn find_entry<T: Copy>(&self, table: &[(Sign, T)]) -> Option<T> {
        let mut entries = table.iter();
        let entry = entries.find(|(sign, _)| self.has_sign(0, *sign));
        entry.map(|(_, operation)| *operation)
    }

    /// Parse what can be a start value or an argument.
    ///
    /// # Returns
    /// An expression, or a list of values.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_value(&mut self) -> Result<Expression, Problem> {
        let place = self.find_place();
        if !self.take_sign(Sign::OpenBrace) {
            return self.parse_expression();
        }
        self.begin_level()?;
        let mut values = Vec::new();
        // The last value can have a comma behind it, too.
        while !self.has_sign(0, Sign::CloseBrace) {
            values.push(self.parse_value()?);
            if !self.take_sign(Sign::Comma) {
                break;
            }
        }
        self.take_required_sign(Sign::CloseBrace)?;
        self.depth -= 1;
        let kind = ExpressionKind::List(values);
        Ok(Expression { kind, place })
    }

    /// Parse any expression except a list.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_expression(&mut self) -> Result<Expression, Problem> {
        self.begin_level()?;
        let first = self.parse_unary()?;
        let place = self.find_place();
        if let Some(operation) = self.find_entry(&ASSIGNMENTS) {
            self.position += 1;
            let value = Box::new(self.parse_value()?);
            self.depth -= 1;
            let target = Box::new(first);
            let kind = ExpressionKind::Assign(operation, target, value);
            return Ok(Expression { kind, place });
        }
        let mut expression =
            self.parse_more_operators(first, LEAST_STRENGTH)?;
        let place = self.find_place();
        if self.find_entry(&ASSIGNMENTS).is_some() {
            return Err(Problem::new(
                place,
                MessageKind::WrongAssignment,
                "nothing can be assigned to a calculation; == compares"
                    .to_string(),
            ));
        }
        if self.take_sign(Sign::Question) {
            let yes = self.parse_expression()?;
            self.take_required_sign(Sign::Colon)?;
            let no = self.parse_expression()?;
            let condition = Box::new(expression);
            let kind = ExpressionKind::Conditional(
                condition,
                Box::new(yes),
                Box::new(no),
            );
            expression = Expression { kind, place };
        }
        self.depth -= 1;
        Ok(expression)
    }

    /// Parse values with operators between them.
    ///
    /// # Arguments
    /// * `least` - Operators that are weaker are left to the caller.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_binary(&mut self, least: u8) -> Result<Expression, Problem> {
        let left = self.parse_unary()?;
        self.parse_more_operators(left, least)
    }

    /// Parse the operators and values behind a first value.
    ///
    /// # Arguments
    /// * `left` - The first value.
    /// * `least` - Operators that are weaker are left to the caller.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_more_operators(
        &mut self,
        mut left: Expression,
        least: u8,
    ) -> Result<Expression, Problem> {
        while let Some((operation, strength)) = self.find_operator()
            && strength >= least
        {
            let place = self.find_place();
            self.position += 1;
            let right = self.parse_binary(strength + 1)?;
            let kind = ExpressionKind::Binary(
                operation,
                Box::new(left),
                Box::new(right),
            );
            left = Expression { kind, place };
        }
        Ok(left)
    }

    /// Find out whether the next token is an operator between two values.
    ///
    /// # Returns
    /// The operation and its strength, or nothing.
    fn find_operator(&self) -> Option<(BinaryOperation, u8)> {
        let Some(TokenKind::Sign(next)) = self.peek(0) else {
            return None;
        };
        let mut operators = BINARY_OPERATORS.iter();
        let entry = operators.find(|(sign, ..)| sign == next)?;
        Some((entry.1, entry.2))
    }

    /// Parse a value with the operators in front of it.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_unary(&mut self) -> Result<Expression, Problem> {
        let place = self.find_place();
        let kind = if self.is_cast() {
            self.position += 1;
            let wanted = self.parse_type()?;
            self.take_required_sign(Sign::CloseBracket)?;
            ExpressionKind::Cast(wanted, Box::new(self.parse_operand()?))
        } else if let Some(operation) = self.find_entry(&UNARY_OPERATORS) {
            self.position += 1;
            ExpressionKind::Unary(operation, Box::new(self.parse_operand()?))
        } else if let Some(operation) = self.find_entry(&EARLY_STEPS) {
            self.position += 1;
            ExpressionKind::Step(operation, Box::new(self.parse_operand()?))
        } else {
            return self.parse_postfix();
        };
        Ok(Expression { kind, place })
    }

    /// Check whether a value can begin with the next token.
    ///
    /// # Returns
    /// True for a name, a number, a bracket or an operator.
    pub(super) fn can_start_value(&self) -> bool {
        match self.peek(0) {
            Some(TokenKind::Sign(sign)) => {
                *sign == Sign::OpenBracket
                    || self.find_entry(&UNARY_OPERATORS).is_some()
                    || self.find_entry(&EARLY_STEPS).is_some()
            }
            Some(TokenKind::Keyword(word)) => {
                matches!(word, Keyword::True | Keyword::False | Keyword::Sizeof)
            }
            Some(
                TokenKind::Name(_)
                | TokenKind::Number(_)
                | TokenKind::Fraction(_)
                | TokenKind::Character(_)
                | TokenKind::String(_)
                | TokenKind::StringStart(_),
            ) => true,
            _ => false,
        }
    }

    /// Parse what stands behind an operator with one value.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_operand(&mut self) -> Result<Expression, Problem> {
        self.begin_level()?;
        let operand = self.parse_unary()?;
        self.depth -= 1;
        Ok(operand)
    }

    /// Check whether a cast such as `(u8)` or `(Ball*)` begins here.
    ///
    /// # Returns
    /// True for a cast, false for a value in brackets or something else.
    ///
    /// # Details
    /// `(name)` can be both, because the type may be declared later. The rule
    /// is that of C#: it is a cast if a value follows that begins with a word,
    /// a number, a string, `(`, `!` or `~`. In `(a)-b` and `(a)*b` it is not.
    fn is_cast(&self) -> bool {
        if !self.has_sign(0, Sign::OpenBracket) {
            return false;
        }
        if self.is_type_word(1) {
            return true;
        }
        let Some(TokenKind::Name(name)) = self.peek(1) else {
            return false;
        };
        // A number in brackets, as in (SIZE).
        if self.is_defined(name) {
            return false;
        }
        let mut offset = 2;
        while self.has_sign(offset, Sign::Star) {
            offset += 1;
        }
        if !self.has_sign(offset, Sign::CloseBracket) {
            return false;
        }
        let is_pointer = offset > 2;
        is_pointer
            || match self.peek(offset + 1) {
                Some(TokenKind::Sign(sign)) => matches!(
                    sign,
                    Sign::OpenBracket | Sign::Exclamation | Sign::Tilde
                ),
                Some(TokenKind::Keyword(word)) => matches!(
                    word,
                    Keyword::True | Keyword::False | Keyword::Sizeof
                ),
                Some(
                    TokenKind::Name(_)
                    | TokenKind::Number(_)
                    | TokenKind::Fraction(_)
                    | TokenKind::Character(_)
                    | TokenKind::String(_)
                    | TokenKind::StringStart(_),
                ) => true,
                _ => false,
            }
    }

    /// Parse a value with everything that can stand behind it.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_postfix(&mut self) -> Result<Expression, Problem> {
        let mut value = self.parse_primary()?;
        loop {
            let place = self.find_place();
            let kind = if self.take_sign(Sign::OpenSquare) {
                let index = self.parse_expression()?;
                self.take_required_sign(Sign::CloseSquare)?;
                ExpressionKind::Element(Box::new(value), Box::new(index))
            } else if self.take_sign(Sign::Dot) {
                let name = self.take_required_name()?;
                ExpressionKind::Field(Box::new(value), name)
            } else if self.take_sign(Sign::Arrow) {
                let name = self.take_required_name()?;
                ExpressionKind::PointedField(Box::new(value), name)
            } else if self.take_sign(Sign::OpenBracket) {
                let arguments = self.parse_arguments()?;
                ExpressionKind::Call(Box::new(value), arguments)
            } else if let Some(operation) = self.find_entry(&LATE_STEPS) {
                self.position += 1;
                ExpressionKind::Step(operation, Box::new(value))
            } else {
                return Ok(value);
            };
            value = Expression { kind, place };
        }
    }

    /// Parse a single value.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails if there is no value.
    fn parse_primary(&mut self) -> Result<Expression, Problem> {
        let place = self.find_place();
        if self.take_sign(Sign::OpenBracket) {
            let expression = self.parse_expression()?;
            self.take_required_sign(Sign::CloseBracket)?;
            return Ok(expression);
        }
        if self.take_keyword(Keyword::Sizeof) {
            let kind = self.parse_size()?;
            return Ok(Expression { kind, place });
        }
        let kind = match self.peek(0) {
            Some(TokenKind::Number(value)) => ExpressionKind::Number(*value),
            Some(TokenKind::Fraction(text)) => {
                ExpressionKind::Fraction(text.clone())
            }
            Some(TokenKind::Character(byte)) => {
                ExpressionKind::Character(*byte)
            }
            Some(TokenKind::String(characters)) => {
                ExpressionKind::StringConstant(characters.clone())
            }
            Some(TokenKind::StringStart(characters)) => {
                self.position += 1;
                let kind = self.parse_interpolated_string(characters)?;
                return Ok(Expression { kind, place });
            }
            Some(TokenKind::Name(name)) => self.find_name_value(name)?,
            Some(TokenKind::Keyword(Keyword::True)) => {
                ExpressionKind::Truth(true)
            }
            Some(TokenKind::Keyword(Keyword::False)) => {
                ExpressionKind::Truth(false)
            }
            _ => return Err(self.report_unexpected("a value")),
        };
        self.position += 1;
        Ok(Expression { kind, place })
    }

    /// Parse a string with values, behind its start.
    ///
    /// # Arguments
    /// * `start` - The characters in front of the first value.
    ///
    /// # Returns
    /// The string.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_interpolated_string(
        &mut self,
        start: &[u8],
    ) -> Result<ExpressionKind, Problem> {
        let mut parts = vec![StringPart::Characters(start.to_vec())];
        loop {
            self.begin_level()?;
            parts.push(StringPart::Value(self.parse_string_value()?));
            self.depth -= 1;
            let (characters, is_last) = match self.peek(0) {
                Some(TokenKind::StringMiddle(characters)) => {
                    (characters, false)
                }
                Some(TokenKind::StringEnd(characters)) => (characters, true),
                _ => return Err(self.report_unexpected("}")),
            };
            self.position += 1;
            parts.push(StringPart::Characters(characters.clone()));
            if is_last {
                return Ok(ExpressionKind::InterpolatedString(parts));
            }
        }
    }

    /// Parse a value in a string, up to its `}`.
    ///
    /// # Returns
    /// The value, with its width and format if it has them.
    ///
    /// # Errors
    /// Fails at the first mistake.
    ///
    /// # Details
    /// In `{a ? b : c:X4}`, the expression takes the first `:`, as it belongs
    /// to the `?`. So a second one can only begin a format.
    fn parse_string_value(&mut self) -> Result<StringValue, Problem> {
        let value = self.parse_expression()?;
        let width = match self.take_sign(Sign::Comma) {
            true => Some(self.parse_expression()?),
            false => None,
        };
        let format = match self.take_sign(Sign::Colon) {
            true => Some(self.parse_format()?),
            false => None,
        };
        Ok(StringValue {
            value,
            width,
            format,
        })
    }

    /// Parse a format, behind its `:`.
    ///
    /// # Returns
    /// The format.
    ///
    /// # Errors
    /// Fails if it is not a letter, or if something else than a number up to
    /// 255 is behind it.
    fn parse_format(&mut self) -> Result<Format, Problem> {
        // For the lexer, X4 is a name.
        if let Some(TokenKind::Name(name)) = self.peek(0)
            && let Some(letter) = name.chars().next()
            && letter.is_ascii_alphabetic()
        {
            let digits = &name[1..];
            let number = digits.parse().ok();
            if number.is_some() || digits.is_empty() {
                let place = self.find_place();
                self.position += 1;
                return Ok(Format {
                    letter,
                    number,
                    place,
                });
            }
        }
        let text = "a format is one letter, with a number up to 255 behind it \
                    if it needs one, as in X4";
        Err(self.report_text(text))
    }

    /// Parse what stands behind `sizeof`.
    ///
    /// # Returns
    /// The size of a type or of a value.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_size(&mut self) -> Result<ExpressionKind, Problem> {
        self.take_required_sign(Sign::OpenBracket)?;
        let kind = if self.is_type_before(Sign::CloseBracket) {
            ExpressionKind::TypeSize(self.parse_type()?)
        } else {
            ExpressionKind::ValueSize(Box::new(self.parse_expression()?))
        };
        self.take_required_sign(Sign::CloseBracket)?;
        Ok(kind)
    }

    /// Parse the arguments of a call, behind the `(`.
    ///
    /// # Returns
    /// The arguments.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_arguments(&mut self) -> Result<Vec<Argument>, Problem> {
        let mut arguments = Vec::new();
        if self.take_sign(Sign::CloseBracket) {
            return Ok(arguments);
        }
        loop {
            arguments.push(self.parse_argument()?);
            if !self.take_sign(Sign::Comma) {
                self.take_required_sign(Sign::CloseBracket)?;
                return Ok(arguments);
            }
        }
    }

    /// Parse one argument of a call.
    ///
    /// # Returns
    /// The argument.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_argument(&mut self) -> Result<Argument, Problem> {
        if !self.take_keyword(Keyword::Out) {
            return Ok(Argument::Value(self.parse_value()?));
        }
        let is_ignored = self.has_sign(0, Sign::Comma)
            || self.has_sign(0, Sign::CloseBracket);
        if is_ignored {
            return Ok(Argument::IgnoredResult);
        }
        // As in C# with `out u8 key`. A new name has a declaration of its own.
        if self.is_declaration() {
            let name = self.find_type_end(0).and_then(|(end, _)| {
                match self.peek(end) {
                    Some(TokenKind::Name(name)) => Some(name.as_str()),
                    _ => None,
                }
            });
            let name = name.unwrap_or("NAME");
            let text = format!(
                "a call cannot declare a variable; declare {name} before it \
                 and write out {name} here"
            );
            return Err(self.report_text(&text));
        }
        Ok(Argument::Result(self.parse_unary()?))
    }

    /// Note that an expression or a block begins inside of another one.
    ///
    /// # Errors
    /// Fails if there are too many around it.
    pub(super) fn begin_level(&mut self) -> Result<(), Problem> {
        self.depth += 1;
        if self.depth <= super::MAXIMUM_DEPTH {
            return Ok(());
        }
        Err(Problem::new(
            self.find_place(),
            MessageKind::DeepNesting,
            "too many brackets or blocks are inside each other; split it"
                .to_string(),
        ))
    }
}
