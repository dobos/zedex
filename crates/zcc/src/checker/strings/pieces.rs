//! A string for a function that asks for its pieces.
//!
//! ```text
//! function bool str_callback(u8 number, out const char* text);
//!
//! void print(str_callback get_piece);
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
//! string is meant, and goes on to a function of the library. For the Z80, it
//! looks like this:
//!
//! ```text
//! a constant            CALL get_const_str_ptr    in the program, and the
//!                       "hello", 0                characters are behind it
//!
//! any other string      LD HL,name                6 bytes in the frame
//!                       JP get_str_ptr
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
//! If the length is known, the string can also be written to a buffer before
//! the call, and is one piece then. `costs` finds out which way needs less
//! memory.
//!
//! In pieces, the characters of a variable are not copied. They are read when
//! `print` asks for them, so nothing may change them before that. The same is
//! true for a struct. What can change gets a `Copy`, and only this:
//!
//! ```text
//! print($"{name}: {n}");             nothing changes name
//! print($"{name}: {read(name)}");    a copy of name: read can change it
//! add_to(name, $"{name}!");          the same
//! ```
//!
//! A copy needs a size, so this is an error for a parameter `str name`. A
//! `const str` is only an address, here as everywhere, so nobody expects a copy
//! of its characters (D298).
//!
//! Code in the frame belongs to the statement, like a buffer without a name. So
//! only an argument can be a callback: a variable would keep it for too long.

use crate::checker::Checker;
use crate::checker::attributes::find_attribute;
use crate::checker::functions::{KnownParameter, Signature};
use crate::checker::strings::buffers::is_target_named;
use crate::checker::strings::concatenation::find_length;
use crate::checker::strings::{MAXIMUM_STRING, get_string_source, is_string};
use crate::checker::typed::{CallForm, Typed, TypedKind};
use crate::checker::types::{KnownKind, KnownType};
use crate::intermediate::{CONSTANT_GETTER, STRING_GETTER};
use crate::messages::MessageKind;
use crate::tree::Direction;

/// The attributes that change how a function is called.
const CALL_ATTRIBUTES: [&str; 5] =
    ["returns", "destroys", "restores", "noreturn", "interrupt"];

impl Checker<'_> {
    /// Check whether a function that is called through a pointer gives the
    /// pieces of a string.
    ///
    /// # Arguments
    /// * `kind` - The type of a parameter.
    ///
    /// # Returns
    /// True for
    /// `function bool str_callback(u8 number, out const char* text);`, with any
    /// names.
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
        if !matches!(value.kind, TypedKind::Concatenation(_)) {
            return self.build_whole_string(value, wanted);
        }
        let place = value.place;
        let known = KnownType::new(wanted.kind.clone());
        let kind = TypedKind::StringPieces(Box::new(value));
        Some(Typed::new(kind, known, place))
    }

    /// Verify that nothing changes the pieces of a string before they are
    /// asked for. What can change is copied, or the whole string if this needs
    /// less memory.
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
            let TypedKind::StringPieces(string) = &values[index].kind else {
                continue;
            };
            if !matches!(string.kind, TypedKind::Concatenation(_)) {
                continue;
            }
            let written = values.iter().zip(parameters);
            let written = written.filter(|(_, known)| can_write_to(known));
            let mut changes = Changes {
                later: values[index + 1..].iter().collect(),
                written: written.map(|(value, _)| value).collect(),
            };
            let whole = (**string).clone();
            let split = self.copy_changed(string, &mut changes)?;
            let known = values[index].known.clone();
            let place = values[index].place;
            values[index] = if let Some(only) = get_only_string(&split) {
                self.build_whole_string(only.clone(), &known)?
            } else if self.has_smaller_buffer(&whole, &split)
                && self.has_string_producer()
            {
                // All is copied there, so nothing can change it.
                self.build_whole_string(whole, &known)?
            } else {
                let kind = TypedKind::StringPieces(Box::new(split));
                Typed::new(kind, known, place)
            };
        }
        Some(values)
    }

    /// Copy the parts of a string that can change before they are read.
    ///
    /// # Arguments
    /// * `value` - The string, or a piece of it.
    /// * `changes` - What can change it. The string itself is added, for what
    ///   stands in front of it.
    ///
    /// # Returns
    /// The string with a `Copy` around these parts. Nothing if the size of one
    /// is not known, which is reported.
    fn copy_changed<'a>(
        &mut self,
        value: &'a Typed,
        changes: &mut Changes<'a>,
    ) -> Option<Typed> {
        let kind = match &value.kind {
            TypedKind::Concatenation(pieces) => {
                // What stands behind a piece can change it.
                let mut found = Vec::new();
                for piece in pieces.iter().rev() {
                    found.push(self.copy_changed(piece, changes)?);
                }
                found.reverse();
                TypedKind::Concatenation(found)
            }
            TypedKind::AlignedString(inner, width) => {
                let inner = self.copy_changed(inner, changes)?;
                TypedKind::AlignedString(Box::new(inner), *width)
            }
            TypedKind::FormattedValue(inner, overflow)
                if let TypedKind::Call(name, values, form) = &inner.kind =>
            {
                let mut values = values.clone();
                if let TypedKind::Call(_, old, _) = &inner.kind {
                    // Behind the value, there are only constants.
                    values[0] = self.copy_changed(&old[0], changes)?;
                }
                let kind = TypedKind::Call(name.clone(), values, form.clone());
                let call = Typed {
                    kind,
                    ..(**inner).clone()
                };
                TypedKind::FormattedValue(Box::new(call), *overflow)
            }
            _ => {
                let is_changed =
                    is_reference(value) && changes.can_reach(value);
                changes.later.push(value);
                return match is_changed {
                    true => self.build_copy(value),
                    false => Some(value.clone()),
                };
            }
        };
        Some(Typed {
            kind,
            ..value.clone()
        })
    }

    /// Build a copy of a string or a struct.
    ///
    /// # Arguments
    /// * `value` - The string or struct.
    ///
    /// # Returns
    /// The copy. Nothing if nobody knows how many bytes it needs, which is
    /// reported.
    fn build_copy(&mut self, value: &Typed) -> Option<Typed> {
        let mut known = KnownType::new(value.known.kind.clone());
        if is_string(value) {
            let size = find_length(value).map(|length| length + 1);
            let size = size.filter(|size| *size <= MAXIMUM_STRING);
            if size.is_none() {
                let text = "this string can change before somebody asks for \
                            it, so it needs a copy, but only the running \
                            program knows how long it is; a cast gives the \
                            copy a size, as in (str[20])name";
                let kind = MessageKind::WrongSize;
                self.report(value.place, kind, text.to_string());
                return None;
            }
            known.kind = KnownKind::String(size);
        }
        let kind = TypedKind::Copy(Box::new(value.clone()));
        Some(Typed::new(kind, known, value.place))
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
        if !self.has_string_producer() {
            let index = self.find_symbol(STRING_GETTER);
            let source = match index {
                Some(_) => ", but the function with this name has other types",
                None => {
                    "; import <strings.zc>; has it, with the option -L library"
                }
            };
            let text = format!(
                "a string for {} needs the function bool {STRING_GETTER}\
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

    /// Check whether the library has the function that gives a string as one
    /// piece.
    ///
    /// # Returns
    /// False also for a function with this name and other types.
    fn has_string_producer(&mut self) -> bool {
        let index = self.find_symbol(STRING_GETTER).map(|(index, _)| index);
        let signature = index.and_then(|index| self.find_signature(index));
        signature.is_some_and(|found| has_types(&found, true))
    }

    /// Check whether the library has a function for all constant strings.
    ///
    /// # Returns
    /// False for a library that knows no processor.
    pub(crate) fn has_constant_producer(&self) -> bool {
        self.get_signature(CONSTANT_GETTER)
            .is_some_and(|signature| has_types(signature, false))
    }
}

/// Changes are what can change a piece before somebody asks for it.
struct Changes<'a> {
    /// What is calculated after it.
    later: Vec<&'a Typed>,
    /// The arguments that the called function can write to.
    written: Vec<&'a Typed>,
}

impl Changes<'_> {
    /// Check whether they can change a piece.
    ///
    /// # Arguments
    /// * `piece` - A string or a struct in memory.
    ///
    /// # Returns
    /// True if they can.
    fn can_reach(&self, piece: &Typed) -> bool {
        let has_characters = is_string(piece);
        self.later
            .iter()
            .any(|value| can_change(value, has_characters))
            || self
                .written
                .iter()
                .any(|value| is_target_named(piece, value))
    }
}

