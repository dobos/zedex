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
//! **A string with values**, as `$"n = {n}!"`, is given in its pieces, so it
//! needs no buffer, and nobody has to know how long it is. The values are
//! calculated before the call, and `lowering::pieces` makes a function that
//! finds each piece.
//!
//! The characters of a variable are not copied. They are read when `print` asks
//! for them, so nothing may change them before that:
//!
//! ```text
//! print($"{name}: {n}");             in pieces
//! print($"{name}: {read(name)}");    first to a buffer: read can change name
//! add_to(name, $"{name}!");          the same
//! ```
//!
//! For a string without a known size, there is no buffer, and this is an error.
//! A `const str` is only an address, here as everywhere, so nobody expects a
//! copy of its characters.
//!
//! What a string in pieces cannot have yet goes to a buffer, too: widths,
//! structs, and functions that write a string.
//!
//! The 6 bytes belong to the statement, like a buffer without a name. So only
//! an argument can be a callback: a variable would keep it for too long.

use crate::checker::Checker;
use crate::checker::attributes::find_attribute;
use crate::checker::functions::{KnownParameter, Signature};
use crate::checker::strings::buffers::is_target_named;
use crate::checker::strings::{get_string_source, is_string};
use crate::checker::typed::{CallForm, Typed, TypedKind};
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
    /// The callback. Nothing after a mistake.
    ///
    /// # Details
    /// If it has a concatenated string, `verify_string_pieces` has to look at
    /// it when all arguments are known.
    pub(in crate::checker) fn build_string_pieces(
        &mut self,
        value: Typed,
        wanted: &KnownType,
    ) -> Option<Typed> {
        if !self.is_split(&value) {
            return self.build_whole_string(value, wanted);
        }
        let place = value.place;
        let known = KnownType::new(wanted.kind.clone());
        let kind = TypedKind::StringPieces(Box::new(value));
        Some(Typed::new(kind, known, place))
    }

    /// Verify that nothing changes the pieces of a string before they are
    /// asked for. Otherwise, the string goes to a buffer first.
    ///
    /// # Arguments
    /// * `values` - All arguments of a call.
    /// * `parameters` - What the function wants.
    ///
    /// # Returns
    /// The arguments, or nothing after a mistake.
    pub(in crate::checker) fn verify_string_pieces(
        &mut self,
        values: Vec<Typed>,
        parameters: &[KnownParameter],
    ) -> Option<Vec<Typed>> {
        let mut values = values;
        for index in 0..values.len() {
            let Some(whole) = find_whole_string(&values, index, parameters)
            else {
                continue;
            };
            let whole = whole.clone();
            let known = values[index].known.clone();
            values[index] = self.build_whole_string(whole, &known)?;
        }
        Some(values)
    }

    /// Check whether a string can be given in its pieces.
    ///
    /// # Arguments
    /// * `string` - The string.
    ///
    /// # Returns
    /// False if it is no concatenated one, if one of its pieces needs a buffer,
    /// or if one can change another.
    fn is_split(&self, string: &Typed) -> bool {
        let TypedKind::Concatenation(pieces) = &string.kind else {
            return false;
        };
        pieces.iter().enumerate().all(|(index, piece)| {
            self.is_simple_piece(piece)
                && !(is_variable_string(piece)
                    && pieces[index + 1..].iter().any(can_change_strings))
        })
    }

    /// Check whether a piece needs no buffer that exists during the call.
    ///
    /// # Arguments
    /// * `piece` - The piece.
    ///
    /// # Returns
    /// True for characters that are somewhere, for a single one, and for a
    /// number, whose characters are made when somebody asks for them.
    fn is_simple_piece(&self, piece: &Typed) -> bool {
        match &piece.kind {
            TypedKind::FormattedValue(inner, _) => match &inner.kind {
                TypedKind::Call(name, values, CallForm::Operator) => {
                    let parameters = self.list_parameters(name);
                    values[0].known.is_number()
                        && !parameters.iter().any(|p| p.is_at_return_address)
                }
                _ => is_constant_string(inner),
            },
            _ if is_constant_string(piece) => true,
            _ => {
                let kind = &piece.known.kind;
                *kind == KnownKind::Char
                    || *kind == KnownKind::StringAddress
                    || is_variable_string(piece)
            }
        }
    }

    /// Build the callback for a string that is one piece.
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `wanted` - The type of the parameter.
    ///
    /// # Returns
    /// The callback. Nothing if the string needs a buffer of unknown size, or
    /// if the function of the library is missing, which is reported.
    fn build_whole_string(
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

/// Find a string for the function of the library that gives one piece.
///
/// # Arguments
/// * `values` - All arguments of a call.
/// * `index` - Which one it is about.
/// * `parameters` - What the function wants.
///
/// # Returns
/// A string that has to go to a buffer first, or the only piece of a string.
/// Nothing for all others, and for an argument without pieces.
fn find_whole_string<'a>(
    values: &'a [Typed],
    index: usize,
    parameters: &[KnownParameter],
) -> Option<&'a Typed> {
    let TypedKind::StringPieces(string) = &values[index].kind else {
        return None;
    };
    let TypedKind::Concatenation(pieces) = &string.kind else {
        return None;
    };
    let mut variables = pieces.iter().filter(|p| is_variable_string(p));
    let is_changed = variables.any(|piece| {
        values[index + 1..].iter().any(can_change_strings)
            || values.iter().zip(parameters).any(|(other, known)| {
                can_write_to(known) && is_target_named(piece, other)
            })
    });
    if is_changed {
        return Some(string);
    }
    let [piece] = &pieces[..] else {
        return None;
    };
    match &piece.kind {
        TypedKind::FormattedValue(inner, _) => {
            is_constant_string(inner).then_some(&**inner)
        }
        _ => is_string(piece).then_some(piece),
    }
}

