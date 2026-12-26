//! Names of addresses, from the debug files of the assembler.
//!
//! The assembler describes the format in `assembler::debug_file`.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use crate::disassembler::{AddressUse, Disassembly};

/// The first line of a debug file, with the version of its format.
const FIRST_LINE: &str = "zasm-debug 1";

/// Numbers below this one are never replaced by names in instructions like
/// `LD BC,0x0008`.
const LOWEST_ADDRESS_IN_NUMBERS: u16 = 0x100;

/// A symbol table holds the names of one program.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SymbolTable {
    /// The address or value of each name.
    values: HashMap<String, i32>,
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
                self.values.insert(words.next()?.to_string(), value);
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
        let routine = self
            .routines
            .iter()
            .find(|(range, _)| range.contains(&position));
        let (start, name) = match routine {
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

/// Symbols are the names of all programs that the user has loaded.
#[derive(Debug, Default)]
pub struct Symbols {
    /// Each table with the file from which it comes, the latest first.
    tables: Vec<(String, SymbolTable)>,
}

impl Symbols {
    /// Create symbols without any names.
    ///
    /// # Returns
    /// The empty symbols.
    pub const fn new() -> Self {
        Self { tables: Vec::new() }
    }

    /// Add the names of a program.
    ///
    /// # Arguments
    /// * `file` - Where the names come from. Earlier names from the same file
    ///   are forgotten.
    /// * `table` - The names.
    pub fn add_table(&mut self, file: &str, table: SymbolTable) {
        self.remove_table(file);
        self.tables.insert(0, (file.to_string(), table));
    }

    /// Forget the names from a file.
    ///
    /// # Arguments
    /// * `file` - The file.
    pub fn remove_table(&mut self, file: &str) {
        self.tables.retain(|(other, _)| other != file);
    }

    /// Forget all names.
    pub fn remove_all(&mut self) {
        self.tables.clear();
    }

    /// List the names that can be used as addresses.
    ///
    /// # Returns
    /// Names of labels and routines, and of constants that are not too small
    /// to be an address.
    pub fn list_address_names(&self) -> Vec<&str> {
        let mut names = Vec::new();
        for (_, table) in &self.tables {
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

    /// Find the value of a name.
    ///
    /// # Arguments
    /// * `name` - The name, such as `print_text` or `print_text.next`.
    ///
    /// # Returns
    /// Its address or value, or nothing if it is unknown.
    pub fn find_value(&self, name: &str) -> Option<i32> {
        let mut tables = self.tables.iter();
        tables.find_map(|(_, table)| table.values.get(name).copied())
    }

    /// Find the value of a name in one program.
    ///
    /// # Arguments
    /// * `file` - Where the names of the program come from.
    /// * `name` - The name.
    ///
    /// # Returns
    /// Its address or value, or nothing if it is unknown.
    pub fn find_value_in(&self, file: &str, name: &str) -> Option<i32> {
        let mut tables = self.tables.iter();
        let (_, table) = tables.find(|(other, _)| other == file)?;
        table.values.get(name).copied()
    }

    /// Find the name of exactly this address.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// The name, or nothing if there is none.
    pub fn find_name(&self, address: u16) -> Option<&str> {
        let mut tables = self.tables.iter();
        tables.find_map(|(_, table)| table.find_name(address, true))
    }

    /// Describe an address with the name before it.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// A text such as `print_text` or `print_text+5`, or nothing if the
    /// address belongs to no program.
    pub fn describe_address(&self, address: u16) -> Option<String> {
        let mut tables = self.tables.iter();
        tables.find_map(|(_, table)| table.describe_address(address))
    }

    /// Get the text of an instruction with names instead of addresses.
    ///
    /// # Arguments
    /// * `instruction` - The instruction.
    ///
    /// # Returns
    /// The text, such as `CALL print_text`.
    ///
    /// # Details
    /// The number in `LD BC,0x0010` may be an address or not. It is replaced
    /// only if it is the address of something in one of the programs, and not
    /// for small numbers: a ROM begins at address 0, but most of them are no
    /// addresses.
    pub fn format_instruction(&self, instruction: &Disassembly) -> String {
        let Some((address, address_use)) = instruction.address_operand else {
            return instruction.text.clone();
        };
        let is_number = address_use == AddressUse::Number;
        if is_number && address < LOWEST_ADDRESS_IN_NUMBERS {
            return instruction.text.clone();
        }
        let mut tables = self.tables.iter();
        let name =
            tables.find_map(|(_, table)| table.find_name(address, !is_number));
        let Some(name) = name else {
            return instruction.text.clone();
        };
        let number = match address_use {
            AddressUse::Restart => format!("0x{address:02X}"),
            _ => format!("0x{address:04X}"),
        };
        instruction.text.replace(&number, name)
    }

    /// List all names.
    ///
    /// # Returns
    /// For each file its name and its names with their values, in the order
    /// of the values.
    pub fn list_names(&self) -> Vec<(&str, Vec<(&str, i32)>)> {
        self.tables
            .iter()
            .map(|(file, table)| {
                let mut names: Vec<(&str, i32)> = table
                    .values
                    .iter()
                    .map(|(name, value)| (name.as_str(), *value))
                    .collect();
                names.sort_by_key(|(name, value)| (*value, *name));
                (file.as_str(), names)
            })
            .collect()
    }
}
