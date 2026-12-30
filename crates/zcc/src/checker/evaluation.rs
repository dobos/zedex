//! Calculating typed expressions while compiling.
//!
//! Operators with constants on both sides are calculated at once, exactly.
//! What is left are calls of *constant functions* (D99):
//!
//! ```text
//! u8 mix(u8 ink, u8 paper) { return paper << 3 | ink; }
//! const u8 COLOUR = mix(1, 6);
//! ```
//!
//! The value is only needed for `COLOUR`, so it is calculated there. This goes
//! through the tree of the `return` with `ink` = 1 and `paper` = 6. Each step
//! has the type that it has in the running program and loses the same bits, so
//! a function gives the same result now and then.
//!
//! A function can call itself, `n < 2 ? 1 : n * f(n - 1)`. To end in any case,
//! the depth and the number of calls are limited.
//!
//! **Start values** of variables outside of functions are stored with the
//! program. They can be numbers, strings, lists and also addresses, which only
//! the assembler knows: `u8* place = &display[32];`.

use super::Checker;
use super::functions::get_returned_value;
use super::names::SymbolKind;
use super::operators::calculate_typed;
use super::typed::{CallForm, Typed, TypedKind};
use super::values::calculate_cast;
use crate::constants::calculate_unary;
use crate::messages::{MessageKind, Problem};
use crate::tree::{BinaryOperation, Storage, UnaryOperation};

/// How many calls of constant functions can be inside of each other.
const MAXIMUM_DEPTH: usize = 64;

/// How many calls one constant can need.
const MAXIMUM_CALLS: usize = 100_000;

/// An evaluation is a value, or nothing after a mistake that was reported.
type Evaluation = Result<i64, Option<Problem>>;

/// A frame has the parameters of the constant function that is calculated.
#[derive(Default)]
struct Frame {
    /// The parameters with their values.
    values: Vec<(String, i64)>,
    /// How many calls are around it.
    depth: usize,
}

