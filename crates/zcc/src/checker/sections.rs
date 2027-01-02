//! Sections: which memory there is, and what goes where.
//!
//! ```text
//! [at(0), size(0x4000), readonly, default, variables(RAM)]
//! section ROM;
//!
//! [at(0x5C00), size(0x0100)]
//! extern section RAM;
//! ```
//!
//! First the attributes of each section are checked, then whether two sections
//! need the same memory. After that, each function and each global variable
//! gets its place. The strongest wins:
//!
//! 1. `[at(0x4000)]`: this address. Unless it is `extern`, it belongs to the
//!    section around it, and all else goes around it there. If sections with
//!    different files are at the same place, `[section(SLOW)]` says which one.
//! 2. `[section(SLOW)]` in front of it.
//! 3. `use section SLOW;` at the top of its file.
//! 4. The section that is `default`.
//!
//! A variable that is found by 3 or 4 goes on to the section in
//! `[variables(...)]`, if there is one. Constants stay with the functions.
//!
//! `[size(0x2000), !default] override section ROM;` changes single attributes
//! of a section, usually of one in a library, before anything is compared.
//!
//! An `extern` section is not stored, so only variables can be in it. They get
//! their addresses like all others. Their start values are set by `init()`, see
//! `built_in`.
//!
//! What has none of these has no place. That is only a mistake when code is
//! generated, so that a file of a library can be checked alone.

use super::attributes::{
    find_attribute, find_name, find_removed_attribute, find_text,
};
use super::names::{Symbol, SymbolKind};
use super::types::{KnownKind, KnownType};
use super::values::is_constant_number;
use super::{Checker, Position};
use crate::intermediate;
use crate::messages::{MessageKind, Place};
use crate::target::MEMORY_SIZE;
use crate::tree::{Attribute, Expression, NamedValue, Section, Storage};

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
    /// Whether it is `extern`: it only gives addresses and is not stored.
    pub is_external: bool,
    /// Where its variables go instead, as a symbol.
    variables: Option<usize>,
    /// The output file of its own.
    file: Option<String>,
}

impl Area {
    /// Forget what an attribute says.
    ///
    /// # Arguments
    /// * `name` - Its name.
    fn remove(&mut self, name: &str) {
        match name {
            "at" => self.start = None,
            "size" => self.size = None,
            "default" => self.is_default = false,
            "readonly" => self.is_read_only = false,
            "variables" => self.variables = None,
            "file" => self.file = None,
            _ => {}
        }
    }
}

