//! Calculating numbers while compiling.
//!
//! `#define`, `#if`, the size of an array or a `const` need a number at once,
//! so this module calculates the tree of an expression. It goes from the
//! leaves up: to know `a + b * c`, it asks for the value of `a` and of
//! `b * c`, and the product asks for `b` and `c` in the same way. The function
//! calls itself for each part.
//!
//! - All numbers have 64 bits and a sign. If a result does not fit, that is
//!   an error, it never becomes another number.
//! - `/` and `%` round towards 0, as in C and C#: `-7 / 2` is -3.
//! - A comparison is 1 or 0, and so are `true` and `false`.
//! - What a name stands for depends on the place: for `#if`, only the names
//!   of `#define` count. The same for `sizeof` and casts, which need types.
//!   So the caller brings its `Surroundings`, which answer these questions.

use crate::messages::{MessageKind, Place, Problem};
use crate::tree::{
    BinaryOperation, Expression, ExpressionKind, UnaryOperation,
};

/// How many bits a number has.
const BITS: i64 = 64;

/// A calculation is a value, or the reason why there is none. Without a
/// problem, the reason was reported already.
pub type Calculation = Result<i64, Option<Problem>>;

/// Surroundings know what is only valid at the place of a calculation.
pub trait Surroundings {
    /// Find the value of a name.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is used.
    ///
    /// # Returns
    /// The value.
    ///
    /// # Errors
    /// Fails if the name has no value that is known here.
    fn find_value(&mut self, name: &str, place: Place) -> Calculation;

    /// Calculate what is not possible everywhere, such as `sizeof` or a cast.
    ///
    /// # Arguments
    /// * `expression` - The expression.
    ///
    /// # Returns
    /// The value.
    ///
    /// # Errors
    /// Fails if it is not possible here either.
    fn calculate_special(&mut self, expression: &Expression) -> Calculation;
}

/// Names are the surroundings of `#define` and `#if`, the names of other
/// `#define` lines.
struct Names<F>(F);

impl<F: Fn(&str) -> Option<i64>> Surroundings for Names<F> {
    fn find_value(&mut self, name: &str, place: Place) -> Calculation {
        self.0(name).ok_or_else(|| {
            Some(Problem {
                place,
                kind: MessageKind::UnknownName,
                text: format!(
                    "{name} is unknown here; only names from a #define above \
                     and from -D are known"
                ),
            })
        })
    }

    fn calculate_special(&mut self, expression: &Expression) -> Calculation {
        let found = describe_special(expression);
        Err(Some(Problem {
            place: expression.place,
            kind: MessageKind::NoConstant,
            text: format!(
                "{found} is not possible in a calculation for #define or \
                 #if, only whole numbers, names and operators"
            ),
        }))
    }
}

/// Calculate the value of an expression for `#define` or `#if`.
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
pub fn calculate_value(
    expression: &Expression,
    find_value: &impl Fn(&str) -> Option<i64>,
) -> Result<i64, Problem> {
    let result = calculate_expression(expression, &mut Names(find_value));
    // These surroundings report nothing themselves.
    result.map_err(|problem| {
        problem.unwrap_or_else(|| report_wrong_result(expression.place))
    })
}

/// Calculate the value of an expression.
///
/// # Arguments
/// * `expression` - The expression.
/// * `surroundings` - What is known at its place.
///
/// # Returns
/// The value.
///
/// # Errors
/// Fails at the first mistake.
///
/// # Details
/// In `SIZE != 0 && 10 / SIZE > 1`, the right side does not matter if `SIZE`
/// is 0, so the division by 0 is no mistake. An unknown name always is one.
pub fn calculate_expression(
    expression: &Expression,
    surroundings: &mut impl Surroundings,
) -> Calculation {
    let place = expression.place;
    match &expression.kind {
        ExpressionKind::Number(value) => Ok(*value),
        ExpressionKind::Character(byte) => Ok(i64::from(*byte)),
        ExpressionKind::Truth(value) => Ok(i64::from(*value)),
        ExpressionKind::Name(name) => surroundings.find_value(name, place),
        // Something that is no constant is reported in front of its parts.
        ExpressionKind::Unary(
            UnaryOperation::Follow | UnaryOperation::Locate,
            _,
        ) => surroundings.calculate_special(expression),
        ExpressionKind::Unary(operation, inner) => {
            let value = calculate_expression(inner, surroundings)?;
            let result = calculate_unary(*operation, value);
            result.ok_or_else(|| Some(report_wrong_result(place)))
        }
        ExpressionKind::Binary(operation, left, right) => {
            let left = calculate_expression(left, surroundings)?;
            let right = calculate_expression(right, surroundings);
            let is_decided = match operation {
                BinaryOperation::LogicalAnd => left == 0,
                BinaryOperation::LogicalOr => left != 0,
                _ => false,
            };
            match right {
                Err(Some(problem))
                    if is_decided
                        && problem.kind == MessageKind::WrongCalculation =>
                {
                    Ok(i64::from(left != 0))
                }
                right => calculate_binary(*operation, left, right?, place)
                    .map_err(Some),
            }
        }
        _ => surroundings.calculate_special(expression),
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
fn calculate_unary(operation: UnaryOperation, value: i64) -> Option<i64> {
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
fn calculate_binary(
    operation: BinaryOperation,
    left: i64,
    right: i64,
    place: Place,
) -> Result<i64, Problem> {
    let report = |text: &str| Problem {
        place,
        kind: MessageKind::WrongCalculation,
        text: text.to_string(),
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
    Problem {
        place,
        kind: MessageKind::WrongCalculation,
        text: "the result does not fit into 64 bits".to_string(),
    }
}

/// Describe something that has no value of its own.
///
/// # Arguments
/// * `expression` - What was found.
///
/// # Returns
/// A few words for a message.
pub fn describe_special(expression: &Expression) -> &'static str {
    match &expression.kind {
        ExpressionKind::Fraction(_) => "a number with a fraction",
        ExpressionKind::Text(_) => "a text",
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
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_constants.rs"]
mod tests;
