//! The writer: a whole program becomes a text for the assembler `zasm`.
//!
//! The assembler does the rest: it knows how long each instruction is, gives
//! everything an address, and puts the addresses into the instructions. For
//! a program with one variable:
//!
//! ```text
//! u8 border = 2;               section PROGRAM, start = 0x8000, size = 0x100
//!
//! void main() {                proc main
//!     border = 4;                  line "/home/me/game.zc", 4
//! }                                ; border = 4
//!                                  LD A,4
//!                                  LD HL,border
//!                                  LD (HL),A
//!                                  RET
//!                              end proc
//!
//!                              border:
//!                                  byte 2
//! ```
//!
//! For each section there are first its functions and then its data. One that
//! is empty is left out, since it would only make the program longer. With
//! `line`, the debugger finds the way back to the source.
//!
//! If something in a section has a fixed address, as with `[at(0x0038)]`, all
//! that is in this section stands in a `place`. Then `zasm` fills the gaps.
//!
//! An `extern` section is not stored. Each variable in it is only a name and
//! its size, `space 2`. If the program calls `init()`, `initialization` puts
//! them in order and writes what it does.
//!
//! A `naked inline` function becomes a macro, and each call of it a use of this
//! macro. So every copy has local labels of its own, and the text stays as it
//! is:
//!
//! ```text
//! macro inline_wait            proc main
//! .next:                           LD B,5
//!     DJNZ .next                   inline_wait
//! end macro                        ...
//! ```
//!
//! # Names
//!
//! `zasm` does not allow every name that ZC has: `a` is a register there, and
//! `f.count` and `string.1` are the names of the compiler for a `static`
//! variable and a string. In these, `_` takes the place of the point, and more
//! are put behind it until nobody else has the name (D235). All names that can
//! stay are given first, so a new name never takes one of them away.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, absolute};

use zasm::is_reserved;
use zedex::text::write_escaped;

use super::generator::generate_function;
use super::initialization::Initialization;
use super::instructions::{
    Code, INSERTION_START, Line, Operand, Operation, Piece,
};
use super::verifier::{CodeMistake, verify_code};
use crate::intermediate::{
    AssemblyPart, Called, Data, DataKind, DataPart, Function, Home, Location,
    Placement, Section, SourceType, StepKind,
};
use crate::lowering::{Gap, Translation};
use crate::messages::{MessageKind, Place, Problem};
use crate::operators::prepare_functions;
use crate::target::TEXT_LINE_END;

/// How many bytes one line of data has.
const LINE_SIZE: usize = 16;
/// How many characters of a string one line has.
const STRING_SIZE: usize = 48;

/// A fault is a reason why a program cannot be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Something that the compiler cannot do yet.
    Gap(Gap),
    /// A mistake in a file, which is given by its place on the list.
    Mistake(usize, Problem),
    /// A mistake of the compiler, found by the verifier.
    Code(CodeMistake),
}

/// A writer has a program and collects what is wrong with it.
pub(super) struct Writer<'a> {
    program: &'a Translation,
    /// Its functions, as the generator can use them.
    functions: &'a [Result<Function, Fault>],
    /// The code of the functions that can be generated.
    codes: Vec<(&'a Function, Code)>,
    /// All data that are complete.
    data: Vec<&'a Data>,
    /// The name in the text for each function and all data.
    pub(super) names: BTreeMap<&'a str, String>,
    /// The same for sections.
    pub(super) sections: BTreeMap<&'a str, String>,
    /// What `init()` does, if the program calls it.
    initialization: Option<Initialization<'a>>,
    faults: Vec<Fault>,
    /// Whether the debugger is told about variables.
    has_variables: bool,
}

