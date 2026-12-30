//! A string for a function that asks for its pieces.
//!
//! ```text
//! function bool Piece(u8 number, out const char* text);
//!
//! void print(Piece get_piece);
//!
//! print("hello");                    a string instead of a function
//! ```
//!
//! `print` never gets the string itself, but a function that says where piece
//! 0 is, piece 1 and so on, and returns false behind the last one. The compiler
//! makes this *callback* (D266, D270). It does so for an argument whose
//! parameter is a pointer to a function with exactly this signature. The name
//! of the type does not matter, nor that of the function.
//!
//! **What the callback is.** `print` calls an address and only passes the
//! number of the piece. So at this address, there is code that knows which
//! string is meant, and goes on to a function of the library:
//!
//! ```text
//! a constant            CALL produce_constant     in the program, and the
//!                       "hello", 0                characters are behind it
//!
//! any other string      LD HL,name                6 bytes in the frame
//!                       JP produce_str
//! ```
//!
//! `CALL` leaves the address behind itself on the stack, which is that of the
//! characters. So all constants share one function. If the library does not
//! have it, as the one for all processors, a constant is treated like any other
//! string.
//!
//! Such a string is one piece. If it is put together from several, as `$"n =
//! {n}"`, it is written to a buffer first, as for a `const str`.
//!
//! The 6 bytes belong to the statement, like a buffer without a name. So only
//! an argument can be a callback: a variable would keep it for too long.

use crate::checker::Checker;
use crate::checker::attributes::find_attribute;
use crate::checker::functions::Signature;
use crate::checker::strings::{get_string_source, is_string};
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::{KnownKind, KnownType};
use crate::intermediate::{CONSTANT_PRODUCER, STRING_PRODUCER};
use crate::messages::MessageKind;
use crate::tree::Direction;

/// The attributes that change how a function is called.
const CALL_ATTRIBUTES: [&str; 4] =
    ["returns", "changes", "noreturn", "interrupt"];

impl Checker<'_> {
    /// Check whether a function that is called through a pointer gives the
    /// pieces of a string.
    ///
    /// # Arguments
    /// * `kind` - The type of a parameter.
    ///
    /// # Returns
    /// True for `function bool Piece(u8 number, out const char* text);`, with
    /// any names.
    pub(in crate::checker) fn is_piece_type(
        &mut self,
        kind: &KnownKind,
    ) -> bool {
        let KnownKind::Function(name) = kind else {
            return false;
        };
        let Some((index, _)) = self.find_symbol(name) else {
            return false;
        };
        let function = self.get_function(index);
        let is_plain = function.is_some_and(|function| {
            CALL_ATTRIBUTES.iter().all(|name| {
                find_attribute(&function.attributes, name).is_none()
            }) && function
                .parameters
                .iter()
                .all(|parameter| parameter.attributes.is_empty())
        });
        let signature = self.find_signature(index);
        is_plain && signature.is_some_and(|found| has_types(&found, false))
    }

    /// Build the callback for a string.
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `wanted` - The type of the parameter.
    ///
    /// # Returns
    /// The callback. Nothing if the string needs a buffer of unknown size, or
    /// if the function of the library is missing, which is reported.
    pub(in crate::checker) fn build_string_pieces(
        &mut self,
        value: Typed,
        wanted: &KnownType,
    ) -> Option<Typed> {
        let place = value.place;
        let address = KnownType::new(KnownKind::StringAddress);
        let string = self.convert(value, &address)?;
        let index = self.find_symbol(STRING_PRODUCER).map(|(index, _)| index);
        let signature = index.and_then(|index| self.find_signature(index));
        if !signature.is_some_and(|found| has_types(&found, true)) {
            let source = match index {
                Some(_) => ", but the function with this name has other types",
                None => {
                    "; import <strings.zc>; has it, with the option -L library"
                }
            };
            let text = format!(
                "a string for {} needs the function bool {STRING_PRODUCER}\
                 (const str text, u8 number, out const char* piece){source}",
                wanted.kind
            );
            self.report(place, MessageKind::WrongType, text);
            return None;
        }
        let known = KnownType::new(wanted.kind.clone());
        let kind = TypedKind::StringPieces(Box::new(string));
        Some(Typed::new(kind, known, place))
    }

    /// Describe why a string or character is no function. A cast would be
    /// wrong, as the program would run the characters.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `wanted` - The type that is needed.
    ///
    /// # Returns
    /// The text, or nothing if this is about something else.
    pub(in crate::checker) fn describe_missing_pieces(
        &mut self,
        value: &Typed,
        wanted: &KnownKind,
    ) -> Option<String> {
        if !matches!(wanted, KnownKind::Function(_)) {
            return None;
        }
        let is_possible = self.is_piece_type(wanted);
        // A constant can be an address already.
        if is_string(get_string_source(value)) {
            return Some(match is_possible {
                true => format!(
                    "a string only becomes {wanted} as the argument of a \
                     call, because it ends with the call"
                ),
                false => format!(
                    "{wanted} is no function that gives the pieces of a \
                     string; this would be function bool {wanted}(u8 number, \
                     out const char* text);"
                ),
            });
        }
        let hint = match &value.known.kind {
            KnownKind::Char => "a char is no string; $\"{c}\" makes one",
            KnownKind::Pointer(target) if target.kind == KnownKind::Char => {
                "a char* can also lead to a single character; the cast (const \
                 str) says that there is a string with a 0 at its end"
            }
            _ => return None,
        };
        is_possible.then(|| hint.to_string())
    }

    /// Check whether the library has a function for all constant strings.
    ///
    /// # Returns
    /// False for a library that knows no processor.
    pub(crate) fn has_constant_producer(&self) -> bool {
        self.get_signature(CONSTANT_PRODUCER)
            .is_some_and(|signature| has_types(signature, false))
    }
}

/// Check whether a function has the types of one that gives pieces.
///
/// # Arguments
/// * `signature` - Its types.
/// * `has_string` - Whether it also gets the string, in front of the number.
///
/// # Returns
/// True if they are right.
fn has_types(signature: &Signature, has_string: bool) -> bool {
    let mut character = KnownType::new(KnownKind::Char);
    character.is_constant = true;
    let mut expected = vec![
        (Direction::Copy, KnownKind::U8),
        (Direction::Out, KnownKind::Pointer(Box::new(character))),
    ];
    if has_string {
        expected.insert(0, (Direction::Copy, KnownKind::StringAddress));
    }
    let found = signature.parameters.iter().map(|parameter| {
        let kind = parameter.known.as_ref().map(|known| &known.kind);
        (parameter.direction, kind)
    });
    let expected = expected.iter().map(|(d, kind)| (*d, Some(kind)));
    let result = signature.result.as_ref().map(|result| &result.kind);
    result == Some(&KnownKind::Bool) && found.eq(expected)
}

#[cfg(test)]
#[path = "../../../tests/unit/checker/strings/test_pieces.rs"]
mod tests;
