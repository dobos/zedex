//! From source files to machine code, in two passes.
//!
//! The first pass reads all lines and gives them their addresses. It does not
//! need the values of names for that, because the size of an instruction
//! never depends on them. After it, all labels are known, and the second pass
//! fills in the values.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::expression::{Expression, NameSource};
use crate::instruction::{Part, ValueKind};
use crate::lexer::read_tokens;
use crate::source::split_lines;
use crate::statement::{Statement, parse_line};
use crate::timing::{Time, measure_time};

/// Size of the memory of a Z80.
const MEMORY_SIZE: i32 = 0x10000;
/// How deep files can include each other. More is probably a circle.
const INCLUDE_LIMIT: usize = 16;

/// A file reader returns the contents of a file.
pub type FileReader<'a> = &'a dyn Fn(&Path) -> io::Result<Vec<u8>>;

/// A source error tells what is wrong in which line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceError {
    /// The file.
    pub path: PathBuf,
    /// The line, counted from 1, or 0 for the file as a whole.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.display();
        match self.line {
            0 => write!(formatter, "{path}: error: {}", self.message),
            line => write!(formatter, "{path}:{line}: error: {}", self.message),
        }
    }
}

/// A program is the result of the assembler.
#[derive(Debug, Default)]
pub struct Program {
    /// All lines in the order in which they were read.
    pub lines: Vec<ProgramLine>,
    /// Addresses of labels and values of constants. Local labels have the
    /// name of their label in front: `print.next`.
    pub names: BTreeMap<String, i32>,
}

/// A program line shows what became of a line of the source.
#[derive(Debug)]
pub struct ProgramLine {
    /// The file.
    pub path: PathBuf,
    /// The line, counted from 1.
    pub number: usize,
    /// The line as it was written.
    pub text: Vec<u8>,
    /// Address of the first byte or of the label.
    pub address: Option<i32>,
    /// The bytes.
    pub bytes: Vec<u8>,
    /// Time of the instructions.
    pub time: Option<Time>,
    /// Value of a constant.
    pub value: Option<i32>,
}

/// An image is a block of memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Address of the first byte.
    pub start: u16,
    /// The bytes.
    pub bytes: Vec<u8>,
}

impl Program {
    /// Collect all bytes into one block.
    ///
    /// # Returns
    /// The block, with 0 in the gaps, or nothing if there are no bytes.
    pub fn build_image(&self) -> Option<Image> {
        let filled = || self.lines.iter().filter(|line| !line.bytes.is_empty());
        let get_range = |line: &ProgramLine| {
            let start = line.address.unwrap_or_default() as usize;
            start..start + line.bytes.len()
        };
        let start = filled().map(|line| get_range(line).start).min()?;
        let end = filled().map(|line| get_range(line).end).max()?;
        let mut bytes = vec![0; end - start];
        for line in filled() {
            let range = get_range(line);
            bytes[range.start - start..range.end - start]
                .copy_from_slice(&line.bytes);
        }
        Some(Image {
            start: start as u16,
            bytes,
        })
    }
}

/// Translate a program.
///
/// # Arguments
/// * `path` - The main source file.
/// * `read_file` - Function that reads a file.
///
/// # Returns
/// The program.
///
/// # Errors
/// Fails with all errors that were found.
pub fn assemble(
    path: &Path,
    read_file: FileReader,
) -> Result<Program, Vec<SourceError>> {
    let mut assembler = Assembler {
        read_file,
        lines: Vec::new(),
        names: NameTable::default(),
        errors: Vec::new(),
        address: 0,
        scope: String::new(),
    };
    let contents = read_file(path).map_err(|error| {
        vec![SourceError {
            path: path.to_path_buf(),
            line: 0,
            message: format!("the file cannot be read: {error}"),
        }]
    })?;
    assembler.place_file(path, &contents, 1);
    assembler.finish()
}

/// A placed line has an address, but perhaps names without a value.
struct PlacedLine {
    path: PathBuf,
    number: usize,
    text: Vec<u8>,
    address: i32,
    scope: String,
    has_label: bool,
    content: Content,
}

/// The content of a line is what will become bytes.
enum Content {
    /// Nothing.
    Empty,
    /// Instructions.
    Code(Vec<Vec<Part>>),
    /// Data.
    Data(Vec<Part>),
    /// The same value several times.
    Space(usize, Expression),
    /// The name of a constant, in full.
    Constant(String),
    /// Bytes from a file.
    Binary(Vec<u8>),
}

impl Content {
    /// Get the size.
    ///
    /// # Returns
    /// The number of bytes.
    fn get_size(&self) -> usize {
        match self {
            Self::Empty | Self::Constant(_) => 0,
            Self::Code(instructions) => {
                instructions.iter().flatten().map(Part::get_size).sum()
            }
            Self::Data(parts) => parts.iter().map(Part::get_size).sum(),
            Self::Space(size, _) => *size,
            Self::Binary(bytes) => bytes.len(),
        }
    }
}

