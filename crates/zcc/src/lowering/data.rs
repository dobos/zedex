//! Data: variables and constants that are always there, with their start
//! values.
//!
//! A start value is a tree, as `{ { 1, 2 }, { 3 } }`. In memory, it is a row
//! of bytes, so the tree is gone through from left to right, and 0 fills what
//! is missing:
//!
//! ```text
//! u8[2][3] table = { { 1, 2 }, { 3 } };
//!
//! variable table, 6 bytes: u8 1, 2, 1 zero, u8 3, 2 zeros
//! ```
//!
//! A start value can have addresses, as `u8* place = &table[1][2];`. For
//! them, the translator does the same as in a function. With constant indexes,
//! `&table + 5` comes out without a step. If a step is needed, the assembler
//! could not calculate the value, so this is a gap.

use super::addresses::MemoryUse;
use super::{Gap, Translator};
use crate::checker::Checker;
use crate::checker::checked::{CheckedFunction, CheckedVariable, NewVariable};
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    ADDRESS_TYPE, Convention, Data, DataKind, DataPart, Location, Value,
};

/// What is missing for a start value that is not one address and a distance.
const SEVERAL_ADDRESSES: &str = "a start value from several addresses";

/// Translate a variable outside of functions.
///
/// # Arguments
/// * `checker` - The checked program.
/// * `variable` - The variable.
/// * `data` - All data so far. Strings in the start value are added.
///
/// # Returns
/// Its data.
///
/// # Errors
/// Fails at the first gap.
pub(super) fn translate_variable(
    checker: &Checker,
    variable: &CheckedVariable,
    data: &mut Vec<Result<Data, Gap>>,
) -> Result<Data, Gap> {
    // It is translated like something in a function that has nothing else.
    let source = CheckedFunction {
        name: variable.name,
        location: variable.location.clone(),
        constants: variable.constants.clone(),
        parameters: 0,
        result: &KnownKind::Void,
        is_naked: false,
        is_inline: false,
        is_interrupt: false,
        convention: Convention::default(),
        changes: None,
        locals: &[],
        statements: &[],
    };
    let memory = MemoryUse::default();
    let mut translator = Translator::new(checker, &source, &memory, data);
    let kind = &variable.known.kind;
    let value = variable.value;
    let parts = value.map(|value| translator.list_data(value, kind));
    Ok(Data {
        name: variable.name.to_string(),
        size: checker.get_size(kind),
        location: variable.location.clone(),
        kind: if variable.is_external {
            DataKind::External
        } else if variable.known.is_read_only() {
            DataKind::Constant
        } else {
            DataKind::Variable
        },
        parts: parts.transpose()?,
    })
}

/// Translate a variable of a function that is always there.
///
/// # Arguments
/// * `checker` - The checked program.
/// * `source` - The function with the variable.
/// * `memory` - Which of its locals are in memory.
/// * `new` - The variable.
/// * `data` - All data so far. Strings in the start value are added.
///
/// # Returns
/// Its data, or nothing if there is a mistake in its type.
///
/// # Errors
/// Fails at the first gap.
pub(super) fn translate_static(
    checker: &Checker,
    source: &CheckedFunction,
    memory: &MemoryUse,
    new: &NewVariable,
    data: &mut Vec<Result<Data, Gap>>,
) -> Option<Result<Data, Gap>> {
    let known = source.locals[new.local].known.as_ref()?;
    let name = memory.statics.get(&new.local)?;
    let mut translator = Translator::new(checker, source, memory, data);
    translator.place = source.locals[new.local].place;
    let value = new.value.as_ref();
    let parts = value.map(|value| translator.list_data(value, &known.kind));
    let parts = match parts.transpose() {
        Ok(parts) => parts,
        Err(gap) => {
            let name = name.clone();
            return Some(Err(Gap { name, ..gap }));
        }
    };
    Some(Ok(Data {
        name: name.clone(),
        size: checker.get_size(&known.kind),
        location: Location {
            // A constant that is stored only once goes with its function.
            placement: if new.is_static {
                new.placement.clone()
            } else {
                source.constants.clone()
            },
            source: source.location.source,
            place: source.locals[new.local].place,
        },
        kind: if known.is_read_only() {
            DataKind::Constant
        } else {
            DataKind::Variable
        },
        parts,
    }))
}

impl Translator<'_> {
    /// List the parts of a start value.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `kind` - The type of the variable, or of this part of it.
    ///
    /// # Returns
    /// The parts, as they are in memory.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn list_data(
        &mut self,
        value: &Typed,
        kind: &KnownKind,
    ) -> Result<Vec<DataPart>, Gap> {
        let mut parts = Vec::new();
        let missing = match (&value.kind, kind) {
            (TypedKind::List(values), _) => {
                let mut missing = self.checker.get_size(kind);
                for (value, kind) in values.iter().zip(self.list_parts(kind)) {
                    parts.extend(self.list_data(value, &kind)?);
                    missing -= self.checker.get_size(&kind);
                }
                missing
            }
            (TypedKind::StringConstant(characters), kind)
                if kind.is_array() =>
            {
                parts.push(DataPart::String(characters.clone()));
                self.checker.get_size(kind) - characters.len() as i64
            }
            // (i16)&a has the same two bytes as &a.
            (TypedKind::Convert(inner), _)
                if self.has_address_size(kind)
                    && self.has_address_size(&inner.known.kind) =>
            {
                return self.list_data(inner, kind);
            }
            _ => {
                let found = self.translate_value(value)?;
                parts.push(match found {
                    Value::Constant(number) => {
                        let kind = self.find_type(kind)?;
                        DataPart::Number(kind, kind.convert_value(number))
                    }
                    Value::Address(item, distance) => {
                        let name = self.items[item].name.clone();
                        DataPart::Address(name, distance)
                    }
                    Value::Variable(_) => {
                        return Err(self.build_gap(SEVERAL_ADDRESSES));
                    }
                });
                0
            }
        };
        if let Some(DataPart::Zeros(count)) = parts.last_mut() {
            *count += missing;
        } else if missing > 0 {
            parts.push(DataPart::Zeros(missing));
        }
        Ok(parts)
    }

    /// Check whether a type has as many bits as an address.
    ///
    /// # Arguments
    /// * `kind` - The type.
    ///
    /// # Returns
    /// True for pointers and numbers of 16 bits, but never for an array.
    fn has_address_size(&self, kind: &KnownKind) -> bool {
        let size = ADDRESS_TYPE.get_size();
        self.find_type(kind)
            .is_ok_and(|kind| kind.get_size() == size)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_data.rs"]
mod tests;
