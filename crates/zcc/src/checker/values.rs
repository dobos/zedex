//! The values of constants.
//!
//! A `const` with a number type and the constants of an `enum` are numbers
//! without memory, so their values have to be known now. `expressions` finds
//! their types and calculates what has only constants, `evaluation` does the
//! rest.
//!
//! Constants are calculated exactly, with 64 bits, and the result has to fit
//! where it is stored. `const u8 SUM = 200 + 100;` is an error, not 44.
//!
//! Other constants, such as arrays and structs, are in memory. A calculation
//! cannot use them.

use super::names::SymbolKind;
use super::typed::Typed;
use super::types::{KnownKind, KnownType};
use super::{Checker, Question};
use crate::messages::MessageKind;
use crate::tree::{Expression, NamedValue, Storage};

/// The type of an enum value: it is only a number and has to fit into 16 bits.
const ENUM_RANGE: (i64, i64) = (-0x8000, 0xFFFF);

impl Checker<'_> {
    /// Calculate a number that has to be known when compiling.
    ///
    /// # Arguments
    /// * `expression` - The expression.
    ///
    /// # Returns
    /// The value. Nothing if there is none, which is reported.
    pub(super) fn calculate_constant(
        &mut self,
        expression: &Expression,
    ) -> Option<i64> {
        let typed = self.type_expression(expression);
        let typed = self.finish_expression(typed)?;
        self.verify_value(&typed)?;
        if !typed.known.is_number() {
            let text = format!("a number is needed here, not {}", typed.known);
            self.report(typed.place, MessageKind::WrongType, text);
            return None;
        }
        self.evaluate(&typed)
    }

    /// Check a value that is stored with the program.
    ///
    /// # Arguments
    /// * `value` - The start value of a variable.
    /// * `known` - The type of the variable, or nothing after a mistake.
    ///
    /// # Returns
    /// The value with all its numbers calculated, or nothing after a mistake.
    pub(super) fn check_stored_value(
        &mut self,
        value: &Expression,
        known: Option<&KnownType>,
    ) -> Option<Typed> {
        let Some(known) = known else {
            self.check_lost_expression(value);
            return None;
        };
        let typed = self.type_for(value, known);
        let typed = typed.and_then(|typed| self.evaluate_data(typed));
        self.finish_expression(typed)
    }

    /// Check whether a symbol is a constant whose value has to be known.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    ///
    /// # Returns
    /// True for a `const` with a number type that is not `extern`.
    pub(super) fn is_number_constant(&mut self, index: usize) -> bool {
        let SymbolKind::Variable(variables, _) = self.symbols[index].kind
        else {
            return false;
        };
        variables.storage != Storage::External
            && self
                .find_type(index)
                .is_some_and(|known| is_constant_number(&known))
    }

    /// Verify that a variable has a start value if it needs one, and has none
    /// if it cannot have one.
    ///
    /// # Arguments
    /// * `storage` - Where the variable is.
    /// * `variable` - Its name and value.
    /// * `known` - Its type, or nothing after a mistake.
    pub(super) fn verify_start_value(
        &mut self,
        storage: Storage,
        variable: &NamedValue,
        known: Option<&KnownType>,
    ) {
        let name = &variable.name;
        let is_read_only = known.is_some_and(KnownType::is_read_only);
        let is_external = storage == Storage::External;
        let text = if is_external && variable.value.is_some() {
            format!("{name} is extern, it exists already; it has no = here")
        } else if !is_external && is_read_only && variable.value.is_none() {
            let hint = match known.map(|known| &known.kind) {
                Some(KnownKind::StringAddress) => "; a const char* can",
                _ => "",
            };
            format!(
                "{name} is const, so it needs a value: it cannot get one \
                 later{hint}"
            )
        } else {
            return;
        };
        self.report(variable.place, MessageKind::WrongStartValue, text);
    }

    /// Find the value of a constant of the whole program.
    ///
    /// # Arguments
    /// * `index` - An enum value, or a symbol for which `is_number_constant`
    ///   is true.
    ///
    /// # Returns
    /// The value, or nothing after a mistake.
    pub(super) fn find_symbol_value(&mut self, index: usize) -> Option<i64> {
        if let Some(answer) = self.values.get(&index) {
            return *answer;
        }
        // The type is asked first. It does not depend on the value, so
        // sizeof(X) is possible in the value of X.
        let known = self.find_type_of_constant(index);
        if !self.begin_step(Question::Value, index) {
            return None;
        }
        let answer = match self.symbols[index].kind {
            SymbolKind::EnumValue(previous, value) => {
                self.find_enum_value(previous, value)
            }
            SymbolKind::Variable(_, variable) => {
                match (&variable.value, &known) {
                    (Some(value), Some(known)) => {
                        self.calculate_for(value, known)
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        self.end_step();
        self.values.insert(index, answer);
        answer
    }

    /// Find the type of a constant, if it has one.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    ///
    /// # Returns
    /// The type. Nothing for an enum value, which is only a number.
    fn find_type_of_constant(&mut self, index: usize) -> Option<KnownType> {
        match self.symbols[index].kind {
            SymbolKind::Variable(..) => self.find_type(index),
            _ => None,
        }
    }

    /// Find the value of a constant of an `enum`.
    ///
    /// # Arguments
    /// * `previous` - The symbol in front of it in the same `enum`.
    /// * `value` - Its name and value.
    ///
    /// # Returns
    /// What stands behind its `=`, otherwise one more than the previous one,
    /// or 0 for the first. Nothing after a mistake.
    fn find_enum_value(
        &mut self,
        previous: Option<usize>,
        value: &NamedValue,
    ) -> Option<i64> {
        let (number, place) = match (&value.value, previous) {
            (Some(expression), _) => {
                (self.calculate_constant(expression)?, expression.place)
            }
            (None, Some(previous)) => {
                (self.find_previous_value(previous)? + 1, value.place)
            }
            (None, None) => (0, value.place),
        };
        let (least, largest) = ENUM_RANGE;
        if (least..=largest).contains(&number) {
            return Some(number);
        }
        let text = format!("{number} does not fit into 16 bits");
        self.report(place, MessageKind::ValueTooLarge, text);
        None
    }

    /// Find the value of a constant of an `enum` that others count from.
    ///
    /// # Arguments
    /// * `index` - Its symbol.
    ///
    /// # Returns
    /// The value, or nothing after a mistake.
    ///
    /// # Details
    /// If each value asked for the one in front of it, a long list would need
    /// a long path. So this goes back to the last one that is known or has a
    /// value of its own, and works out all others from there on.
    fn find_previous_value(&mut self, index: usize) -> Option<i64> {
        let mut waiting = vec![index];
        let mut current = index;
        while !self.values.contains_key(&current)
            && let SymbolKind::EnumValue(Some(previous), value) =
                self.symbols[current].kind
            && value.value.is_none()
        {
            waiting.push(previous);
            current = previous;
        }
        let mut answer = None;
        for index in waiting.into_iter().rev() {
            answer = self.find_symbol_value(index);
        }
        answer
    }

    /// Calculate a value that has to fit into a type.
    ///
    /// # Arguments
    /// * `value` - The expression.
    /// * `known` - A type for numbers.
    ///
    /// # Returns
    /// The value, or nothing after a mistake.
    pub(super) fn calculate_for(
        &mut self,
        value: &Expression,
        known: &KnownType,
    ) -> Option<i64> {
        let typed = self.type_for(value, known);
        let typed = self.finish_expression(typed)?;
        self.evaluate(&typed)
    }
}

/// Check whether a type makes a constant a number without memory.
///
/// # Arguments
/// * `known` - The type.
///
/// # Returns
/// True for `const u8` and the like, false for arrays, structs and pointers.
pub(super) fn is_constant_number(known: &KnownType) -> bool {
    known.is_constant && known.get_range().is_some()
}

/// Calculate what a cast makes of a value.
///
/// # Arguments
/// * `value` - The value.
/// * `kind` - The type.
///
/// # Returns
/// The lower bits of the value, with the sign that they have in this type.
pub(super) fn calculate_cast(value: i64, kind: &KnownKind) -> i64 {
    match kind {
        KnownKind::Bool => i64::from(value != 0),
        KnownKind::Char | KnownKind::U8 => i64::from(value as u8),
        KnownKind::I8 => i64::from(value as i8),
        KnownKind::U16 => i64::from(value as u16),
        KnownKind::I16 => i64::from(value as i16),
        _ => value,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_values.rs"]
mod tests;
