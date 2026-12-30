//! Texts with values: `$"n = {n}!"`.
//!
//! This is the same as joining: `$"{a}{b}"` is `a + b`. What is new is that a
//! value can be a number or a struct. A function of the program makes a text
//! of it, and is found by its name, as for an operator:
//!
//! | Value | Function |
//! |---|---|
//! | `u16` | `str[6] format_u16(u16 value)` |
//! | `struct Point` | `str[14] format_Point(in Point value)` |
//!
//! The type of the result says how long the text can be. So the size of the
//! whole is known, as in `str line = $"n = {n}!";`:
//!
//! ```text
//! join: str[11]                   4 + 5 + 1 characters and the 0
//! ├─ "n = ": char[5]
//! ├─ value: str[6]
//! │  └─ call format_u16: str[6]
//! │     └─ n: u16
//! └─ "!": char[2]
//! ```
//!
//! A constant number is written here already, so the program has no function
//! for it.
//!
//! **A value is never cut off.** `12345` as `123` would look right and be
//! wrong. If the text of a value does not fit, stars fill the place (D264).
//! That is why it is marked with `Formatted`. A text in `{}` is cut off as
//! everywhere, because one sees that.

use super::expressions::build_text;
use super::joins::{build_join, is_piece};
use super::typed::{CallForm, Typed, TypedKind};
use super::types::{KnownKind, KnownType};
use super::{Checker, SymbolKind};
use crate::messages::{MessageKind, Place};
use crate::tree::{Direction, TextPart};

impl Checker<'_> {
    /// Find the types of a text with values.
    ///
    /// # Arguments
    /// * `parts` - Its parts.
    /// * `place` - Where it begins.
    ///
    /// # Returns
    /// The joined text, or a constant if all values are. Nothing after a
    /// mistake.
    pub(super) fn type_joined_text(
        &mut self,
        parts: &[TextPart],
        place: Place,
    ) -> Option<Typed> {
        // All values are looked at, also behind a mistake.
        let pieces: Vec<_> = parts
            .iter()
            .map(|part| match part {
                TextPart::Characters(text) => Some(build_text(text, place)),
                TextPart::Value(value) => {
                    let value = self.type_expression(value)?;
                    self.convert_to_piece(value)
                }
            })
            .collect();
        let pieces = pieces.into_iter().collect::<Option<Vec<_>>>()?;
        Some(build_join(pieces, place))
    }

    /// Convert a value to a piece of a text.
    ///
    /// # Arguments
    /// * `value` - The value.
    ///
    /// # Returns
    /// A text or a character as it is, and the text of everything else.
    /// Nothing after a mistake.
    fn convert_to_piece(&mut self, value: Typed) -> Option<Typed> {
        self.verify_value(&value)?;
        if is_piece(&value) {
            return Some(value);
        }
        let place = value.place;
        if let Some(number) = value.get_value()
            && value.known.is_number()
        {
            return Some(build_text(number.to_string().as_bytes(), place));
        }
        if value.known.is_address() || value.known.kind.is_array() {
            let text = format!(
                "{} is an address, not a text; the cast (const str) says that \
                 there is a text with a 0 at its end, and (u16) gives the \
                 number",
                value.known
            );
            self.report(place, MessageKind::WrongType, text);
            return None;
        }
        let call = self.build_format_call(value)?;
        let known = call.known.clone();
        let kind = TypedKind::Formatted(Box::new(call));
        Some(Typed::new(kind, known, place))
    }

    /// Build the call of the function that makes a text of a value.
    ///
    /// # Arguments
    /// * `value` - The value.
    ///
    /// # Returns
    /// The call. Nothing if there is no such function, or if it has other
    /// types, which is reported.
    fn build_format_call(&mut self, value: Typed) -> Option<Typed> {
        let place = value.place;
        let kind = value.known.kind.clone();
        let function = format!("format_{kind}");
        let is_structure = matches!(kind, KnownKind::Structure(_));
        let word = if is_structure { "in " } else { "" };
        let head = format!("str[SIZE] {function}({word}{kind} value)");
        let found = self.find_symbol(&function);
        let Some((index, SymbolKind::Function(_))) =
            found.map(|(index, symbol)| (index, symbol.kind))
        else {
            let source = if value.known.is_number() {
                "; import <strings.zc>; has it, with the option -L library"
            } else {
                ""
            };
            let text = format!("this needs a function {head}{source}");
            self.report(place, MessageKind::WrongType, text);
            return None;
        };
        let signature = self.find_signature(index)?;
        // Nothing stands for a type with a mistake, which is reported there.
        let result = signature.result?;
        let is_right = matches!(result.kind, KnownKind::Text(Some(_)))
            && matches!(&signature.parameters[..], [parameter]
                if parameter.direction != Direction::Out
                    && parameter
                        .known
                        .as_ref()
                        .is_none_or(|known| known.kind == kind));
        if !is_right {
            let text = format!(
                "this needs {head}, but the function with this name has other \
                 types"
            );
            self.report(place, MessageKind::WrongArguments, text);
            return None;
        }
        // Like an operator, it gets the value and not the variable.
        let call = TypedKind::Call(function, vec![value], CallForm::Operator);
        Some(Typed::new(call, KnownType::new(result.kind), place))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_formats.rs"]
mod tests;
