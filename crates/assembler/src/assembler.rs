//! From source files to machine code, in two passes.
//!
//! The first pass reads all lines and gives them their addresses. It does not
//! need the values of names for that, because the size of an instruction
//! never depends on them. After it, all labels are known, and the second pass
//! fills in the values.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use crate::blocks::{BlockKind, BlockStack};
use crate::expression::Expression;
use crate::instruction::{Part, ValueKind};
use crate::interface::Interface;
use crate::lexer::{Token, read_tokens};
use crate::names::{
    NameEntry, NameKind, NameTable, ScopedNames, get_full_name,
};
use crate::program::{
    Area, Image, Program, ProgramLine, ProgramPart, SourceError, Symbol,
};
use crate::sections::{MEMORY_SIZE, Section};
use crate::source::split_lines;
use crate::statement::{
    SectionSettings, Statement, find_block_word, find_end_word,
    get_statement_word, parse_field, parse_line,
};
use crate::timing::measure_time;

/// How deep files can include each other. More is probably a circle.
const INCLUDE_LIMIT: usize = 16;

/// A file reader returns the contents of a file.
pub type FileReader<'a> = &'a dyn Fn(&Path) -> io::Result<Vec<u8>>;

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
/// Fails with all errors that were found, in the order of files and lines.
pub fn assemble(
    path: &Path,
    read_file: FileReader,
) -> Result<Program, Vec<SourceError>> {
    let mut assembler = Assembler {
        read_file,
        files: BTreeSet::from([path.to_path_buf()]),
        lines: Vec::new(),
        names: NameTable::default(),
        exports: Vec::new(),
        errors: Vec::new(),
        sections: vec![Section::default()],
        section: 0,
        blocks: BlockStack::default(),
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
    /// Index of the section.
    section: usize,
    address: i32,
    scope: String,
    has_label: bool,
    content: Content,
}

/// The content of a line is what the second pass has to work on.
enum Content {
    /// Nothing.
    Empty,
    /// Instructions.
    Code(Vec<Vec<Part>>),
    /// Data.
    Data(Vec<Part>),
    /// The same value several times.
    Space(usize, Expression),
    /// Memory for variables, without any bytes.
    Reserved(usize),
    /// The name of a constant, in full.
    Constant(String),
    /// Bytes from a file.
    Binary(Vec<u8>),
    /// A condition that has to be true.
    Assertion(Expression),
}

impl Content {
    /// Get the size.
    ///
    /// # Returns
    /// The number of bytes.
    fn get_size(&self) -> usize {
        match self {
            Self::Empty | Self::Constant(_) | Self::Assertion(_) => 0,
            Self::Code(instructions) => {
                instructions.iter().flatten().map(Part::get_size).sum()
            }
            Self::Data(parts) => parts.iter().map(Part::get_size).sum(),
            Self::Space(size, _) | Self::Reserved(size) => *size,
            Self::Binary(bytes) => bytes.len(),
        }
    }
}

/// An assembler holds everything that is known so far.
struct Assembler<'a> {
    read_file: FileReader<'a>,
    /// All files that were read.
    files: BTreeSet<PathBuf>,
    lines: Vec<PlacedLine>,
    names: NameTable,
    /// Names for other programs, with the file and line that say so.
    exports: Vec<(String, PathBuf, usize)>,
    errors: Vec<SourceError>,
    /// All sections. The first one has no name.
    sections: Vec<Section>,
    /// Index of the current section.
    section: usize,
    blocks: BlockStack,
    /// The routine or label to which local names belong.
    scope: String,
}