impl Checker<'_> {
    /// Calculate an expression that has to be known now.
    ///
    /// # Arguments
    /// * `value` - The expression.
    ///
    /// # Returns
    /// Its value, or nothing after a mistake.
    pub(super) fn evaluate(&mut self, value: &Typed) -> Option<i64> {
        let result = self.evaluate_silently(value);
        self.report_evaluation(result)
    }

    /// Report the mistake of a calculation, if there is one.
    ///
    /// # Arguments
    /// * `result` - What the calculation gave.
    ///
    /// # Returns
    /// The result, or nothing after a mistake.
    fn report_evaluation<T>(
        &mut self,
        result: Result<T, Option<Problem>>,
    ) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(problem) => {
                if let Some(problem) = problem {
                    self.report(problem.place, problem.kind, problem.text);
                }
                None
            }
        }
    }

    /// Calculate an expression without a message.
    ///
    /// # Arguments
    /// * `value` - The expression.
    ///
    /// # Returns
    /// Its value.
    ///
    /// # Errors
    /// Fails at the first part that is not known, or has no result.
    fn evaluate_silently(&mut self, value: &Typed) -> Evaluation {
        // A constant in a function can need a calculation of its own.
        let old_calls = std::mem::take(&mut self.calls);
        let result = self.evaluate_part(value, &Frame::default());
        self.calls = old_calls;
        result
    }

    /// Calculate a part of an expression.
    ///
    /// # Arguments
    /// * `value` - The part.
    /// * `frame` - The values of the parameters.
    ///
    /// # Returns
    /// Its value.
    ///
    /// # Errors
    /// Fails if something is not known, or has no result.
    fn evaluate_part(&mut self, value: &Typed, frame: &Frame) -> Evaluation {
        let place = value.place;
        let kind = &value.known.kind;
        let is_simple = value.known.is_number() || value.known.is_condition();
        match &value.kind {
            TypedKind::Constant(number) => Ok(*number),
            TypedKind::Name(name, _) => {
                let mut values = frame.values.iter();
                match values.find(|(parameter, _)| parameter == name) {
                    Some((_, number)) => Ok(*number),
                    None => Err(Some(self.describe_name(name, value))),
                }
            }
            TypedKind::Unary(
                operation @ (UnaryOperation::Negate
                | UnaryOperation::Invert
                | UnaryOperation::Not),
                inner,
            ) => {
                let number = self.evaluate_part(inner, frame)?;
                let result = calculate_unary(*operation, number).ok_or(None)?;
                Ok(calculate_cast(result, kind))
            }
            TypedKind::Binary(operation, left, right) if is_simple => {
                let first = self.evaluate_part(left, frame)?;
                let decided = match operation {
                    BinaryOperation::LogicalAnd => first == 0,
                    BinaryOperation::LogicalOr => first != 0,
                    _ => false,
                };
                if decided {
                    return Ok(first);
                }
                let second = self.evaluate_part(right, frame)?;
                calculate_typed(*operation, first, second, kind, place)
                    .map_err(Some)
            }
            TypedKind::Conditional(condition, yes, no) if is_simple => {
                let is_true = self.evaluate_part(condition, frame)? != 0;
                self.evaluate_part(if is_true { yes } else { no }, frame)
            }
            TypedKind::Convert(inner) if is_simple => {
                let number = self.evaluate_part(inner, frame)?;
                Ok(calculate_cast(number, kind))
            }
            TypedKind::Call(name, arguments, form)
                if is_simple && !matches!(form, CallForm::Pointer(_)) =>
            {
                let mut values = Vec::new();
                for argument in arguments {
                    values.push(self.evaluate_part(argument, frame)?);
                }
                self.evaluate_call(name, values, value, frame.depth)
            }
            _ => Err(Some(report_no_constant(value))),
        }
    }

    /// Calculate the result of a constant function.
    ///
    /// # Arguments
    /// * `name` - Its name.
    /// * `values` - The values of its arguments.
    /// * `call` - The call.
    /// * `depth` - How many calls are around this one.
    ///
    /// # Returns
    /// The result.
    ///
    /// # Errors
    /// Fails if it is no constant function, does not end, or has no result.
    /// The message is about the call, and names the functions on the way.
    fn evaluate_call(
        &mut self,
        name: &str,
        values: Vec<i64>,
        call: &Typed,
        depth: usize,
    ) -> Evaluation {
        let report =
            |kind, text| Err(Some(Problem::new(call.place, kind, text)));
        let (index, symbol) = self.find_symbol(name).ok_or(None)?;
        let SymbolKind::Function(function) = symbol.kind else {
            return Err(None);
        };
        if get_returned_value(function).is_none() {
            let text = format!(
                "{name} is only known when the program runs; for a constant, \
                 a function has to consist of one return with a value"
            );
            return report(MessageKind::NoConstant, text);
        }
        self.calls += 1;
        if depth == MAXIMUM_DEPTH || self.calls > MAXIMUM_CALLS {
            let text = format!(
                "{name} does not come to an end; a constant can need \
                 {MAXIMUM_CALLS} calls, {MAXIMUM_DEPTH} of them inside of \
                 each other"
            );
            return report(MessageKind::WrongCalculation, text);
        }
        let body = self.find_body(index).ok_or(None)?;
        let parameters = function.parameters.iter();
        let names = parameters.map(|parameter| parameter.name.clone());
        let frame = Frame {
            values: names.zip(values).collect(),
            depth: depth + 1,
        };
        self.evaluate_part(&body, &frame).map_err(|problem| {
            let mut problem = problem?;
            // The end of a circle would name the same function 64 times.
            let rest = problem.text.strip_prefix(name);
            if !rest.is_some_and(|rest| rest.starts_with([':', ' '])) {
                problem.text = format!("{name}: {}", problem.text);
            }
            problem.place = call.place;
            Some(problem)
        })
    }

    /// Describe the mistake that a name has no value yet.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `value` - The expression that is the name.
    ///
    /// # Returns
    /// The problem.
    fn describe_name(&self, name: &str, value: &Typed) -> Problem {
        let symbol = self.find_symbol(name).map(|(_, symbol)| symbol.kind);
        let found = match symbol {
            Some(SymbolKind::Variable(variables, _))
                if variables.storage == Storage::External =>
            {
                "extern"
            }
            _ if value.known.is_read_only() => "in memory",
            _ => "a variable",
        };
        let text = format!(
            "{name} is {found}, but this has to be known when compiling"
        );
        Problem::new(value.place, MessageKind::NoConstant, text)
    }

    /// Calculate all numbers in a value that is stored with the program.
    ///
    /// # Arguments
    /// * `value` - The start value of a variable.
    ///
    /// # Returns
    /// The value, in which only numbers, strings and addresses are left.
    /// Nothing after a mistake.
    pub(super) fn evaluate_data(&mut self, value: Typed) -> Option<Typed> {
        let result = self.evaluate_stored(value);
        self.report_evaluation(result)
    }

    /// Calculate all numbers in a part of a stored value.
    ///
    /// # Arguments
    /// * `value` - The part.
    ///
    /// # Returns
    /// The part with its numbers.
    ///
    /// # Errors
    /// Fails if something is only known when the program runs.
    fn evaluate_stored(
        &mut self,
        value: Typed,
    ) -> Result<Typed, Option<Problem>> {
        let is_simple = value.known.is_number() || value.known.is_condition();
        let kind = match value.kind {
            // An address as a number.
            TypedKind::Convert(inner)
                if !is_simple || inner.known.is_address() =>
            {
                let is_place = inner.known.kind.is_array()
                    && !matches!(inner.kind, TypedKind::StringConstant(_));
                TypedKind::Convert(Box::new(if is_place {
                    self.evaluate_place(*inner)?
                } else {
                    self.evaluate_stored(*inner)?
                }))
            }
            _ if is_simple => {
                let number = self.evaluate_silently(&value)?;
                TypedKind::Constant(number)
            }
            TypedKind::Fraction(_)
            | TypedKind::StringConstant(_)
            | TypedKind::Function(_) => value.kind,
            TypedKind::List(values) => {
                let values = values.into_iter();
                let values: Result<_, _> =
                    values.map(|part| self.evaluate_stored(part)).collect();
                TypedKind::List(values?)
            }
            TypedKind::Unary(UnaryOperation::Locate, place) => {
                let place = Box::new(self.evaluate_place(*place)?);
                TypedKind::Unary(UnaryOperation::Locate, place)
            }
            // String + 1, or an address and a number in any order.
            TypedKind::Binary(operation, left, right) => TypedKind::Binary(
                operation,
                Box::new(self.evaluate_stored(*left)?),
                Box::new(self.evaluate_stored(*right)?),
            ),
            TypedKind::Name(ref name, _) => {
                return Err(Some(self.describe_name(name, &value)));
            }
            _ => return Err(Some(report_no_constant(&value))),
        };
        Ok(Typed { kind, ..value })
    }

    /// Verify that something has an address that does not change.
    ///
    /// # Arguments
    /// * `value` - Something in memory.
    ///
    /// # Returns
    /// The same with all its numbers calculated.
    ///
    /// # Errors
    /// Fails if the address is only known when the program runs.
    fn evaluate_place(
        &mut self,
        value: Typed,
    ) -> Result<Typed, Option<Problem>> {
        let kind = match value.kind {
            TypedKind::Name(ref name, _) => {
                let local = self.position.scopes.find(name);
                if local.is_some_and(|local| local.word != "static") {
                    let text = format!(
                        "{name} only has an address while its function runs"
                    );
                    let kind = MessageKind::NoConstant;
                    return Err(Some(Problem::new(value.place, kind, text)));
                }
                value.kind
            }
            TypedKind::Field(inner, name) => {
                TypedKind::Field(Box::new(self.evaluate_place(*inner)?), name)
            }
            TypedKind::Element(array, index) => {
                let is_pointer = array.known.is_pointer();
                let array = if is_pointer {
                    self.evaluate_stored(*array)?
                } else {
                    self.evaluate_place(*array)?
                };
                let index = self.evaluate_stored(*index)?;
                TypedKind::Element(Box::new(array), Box::new(index))
            }
            TypedKind::Unary(UnaryOperation::Follow, address) => {
                let address = Box::new(self.evaluate_stored(*address)?);
                TypedKind::Unary(UnaryOperation::Follow, address)
            }
            _ => return Err(Some(report_no_constant(&value))),
        };
        Ok(Typed { kind, ..value })
    }
}

