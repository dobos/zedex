//! Strings with values: `$"n = {n}!"`.
//!
//! This is the same as joining: `$"{a}{b}"` is `a + b`. What is new is that a
//! value can be a number or a struct. A function of the program makes a string
//! of it, and is found by its name, as for an operator:
//!
//! | Value | Function |
//! |---|---|
//! | `u16` | `str[6] format_u16(u16 value)` |
//! | `struct point` | `str[14] format_point(in point value)` |
//!
//! The type of the result says how long the string can be. So the size of the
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
//! **A format** is a part of the name, and its number is an argument (D273):
//! `{n:X4}` is `format_u16_X(n, 4)`. So the program only has the functions that
//! it uses, and own types can have own letters. The number says how many digits
//! there are at least. If the result has no space for them, this is a mistake
//! (D293).
//!
//! **A width** is the exact number of characters (D292). `{n,5}` becomes an
//! `AlignedString` around the value, so the size of the whole does not depend
//! on the value any more. A constant gets its spaces here, and so does a
//! single character, `{c,3}` is `"  " + c`.
//!
//! A constant number is written here already, so the program has no function
//! for it. Only for this does the compiler know what `D` and `X` mean.
//!
//! **A value that does not fit** is cut off as any other string. `12345` as
//! `123` looks right and is wrong, but to notice it costs time and memory.
//! After `#pragma stroverflow(stars)`, stars fill the place (D277). So a value
//! is marked with `FormattedValue`, which also says what the pragma wants. The
//! warning `C1012` finds all places where this can happen. Both also look at
//! values in a string inside of a piece, `{$"{n}!",5}`, and behind a `?`.

use super::MAXIMUM_STRING;
use super::concatenation::{
    build_concatenation, find_least_length, find_length, get_constant_string,
    is_piece,
};
use super::list_pieces;
use crate::checker::expressions::build_string;
use crate::checker::typed::{CallForm, Typed, TypedKind};
use crate::checker::types::{KnownKind, KnownType};
use crate::checker::{Checker, SymbolKind};
use crate::messages::{MessageKind, Place};
use crate::tree::{Direction, Expression, Format, Overflow, StringPart};

