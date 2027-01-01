//! The second pass: from placed lines to the finished program.

use std::collections::{BTreeMap, BTreeSet};

use super::choices::Choices;
use super::{Assembler, Content, PlacedLine, build_message};
use crate::expression::Expression;
use crate::messages::{MessageKind, Problem};
use crate::names::{NameTable, ScopedNames};
use crate::part::{Part, ValueKind};
use crate::program::{
    Area, DebugFact, DebugVariable, Image, Program, ProgramLine, ProgramPart,
    SourceMessage, Symbol,
};
use crate::target::{MEMORY_SIZE, measure_time};

/// An attempt is the result of both passes.
pub enum Attempt {
    /// All choices were right. This is the program, or all its errors.
    Complete(Result<Program, Vec<SourceMessage>>),
    /// Some choices were wrong. These are better.
    Repeat(Choices),
}

/// The second pass.
impl Assembler<'_> {
    /// Fill in all values.
    ///
    /// # Returns
    /// The program or the errors of both passes, unless another attempt is
    /// needed.
    pub(super) fn finish(mut self) -> Attempt {
        self.place_remaining_texts();
        for section in &self.sections {
            if !section.name.is_empty() {
                let size = section.end - section.start;
                self.names.set_size(&section.name, size);
            }
            if let Some((path, line)) = &section.overflow {
                self.errors.push(build_message(
                    path,
                    *line,
                    None,
                    section.describe_overflow(),
                ));
            }
        }
        let mut lines = Vec::new();
        for placed in &self.lines {
            match placed.fill_values(&self.names) {
                Ok(line) => lines.push(line),
                Err(problem) => {
                    self.errors.push(placed.build_message(problem));
                }
            }
        }
        self.check_overlaps();
        self.check_exports();
        if let Some(choices) = self.correct_choices() {
            return Attempt::Repeat(choices);
        }
        if !self.errors.is_empty() {
            // Repeated lines can have the same error many times.
            self.errors.sort();
            self.errors.dedup();
            return Attempt::Complete(Err(self.errors));
        }
        self.check_text_places();
        self.warnings.sort();
        self.warnings.dedup();

        let mut parts = Vec::new();
        for section in &self.sections {
            if let Some(file) = &section.file
                && !parts.iter().any(|part: &ProgramPart| part.file == *file)
                && let Some(image) = self.build_image(Some(file), &lines)
            {
                let file = file.clone();
                parts.push(ProgramPart { file, image });
            }
        }
        Attempt::Complete(Ok(Program {
            image: self.build_image(None, &lines),
            parts,
            names: self.build_symbols(),
            areas: self.build_areas(),
            lines,
            files: self.files,
            left_out: self.names.list_left_out(),
            warnings: self.warnings,
        }))
    }

    /// Check that no two lines need the same memory.
    ///
    /// # Details
    /// Sections with different files are not in memory at the same time, so
    /// each file is checked for itself. If two pieces overlap, only the first
    /// line is reported.
    fn check_overlaps(&mut self) {
        let mut known = BTreeSet::new();
        // For each file, the index of the line that uses each address.
        let mut owners: BTreeMap<Option<&String>, Vec<Option<usize>>> =
            BTreeMap::new();
        for (index, placed) in self.lines.iter().enumerate() {
            let size = placed.content.get_size();
            let file = self.sections[placed.section].file.as_ref();
            let owners = owners
                .entry(file)
                .or_insert_with(|| vec![None; MEMORY_SIZE as usize]);
            let start = (placed.address as usize).min(owners.len());
            let end = (start + size).min(owners.len());
            let owner = owners[start..end].iter().find_map(|owner| *owner);
            owners[start..end].fill(Some(index));
            if let Some(owner) = owner {
                let owner = &self.lines[owner];
                let pieces = owner.piece.zip(placed.piece);
                if pieces.is_some_and(|pair| !known.insert(pair)) {
                    continue;
                }
                let problem = MessageKind::RepeatedAddress.describe(format!(
                    "this needs the same memory as {}:{}",
                    owner.path.display(),
                    owner.number
                ));
                self.errors.push(placed.build_message(problem));
            }
        }
    }

    /// Check that all exported names exist and can be exported.
    fn check_exports(&mut self) {
        for (name, path, line) in &self.exports {
            let problem = match self.names.find_entry(name) {
                None => self.names.describe_missing_name(name),
                Some(entry) if entry.value.is_none() => {
                    MessageKind::NameWithoutValue.describe(format!(
                        "{name} has no value, so it cannot be exported"
                    ))
                }
                Some(_) => continue,
            };
            self.errors.push(build_message(path, *line, None, problem));
        }
    }

    /// Warn if code uses a text that is in the file of another section.
    ///
    /// # Details
    /// Equal texts are stored only once, but such a file is not always in
    /// memory.
    fn check_text_places(&mut self) {
        for placed in &self.lines {
            let Content::Code(instructions) = &placed.content else {
                continue;
            };
            for part in instructions.iter().flatten() {
                let Part::Value(_, Expression::Text(_, bytes)) = part else {
                    continue;
                };
                let Some(index) = self.texts.find_section(bytes) else {
                    continue;
                };
                let section = &self.sections[index];
                let own_file = &self.sections[placed.section].file;
                if section.file.is_some() && section.file != *own_file {
                    let problem = MessageKind::TextInOtherFile.describe(format!(
                        "this text is stored in section {}, which has a file \
                         of its own and may not be loaded; the statement \
                         strings puts all texts into another section",
                        section.name
                    ));
                    self.warnings.push(placed.build_message(problem));
                }
            }
        }
    }

    /// Collect the bytes that go to the same file.
    ///
    /// # Arguments
    /// * `file` - Name of the file, or nothing for the main one.
    /// * `lines` - All lines with their bytes.
    ///
    /// # Returns
    /// The bytes with 0 in the gaps, or nothing if there are none.
    ///
    /// # Details
    /// A section with a name is stored from its start, even if its first
    /// bytes are further behind.
    fn build_image(
        &self,
        file: Option<&String>,
        lines: &[ProgramLine],
    ) -> Option<Image> {
        let mut start = usize::MAX;
        let mut end = 0;
        let mut used = Vec::new();
        for (placed, line) in self.lines.iter().zip(lines) {
            let section = &self.sections[placed.section];
            if section.file.as_ref() != file || line.bytes.is_empty() {
                continue;
            }
            let address = placed.address as usize;
            let first = if section.name.is_empty() {
                address
            } else {
                section.start as usize
            };
            start = start.min(first);
            end = end.max(address + line.bytes.len());
            used.push((address, &line.bytes));
        }
        if used.is_empty() {
            return None;
        }
        let mut bytes = vec![0; end - start];
        for (address, contents) in used {
            let offset = address - start;
            bytes[offset..offset + contents.len()].copy_from_slice(contents);
        }
        Some(Image {
            start: start as u16,
            bytes,
        })
    }

    /// Collect all names that have a value.
    ///
    /// # Returns
    /// The names with their meaning.
    fn build_symbols(&self) -> BTreeMap<String, Symbol> {
        let mut symbols = BTreeMap::new();
        for (name, entry) in self.names.get_entries() {
            if entry.value.is_none() {
                continue;
            }
            // Constants that nobody uses may have a wrong value.
            let Ok(value) = self.names.find_full_name(name) else {
                continue;
            };
            let symbol = Symbol {
                kind: entry.kind,
                value,
                size: self.names.get_size(name),
                interface: entry.interface.clone(),
                is_exported: self.exports.iter().any(|(e, ..)| e == name),
            };
            symbols.insert(name.clone(), symbol);
        }
        symbols
    }

    /// Collect the memory that each section uses.
    ///
    /// # Returns
    /// The areas in the order of the source, without empty ones.
    fn build_areas(&self) -> Vec<Area> {
        let mut areas = Vec::new();
        for (index, section) in self.sections.iter().enumerate() {
            let used = || {
                self.lines.iter().filter(move |line| {
                    line.section == index && line.content.get_size() > 0
                })
            };
            let size = used().map(|line| line.content.get_size()).sum();
            let start = used().map(|line| line.address).min();
            if let Some(start) = start {
                areas.push(Area {
                    name: section.name.clone(),
                    start,
                    end: section.end,
                    limit: section.limit,
                    size,
                });
            }
        }
        areas
    }
}

