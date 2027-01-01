//! Names and source lines of addresses, from the debug files of the assembler.
//!
//! The assembler describes the format in `zasm::debug_file`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::Path;

use super::lines::LineTable;
pub use super::lines::{LineCode, LineLevel, SourceFile};
use super::variables::VariableTable;
use crate::memory::{Location, MemoryLayout};
use crate::target::{AddressUse, Disassembly};

/// The first line of a debug file, with the version of its format.
const FIRST_LINE: &str = "zasm-debug 1";

/// Numbers below this one are never replaced by names in instructions like
/// `LD BC,0x0008`.
const LOWEST_ADDRESS_IN_NUMBERS: u16 = 0x100;

/// A source place is a line in one of the source files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePlace<'a> {
    /// The file.
    pub file: &'a SourceFile,
    /// The shortest name that no other source file has.
    pub name: String,
    /// The line, counted from 1.
    pub line: usize,
}

/// A symbol table holds the names and the source lines of one program.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SymbolTable {
    /// The address or value of each name.
    values: HashMap<String, i32>,
    /// The names that are no addresses.
    constants: HashSet<String>,
    /// Labels and routines of the program.
    labels: BTreeMap<u16, String>,
    /// Names of addresses outside of the program.
    externals: BTreeMap<u16, String>,
    /// Routines with their addresses.
    routines: Vec<(Range<u32>, String)>,
    /// Memory that belongs to the program.
    areas: Vec<Range<u32>>,
    /// Memory where several parts are loaded in turn.
    shared: Vec<Range<u32>>,
    lines: LineTable,
    variables: VariableTable,
}