/// Get the string that is the only piece of another one.
///
/// # Arguments
/// * `string` - A concatenated string.
///
/// # Returns
/// The piece, if its characters are in memory before the call. Then the
/// function of the library can give it.
fn get_only_string(string: &Typed) -> Option<&Typed> {
    let TypedKind::Concatenation(pieces) = &string.kind else {
        return None;
    };
    let [piece] = &pieces[..] else {
        return None;
    };
    match &piece.kind {
        TypedKind::FormattedValue(inner, _) => {
            let is_constant =
                matches!(inner.kind, TypedKind::StringConstant(_));
            is_constant.then_some(&**inner)
        }
        TypedKind::AlignedString(..) => None,
        _ => is_string(piece).then_some(piece),
    }
}

/// Check whether a value is something in memory that somebody else can change.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// True for a string or a struct in a variable, or if a pointer leads to it,
/// also behind a `?`. False for a `const str`, which only has an address.
fn is_reference(value: &Typed) -> bool {
    let is_large = matches!(
        value.known.kind,
        KnownKind::String(_) | KnownKind::Structure(_)
    );
    match &value.kind {
        TypedKind::Conditional(_, yes, no) => {
            // The checker has made addresses of two strings.
            is_reference(get_string_source(yes))
                || is_reference(get_string_source(no))
        }
        _ => is_large && value.is_in_memory(),
    }
}

/// Check whether something can change while something else is calculated.
///
/// # Arguments
/// * `value` - What is calculated.
/// * `has_characters` - Whether it is about a string, or else about a struct.
///
/// # Returns
/// True for a call, and for an assignment that can store something there. The
/// function that makes a string of a value does not count.
fn can_change(value: &Typed, has_characters: bool) -> bool {
    match &value.kind {
        TypedKind::FormattedValue(inner, _)
            if let TypedKind::Call(_, values, CallForm::Operator) =
                &inner.kind =>
        {
            return values.iter().any(|v| can_change(v, has_characters));
        }
        TypedKind::Call(..) => return true,
        TypedKind::Assign(_, target, _) | TypedKind::Step(_, target) => {
            let is_large = target.known.kind.is_array()
                || matches!(target.known.kind, KnownKind::Structure(_));
            let is_inside = match has_characters {
                true => can_be_in_string(target),
                // It can be a field, also if a pointer leads to the struct.
                false => !matches!(target.kind, TypedKind::Name(..)),
            };
            if is_large || is_inside {
                return true;
            }
        }
        _ => {}
    }
    let mut parts = value.list_parts().into_iter();
    parts.any(|part| can_change(part, has_characters))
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