/// Write a program as a text for the assembler.
///
/// # Arguments
/// * `program` - The program.
/// * `has_variables` - Whether the text tells the debugger about types and
///   variables. The instructions are the same without.
///
/// # Returns
/// The text.
///
/// # Errors
/// Fails with all that is missing.
pub fn write_program(
    program: &Translation,
    has_variables: bool,
) -> Result<String, Vec<Fault>> {
    let functions = prepare_functions(program);
    let mut writer = Writer {
        program,
        functions: &functions,
        codes: vec![],
        data: vec![],
        names: BTreeMap::new(),
        sections: BTreeMap::new(),
        initialization: None,
        faults: vec![],
        has_variables,
    };
    writer.generate_code();
    writer.name_contents();
    writer.verify_placements();
    writer.verify_addresses();
    let externals = writer.write_externals();
    writer.initialization =
        Initialization::find(&program.sections, &writer.codes, &writer.data);
    if !writer.faults.is_empty() {
        return Err(writer.faults);
    }
    let path = program.paths.first();
    let path = path.map_or(String::new(), |path| path.display().to_string());
    let mut text = format!("; Written by zcc from {path}\n");
    if !externals.is_empty() {
        text += &format!("\n{externals}");
    }
    text += &writer.write_macros();
    for section in &program.sections {
        text += &writer.write_section(section);
    }
    if has_variables {
        text += &writer.write_facts(&externals);
    }
    Ok(text)
}

impl<'a> Writer<'a> {
    /// Generate the code of all functions. Gaps become faults.
    fn generate_code(&mut self) {
        for data in &self.program.data {
            match data {
                Ok(data) => self.data.push(data),
                Err(gap) => self.faults.push(Fault::Gap(gap.clone())),
            }
        }
        for function in self.functions {
            let function = match function {
                Ok(function) => function,
                Err(fault) => {
                    self.faults.push(fault.clone());
                    continue;
                }
            };
            match generate_function(function) {
                Ok(code) => {
                    let verified = verify_code(function, &code);
                    self.faults.extend(verified.err().map(Fault::Code));
                    self.codes.push((function, code));
                }
                Err(gap) => self.faults.push(Fault::Gap(gap)),
            }
        }
    }

    /// Give everything its name in the text.
    fn name_contents(&mut self) {
        let externals = self.program.external_functions.iter();
        let functions = self.codes.iter().map(|(function, _)| function);
        let functions = functions.filter(|function| !function.is_inserted());
        let names = functions.map(|function| &*function.name);
        let names = names.chain(self.data.iter().map(|data| &*data.name));
        let names = names.chain(externals.map(|external| &*external.name));
        let sections = self.program.sections.iter();
        let sections = sections.map(|section| &*section.name);
        // In ZC, a section can have the name of a variable.
        let wanted: Vec<_> = names
            .map(|name| (name, false))
            .chain(sections.map(|name| (name, true)))
            .collect();
        let mut used = BTreeSet::new();
        for can_stay in [true, false] {
            for (name, is_section) in &wanted {
                let known = if *is_section {
                    &mut self.sections
                } else {
                    &mut self.names
                };
                let is_possible =
                    is_possible_name(name) && !used.contains(*name);
                if known.contains_key(name) || (can_stay && !is_possible) {
                    continue;
                }
                let mut new = name.replace('.', "_");
                while !is_possible_name(&new) || used.contains(&new) {
                    new.push('_');
                }
                used.insert(new.clone());
                known.insert(name, new);
            }
        }
    }

