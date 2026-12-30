//! The type `str`.
//!
//! There are two kinds of strings, and they are very different things:
//!
//! | Written | Known kind | In memory |
//! |---|---|---|
//! | `str[20] name` | `String(20)` | 20 bytes, the characters and a 0 |
//! | `const str name` | `StringAddress` | 2 bytes, where the characters are |
//!
//! A parameter `str name` is a `String` without a size, because the size
//! travels with it: a byte directly behind the address, which nobody writes in
//! the source. `sizeof(name)` is this byte. Such a type never is a variable.
//!
//! In memory, a `str[20]` is the same as a `char[20]`. So everything behind the
//! checker treats it as an array: its address stands for it, and an element is
//! a `char`. What is different are the rules:
//!
//! - It has a value or not, as a number has. An array is never asked.
//! - Between two strings, `==` and `+` are about characters, not addresses.
//! - An address becomes a string only with a cast, `(str[20])p` or
//!   `(const str)p`, since nobody knows how much memory is there, or whether a
//!   0 is at its end.

pub(crate) mod buffers;
pub(crate) mod concatenation;
pub(crate) mod interpolation;
pub(crate) mod pieces;

use super::Checker;
use super::attributes::find_attribute;
use super::operators::convert_array;
use super::typed::{Typed, TypedKind};
use super::types::{KnownKind, KnownType};
use crate::messages::{MessageKind, Place};
use crate::tree::{
    BinaryOperation, Direction, Expression, ExpressionKind, Parameter,
    UnaryOperation,
};

/// How many bytes a `str` can have. So its size fits into a register.
pub(super) const MAXIMUM_STRING: i64 = 255;