impl SymbolTable {
    /// Read a debug file.
    ///
    /// # Arguments
    /// * `text` - Contents of the file.
    ///
    /// # Returns
    /// The names.
    ///
    /// # Errors
    /// Fails if this is no debug file or a line is damaged.
    ///
    /// # Details
    /// Unknown lines are skipped, so that new kinds do not need a new version.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut lines = text.lines().enumerate();
        if lines.next().map(|(_, line)| line) != Some(FIRST_LINE) {
            return Err("this is not a debug file of zasm".to_string());
        }
        let mut table = Self::default();
        for (index, line) in lines {
            table.add_line(line).ok_or_else(|| {
                format!("line {} of the debug file is damaged", index + 1)
            })?;
        }
        Ok(table)
    }

    /// Add what a line of a debug file says.
    ///
    /// # Arguments
    /// * `line` - The line.
    ///
    /// # Returns
    /// Nothing if the line is damaged.
    fn add_line(&mut self, line: &str) -> Option<()> {
        let mut words = line.split(' ');
        let kind = words.next()?;
        let parse_address =
            |word: Option<&str>| u16::from_str_radix(word?, 16).ok();
        let parse_range = |start: Option<&str>, size: Option<&str>| {
            let start = u32::from(parse_address(start)?);
            let size = u32::from_str_radix(size?, 16).ok()?;
            Some(start..start.checked_add(size)?)
        };
        match kind {
            "area" => self.areas.push(parse_range(words.next(), words.next())?),
            "shared" => {
                self.shared.push(parse_range(words.next(), words.next())?);
            }
            "label" => {
                let address = parse_address(words.next())?;
                let name = words.next()?.to_string();
                self.values.insert(name.clone(), address.into());
                // Of several names, the first one is shown, but a routine
                // before others.
                self.labels.entry(address).or_insert(name);
            }
            "proc" => {
                let range = parse_range(words.next(), words.next())?;
                let address = u16::try_from(range.start).ok()?;
                let name = words.next()?.to_string();
                self.values.insert(name.clone(), address.into());
                self.labels.insert(address, name.clone());
                self.routines.push((range, name));
            }
            "external" => {
                let address = parse_address(words.next())?;
                let name = words.next()?.to_string();
                self.values.insert(name.clone(), address.into());
                self.externals.entry(address).or_insert(name);
            }
            "constant" => {
                let value = words.next()?.parse().ok()?;
                let name = words.next()?.to_string();
                self.values.insert(name.clone(), value);
                self.constants.insert(name);
            }
            "type" => self.variables.add_type(line.split_once(' ')?.1)?,
            "variable" => {
                let range = parse_range(words.next(), words.next())?;
                let text = line.splitn(4, ' ').nth(3)?;
                self.variables.add_variable(range, text)?;
            }
            "file" => {
                let number = words.next()?.parse().ok()?;
                // A path can have spaces.
                self.lines.add_file(number, line.splitn(3, ' ').nth(2)?);
            }
            "code" | "origin" | "used" => {
                let range = parse_range(words.next(), words.next())?;
                let file = words.next()?.parse().ok()?;
                let line = words.next()?.parse().ok()?;
                match kind {
                    "code" => self.lines.add_code(range, file, line)?,
                    "origin" => {
                        // The routines come first in the file.
                        let routine = self.find_routine(range.start);
                        let start = routine.map(|(range, _)| range.start);
                        self.lines.add_origin(range, file, line, start)?;
                    }
                    _ => self.lines.add_use(range, file, line)?,
                }
            }
            _ => {}
        }
        Some(())
    }

    /// Count the names.
    ///
    /// # Returns
    /// The number of names.
    pub fn count_names(&self) -> usize {
        self.values.len()
    }

    /// List the source files with instructions.
    ///
    /// # Returns
    /// Their paths. Their texts are not in the debug file.
    pub fn list_source_paths(&self) -> Vec<&str> {
        self.lines.list_paths()
    }

    /// Set the text of a source file.
    ///
    /// # Arguments
    /// * `path` - Its path as in the debug file.
    /// * `text` - The text.
    pub fn set_source_text(&mut self, path: &str, text: &str) {
        self.lines.set_text(path, text);
    }

    /// Remember where a source file was found.
    ///
    /// # Arguments
    /// * `path` - Its path as in the debug file.
    /// * `location` - Its path on this computer.
    pub fn set_source_location(&mut self, path: &str, location: &Path) {
        self.lines.set_location(path, location);
    }

    /// Check whether the program uses an address.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// True if one of its sections is there.
    pub fn has_address(&self, address: u16) -> bool {
        let address = u32::from(address);
        self.areas.iter().any(|area| area.contains(&address))
    }

    /// List the memory that belongs to the program.
    ///
    /// # Returns
    /// The addresses of its sections.
    pub fn get_areas(&self) -> &[Range<u32>] {
        &self.areas
    }

    /// Check whether several parts of the program use an address in turn.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// True if nobody knows whose name would be right.
    fn is_shared(&self, address: u16) -> bool {
        let address = u32::from(address);
        self.shared.iter().any(|range| range.contains(&address))
    }

    /// Find the routine to which an address belongs.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// Its addresses and its name.
    fn find_routine(&self, address: u32) -> Option<&(Range<u32>, String)> {
        let mut routines = self.routines.iter();
        routines.find(|(range, _)| range.contains(&address))
    }

    /// Find the name of exactly this address.
    ///
    /// # Arguments
    /// * `address` - The address.
    /// * `has_externals` - True to look also outside of the program.
    ///
    /// # Returns
    /// The name, or nothing if there is none or it is not certain.
    fn find_name(&self, address: u16, has_externals: bool) -> Option<&str> {
        if self.is_shared(address) {
            return None;
        }
        let external = self.externals.get(&address).filter(|_| has_externals);
        self.labels.get(&address).or(external).map(String::as_str)
    }

    /// Describe an address with the name before it.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// A text such as `print_text+5`, or nothing outside of the program.
    fn describe_address(&self, address: u16) -> Option<String> {
        if let Some(name) = self.find_name(address, true) {
            return Some(name.to_string());
        }
        if self.is_shared(address) {
            return None;
        }
        let position = u32::from(address);
        let (start, name) = match self.find_routine(position) {
            Some((range, name)) => (range.start, name),
            None => {
                let area =
                    self.areas.iter().find(|area| area.contains(&position))?;
                let is_local = |name: &str| name.contains('.');
                self.labels
                    .range(..address)
                    .rev()
                    .map(|(start, name)| (u32::from(*start), name))
                    .take_while(|(start, _)| area.contains(start))
                    .find(|(_, name)| !is_local(name))?
            }
        };
        Some(format!("{name}+{:X}", position - start))
    }
}

/// A program is a symbol table with the place to which it belongs.
#[derive(Debug)]
struct Program {
    /// The file from which the names come.
    file: String,
    table: SymbolTable,
    /// The memories in which the program is, and those that it uses. Nothing
    /// if the machine has no memory banks.
    layout: Option<MemoryLayout>,
}