    /// Verify that everything of the program has a section.
    fn verify_placements(&mut self) {
        let functions = self.codes.iter();
        let functions =
            functions.filter(|(function, _)| !function.is_inserted());
        let mut contents: Vec<(&str, &Location, Option<&Data>)> = functions
            .map(|(function, _)| (&*function.name, &function.location, None))
            .collect();
        let data = self.data.iter().copied();
        let data = data.filter(|data| data.kind != DataKind::External);
        contents
            .extend(data.map(|data| (&*data.name, &data.location, Some(data))));
        for (name, location, data) in contents {
            let section = match &location.placement {
                Some(
                    Placement::Section(section) | Placement::Fixed(section, _),
                ) => section,
                Some(Placement::Address(address)) => {
                    let text = format!(
                        "0x{address:04X} is in no section, so nobody would \
                         store {}; if it is there already, it needs extern",
                        describe_name(name)
                    );
                    self.add_mistake(location, text);
                    continue;
                }
                None => {
                    let text = format!(
                        "there is no section for {}; one with default takes \
                         all that says nothing else, as [at(0x8000), \
                         size(0x7F58), default] section PROGRAM;",
                        describe_name(name)
                    );
                    self.add_mistake(location, text);
                    continue;
                }
            };
            if !self.is_external_section(section) {
                continue;
            }
            if data.is_none_or(|data| data.kind != DataKind::Variable) {
                let text = format!(
                    "{} would be in {section}, which is extern and not \
                     stored; it needs another section",
                    describe_name(name)
                );
                self.add_mistake(location, text);
            }
        }
    }

    /// Check whether a section is `extern`.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// True if nothing in it is stored.
    fn is_external_section(&self, name: &str) -> bool {
        let mut sections = self.program.sections.iter();
        sections.any(|section| section.name == name && section.is_external)
    }

    /// Verify that the compiler itself needs no address of a `naked inline`
    /// function, as for a callback. That of the program is verified before.
    fn verify_addresses(&mut self) {
        let mut wrong = vec![];
        for (function, _) in &self.codes {
            if !function.is_inserted() {
                continue;
            }
            let name = &*function.name;
            let mut callers = self.codes.iter();
            let parts = self.data.iter().filter_map(|data| data.parts.as_ref());
            if callers.any(|(caller, _)| list_called(caller).any(|n| n == name))
                || parts.flatten().any(|part| part.has_name(name))
            {
                let text = format!(
                    "zcc writes code that needs the address of {name}, so \
                     this function cannot be inline"
                );
                let Location { source, place, .. } = function.location;
                let kind = MessageKind::InlineAddress;
                let problem = Problem::new(place, kind, text);
                wrong.push(Fault::Mistake(source, problem));
            }
        }
        self.faults.extend(wrong);
    }

    /// Add something that has no place in memory.
    ///
    /// # Arguments
    /// * `location` - Where it is in the source.
    /// * `text` - What is wrong.
    fn add_mistake(&mut self, location: &Location, text: String) {
        let kind = MessageKind::MissingPlace;
        let problem = Problem::new(location.place, kind, text);
        self.faults.push(Fault::Mistake(location.source, problem));
    }

    /// Write the addresses of all that is not a part of the program.
    ///
    /// # Returns
    /// One line for each external function or variable that the program uses.
    fn write_externals(&mut self) -> String {
        let functions = self.codes.iter();
        let items = functions.flat_map(|(function, _)| &function.items);
        let items = items.filter(|item| !item.is_local);
        let mut used: BTreeSet<&str> = items.map(|item| &*item.name).collect();
        let functions = self.codes.iter();
        used.extend(functions.flat_map(|(function, _)| list_called(function)));
        let parts = self.data.iter().filter_map(|data| data.parts.as_ref());
        used.extend(parts.flatten().flat_map(|part| match part {
            DataPart::Address(name, _) | DataPart::Callback(name) => {
                vec![&**name]
            }
            DataPart::Jump(function, name, _) => vec![&**function, name],
            _ => vec![],
        }));
        let data = self.data.iter();
        let data = data.filter(|data| data.kind == DataKind::External);
        let data = data.map(|data| (&*data.name, &data.location));
        let functions = self.program.external_functions.iter();
        let functions = functions.map(|f| (&*f.name, &f.location));
        let externals: Vec<_> = data
            .chain(functions)
            .filter(|(name, _)| used.contains(name))
            .collect();
        let mut text = String::new();
        for (name, location) in externals {
            if let Some(address) = location.get_address() {
                let name = &self.names[name];
                text += &format!("extern {name} = 0x{address:04X}\n");
            } else {
                let message = format!(
                    "the program uses {name}, but nobody knows where it is; \
                     extern needs its address, as [at(0x5C00)]"
                );
                self.add_mistake(location, message);
            }
        }
        text
    }

