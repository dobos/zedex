//! Registers in attributes: `[register(HL)]`, `[returns(DE)]`,
//! `[changes(AF)]`.
//!
//! What travels between a function and its caller has to fit into its
//! register:
//!
//! | What | Where |
//! |---|---|
//! | a number with 8 bits, a character | 8 bits |
//! | a number with 16 bits, an address | 16 bits |
//! | a `bool` | 8 bits, or a flag |
//! | a struct with `in` | 16 bits, for its address |
//! | a `str`, also with `out` | 16 bits, for its address; the size follows |
//! | the copy of a struct | on the stack, never in a register |
//!
//! Two values that go in cannot share a register, and neither can two that
//! come out: `H` is a part of `HL`. One that goes in and one that comes out
//! can.
//!
//! Which registers there are is a question for `target`. This module knows no
//! names.

use super::Checker;
use super::attributes::find_attribute;
use super::types::{KnownKind, KnownType};
use crate::messages::{MessageKind, Place};
use crate::target::{
    RESULT_REGISTERS, Register, Usage, Width, find_register, list_registers,
};
use crate::tree::{Attribute, Direction, Expression, ExpressionKind, Function};

/// A traveller is a value on its way into a function or out of it.
struct Traveller<'a> {
    name: &'a str,
    register: &'static Register,
}

impl Checker<'_> {
    /// Check the registers of a function.
    ///
    /// # Arguments
    /// * `function` - The function.
    pub(super) fn check_function_registers(&mut self, function: &Function) {
        let attributes = &function.attributes;
        self.check_changes(attributes);
        // Then the code is not from the compiler.
        let is_foreign = function.body.is_none()
            || find_attribute(attributes, "naked").is_some();
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        let result = self.find_result_register(function, is_foreign);
        outputs.extend(result.map(|register| Traveller {
            name: "the result",
            register,
        }));
        for parameter in &function.parameters {
            let Some(value) = find_name(&parameter.attributes, "register")
            else {
                continue;
            };
            let known = self.resolve_type(&parameter.wanted);
            // Of an array or a string, only the address travels.
            let direction = match known.as_ref().map(|known| &known.kind) {
                Some(KnownKind::Array(..) | KnownKind::String(_)) => {
                    Direction::In
                }
                _ => parameter.direction,
            };
            let widths = find_widths(known.as_ref(), direction);
            let register =
                self.check_register(value, &parameter.name, widths, is_foreign);
            let Some(register) = register else {
                continue;
            };
            let others = if direction == Direction::Out {
                &mut outputs
            } else {
                &mut inputs
            };
            self.verify_free(register, others, value.place);
            others.push(Traveller {
                name: &parameter.name,
                register,
            });
        }
    }

    /// Find the register for the result of a function.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `is_foreign` - Whether its code is not from the compiler.
    ///
    /// # Returns
    /// The one behind `returns`, otherwise the usual one. Nothing if there is
    /// no result in a register, or after a mistake.
    fn find_result_register(
        &mut self,
        function: &Function,
        is_foreign: bool,
    ) -> Option<&'static Register> {
        let known = self.resolve_type(&function.result);
        let value = find_name(&function.attributes, "returns");
        let known = known?;
        if known.kind == KnownKind::Void {
            if let Some(value) = value {
                let text = format!(
                    "{} has no result, so it returns nothing in a register",
                    function.name
                );
                self.report(value.place, MessageKind::WrongAttribute, text);
            }
            return None;
        }
        // The caller says where a struct or string goes, so it does not come
        // back.
        let is_copied = matches!(
            known.kind,
            KnownKind::Structure(_) | KnownKind::String(_)
        );
        let widths = find_widths(Some(&known), Direction::Copy);
        if let Some(value) = value {
            return self.check_register(
                value,
                "the result",
                widths,
                is_foreign,
            );
        }
        if is_copied {
            return None;
        }
        let [byte, word] = RESULT_REGISTERS;
        let is_word = widths?.contains(&Width::Word);
        find_register(if is_word { word } else { byte })
    }

    /// Check the register of a local variable.
    ///
    /// # Arguments
    /// * `attributes` - The attributes of its declaration.
    /// * `name` - Its name.
    /// * `known` - Its type, or nothing after a mistake.
    pub(super) fn check_local_register(
        &mut self,
        attributes: &[Attribute],
        name: &str,
        known: Option<&KnownType>,
    ) {
        if let Some(value) = find_name(attributes, "register") {
            let widths = find_widths(known, Direction::Copy);
            self.check_register(value, name, widths, false);
        }
    }

    /// Check the list of registers that something changes.
    ///
    /// # Arguments
    /// * `attributes` - The attributes of a function or `asm` block.
    pub(super) fn check_changes(&mut self, attributes: &[Attribute]) {
        let Some(changes) = find_attribute(attributes, "changes") else {
            return;
        };
        for value in &changes.values {
            let ExpressionKind::Name(name) = &value.kind else {
                // The form of the list was reported already.
                return;
            };
            let Some(register) = self.find_known_register(name, value.place)
            else {
                continue;
            };
            if register.usage == Usage::Fixed {
                self.report_fixed_register(name, value.place);
            }
        }
    }

    /// Check the register for a value.
    ///
    /// # Arguments
    /// * `value` - The name of the register.
    /// * `owner` - What it is for.
    /// * `widths` - Which ones are possible. None for something that never fits
    ///   into a register, nothing if the type is not known.
    /// * `is_foreign` - Whether all registers are possible.
    ///
    /// # Returns
    /// The register, or nothing after a mistake.
    fn check_register(
        &mut self,
        value: &Expression,
        owner: &str,
        widths: Option<&'static [Width]>,
        is_foreign: bool,
    ) -> Option<&'static Register> {
        let ExpressionKind::Name(name) = &value.kind else {
            return None;
        };
        let register = self.find_known_register(name, value.place)?;
        let widths = widths?;
        let text = match (register.usage, register.width) {
            (Usage::Fixed, _) => {
                self.report_fixed_register(name, value.place);
                return None;
            }
            _ if widths.is_empty() => {
                format!("{owner} is copied in memory, no register is possible")
            }
            (Usage::Listed, _) | (_, None) => {
                format!("{name} cannot have a value, it has the flags in it")
            }
            (_, Some(width)) if !widths.contains(&width) => format!(
                "{owner} needs {}, but {name} is {}",
                describe_width(widths[0]),
                describe_width(width)
            ),
            (Usage::Special, _) if !is_foreign => format!(
                "{name} is only possible for extern and naked functions, the \
                 compiler does not use it for values"
            ),
            _ => return Some(register),
        };
        self.report(value.place, MessageKind::WrongRegister, text);
        None
    }

    /// Verify that nobody else uses a register at the same time.
    ///
    /// # Arguments
    /// * `register` - The register.
    /// * `others` - All that travel in the same direction.
    /// * `place` - Where the register is named.
    fn verify_free(
        &mut self,
        register: &Register,
        others: &[Traveller],
        place: Place,
    ) {
        let mut others = others.iter();
        let other =
            others.find(|other| other.register.has_common_part(register));
        if let Some(other) = other {
            let text = format!(
                "{} is needed twice: {} is in {} already",
                register.name, other.name, other.register.name
            );
            self.report(place, MessageKind::SharedRegister, text);
        }
    }

    /// Find a register by its name.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// The register. Nothing if there is none, which is reported.
    fn find_known_register(
        &mut self,
        name: &str,
        place: Place,
    ) -> Option<&'static Register> {
        let found = find_register(name);
        if found.is_none() {
            let capitals = name.to_uppercase();
            let text = if find_register(&capitals).is_some() {
                format!("registers have capitals: {capitals}")
            } else {
                let names = list_registers()
                    .filter(|register| register.usage == Usage::Free)
                    .map(|register| register.name);
                format!(
                    "there is no register {name}; the usual ones are {}",
                    names.collect::<Vec<_>>().join(", ")
                )
            };
            self.report(place, MessageKind::UnknownRegister, text);
        }
        found
    }

    /// Report a register that nobody can use.
    ///
    /// # Arguments
    /// * `name` - Its name.
    /// * `place` - Where it is.
    fn report_fixed_register(&mut self, name: &str, place: Place) {
        let text = format!("{name} always has to stay as it was");
        self.report(place, MessageKind::WrongRegister, text);
    }
}

