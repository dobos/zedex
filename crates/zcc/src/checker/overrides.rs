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
//! The new function has to fit as if its address were stored in a pointer with
//! the type of the old one; see `function_types`. The reason is assembly: it
//! can call the old one, and then it relies on its registers.

use super::names::SymbolKind;
use super::{Checker, Position};
use crate::messages::{MessageKind, Place};

/// A replacement is a function with `override` and the one that it replaces.
struct Replacement {
    /// The symbol of the new function.
    new: usize,
    /// The symbol of the old one.
    old: usize,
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
            replacements.push(Replacement { new, old });
        }
        for replacement in replacements {
            self.verify_replacement(&replacement);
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
        let Replacement { new, old } = *replacement;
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

#[cfg(test)]
#[path = "../../tests/unit/checker/test_overrides.rs"]
mod tests;