/// The first pass.
impl Assembler<'_> {
    /// Report an error.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `line` - The line.
    /// * `message` - What is wrong.
    fn report_error(&mut self, path: &Path, line: usize, message: String) {
        self.errors.push(SourceError {
            path: path.to_path_buf(),
            line,
            message,
        });
    }

    /// Get the address of the next byte.
    ///
    /// # Returns
    /// The address in the current section.
    fn get_address(&self) -> i32 {
        self.sections[self.section].address
    }

    /// Place all lines of a file.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `contents` - Its contents.
    /// * `depth` - 1 for the main file, and 1 more for each `include`.
    fn place_file(&mut self, path: &Path, contents: &[u8], depth: usize) {
        let outside = self.blocks.open_file();
        for (index, text) in split_lines(contents).into_iter().enumerate() {
            let line = PlacedLine {
                path: path.to_path_buf(),
                number: index + 1,
                text: text.to_vec(),
                section: self.section,
                address: self.get_address(),
                scope: String::new(),
                has_label: false,
                content: Content::Empty,
            };
            if let Err(message) = self.place_line(line, depth) {
                self.report_error(path, index + 1, message);
            }
        }
        for block in self.blocks.close_file(outside) {
            let message = format!("this {} has no end", block.word);
            self.report_error(path, block.line, message);
        }
    }

    /// Place a line.
    ///
    /// # Arguments
    /// * `placed` - The line, still without its content.
    /// * `depth` - How deep the file is included.
    ///
    /// # Errors
    /// Fails if the line is wrong.
    fn place_line(
        &mut self,
        placed: PlacedLine,
        depth: usize,
    ) -> Result<(), String> {
        let tokens = read_tokens(&placed.text);
        if self.blocks.is_skipping() {
            // These lines may contain anything, but blocks are counted.
            self.skip_line(&tokens.unwrap_or_default(), placed.number)?;
            self.lines.push(placed);
            return Ok(());
        }
        let tokens = tokens?;
        let word = get_statement_word(&tokens);
        let is_field = self.blocks.find_struct().is_some()
            && !["IF", "ELSE", "END", "ASSERT"].contains(&word.as_str());
        if is_field {
            return self.place_field(placed, &tokens);
        }
        self.place_statement(placed, &tokens, depth)
    }

    /// Look for the beginning and the end of blocks in lines that are left
    /// out.
    ///
    /// # Arguments
    /// * `tokens` - Tokens of the line.
    /// * `line` - The line.
    ///
    /// # Errors
    /// Fails if `else` or `end` has no block, or not the right one.
    fn skip_line(
        &mut self,
        tokens: &[Token],
        line: usize,
    ) -> Result<(), String> {
        if let Some(word) = find_block_word(tokens) {
            self.blocks.open_block(BlockKind::Skipped, &word, line);
            return Ok(());
        }
        match get_statement_word(tokens).as_str() {
            "ELSE" => self.blocks.switch_condition(),
            "END" => self.end_block(find_end_word(tokens).as_deref()),
            _ => Ok(()),
        }
    }

    /// Place a line of a structure.
    ///
    /// # Arguments
    /// * `placed` - The line.
    /// * `tokens` - Its tokens.
    ///
    /// # Errors
    /// Fails if it is not a field.
    fn place_field(
        &mut self,
        mut placed: PlacedLine,
        tokens: &[Token],
    ) -> Result<(), String> {
        let field = parse_field(tokens)?;
        if let Some(field) = field {
            let size = self.calculate_now(&field.size)?;
            check_size(size)?;
            let Some(block) = self.blocks.find_struct() else {
                return Ok(());
            };
            let BlockKind::Struct { name, offset, .. } = &mut block.kind else {
                return Ok(());
            };
            let field_offset = *offset;
            *offset += size;
            if let Some(field_name) = field.name {
                let name = format!("{name}.{field_name}");
                let value = Expression::Number(field_offset);
                self.add_name(&placed, &name, NameKind::Field, value)?;
                placed.content = Content::Constant(name);
            }
        }
        self.lines.push(placed);
        Ok(())
    }

    /// Place a line that is not part of a structure.
    ///
    /// # Arguments
    /// * `placed` - The line, still without its content.
    /// * `tokens` - Its tokens.
    /// * `depth` - How deep the file is included.
    ///
    /// # Errors
    /// Fails if the line is wrong.
    fn place_statement(
        &mut self,
        mut placed: PlacedLine,
        tokens: &[Token],
        depth: usize,
    ) -> Result<(), String> {
        let line = parse_line(tokens);
        let label = match &line.label {
            Some(label) => self.place_label(&mut placed, label),
            None => Ok(()),
        };
        placed.scope.clone_from(&self.scope);
        let count = self.blocks.count_blocks();
        let mut included = None;
        let result = line.statement.and_then(|statement| {
            self.place_content(&mut placed, statement, depth, &mut included)
        });
        if result.is_err()
            && let Some(word) = find_block_word(tokens)
            && self.blocks.count_blocks() == count
        {
            // Without this block, its end would be reported too.
            let kind = match word.as_str() {
                "IF" | "PROC" => BlockKind::Condition {
                    is_active: true,
                    has_else: false,
                },
                _ => BlockKind::Skipped,
            };
            self.blocks.open_block(kind, &word, placed.number);
        }
        // A wrong statement is more important than a wrong label.
        placed.content = result?;
        label?;

        let size = placed.content.get_size();
        let section = &mut self.sections[placed.section];
        section.advance(size, &placed.path, placed.number);
        self.lines.push(placed);
        if let Some((path, contents)) = included {
            self.place_file(&path, &contents, depth + 1);
        }
        Ok(())
    }

    /// Define the label of a line.
    ///
    /// # Arguments
    /// * `placed` - The line.
    /// * `label` - The label as it was written.
    ///
    /// # Errors
    /// Fails if the name already exists.
    ///
    /// # Details
    /// In a routine, all local labels belong to the routine, also behind
    /// another label.
    fn place_label(
        &mut self,
        placed: &mut PlacedLine,
        label: &str,
    ) -> Result<(), String> {
        let is_local = label.starts_with('.');
        if !is_local && self.blocks.find_routine().is_none() {
            self.scope = label.to_string();
        }
        placed.has_label = true;
        let value = Expression::Number(placed.address);
        self.add_name(placed, label, NameKind::Label, value)
    }

    /// Add a name that has a value.
    ///
    /// # Arguments
    /// * `placed` - The line that defines it.
    /// * `name` - The name as it was written.
    /// * `kind` - What it stands for.
    /// * `value` - Its value.
    ///
    /// # Errors
    /// Fails if the name already exists.
    fn add_name(
        &mut self,
        placed: &PlacedLine,
        name: &str,
        kind: NameKind,
        value: Expression,
    ) -> Result<(), String> {
        let entry = self.build_entry(placed, name, kind, Some(value));
        self.names.add_name(get_full_name(&self.scope, name), entry)
    }

    /// Build the entry of a name.
    ///
    /// # Arguments
    /// * `placed` - The line that defines it.
    /// * `name` - The name as it was written.
    /// * `kind` - What it stands for.
    /// * `value` - Its value, if it has one.
    ///
    /// # Returns
    /// The entry, without registers.
    fn build_entry(
        &self,
        placed: &PlacedLine,
        name: &str,
        kind: NameKind,
        value: Option<Expression>,
    ) -> NameEntry {
        NameEntry {
            kind,
            value,
            address: placed.address,
            scope: self.scope.clone(),
            is_local: name.starts_with('.'),
            interface: Interface::default(),
            path: placed.path.clone(),
            line: placed.number,
        }
    }

    /// Carry out what a statement asks for.
    ///
    /// # Arguments
    /// * `placed` - The line. Its address changes with `org`.
    /// * `statement` - The statement.
    /// * `depth` - How deep the file is included.
    /// * `included` - Receives the path and contents of another source file.
    ///
    /// # Returns
    /// What is left for the second pass.
    ///
    /// # Errors
    /// Fails if the statement is not possible here.
    fn place_content(
        &mut self,
        placed: &mut PlacedLine,
        statement: Statement,
        depth: usize,
        included: &mut Option<(PathBuf, Vec<u8>)>,
    ) -> Result<Content, String> {
        let content = match statement {
            Statement::Empty => Content::Empty,
            Statement::Code(instructions) => Content::Code(instructions),
            Statement::Data(parts) => Content::Data(parts),
            Statement::Space(size, value) => {
                let size = self.calculate_now(&size)?;
                check_size(size)?;
                let is_reserved = self.sections[self.section].is_reserved;
                if is_reserved && value.is_some() {
                    return Err(self.describe_reserved_section());
                }
                build_space(size, value)
            }
            Statement::Align(step) => {
                let step = self.calculate_now(&step)?;
                if !(1..=MEMORY_SIZE).contains(&step) {
                    return Err(format!("align cannot use {step}"));
                }
                build_space((-self.get_address()).rem_euclid(step), None)
            }
            Statement::PadTo(address) => {
                let address = self.calculate_now(&address)?;
                self.build_padding(address)?
            }
            Statement::Origin(address) => {
                let address = self.calculate_now(&address)?;
                self.sections[self.section].set_address(address)?;
                placed.address = address;
                Content::Empty
            }
            Statement::Section(name, settings) => {
                self.switch_section(placed, name, settings)?;
                Content::Empty
            }
            Statement::Routine(name, interface) => {
                self.begin_routine(placed, name, interface)?;
                Content::Empty
            }
            Statement::Struct(name, start) => {
                self.begin_struct(placed, name, &start)?;
                Content::Empty
            }
            Statement::If(condition) => {
                let kind = BlockKind::Condition {
                    is_active: self.calculate_now(&condition)? != 0,
                    has_else: false,
                };
                self.blocks.open_block(kind, "if", placed.number);
                Content::Empty
            }
            Statement::Else => {
                self.blocks.switch_condition()?;
                Content::Empty
            }
            Statement::End(word) => {
                self.end_block(word.as_deref())?;
                Content::Empty
            }
            Statement::Assert(condition) => Content::Assertion(condition),
            Statement::Constant(name, value) => {
                self.add_name(placed, &name, NameKind::Constant, value)?;
                Content::Constant(get_full_name(&self.scope, &name))
            }
            Statement::External(name, address, interface) => {
                let kind = NameKind::External;
                let mut entry =
                    self.build_entry(placed, &name, kind, Some(address));
                entry.interface = interface;
                self.names.add_name(name.clone(), entry)?;
                Content::Constant(name)
            }
            Statement::Export(name, statement) => {
                let content = match statement {
                    Some(statement) => {
                        self.place_content(placed, *statement, depth, included)?
                    }
                    None => Content::Empty,
                };
                let path = placed.path.clone();
                self.exports.push((name, path, placed.number));
                content
            }
            Statement::Include(name) => {
                if depth == INCLUDE_LIMIT {
                    return Err("too many files include each other".to_string());
                }
                *included = Some(self.read_other_file(&placed.path, &name)?);
                Content::Empty
            }
            Statement::IncludeBinary(name) => {
                Content::Binary(self.read_other_file(&placed.path, &name)?.1)
            }
        };
        if !self.sections[self.section].is_reserved {
            return Ok(content);
        }
        match content {
            Content::Space(size, _) => Ok(Content::Reserved(size)),
            _ if content.get_size() > 0 => {
                Err(self.describe_reserved_section())
            }
            _ => Ok(content),
        }
    }

    /// Describe that the current section cannot hold bytes.
    ///
    /// # Returns
    /// The message.
    fn describe_reserved_section(&self) -> String {
        format!(
            "section {} only reserves memory; use space without a value",
            self.sections[self.section].name
        )
    }

    /// Build the bytes up to an address.
    ///
    /// # Arguments
    /// * `address` - Where the next line goes.
    ///
    /// # Returns
    /// The bytes.
    ///
    /// # Errors
    /// Fails if the address is not in this section or already behind.
    fn build_padding(&self, address: i32) -> Result<Content, String> {
        let section = &self.sections[self.section];
        if address > section.limit {
            return Err(format!(
                "0x{address:04X} is beyond the end of the section"
            ));
        }
        let size = address - section.address;
        if size < 0 {
            return Err(format!(
                "the code already goes to 0x{:04X}, {} bytes beyond \
                 0x{address:04X}",
                section.address, -size
            ));
        }
        Ok(build_space(size, None))
    }

    /// Switch to a section, and create it if this is its first line.
    ///
    /// # Arguments
    /// * `placed` - The line. It moves to the section.
    /// * `name` - Name of the section.
    /// * `settings` - The settings in its first line.
    ///
    /// # Errors
    /// Fails if a setting is wrong, or if this is not the first line and it
    /// has settings, or the other way round.
    fn switch_section(
        &mut self,
        placed: &mut PlacedLine,
        name: String,
        settings: Option<SectionSettings>,
    ) -> Result<(), String> {
        let index = self.sections.iter().position(|other| other.name == name);
        self.section = match (index, settings) {
            (Some(index), None) => index,
            (None, None) => {
                return Err(format!(
                    "the first line for section {name} needs start = ADDRESS \
                     and size = BYTES"
                ));
            }
            (_, Some(settings)) => {
                let start = self.calculate_now(&settings.start)?;
                let size = self.calculate_now(&settings.size)?;
                let is_possible = (0..MEMORY_SIZE).contains(&start)
                    && (1..=MEMORY_SIZE - start).contains(&size);
                if !is_possible {
                    return Err("a section must be between 0 and 0xFFFF and \
                                have a size"
                        .to_string());
                }
                let kind = NameKind::Section;
                let entry = self.build_entry(placed, &name, kind, None);
                self.names.add_name(name.clone(), entry)?;
                let mut section = Section::new(name, start, size);
                section.is_reserved = settings.is_reserved;
                section.file = settings.file;
                self.sections.push(section);
                self.sections.len() - 1
            }
        };
        placed.section = self.section;
        placed.address = self.get_address();
        Ok(())
    }

    /// Begin a routine.
    ///
    /// # Arguments
    /// * `placed` - The line.
    /// * `name` - Name of the routine.
    /// * `interface` - Its registers.
    ///
    /// # Errors
    /// Fails if the name exists or another routine has not ended.
    fn begin_routine(
        &mut self,
        placed: &mut PlacedLine,
        name: String,
        interface: Interface,
    ) -> Result<(), String> {
        if let Some(other) = self.blocks.find_routine() {
            return Err(format!(
                "the proc in line {} has not ended yet",
                other.line
            ));
        }
        let previous_scope = std::mem::replace(&mut self.scope, name.clone());
        let kind = BlockKind::Routine {
            name: name.clone(),
            start: placed.address,
            section: placed.section,
            previous_scope,
        };
        self.blocks.open_block(kind, "proc", placed.number);
        placed.has_label = true;
        placed.scope.clone_from(&name);
        let value = Expression::Number(placed.address);
        let mut entry =
            self.build_entry(placed, &name, NameKind::Routine, Some(value));
        entry.interface = interface;
        self.names.add_name(name, entry)
    }

    /// Begin a structure.
    ///
    /// # Arguments
    /// * `placed` - The line.
    /// * `name` - Name of the structure.
    /// * `start` - Offset of the first field.
    ///
    /// # Errors
    /// Fails if the name exists or the offset is not known yet.
    fn begin_struct(
        &mut self,
        placed: &PlacedLine,
        name: String,
        start: &Expression,
    ) -> Result<(), String> {
        let start = self.calculate_now(start)?;
        let entry = self.build_entry(placed, &name, NameKind::Struct, None);
        self.names.add_name(name.clone(), entry)?;
        let kind = BlockKind::Struct {
            name,
            start,
            offset: start,
        };
        self.blocks.open_block(kind, "struct", placed.number);
        Ok(())
    }

    /// End a block.
    ///
    /// # Arguments
    /// * `word` - The word behind `end`, if there is one.
    ///
    /// # Errors
    /// Fails if there is no block, if the word does not fit, or if a routine
    /// ends in another section.
    ///
    /// # Details
    /// If the word belongs to a block further outside, that block ends too.
    /// So a missing `end` is reported once, where it is noticed.
    fn end_block(&mut self, word: Option<&str>) -> Result<(), String> {
        let check = self.blocks.check_end(word);
        for _ in 0..self.blocks.count_ending(word) {
            let result = self.end_innermost_block();
            if check.is_ok() {
                result?;
            }
        }
        check
    }

    /// End the innermost block.
    ///
    /// # Errors
    /// Fails if there is no block, or if a routine ends in another section.
    fn end_innermost_block(&mut self) -> Result<(), String> {
        match self.blocks.close_block()?.kind {
            BlockKind::Routine {
                name,
                start,
                section,
                previous_scope,
            } => {
                self.scope = previous_scope;
                let size = self.get_address() - start;
                if section != self.section || size < 0 {
                    return Err(format!(
                        "proc {name} must end in the section where it \
                         begins, behind its first address"
                    ));
                }
                self.names.set_size(&name, size);
            }
            BlockKind::Struct {
                name,
                start,
                offset,
            } => self.names.set_size(&name, offset - start),
            BlockKind::Condition { .. } | BlockKind::Skipped => {}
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
        &mut self,
        path: &Path,
        name: &str,
    ) -> Result<(PathBuf, Vec<u8>), String> {
        let path = path.with_file_name("").join(name);
        let contents = (self.read_file)(&path).map_err(|error| {
            format!("{} cannot be read: {error}", path.display())
        })?;
        self.files.insert(path.clone());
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
            .calculate(&names, self.get_address())
            .map_err(|message| {
                format!("{message} (this value is needed before later lines)")
            })
    }
}

