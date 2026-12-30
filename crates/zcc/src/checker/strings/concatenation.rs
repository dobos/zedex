//! Joining and comparing strings: `a + b`, `a += b`, `a == b`.
//!
//! `a + b + c` is not two sums, but one string of three *pieces*. So no result
//! in between needs memory:
//!
//! ```text
//! line = name + ": " + '#';       join: str[24]
//!                                 ├─ name: str[20]
//!                                 └─ ": #": char[4]
//! ```
//!
//! Constant pieces beside each other are joined here already.
//!
//! **How long is it?** Each piece has a largest length: 19 characters for a
//! `str[20]`, 1 for a `char`. The sum and the 0 are the size of the whole. For
//! a `const str` and a parameter `str`, only the running program knows it. If
//! the string goes to a variable, this does not matter. If it needs a hidden
//! place, as in `show(a + b)`, a cast has to say the size (D263):
//! `show((str[20])(a + b))`. This makes a copy, a variable without a name.
//!
//! **A string that surely does not fit** is an error: `str[4] a = "hello" + b;`
//! needs at least 6 bytes. Constants, characters and values with a width always
//! have the same length (D294).

use super::{MAXIMUM_STRING, convert_string, is_string, list_pieces};
use crate::checker::Checker;
use crate::checker::expressions::build_string;
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::{KnownKind, KnownType};
use crate::messages::{MessageKind, Place};
use crate::tree::{BinaryOperation, UnaryOperation};

impl Checker<'_> {
    /// Build an operation with a string on at least one side.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The concatenated string or the comparison, or nothing after a mistake.
    pub(in crate::checker) fn build_string_operation(
        &mut self,
        operation: BinaryOperation,
        left: Typed,
        right: Typed,
        place: Place,
    ) -> Option<Typed> {
        if can_concatenate(operation, &left, &right) {
            return Some(build_concatenation(vec![left, right], place));
        }
        let is_different = operation == BinaryOperation::NotEqual;
        if !(is_different || operation == BinaryOperation::Equal)
            || !is_string(&left)
            || !is_string(&right)
        {
            self.report_string_operation(operation, &left, &right, place);
            return None;
        }
        let address = KnownType::new(KnownKind::StringAddress);
        let left = Box::new(self.convert(left, &address)?);
        let right = Box::new(self.convert(right, &address)?);
        let known = KnownType::new(KnownKind::Bool);
        let kind = TypedKind::Binary(BinaryOperation::Equal, left, right);
        let equal = Typed::new(kind, known.clone(), place);
        if !is_different {
            return Some(equal);
        }
        let kind = TypedKind::Unary(UnaryOperation::Not, Box::new(equal));
        Some(Typed::new(kind, known, place))
    }

    /// Convert a string for a place that gets its characters.
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `size` - How many bytes the place has, or nothing if only the running
    ///   program knows it.
    ///
    /// # Returns
    /// The string, or nothing if it surely does not fit, which is reported.
    pub(in crate::checker) fn convert_to_buffer(
        &mut self,
        mut value: Typed,
        size: Option<i64>,
    ) -> Option<Typed> {
        if let TypedKind::StringConstant(characters) = &value.kind {
            self.verify_string_fits(characters, size, value.place)?;
            value.known = KnownType::new(KnownKind::String(size));
            return Some(value);
        }
        self.verify_least_size(&value, size)?;
        self.warn_truncated_value(&value, size);
        Some(convert_string(value))
    }

    /// Verify that a string can fit into a place at all (D294).
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `size` - How many bytes the place has, if this is known.
    ///
    /// # Returns
    /// Nothing if they do not fit, which is reported.
    pub(in crate::checker) fn verify_least_size(
        &mut self,
        value: &Typed,
        size: Option<i64>,
    ) -> Option<()> {
        let pieces = list_pieces(value);
        let least = pieces.into_iter().map(find_least_length).sum::<i64>() + 1;
        let Some(size) = size.filter(|size| *size < least) else {
            return Some(());
        };
        let text = format!(
            "this string needs at least {least} bytes with the 0 at its end, \
             but str[{size}] has only {size}"
        );
        self.report(value.place, MessageKind::WrongSize, text);
        None
    }

    /// Verify that it is known how large a hidden place for a string has to be.
    ///
    /// # Arguments
    /// * `value` - What is needed as an address. Only a concatenated string
    ///   needs a place for that.
    ///
    /// # Returns
    /// Nothing if the size is not known, which is reported.
    pub(in crate::checker) fn verify_string_place(
        &mut self,
        value: &Typed,
    ) -> Option<()> {
        if !matches!(value.kind, TypedKind::Concatenation(_))
            || value.known.kind != KnownKind::String(None)
        {
            return Some(());
        }
        let reason = match find_length(value) {
            Some(length) => format!(
                "this string can need {} bytes, more than the {MAXIMUM_STRING} \
                 of the largest str",
                length + 1
            ),
            None => "only the running program knows how long this string is"
                .to_string(),
        };
        let text = format!(
            "{reason}, so its hidden place needs a size; a cast gives it one, \
             as in (str[20])(a + b)"
        );
        self.report(value.place, MessageKind::WrongSize, text);
        None
    }
}

