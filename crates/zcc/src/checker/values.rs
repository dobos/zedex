//! The values of constants.
//!
//! A `const` with a number type and the constants of an `enum` are numbers
//! without memory, so their values have to be known now. The calculation is
//! that of `#define`, see `constants`. What is added here are the names of the
//! program, `sizeof`, casts and `? :`.
//!
//! Constants are calculated exactly, with 64 bits, and the result has to fit
//! where it is stored. `const u8 SUM = 200 + 100;` is an error, not 44.
//!
//! Other constants, such as arrays and structs, are in memory. A calculation
//! cannot use them.

use super::names::SymbolKind;
use super::types::{KnownKind, KnownType};
use super::{Checker, Question};
use crate::constants::{
    Calculation, Surroundings, calculate_expression, describe_special,
};
use crate::messages::{MessageKind, Place, Problem};
use crate::tree::{
    Expression, ExpressionKind, NamedValue, Storage, UnaryOperation,
};

/// The type of an enum value: it is only a number and has to fit into 16 bits.
const ENUM_RANGE: (i64, i64) = (-0x8000, 0xFFFF);

impl Checker<'_> {
    /// Calculate something that has to be known when compiling.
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
        // All names, also those that the calculation leaves out.
        self.check_expression(expression);
        match calculate_expression(expression, self) {
            Ok(value) => Some(value),
            Err(Some(problem)) => {
                self.report(problem.place, problem.kind, problem.text);
                None
            }
            Err(None) => None,
        }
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
            format!(
                "{name} is const, so it needs a value: it cannot get one later"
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
        let number = self.calculate_constant(value)?;
        let (least, largest) = known.get_range()?;
        if (least..=largest).contains(&number) {
            return Some(number);
        }
        let name = KnownType::new(known.kind.clone());
        let text = format!(
            "{number} does not fit into {name}, which has {least} to \
             {largest}; a cast, ({name}), would keep only the lower bits"
        );
        self.report(value.place, MessageKind::ValueTooLarge, text);
        None
    }

    /// Find the type of something in memory, for `sizeof`.
    ///
    /// # Arguments
    /// * `expression` - A name, or a part of what a name stands for.
    ///
    /// # Returns
    /// The type.
    ///
    /// # Errors
    /// Fails if there is a mistake in it, or if it is something else.
    fn find_place_type(
        &mut self,
        expression: &Expression,
    ) -> Result<KnownType, Option<Problem>> {
        let place = expression.place;
        match &expression.kind {
            ExpressionKind::Name(name) => self.find_name_type(name, place),
            ExpressionKind::Text(text) => {
                let element = KnownType {
                    kind: KnownKind::Char,
                    is_constant: true,
                };
                let count = text.len() as i64 + 1;
                let kind = KnownKind::Array(Box::new(element), Some(count));
                Ok(KnownType::new(kind))
            }
            ExpressionKind::Field(value, name) => {
                let known = self.find_place_type(value)?;
                self.find_field_type(&known, name, place)
            }
            ExpressionKind::PointedField(value, name) => {
                let known = self.find_place_type(value)?;
                match known.kind {
                    KnownKind::Pointer(target) => {
                        self.find_field_type(&target, name, place)
                    }
                    _ => Err(report_wrong_type(place, "a pointer", &known)),
                }
            }
            ExpressionKind::Element(value, _)
            | ExpressionKind::Unary(UnaryOperation::Follow, value) => {
                let known = self.find_place_type(value)?;
                let is_element =
                    matches!(expression.kind, ExpressionKind::Element(..));
                match known.kind {
                    KnownKind::Pointer(target) => Ok(*target),
                    KnownKind::Array(element, _) if is_element => Ok(*element),
                    _ if is_element => {
                        Err(report_wrong_type(place, "an array", &known))
                    }
                    _ => Err(report_wrong_type(place, "a pointer", &known)),
                }
            }
            _ => Err(Some(Problem {
                place,
                kind: MessageKind::NoConstant,
                text: "sizeof is only possible for a type or something in \
                       memory yet, not for a calculation"
                    .to_string(),
            })),
        }
    }

    /// Find the type of a variable or constant, or a type itself.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is used.
    ///
    /// # Returns
    /// The type.
    ///
    /// # Errors
    /// Fails if there is none.
    fn find_name_type(
        &mut self,
        name: &str,
        place: Place,
    ) -> Result<KnownType, Option<Problem>> {
        if let Some(local) = self.scopes.find(name) {
            return local.known.clone().ok_or(None);
        }
        // An unknown name was reported when the names were checked.
        let (index, symbol) = self.find_symbol(name).ok_or(None)?;
        match symbol.kind {
            SymbolKind::Structure(_) => {
                let kind = KnownKind::Structure(name.to_string());
                Ok(KnownType::new(kind))
            }
            SymbolKind::Alias(_) | SymbolKind::Variable(..) => {
                self.find_type(index).ok_or(None)
            }
            SymbolKind::EnumValue(..) => Err(Some(Problem {
                place,
                kind: MessageKind::WrongName,
                text: format!(
                    "{name} is only a number, it has no type and no size"
                ),
            })),
            kind => Err(Some(Problem {
                place,
                kind: MessageKind::WrongName,
                text: format!("{name} is {}, it has no size", kind.describe()),
            })),
        }
    }

    /// Find the type of a field.
    ///
    /// # Arguments
    /// * `known` - The type of the struct.
    /// * `name` - The name of the field.
    /// * `place` - Where the `.` or `->` is.
    ///
    /// # Returns
    /// The type.
    ///
    /// # Errors
    /// Fails if it is no struct, or has no such field.
    fn find_field_type(
        &mut self,
        known: &KnownType,
        name: &str,
        place: Place,
    ) -> Result<KnownType, Option<Problem>> {
        let KnownKind::Structure(structure) = &known.kind else {
            return Err(report_wrong_type(place, "a struct", known));
        };
        let (index, _) = self.find_symbol(structure).ok_or(None)?;
        let layout = self.find_layout(index).ok_or(None)?;
        let mut fields = layout.fields.into_iter();
        let field = fields.find(|field| field.name == name);
        field.map(|field| field.known).ok_or_else(|| {
            Some(Problem {
                place,
                kind: MessageKind::UnknownName,
                text: format!("{structure} has no field {name}"),
            })
        })
    }
}

