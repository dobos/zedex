//! `override`: changing what is declared somewhere else, usually in a library.
//!
//! | Written as | What it changes |
//! |---|---|
//! | `override void print(...) { ... }` | the whole function |
//! | `[section(FAST)] override print_at;` | where a function or variable is |
//! | `[size(0x4000)] override section PROGRAM;` | single attributes |
//!
//! Each time, there has to be exactly one declaration with `override` and
//! exactly one without. So the order of the files never decides, and what an
//! override does not mention stays as it is. To take an attribute away, it is
//! mentioned with a `!`, as in `[!default] override section PROGRAM;`. That is
//! a mistake if there is none.
//!
//! # Whole functions
//!
//! ```text
//! import <rom.zc>;                                has a function print
//! override void print(str_callback text) {...}    all calls come here
//! ```
//!
//! The function of the library is gone then, also for the library itself. This
//! happens before any name is looked up, so nothing else has to know about it.
//!
//! The new function is where the old one was: it keeps `[at]` and `[section]`,
//! unless it gives others or takes them away. So a routine for an interrupt
//! stays at its address. Who replaces a routine of the ROM writes `[!at]`.
//! `inheritance` has copied all other attributes, except for those that depend
//! on the code, like `[destroys]`.
//!
//! The new function has to fit the calls of the old one: the same types, and
//! the same registers for them; see `function_types`. Assembly can have such a
//! call. Which registers it *destroys* can be different, as the compiler looks
//! at the new function for each call. Assembly does not, and neither does the
//! `[destroys]` of a function whose assembly calls it, so there is a
//! warning if it calls the function.

use super::attributes::{
    find_attribute, find_removed_attribute, is_inherited, is_section_attribute,
};
use super::combinations::has_assembly;
use super::names::{Symbol, SymbolKind};
use super::{Checker, Position};
use crate::messages::{MessageKind, Place};
use crate::tree::{Attribute, Function, Override, Storage};

/// A function override is a function with `override` and the one that is gone.
struct FunctionOverride {
    /// The symbol of the new function.
    new: usize,
    /// The symbol of the old one.
    old: usize,
    /// Registers that only the new one destroys, in words.
    lost: Option<String>,
}

impl<'a> Checker<'a> {
    /// Give the names of functions to those with `override`.
    ///
    /// # Details
    /// All names move first. A type can depend on a function that is
    /// overridden, as `u8[get_size()]` does, so nothing can be compared before.
    pub(super) fn apply_function_overrides(&mut self) {
        let mut overrides: Vec<FunctionOverride> = Vec::new();
        for new in self.function_overrides.clone() {
            let place = self.enter_override(new);
            let name = self.symbols[new].name;
            let Some(old) = self.names.get(name).copied() else {
                let text = format!(
                    "there is no other function {name} to override; is an \
                     import missing?"
                );
                self.report(place, MessageKind::NothingOverridden, text);
                self.names.insert(name, new);
                continue;
            };
            let location = self.locate_symbol(old);
            let SymbolKind::Function(function) = self.symbols[old].kind else {
                let text = format!(
                    "{name} is {}, declared {location}, so a function \
                     cannot override it",
                    self.symbols[old].kind.describe()
                );
                self.report(place, MessageKind::TakenName, text);
                continue;
            };
            if function.is_override {
                let text = format!(
                    "there is another override for {name} {location}; only \
                     one is possible"
                );
                self.report(place, MessageKind::TakenName, text);
                continue;
            }
            self.names.insert(name, new);
            overrides.push(FunctionOverride {
                new,
                old,
                lost: self.find_change_difference(new, old),
            });
        }
        for found in &overrides {
            self.verify_override(found);
        }
        // Only now it is known which functions are left.
        for found in &overrides {
            self.warn_lost_registers(found);
        }
    }

    /// Warn if assembly calls a function that destroys more registers than the
    /// one that it overrides.
    ///
    /// # Arguments
    /// * `found` - Both functions.
    fn warn_lost_registers(&mut self, found: &FunctionOverride) {
        let FunctionOverride { new, lost, .. } = found;
        let new = *new;
        let name = self.symbols[new].name;
        if self.names.get(name) != Some(&new) {
            return;
        }
        let Some(difference) = lost else {
            return;
        };
        let mut callers = (0..self.symbols.len()).filter(|index| {
            let kind = self.symbols[*index].kind;
            *index != new
                && matches!(kind, SymbolKind::Function(function)
                    if has_assembly_name(function, name))
        });
        let Some(caller) = callers.next() else {
            return;
        };
        let place = self.enter_override(new);
        let text = format!(
            "the assembly of {}, {}, uses {name} and may rely on registers \
             that it kept so far: {difference}",
            self.symbols[caller].name,
            self.locate_symbol(caller)
        );
        self.warn(place, MessageKind::LostRegister, text);
    }

