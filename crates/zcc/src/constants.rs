//! Calculating numbers while compiling.
//!
//! `#define` and `#if` need a number at once, so this module calculates the
//! tree of an expression. It goes from the leaves up: to know `a + b * c`, it
//! asks for the value of `a` and of `b * c`, and the product asks for `b` and
//! `c` in the same way. The function calls itself for each part.
//!
//! - All numbers have 64 bits and a sign. If a result does not fit, that is
//!   an error, it never becomes another number.
//! - `/` and `%` round towards 0, as in C and C#: `-7 / 2` is -3.
//! - A comparison is 1 or 0, and so are `true` and `false`.
//! - What needs types, such as `sizeof` and casts, is not possible here.
//!   Types are only known when all files are read. The checker calculates with
//!   them, and uses the operations from here.

use crate::messages::{MessageKind, Place, Problem};
use crate::tree::{
    BinaryOperation, Expression, ExpressionKind, UnaryOperation,
};

/// How many bits a number has.
const BITS: i64 = 64;

/// Calculate the value of an expression.
///
/// # Arguments
/// * `expression` - The expression.
/// * `find_value` - Finds the value of a name, or nothing if it is unknown.
///
/// # Returns
/// The value.
///
/// # Errors
/// Fails at the first mistake: an unknown name, something that is no constant,
/// or a calculation without a result.
///
/// # Details
/// In `SIZE != 0 && 10 / SIZE > 1`, the right side does not matter if `SIZE`
/// is 0, so the division by 0 is no mistake. An unknown name always is one.
pub fn calculate_value(
    expression: &Expression,
    find_value: &impl Fn(&str) -> Option<i64>,
) -> Result<i64, Problem> {
    let place = expression.place;
    match &expression.kind {
        ExpressionKind::Number(value) => Ok(*value),
        ExpressionKind::Character(byte) => Ok(i64::from(*byte)),
        ExpressionKind::Truth(value) => Ok(i64::from(*value)),
        ExpressionKind::Name(name) => find_value(name).ok_or_else(|| {
            let text = format!(
                "{name} is unknown here; only names from a #define above \
                 and from -D are known"
            );
            Problem::new(place, MessageKind::UnknownName, text)
        }),
        ExpressionKind::Unary(operation, inner) => {
            // Something that is no constant is reported in front of its parts.
            if let UnaryOperation::Follow | UnaryOperation::Locate = operation {
                return Err(report_no_constant(expression));
            }
            let value = calculate_value(inner, find_value)?;
            calculate_unary(*operation, value)
                .ok_or_else(|| report_wrong_result(place))
        }
        ExpressionKind::Binary(operation, left, right) => {
            let left = calculate_value(left, find_value)?;
            let right = calculate_value(right, find_value);
            let is_decided = match operation {
                BinaryOperation::LogicalAnd => left == 0,
                BinaryOperation::LogicalOr => left != 0,
                _ => false,
            };
            match right {
                Err(problem)
                    if is_decided
                        && problem.kind == MessageKind::WrongCalculation =>
                {
                    Ok(i64::from(left != 0))
                }
                right => calculate_binary(*operation, left, right?, place),
            }
        }
        _ => Err(report_no_constant(expression)),
    }
}

/// Calculate an operation with one value.
///
/// # Arguments
/// * `operation` - The operation.
/// * `value` - The value.
///
/// # Returns
/// The result, or nothing if it does not fit.
pub fn calculate_unary(operation: UnaryOperation, value: i64) -> Option<i64> {
    match operation {
        UnaryOperation::Negate => value.checked_neg(),
        UnaryOperation::Invert => Some(!value),
        UnaryOperation::Not => Some(i64::from(value == 0)),
        UnaryOperation::Follow | UnaryOperation::Locate => None,
    }
}