impl Surroundings for Checker<'_> {
    fn find_value(&mut self, name: &str, place: Place) -> Calculation {
        let report = |what: &str| {
            Err(Some(Problem {
                place,
                kind: MessageKind::NoConstant,
                text: format!(
                    "{name} is {what}, but this has to be known when compiling"
                ),
            }))
        };
        let describe = |known: &KnownType| {
            if known.is_read_only() {
                "in memory"
            } else {
                "a variable"
            }
        };
        if let Some(local) = self.scopes.find(name) {
            return match (local.value, &local.known) {
                (Some(value), _) => Ok(value),
                (None, Some(known)) if !is_constant_number(known) => {
                    report(describe(known))
                }
                // There was a mistake in it.
                _ => Err(None),
            };
        }
        // An unknown name was reported when the names were checked.
        let (index, symbol) = self.find_symbol(name).ok_or(None)?;
        match symbol.kind {
            SymbolKind::EnumValue(..) => {}
            SymbolKind::Variable(variables, _) => {
                let known = self.find_type(index).ok_or(None)?;
                if !self.is_number_constant(index) {
                    let is_external = variables.storage == Storage::External;
                    return report(if is_external {
                        "extern"
                    } else {
                        describe(&known)
                    });
                }
            }
            // A type instead of a value was reported already.
            kind if kind.is_type() => return Err(None),
            kind => return report(kind.describe()),
        }
        self.find_symbol_value(index).ok_or(None)
    }

    fn calculate_special(&mut self, expression: &Expression) -> Calculation {
        let place = expression.place;
        match &expression.kind {
            ExpressionKind::Conditional(condition, yes, no) => {
                let is_true = calculate_expression(condition, self)? != 0;
                calculate_expression(if is_true { yes } else { no }, self)
            }
            ExpressionKind::Cast(wanted, value) => {
                let known = self.resolve_type(wanted).ok_or(None)?;
                if known.get_range().is_none() {
                    return Err(report_wrong_type(place, "a number", &known));
                }
                let value = calculate_expression(value, self)?;
                Ok(calculate_cast(value, &known.kind))
            }
            ExpressionKind::TypeSize(measured) => {
                let known = self.resolve_type(measured).ok_or(None)?;
                self.measure_type(&known, measured.place).ok_or(None)
            }
            ExpressionKind::ValueSize(value) => {
                let known = self.find_place_type(value)?;
                self.measure_type(&known, place).ok_or(None)
            }
            _ => Err(Some(Problem {
                place,
                kind: MessageKind::NoConstant,
                text: format!(
                    "{} is not possible here, because the value has to be \
                     known when compiling",
                    describe_special(expression)
                ),
            })),
        }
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
fn calculate_cast(value: i64, kind: &KnownKind) -> i64 {
    match kind {
        KnownKind::Bool => i64::from(value != 0),
        KnownKind::Char | KnownKind::U8 => i64::from(value as u8),
        KnownKind::I8 => i64::from(value as i8),
        KnownKind::U16 => i64::from(value as u16),
        KnownKind::I16 => i64::from(value as i16),
        _ => value,
    }
}

/// Describe the mistake that something has the wrong type.
///
/// # Arguments
/// * `place` - Where it is.
/// * `expected` - What should be there.
/// * `known` - The type that is there.
///
/// # Returns
/// The problem.
fn report_wrong_type(
    place: Place,
    expected: &str,
    known: &KnownType,
) -> Option<Problem> {
    Some(Problem {
        place,
        kind: MessageKind::WrongType,
        text: format!("{expected} is expected here, not {known}"),
    })
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_values.rs"]
mod tests;
