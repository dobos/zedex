//! Sections: which memory there is, and what goes where.
//!
//! ```text
//! section ROM {
//!     start = 0; size = 0x4000; readonly; default; variables = RAM;
//! }
//! section RAM { start = 0x5C00; size = 0x0100; noload; }
//! ```
//!
//! First the entries of each section are checked, then whether two sections
//! need the same memory. After that, each function and each global variable
//! gets its place. The strongest wins:
//!
//! 1. `[at(0x4000)]`: this address, whatever the sections say.
//! 2. `[section(SLOW)]` in front of it.
//! 3. `use section SLOW;` at the top of its file.
//! 4. The section that is `default`.
//!
//! A variable that is found by 3 or 4 goes on to the section behind
//! `variables =`, if there is one. Constants stay with the functions.
//!
//! `override section ROM { size = 0x2000; }` changes single entries of a
//! section, usually of one in a library, before anything is compared.
//!
//! What has none of these has no place. That is only a mistake when code is
//! generated, so that a file of a library can be checked alone.

use super::attributes::find_attribute;
use super::names::SymbolKind;
use super::types::{KnownKind, KnownType};
use super::values::is_constant_number;
use super::{Checker, Position};
use crate::intermediate;
use crate::messages::{MessageKind, Place};
use crate::target::MEMORY_SIZE;
use crate::tree::{
    Attribute, Expression, ExpressionKind, NamedValue, Section, Storage,
};

/// An area is what is known about a section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Area {
    /// Its first address, or nothing after a mistake.
    pub start: Option<i64>,
    /// How many bytes it has, or nothing after a mistake.
    pub size: Option<i64>,
    /// Whether all goes here that says nothing else.
    is_default: bool,
    /// Whether the program cannot change it.
    is_read_only: bool,
    /// Whether it only gives addresses, without bytes in the output.
    is_unloaded: bool,
    /// Where its variables go instead, as a symbol.
    variables: Option<usize>,
    /// The output file of its own.
    file: Option<String>,
}

/// A placement says where something is in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placement {
    /// At a fixed address.
    Address(i64),
    /// Somewhere in a section, which is given by its symbol.
    Section(usize),
}

/// Contents are something that needs a place in a section.
struct Contents<'a> {
    name: &'a str,
    place: Place,
    attributes: &'a [Attribute],
    /// Whether the running program changes it.
    is_changed: bool,
    /// Whether there are bytes for it in the output.
    has_bytes: bool,
}