/// An assembler holds everything that is known so far.
struct Assembler<'a> {
    read_file: FileReader<'a>,
    lines: Vec<PlacedLine>,
    names: NameTable,
    errors: Vec<SourceError>,
    /// Address of the next byte.
    address: i32,
    /// The last label that is not local.
    scope: String,
}

impl Assembler<'_> {
    /// Carry out the first pass for a file.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `contents` - Its contents.
    /// * `depth` - 1 for the main file, and 1 more for each `include`.
    fn place_file(&mut self, path: &Path, contents: &[u8], depth: usize) {
        for (index, text) in split_lines(contents).into_iter().enumerate() {
            let line = PlacedLine {
                path: path.to_path_buf(),
                number: index + 1,
                text: text.to_vec(),
                address: self.address,
                scope: String::new(),
                has_label: false,
                content: Content::Empty,
            };
            if let Err(message) = self.place_line(line, depth) {
                self.errors.push(SourceError {
                    path: path.to_path_buf(),
                    line: index + 1,
                    message,
                });
            }
        }
    }

    /// Carry out the first pass for a line.
    ///
    /// # Arguments
    /// * `placed` - The line, still without its content.
    /// * `depth` - How deep the file is included.
    ///
    /// # Errors
    /// Fails if the line is wrong.
    fn place_line(
        &mut self,
        mut placed: PlacedLine,
        depth: usize,
    ) -> Result<(), String> {
        let line = parse_line(&read_tokens(&placed.text)?);
        if let Some(label) = &line.label {
            if !label.starts_with('.') {
                self.scope.clone_from(label);
            }
            let name = get_full_name(&self.scope, label);
            let value = Expression::Number(self.address);
            self.names.add_name(name, value, &placed, &self.scope)?;
            placed.has_label = true;
        }
        placed.scope.clone_from(&self.scope);

        let mut included = None;
        placed.content = match line.statement? {
            Statement::Empty => Content::Empty,
            Statement::Code(instructions) => Content::Code(instructions),
            Statement::Data(parts) => Content::Data(parts),
            Statement::Space(size, value) => {
                let size = self.calculate_now(&size)?;
                if !(0..=MEMORY_SIZE).contains(&size) {
                    return Err(format!("{size} is not a possible size"));
                }
                Content::Space(size as usize, value)
            }
            Statement::Origin(address) => {
                let address = self.calculate_now(&address)?;
                if !(0..MEMORY_SIZE).contains(&address) {
                    return Err(format!("{address} is not an address"));
                }
                self.address = address;
                placed.address = address;
                Content::Empty
            }
            Statement::Constant(name, value) => {
                let name = get_full_name(&self.scope, &name);
                let scope = &self.scope;
                self.names.add_name(name.clone(), value, &placed, scope)?;
                Content::Constant(name)
            }
            Statement::Include(name) => {
                if depth == INCLUDE_LIMIT {
                    return Err("too many files include each other".to_string());
                }
                included = Some(self.read_other_file(&placed.path, &name)?);
                Content::Empty
            }
            Statement::IncludeBinary(name) => {
                Content::Binary(self.read_other_file(&placed.path, &name)?.1)
            }
        };
        let size = placed.content.get_size() as i32;
        self.lines.push(placed);
        if self.address + size > MEMORY_SIZE {
            return Err("this goes beyond address 0xFFFF".to_string());
        }
        self.address += size;
        if let Some((path, contents)) = included {
            self.place_file(&path, &contents, depth + 1);
        }
        Ok(())
    }

    /// Read a file that another one names.
    ///
    /// # Arguments
    /// * `path` - The file with the statement.
    /// * `name` - The other file, relative to the directory of the first.
    ///
    /// # Returns
    /// The path and the contents of the other file.
    ///
    /// # Errors
    /// Fails if the file cannot be read.
    fn read_other_file(
        &self,
        path: &Path,
        name: &str,
    ) -> Result<(PathBuf, Vec<u8>), String> {
        let path = path.with_file_name("").join(name);
        let contents = (self.read_file)(&path).map_err(|error| {
            format!("{} cannot be read: {error}", path.display())
        })?;
        Ok((path, contents))
    }

    /// Calculate a value that the first pass needs.
    ///
    /// # Arguments
    /// * `expression` - The calculation.
    ///
    /// # Returns
    /// The value.
    ///
    /// # Errors
    /// Fails if it needs a name that is defined later.
    fn calculate_now(&self, expression: &Expression) -> Result<i32, String> {
        let names = ScopedNames {
            table: &self.names,
            scope: &self.scope,
        };
        expression
            .calculate(&names, self.address)
            .map_err(|message| {
                format!("{message} (this value is needed before later lines)")
            })
    }

    /// Carry out the second pass.
    ///
    /// # Returns
    /// The program.
    ///
    /// # Errors
    /// Fails with all errors of both passes.
    fn finish(mut self) -> Result<Program, Vec<SourceError>> {
        let mut program = Program::default();
        // Index of the line that filled each address.
        let mut owners: Vec<Option<usize>> = vec![None; MEMORY_SIZE as usize];
        for (index, placed) in self.lines.iter().enumerate() {
            let mut report = |message| {
                self.errors.push(SourceError {
                    path: placed.path.clone(),
                    line: placed.number,
                    message,
                });
            };
            let line = match placed.fill_values(&self.names) {
                Ok(line) => line,
                Err(message) => {
                    report(message);
                    continue;
                }
            };
            let start = placed.address as usize;
            let end = (start + line.bytes.len()).min(owners.len());
            if let Some(owner) = owners[start..end].iter().find_map(|o| *o) {
                let owner = &self.lines[owner];
                report(format!(
                    "this overwrites bytes from {}:{}",
                    owner.path.display(),
                    owner.number
                ));
            }
            owners[start..end].fill(Some(index));
            program.lines.push(line);
        }
        if !self.errors.is_empty() {
            // Bring the errors of both passes together.
            self.errors.sort_by(|first, second| {
                (&first.path, first.line).cmp(&(&second.path, second.line))
            });
            return Err(self.errors);
        }
        for name in self.names.entries.keys() {
            if let Ok(value) = self.names.find_full_name(name) {
                program.names.insert(name.clone(), value);
            }
        }
        Ok(program)
    }
}