    /// Write a section with all that is in it.
    ///
    /// # Arguments
    /// * `section` - The section.
    ///
    /// # Returns
    /// Several lines that begin with an empty one. Nothing if the section is
    /// empty.
    fn write_section(&self, section: &Section) -> String {
        let is_inside =
            |location: &Location| location.get_section() == Some(&section.name);
        let functions = self.codes.iter();
        let functions = functions.filter(|(function, _)| {
            is_inside(&function.location) && !function.is_inserted()
        });
        let functions = functions.map(|(function, code)| {
            (&function.location, self.write_code(function, code))
        });
        let data = self.data.iter();
        let data = data.filter(|data| is_inside(&data.location));
        let data = data.map(|data| {
            let text = match section.is_external {
                true => self.write_space(data),
                false => self.write_data(data),
            };
            (&data.location, text)
        });
        let mut contents: Vec<_> = functions.chain(data).collect();
        if let Some(initialization) = &self.initialization {
            if section.is_external {
                // The same variables, in the order in which they are set.
                let blocks = initialization.list_blocks(&section.name);
                let blocks = blocks.map(|block| {
                    let texts = block.data.iter().map(|d| self.write_space(d));
                    (&block.data[0].location, texts.collect())
                });
                contents = blocks.collect();
            } else if is_inside(&initialization.location) {
                contents.extend(self.write_start_values(initialization));
            }
        }
        let has_fixed = contents
            .iter()
            .any(|(location, _)| location.get_address().is_some());
        let contents =
            contents
                .into_iter()
                .map(|(location, text)| match has_fixed {
                    true => self.write_piece(location, &text),
                    false => text,
                });
        let contents: String = contents.collect();
        if contents.is_empty() {
            return contents;
        }
        let name = &self.sections[&*section.name];
        let (start, size) = (section.start, section.size);
        let mut text = format!(
            "\nsection {name}, start = 0x{start:04X}, size = 0x{size:X}"
        );
        if section.is_external {
            text += ", extern";
        }
        if let Some(file) = &section.file {
            text += &format!(", file = {}", write_path(file));
        }
        text + "\n" + &contents
    }

    /// Write something that gets a place of its own in its section.
    ///
    /// # Arguments
    /// * `location` - Where it is, in memory and in the source.
    /// * `text` - Its text.
    ///
    /// # Returns
    /// The same with lines around it. With `line`, messages find the source of
    /// data, too.
    fn write_piece(&self, location: &Location, text: &str) -> String {
        let address = location.get_address();
        let address = address.map(|address| format!(" 0x{address:04X}"));
        let mut line = String::new();
        // A function has lines of its own.
        if !text.contains("    line ") {
            let path = &self.program.paths[location.source];
            let path = write_path(&find_whole_path(path));
            line = format!("    line {path}, {}\n", location.place.line);
        }
        format!(
            "\n{line}place{}{text}end place\n",
            address.unwrap_or_default()
        )
    }

    /// Write the `naked inline` functions that the program uses.
    ///
    /// # Returns
    /// A macro for each. `zasm` needs them in front of their uses.
    fn write_macros(&self) -> String {
        let lines = self.codes.iter().flat_map(|(_, code)| &code.lines);
        let used = lines.filter_map(|line| match line {
            Line::Insertion(name) => Some(&**name),
            _ => None,
        });
        let used: BTreeSet<&str> = used.collect();
        let codes = self.codes.iter();
        let codes = codes.filter(|(f, _)| used.contains(&*f.name));
        let codes = codes.map(|(f, code)| self.write_code(f, code));
        let mut text: String = codes.collect();
        if let Some(initialization) = &self.initialization {
            text += &self.write_initialization(initialization);
        }
        text
    }