impl Program {
    /// Check whether the names of the program are valid at a location.
    ///
    /// # Arguments
    /// * `location` - The location.
    ///
    /// # Returns
    /// False if another memory than that of the program is there.
    fn is_at(&self, location: Location) -> bool {
        match (&self.layout, location.memory) {
            (Some(layout), Some(_)) => {
                layout.locate(location.address) == location
            }
            _ => true,
        }
    }

    /// Find the memory of the program at an address.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// The location. Without memory banks, its memory is unknown.
    fn locate(&self, address: u16) -> Location {
        match &self.layout {
            Some(layout) => layout.locate(address),
            None => address.into(),
        }
    }
}

/// A macro code is what the use of a macro has inserted into a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroCode {
    /// The addresses.
    pub code: Range<u32>,
    /// Number of the program.
    program: usize,
}

/// Symbols are the names of all programs that the user has loaded.
#[derive(Debug, Default)]
pub struct Symbols {
    /// The programs, the latest first.
    programs: Vec<Program>,
    /// Which lines are shown for code from a compiler.
    pub level: LineLevel,
}

impl Symbols {
    /// Create symbols without any names.
    ///
    /// # Returns
    /// The empty symbols.
    pub const fn new() -> Self {
        Self {
            programs: Vec::new(),
            level: LineLevel::Source,
        }
    }

    /// Add the names of a program.
    ///
    /// # Arguments
    /// * `file` - Where the names come from. Earlier names from the same file
    ///   are forgotten.
    /// * `table` - The names.
    /// * `layout` - In which memories the program is, or nothing if the
    ///   machine has no memory banks.
    pub fn add_table(
        &mut self,
        file: &str,
        table: SymbolTable,
        layout: Option<MemoryLayout>,
    ) {
        self.remove_table(file);
        let program = Program {
            file: file.to_string(),
            table,
            layout,
        };
        self.programs.insert(0, program);
    }

    /// Forget the names from a file.
    ///
    /// # Arguments
    /// * `file` - The file.
    pub fn remove_table(&mut self, file: &str) {
        self.programs.retain(|program| program.file != file);
    }

    /// Forget all names.
    pub fn remove_all(&mut self) {
        self.programs.clear();
    }

    /// List the names that can be used as addresses.
    ///
    /// # Returns
    /// Names of labels and routines, and of constants that are not too small
    /// to be an address.
    pub fn list_address_names(&self) -> Vec<&str> {
        let mut names = Vec::new();
        for Program { table, .. } in &self.programs {
            for (name, value) in &table.values {
                let Ok(value) = u16::try_from(*value) else {
                    continue;
                };
                let is_address = value >= LOWEST_ADDRESS_IN_NUMBERS
                    || table.labels.get(&value) == Some(name)
                    || table.externals.get(&value) == Some(name);
                if is_address {
                    names.push(name.as_str());
                }
            }
        }
        names
    }

    /// Get the types and variables of the programs, for code from a compiler.
    ///
    /// # Arguments
    /// * `location` - A location in the code that runs.
    ///
    /// # Returns
    /// Those of each program. The one with this address comes first.
    pub fn list_variable_tables(
        &self,
        location: impl Into<Location>,
    ) -> Vec<&VariableTable> {
        let location = location.into();
        let address = location.address;
        let mut programs: Vec<&Program> = self.programs.iter().collect();
        programs.sort_by_key(|program| {
            !program.is_at(location)
                || !program.table.has_address(address)
                || program.table.is_shared(address)
        });
        let programs = programs.into_iter();
        programs.map(|program| &program.table.variables).collect()
    }

    /// Find the location of a name.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `offset` - Distance behind it.
    ///
    /// # Returns
    /// The address with the memory of the program that has this name. Nothing
    /// if the name is unknown or no address.
    pub fn locate_name(&self, name: &str, offset: u16) -> Option<Location> {
        let mut programs = self.programs.iter();
        let program =
            programs.find(|program| program.table.values.contains_key(name))?;
        if program.table.constants.contains(name) {
            return None;
        }
        let address = u16::try_from(program.table.values[name]).ok()?;
        Some(program.locate(address.checked_add(offset)?))
    }

