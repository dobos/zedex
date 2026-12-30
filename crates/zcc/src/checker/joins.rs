//! Joining and comparing texts: `a + b`, `a += b`, `a == b`.
//!
//! `a + b + c` is not two sums, but one text of three *pieces*. So no result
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
//! the text goes to a variable, this does not matter. If it needs a hidden
//! place, as in `show(a + b)`, a cast has to say the size (D263):
//! `show((str[20])(a + b))`. This makes a copy, a variable without a name.
//!
//! **A text that surely does not fit** is an error: `str[4] a = "hello" + b;`
//! needs at least 6 bytes.

use super::Checker;
use super::expressions::build_text;
use super::texts::{MAXIMUM_TEXT, convert_text, is_text};
use super::typed::{Typed, TypedKind};
use super::types::{KnownKind, KnownType};
use crate::messages::{MessageKind, Place};
use crate::tree::{BinaryOperation, UnaryOperation};

impl Checker<'_> {
    /// Build an operation with a text on at least one side.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The joined text or the comparison, or nothing after a mistake.
    pub(super) fn build_text_operation(
        &mut self,
        operation: BinaryOperation,
        left: Typed,
        right: Typed,
        place: Place,
    ) -> Option<Typed> {
        if can_join(operation, &left, &right) {
            return Some(build_join(vec![left, right], place));
        }
        let is_different = operation == BinaryOperation::NotEqual;
        if !(is_different || operation == BinaryOperation::Equal)
            || !is_text(&left)
            || !is_text(&right)
        {
            self.report_text_operation(operation, &left, &right, place);
            return None;
        }
        let address = KnownType::new(KnownKind::TextAddress);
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

    /// Convert a text for a place that gets its characters.
    ///
    /// # Arguments
    /// * `value` - The text.
    /// * `size` - How many bytes the place has, or nothing if only the running
    ///   program knows it.
    ///
    /// # Returns
    /// The text, or nothing if it surely does not fit, which is reported.
    pub(super) fn convert_to_buffer(
        &mut self,
        mut value: Typed,
        size: Option<i64>,
    ) -> Option<Typed> {
        if let TypedKind::Text(text) = &value.kind {
            self.verify_text_fits(text, size, value.place)?;
            value.known = KnownType::new(KnownKind::Text(size));
            return Some(value);
        }
        self.verify_least_size(&value, size)?;
        Some(convert_text(value))
    }

    /// Verify that the constant pieces of a text fit into a place.
    ///
    /// # Arguments
    /// * `value` - The text.
    /// * `size` - How many bytes the place has, if this is known.
    ///
    /// # Returns
    /// Nothing if they do not fit, which is reported.
    pub(super) fn verify_least_size(
        &mut self,
        value: &Typed,
        size: Option<i64>,
    ) -> Option<()> {
        let pieces = match &value.kind {
            TypedKind::Join(pieces) => pieces.iter().collect(),
            _ => vec![value],
        };
        let constants = pieces.into_iter().filter_map(get_constant_text);
        let least = constants.map(|text| text.len() as i64).sum::<i64>() + 1;
        let Some(size) = size.filter(|size| *size < least) else {
            return Some(());
        };
        let text = format!(
            "this text needs at least {least} bytes with the 0 at its end, \
             but str[{size}] has only {size}"
        );
        self.report(value.place, MessageKind::WrongSize, text);
        None
    }

    /// Verify that it is known how large a hidden place for a text has to be.
    ///
    /// # Arguments
    /// * `value` - What is needed as an address. Only a joined text needs a
    ///   place for that.
    ///
    /// # Returns
    /// Nothing if the size is not known, which is reported.
    pub(super) fn verify_text_place(&mut self, value: &Typed) -> Option<()> {
        if !matches!(value.kind, TypedKind::Join(_))
            || value.known.kind != KnownKind::Text(None)
        {
            return Some(());
        }
        let reason = match find_length(value) {
            Some(length) => format!(
                "this text can need {} bytes, more than the {MAXIMUM_TEXT} \
                 of the largest str",
                length + 1
            ),
            None => "only the running program knows how long this text is"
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
/// True if it joins them or compares two texts, also those in quotes. All
/// other operators see only an address there.
pub(super) fn is_about_characters(
    operation: BinaryOperation,
    left: &Typed,
    right: &Typed,
) -> bool {
    let is_comparison = matches!(
        operation,
        BinaryOperation::Equal | BinaryOperation::NotEqual
    );
    can_join(operation, left, right)
        || (is_comparison && is_text(left) && is_text(right))
}

/// Check whether `+` joins two values.
///
/// # Arguments
/// * `operation` - The operation.
/// * `left` - The value in front of its sign.
/// * `right` - The value behind it.
///
/// # Returns
/// True for two texts, or a text and a character. In `"abc" + 1`, the text is
/// only an address, as in C.
fn can_join(operation: BinaryOperation, left: &Typed, right: &Typed) -> bool {
    operation == BinaryOperation::Add
        && (is_text(left) || is_text(right))
        && is_piece(left)
        && is_piece(right)
}

/// Check whether a value can be a piece of a text.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// True for a text and a character.
pub(super) fn is_piece(value: &Typed) -> bool {
    is_text(value) || value.known.kind == KnownKind::Char
}

/// Build one text from pieces.
///
/// # Arguments
/// * `values` - Texts and characters. Those that are joined themselves are
///   taken apart.
/// * `place` - Where the sign is.
///
/// # Returns
/// The joined text, or a constant if all pieces are.
pub(super) fn build_join(values: Vec<Typed>, place: Place) -> Typed {
    let values = values.into_iter().flat_map(|value| match value.kind {
        TypedKind::Join(pieces) => pieces,
        _ => vec![value],
    });
    let mut pieces: Vec<Typed> = Vec::new();
    for value in values {
        let first = pieces.last().and_then(get_constant_text);
        let second = get_constant_text(&value);
        if let (Some(first), Some(second)) = (first, second) {
            let place = pieces.pop().map_or(place, |piece| piece.place);
            pieces.push(build_text(&[first, second].concat(), place));
        } else {
            pieces.push(value);
        }
    }
    if let [piece] = &pieces[..]
        && let TypedKind::Text(text) = &piece.kind
    {
        return build_text(text, place);
    }
    // An empty text adds nothing.
    pieces.retain(|piece| get_constant_text(piece) != Some(vec![]));
    let mut joined = Typed::new(
        TypedKind::Join(pieces),
        KnownType::new(KnownKind::Text(None)),
        place,
    );
    let size = find_length(&joined).map(|length| length + 1);
    let size = size.filter(|size| *size <= MAXIMUM_TEXT);
    joined.known.kind = KnownKind::Text(size);
    joined
}

/// Get the characters of a constant piece.
///
/// # Arguments
/// * `piece` - A text or a character.
///
/// # Returns
/// The characters, or nothing if only the running program knows them.
fn get_constant_text(piece: &Typed) -> Option<Vec<u8>> {
    match &piece.kind {
        TypedKind::Text(text) => Some(text.clone()),
        TypedKind::Constant(byte) if piece.known.kind == KnownKind::Char => {
            Some(vec![*byte as u8])
        }
        _ => None,
    }
}

/// Find how many characters a text can have.
///
/// # Arguments
/// * `text` - The text, or a character.
///
/// # Returns
/// The largest number, without the 0. Nothing if it is not known.
fn find_length(text: &Typed) -> Option<i64> {
    match &text.kind {
        TypedKind::Text(text) => Some(text.len() as i64),
        TypedKind::Join(pieces) => pieces.iter().map(find_length).sum(),
        TypedKind::Convert(inner) if is_text(inner) => find_length(inner),
        TypedKind::Conditional(_, yes, no) if is_text(text) => {
            Some(find_length(yes)?.max(find_length(no)?))
        }
        _ => match text.known.kind {
            KnownKind::Char => Some(1),
            KnownKind::Text(size) => size.map(|size| size - 1),
            _ => None,
        },
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_joins.rs"]
mod tests;