    /// Write a function.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `code` - Its instructions.
    ///
    /// # Returns
    /// Several lines that begin with an empty one.
    fn write_code(&self, function: &Function, code: &Code) -> String {
        let path = &self.program.paths[function.location.source];
        let path = write_path(&find_whole_path(path));
        // zasm leaves this out if nobody uses it.
        let is_library =
            self.program.libraries.contains(&function.location.source);
        let (start, end) = match (function.is_inserted(), is_library) {
            (true, _) => ("macro", "macro"),
            (false, true) => ("optional proc", "proc"),
            (false, false) => ("proc", "proc"),
        };
        let name = match function.is_inserted() {
            true => format!("{INSERTION_START}{}", function.name),
            false => self.names[&*function.name].clone(),
        };
        let mut text = format!("\n{start} {name}\n");
        let mut current = None;
        let go_to_line = |current: &mut Option<usize>, line: usize| {
            // The same line is not repeated.
            if current.replace(line) == Some(line) {
                return String::new();
            }
            format!("    line {path}, {line}\n")
        };
        text += &go_to_line(&mut current, function.location.place.line);
        // The homes that the debugger knows at the moment, by the names.
        let mut homes = BTreeMap::new();
        for line in &code.lines {
            let mut line = line.clone();
            match &mut line {
                // These were for the verifier.
                Line::Claim(_) => continue,
                Line::Assembly(pieces, number) => {
                    text += &go_to_line(&mut current, *number);
                    for piece in pieces {
                        if let Piece::Address(name) = piece {
                            *name = self.names[&**name].clone();
                        }
                    }
                }
                Line::Note(_, Some(place)) => {
                    text += &go_to_line(&mut current, place.line);
                    let new = self.find_homes(function, code, *place);
                    text += &change_homes(&mut homes, new);
                }
                Line::Instruction(instruction) => {
                    if instruction.operation == Operation::Return {
                        // IX has the frame of the caller again.
                        text += &change_homes(&mut homes, BTreeMap::new());
                    }
                    for operand in &mut instruction.operands {
                        if let Operand::Address(name, _) = operand {
                            *name = self.names[&**name].clone();
                        }
                    }
                }
                _ => {}
            }
            text += &format!("{line}\n");
            if let Line::Insertion(_) = line {
                // The macro has lines of its own.
                let line = current.take().unwrap_or_default();
                text += &go_to_line(&mut current, line);
            }
        }
        text + &format!("end {end}\n")
    }

