//! All names of a program and their values.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::expression::{Expression, NameSource};
use crate::interface::Interface;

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
    ) -> Result<(), String> {
        if let Some(other) = self.entries.get(&name) {
            return Err(format!(
                "{name} is already defined in {}:{}",
                other.path.display(),
                other.line
            ));
        }
        self.entries.insert(name, entry);
        Ok(())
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
    pub fn find_full_name(&self, name: &str) -> Result<i32, String> {
        let Some(entry) = self.entries.get(name) else {
            return Err(self.describe_missing_name(name));
        };
        let Some(value) = &entry.value else {
            return Err(format!("{name} has a size, but it is not a value"));
        };
        if self.active.borrow().iter().any(|active| active == name) {
            return Err(format!("the value of {name} depends on itself"));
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
    pub fn describe_missing_name(&self, name: &str) -> String {
        let similar = self
            .entries
            .keys()
            .find(|other| other.eq_ignore_ascii_case(name));
        match similar {
            Some(other) => {
                format!("{name} is not defined, but there is {other}")
            }
            None => format!("{name} is not defined"),
        }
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
    fn find_value(&self, name: &str) -> Result<i32, String> {
        let full_name = get_full_name(self.scope, name);
        if let Some((owner, _)) = name.rsplit_once('.')
            && !owner.is_empty()
            && owner != self.scope
            && self.table.entries.get(name).is_some_and(|e| e.is_local)
        {
            return Err(format!(
                "{name} is a local name and cannot be used outside of {owner}"
            ));
        }
        self.table.find_full_name(&full_name)
    }

    fn find_size(&self, name: &str) -> Result<i32, String> {
        if let Some(size) = self.table.get_size(name) {
            return Ok(size);
        }
        let Some(entry) = self.table.entries.get(name) else {
            return Err(self.table.describe_missing_name(name));
        };
        match entry.kind {
            NameKind::Struct | NameKind::Routine | NameKind::Section => {
                Err(format!("the size of {name} is not known yet"))
            }
            _ => Err(format!(
                "{name} has no size; only structures, routines and sections \
                 have one"
            )),
        }
    }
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