impl Checker<'_> {
    /// Find the types of a string with values.
    ///
    /// # Arguments
    /// * `parts` - Its parts.
    /// * `place` - Where it begins.
    ///
    /// # Returns
    /// The concatenated string, or a constant if all values are. Nothing
    /// after a mistake.
    pub(in crate::checker) fn type_interpolated_string(
        &mut self,
        parts: &[StringPart],
        place: Place,
    ) -> Option<Typed> {
        // All values are looked at, also behind a mistake.
        let pieces: Vec<_> = parts
            .iter()
            .map(|part| match part {
                StringPart::Characters(characters) => {
                    Some(build_string(characters, place))
                }
                StringPart::Value(part) => {
                    let value = self.type_expression(&part.value);
                    let width = part.width.as_ref().map(|w| self.find_width(w));
                    let piece = self.convert_to_piece(value?, part.format)?;
                    match width {
                        Some(width) => self.apply_width(piece, width?),
                        None => Some(piece),
                    }
                }
            })
            .collect();
        let pieces = pieces.into_iter().collect::<Option<Vec<_>>>()?;
        Some(build_concatenation(pieces, place))
    }

    /// Find the width of a value.
    ///
    /// # Arguments
    /// * `width` - What stands behind the `,`.
    ///
    /// # Returns
    /// The number, negative for the left side. Nothing if it is not constant or
    /// if no string can have so many characters, which is reported.
    fn find_width(&mut self, width: &Expression) -> Option<i64> {
        let number = self.calculate_constant(width)?;
        if (1..MAXIMUM_STRING).contains(&number.abs()) {
            return Some(number);
        }
        let text = format!(
            "a width is a number from 1 to {}, with a - for the left side, but \
             this is {number}",
            MAXIMUM_STRING - 1
        );
        self.report(width.place, MessageKind::WrongSize, text);
        None
    }

    /// Give a piece of a string its width.
    ///
    /// # Arguments
    /// * `piece` - The piece.
    /// * `width` - The width.
    ///
    /// # Returns
    /// The piece with spaces. Nothing if it surely has more characters, which
    /// is reported.
    fn apply_width(&mut self, piece: Typed, width: i64) -> Option<Typed> {
        let place = piece.place;
        let count = width.abs();
        // A constant number can be a value that may become stars.
        let (constant, overflow) = match &piece.kind {
            TypedKind::FormattedValue(inner, overflow) => {
                (get_constant_string(inner), Some(*overflow))
            }
            _ => (get_constant_string(&piece), None),
        };
        let least = constant.as_ref().map(|characters| characters.len() as i64);
        let least = least.unwrap_or(find_least_length(&piece));
        if least > count {
            let text = format!(
                "this always has {least} characters, but its width is {count}"
            );
            self.report(place, MessageKind::WrongSize, text);
            return None;
        }
        let spaces = vec![b' '; (count - least) as usize];
        if let Some(characters) = constant {
            let characters = match width < 0 {
                true => [characters, spaces].concat(),
                false => [spaces, characters].concat(),
            };
            let string = build_string(&characters, place);
            return Some(match overflow {
                Some(overflow) => build_value(string, overflow),
                None => string,
            });
        }
        if piece.known.kind == KnownKind::Char {
            let spaces = build_string(&spaces, place);
            let pieces = match width < 0 {
                true => vec![piece, spaces],
                false => vec![spaces, piece],
            };
            return Some(build_concatenation(pieces, place));
        }
        if let Some(cut) = find_cut_value(&piece, Some(count + 1)) {
            let reason = match overflow {
                Some(_) => format!("its width is {count}"),
                None => cut.describe_space(),
            };
            self.report_cut_value(&cut, &reason);
        }
        let known = KnownType::new(KnownKind::String(Some(count + 1)));
        let kind = TypedKind::AlignedString(Box::new(piece), width);
        Some(Typed::new(kind, known, place))
    }

    /// Convert a value to a piece of a string.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `format` - Its format, if it has one.
    ///
    /// # Returns
    /// A string or a character as it is, and the string of everything else.
    /// Nothing after a mistake.
    fn convert_to_piece(
        &mut self,
        value: Typed,
        format: Option<Format>,
    ) -> Option<Typed> {
        self.verify_value(&value)?;
        if is_piece(&value) {
            let Some(format) = format else {
                return Some(value);
            };
            let hint = match value.known.kind {
                KnownKind::Char => {
                    "a char has no format; (u8) gives its number"
                }
                _ => "a string has no format, it is written as it is",
            };
            self.report(format.place, MessageKind::WrongType, hint.to_string());
            return None;
        }
        let place = value.place;
        let file = &self.program.sources[self.position.source].file;
        let overflow = file.find_overflow(place);
        if let Some(number) = value.get_value()
            && value.known.is_number()
            && let size = self.get_size(&value.known.kind)
            && let Some(characters) = format_constant(number, size, format)
        {
            let string = build_string(characters.as_bytes(), place);
            return Some(match overflow {
                Overflow::Truncate => string,
                // It can stand behind something whose length is not known.
                Overflow::Stars => build_value(string, overflow),
            });
        }
        if value.known.is_address() || value.known.kind.is_array() {
            let text = format!(
                "{} is an address, not a string; the cast (const str) says \
                 that there is a string with a 0 at its end, and (u16) gives \
                 the number",
                value.known
            );
            self.report(place, MessageKind::WrongType, text);
            return None;
        }
        let call = self.build_format_call(value, format)?;
        Some(build_value(call, overflow))
    }

    /// Warn about a value that can be cut off.
    ///
    /// # Arguments
    /// * `string` - What is written.
    /// * `size` - How many bytes are there for it. Nothing if only the running
    ///   program knows it.
    ///
    /// # Details
    /// One warning for each string is enough. If there are stars, nothing can
    /// be read wrongly.
    pub(in crate::checker) fn warn_truncated_value(
        &mut self,
        string: &Typed,
        size: Option<i64>,
    ) {
        if let Some(cut) = find_cut_value(string, size)
            && !cut.is_reported
        {
            self.report_cut_value(&cut, &cut.describe_space());
        }
    }

    /// Report a value that can be cut off.
    ///
    /// # Arguments
    /// * `cut` - The value.
    /// * `reason` - Why it may not fit.
    fn report_cut_value(&mut self, cut: &CutValue, reason: &str) {
        let text = format!(
            "this value can have {} characters, but {reason}, so it can be \
             cut off; #pragma stroverflow(stars) shows stars instead",
            cut.most
        );
        self.report(cut.place, MessageKind::CutValue, text);
    }

    /// Build the call of the function that makes a string of a value.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `format` - Its format, if it has one.
    ///
    /// # Returns
    /// The call. Nothing if there is no such function, or if it has other
    /// types or no space for the digits, which is reported.
    fn build_format_call(
        &mut self,
        value: Typed,
        format: Option<Format>,
    ) -> Option<Typed> {
        let place = value.place;
        let kind = value.known.kind.clone();
        let mut function = format!("format_{kind}");
        let mut others = "";
        if let Some(format) = format {
            function += &format!("_{}", format.letter);
            others = ", u8 digits";
        }
        let is_structure = matches!(kind, KnownKind::Structure(_));
        let word = if is_structure { "in " } else { "" };
        let head = format!("str[SIZE] {function}({word}{kind} value{others})");
        let found = self.find_symbol(&function);
        let Some((index, SymbolKind::Function(_))) =
            found.map(|(index, symbol)| (index, symbol.kind))
        else {
            let source = match format {
                _ if !value.known.is_number() => "",
                Some(Format { letter, .. }) if !"DX".contains(letter) => {
                    "; <strings.zc> only has D, as in {n:D5}, and X, as in \
                     {n:X4}"
                }
                _ => {
                    "; import <strings.zc>; has it, with the option -L library"
                }
            };
            let text = format!("this needs a function {head}{source}");
            self.report(place, MessageKind::WrongType, text);
            return None;
        };
        let signature = self.find_signature(index)?;
        // Nothing stands for a type with a mistake, which is reported there.
        let result = signature.result?;
        let mut kinds = vec![kind];
        if format.is_some() {
            kinds.push(KnownKind::U8);
        }
        let parameters = &signature.parameters;
        let is_right = matches!(result.kind, KnownKind::String(Some(_)))
            && parameters.len() == kinds.len()
            && parameters.iter().zip(&kinds).all(|(parameter, kind)| {
                parameter.direction != Direction::Out
                    && parameter
                        .known
                        .as_ref()
                        .is_none_or(|known| known.kind == *kind)
            });
        if !is_right {
            let text = format!(
                "this needs {head}, but the function with this name has other \
                 types"
            );
            self.report(place, MessageKind::WrongArguments, text);
            return None;
        }
        let mut values = vec![value];
        if let Some(format) = format {
            self.verify_digits(&values[0], format, &function, &result.kind)?;
            let number = format.number.unwrap_or(0).into();
            values.push(Typed::from_value(number, KnownKind::U8, format.place));
        }
        // Like an operator, it gets the value and not the variable.
        let call = TypedKind::Call(function, values, CallForm::Operator);
        Some(Typed::new(call, KnownType::new(result.kind), place))
    }

    /// Verify that the result of a function has space for all digits that a
    /// format wants.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `format` - Its format.
    /// * `function` - The name of the function.
    /// * `result` - The type of its result, a string with a size.
    ///
    /// # Returns
    /// Nothing if there is not enough, which is reported.
    fn verify_digits(
        &mut self,
        value: &Typed,
        format: Format,
        function: &str,
        result: &KnownKind,
    ) -> Option<()> {
        let is_signed =
            value.known.get_range().is_some_and(|(least, _)| least < 0);
        // The - stands in front of the digits.
        let sign = i64::from(is_signed && format.letter == 'D');
        let most = (self.get_size(result) - 1 - sign).max(0);
        let number = format.number.map_or(0, i64::from);
        if number <= most {
            return Some(());
        }
        let hint = match value.known.is_number() && !is_signed {
            true => "; a 0 in front of the value does the same, as in 0{n:D5}",
            false => "",
        };
        let text = format!(
            "{function} has space for {most} digits in its result {result}, \
             but {number} are wanted{hint}"
        );
        self.report(format.place, MessageKind::WrongSize, text);
        None
    }
}

