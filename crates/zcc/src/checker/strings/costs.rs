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
//! **The stack** is known here, except for one byte too many for a character in
//! a string inside of a string. **The program** is estimated, since the checker
//! writes no code: a hidden function needs about 35 bytes more than the steps
//! that write a buffer, 45 more for each value that it loads from the block,
//! and 25 more for each piece that it writes. Without a value and a written
//! piece, there is no block, and both ways need the same. Measured for the Z80
//! with 28 strings, this is mostly less than 20 bytes wrong:
//!
//! | String | Estimated | Measured |
//! |---|---|---|
//! | `{n}` | 105 | 120 |
//! | `{n}{n}{n}` | 245 | 264 |
//! | `{name}!` with a `name` in the function | 80 | 80 |
//! | `{entry}` outside of functions | 60 | 72 |
//! | `{name}!` outside of functions | 0 | -3 |
//!
//! So most strings with numbers go to a buffer. Long ones with few values come
//! in pieces, and always those with nothing but what is outside of functions. A
//! buffer is faster for strings with numbers, but time does not count here
//! (D299).
//!
//! The stack is used again by the next string, and the code is not. So a byte
//! of the stack is worth less, and this rule is careful with the stack.

use crate::checker::Checker;
use crate::checker::strings::MAXIMUM_STRING;
use crate::checker::strings::concatenation::find_length;
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;

/// How many bytes a hidden function with a block has more than the steps for a
/// buffer.
const FUNCTION_COST: i64 = 35;

/// How many bytes it has more for each value in the block.
const VALUE_COST: i64 = 45;

/// How many bytes it has more for each piece that it writes.
const WRITTEN_COST: i64 = 25;

/// Costs are what a string in pieces needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Costs {
    /// How many values are in the block.
    values: i64,
    /// How many bytes they have.
    stored: i64,
    /// How many pieces are written when somebody asks for them.
    written: i64,
    /// How many bytes the longest one of them has.
    longest: i64,
}

impl Costs {
    /// Add a value in the block.
    ///
    /// # Arguments
    /// * `size` - How many bytes it has.
    fn add_value(&mut self, size: i64) {
        self.values += 1;
        self.stored += size;
    }

    /// Get how many bytes the program has more than with a buffer.
    ///
    /// # Returns
    /// The estimated number.
    fn get_code_size(&self) -> i64 {
        if self.values == 0 && self.written == 0 {
            return 0;
        }
        FUNCTION_COST + VALUE_COST * self.values + WRITTEN_COST * self.written
    }
}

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
    pub(super) fn is_buffer_smaller(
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
        let mut costs = Costs::default();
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
            costs.written += i64::from(size > 0);
            costs.longest = costs.longest.max(size);
            self.add_costs(piece, &mut costs);
        }
        size - costs.stored - costs.longest <= costs.get_code_size()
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
    /// * `costs` - What was found so far.
    fn add_costs(&self, piece: &Typed, costs: &mut Costs) {
        let kind = &piece.known.kind;
        match &piece.kind {
            TypedKind::StringConstant(_) | TypedKind::Constant(_) => {}
            TypedKind::Concatenation(pieces) => {
                for piece in pieces {
                    self.add_costs(piece, costs);
                }
            }
            TypedKind::AlignedString(inner, _) => self.add_costs(inner, costs),
            TypedKind::FormattedValue(inner, _) => {
                // Behind the value, there are only constants.
                if let TypedKind::Call(_, values, _) = &inner.kind {
                    self.add_costs(&values[0], costs);
                }
            }
            _ if *kind == KnownKind::Char => costs.add_value(2),
            _ if !matches!(
                kind,
                KnownKind::String(_) | KnownKind::Structure(_)
            ) =>
            {
                if !(piece.known.is_read_only() && is_fixed(piece)) {
                    costs.add_value(self.get_value_size(piece));
                }
            }
            _ if is_fixed(piece) => {}
            // Its address.
            _ if piece.is_in_memory() => costs.add_value(2),
            // The result of a function. A struct needs its place in any case.
            TypedKind::Call(..) if matches!(kind, KnownKind::Structure(_)) => {
                costs.add_value(0);
            }
            _ => costs.add_value(self.get_value_size(piece)),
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