    /// Find the value of a name.
    ///
    /// # Arguments
    /// * `name` - The name, such as `print_text` or `print_text.next`.
    ///
    /// # Returns
    /// Its address or value, or nothing if it is unknown.
    pub fn find_value(&self, name: &str) -> Option<i32> {
        let mut programs = self.programs.iter();
        programs.find_map(|program| program.table.values.get(name).copied())
    }

    /// Find the location of a name in one program.
    ///
    /// # Arguments
    /// * `file` - Where the names of the program come from.
    /// * `name` - The name.
    ///
    /// # Returns
    /// Its address with the memory of the program, or nothing if it is
    /// unknown.
    pub fn locate_name_in(&self, file: &str, name: &str) -> Option<Location> {
        let mut programs = self.programs.iter();
        let program = programs.find(|program| program.file == file)?;
        let address = u16::try_from(*program.table.values.get(name)?).ok()?;
        Some(program.locate(address))
    }

    /// Find the name of exactly this address.
    ///
    /// # Arguments
    /// * `location` - The address.
    ///
    /// # Returns
    /// The name, or nothing if there is none.
    pub fn find_name(&self, location: impl Into<Location>) -> Option<&str> {
        self.find_name_in_code(location.into(), true)
    }

    /// Find the name of exactly this address, perhaps only in the programs.
    ///
    /// # Arguments
    /// * `location` - The address.
    /// * `has_externals` - True to look also outside of the programs.
    ///
    /// # Returns
    /// The name, or nothing if there is none.
    fn find_name_in_code(
        &self,
        location: Location,
        has_externals: bool,
    ) -> Option<&str> {
        let programs = self.programs.iter();
        let mut programs = programs.filter(|program| program.is_at(location));
        programs.find_map(|program| {
            program.table.find_name(location.address, has_externals)
        })
    }

    /// Describe an address with the name before it.
    ///
    /// # Arguments
    /// * `location` - The address.
    ///
    /// # Returns
    /// A text such as `print_text` or `print_text+5`, or nothing if the
    /// address belongs to no program.
    pub fn describe_address(
        &self,
        location: impl Into<Location>,
    ) -> Option<String> {
        let location = location.into();
        let programs = self.programs.iter();
        let mut programs = programs.filter(|program| program.is_at(location));
        programs.find_map(|program| {
            program.table.describe_address(location.address)
        })
    }

    /// Get the text of an instruction with names instead of addresses.
    ///
    /// # Arguments
    /// * `instruction` - The instruction.
    /// * `layout` - What the CPU sees when it executes the instruction, or
    ///   nothing if this is unknown.
    ///
    /// # Returns
    /// The text, such as `CALL print_text`.
    ///
    /// # Details
    /// The number in `LD BC,0x0010` may be an address or not. It is replaced
    /// only if it is the address of something in one of the programs, and not
    /// for small numbers: a ROM begins at address 0, but most of them are no
    /// addresses.
    pub fn format_instruction(
        &self,
        instruction: &Disassembly,
        layout: Option<&MemoryLayout>,
    ) -> String {
        let Some((address, address_use)) = instruction.address_operand else {
            return instruction.text.clone();
        };
        let is_number = address_use == AddressUse::Number;
        if is_number && address < LOWEST_ADDRESS_IN_NUMBERS {
            return instruction.text.clone();
        }
        let location =
            layout.map_or(address.into(), |layout| layout.locate(address));
        let Some(name) = self.find_name_in_code(location, !is_number) else {
            return instruction.text.clone();
        };
        let number = match address_use {
            AddressUse::Restart => format!("0x{address:02X}"),
            _ => format!("0x{address:04X}"),
        };
        instruction.text.replace(&number, name)
    }

    /// Check whether the text of any source file is known.
    ///
    /// # Returns
    /// True if stepping by line is possible.
    pub fn has_sources(&self) -> bool {
        self.get_files().any(|file| file.lines.is_some())
    }

