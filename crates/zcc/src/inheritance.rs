//! What a function with `override` takes over from the other one.
//!
//! An override is the same function with another block. So what its callers or
//! the hardware rely on stays, without being repeated (D361):
//!
//! ```text
//! [at(0x0038), interrupt] void handle_interrupt() { }     the library
//! override void handle_interrupt() { frames++; }          also [interrupt]
//! ```
//!
//! - Copied here: `interrupt`, `noreturn`, `returns`, and those of parameters.
//! - Kept by `checker::sections`: `at` and `section`, as their values belong to
//!   the other file.
//! - Not kept: `destroys`, `restores` and `careful`, as they describe the other
//!   block.
//!
//! Without `[destroys]`, a function counts as one that changes all registers.
//! So leaving it out is always right, and keeping it could be wrong.
//!
//! What the override says itself is stronger, and `[!interrupt]` keeps the
//! attribute away. The copies get the place of the function, so that messages
//! about them are in the right file.
//!
//! This happens once, when all files are read. Nobody else has to know that an
//! attribute was not written there.

use std::collections::BTreeMap;

use crate::checker::attributes::{PLACES, is_inherited};
use crate::messages::Place;
use crate::program::Source;
use crate::tree::{Attribute, DeclarationKind, Function};

/// Give each function with `override` the attributes of the other one.
///
/// # Arguments
/// * `sources` - All files of a program.
///
/// # Details
/// If there is not exactly one other function, the checker reports it, and
/// nothing is copied.
pub fn complete_overrides(sources: &mut [Source]) {
    let functions = || {
        let sources = sources.iter();
        let declarations = sources.flat_map(|source| &source.file.declarations);
        declarations.filter_map(|declaration| match &declaration.kind {
            DeclarationKind::Function(function) => Some(function),
            _ => None,
        })
    };
    let overrides = functions().filter(|function| function.is_override);
    let mut others: BTreeMap<String, Vec<Function>> = overrides
        .map(|function| (function.name.clone(), vec![]))
        .collect();
    for function in functions().filter(|function| !function.is_override) {
        if let Some(found) = others.get_mut(&function.name) {
            // Only its head is needed.
            let parameters = function.parameters.clone();
            let attributes = function.attributes.clone();
            found.push(Function {
                attributes,
                parameters,
                body: None,
                result: function.result.clone(),
                name: function.name.clone(),
                ..*function
            });
        }
    }
    let files = sources.iter_mut().map(|source| &mut source.file);
    for declaration in files.flat_map(|file| &mut file.declarations) {
        if let DeclarationKind::Function(function) = &mut declaration.kind
            && function.is_override
            && let Some([other]) = others.get(&function.name).map(Vec::as_slice)
        {
            copy_attributes(function, other);
        }
    }
}

/// Copy the attributes of a function that it does not have itself.
///
/// # Arguments
/// * `function` - The function with `override`.
/// * `other` - The one that it overrides.
fn copy_attributes(function: &mut Function, other: &Function) {
    let place = function.place;
    for attribute in &other.attributes {
        let mut own = function.attributes.iter();
        // Also if it is there with a `!`.
        if is_inherited(&attribute.name)
            && !own.any(|found| found.name == attribute.name)
        {
            function.attributes.push(copy_attribute(attribute, place));
        }
    }
    let parameters = function.parameters.iter_mut().zip(&other.parameters);
    for (parameter, other) in parameters {
        let is_place =
            |attribute: &&Attribute| PLACES.contains(&&*attribute.name);
        // A parameter can only be in one place.
        if parameter.attributes.iter().any(|found| is_place(&found)) {
            continue;
        }
        let places = other.attributes.iter().filter(is_place);
        let places = places.map(|found| copy_attribute(found, parameter.place));
        parameter.attributes.extend(places);
    }
}

/// Copy an attribute to another place.
///
/// # Arguments
/// * `attribute` - The attribute.
/// * `place` - The new place.
///
/// # Returns
/// The copy. Its values have the new place, too.
fn copy_attribute(attribute: &Attribute, place: Place) -> Attribute {
    let mut copy = attribute.clone();
    copy.place = place;
    for value in &mut copy.values {
        value.place = place;
    }
    copy
}

#[cfg(test)]
#[path = "../tests/unit/test_inheritance.rs"]
mod tests;