impl PlacedLine {
    /// Build a message about this line.
    ///
    /// # Arguments
    /// * `problem` - What is wrong.
    ///
    /// # Returns
    /// The message.
    fn build_message(&self, problem: Problem) -> SourceMessage {
        let macro_use = self.macro_use.as_ref();
        build_message(&self.path, self.number, macro_use, problem)
    }

    /// Fill in the values of all names.
    ///
    /// # Arguments
    /// * `table` - All names.
    ///
    /// # Returns
    /// The finished line.
    ///
    /// # Errors
    /// Fails if a name is not defined, a value does not fit or an assertion
    /// is wrong.
    fn fill_values(&self, table: &NameTable) -> Result<ProgramLine, Problem> {
        let names = ScopedNames {
            table,
            scope: &self.scope,
        };
        let mut line = ProgramLine {
            path: self.path.clone(),
            number: self.number,
            text: self.text.clone(),
            address: None,
            bytes: Vec::new(),
            time: None,
            value: None,
            is_inserted: self.is_inserted,
            macro_use: self.macro_use.clone(),
            origin: self.origin.clone(),
            debug_fact: None,
        };
        match &self.content {
            Content::Empty | Content::Reserved(_) => {}
            Content::Code(instructions) => {
                for parts in instructions {
                    let bytes = self.encode_parts(parts, &names)?;
                    let time = measure_time(&bytes);
                    line.time = Some(line.time.map_or(time, |sum| sum + time));
                    line.bytes.extend(bytes);
                }
            }
            Content::Data(parts) => {
                line.bytes = self.encode_parts(parts, &names)?;
            }
            Content::Space(size, value) => {
                let value = value.calculate(&names, self.address)?;
                let byte = ValueKind::Byte.encode_value(value, self.address)?;
                line.bytes = byte.repeat(*size);
            }
            Content::Constant(name) => {
                line.value = Some(table.find_full_name(name)?);
            }
            Content::Binary(bytes) => line.bytes.clone_from(bytes),
            Content::DebugType(number, text) => {
                let fact = DebugFact::Type(*number, text.clone());
                line.debug_fact = Some(fact);
            }
            Content::DebugVariable(name, kind, home, value, routine) => {
                let value = value.calculate(&names, self.address)?;
                line.debug_fact = Some(DebugFact::Variable(DebugVariable {
                    name: name.clone(),
                    kind: *kind,
                    home: *home,
                    value,
                    start: self.address,
                    routine: routine.clone(),
                }));
            }
            Content::Assertion(condition) => {
                if condition.calculate(&names, self.address)? == 0 {
                    let values =
                        condition.describe_comparison(&names, self.address);
                    return Err(match values {
                        Some(values) => MessageKind::FailedAssertion.describe(
                            format!("the condition is not true: {values}"),
                        ),
                        None => MessageKind::FailedAssertion
                            .describe("the condition is not true"),
                    });
                }
            }
        }
        if self.has_label || self.content.get_size() > 0 {
            line.address = Some(self.address);
        }
        Ok(line)
    }

    /// Turn the parts of an instruction or of data into bytes.
    ///
    /// # Arguments
    /// * `parts` - The parts.
    /// * `names` - Where names get their values.
    ///
    /// # Returns
    /// The bytes.
    ///
    /// # Errors
    /// Fails if a name is not defined or a value does not fit.
    fn encode_parts(
        &self,
        parts: &[Part],
        names: &ScopedNames,
    ) -> Result<Vec<u8>, Problem> {
        let mut bytes = Vec::new();
        for part in parts {
            match part {
                Part::Code(byte) => bytes.push(*byte),
                Part::Value(kind, expression) => {
                    let value = expression.calculate(names, self.address)?;
                    bytes.extend(kind.encode_value(value, self.address)?);
                }
            }
        }
        Ok(bytes)
    }
}