impl Checker<'_> {
    /// Calculate the size in `str[20]`.
    ///
    /// # Arguments
    /// * `size` - What stands in the brackets, if there is something.
    /// * `place` - Where the type is.
    ///
    /// # Returns
    /// The size in bytes, or nothing after a mistake.
    pub(super) fn find_string_size(
        &mut self,
        size: &Option<Box<Expression>>,
        place: Place,
    ) -> Option<i64> {
        let Some(size) = size else {
            self.report_open_string(place);
            return None;
        };
        let bytes = self.calculate_constant(size)?;
        self.verify_string_size(bytes, size.place)
    }

    /// Find the size of a `str` that is declared without one.
    ///
    /// # Arguments
    /// * `value` - Its start value.
    ///
    /// # Returns
    /// The size in bytes with the 0, or nothing after a mistake.
    pub(super) fn find_string_size_for(
        &mut self,
        value: &Expression,
    ) -> Option<i64> {
        // The same mistake in it is not reported twice.
        let typed = self.type_part(value, true)?;
        if let TypedKind::StringConstant(characters) = &typed.kind {
            return self
                .verify_string_size(characters.len() as i64 + 1, value.place);
        }
        if let KnownKind::String(Some(size)) = typed.known.kind {
            return Some(size);
        }
        if !is_string(&typed) {
            // There is a better message when it is converted.
            return Some(MAXIMUM_STRING);
        }
        let text = "only the running program knows how long this string is, so \
                    write a size, as in str[20]";
        self.report(value.place, MessageKind::WrongSize, text.to_string());
        None
    }

    /// Verify that a `str` can have a size.
    ///
    /// # Arguments
    /// * `bytes` - The size with the 0.
    /// * `place` - Where to report it if it is not possible.
    ///
    /// # Returns
    /// The size, or nothing if it is not possible.
    fn verify_string_size(&mut self, bytes: i64, place: Place) -> Option<i64> {
        if (1..=MAXIMUM_STRING).contains(&bytes) {
            return Some(bytes);
        }
        let text = format!(
            "a str can have 1 to {MAXIMUM_STRING} bytes with the 0 at its end, \
             not {bytes}; a const str can lead to longer strings"
        );
        self.report(place, MessageKind::WrongSize, text);
        None
    }

    /// Verify that a constant string fits into a buffer.
    ///
    /// # Arguments
    /// * `characters` - The characters.
    /// * `size` - The size of the buffer. Nothing if it is only known when the
    ///   program runs.
    /// * `place` - Where the string is.
    ///
    /// # Returns
    /// Nothing if it is too long, which is reported.
    pub(super) fn verify_string_fits(
        &mut self,
        characters: &[u8],
        size: Option<i64>,
        place: Place,
    ) -> Option<()> {
        let needed = characters.len() as i64 + 1;
        let Some(size) = size.filter(|size| *size < needed) else {
            return Some(());
        };
        let text = format!(
            "this string needs {needed} bytes with the 0 at its end, but \
             str[{size}] has only {size}"
        );
        self.report(place, MessageKind::WrongSize, text);
        None
    }

    /// Verify a parameter that is a string.
    ///
    /// # Arguments
    /// * `parameter` - The parameter.
    /// * `known` - Its type.
    /// * `is_external` - Whether the code of the function exists already.
    pub(super) fn verify_string_parameter(
        &mut self,
        parameter: &Parameter,
        known: &KnownType,
        is_external: bool,
    ) {
        let name = &parameter.name;
        let place = parameter.wanted.place;
        let is_out = parameter.direction == Direction::Out;
        let attributes = &parameter.attributes;
        let text = match known.kind {
            _ if find_attribute(attributes, "atreturnaddress").is_some() => {
                "a string behind the call is a char[] with [atreturnaddress]"
                    .to_string()
            }
            KnownKind::StringAddress if is_out => format!(
                "no variable could take a const str as a result; out const \
                 char* {name} gives back where a string is"
            ),
            KnownKind::StringAddress => return,
            KnownKind::String(Some(_)) => format!(
                "a function takes a str of any size, so write str {name} \
                 without one; sizeof({name}) is the size"
            ),
            _ if is_external => format!(
                "the size of a str is a hidden argument, which an extern \
                 function does not know; write char* {name} and a parameter \
                 for the size"
            ),
            _ if parameter.direction == Direction::In => format!(
                "in str says that the string is only read, so write const str \
                 {name}"
            ),
            _ => return,
        };
        self.report(place, MessageKind::WrongType, text);
    }

    /// Verify the result of a function if it is a `str`.
    ///
    /// # Arguments
    /// * `size` - Its size, if there is one.
    /// * `is_external` - Whether the code of the function exists already.
    /// * `place` - Where the type is.
    pub(super) fn verify_string_result(
        &mut self,
        size: Option<i64>,
        is_external: bool,
        place: Place,
    ) {
        let text = if is_external {
            "the place for a str is a hidden argument, which an extern \
             function does not know; const str is possible"
        } else if size.is_none() {
            "the caller provides the memory for this str, so it needs a size, \
             as in str[20]; const str returns only where a string is"
        } else {
            return;
        };
        self.report(place, MessageKind::WrongType, text.to_string());
    }

    /// Verify an argument for a parameter `str`.
    ///
    /// # Arguments
    /// * `value` - The argument.
    /// * `name` - The parameter.
    ///
    /// # Returns
    /// The argument, or nothing if the function cannot write to it.
    pub(super) fn locate_string(
        &mut self,
        value: Typed,
        name: &str,
    ) -> Option<Typed> {
        self.verify_value(&value)?;
        let is_buffer = matches!(value.known.kind, KnownKind::String(_));
        let (kind, text) = if is_buffer
            && (value.known.is_read_only() || self.is_input(&value))
        {
            let text = format!(
                "this string can only be read, but the function can change \
                 {name}, which is no const str"
            );
            (MessageKind::ReadOnly, text)
        } else if is_buffer
            && (value.is_in_memory()
                || matches!(value.kind, TypedKind::StringCopy(_)))
        {
            return Some(value);
        } else {
            let hint = match value.known.kind {
                KnownKind::Pointer(_) | KnownKind::Array(..)
                    if !is_string(&value) =>
                {
                    "; a cast such as (str[20]) says how much memory is there"
                }
                _ => "",
            };
            let found = match value.kind {
                TypedKind::StringConstant(_) => "a constant string".to_string(),
                _ => value.known.to_string(),
            };
            let text = format!(
                "the function can change {name}, so a variable of the type \
                 str is needed, not {found}{hint}"
            );
            (MessageKind::WrongType, text)
        };
        self.report(value.place, kind, text);
        None
    }

    /// Build the size of a parameter `str`.
    ///
    /// # Arguments
    /// * `measured` - What stands behind `sizeof`.
    /// * `known` - Its type.
    /// * `place` - Where the `sizeof` is.
    ///
    /// # Returns
    /// The size as a `u8` that the running program knows. Nothing if this is
    /// something else, whose size is a constant.
    pub(super) fn build_string_size(
        &self,
        measured: &Expression,
        known: &KnownType,
        place: Place,
    ) -> Option<Typed> {
        let ExpressionKind::Name(name) = &measured.kind else {
            return None;
        };
        let (local, _) = self.position.scopes.find_with_index(name)?;
        if known.kind != KnownKind::String(None) {
            return None;
        }
        let known = KnownType::new(KnownKind::U8);
        let mut size = Typed::new(TypedKind::StringSize(local), known, place);
        size.range = (1, MAXIMUM_STRING);
        Some(size)
    }

    /// Verify that something has a size that `sizeof` can tell.
    ///
    /// # Arguments
    /// * `known` - What is measured.
    /// * `place` - Where the `sizeof` is.
    ///
    /// # Returns
    /// Nothing for a string without a size, which is reported.
    pub(super) fn verify_measured(
        &mut self,
        known: &KnownType,
        place: Place,
    ) -> Option<()> {
        if known.kind != KnownKind::StringAddress {
            return Some(());
        }
        let text = "a const str only says where a string is, so there is no \
                    size of a buffer";
        self.report(place, MessageKind::WrongSize, text.to_string());
        None
    }

    /// Build a cast to `str[20]`.
    ///
    /// # Arguments
    /// * `value` - What is in front of the cast.
    /// * `size` - The size in the cast.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// What is at the address, as a string, or a copy of a string. Nothing
    /// after a mistake.
    ///
    /// # Details
    /// `(str[20])p` copies nothing: `p` leads to a buffer of 20 bytes, and this
    /// is the buffer. So it is `*q` for a `str[20]* q` with the same address.
    pub(super) fn build_string_cast(
        &mut self,
        value: Typed,
        size: Option<i64>,
        place: Place,
    ) -> Option<Typed> {
        if size.is_none() {
            let text = "a cast to str needs the size of the buffer, as in \
                        (str[20]); (const str) needs none";
            self.report(place, MessageKind::WrongSize, text.to_string());
            return None;
        }
        if is_string(&value) {
            self.verify_least_size(&value, size)?;
            self.warn_truncated_value(&value, size);
            let kind = TypedKind::StringCopy(Box::new(value));
            let known = KnownType::new(KnownKind::String(size));
            return Some(Typed::new(kind, known, place));
        }
        let is_constant = match &value.known.kind {
            KnownKind::Pointer(target) => target.is_read_only(),
            _ => value.known.is_read_only(),
        };
        let buffer = KnownType {
            kind: KnownKind::String(size),
            is_constant,
        };
        let pointer = KnownKind::Pointer(Box::new(buffer.clone()));
        let address =
            self.build_cast(value, &KnownType::new(pointer), place)?;
        let kind = TypedKind::Unary(UnaryOperation::Follow, Box::new(address));
        Some(Typed::new(kind, buffer, place))
    }

    /// Report an operator beside a string.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    pub(super) fn report_string_operation(
        &mut self,
        operation: BinaryOperation,
        left: &Typed,
        right: &Typed,
        place: Place,
    ) {
        let other = if left.known.kind.is_string() {
            right
        } else {
            left
        };
        let is_address = !is_string(other)
            && matches!(
                other.known.kind,
                KnownKind::Pointer(_) | KnownKind::Array(..)
            );
        let text = match operation {
            BinaryOperation::Equal
            | BinaryOperation::NotEqual
            | BinaryOperation::Add
                if is_address =>
            {
                format!(
                    "a string and {} do not fit; the cast (const str) says \
                     that this is a string with a 0 at its end",
                    other.known
                )
            }
            BinaryOperation::Add if other.known.is_number() => {
                "a number cannot be added to a string; $\"{string}{number}\" \
                 writes its digits, the cast (char) makes a character of it, \
                 and &string[5] is the address of one"
                    .to_string()
            }
            _ => return self.report_operands(operation, left, right, place),
        };
        self.report(place, MessageKind::WrongType, text);
    }

    /// Report that a `str` has no size.
    ///
    /// # Arguments
    /// * `place` - Where the type is.
    pub(super) fn report_open_string(&mut self, place: Place) {
        let text = "the size of the str is missing, as in str[20]; only a \
                    variable with a constant string behind it can do without";
        self.report(place, MessageKind::WrongSize, text.to_string());
    }
}