/// A cut value is one that may not fit into its string.
struct CutValue {
    /// Where it is.
    place: Place,
    /// How many characters it can have.
    most: i64,
    /// How many bytes are left for it with the 0, if this is known.
    left: Option<i64>,
    /// Whether its width is too small already, which has a warning.
    is_reported: bool,
}

impl CutValue {
    /// Describe how much space there is.
    ///
    /// # Returns
    /// A part of a sentence.
    fn describe_space(&self) -> String {
        match self.left {
            Some(left) => format!("there is space for {}", (left - 1).max(0)),
            None => "only the running program knows how much space is left"
                .to_string(),
        }
    }
}

/// Find the first value in a string that can be cut off.
///
/// # Arguments
/// * `string` - The string, or a piece of one.
/// * `size` - How many bytes are there for it, if this is known.
///
/// # Returns
/// The value. Nothing if all of them fit, or if stars take their places.
fn find_cut_value(string: &Typed, size: Option<i64>) -> Option<CutValue> {
    let mut left = size;
    for piece in list_pieces(string) {
        let length = find_length(piece);
        let is_fitting =
            left.zip(length).is_some_and(|(left, most)| left > most);
        let cut = CutValue {
            place: piece.place,
            most: length.unwrap_or(0),
            left,
            is_reported: false,
        };
        let found = match &piece.kind {
            TypedKind::FormattedValue(_, Overflow::Truncate) => {
                (!is_fitting).then_some(cut)
            }
            TypedKind::AlignedString(inner, width) => {
                match find_cut_value(inner, Some(width.abs() + 1)) {
                    Some(inner) => Some(CutValue {
                        is_reported: true,
                        ..inner
                    }),
                    None => (!is_fitting
                        && find_overflow(inner) == Some(Overflow::Truncate))
                    .then_some(cut),
                }
            }
            TypedKind::Conditional(_, yes, no) => {
                find_cut_value(yes, left).or_else(|| find_cut_value(no, left))
            }
            _ => None,
        };
        if found.is_some() {
            return found;
        }
        left = left.zip(length).map(|(left, length)| left - length);
    }
    None
}