    /// Find where the variables are that a statement knows.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `code` - Its instructions.
    /// * `place` - Where the statement is.
    ///
    /// # Returns
    /// The number of the type and the place for each name. Of two variables
    /// with the same name, the inner one is known.
    fn find_homes(
        &self,
        function: &'a Function,
        code: &Code,
        place: Place,
    ) -> BTreeMap<&'a str, String> {
        let mut homes = BTreeMap::new();
        if !self.has_variables {
            return homes;
        }
        // An inner variable is always behind the outer one.
        for local in &function.locals {
            if local.scope.is_some_and(|scope| !scope.has_place(place)) {
                continue;
            }
            let home = match &local.home {
                Home::Variable(variable) => {
                    format!("frame, {}", code.frame.variables[*variable])
                }
                Home::Address(variable) => {
                    format!("reference, {}", code.frame.variables[*variable])
                }
                Home::Item(item) => match code.frame.items[*item] {
                    Some(distance) => format!("frame, {distance}"),
                    None => continue,
                },
                Home::Data(name) => {
                    format!("address, {}", self.names[&**name])
                }
            };
            homes.insert(&*local.name, format!("{}, {home}", local.kind));
        }
        homes
    }

    /// Write what the debugger has to know about the whole program.
    ///
    /// # Arguments
    /// * `externals` - The text with what is used from outside. All other
    ///   external variables are left out.
    ///
    /// # Returns
    /// Several lines that begin with an empty one: the types, and the
    /// variables outside of functions.
    fn write_facts(&self, externals: &str) -> String {
        let mut text = "\n; For the debugger\n".to_string();
        for (number, kind) in self.program.types.iter().enumerate() {
            let description = describe_type(kind);
            text += &format!("debug_type {number}, \"{description}\"\n");
        }
        for variable in &self.program.variables {
            let name = &variable.name;
            let new = &self.names[&**name];
            let mut data = self.data.iter();
            let is_external = data.any(|data| {
                data.name == *name && data.kind == DataKind::External
            });
            let start = format!("extern {new} = ");
            if is_external && !externals.lines().any(|l| l.starts_with(&start))
            {
                continue;
            }
            let kind = variable.kind;
            text +=
                &format!("debug_variable \"{name}\", {kind}, address, {new}\n");
        }
        text
    }

    /// Write a variable that is not stored.
    ///
    /// # Arguments
    /// * `data` - The variable.
    ///
    /// # Returns
    /// Its name and size. `zasm` takes no bytes there, not even zeros.
    fn write_space(&self, data: &Data) -> String {
        let name = &self.names[&*data.name];
        format!("\n{name}:\n    space {}\n", data.size)
    }

    /// Write data with their start value.
    ///
    /// # Arguments
    /// * `data` - The data.
    ///
    /// # Returns
    /// Several lines that begin with an empty one.
    fn write_data(&self, data: &Data) -> String {
        let name = &self.names[&*data.name];
        format!("\n{name}:\n{}", self.write_bytes(data))
    }

    /// Write the start value of data.
    ///
    /// # Arguments
    /// * `data` - The data.
    ///
    /// # Returns
    /// One or more lines, without a name.
    pub(super) fn write_bytes(&self, data: &Data) -> String {
        let mut text = String::new();
        // Without a start value, it is 0 (D222).
        let zeros = vec![DataPart::Zeros(data.size)];
        let parts = data.parts.as_ref().unwrap_or(&zeros);
        let mut values = ValueLine::default();
        for part in parts {
            match part {
                DataPart::Number(kind, number) => {
                    let size = kind.get_size() as usize;
                    values.add(&mut text, size, &number.to_string());
                }
                DataPart::Address(name, distance) => {
                    let name = self.names[&**name].clone();
                    let address = Operand::Address(name, *distance);
                    values.add(&mut text, 2, &address.to_string());
                }
                DataPart::String(bytes) => {
                    values.finish(&mut text);
                    text += &write_string(bytes);
                }
                DataPart::Callback(name) => {
                    values.finish(&mut text);
                    let name = self.names[&**name].clone();
                    text += &format!("    call {name}\n");
                }
                DataPart::Jump(function, name, distance) => {
                    values.finish(&mut text);
                    let name = self.names[&**name].clone();
                    let address = Operand::Address(name, *distance);
                    let function = &self.names[&**function];
                    text += &format!("    ld hl,{address}\n");
                    text += &format!("    jp {function}\n");
                }
                DataPart::Zeros(count) => {
                    values.finish(&mut text);
                    if *count > 0 {
                        text += &format!("    space {count}\n");
                    }
                }
            }
        }
        values.finish(&mut text);
        text
    }
}

/// Find where a line from an `asm` block is in the source.
///
/// # Arguments
/// * `program` - The program.
/// * `text` - Its text for the assembler.
/// * `number` - The line in this text, counted from 1.
///
/// # Returns
/// The path of the file and the line there. Nothing if the line is from the
/// compiler.
///
/// # Details
/// Only in front of such a line is there directly a `line`, or the note of the
/// block if it is in the same line. All others have a note of their own.
pub fn find_assembly_source<'a>(
    program: &'a Translation,
    text: &str,
    number: usize,
) -> Option<(&'a Path, usize)> {
    let lines: Vec<_> = text.lines().take(number.checked_sub(1)?).collect();
    let before = lines.last()?;
    let start = "    line ";
    let is_note = ["    ; asm ", "    ; asm,"]
        .iter()
        .any(|note| before.starts_with(note));
    let place = if is_note {
        lines.iter().rev().find_map(|line| line.strip_prefix(start))
    } else {
        before.strip_prefix(start)
    };
    read_source_line(program, place?)
}

