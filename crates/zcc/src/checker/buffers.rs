//! Where a text is written: directly to its target, or to a second buffer.
//!
//! A text is written piece by piece, from left to right, and each piece gets
//! its value when it is its turn. There are two cases, and only what is written
//! in the source counts (D288):
//!
//! ```text
//! line = $"{n}: " + wrap(name);      1. directly to line
//! line = line + '!';                 1. line is there already, go on behind it
//! line = "a" + wrap(line);           2. second buffer, then a copy
//! line = $"{measure(line)}";         2. the same
//! ```
//!
//! **1. The target is not named**, or it is the very first piece. Then nothing
//! is hidden from the programmer, and nothing costs more than it seems to.
//!
//! **2. The target is named elsewhere.** Then the whole text goes to a second
//! buffer first. The warning `C1010` says so, as it costs memory.
//!
//! Two parts of a variable that are visibly different do not count as the same:
//! `entry.first` and `entry.last`, or `lines[0]` and `lines[1]`. For `lines[i]`
//! and `lines[j]`, nobody can see it, so they do.
//!
//! **What this does not find:** a function that reads the target without having
//! it as an argument, and an address that leads there. The text is wrong then,
//! but nothing is written outside of the target. The programmer has to know it,
//! and can make a copy first. `line = (str[20])("a" + wrap(line))` is such a
//! copy, so there is no other one.
//!
//! A `return` writes to a place that only the caller knows, always directly.
//!
//! **Short functions** never make a longer text than the type of their result
//! allows: `format_u16` has a `str[6]` and writes at most 5 digits. They can
//! get all the space that is left. Others have to be stopped, as here with 9
//! characters, so the caller passes at most 10 (D271):
//!
//! ```text
//! str[10] wrap(const str text) { return "<" + text + '>'; }
//! ```

use std::collections::BTreeSet;

use super::Checker;
use super::checked::{CheckedKind, CheckedStatement};
use super::joins::find_length;
use super::results::{Finder, Turn};
use super::texts::{get_text_call, list_pieces};
use super::typed::{CallForm, Typed, TypedKind};
use super::types::KnownKind;
use crate::messages::{MessageKind, Problem};
use crate::tree::{BinaryOperation, UnaryOperation};

/// How the names of functions begin that make a text of a value.
const FORMAT_START: &str = "format_";

/// A path is the way to something in memory, as it is written.
struct Path<'a> {
    /// The variable where it begins, with its place among the locals.
    variable: (&'a str, Option<usize>),
    turns: Vec<Turn<'a>>,
}

impl Path<'_> {
    /// Check whether two paths can lead to the same bytes.
    ///
    /// # Arguments
    /// * `other` - The second one.
    ///
    /// # Returns
    /// False for two variables, and if one sees that the ways part. Then they
    /// have different fields, or different constant indexes.
    fn can_meet(&self, other: &Self) -> bool {
        self.variable == other.variable
            && self.turns.iter().zip(&other.turns).all(|pair| {
                matches!(
                    pair,
                    (Turn::Element(None), _) | (_, Turn::Element(None))
                ) || pair.0 == pair.1
            })
    }
}

/// Get the call that writes a piece of a text.
///
/// # Arguments
/// * `piece` - The piece.
///
/// # Returns
/// The call, or nothing if the characters come from somewhere else.
pub(crate) fn get_piece_call(piece: &Typed) -> Option<&Typed> {
    match &piece.kind {
        TypedKind::Formatted(inner, _) => get_text_call(inner),
        _ => get_text_call(piece),
    }
}

/// List what a statement gives back.
///
/// # Arguments
/// * `statement` - The statement, with those inside of it.
/// * `texts` - Gets the values.
fn list_returned<'a>(
    statement: &'a CheckedStatement,
    texts: &mut Vec<&'a Typed>,
) {
    if let CheckedKind::Return(Some(value)) = &statement.kind {
        texts.push(value);
    }
    for inner in statement.kind.list_parts().0 {
        list_returned(inner, texts);
    }
}

/// Find the way to something in memory.
///
/// # Arguments
/// * `value` - What is there, or its address.
///
/// # Returns
/// The way, or nothing if it does not begin at a variable.
fn find_path(value: &Typed) -> Option<Path<'_>> {
    let (inner, turn) = match &value.kind {
        TypedKind::Name(name, local) => {
            let variable = (name.as_str(), *local);
            let turns = vec![];
            return Some(Path { variable, turns });
        }
        TypedKind::Convert(inner) => return find_path(inner),
        TypedKind::Unary(UnaryOperation::Locate, inner) => {
            let mut path = find_path(inner)?;
            // From one element, the others can be reached.
            if let Some(Turn::Element(_)) = path.turns.last() {
                path.turns.pop();
            }
            return Some(path);
        }
        TypedKind::Field(inner, name) => (inner, Turn::Field(name)),
        TypedKind::Element(inner, index) => {
            (inner, Turn::Element(index.get_value()))
        }
        // `*p` is `p[0]`.
        TypedKind::Unary(UnaryOperation::Follow, inner) => {
            (inner, Turn::Element(Some(0)))
        }
        _ => return None,
    };
    let mut path = find_path(inner)?;
    path.turns.push(turn);
    Some(path)
}