    /// Find what each `override` with only a name belongs to.
    pub(super) fn apply_attribute_overrides(&mut self) {
        for (source, changed) in self.attribute_overrides.clone() {
            self.position = Position {
                source,
                ..Position::default()
            };
            if let Some((place, kind, text)) = self.find_wrong_override(changed)
            {
                self.report(place, kind, text);
                continue;
            }
            let has_place = ["at", "section"].iter().any(|name| {
                changed.attributes.iter().any(|found| found.name == *name)
            });
            if has_place
                && let Some((index, _)) = self.find_symbol(&changed.name)
            {
                self.overridden_places.insert(index, (source, changed));
            }
        }
    }

    /// Find the mistake in an `override` with only a name.
    ///
    /// # Arguments
    /// * `changed` - The override, in the current file.
    ///
    /// # Returns
    /// The place, kind and text of the message, or nothing if it is right.
    fn find_wrong_override(
        &mut self,
        changed: &Override,
    ) -> Option<(Place, MessageKind, String)> {
        let Override {
            attributes,
            name,
            place,
        } = changed;
        let Some((index, symbol)) = self.find_symbol(name) else {
            let text = format!(
                "there is no {name} to override; is an import missing?"
            );
            return Some((*place, MessageKind::NothingOverridden, text));
        };
        let location = self.locate_symbol(index);
        let is_external = match symbol.kind {
            SymbolKind::Function(function) if function.is_override => {
                let text = format!(
                    "{name} has an override already, {location}; write the \
                     attributes there"
                );
                return Some((*place, MessageKind::TakenName, text));
            }
            SymbolKind::Function(function) if function.is_inserted() => {
                let text = format!(
                    "{name}, declared {location}, is naked inline and stands \
                     where it is called, so it has no place of its own"
                );
                return Some((*place, MessageKind::WrongName, text));
            }
            SymbolKind::Function(function) => function.body.is_none(),
            SymbolKind::Variable(variables, _)
                if !self.is_number_constant(index) =>
            {
                variables.storage == Storage::External
            }
            kind => {
                let text = format!(
                    "{name} is {}, declared {location}, and has no place in \
                     memory",
                    kind.describe()
                );
                return Some((*place, MessageKind::WrongName, text));
            }
        };
        if let Some((other, found)) = self.overridden_places.get(&index) {
            let path = self.program.sources[*other].path.display();
            let text = format!(
                "there is another override for {name}, in {path}:{}; only \
                 one is possible",
                found.place.line
            );
            return Some((*place, MessageKind::TakenName, text));
        }
        if attributes.is_empty() {
            let text = format!(
                "this changes nothing; [section(NAME)] or [at(ADDRESS)] in \
                 front says where {name} is"
            );
            return Some((*place, MessageKind::WrongAttribute, text));
        }
        if let Some(section) = find_attribute(attributes, "section")
            && is_external
        {
            let text = format!(
                "{name} is extern, {location}: it exists already, so it only \
                 has an address, [at(ADDRESS)]"
            );
            return Some((section.place, MessageKind::WrongAttribute, text));
        }
        self.find_wrong_place(index, name, attributes)
    }

    /// Find the mistake in the attributes that say where something is instead.
    ///
    /// # Arguments
    /// * `old` - The symbol of what is overridden.
    /// * `name` - Its name.
    /// * `attributes` - Those of the override.
    ///
    /// # Returns
    /// The place, kind and text of the message, or nothing if all is right.
    fn find_wrong_place(
        &self,
        old: usize,
        name: &str,
        attributes: &[Attribute],
    ) -> Option<(Place, MessageKind, String)> {
        let own = self.list_own_attributes(old);
        let location = self.locate_symbol(old);
        for other in ["at", "section"] {
            if let Some(found) = find_removed_attribute(attributes, other)
                && find_attribute(own, other).is_none()
            {
                let text = describe_missing(name, other, &location);
                let kind = MessageKind::NothingOverridden;
                return Some((found.place, kind, text));
            }
        }
        let section = find_attribute(attributes, "section")?;
        let has_address = find_attribute(own, "at").is_some()
            && find_attribute(attributes, "at").is_none()
            && find_removed_attribute(attributes, "at").is_none();
        has_address.then(|| {
            let text = format!(
                "{name} has [at(...)], {location}, which is stronger than a \
                 section; [!at] takes it away"
            );
            (section.place, MessageKind::WrongAttribute, text)
        })
    }