/// Find the first value of an attribute.
///
/// # Arguments
/// * `attributes` - All attributes of something.
/// * `name` - The name of the attribute.
///
/// # Returns
/// The value, or nothing if the attribute or its value is not there.
pub(super) fn find_name<'a>(
    attributes: &'a [Attribute],
    name: &str,
) -> Option<&'a Expression> {
    find_attribute(attributes, name)?.values.first()
}

/// Find out how much a register has to hold for a value.
///
/// # Arguments
/// * `known` - The type of the value, or nothing after a mistake.
/// * `direction` - Which way it goes. With `in`, only the address of a struct
///   or array travels.
///
/// # Returns
/// The widths that are possible, the usual one first. None for something that
/// is copied in memory, and nothing if the type is not known.
fn find_widths(
    known: Option<&KnownType>,
    direction: Direction,
) -> Option<&'static [Width]> {
    Some(match known?.kind {
        KnownKind::Bool => &[Width::Byte, Width::Flag],
        KnownKind::Char | KnownKind::U8 | KnownKind::I8 => &[Width::Byte],
        KnownKind::U16
        | KnownKind::I16
        | KnownKind::StringAddress
        | KnownKind::Pointer(_)
        | KnownKind::Function(_) => &[Width::Word],
        KnownKind::Structure(_)
        | KnownKind::Array(..)
        | KnownKind::String(_)
            if direction == Direction::In =>
        {
            &[Width::Word]
        }
        KnownKind::Structure(_)
        | KnownKind::Array(..)
        | KnownKind::String(_) => &[],
        KnownKind::Void | KnownKind::Fraction => return None,
    })
}

/// Describe how much a register holds.
///
/// # Arguments
/// * `width` - The width.
///
/// # Returns
/// Words for a message.
fn describe_width(width: Width) -> &'static str {
    match width {
        Width::Flag => "a flag for a bool",
        Width::Byte => "8 bits",
        Width::Word => "16 bits",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_registers.rs"]
mod tests;