/// Find the source of any line, such as the one that inserts a `naked inline`
/// function.
///
/// # Arguments
/// * `program` - The program.
/// * `text` - Its text for the assembler.
/// * `number` - The line in this text, counted from 1.
///
/// # Returns
/// The path of the file and the line there.
pub fn find_line_source<'a>(
    program: &'a Translation,
    text: &str,
    number: usize,
) -> Option<(&'a Path, usize)> {
    let lines: Vec<_> = text.lines().take(number).collect();
    let mut lines = lines.iter().rev();
    let place = lines.find_map(|line| line.strip_prefix("    line "))?;
    read_source_line(program, place)
}

/// Read what stands behind a `line` in the text for the assembler.
///
/// # Arguments
/// * `program` - The program.
/// * `place` - The path in quotes, and the number of the line.
///
/// # Returns
/// The path of the file, as the program has it, and the line.
fn read_source_line<'a>(
    program: &'a Translation,
    place: &str,
) -> Option<(&'a Path, usize)> {
    let (path, line) = place.rsplit_once(", ")?;
    let mut paths = program.paths.iter();
    let path = paths.find(|p| write_path(&find_whole_path(p)) == path)?;
    Some((path, line.parse().ok()?))
}

/// Tell the debugger what has changed about the variables.
///
/// # Arguments
/// * `old` - The homes that it knows. They become the new ones.
/// * `new` - The homes from here on.
///
/// # Returns
/// One line for each variable that has another home, or none any more.
fn change_homes<'a>(
    old: &mut BTreeMap<&'a str, String>,
    new: BTreeMap<&'a str, String>,
) -> String {
    let mut text = String::new();
    for name in old.keys().filter(|name| !new.contains_key(*name)) {
        text += &format!("    debug_variable \"{name}\", 0, nowhere\n");
    }
    for (name, home) in &new {
        if old.get(name) != Some(home) {
            text += &format!("    debug_variable \"{name}\", {home}\n");
        }
    }
    *old = new;
    text
}

/// List the functions that a function calls by their names, and all that its
/// `asm` blocks name. Those that are inserted are not called.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// The names, some of them more than once.
fn list_called(function: &Function) -> impl Iterator<Item = &str> {
    let steps = function.blocks.iter().flat_map(|block| &block.steps);
    steps.flat_map(|step| match &step.kind {
        StepKind::Call(call) => match &call.function {
            Called::Function(name) => vec![&**name],
            Called::Pointer(_) | Called::Inserted(_) => vec![],
        },
        StepKind::Callback(name, ..) => vec![&**name],
        StepKind::Assembly(assembly) => {
            let parts = assembly.parts.iter();
            let names = parts.filter_map(|part| match part {
                AssemblyPart::Address(name) => Some(&**name),
                _ => None,
            });
            names.collect()
        }
        _ => vec![],
    })
}

/// Describe a type for the debugger.
///
/// # Arguments
/// * `kind` - The type.
///
/// # Returns
/// The text; `zasm::debug_file` lists all of them.
fn describe_type(kind: &SourceType) -> String {
    match kind {
        SourceType::Plain(name) => (*name).to_string(),
        SourceType::Pointer(target) => format!("pointer {target}"),
        SourceType::Array(element, count) => format!("array {element} {count}"),
        SourceType::String(element, size) => format!("string {element} {size}"),
        SourceType::StringAddress(element) => {
            format!("string_address {element}")
        }
        SourceType::Structure(name, size, fields) => {
            let fields = fields.iter().map(|field| {
                format!(" {}:{}:{}", field.offset, field.kind, field.name)
            });
            format!("struct {size} {name}{}", fields.collect::<String>())
        }
    }
}

/// A value line collects numbers of the same size.
#[derive(Default)]
struct ValueLine {
    /// How many bytes each has.
    size: usize,
    /// The numbers so far.
    values: Vec<String>,
}