/// Check whether a value is a string.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// True for a `str`, a `const str` and a string in quotes. A `const char*`
/// could also lead to a single character.
pub(super) fn is_string(value: &Typed) -> bool {
    value.known.kind.is_string()
        || matches!(value.kind, TypedKind::StringConstant(_))
}

/// Get what a string comes from.
///
/// # Arguments
/// * `value` - What goes into a `str`. The checker can have made an address of
///   it.
///
/// # Returns
/// The string as it was before that.
fn get_string_source(value: &Typed) -> &Typed {
    match &value.kind {
        TypedKind::Convert(inner) if is_string(inner) => inner,
        _ => value,
    }
}

/// Get the call that writes a string.
///
/// # Arguments
/// * `value` - What goes into a `str`.
///
/// # Returns
/// The call of a function with a result such as `str[20]`, or nothing if the
/// string comes from somewhere else.
pub(crate) fn get_string_call(value: &Typed) -> Option<&Typed> {
    let value = get_string_source(value);
    let is_string = matches!(value.known.kind, KnownKind::String(_));
    (is_string && matches!(value.kind, TypedKind::Call(..))).then_some(value)
}

/// List the pieces of a string.
///
/// # Arguments
/// * `value` - What goes into a `str`, or behind the string there.
///
/// # Returns
/// Strings and characters. A string that is not joined is one piece.
pub(crate) fn list_pieces(value: &Typed) -> Vec<&Typed> {
    let value = get_string_source(value);
    match &value.kind {
        TypedKind::Concatenation(pieces) => pieces.iter().collect(),
        _ => vec![value],
    }
}