    /// List the attributes with which something is declared.
    ///
    /// # Arguments
    /// * `index` - Its symbol.
    ///
    /// # Returns
    /// The attributes, without what an override changes.
    pub(super) fn list_own_attributes(&self, index: usize) -> &'a [Attribute] {
        match self.symbols[index].kind {
            SymbolKind::Function(function)
            | SymbolKind::Overridden(function) => &function.attributes,
            SymbolKind::Variable(variables, _) => &variables.attributes,
            SymbolKind::Section(section) => &section.attributes,
            _ => &[],
        }
    }

    /// Change the attributes of each section for which there is an `override`.
    pub(super) fn apply_section_overrides(&mut self) {
        let mut earlier: Vec<usize> = Vec::new();
        for new in self.section_overrides.clone() {
            let Symbol {
                name, place, kind, ..
            } = self.symbols[new];
            self.enter_symbol_file(new);
            let SymbolKind::Section(section) = kind else {
                continue;
            };
            let mut others = earlier.iter().copied();
            if let Some(other) =
                others.find(|other| self.symbols[*other].name == name)
            {
                let text = format!(
                    "there is another override for {name} {}; only one is \
                     possible",
                    self.locate_symbol(other)
                );
                self.report(place, MessageKind::TakenName, text);
                continue;
            }
            earlier.push(new);
            let old = self.sections.get(name).copied();
            let area = old.and_then(|old| self.areas.get(&old)).cloned();
            let (Some(old), Some(area)) = (old, area) else {
                let text = format!(
                    "there is no other section {name} to override; is an \
                     import missing?"
                );
                self.report(place, MessageKind::NothingOverridden, text);
                continue;
            };
            if section.attributes.is_empty() && !section.is_external {
                let text = format!(
                    "this changes nothing; attributes in front, such as \
                     [size(0x1000)], say what is different in {name}"
                );
                self.report(place, MessageKind::WrongAttribute, text);
                continue;
            }
            let attributes = &section.attributes;
            self.verify_removed_attributes(
                attributes,
                old,
                is_section_attribute,
            );
            let area = self.check_area(section, area);
            self.areas.insert(old, area);
        }
    }

    /// Verify that a section or function has what its override takes away.
    ///
    /// # Arguments
    /// * `attributes` - Those of the override, in the current file.
    /// * `old` - The symbol of what is overridden.
    /// * `is_concerned` - Says whether to look at the attribute with a name.
    fn verify_removed_attributes(
        &mut self,
        attributes: &[Attribute],
        old: usize,
        is_concerned: fn(&str) -> bool,
    ) {
        let own = self.list_own_attributes(old);
        for attribute in attributes.iter().filter(|found| found.is_removed) {
            // Other mistakes in it were reported with the attributes.
            if attribute.values.is_empty()
                && is_concerned(&attribute.name)
                && find_attribute(own, &attribute.name).is_none()
            {
                let location = self.locate_symbol(old);
                let name = self.symbols[old].name;
                let text = describe_missing(name, &attribute.name, &location);
                let kind = MessageKind::NothingOverridden;
                self.report(attribute.place, kind, text);
            }
        }
    }

    /// Check that a function fits all calls of the one that it overrides.
    ///
    /// # Arguments
    /// * `found` - Both functions.
    ///
    /// # Details
    /// If it does not fit, that is reported, and the old one gets its name
    /// back. Otherwise each of its calls would be reported, too.
    fn verify_override(&mut self, found: &FunctionOverride) {
        let FunctionOverride { new, old, .. } = *found;
        let place = self.enter_override(new);
        let name = self.symbols[new].name;
        let is_interrupt = self.has_attribute(new, "interrupt");
        // The other way round, somebody wrote [!interrupt]. Nobody calls the
        // old function, so this is possible.
        let difference =
            if is_interrupt && !self.has_attribute(old, "interrupt") {
                Some("it is an interrupt function".to_string())
            } else {
                self.find_call_difference(new, old)
            };
        if let Some(difference) = difference {
            let location = self.locate_symbol(old);
            let text = format!(
                "this {name} cannot override the one {location}: {difference}"
            );
            self.report(place, MessageKind::WrongType, text);
            self.names.insert(name, old);
        } else if let SymbolKind::Function(function) = self.symbols[old].kind {
            let attributes = self.list_own_attributes(new);
            if let Some((place, kind, text)) =
                self.find_wrong_place(old, name, attributes)
            {
                self.report(place, kind, text);
            }
            self.verify_removed_attributes(attributes, old, is_inherited);
            self.symbols[old].kind = SymbolKind::Overridden(function);
            self.overridden_functions.insert(new, old);
        }
    }

    /// Go to the file of a function with `override`.
    ///
    /// # Arguments
    /// * `index` - Its symbol.
    ///
    /// # Returns
    /// Where its name is.
    fn enter_override(&mut self, index: usize) -> Place {
        self.enter_symbol_file(index);
        self.symbols[index].place
    }
}

/// Describe that an override takes away what is not there.
///
/// # Arguments
/// * `name` - What is overridden.
/// * `attribute` - The attribute.
/// * `location` - Where it is declared.
///
/// # Returns
/// The text of the message.
fn describe_missing(name: &str, attribute: &str, location: &str) -> String {
    format!("{name}, declared {location}, has no {attribute} to take away")
}

/// Check whether the assembly of a function has a name in it.
///
/// # Arguments
/// * `function` - The function.
/// * `name` - The name. It is not searched in comments.
///
/// # Returns
/// True if it is there.
fn has_assembly_name(function: &Function, name: &str) -> bool {
    let is_part = |character: char| {
        character.is_ascii_alphanumeric() || "_.".contains(character)
    };
    let body = function.body.as_deref().unwrap_or_default();
    has_assembly(body, &|text| {
        let text = String::from_utf8_lossy(&text.bytes);
        text.lines().any(|line| {
            let code = line.split(';').next().unwrap_or_default();
            code.split(|c| !is_part(c)).any(|word| word == name)
        })
    })
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_overrides.rs"]
mod tests;