/// Check whether something is named in an expression.
///
/// # Arguments
/// * `value` - The expression.
/// * `target` - The way to it.
///
/// # Returns
/// True if the expression has it, a part of it, or something that it is a part
/// of.
fn is_named(value: &Typed, target: &Path) -> bool {
    let Some(path) = find_path(value) else {
        return value.list_parts().iter().any(|part| is_named(part, target));
    };
    if path.can_meet(target) {
        return true;
    }
    // An index on the way is an expression of its own.
    let mut next = Some(value);
    while let Some(value) = next {
        next = value.list_parts().first().copied();
        if let TypedKind::Element(_, index) = &value.kind
            && is_named(index, target)
        {
            return true;
        }
    }
    false
}

impl Checker<'_> {
    /// Check whether a call never writes more than the type of its result says.
    ///
    /// # Arguments
    /// * `call` - The call of a function that makes a text.
    ///
    /// # Returns
    /// False if it has to be told where to stop.
    pub(crate) fn is_call_short(&self, call: &Typed) -> bool {
        matches!(&call.kind, TypedKind::Call(name, _, form)
            if !matches!(form, CallForm::Pointer(_))
                && self.is_function_short(name))
    }

    /// Check whether a function never writes more than the type of its result
    /// says, however much space it gets.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// False if it has to be told where to stop.
    pub(crate) fn is_function_short(&self, name: &str) -> bool {
        self.short_functions.contains(name)
    }

    /// Find all functions whose text is never longer than its type.
    ///
    /// # Returns
    /// Their names.
    pub(super) fn find_short_functions(&self) -> BTreeSet<String> {
        let mut short = BTreeSet::new();
        let mut calls = Vec::new();
        for index in 0..self.symbols.len() {
            let name = self.symbols[index].name;
            let signature = self.get_signature(name);
            let result = signature.and_then(|found| found.result.as_ref());
            let Some(KnownKind::Text(Some(size))) = result.map(|r| &r.kind)
            else {
                continue;
            };
            if self.has_attribute(index, "naked") {
                if name.starts_with(FORMAT_START) {
                    short.insert(name.to_string());
                }
                continue;
            }
            let Some(statements) = self.statements.get(&index) else {
                continue;
            };
            let mut texts = Vec::new();
            for statement in statements {
                list_returned(statement, &mut texts);
            }
            if texts.iter().all(|text| {
                find_length(text).is_some_and(|length| length < *size)
            }) {
                short.insert(name.to_string());
                // Such a call gets all that this function gets.
                let called = texts.into_iter().filter_map(get_text_call);
                calls.push((name, called.collect::<Vec<_>>()));
            }
        }
        loop {
            let count = short.len();
            for (name, called) in &calls {
                let is_short = called.iter().all(|call| {
                    matches!(&call.kind, TypedKind::Call(other, _, form)
                        if !matches!(form, CallForm::Pointer(_))
                            && short.contains(other))
                });
                if !is_short {
                    short.remove(*name);
                }
            }
            if short.len() == count {
                return short;
            }
        }
    }
}

impl<'a> Finder<'a> {
    /// Find out whether a text needs a second buffer.
    ///
    /// # Arguments
    /// * `operation` - `+` if it goes behind the text that is there.
    /// * `new` - The text.
    /// * `target` - The variable that gets it.
    pub(super) fn verify_text(
        &mut self,
        operation: Option<BinaryOperation>,
        new: &'a Typed,
        target: &'a Typed,
    ) {
        let Some(path) = find_path(target) else {
            return;
        };
        let pieces = list_pieces(new);
        let is_first_harmless =
            pieces.first().is_some_and(|piece| match piece.kind {
                // It is a second buffer itself.
                TypedKind::TextCopy(_) => true,
                _ => {
                    operation.is_none()
                        && matches!(piece.known.kind, KnownKind::Text(_))
                        && piece.is_in_memory()
                }
            });
        let mut others =
            pieces.into_iter().skip(usize::from(is_first_harmless));
        if !others.any(|piece| is_named(piece, &path)) {
            return;
        }
        let reason = format!(
            "{} is also on the right side, and not only at its beginning",
            path.variable.0
        );
        let call = get_text_call(new).filter(|_| operation.is_none());
        let size = self.checker.find_buffer_size(&target.known.kind, call);
        if size == 0 {
            let text = format!(
                "{reason}, so the text needs a second buffer, and only the \
                 running program knows its size; a cast gives it one, as in \
                 (str[20])(a + b)"
            );
            let kind = MessageKind::WrongSize;
            self.others.push(Problem::new(new.place, kind, text));
            return;
        }
        let text = format!(
            "{reason}, so the text goes to a second buffer of {size} bytes \
             first and is copied"
        );
        self.copies.push((new.place, text));
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_buffers.rs"]
mod tests;
