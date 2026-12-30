//! All names of a program and their values.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::expression::{Expression, NameSource};
use crate::interface::Interface;
use crate::messages::{MessageKind, Problem};
use crate::target::is_named_operand;

/// Sign between a scope and the number of a macro use or repetition in it, as
/// in `main#2.wait`. It cannot be written in a source, so nothing collides.
pub const USE_MARK: char = '#';

/// A name kind tells what a name stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameKind {
    /// An address in the program.
    Label,
    /// The address of a routine.
    Routine,
    /// An address outside of the program.
    External,
    /// A number.
    Constant,
    /// The offset of a field in a structure.
    Field,
    /// A structure. It has a size but no value.
    Struct,
    /// A section. It has a size but no value.
    Section,
}

/// A name entry is everything that is known about a name.
///
/// A constant is calculated only when it is needed, so it can use names that
/// are defined behind it.
pub struct NameEntry {
    /// What the name stands for.
    pub kind: NameKind,
    /// Its value. Structures and sections have none.
    pub value: Option<Expression>,
    /// Address of the line, for `$` in the value.
    pub address: i32,
    /// Label or routine to which local names in the value belong.
    pub scope: String,
    /// True if the name began with a dot.
    pub is_local: bool,
    /// Registers of a routine.
    pub interface: Interface,
    /// File with the definition.
    pub path: PathBuf,
    /// Line of the definition.
    pub line: usize,
}

/// A name table holds all names.
#[derive(Default)]
pub struct NameTable {
    entries: BTreeMap<String, NameEntry>,
    /// Sizes of structures, routines and sections that are complete.
    sizes: BTreeMap<String, i32>,
    /// Constants that are being calculated, to find circles.
    active: RefCell<Vec<String>>,
    /// Labels in routines that are left out, with the name of the routine.
    left_out: BTreeMap<String, String>,
    /// Routines that are left out although something uses them.
    missed: RefCell<BTreeSet<String>>,
    /// Addresses of the texts that instructions load.
    texts: BTreeMap<Vec<u8>, i32>,
}

impl NameTable {
    /// Add a name.
    ///
    /// # Arguments
    /// * `name` - The full name.
    /// * `entry` - What it means.
    ///
    /// # Errors
    /// Fails if the name already exists.
    pub fn add_name(
        &mut self,
        name: String,
        entry: NameEntry,
    ) -> Result<(), Problem> {
        if let Some(other) = self.entries.get(&name) {
            return Err(MessageKind::RepeatedName.describe(format!(
                "{name} is already defined in {}:{}",
                other.path.display(),
                other.line
            )));
        }
        self.check_optional_name(&name)?;
        self.entries.insert(name, entry);
        Ok(())
    }

    /// Note a label in a routine that is left out.
    ///
    /// # Arguments
    /// * `name` - The label, or the routine itself.
    /// * `routine` - The routine.
    ///
    /// # Errors
    /// Fails if the routine has a name that already exists.
    pub fn add_left_out(
        &mut self,
        name: String,
        routine: &str,
    ) -> Result<(), Problem> {
        if name == routine {
            if let Some(other) = self.entries.get(&name) {
                return Err(MessageKind::RepeatedName.describe(format!(
                    "{name} is already defined in {}:{}",
                    other.path.display(),
                    other.line
                )));
            }
            self.check_optional_name(&name)?;
        }
        self.left_out.insert(name, routine.to_string());
        Ok(())
    }

    /// Check that a new name is not the one of a routine that is left out.
    ///
    /// # Arguments
    /// * `name` - The name.
    ///
    /// # Errors
    /// Fails if there is such a routine.
    fn check_optional_name(&self, name: &str) -> Result<(), Problem> {
        if self
            .left_out
            .get(name)
            .is_some_and(|routine| routine == name)
        {
            return Err(MessageKind::RepeatedName
                .describe(format!("{name} is already an optional proc")));
        }
        Ok(())
    }

    /// Get all routines that are left out.
    ///
    /// # Returns
    /// Their names.
    pub fn list_left_out(&self) -> BTreeSet<String> {
        self.left_out.values().cloned().collect()
    }

    /// Get the routines that must not be left out.
    ///
    /// # Returns
    /// The names of those that were wanted and not found.
    pub fn list_missed(&self) -> BTreeSet<String> {
        self.missed.borrow().clone()
    }

    /// Find a name.
    ///
    /// # Arguments
    /// * `name` - The full name.
    ///
    /// # Returns
    /// Its entry, or nothing. A routine that is left out is noted then.
    pub fn find_entry(&self, name: &str) -> Option<&NameEntry> {
        let entry = self.entries.get(name);
        if entry.is_none()
            && let Some(routine) = self.left_out.get(name)
        {
            self.missed.borrow_mut().insert(routine.clone());
        }
        entry
    }

    /// Set the address of a text.
    ///
    /// # Arguments
    /// * `bytes` - The text as it is in memory.
    /// * `address` - The address.
    pub fn set_text_address(&mut self, bytes: Vec<u8>, address: i32) {
        self.texts.insert(bytes, address);
    }

    /// Set the size of a structure, routine or section.
    ///
    /// # Arguments
    /// * `name` - The full name.
    /// * `size` - The number of bytes.
    pub fn set_size(&mut self, name: &str, size: i32) {
        self.sizes.insert(name.to_string(), size);
    }