impl Checker<'_> {
    /// Check all sections, and give everything outside of functions its place.
    pub(super) fn check_sections(&mut self) {
        let program = self.program;
        for index in 0..self.symbols.len() {
            if let SymbolKind::Section(section) = self.symbols[index].kind
                && !section.is_override
            {
                self.enter_symbol_file(index);
                let area = self.check_entries(section, Area::default());
                // A second one with this name was reported with the names.
                if self.sections.get(&*section.name) == Some(&index) {
                    self.areas.insert(index, area);
                }
            }
        }
        self.apply_section_overrides();
        self.verify_areas();
        for (source, file) in program.sources.iter().enumerate() {
            self.position = Position {
                source,
                ..Position::default()
            };
            if let Some(used) = &file.file.section {
                self.find_section(&used.name, used.place);
            }
        }
        for index in 0..self.symbols.len() {
            self.enter_symbol_file(index);
            if let Some(placement) = self.find_placement(index) {
                self.placements.insert(index, placement);
            }
        }
    }

    /// Go to the file of a symbol.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    pub(super) fn enter_symbol_file(&mut self, index: usize) {
        self.position = Position {
            source: self.symbols[index].source,
            ..Position::default()
        };
    }

    /// Check the entries of a section.
    ///
    /// # Arguments
    /// * `section` - The section.
    /// * `area` - What is known without them. For an override, that is what
    ///   the entries of the other section say.
    ///
    /// # Returns
    /// The same with what they say.
    pub(super) fn check_entries(
        &mut self,
        section: &Section,
        mut area: Area,
    ) -> Area {
        let mut found: Vec<&str> = Vec::new();
        for entry in &section.entries {
            if found.contains(&&*entry.name) {
                let text = format!("{} is here already", entry.name);
                self.report(entry.place, MessageKind::WrongEntry, text);
                continue;
            }
            found.push(&entry.name);
            self.check_entry(entry, &mut area);
        }
        for name in ["start", "size"] {
            if !found.contains(&name) && !section.is_override {
                let text = format!("{} needs a {name}", section.name);
                self.report(section.place, MessageKind::WrongEntry, text);
            }
        }
        if area.is_unloaded && area.file.is_some() {
            let text = format!(
                "{} has noload, so there are no bytes for a file",
                section.name
            );
            self.report(section.place, MessageKind::WrongSection, text);
        }
        if let (Some(start), Some(size)) = (area.start, area.size)
            && start + size > MEMORY_SIZE
        {
            let text = format!(
                "{} would end behind the memory: there are only {} bytes \
                 from its start on",
                section.name,
                MEMORY_SIZE - start
            );
            self.report(section.place, MessageKind::WrongSection, text);
            area.size = None;
        }
        area
    }

    /// Check one entry of a section.
    ///
    /// # Arguments
    /// * `entry` - The entry.
    /// * `area` - What it says is written there.
    fn check_entry(&mut self, entry: &NamedValue, area: &mut Area) {
        let value = entry.value.as_ref();
        let example = match (&*entry.name, value) {
            ("start", Some(value)) => {
                area.start = self.find_size(value, 0, MEMORY_SIZE - 1);
                return;
            }
            ("size", Some(value)) => {
                area.size = self.find_size(value, 1, MEMORY_SIZE);
                return;
            }
            ("variables", Some(value)) => match &value.kind {
                ExpressionKind::Name(name) => {
                    area.variables = self.find_section(name, value.place);
                    return;
                }
                _ => "variables = RAM",
            },
            ("file", Some(value)) => match &value.kind {
                ExpressionKind::StringConstant(name) if !name.is_empty() => {
                    area.file = Some(String::from_utf8_lossy(name).into());
                    return;
                }
                _ => "file = \"level.bin\"",
            },
            ("default", None) => return area.is_default = true,
            ("readonly", None) => return area.is_read_only = true,
            ("noload", None) => return area.is_unloaded = true,
            ("start", None) => "start = 0x8000",
            ("size", None) => "size = 0x1000",
            ("variables", None) => "variables = RAM",
            ("file", None) => "file = \"level.bin\"",
            ("default", _) => "default",
            ("readonly", _) => "readonly",
            ("noload", _) => "noload",
            _ => {
                let text = format!(
                    "a section has no {}; possible are start, size, default, \
                     readonly, noload, variables and file",
                    entry.name
                );
                self.report(entry.place, MessageKind::WrongEntry, text);
                return;
            }
        };
        let text = format!("this is written as {example};");
        self.report(entry.place, MessageKind::WrongEntry, text);
    }

    /// Calculate an address or a number of bytes.
    ///
    /// # Arguments
    /// * `value` - The expression.
    /// * `least` - The least value that is possible.
    /// * `largest` - The largest one.
    ///
    /// # Returns
    /// The number, or nothing after a mistake.
    fn find_size(
        &mut self,
        value: &Expression,
        least: i64,
        largest: i64,
    ) -> Option<i64> {
        let number = self.calculate_constant(value)?;
        if (least..=largest).contains(&number) {
            return Some(number);
        }
        let text =
            format!("{number} is not possible, only {least} to {largest}");
        self.report(value.place, MessageKind::ValueTooLarge, text);
        None
    }

    /// Verify that sections go together: a single default, nothing in the same
    /// memory, and variables where they can be changed.
    fn verify_areas(&mut self) {
        let indexes: Vec<_> = self.areas.keys().copied().collect();
        let mut default: Option<usize> = None;
        for (count, index) in indexes.iter().copied().enumerate() {
            let area = self.areas[&index].clone();
            if area.is_default {
                if let Some(first) = default {
                    let (own, other) = self.select_reported(index, first);
                    let text = format!(
                        "{} is the default already, {}",
                        self.symbols[other].name,
                        self.locate_section(other)
                    );
                    let place = self.symbols[own].place;
                    self.report(place, MessageKind::WrongSection, text);
                } else {
                    default = Some(index);
                }
            }
            for other in indexes[..count].iter().copied() {
                let Some((start, end)) =
                    find_common_part(&self.areas[&other], &area)
                else {
                    continue;
                };
                let (own, other) = self.select_reported(index, other);
                let text = format!(
                    "{} needs the same memory as {}, 0x{start:04X} to \
                     0x{end:04X}; {} is {}",
                    self.symbols[own].name,
                    self.symbols[other].name,
                    self.symbols[other].name,
                    self.locate_section(other)
                );
                let place = self.symbols[own].place;
                self.report(place, MessageKind::WrongSection, text);
            }
        }
        self.default_section = default;
    }

    /// Select which of two sections gets a message about both, and go to its
    /// file. It is not the one of a library, which is right for others.
    ///
    /// # Arguments
    /// * `index` - The symbol of one section.
    /// * `other` - That of the other one, which comes first on the list.
    ///
    /// # Returns
    /// The symbol for the message, and that of the other one.
    fn select_reported(
        &mut self,
        index: usize,
        other: usize,
    ) -> (usize, usize) {
        let is_swapped = self.is_in_library(index);
        let (own, other) = if is_swapped && !self.is_in_library(other) {
            (other, index)
        } else {
            (index, other)
        };
        self.enter_symbol_file(own);
        (own, other)
    }

    /// Check whether a symbol is declared in a library.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    ///
    /// # Returns
    /// True if it is.
    fn is_in_library(&self, index: usize) -> bool {
        self.program.sources[self.symbols[index].source].is_library
    }

    /// Describe where a section is declared, and how to change it if it is in
    /// a library.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    ///
    /// # Returns
    /// Words such as `declared in line 5`.
    fn locate_section(&self, index: usize) -> String {
        let text = format!("declared {}", self.locate_symbol(index));
        if !self.is_in_library(index) {
            return text;
        }
        let name = self.symbols[index].name;
        format!("{text}; override section {name} {{ ... }} can change it")
    }

    /// Find a section by its name.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is used.
    ///
    /// # Returns
    /// Its symbol. Nothing if there is none, which is reported.
    fn find_section(&mut self, name: &str, place: Place) -> Option<usize> {
        let found = self.sections.get(name).copied();
        if found.is_none() {
            let text = format!("there is no section {name}");
            self.report(place, MessageKind::UnknownName, text);
        }
        found
    }

    /// Find the place of a function or a global variable.
    ///
    /// # Arguments
    /// * `index` - The symbol, in the current file.
    ///
    /// # Returns
    /// Its place, or nothing if it needs none or nobody says where.
    fn find_placement(&mut self, index: usize) -> Option<Placement> {
        let symbol = self.symbols[index];
        let base = self.find_base_section();
        let mut place = symbol.place;
        let mut overridden = None;
        if let Some((source, found)) = self.overridden_places.get(&index) {
            self.position.source = *source;
            place = found.place;
            overridden = Some(&found.attributes[..]);
        }
        match symbol.kind {
            SymbolKind::Function(function) => {
                let contents = Contents {
                    name: symbol.name,
                    place,
                    attributes: overridden.unwrap_or(&function.attributes),
                    is_changed: false,
                    has_bytes: true,
                };
                let is_external = function.body.is_none();
                self.place_contents(&contents, base, is_external)
            }
            SymbolKind::Variable(variables, variable) => {
                let known = self.find_type(index);
                let is_external = variables.storage == Storage::External;
                self.place_variable(
                    variable,
                    place,
                    overridden.unwrap_or(&variables.attributes),
                    known.as_ref(),
                    base,
                    is_external,
                )
            }
            _ => None,
        }
    }

    /// Find where all goes in the current file that has no attribute.
    ///
    /// # Returns
    /// The section behind `use section`, or the default.
    fn find_base_section(&self) -> Option<usize> {
        self.find_file_section(self.position.source)
    }

    /// Find where all goes in a file that has no attribute.
    ///
    /// # Arguments
    /// * `source` - The place of the file in the program.
    ///
    /// # Returns
    /// The section behind `use section`, or the default.
    fn find_file_section(&self, source: usize) -> Option<usize> {
        let file = &self.program.sources[source].file;
        match &file.section {
            Some(used) => self.sections.get(&*used.name).copied(),
            None => self.default_section,
        }
    }

    /// Name the section of a placement, for the next stage.
    ///
    /// # Arguments
    /// * `placement` - The placement.
    ///
    /// # Returns
    /// The same without a symbol, which only the checker knows.
    pub(super) fn name_placement(
        &self,
        placement: Placement,
    ) -> intermediate::Placement {
        match placement {
            Placement::Address(address) => {
                intermediate::Placement::Address(address)
            }
            Placement::Section(section) => {
                let name = self.symbols[section].name.to_string();
                intermediate::Placement::Section(name)
            }
        }
    }

    /// Locate a function or a global variable.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    ///
    /// # Returns
    /// Where it is.
    pub(super) fn locate_contents(
        &self,
        index: usize,
    ) -> intermediate::Location {
        let symbol = &self.symbols[index];
        let placement = self.placements.get(&index).copied();
        intermediate::Location {
            placement: placement.map(|found| self.name_placement(found)),
            source: symbol.source,
            place: symbol.place,
        }
    }

    /// Find where the constants without a name go that something needs, such
    /// as its strings.
    ///
    /// # Arguments
    /// * `index` - The symbol of a function or a global variable.
    ///
    /// # Returns
    /// The section of the function, since both belong together. A variable may
    /// be where nothing can be stored, so for it, this is the section for the
    /// functions of its file. Nothing if nobody says where.
    pub(super) fn place_constants(
        &self,
        index: usize,
    ) -> Option<intermediate::Placement> {
        let symbol = &self.symbols[index];
        let own = match self.placements.get(&index) {
            Some(Placement::Section(section)) => Some(*section),
            _ => None,
        };
        let base = self.find_file_section(symbol.source);
        let section = match symbol.kind {
            SymbolKind::Function(_) => own.or(base),
            _ => base.or(own),
        };
        section.map(|found| self.name_placement(Placement::Section(found)))
    }

    /// List all sections.
    ///
    /// # Returns
    /// The sections, file by file in the order of the source.
    pub(crate) fn list_sections(&self) -> Vec<intermediate::Section> {
        let areas = self.areas.iter().filter_map(|(index, area)| {
            Some(intermediate::Section {
                name: self.symbols[*index].name.to_string(),
                start: area.start?,
                size: area.size?,
                is_unloaded: area.is_unloaded,
                file: area.file.clone(),
            })
        });
        areas.collect()
    }

    /// Find the place of a `static` variable. It goes with its function.
    ///
    /// # Arguments
    /// * `variable` - Its name and value.
    /// * `attributes` - Its attributes.
    /// * `known` - Its type, or nothing after a mistake.
    ///
    /// # Returns
    /// Its place, or nothing if nobody says where.
    pub(super) fn place_static_variable(
        &mut self,
        variable: &NamedValue,
        attributes: &[Attribute],
        known: Option<&KnownType>,
    ) -> Option<Placement> {
        let function = self.position.symbol;
        let base = match function.and_then(|index| self.placements.get(&index))
        {
            Some(Placement::Section(section)) => Some(*section),
            _ => self.find_base_section(),
        };
        let place = variable.place;
        self.place_variable(variable, place, attributes, known, base, false)
    }

    /// Find the place of a variable.
    ///
    /// # Arguments
    /// * `variable` - Its name and value.
    /// * `place` - Where mistakes are reported, in the current file.
    /// * `attributes` - Its attributes.
    /// * `known` - Its type, or nothing after a mistake.
    /// * `base` - Where all goes that has no attribute.
    /// * `is_external` - Whether it exists already.
    ///
    /// # Returns
    /// Its place, or nothing if it needs none or nobody says where.
    fn place_variable(
        &mut self,
        variable: &NamedValue,
        place: Place,
        attributes: &[Attribute],
        known: Option<&KnownType>,
        base: Option<usize>,
        is_external: bool,
    ) -> Option<Placement> {
        let known = known?;
        if is_constant_number(known) && !is_external {
            // Only a number, it is written into the instructions.
            return None;
        }
        let is_changed = !known.is_read_only();
        let mut base = base;
        if is_changed && let Some(area) = base.and_then(|b| self.areas.get(&b))
        {
            base = area.variables.or(base);
        }
        let contents = Contents {
            name: &variable.name,
            place,
            attributes,
            is_changed,
            has_bytes: variable.value.is_some(),
        };
        self.place_contents(&contents, base, is_external)
    }

    /// Find the place of something, and verify that it is possible there.
    ///
    /// # Arguments
    /// * `contents` - What it is.
    /// * `base` - Where it goes without an attribute.
    /// * `is_external` - Whether it exists already. Then only its address
    ///   matters.
    ///
    /// # Returns
    /// Its place, or nothing.
    fn place_contents(
        &mut self,
        contents: &Contents,
        base: Option<usize>,
        is_external: bool,
    ) -> Option<Placement> {
        if let Some(attribute) = find_attribute(contents.attributes, "at") {
            // A mistake in it was reported with the attributes.
            let value = attribute.values.first()?;
            let known = KnownType::new(KnownKind::U16);
            return self.calculate_for(value, &known).map(Placement::Address);
        }
        if is_external {
            return None;
        }
        let section = match find_attribute(contents.attributes, "section") {
            Some(attribute) => {
                let value = attribute.values.first()?;
                let ExpressionKind::Name(name) = &value.kind else {
                    return None;
                };
                self.find_section(name, value.place)?
            }
            None => base?,
        };
        let area = self.areas.get(&section)?;
        let name = contents.name;
        let section_name = self.symbols[section].name;
        let text = if contents.is_changed && area.is_read_only {
            format!(
                "{name} would be in {section_name}, which is readonly; \
                 variables = NAME in this section sends them to another one"
            )
        } else if contents.has_bytes && area.is_unloaded && !contents.is_changed
        {
            // The start value of a variable is copied by boot() (D223).
            format!(
                "{name} would be in {section_name}, which is noload, so there \
                 are no bytes for it; it needs another section"
            )
        } else {
            return Some(Placement::Section(section));
        };
        self.report(contents.place, MessageKind::WrongContents, text);
        None
    }
}

/// Find the memory that two sections both need.
///
/// # Arguments
/// * `first` - One section.
/// * `second` - The other one.
///
/// # Returns
/// The first and the last common address. Nothing if there is none, or if the
/// sections are in different files: then they are not loaded together.
fn find_common_part(first: &Area, second: &Area) -> Option<(i64, i64)> {
    if first.file != second.file {
        return None;
    }
    let start = first.start?.max(second.start?);
    let end = (first.start? + first.size?).min(second.start? + second.size?);
    (start < end).then_some((start, end - 1))
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_sections.rs"]
mod tests;