impl ValueLine {
    /// Add a number. If it does not fit, the line is finished first.
    ///
    /// # Arguments
    /// * `text` - The text for finished lines.
    /// * `size` - How many bytes the number has.
    /// * `value` - The number.
    fn add(&mut self, text: &mut String, size: usize, value: &str) {
        if self.size != size || (self.values.len() + 1) * size > LINE_SIZE {
            self.finish(text);
        }
        self.size = size;
        self.values.push(value.to_string());
    }

    /// Finish the line and begin a new one.
    ///
    /// # Arguments
    /// * `text` - The line is added here, unless it is empty.
    fn finish(&mut self, text: &mut String) {
        if self.values.is_empty() {
            return;
        }
        let word = if self.size == 1 { "byte" } else { "word" };
        *text += &format!("    {word} {}\n", self.values.join(", "));
        self.values.clear();
    }
}

/// Write the characters of a string.
///
/// # Arguments
/// * `bytes` - The characters.
///
/// # Returns
/// One or more lines. What cannot be printed is there as a number.
fn write_string(bytes: &[u8]) -> String {
    let is_plain =
        |byte: u8| matches!(byte, b' '..=b'~') && byte != b'"' && byte != b'\\';
    let write_run = |run: &[u8]| {
        if is_plain(run[0]) {
            format!("\"{}\"", String::from_utf8_lossy(run))
        } else {
            let numbers = run.iter().map(ToString::to_string);
            numbers.collect::<Vec<_>>().join(", ")
        }
    };
    let write_line = |line: &[u8]| {
        let runs = line.chunk_by(|a, b| is_plain(*a) == is_plain(*b));
        let runs = runs.map(write_run).collect::<Vec<_>>();
        format!("    text {}\n", runs.join(", "))
    };
    bytes.chunks(STRING_SIZE).map(write_line).collect()
}

/// Check whether the assembler allows a name.
///
/// # Arguments
/// * `name` - The name.
///
/// # Returns
/// False for registers and similar words, for names with a point, and for
/// `equ`: `proc equ` would be a constant called `proc`.
fn is_possible_name(name: &str) -> bool {
    !is_reserved(name)
        && !name.contains('.')
        && !name.eq_ignore_ascii_case("equ")
}

/// Describe something without a place.
///
/// # Arguments
/// * `name` - Its name in the intermediate code.
///
/// # Returns
/// The name, but `this string` for one that the source does not have.
fn describe_name(name: &str) -> &str {
    if name.starts_with("string.") {
        "this string"
    } else if name.starts_with("value.") {
        "this value"
    } else {
        name
    }
}

/// Find the path of a file from the root of the disk. The assembler would look
/// for any other one beside its own file.
///
/// # Arguments
/// * `path` - The path, seen from the current directory.
///
/// # Returns
/// The whole path. If the system does not know it, the same one.
fn find_whole_path(path: &Path) -> String {
    let whole = absolute(path).unwrap_or_else(|_| path.to_path_buf());
    whole.to_string_lossy().into_owned()
}

/// Write a path as a text of the assembler.
///
/// # Arguments
/// * `path` - The path.
///
/// # Returns
/// The path in quotes. Whatever has a meaning there, or is no ASCII, is
/// written as a number.
fn write_path(path: &str) -> String {
    let path = write_escaped(path.as_bytes(), b"\"", TEXT_LINE_END);
    format!("\"{path}\"")
}

/// Check whether a tape can start the program.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// What is wrong, or nothing if there is a function `main` with an address.
pub fn find_start(program: &Translation) -> Option<Fault> {
    let mut functions = program.functions.iter();
    let has_start = functions.any(|function| match function {
        Ok(function) => function.name == "main" && !function.is_inserted(),
        Err(gap) => gap.name == "main",
    });
    let place = Place { line: 1, column: 1 };
    let text = "a tape needs a function main, where the program starts";
    let kind = MessageKind::MissingStart;
    (!has_start)
        .then(|| Fault::Mistake(0, Problem::new(place, kind, text.to_string())))
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_writer.rs"]
mod tests;