/// Calculate an operation with two values.
///
/// # Arguments
/// * `operation` - The operation.
/// * `left` - The value in front of its sign.
/// * `right` - The value behind it.
/// * `place` - Where the sign is.
///
/// # Returns
/// The result.
///
/// # Errors
/// Fails if there is none, or if it does not fit into 64 bits.
pub fn calculate_binary(
    operation: BinaryOperation,
    left: i64,
    right: i64,
    place: Place,
) -> Result<i64, Problem> {
    let report = |text: &str| {
        Problem::new(place, MessageKind::WrongCalculation, text.to_string())
    };
    let is_division = matches!(
        operation,
        BinaryOperation::Divide | BinaryOperation::Remainder
    );
    if is_division && right == 0 {
        return Err(report("this divides by 0"));
    }
    let is_shift = matches!(
        operation,
        BinaryOperation::ShiftLeft | BinaryOperation::ShiftRight
    );
    if is_shift && !(0..BITS).contains(&right) {
        let text = format!("a number can be shifted by 0 to 63, not {right}");
        return Err(report(&text));
    }
    let result = match operation {
        BinaryOperation::Multiply => left.checked_mul(right),
        BinaryOperation::Divide => left.checked_div(right),
        BinaryOperation::Remainder => left.checked_rem(right),
        BinaryOperation::Add => left.checked_add(right),
        BinaryOperation::Subtract => left.checked_sub(right),
        // Shifted back, it is only the same if no bit was lost.
        BinaryOperation::ShiftLeft => {
            Some(left << right).filter(|result| result >> right == left)
        }
        BinaryOperation::ShiftRight => Some(left >> right),
        BinaryOperation::Less => Some(i64::from(left < right)),
        BinaryOperation::LessOrEqual => Some(i64::from(left <= right)),
        BinaryOperation::Greater => Some(i64::from(left > right)),
        BinaryOperation::GreaterOrEqual => Some(i64::from(left >= right)),
        BinaryOperation::Equal => Some(i64::from(left == right)),
        BinaryOperation::NotEqual => Some(i64::from(left != right)),
        BinaryOperation::And => Some(left & right),
        BinaryOperation::ExclusiveOr => Some(left ^ right),
        BinaryOperation::Or => Some(left | right),
        BinaryOperation::LogicalAnd => Some(i64::from(left != 0 && right != 0)),
        BinaryOperation::LogicalOr => Some(i64::from(left != 0 || right != 0)),
    };
    result.ok_or_else(|| report_wrong_result(place))
}

/// Describe the mistake that a result is too large.
///
/// # Arguments
/// * `place` - Where the sign of the operation is.
///
/// # Returns
/// The problem.
fn report_wrong_result(place: Place) -> Problem {
    let text = "the result does not fit into 64 bits".to_string();
    Problem::new(place, MessageKind::WrongCalculation, text)
}

/// Describe the mistake that something cannot be calculated here.
///
/// # Arguments
/// * `expression` - What was found.
///
/// # Returns
/// The problem.
fn report_no_constant(expression: &Expression) -> Problem {
    let found = match &expression.kind {
        ExpressionKind::Fraction(_) => "a number with a fraction",
        ExpressionKind::StringConstant(_) => "a string",
        ExpressionKind::List(_) => "a list",
        ExpressionKind::Assign(None, ..) => "= (== compares)",
        ExpressionKind::Assign(..) | ExpressionKind::Step(..) => {
            "changing a value"
        }
        ExpressionKind::Conditional(..) => "? :",
        ExpressionKind::Cast(..) => "a cast",
        ExpressionKind::TypeSize(_) | ExpressionKind::ValueSize(_) => "sizeof",
        ExpressionKind::Call(..) => "a call",
        ExpressionKind::Unary(UnaryOperation::Locate, _) => "an address",
        _ => "reading memory",
    };
    let text = format!(
        "{found} is not possible in a calculation for #define or #if, only \
         whole numbers, names and operators"
    );
    Problem::new(expression.place, MessageKind::NoConstant, text)
}

#[cfg(test)]
#[path = "../tests/unit/test_constants.rs"]
mod tests;
