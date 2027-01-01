//! Registers in attributes: `[register(HL)]`, `[returns(DE)]`,
//! `[destroys(AF)]`, `[restores(BC)]`.
//!
//! The names mean nothing here. `target` knows which registers there are, what
//! fits into them, and what a promise about them means. This module knows
//! where the names stand, and what travels between a function and its caller:
//!
//! | What | Its cargo |
//! |---|---|
//! | a number, a character | so many bytes |
//! | a `bool` | true or false |
//! | an address, a struct with `in` | an address |
//! | a `str`, also with `out` | an address; the size follows |
//! | the copy of a struct | a copy in memory |
//!
//! Two values that go in cannot share a register, and neither can two that
//! come out. One that goes in and one that comes out can.

use super::Checker;
use super::attributes::find_attribute;
use super::types::{KnownKind, KnownType};
use crate::messages::{MessageKind, Place};
use crate::target::{
    Cargo, Promise, Register, RegisterFault, find_usual_result, read_register,
};
use crate::tree::{Attribute, Direction, Expression, ExpressionKind, Function};

/// A traveler is a value on its way into a function or out of it.
pub(super) struct Traveler<'a> {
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
        // Then the code is not from the compiler.
        let is_foreign = function.body.is_none() || function.is_naked;
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        let result = self.find_result_register(function, is_foreign);
        outputs.extend(result.map(|register| Traveler {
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
            let cargo = find_cargo(known.as_ref(), direction);
            let register =
                self.check_register(value, &parameter.name, cargo, is_foreign);
            let Some(register) = register else {
                continue;
            };
            let others = if direction == Direction::Out {
                &mut outputs
            } else {
                &mut inputs
            };
            self.verify_free(register, others, value.place);
            others.push(Traveler {
                name: &parameter.name,
                register,
            });
        }
        self.check_promise(attributes, &outputs);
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
        let cargo = find_cargo(Some(&known), Direction::Copy);
        if let Some(value) = value {
            return self.check_register(value, "the result", cargo, is_foreign);
        }
        if is_copied {
            return None;
        }
        find_usual_result(cargo?)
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
            let cargo = find_cargo(known, Direction::Copy);
            self.check_register(value, name, cargo, false);
        }
    }

    /// Check what something promises about the registers.
    ///
    /// # Arguments
    /// * `attributes` - The attributes of a function or `asm` block.
    /// * `results` - What comes back in registers.
    pub(super) fn check_promise(
        &mut self,
        attributes: &[Attribute],
        results: &[Traveler],
    ) {
        let kind = MessageKind::WrongPromise;
        for word in ["destroys", "restores"] {
            let Some(list) = find_attribute(attributes, word) else {
                continue;
            };
            for value in &list.values {
                let ExpressionKind::Name(name) = &value.kind else {
                    // The form of the list was reported already.
                    return;
                };
                let register = read_register(name).and_then(|register| {
                    register.check_promised().map(|()| register)
                });
                let Some(register) = self.accept(register, value.place) else {
                    continue;
                };
                let mut results = results.iter();
                let result = results
                    .find(|result| result.register.has_common_part(register));
                if let Some(result) = result
                    && word == "restores"
                {
                    let text = format!(
                        "{} comes back in {}, so {name} cannot be restored",
                        result.name,
                        result.register.get_name()
                    );
                    self.report(value.place, kind, text);
                }
            }
        }
        if let Some(restores) = find_attribute(attributes, "restores")
            && let Some(name) = find_promise(attributes).find_conflict()
        {
            let text = format!("{name} cannot be both destroyed and restored");
            self.report(restores.place, kind, text);
        }
    }

    /// Check the register for a value.
    ///
    /// # Arguments
    /// * `value` - The name of the register.
    /// * `owner` - What it is for.
    /// * `cargo` - What it needs, or nothing if the type is not known.
    /// * `is_foreign` - Whether all registers are possible.
    ///
    /// # Returns
    /// The register, or nothing after a mistake.
    fn check_register(
        &mut self,
        value: &Expression,
        owner: &str,
        cargo: Option<Cargo>,
        is_foreign: bool,
    ) -> Option<&'static Register> {
        let ExpressionKind::Name(name) = &value.kind else {
            return None;
        };
        let register = self.accept(read_register(name), value.place)?;
        let fits = register.check_cargo(owner, cargo?, is_foreign);
        self.accept(fits.map(|()| register), value.place)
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
        others: &[Traveler],
        place: Place,
    ) {
        let mut others = others.iter();
        let other =
            others.find(|other| other.register.has_common_part(register));
        if let Some(other) = other {
            let text = format!(
                "{} is needed twice: {} is in {} already",
                register.get_name(),
                other.name,
                other.register.get_name()
            );
            self.report(place, MessageKind::SharedRegister, text);
        }
    }

    /// Accept a register, or report why it is not possible.
    ///
    /// # Arguments
    /// * `register` - What the target says.
    /// * `place` - Where the register is named.
    ///
    /// # Returns
    /// The register, or nothing after a mistake.
    fn accept(
        &mut self,
        register: Result<&'static Register, RegisterFault>,
        place: Place,
    ) -> Option<&'static Register> {
        register
            .map_err(|fault| self.report(place, fault.kind, fault.text))
            .ok()
    }
}

/// Find out what the source says about the registers.
///
/// # Arguments
/// * `attributes` - The attributes of a function or `asm` block.
///
/// # Returns
/// The promise, without names that are no registers.
pub(super) fn find_promise(attributes: &[Attribute]) -> Promise {
    let find_list = |word| {
        let values = find_attribute(attributes, word)?.values.iter();
        let names = values.filter_map(|value| match &value.kind {
            ExpressionKind::Name(name) => Some(name.as_str()),
            _ => None,
        });
        Some(names.collect::<Vec<_>>())
    };
    let (destroys, restores) = (find_list("destroys"), find_list("restores"));
    Promise::read(destroys.as_deref(), restores.as_deref())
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

/// Find out what a value needs on its way.
///
/// # Arguments
/// * `known` - The type of the value, or nothing after a mistake.
/// * `direction` - Which way it goes. With `in`, only the address of a struct
///   or array travels.
///
/// # Returns
/// What it needs, or nothing if the type is not known.
fn find_cargo(
    known: Option<&KnownType>,
    direction: Direction,
) -> Option<Cargo> {
    Some(match known?.kind {
        KnownKind::Bool => Cargo::Truth,
        KnownKind::Char | KnownKind::U8 | KnownKind::I8 => Cargo::Number(1),
        KnownKind::U16 | KnownKind::I16 => Cargo::Number(2),
        KnownKind::StringAddress
        | KnownKind::Pointer(_)
        | KnownKind::Function(_) => Cargo::Address,
        KnownKind::Structure(_)
        | KnownKind::Array(..)
        | KnownKind::String(_) => match direction {
            Direction::In => Cargo::Address,
            _ => Cargo::Copy,
        },
        KnownKind::Void | KnownKind::Fraction => return None,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_registers.rs"]
mod tests;
