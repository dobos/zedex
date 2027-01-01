//! Functions that replace others.
//!
//! ```text
//! import <rom.zc>;                                has a function print
//! override void print(str_callback text) {...}    all calls come here
//! ```
//!
//! The function of the library is gone then, also for the library itself. This
//! happens before any name is looked up, so nothing else has to know about it.
//!
//! There has to be exactly one function with `override` and exactly one
//! without. So the order of the files never decides.
//!
//! The new function has to fit the calls of the old one: the same types, and
//! the same registers for them; see `function_types`. Assembly can have such a
//! call. Which registers *change* can be different, as the compiler looks at
//! the new function for each call. Only assembly does not, so there is a
//! warning if it calls the function.
//!
//! An `override` with only a name keeps the function and moves it:
//!
//! ```text
//! [section(FAST)] override print_at;
//! ```

use super::names::SymbolKind;
use super::{Checker, Position};
use crate::messages::{MessageKind, Place};
use crate::tree::{Function, StatementKind};

/// A replacement is a function with `override` and the one that it replaces.
struct Replacement {
    /// The symbol of the new function.
    new: usize,
    /// The symbol of the old one.
    old: usize,
    /// Registers that only the new one changes, in words.
    lost: Option<String>,
}

impl Checker<'_> {
    /// Replace all functions for which there is one with `override`.
    ///
    /// # Details
    /// All names move first. A type can depend on a function that is replaced,
    /// as `u8[get_size()]` does, so nothing can be compared before.
    pub(super) fn exchange_functions(&mut self) {
        let mut replacements: Vec<Replacement> = Vec::new();
        for new in self.overrides.clone() {
            let place = self.enter_override(new);
            let name = self.symbols[new].name;
            let Some(old) = self.names.get(name).copied() else {
                let text = format!(
                    "there is no other function {name} that this one could \
                     replace; is an import missing?"
                );
                self.report(place, MessageKind::NothingReplaced, text);
                self.names.insert(name, new);
                continue;
            };
            let location = self.locate_symbol(old);
            let SymbolKind::Function(function) = self.symbols[old].kind else {
                let text = format!(
                    "{name} is {}, declared {location}; override only \
                     replaces a function",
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
            replacements.push(Replacement {
                new,
                old,
                lost: self.find_change_difference(new, old),
            });
        }
        for replacement in &replacements {
            self.verify_replacement(replacement);
        }
        // Only now it is known which functions are left.
        for replacement in &replacements {
            self.warn_lost_registers(replacement);
        }
    }

    /// Warn if assembly calls a function that changes more registers than the
    /// one that it replaces.
    ///
    /// # Arguments
    /// * `replacement` - Both functions.
    fn warn_lost_registers(&mut self, replacement: &Replacement) {
        let Replacement { new, lost, .. } = replacement;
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

    /// Find the functions that an `override` with only a name moves.
    pub(super) fn apply_adjustments(&mut self) {
        for (source, adjustment) in self.adjustments.clone() {
            self.position = Position {
                source,
                ..Position::default()
            };
            let name = &adjustment.name;
            let place = adjustment.place;
            let Some((index, symbol)) = self.find_symbol(name) else {
                let text = format!(
                    "there is no function {name} that could be moved; is an \
                     import missing?"
                );
                self.report(place, MessageKind::NothingReplaced, text);
                continue;
            };
            let location = self.locate_symbol(index);
            let (kind, text) = match symbol.kind {
                SymbolKind::Function(_)
                    if let Some((_, other)) = self.adjusted.get(&index) =>
                {
                    let text = format!(
                        "there is another override for {name} with the name \
                         alone, in line {}; only one is possible",
                        other.place.line
                    );
                    (MessageKind::TakenName, text)
                }
                SymbolKind::Function(function) if function.is_override => {
                    let text = format!(
                        "{name} has an override already, {location}; write \
                         the attribute there"
                    );
                    (MessageKind::TakenName, text)
                }
                SymbolKind::Function(function) if function.body.is_none() => {
                    let text = format!(
                        "{name} is extern, {location}: its code exists \
                         already and cannot be moved"
                    );
                    (MessageKind::WrongName, text)
                }
                SymbolKind::Function(_) if adjustment.attributes.is_empty() => {
                    let text = format!(
                        "this changes nothing; [section(NAME)] in front says \
                         where {name} goes, and a new function needs a type, \
                         parameters and a block"
                    );
                    (MessageKind::WrongAttribute, text)
                }
                SymbolKind::Function(_) => {
                    self.adjusted.insert(index, (source, adjustment));
                    continue;
                }
                kind => {
                    let text = format!(
                        "{name} is {}, declared {location}; override is only \
                         for functions",
                        kind.describe()
                    );
                    (MessageKind::WrongName, text)
                }
            };
            self.report(place, kind, text);
        }
    }

    /// Check that a function fits all calls of the one that it replaces.
    ///
    /// # Arguments
    /// * `replacement` - Both functions.
    ///
    /// # Details
    /// If it does not fit, that is reported, and the old one gets its name
    /// back. Otherwise each of its calls would be reported, too.
    fn verify_replacement(&mut self, replacement: &Replacement) {
        let Replacement { new, old, .. } = *replacement;
        let place = self.enter_override(new);
        let name = self.symbols[new].name;
        let is_interrupt = self.has_attribute(new, "interrupt");
        let difference = if is_interrupt == self.has_attribute(old, "interrupt")
        {
            self.find_call_difference(new, old)
        } else if is_interrupt {
            Some("it is an interrupt function".to_string())
        } else {
            Some("it is no interrupt function".to_string())
        };
        if let Some(difference) = difference {
            let location = self.locate_symbol(old);
            let text = format!(
                "this {name} cannot replace the one {location}: {difference}"
            );
            self.report(place, MessageKind::WrongType, text);
            self.names.insert(name, old);
        } else if let SymbolKind::Function(function) = self.symbols[old].kind {
            self.symbols[old].kind = SymbolKind::Replaced(function);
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
        let symbol = self.symbols[index];
        self.position = Position {
            source: symbol.source,
            ..Position::default()
        };
        symbol.place
    }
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
    function.body.iter().flatten().any(|statement| {
        let StatementKind::Assembly(_, text) = &statement.kind else {
            return false;
        };
        let text = String::from_utf8_lossy(text);
        text.lines().any(|line| {
            let code = line.split(';').next().unwrap_or_default();
            code.split(|c| !is_part(c)).any(|word| word == name)
        })
    })
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_overrides.rs"]
mod tests;