    /// Get the size of a structure, routine or section.
    ///
    /// # Arguments
    /// * `name` - The full name.
    ///
    /// # Returns
    /// The number of bytes, or nothing if it is not known.
    pub fn get_size(&self, name: &str) -> Option<i32> {
        self.sizes.get(name).copied()
    }

    /// Get all names.
    ///
    /// # Returns
    /// The names with their entries.
    pub fn get_entries(&self) -> &BTreeMap<String, NameEntry> {
        &self.entries
    }

    /// Find the value of a full name.
    ///
    /// # Arguments
    /// * `name` - The full name.
    ///
    /// # Returns
    /// The value.
    ///
    /// # Errors
    /// Fails if the name has no value or its value needs itself.
    pub fn find_full_name(&self, name: &str) -> Result<i32, Problem> {
        let Some(entry) = self.find_entry(name) else {
            return Err(self.describe_missing_name(name));
        };
        let Some(value) = &entry.value else {
            return Err(MessageKind::NameWithoutValue.describe(format!(
                "{name} has a size, but it is not a value"
            )));
        };
        if self.active.borrow().iter().any(|active| active == name) {
            return Err(MessageKind::CircularValue
                .describe(format!("the value of {name} depends on itself")));
        }
        self.active.borrow_mut().push(name.to_string());
        let names = ScopedNames {
            table: self,
            scope: &entry.scope,
        };
        let value = value.calculate(&names, entry.address);
        self.active.borrow_mut().pop();
        value
    }

    /// Describe a name that does not exist.
    ///
    /// # Arguments
    /// * `name` - The full name.
    ///
    /// # Returns
    /// The message. It mentions a name that differs only in its case.
    pub fn describe_missing_name(&self, name: &str) -> Problem {
        let similar = self
            .entries
            .keys()
            .find(|other| other.eq_ignore_ascii_case(name));
        let text = match similar {
            Some(other) => {
                format!("{name} is not defined, but there is {other}")
            }
            None => format!("{name} is not defined"),
        };
        MessageKind::UndefinedName.describe(text)
    }
}

/// Scoped names know to which label or routine local names belong.
pub struct ScopedNames<'a> {
    /// All names.
    pub table: &'a NameTable,
    /// The label or routine.
    pub scope: &'a str,
}

impl NameSource for ScopedNames<'_> {
    fn find_value(&self, name: &str) -> Result<i32, Problem> {
        if let Some((owner, _)) = name.rsplit_once('.')
            && !owner.is_empty()
            && !is_inside(self.scope, owner)
            && self.table.entries.get(name).is_some_and(|e| e.is_local)
        {
            return Err(MessageKind::LocalNameOutside.describe(format!(
                "{name} is a local name and cannot be used outside of {owner}"
            )));
        }
        // A macro or repetition has a scope of its own. What it does not
        // know belongs to the place of its use.
        let mut scope = self.scope;
        let mut full_name = get_full_name(scope, name);
        while name.starts_with('.')
            && !self.table.entries.contains_key(&full_name)
            && let Some((outer, _)) = scope.rsplit_once(USE_MARK)
        {
            scope = outer;
            full_name = get_full_name(scope, name);
        }
        self.table.find_full_name(&full_name)
    }

    fn find_text(&self, bytes: &[u8]) -> Result<i32, Problem> {
        let address = self.table.texts.get(bytes).copied();
        address.ok_or_else(|| {
            MessageKind::UnsettledAddresses.describe("this text has no address")
        })
    }

    fn find_size(&self, name: &str) -> Result<i32, Problem> {
        if let Some(size) = self.table.get_size(name) {
            return Ok(size);
        }
        let Some(entry) = self.table.find_entry(name) else {
            return Err(self.table.describe_missing_name(name));
        };
        match entry.kind {
            NameKind::Struct | NameKind::Routine | NameKind::Section => {
                Err(MessageKind::UnknownSize
                    .describe(format!("the size of {name} is not known yet")))
            }
            _ => Err(MessageKind::NameWithoutSize.describe(format!(
                "{name} has no size; only structures, procs and sections \
                 have one"
            ))),
        }
    }
}

/// Check whether a scope is the same as another one or a macro used there.
///
/// # Arguments
/// * `scope` - The scope.
/// * `outer` - The other one.
///
/// # Returns
/// True if local names of the other one can be used.
fn is_inside(scope: &str, outer: &str) -> bool {
    scope
        .strip_prefix(outer)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(USE_MARK))
}

/// Get the full name of a label or constant.
///
/// # Arguments
/// * `scope` - The label or routine to which local names belong.
/// * `name` - The name as it was written.
///
/// # Returns
/// The name, with the scope in front if it is local.
pub fn get_full_name(scope: &str, name: &str) -> String {
    if name.starts_with('.') {
        format!("{scope}{name}")
    } else {
        name.to_string()
    }
}

/// Check whether a name cannot be used for a label or constant.
///
/// # Arguments
/// * `name` - The name.
///
/// # Returns
/// True for functions such as `low`, and for registers and conditions.
pub fn is_reserved(name: &str) -> bool {
    let is_function = ["low", "high", "sizeof"]
        .iter()
        .any(|function| function.eq_ignore_ascii_case(name));
    is_function || is_named_operand(name)
}

#[cfg(test)]
#[path = "../tests/unit/test_names.rs"]
mod tests;