impl PlacedLine {
    /// Fill in the values of all names.
    ///
    /// # Arguments
    /// * `table` - All names.
    ///
    /// # Returns
    /// The finished line.
    ///
    /// # Errors
    /// Fails if a name is not defined or a value does not fit.
    fn fill_values(&self, table: &NameTable) -> Result<ProgramLine, String> {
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
        };
        match &self.content {
            Content::Empty => {}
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
        }
        if self.has_label || !line.bytes.is_empty() {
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
    ) -> Result<Vec<u8>, String> {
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

/// Get the full name of a label or constant.
///
/// # Arguments
/// * `scope` - The label to which local names belong.
/// * `name` - The name as it was written.
///
/// # Returns
/// The name, with the scope in front if it is local.
fn get_full_name(scope: &str, name: &str) -> String {
    if name.starts_with('.') {
        format!("{scope}{name}")
    } else {
        name.to_string()
    }
}

/// A name table holds all labels and constants.
#[derive(Default)]
struct NameTable {
    entries: BTreeMap<String, NameEntry>,
    /// Constants that are being calculated, to find circles.
    active: RefCell<Vec<String>>,
}

/// A name entry belongs to one label or constant.
///
/// A constant is calculated only when it is needed, so it can use names that
/// are defined behind it.
struct NameEntry {
    value: Expression,
    address: i32,
    scope: String,
    path: PathBuf,
    line: usize,
}

impl NameTable {
    /// Add a label or constant.
    ///
    /// # Arguments
    /// * `name` - The full name.
    /// * `value` - The value.
    /// * `line` - The line that defines it.
    /// * `scope` - The label to which local names in the value belong.
    ///
    /// # Errors
    /// Fails if the name already exists.
    fn add_name(
        &mut self,
        name: String,
        value: Expression,
        line: &PlacedLine,
        scope: &str,
    ) -> Result<(), String> {
        if let Some(entry) = self.entries.get(&name) {
            return Err(format!(
                "{name} is already defined in {}:{}",
                entry.path.display(),
                entry.line
            ));
        }
        let entry = NameEntry {
            value,
            address: line.address,
            scope: scope.to_string(),
            path: line.path.clone(),
            line: line.number,
        };
        self.entries.insert(name, entry);
        Ok(())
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
    /// Fails if the name does not exist or its value needs itself.
    fn find_full_name(&self, name: &str) -> Result<i32, String> {
        let Some(entry) = self.entries.get(name) else {
            return Err(self.describe_missing_name(name));
        };
        if self.active.borrow().iter().any(|active| active == name) {
            return Err(format!("the value of {name} depends on itself"));
        }
        self.active.borrow_mut().push(name.to_string());
        let names = ScopedNames {
            table: self,
            scope: &entry.scope,
        };
        let value = entry.value.calculate(&names, entry.address);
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
    fn describe_missing_name(&self, name: &str) -> String {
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

/// Scoped names know to which label local names belong.
struct ScopedNames<'a> {
    table: &'a NameTable,
    scope: &'a str,
}

impl NameSource for ScopedNames<'_> {
    fn find_value(&self, name: &str) -> Result<i32, String> {
        self.table.find_full_name(&get_full_name(self.scope, name))
    }
}