/// A placement says where something is in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placement {
    /// At a fixed address outside of all sections, or of something `extern`.
    Address(i64),
    /// At a fixed address in a section, which is given by its symbol.
    Fixed(usize, i64),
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
                let area = self.check_area(section, Area::default());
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
            if self.symbols[index].is_built_in {
                continue;
            }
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

    /// Find out what the attributes of a section say.
    ///
    /// # Arguments
    /// * `section` - The section. Its attributes were compared with their
    ///   rules already, so what is not as it should be is left out here.
    /// * `area` - What is known without them. For an override, that is what
    ///   the attributes of the other section say.
    ///
    /// # Returns
    /// The same with what they say.
    pub(super) fn check_area(
        &mut self,
        section: &Section,
        mut area: Area,
    ) -> Area {
        let attributes = &section.attributes;
        for attribute in attributes.iter().filter(|found| found.is_removed) {
            area.remove(&attribute.name);
        }
        for (name, example) in [("at", "0x8000"), ("size", "0x1000")] {
            let is_missing = if section.is_override {
                find_removed_attribute(attributes, name).is_some()
            } else {
                find_attribute(attributes, name).is_none()
            };
            if is_missing {
                let text = format!(
                    "{} needs [{name}(...)], such as [{name}({example})]",
                    section.name
                );
                self.report(section.place, MessageKind::WrongAttribute, text);
            }
        }
        let find = |name| find_attribute(attributes, name);
        let find_value = |name| find(name)?.values.first();
        if let Some(value) = find_value("at") {
            area.start = self.find_size(value, 0, MEMORY_SIZE - 1);
        }
        if let Some(value) = find_value("size") {
            area.size = self.find_size(value, 1, MEMORY_SIZE);
        }
        if let Some((name, place)) = find("variables").and_then(find_name) {
            area.variables = self.find_section(name, place);
        }
        if let Some(name) = find("file").and_then(find_text) {
            area.file = Some(name);
        }
        area.is_default |= find("default").is_some();
        area.is_read_only |= find("readonly").is_some();
        area.is_external |= section.is_external;
        if area.is_external && area.file.is_some() {
            let text = format!(
                "{} is extern and not stored, so there are no bytes for a file",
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
                        self.locate_section(other, "[!default]")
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
                    self.locate_section(other, "[size(...)]")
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
    /// * `change` - The attribute that helps.
    ///
    /// # Returns
    /// Words such as `declared in line 5`.
    fn locate_section(&self, index: usize, change: &str) -> String {
        let text = format!("declared {}", self.locate_symbol(index));
        if !self.is_in_library(index) {
            return text;
        }
        let name = self.symbols[index].name;
        format!("{text}; {change} override section {name}; can change it")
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
            let own = self.list_own_attributes(index);
            let (chosen, is_kept) = select_places(own, &found.attributes);
            // What stays is in the file of the symbol, with its mistakes.
            if !is_kept {
                self.position.source = *source;
                place = found.place;
            }
            overridden = Some(chosen);
        } else if let Some(old) = self.overridden_functions.get(&index).copied()
            && !self.get_function(index).is_some_and(|f| f.is_inserted())
        {
            let own = self.list_own_attributes(old);
            let new = self.list_own_attributes(index);
            let (chosen, is_kept) = select_places(own, new);
            if is_kept {
                // What stays is in the file of the other function.
                self.position.source = self.symbols[old].source;
                if self.has_kept_wrong_address(index, old, &chosen) {
                    return None;
                }
                place = self.symbols[old].place;
            }
            overridden = Some(chosen);
        }
        let overridden = overridden.as_deref();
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

    /// Check whether a function keeps an address that is wrong for it, usually
    /// because nobody would store it there, and report it.
    ///
    /// # Arguments
    /// * `index` - The symbol of the function with `override`.
    /// * `old` - That of the other one, in the current file.
    /// * `chosen` - The attributes that say where it is.
    ///
    /// # Returns
    /// True if this is so. It usually means that it overrides a routine of the
    /// ROM.
    fn has_kept_wrong_address(
        &mut self,
        index: usize,
        old: usize,
        chosen: &[Attribute],
    ) -> bool {
        let has_block =
            self.get_function(index).is_some_and(|f| f.body.is_some());
        // The program may have no sections yet.
        if !has_block || self.areas.is_empty() {
            return false;
        }
        let Some(value) = find_attribute(chosen, "at")
            .and_then(|attribute| attribute.values.first())
        else {
            return false;
        };
        let known = KnownType::new(KnownKind::U16);
        // A mistake in it is reported now, and only once.
        let Some(address) = self.calculate_for(value, &known) else {
            return true;
        };
        if self.find_section_around(address, None, None) != Ok(None) {
            return false;
        }
        self.enter_symbol_file(index);
        let Symbol { name, place, .. } = self.symbols[index];
        let text = format!(
            "{name} keeps the address 0x{address:04X} of the one that it \
             overrides, declared {}, and no section is there; [!at] in front \
             takes it away",
            self.locate_symbol(old)
        );
        self.report(place, MessageKind::WrongContents, text);
        true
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
            Placement::Fixed(section, address) => {
                let name = self.symbols[section].name.to_string();
                intermediate::Placement::Fixed(name, address)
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
            Some(
                Placement::Section(section) | Placement::Fixed(section, _),
            ) => Some(*section),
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
                is_external: area.is_external,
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
            Some(
                Placement::Section(section) | Placement::Fixed(section, _),
            ) => Some(*section),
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
        let mut address = None;
        if let Some(attribute) = find_attribute(contents.attributes, "at") {
            // A mistake in it was reported with the attributes.
            let value = attribute.values.first()?;
            let known = KnownType::new(KnownKind::U16);
            address = Some((self.calculate_for(value, &known)?, attribute));
        }
        if is_external {
            return address.map(|(address, _)| Placement::Address(address));
        }
        let wanted = match find_attribute(contents.attributes, "section") {
            Some(attribute) => {
                let (name, place) = find_name(attribute)?;
                Some(self.find_section(name, place)?)
            }
            None => None,
        };
        let section = match address {
            None => wanted.or(base)?,
            Some((address, attribute)) => {
                let found = self.find_section_around(address, wanted, base);
                match found {
                    Ok(Some(section)) => section,
                    // The program may have no sections yet.
                    Ok(None) => return Some(Placement::Address(address)),
                    Err(text) => {
                        let kind = MessageKind::WrongContents;
                        self.report(attribute.place, kind, text);
                        return None;
                    }
                }
            }
        };
        let area = self.areas.get(&section)?;
        let name = contents.name;
        let section_name = self.symbols[section].name;
        if contents.is_changed && area.is_external {
            let first = self.external_contents.entry(section);
            first.or_insert_with(|| name.to_string());
        }
        let text = if contents.is_changed
            && area.is_read_only
            && address.is_some()
        {
            format!(
                "{name} would be in {section_name}, which is readonly; a \
                 variable needs an address in another section"
            )
        } else if contents.is_changed && area.is_read_only {
            format!(
                "{name} would be in {section_name}, which is readonly; \
                 [variables(NAME)] at this section sends them to another one"
            )
        } else if contents.has_bytes && area.is_external && !contents.is_changed
        {
            // The start value of a variable is copied by init().
            format!(
                "{name} would be in {section_name}, which is extern and not \
                 stored, so there are no bytes for it; it needs another \
                 section"
            )
        } else {
            return Some(match address {
                Some((address, _)) => Placement::Fixed(section, address),
                None => Placement::Section(section),
            });
        };
        self.report(contents.place, MessageKind::WrongContents, text);
        None
    }

    /// Find the section to which an address belongs.
    ///
    /// # Arguments
    /// * `address` - The address.
    /// * `wanted` - The section in the source, if it says one.
    /// * `base` - Where all goes without an attribute. It is the right one of
    ///   several.
    ///
    /// # Returns
    /// The section, or nothing if none has this address.
    ///
    /// # Errors
    /// Fails if the address is not in the section that is wanted, or if
    /// several have it.
    fn find_section_around(
        &self,
        address: i64,
        wanted: Option<usize>,
        base: Option<usize>,
    ) -> Result<Option<usize>, String> {
        let get_range = |area: &Area| {
            let start = area.start?;
            Some(start..start + area.size?)
        };
        let has_address = |area: &Area| {
            get_range(area).is_some_and(|range| range.contains(&address))
        };
        if let Some(section) = wanted {
            let area = self.areas.get(&section);
            let range = area.and_then(get_range);
            // A mistake in the section is reported there.
            let Some(range) = range.filter(|r| !r.contains(&address)) else {
                return Ok(Some(section));
            };
            return Err(format!(
                "0x{address:04X} is not in {}, 0x{:04X} to 0x{:04X}",
                self.symbols[section].name,
                range.start,
                range.end - 1
            ));
        }
        let found = self.areas.iter().filter(|(_, area)| has_address(area));
        let found: Vec<_> = found.map(|(section, _)| *section).collect();
        match (base.filter(|base| found.contains(base)), &found[..]) {
            (Some(base), _) => Ok(Some(base)),
            (None, [first, second, ..]) => {
                let [first, second] =
                    [first, second].map(|index| self.symbols[*index].name);
                Err(format!(
                    "0x{address:04X} is in {first} and in {second}; \
                     [section({first})] says which one"
                ))
            }
            (None, found) => Ok(found.first().copied()),
        }
    }
}

/// Select the attributes that say where something with an `override` is.
///
/// # Arguments
/// * `own` - Those of what is overridden.
/// * `new` - Those of the override.
///
/// # Returns
/// `[at]` and `[section]`, if there are some, and whether one of `own` is left.
fn select_places(
    own: &[Attribute],
    new: &[Attribute],
) -> (Vec<Attribute>, bool) {
    let find = |name| find_attribute(new, name);
    let keep = |name| {
        let removed = find_removed_attribute(new, name);
        find_attribute(own, name).filter(|_| removed.is_none())
    };
    // A new address can be in any section. An old one is stronger.
    let (chosen, is_kept) = match (find("at"), keep("at"), find("section")) {
        (Some(address), _, section) => (vec![Some(address), section], false),
        (None, Some(address), _) => {
            (vec![Some(address), keep("section")], true)
        }
        (None, None, Some(section)) => (vec![Some(section)], false),
        (None, None, None) => {
            let section = keep("section");
            (vec![section], section.is_some())
        }
    };
    (chosen.into_iter().flatten().cloned().collect(), is_kept)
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
