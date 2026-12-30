//! A string in pieces or in a buffer: which one needs less memory?
//!
//! `print($"{name}: {n}")` works both ways, and `print` sees no difference. If
//! only the running program knows how long the string is, there is no choice.
//! Otherwise, the one with fewer bytes is taken:
//!
//! ```text
//! buffer    the whole string, on the stack
//! pieces    a block, on the stack: the values, and a place for the longest
//!           piece that is written
//!           a hidden function, in the program
//! ```
//!
//! What is on the stack is counted here, exactly, except for one byte too many
//! for a character in a string inside of a string. How many bytes the program
//! needs depends on the processor, so `target` compares both. Time does not
//! count (D299).

use crate::checker::Checker;
use crate::checker::strings::MAXIMUM_STRING;
use crate::checker::strings::concatenation::find_length;
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::target::{POINTER_SIZE, StringNeeds, is_buffer_smaller};

impl Checker<'_> {
    /// Check whether a string needs less memory in a buffer than in pieces.
    ///
    /// # Arguments
    /// * `whole` - The concatenated string.
    /// * `split` - The same for its pieces, with a `Copy` around all that has
    ///   to be copied.
    ///
    /// # Returns
    /// False if it has no known size, or if it is too long for a buffer.
    pub(super) fn has_smaller_buffer(
        &self,
        whole: &Typed,
        split: &Typed,
    ) -> bool {
        let size = find_length(whole).map(|length| length + 1);
        let Some(size) = size.filter(|size| *size <= MAXIMUM_STRING) else {
            return false;
        };
        let TypedKind::Concatenation(pieces) = &split.kind else {
            return false;
        };
        let mut needs = StringNeeds {
            size,
            ..StringNeeds::default()
        };
        for piece in pieces {
            let size = match &piece.kind {
                TypedKind::AlignedString(..) => self.get_value_size(piece),
                TypedKind::FormattedValue(inner, _)
                    if matches!(inner.kind, TypedKind::Call(..)) =>
                {
                    self.get_value_size(piece)
                }
                _ => 0,
            };
            needs.written += i64::from(size > 0);
            needs.longest = needs.longest.max(size);
            self.add_needs(piece, &mut needs);
        }
        is_buffer_smaller(&needs)
    }

    /// Get the size of the type of a value.
    ///
    /// # Arguments
    /// * `value` - The value.
    ///
    /// # Returns
    /// How many bytes it has.
    fn get_value_size(&self, value: &Typed) -> i64 {
        self.get_size(&value.known.kind)
    }

    /// Add what is in the block for a piece.
    ///
    /// # Arguments
    /// * `piece` - The piece, or a part of it.
    /// * `needs` - What was found so far.
    fn add_needs(&self, piece: &Typed, needs: &mut StringNeeds) {
        let kind = &piece.known.kind;
        match &piece.kind {
            TypedKind::StringConstant(_) | TypedKind::Constant(_) => {}
            TypedKind::Concatenation(pieces) => {
                for piece in pieces {
                    self.add_needs(piece, needs);
                }
            }
            TypedKind::AlignedString(inner, _) => self.add_needs(inner, needs),
            TypedKind::FormattedValue(inner, _) => {
                // Behind the value, there are only constants.
                if let TypedKind::Call(_, values, _) = &inner.kind {
                    self.add_needs(&values[0], needs);
                }
            }
            // With a 0 behind it.
            _ if *kind == KnownKind::Char => needs.add_value(2),
            _ if !matches!(
                kind,
                KnownKind::String(_) | KnownKind::Structure(_)
            ) =>
            {
                if !(piece.known.is_read_only() && is_fixed(piece)) {
                    needs.add_value(self.get_value_size(piece));
                }
            }
            _ if is_fixed(piece) => {}
            _ if piece.is_in_memory() => needs.add_value(POINTER_SIZE),
            // The result of a function. A struct needs its place in any case.
            TypedKind::Call(..) if matches!(kind, KnownKind::Structure(_)) => {
                needs.add_value(0);
            }
            _ => needs.add_value(self.get_value_size(piece)),
        }
    }
}

/// Check whether something is always at the same address.
///
/// # Arguments
/// * `value` - Something in memory.
///
/// # Returns
/// True for a variable outside of functions, and for a part of one that does
/// not depend on an index.
fn is_fixed(value: &Typed) -> bool {
    match &value.kind {
        TypedKind::Name(_, local) => local.is_none(),
        TypedKind::Field(structure, _) => is_fixed(structure),
        TypedKind::Element(array, index) => {
            array.known.kind.is_array()
                && index.get_value().is_some()
                && is_fixed(array)
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/checker/strings/test_costs.rs"]
mod tests;
