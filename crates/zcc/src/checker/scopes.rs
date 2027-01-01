//! The names inside of a function.
//!
//! A local variable is known from its declaration to the end of its block. So
//! the known ones are a *stack*: a new variable is put on top, and at the end
//! of a block all that came since its beginning are taken away. To know how
//! many, the height of the stack is noted when a block begins. This is
//! textbook knowledge, no source was read.
//!
//! ```text
//! void f(u8 a) {      a
//!     u8 b;           a b
//!     while (...) {   a b     height 2 is noted
//!         u8 c;       a b c
//!     }               a b     back to height 2
//! }
//! ```

use super::Checker;
use super::types::KnownType;
use crate::messages::{MessageKind, Place};

/// A local is a parameter or a variable of a function.
#[derive(Clone, Debug)]
pub(crate) struct Local {
    /// Its name.
    pub name: String,
    /// Where its name is.
    pub place: Place,
    /// The word for it when names are shown.
    pub word: &'static str,
    /// Its type. Nothing if there is a mistake in it.
    pub known: Option<KnownType>,
    /// Its value, if it is a constant number.
    pub value: Option<i64>,
    /// Whether it is always there, and not only while the function runs. It is
    /// `static`, or it would get the same value each time and never changes.
    pub is_static: bool,
    /// In how many blocks it is.
    pub depth: usize,
}

/// Scopes are the blocks that are open at the moment.
#[derive(Default)]
pub(super) struct Scopes {
    /// All locals of the function so far, also those that are gone.
    all: Vec<Local>,
    /// The known ones, by their place in `all`. The newest is the last one.
    known: Vec<usize>,
    /// How many were known when each open block began.
    heights: Vec<usize>,
}

impl Scopes {
    /// Begin a block.
    pub fn begin(&mut self) {
        self.heights.push(self.known.len());
    }

    /// End a block. What was declared in it is not known any more.
    pub fn end(&mut self) {
        let height = self.heights.pop().unwrap_or(0);
        self.known.truncate(height);
    }

    /// Find a local that is known here.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// The local, or nothing if there is none.
    pub fn find(&self, name: &str) -> Option<&Local> {
        self.find_with_index(name).map(|(_, local)| local)
    }

    /// Find a local that is known here, with its place in the function.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// How many are declared in front of it, and the local. Nothing if there
    /// is none.
    pub fn find_with_index(&self, name: &str) -> Option<(usize, &Local)> {
        let mut locals = self.known.iter().rev();
        let index = locals.find(|index| self.all[**index].name == name)?;
        Some((*index, &self.all[*index]))
    }

    /// Get the places of all locals that are known here.
    ///
    /// # Returns
    /// The places in the function, in the order of the source.
    pub fn get_known(&self) -> Vec<usize> {
        self.known.clone()
    }

    /// List all locals that are known here.
    ///
    /// # Returns
    /// The locals with their places in the function.
    pub fn list_known(&self) -> Vec<(usize, &Local)> {
        let known = self.known.iter();
        known.map(|index| (*index, &self.all[*index])).collect()
    }

    /// Count the locals of the function so far.
    ///
    /// # Returns
    /// How many there are. The next one gets this number.
    pub fn count_all(&self) -> usize {
        self.all.len()
    }

    /// Find a local anywhere in the function.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// The first one, also if its block has ended.
    pub fn find_anywhere(&self, name: &str) -> Option<&Local> {
        self.all.iter().find(|local| local.name == name)
    }

    /// Get all locals of the function.
    ///
    /// # Returns
    /// The locals in the order of the source.
    pub fn into_locals(self) -> Vec<Local> {
        self.all
    }
}

impl Checker<'_> {
    /// Add a parameter or local variable to the current block.
    ///
    /// # Arguments
    /// * `local` - The local. Its depth is filled in here.
    ///
    /// # Details
    /// A name that is known already is reported, also one of the whole
    /// program. The new one counts all the same.
    pub(super) fn add_local(&mut self, local: Local) {
        let name = &local.name;
        if self.position.scopes.find(name).is_none()
            && let Some((index, symbol)) = self.find_symbol(name)
        {
            let text = format!(
                "{name} would hide {} with this name, declared {}",
                symbol.kind.describe(),
                self.locate_symbol(index)
            );
            self.report(local.place, MessageKind::TakenName, text);
        }
        self.add_free_local(local);
    }

    /// Add a parameter or local variable, and only compare its name with those
    /// of the same function.
    ///
    /// # Arguments
    /// * `local` - The local.
    pub(super) fn add_free_local(&mut self, mut local: Local) {
        let name = &local.name;
        if let Some(first) = self.position.scopes.find(name) {
            let text = format!(
                "{name} is declared already, in line {}",
                first.place.line
            );
            self.report(local.place, MessageKind::TakenName, text);
        }
        local.depth = self.position.scopes.heights.len();
        self.position
            .scopes
            .known
            .push(self.position.scopes.all.len());
        self.position.scopes.all.push(local);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_scopes.rs"]
mod tests;