/// Find what happens to a piece of a string with a value in it that does not
/// fit.
///
/// # Arguments
/// * `piece` - The piece. The value can also be in a string inside of it, as
///   in `{$"{n}!",5}`, or behind a `?`.
///
/// # Returns
/// What the first value wants. Nothing if there is no value. A function and a
/// cast give a finished string, so what is in them does not count.
pub(crate) fn find_overflow(piece: &Typed) -> Option<Overflow> {
    match &piece.kind {
        TypedKind::FormattedValue(_, overflow) => Some(*overflow),
        TypedKind::AlignedString(inner, _) => find_overflow(inner),
        TypedKind::Conditional(_, yes, no) => {
            find_overflow(yes).or_else(|| find_overflow(no))
        }
        TypedKind::Concatenation(pieces) => {
            pieces.iter().find_map(find_overflow)
        }
        TypedKind::Convert(inner) => find_overflow(inner),
        _ => None,
    }
}

/// Write a constant number.
///
/// # Arguments
/// * `number` - The number.
/// * `size` - How many bytes its type has.
/// * `format` - Its format, if it has one.
///
/// # Returns
/// Its characters. Nothing for a format that only the program knows.
fn format_constant(
    number: i64,
    size: i64,
    format: Option<Format>,
) -> Option<String> {
    let Some(format) = format else {
        return Some(number.to_string());
    };
    let count = usize::from(format.number.unwrap_or(0));
    match format.letter {
        'D' => {
            let sign = if number < 0 { "-" } else { "" };
            Some(format!("{sign}{:0count$}", number.unsigned_abs()))
        }
        'X' if number < 0 => {
            // All bits in front of a negative number are 1.
            let count = count.max(2 * size as usize);
            let digits = format!("{number:X}");
            let rest = digits.trim_start_matches('F');
            Some(format!("{rest:F>count$}"))
        }
        'X' => Some(format!("{number:0count$X}")),
        _ => None,
    }
}

/// Build a value in a string.
///
/// # Arguments
/// * `string` - Its characters, or the call that writes them.
/// * `overflow` - What happens if they do not fit.
///
/// # Returns
/// The piece of the string.
fn build_value(string: Typed, overflow: Overflow) -> Typed {
    let (place, size) = match &string.kind {
        TypedKind::StringConstant(characters) => {
            let size = characters.len() as i64 + 1;
            (string.place, KnownKind::String(Some(size)))
        }
        _ => (string.place, string.known.kind.clone()),
    };
    let kind = TypedKind::FormattedValue(Box::new(string), overflow);
    Typed::new(kind, KnownType::new(size), place)
}

#[cfg(test)]
#[path = "../../../tests/unit/checker/strings/test_interpolation.rs"]
mod tests;