/// Check whether a piece is a constant string.
///
/// # Arguments
/// * `piece` - The piece.
///
/// # Returns
/// True for characters that the compiler knows.
fn is_constant_string(piece: &Typed) -> bool {
    matches!(piece.kind, TypedKind::StringConstant(_))
}

/// Check whether a piece is a string in a variable.
///
/// # Arguments
/// * `piece` - The piece.
///
/// # Returns
/// True for a `str`, or for one that a pointer leads to. False for a `const
/// str`, which only has an address.
fn is_variable_string(piece: &Typed) -> bool {
    matches!(piece.known.kind, KnownKind::String(_)) && piece.is_in_memory()
}

/// Check whether the characters of a string can change while something is
/// calculated.
///
/// # Arguments
/// * `value` - What is calculated.
///
/// # Returns
/// True for a call, and for an assignment that can store characters. The
/// function that makes a string of a number does not count.
fn can_change_strings(value: &Typed) -> bool {
    match &value.kind {
        TypedKind::FormattedValue(inner, _)
            if let TypedKind::Call(_, values, CallForm::Operator) =
                &inner.kind =>
        {
            return values.iter().any(can_change_strings);
        }
        TypedKind::Call(..) => return true,
        TypedKind::Assign(_, target, _) | TypedKind::Step(_, target) => {
            let is_large = target.known.kind.is_array()
                || matches!(target.known.kind, KnownKind::Structure(_));
            if is_large || can_be_in_string(target) {
                return true;
            }
        }
        _ => {}
    }
    value.list_parts().into_iter().any(can_change_strings)
}

/// Check whether something small in memory can be a character of a string.
///
/// # Arguments
/// * `target` - Something with a number or an address.
///
/// # Returns
/// True for an element of a string, and if a pointer leads there. False for a
/// variable, a field and an element of an array.
fn can_be_in_string(target: &Typed) -> bool {
    match &target.kind {
        TypedKind::Name(..) => false,
        TypedKind::Field(value, _) => can_be_in_string(value),
        TypedKind::Element(array, _) => {
            !matches!(array.known.kind, KnownKind::Array(..))
                || can_be_in_string(array)
        }
        _ => true,
    }
}

/// Check whether a function can change the characters of an argument.
///
/// # Arguments
/// * `parameter` - What it wants.
///
/// # Returns
/// True for a `str`, and for an address that is not only for reading.
fn can_write_to(parameter: &KnownParameter) -> bool {
    let kind = parameter.known.as_ref().map(|known| &known.kind);
    parameter.is_buffer()
        || matches!(kind, Some(KnownKind::Pointer(target))
            if !target.is_read_only())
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