/// Check whether an operator is about the characters of two values.
///
/// # Arguments
/// * `operation` - The operation.
/// * `left` - The value in front of its sign.
/// * `right` - The value behind it.
///
/// # Returns
/// True if it joins them or compares two strings, also those in quotes. All
/// other operators see only an address there.
pub(in crate::checker) fn is_about_characters(
    operation: BinaryOperation,
    left: &Typed,
    right: &Typed,
) -> bool {
    let is_comparison = matches!(
        operation,
        BinaryOperation::Equal | BinaryOperation::NotEqual
    );
    can_concatenate(operation, left, right)
        || (is_comparison && is_string(left) && is_string(right))
}

/// Check whether `+` joins two values.
///
/// # Arguments
/// * `operation` - The operation.
/// * `left` - The value in front of its sign.
/// * `right` - The value behind it.
///
/// # Returns
/// True for two strings, or a string and a character. In `"abc" + 1`, the
/// string is only an address, as in C.
fn can_concatenate(
    operation: BinaryOperation,
    left: &Typed,
    right: &Typed,
) -> bool {
    operation == BinaryOperation::Add
        && (is_string(left) || is_string(right))
        && is_piece(left)
        && is_piece(right)
}

/// Check whether a value can be a piece of a string.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// True for a string and a character.
pub(in crate::checker) fn is_piece(value: &Typed) -> bool {
    is_string(value) || value.known.kind == KnownKind::Char
}

/// Build one string from pieces.
///
/// # Arguments
/// * `values` - Strings and characters. Those that are joined themselves are
///   taken apart.
/// * `place` - Where the sign is.
///
/// # Returns
/// The concatenated string, or a constant if all pieces are.
pub(in crate::checker) fn build_concatenation(
    values: Vec<Typed>,
    place: Place,
) -> Typed {
    let values = values.into_iter().flat_map(|value| match value.kind {
        TypedKind::Concatenation(pieces) => pieces,
        _ => vec![value],
    });
    let mut pieces: Vec<Typed> = Vec::new();
    for value in values {
        let first = pieces.last().and_then(get_constant_string);
        let second = get_constant_string(&value);
        if let (Some(first), Some(second)) = (first, second) {
            let place = pieces.pop().map_or(place, |piece| piece.place);
            pieces.push(build_string(&[first, second].concat(), place));
        } else {
            pieces.push(value);
        }
    }
    if let [piece] = &pieces[..]
        && let TypedKind::StringConstant(characters) = &piece.kind
    {
        return build_string(characters, place);
    }
    // An empty string adds nothing.
    pieces.retain(|piece| get_constant_string(piece) != Some(vec![]));
    let mut joined = Typed::new(
        TypedKind::Concatenation(pieces),
        KnownType::new(KnownKind::String(None)),
        place,
    );
    let size = find_length(&joined).map(|length| length + 1);
    let size = size.filter(|size| *size <= MAXIMUM_STRING);
    joined.known.kind = KnownKind::String(size);
    joined
}

/// Get the characters of a constant piece.
///
/// # Arguments
/// * `piece` - A string or a character.
///
/// # Returns
/// The characters, or nothing if only the running program knows them.
pub(super) fn get_constant_string(piece: &Typed) -> Option<Vec<u8>> {
    match &piece.kind {
        TypedKind::StringConstant(characters) => Some(characters.clone()),
        TypedKind::Constant(byte) if piece.known.kind == KnownKind::Char => {
            Some(vec![*byte as u8])
        }
        _ => None,
    }
}

/// Find how many characters a piece has at least.
///
/// # Arguments
/// * `piece` - A string or a character.
///
/// # Returns
/// The exact number for a constant, a character and a string with a width. 0
/// for all others, also for a constant number that may become stars.
pub(super) fn find_least_length(piece: &Typed) -> i64 {
    match piece.kind {
        TypedKind::AlignedString(_, width) => width.abs(),
        _ if piece.known.kind == KnownKind::Char => 1,
        _ => get_constant_string(piece).map_or(0, |c| c.len() as i64),
    }
}

/// Find how many characters a string can have.
///
/// # Arguments
/// * `string` - The string, or a character.
///
/// # Returns
/// The largest number, without the 0. Nothing if it is not known.
pub(crate) fn find_length(string: &Typed) -> Option<i64> {
    match &string.kind {
        TypedKind::StringConstant(characters) => Some(characters.len() as i64),
        TypedKind::Concatenation(pieces) => {
            pieces.iter().map(find_length).sum()
        }
        TypedKind::Convert(inner) if is_string(inner) => find_length(inner),
        TypedKind::Conditional(_, yes, no) if is_string(string) => {
            Some(find_length(yes)?.max(find_length(no)?))
        }
        _ => match string.known.kind {
            KnownKind::Char => Some(1),
            KnownKind::String(size) => size.map(|size| size - 1),
            _ => None,
        },
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/checker/strings/test_concatenation.rs"]
mod tests;