/// Turn a string into the address of its characters.
///
/// # Arguments
/// * `value` - A string of any kind.
///
/// # Returns
/// The same string as a `const str`.
pub(super) fn convert_string(value: Typed) -> Typed {
    if value.known.kind == KnownKind::StringAddress {
        return value;
    }
    let place = value.place;
    let known = KnownType::new(KnownKind::StringAddress);
    Typed::new(TypedKind::Convert(Box::new(value)), known, place)
}

/// Turn an array or a string into an address of a certain type.
///
/// # Arguments
/// * `value` - Any value.
/// * `wanted` - What is needed. If it can only read, the address of a `str`
///   can only read, too. So nobody takes it for one that fills the string.
///
/// # Returns
/// The address, or the value itself if it is neither.
pub(super) fn convert_array_for(mut value: Typed, wanted: &KnownType) -> Typed {
    if let (KnownKind::String(_), KnownKind::Pointer(target)) =
        (&value.known.kind, &wanted.kind)
        && target.is_read_only()
    {
        value.known = value.known.to_constant();
    }
    convert_array(value)
}

/// Find the type of a character of a string.
///
/// # Arguments
/// * `string` - The type of the string.
///
/// # Returns
/// A `char`, which can only be read if the string can.
pub(super) fn find_character(string: &KnownType) -> KnownType {
    KnownType {
        kind: KnownKind::Char,
        is_constant: string.is_constant
            || string.kind == KnownKind::StringAddress,
    }
}

/// Check whether a string can be written through its address.
///
/// # Arguments
/// * `address` - The address.
/// * `string` - What it is made from.
///
/// # Returns
/// True for a `str` that has become a `char*`.
pub(super) fn can_write_string(address: &Typed, string: &Typed) -> bool {
    matches!(string.known.kind, KnownKind::String(_))
        && matches!(&address.known.kind, KnownKind::Pointer(target)
            if !target.is_read_only())
}

/// Describe what a cast to a string promises.
///
/// # Arguments
/// * `value` - What is no string.
/// * `wanted` - The type that is needed.
///
/// # Returns
/// The end of a message, or nothing if this is not the reason for it.
pub(super) fn describe_string_cast(
    value: &Typed,
    wanted: &KnownType,
) -> &'static str {
    let is_character = matches!(&value.known.kind, KnownKind::Pointer(target)
        if target.kind == KnownKind::Char);
    match wanted.kind {
        KnownKind::StringAddress if is_character => {
            "; it promises that there is a 0 at the end"
        }
        KnownKind::String(_) if is_character => {
            "; the cast (const str) promises that there is a 0 at the end"
        }
        _ => "",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_strings.rs"]
mod tests;