    /// Find the source line of an address.
    ///
    /// # Arguments
    /// * `location` - The address.
    ///
    /// # Returns
    /// The line, or nothing if there is none or it is not certain.
    pub fn find_place(
        &self,
        location: impl Into<Location>,
    ) -> Option<SourcePlace<'_>> {
        let location = location.into();
        let (_, table, address) = self.find_line_table(location)?;
        let (file, range, _) = table.find_line(address, self.level)?;
        Some(self.build_place(file, range.line))
    }

    /// Check whether an address belongs to a source line of a compiler.
    ///
    /// # Arguments
    /// * `location` - The address.
    ///
    /// # Returns
    /// True if the user sees this line and not the assembly.
    pub fn is_compiled(&self, location: impl Into<Location>) -> bool {
        let location = location.into();
        let found = self.find_line_table(location);
        found.is_some_and(|(_, table, address)| {
            let line = table.find_line(address, self.level);
            line.is_some_and(|(.., is_origin)| is_origin)
        })
    }

    /// Check whether a routine of a compiler has code in more than one line.
    ///
    /// # Arguments
    /// * `location` - An address in the routine.
    ///
    /// # Returns
    /// True if another line than that of the address can be reached.
    pub fn has_other_line(&self, location: impl Into<Location>) -> bool {
        let location = location.into();
        let found = self.find_line_table(location);
        found.is_some_and(|(_, table, address)| table.has_other_line(address))
    }

    /// Check whether there are lines of assembly.
    ///
    /// # Returns
    /// False if all programs come from a compiler that has not written them.
    pub fn has_assembly(&self) -> bool {
        self.programs.iter().any(|one| one.table.lines.has_code())
    }

    /// Find the name of the routine to which an address belongs.
    ///
    /// # Arguments
    /// * `location` - The address.
    ///
    /// # Returns
    /// The name without an offset, or nothing if this is not certain.
    pub fn find_routine_name(
        &self,
        location: impl Into<Location>,
    ) -> Option<&str> {
        let location = location.into();
        let address = location.address;
        let programs = self.programs.iter();
        let programs = programs.filter(|program| program.is_at(location));
        let mut tables = programs.map(|program| &program.table);
        let table = tables.find(|table| table.has_address(address))?;
        if table.is_shared(address) {
            return None;
        }
        let routine = table.find_routine(address.into());
        routine.map(|(_, name)| name.as_str())
    }

    /// List the lines with the uses of macros that led to an address.
    ///
    /// # Arguments
    /// * `location` - The address.
    ///
    /// # Returns
    /// The lines, the innermost use first.
    pub fn list_macro_uses(
        &self,
        location: impl Into<Location>,
    ) -> Vec<SourcePlace<'_>> {
        let location = location.into();
        let Some((_, table, address)) = self.find_line_table(location) else {
            return Vec::new();
        };
        let uses = table.list_uses(address).into_iter();
        uses.map(|(file, range)| self.build_place(file, range.line))
            .collect()
    }

    /// Get the code of the line to which an address belongs.
    ///
    /// # Arguments
    /// * `location` - The address.
    ///
    /// # Returns
    /// The code, or nothing if the text of the line is not known.
    pub fn find_line_code(
        &self,
        location: impl Into<Location>,
    ) -> Option<LineCode> {
        let location = location.into();
        let (number, table, address) = self.find_line_table(location)?;
        let (file, range, is_origin) = table.find_line(address, self.level)?;
        file.lines.as_ref().map(|_| LineCode {
            program: number,
            code: range.code.clone(),
            statement: is_origin.then_some([number, range.file, range.line]),
        })
    }

    /// Count the macros that begin at an address.
    ///
    /// # Arguments
    /// * `location` - The address.
    ///
    /// # Returns
    /// Their number. There can be several if macros use others. They are the
    /// first ones in the list of `list_macro_uses`.
    pub fn count_macro_starts(&self, location: impl Into<Location>) -> usize {
        let location = location.into();
        let Some((_, table, address)) = self.find_line_table(location) else {
            return 0;
        };
        let uses = table.list_uses(address).into_iter();
        uses.filter(|(_, range)| range.code.start == address)
            .count()
    }

    /// Count the macros that a line enters at an address.
    ///
    /// # Arguments
    /// * `location` - The address where the machine is now.
    /// * `line` - The line from which it comes.
    ///
    /// # Returns
    /// The number of macros that begin there and that the line has inserted,
    /// with those around them. 0 for a line of assembly: if it uses a macro,
    /// it has no other code.
    pub fn count_entered_macros(
        &self,
        location: impl Into<Location>,
        line: &LineCode,
    ) -> usize {
        let found = self.find_line_table(location.into());
        let Some((program, table, address)) = found else {
            return 0;
        };
        let uses = table.list_uses(address).into_iter().rev();
        let mut uses = uses.filter(|(_, range)| range.code.start == address);
        let index = uses.position(|(_, range)| line.has_use(program, range));
        index.map_or(0, |index| index + 1)
    }

    /// Get the code of the line at which the user sees the machine.
    ///
    /// # Arguments
    /// * `location` - The address of the next instruction.
    /// * `entered_macros` - Number of macros that begin there and that the
    ///   user has entered.
    ///
    /// # Returns
    /// The line in the source of a compiler that inserts the outermost of
    /// the other macros there. Without one, the line of the address itself.
    /// Nothing if the text of the line is not known.
    pub fn find_visible_line(
        &self,
        location: impl Into<Location>,
        entered_macros: usize,
    ) -> Option<LineCode> {
        let location = location.into();
        let mut line = self.find_line_code(location)?;
        let (program, table, address) = self.find_line_table(location)?;
        if line.statement.is_some() {
            let uses = table.list_uses(address).into_iter().rev();
            let mut uses =
                uses.filter(|(_, range)| range.code.start == address);
            if let Some((_, range)) = uses.nth(entered_macros) {
                line.code = range.code.clone();
                line.statement = Some([program, range.file, range.line]);
            }
        }
        Some(line)
    }

    /// Check whether a line of a compiler has inserted the code at an address.
    ///
    /// # Arguments
    /// * `location` - The address.
    /// * `line` - The line.
    ///
    /// # Returns
    /// True if so. Always false for a line of assembly.
    pub fn is_inserted_by(
        &self,
        location: impl Into<Location>,
        line: &LineCode,
    ) -> bool {
        let found = self.find_line_table(location.into());
        found.is_some_and(|(program, table, address)| {
            let uses = table.list_uses(address);
            uses.iter().any(|(_, range)| line.has_use(program, range))
        })
    }

    /// Get the code of the outermost macro that begins at an address.
    ///
    /// # Arguments
    /// * `location` - The address.
    /// * `skipped` - Number of macros around it that also begin there and
    ///   are not wanted.
    ///
    /// # Returns
    /// The addresses, or nothing if no macro begins there.
    pub fn find_macro_code(
        &self,
        location: impl Into<Location>,
        skipped: usize,
    ) -> Option<MacroCode> {
        let found = self.find_line_table(location.into());
        let (program, table, address) = found?;
        let uses = table.list_uses(address).into_iter();
        uses.map(|(_, range)| range.code.clone())
            .rev()
            .filter(|code| code.start == address)
            .nth(skipped)
            .map(|code| MacroCode { code, program })
    }

    /// Check whether a location belongs to the code of a macro.
    ///
    /// # Arguments
    /// * `location` - The location.
    /// * `code` - The code.
    ///
    /// # Returns
    /// True if it does.
    pub fn is_in_macro(
        &self,
        location: impl Into<Location>,
        code: &MacroCode,
    ) -> bool {
        let found = self.find_line_table(location.into());
        found.is_some_and(|(program, _, address)| {
            program == code.program && code.code.contains(&address)
        })
    }

    /// Find the code of a source line, or of the next line that has some.
    ///
    /// # Arguments
    /// * `name` - Name of the file. Directories at its beginning can be left
    ///   out.
    /// * `line` - The line, counted from 1.
    ///
    /// # Returns
    /// The line that was found, and where its code begins, in ascending
    /// order. There are several addresses if a macro or a repetition has
    /// inserted the line more than once.
    ///
    /// # Errors
    /// Fails if the file is unknown or not certain, or has no code there.
    pub fn find_code(
        &self,
        name: &str,
        line: usize,
    ) -> Result<(SourcePlace<'_>, Vec<Location>), String> {
        let file = self.find_source(name)?;
        let found = || {
            let programs = self.programs.iter();
            programs.filter_map(|program| {
                let code = program.table.lines.find_code(&file.path, line)?;
                Some((program, code))
            })
        };
        let lines = found().map(|(_, (line, _))| line);
        let Some(found_line) = lines.min() else {
            return Err(format!("{name} has no code at or behind line {line}"));
        };
        let mut locations = Vec::new();
        for (program, (line, addresses)) in found() {
            let addresses = addresses.into_iter();
            if line == found_line {
                locations.extend(
                    addresses
                        .filter_map(|address| u16::try_from(address).ok())
                        .map(|address| program.locate(address)),
                );
            }
        }
        locations.sort_by_key(|one: &Location| (one.address, one.memory));
        locations.dedup();
        Ok((self.build_place(file, found_line), locations))
    }

    /// Find a source file.
    ///
    /// # Arguments
    /// * `name` - Its name. Directories at its beginning can be left out.
    ///
    /// # Returns
    /// The file.
    ///
    /// # Errors
    /// Fails if there is no such file, or more than one.
    pub fn find_source(&self, name: &str) -> Result<&SourceFile, String> {
        let is_exact = self.get_files().any(|file| file.path == name);
        let mut files: Vec<&SourceFile> = self
            .get_files()
            .filter(|file| {
                file.path == name || !is_exact && file.is_named(name)
            })
            .collect();
        // The same file can belong to several programs.
        files.sort_by_key(|file| (&file.path, file.lines.is_none()));
        files.dedup_by_key(|file| &file.path);
        match files.as_slice() {
            [] => Err(format!("no program has a source file {name}")),
            [file] => Ok(file),
            [first, second, ..] => {
                Err(format!("{name} can be {} or {}", first.path, second.path))
            }
        }
    }

    /// List the source files with instructions.
    ///
    /// # Returns
    /// The shortest name of each that no other source file has.
    pub fn list_source_names(&self) -> Vec<String> {
        let paths: BTreeSet<&str> = self
            .programs
            .iter()
            .flat_map(|program| program.table.lines.list_paths())
            .collect();
        paths
            .into_iter()
            .map(|path| self.find_short_name(path))
            .collect()
    }

    /// Get the source files of all programs.
    ///
    /// # Returns
    /// The files. One that belongs to several programs is there several
    /// times.
    pub fn get_files(&self) -> impl Iterator<Item = &SourceFile> {
        self.programs
            .iter()
            .flat_map(|program| program.table.lines.get_files())
    }

    /// Find the lines of the program that uses an address.
    ///
    /// # Arguments
    /// * `location` - The address.
    ///
    /// # Returns
    /// The place of the program on the list, its lines, and the address as
    /// they use it. Nothing if no line belongs to it or it is not certain.
    fn find_line_table(
        &self,
        location: Location,
    ) -> Option<(usize, &LineTable, u32)> {
        let position = u32::from(location.address);
        let mut programs = self.programs.iter().enumerate();
        let (number, program) = programs.find(|(_, program)| {
            let table = &program.table;
            program.is_at(location)
                && table.lines.find_line(position, self.level).is_some()
                && !table.is_shared(location.address)
        })?;
        Some((number, &program.table.lines, position))
    }

    /// Build a source place.
    ///
    /// # Arguments
    /// * `file` - The file.
    /// * `line` - The line, counted from 1.
    ///
    /// # Returns
    /// The place.
    fn build_place<'a>(
        &'a self,
        file: &'a SourceFile,
        line: usize,
    ) -> SourcePlace<'a> {
        SourcePlace {
            file,
            name: self.find_short_name(&file.path),
            line,
        }
    }

    /// Shorten the path of a source file.
    ///
    /// # Arguments
    /// * `path` - The path.
    ///
    /// # Returns
    /// Its end, with as few directories as possible, but so that it is
    /// different from all other files.
    fn find_short_name(&self, path: &str) -> String {
        let path = Path::new(path);
        let mut suffixes: Vec<&Path> = Vec::new();
        let mut rest = path.components();
        while !rest.as_path().as_os_str().is_empty() {
            suffixes.push(rest.as_path());
            rest.next();
        }
        let is_unique = |suffix: &&Path| {
            self.get_files().all(|file| {
                let other = Path::new(&file.path);
                other == path || !other.ends_with(suffix)
            })
        };
        let suffix = suffixes.into_iter().rev().find(is_unique);
        suffix.unwrap_or(path).display().to_string()
    }

    /// List all names.
    ///
    /// # Returns
    /// For each file its name and its names with their values, in the order
    /// of the values.
    pub fn list_names(&self) -> Vec<(&str, Vec<(&str, i32)>)> {
        self.programs
            .iter()
            .map(|program| {
                let mut names: Vec<(&str, i32)> = program
                    .table
                    .values
                    .iter()
                    .map(|(name, value)| (name.as_str(), *value))
                    .collect();
                names.sort_by_key(|(name, value)| (*value, *name));
                (program.file.as_str(), names)
            })
            .collect()
    }
}