/// Describe the mistake that something is only known when the program runs.
///
/// # Arguments
/// * `value` - The expression.
///
/// # Returns
/// The problem.
fn report_no_constant(value: &Typed) -> Problem {
    let found = match &value.kind {
        TypedKind::Assign(None, ..) => "= (== compares)",
        TypedKind::Assign(..) | TypedKind::Step(..) => "changing a value",
        TypedKind::Call(_, _, CallForm::Pointer(_)) => {
            "a call through a pointer"
        }
        TypedKind::Call(..) => "a call without a number as its result",
        TypedKind::Unary(UnaryOperation::Locate, _) => "an address",
        TypedKind::Convert(inner) if inner.known.is_address() => "an address",
        TypedKind::StringPieces(_) => "the pieces of a string",
        TypedKind::Concatenation(_)
        | TypedKind::StringCopy(_)
        | TypedKind::AlignedString(..)
        | TypedKind::FormattedValue(..) => "joining strings",
        TypedKind::StringSize(_) => {
            "the size of a parameter str, which the caller passes,"
        }
        TypedKind::Binary(..) | TypedKind::Conditional(..) => {
            "a calculation with addresses"
        }
        _ => "reading memory",
    };
    let text = format!(
        "{found} is not possible here, because the value has to be known when \
         compiling"
    );
    Problem::new(value.place, MessageKind::NoConstant, text)
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_evaluation.rs"]
mod tests;