/// The second pass.
impl Assembler<'_> {
    /// Fill in all values.
    ///
    /// # Returns
    /// The program.
    ///
    /// # Errors
    /// Fails with all errors of both passes.
    fn finish(mut self) -> Result<Program, Vec<SourceError>> {
        for section in &self.sections {
            if !section.name.is_empty() {
                let size = section.end - section.start;
                self.names.set_size(&section.name, size);
            }
            if let Some((path, line)) = &section.overflow {
                self.errors.push(SourceError {
                    path: path.clone(),
                    line: *line,
                    message: section.describe_overflow(),
                });
            }
        }
        let mut lines = Vec::new();
        for placed in &self.lines {
            match placed.fill_values(&self.names) {
                Ok(line) => lines.push(line),
                Err(message) => self.errors.push(SourceError {
                    path: placed.path.clone(),
                    line: placed.number,
                    message,
                }),
            }
        }
        self.check_overlaps();
        self.check_exports();
        if !self.errors.is_empty() {
            self.errors.sort();
            return Err(self.errors);
        }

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
        Ok(Program {
            image: self.build_image(None, &lines),
            parts,
            names: self.build_symbols(),
            areas: self.build_areas(),
            lines,
            files: self.files,
        })
    }

    /// Check that no two lines need the same memory.
    ///
    /// # Details
    /// Sections with different files are not in memory at the same time, so
    /// each file is checked for itself.
    fn check_overlaps(&mut self) {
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
                self.errors.push(SourceError {
                    path: placed.path.clone(),
                    line: placed.number,
                    message: format!(
                        "this needs the same memory as {}:{}",
                        owner.path.display(),
                        owner.number
                    ),
                });
            }
        }
    }

    /// Check that all exported names exist and can be exported.
    fn check_exports(&mut self) {
        for (name, path, line) in &self.exports {
            let message = match self.names.get_entries().get(name) {
                None => self.names.describe_missing_name(name),
                Some(entry) if entry.value.is_none() => {
                    format!("{name} has no value, so it cannot be exported")
                }
                Some(_) => continue,
            };
            self.errors.push(SourceError {
                path: path.clone(),
                line: *line,
                message,
            });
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
            let start = used().map(|line| line.address).min();
            if let Some(start) = start {
                areas.push(Area {
                    name: section.name.clone(),
                    start,
                    end: section.end,
                });
            }
        }
        areas
    }
}

/// Check the size of reserved memory.
///
/// # Arguments
/// * `size` - The number of bytes.
///
/// # Errors
/// Fails if it is negative or larger than the memory.
fn check_size(size: i32) -> Result<(), String> {
    if (0..=MEMORY_SIZE).contains(&size) {
        Ok(())
    } else {
        Err(format!("{size} is not a possible size"))
    }
}

/// Build reserved bytes.
///
/// # Arguments
/// * `size` - How many.
/// * `value` - Their value, or nothing for 0.
///
/// # Returns
/// The content of the line.
fn build_space(size: i32, value: Option<Expression>) -> Content {
    Content::Space(size as usize, value.unwrap_or(Expression::Number(0)))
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
    /// Fails if a name is not defined, a value does not fit or an assertion
    /// is wrong.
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
            Content::Assertion(condition) => {
                if condition.calculate(&names, self.address)? == 0 {
                    let values =
                        condition.describe_comparison(&names, self.address);
                    return Err(match values {
                        Some(values) => {
                            format!("the condition is not true: {values}")
                        }
                        None => "the condition is not true".to_string(),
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
