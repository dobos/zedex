//! From source files to machine code, in two passes.
//!
//! The first pass reads all lines and gives them their addresses. It does not
//! need the values of names for that, because the size of an instruction
//! never depends on them. After it, all labels are known, and the second pass
//! fills in the values.
//!
//! This file has the first pass. `expansion` inserts macros and repetitions,
//! `texts` stores the texts of instructions, `pieces` looks for gaps between
//! fixed addresses, and `second_pass` completes the
//! program. A few statements need to know the whole program before the first
//! pass; `choices` explains how both passes are repeated for them.

mod choices;
mod expansion;
mod pieces;
mod second_pass;
mod texts;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::iter;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::blocks::{BlockKind, BlockStack};
use crate::expression::Expression;
use crate::interface::Interface;
use crate::lexer::{Token, read_tokens};
use crate::macros::{Macro, SourceLine};
use crate::messages::{MessageKind, Problem};
use crate::names::{
    NameEntry, NameKind, NameTable, ScopedNames, get_full_name,
};
use crate::part::{Jump, Part};
use crate::program::{MacroUse, Program, SourceMessage, VariableHome};
use crate::sections::Section;
use crate::source::split_lines;
use crate::statement::{
    SectionSettings, Statement, find_block_word, find_end_word,
    get_statement_word, parse_field, parse_line,
};
use crate::target::{FAR_JUMP_WARNING, MEMORY_SIZE};
use crate::text::TextForm;
use choices::{Choices, JumpPlace, NearJump};
use expansion::Collection;
use pieces::Piece;
use second_pass::Attempt;
use texts::TextPool;

/// How deep files can include each other. More is probably a circle.
const INCLUDE_LIMIT: usize = 16;
/// What separates the uses of macros in a message.
/// How often both passes are repeated. Normal programs need a few times.
const ATTEMPT_LIMIT: usize = 200;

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
///
/// # Details
/// Each file is read only once, so a change while the assembler works has no
/// effect.
pub fn assemble(
    path: &Path,
    read_file: FileReader,
) -> Result<Program, Vec<SourceMessage>> {
    let describe_error = |problem| {
        vec![SourceMessage {
            path: path.to_path_buf(),
            line: 0,
            problem,
        }]
    };
    let known: RefCell<BTreeMap<PathBuf, Vec<u8>>> = RefCell::default();
    let read_once = |path: &Path| {
        if let Some(contents) = known.borrow().get(path) {
            return Ok(contents.clone());
        }
        let contents = read_file(path)?;
        let mut known = known.borrow_mut();
        known.insert(path.to_path_buf(), contents.clone());
        Ok(contents)
    };
    let contents = read_once(path).map_err(|error| {
        describe_error(
            MessageKind::UnreadableFile
                .describe(format!("the file cannot be read: {error}")),
        )
    })?;
    let mut choices = Choices::default();
    for _ in 0..ATTEMPT_LIMIT {
        let mut assembler = Assembler::new(path, &read_once, choices);
        assembler.place_file(path, &contents, 1);
        choices = match assembler.finish() {
            Attempt::Complete(result) => return result,
            Attempt::Repeat(choices) => choices,
        };
        choices.attempts += 1;
    }
    Err(describe_error(MessageKind::UnsettledAddresses.describe(
        "the addresses do not settle; does an if depend on them?",
    )))
}

/// A placed line has an address, but perhaps names without a value.
struct PlacedLine {
    path: PathBuf,
    number: usize,
    text: Vec<u8>,
    /// Index of the section.
    section: usize,
    /// Index of the piece around it, if there is one.
    piece: Option<usize>,
    address: i32,
    scope: String,
    has_label: bool,
    content: Content,
    /// The use of the macro that led to this line.
    macro_use: Option<Rc<MacroUse>>,
    /// True if a macro or a repetition inserted it.
    is_inserted: bool,
    /// File and line in the source of a compiler.
    origin: Option<(PathBuf, usize)>,
}

/// An insertion is what follows a line although it is not written there.
enum Insertion {
    /// Another source file with its path and contents.
    File(PathBuf, Vec<u8>),
    /// A macro with its name and the operands behind it.
    Macro(String, Vec<Vec<Token>>),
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
    /// A type of a compiler.
    DebugType(i32, String),
    /// A variable of a compiler: its name, the number of its type, where it
    /// is, and the routine that alone knows it.
    DebugVariable(String, i32, VariableHome, Expression, Option<String>),
}

impl Content {
    /// Get the size.
    ///
    /// # Returns
    /// The number of bytes.
    fn get_size(&self) -> usize {
        match self {
            Self::Empty
            | Self::Constant(_)
            | Self::Assertion(_)
            | Self::DebugType(..)
            | Self::DebugVariable(..) => 0,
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
    macros: BTreeMap<String, Rc<Macro>>,
    /// The macro or repetition whose lines are being read.
    collection: Option<Collection>,
    /// Number of macros and repetitions around the current line.
    nesting: usize,
    /// How often lines were inserted.
    insertion_count: usize,
    /// How many macros and repetitions each scope has used.
    use_counts: BTreeMap<String, usize>,
    /// The use of the macro whose lines are being placed.
    macro_use: Option<Rc<MacroUse>>,
    texts: TextPool,
    /// How texts of instructions end in the current file.
    default_form: TextForm,
    /// Place in the source of a compiler.
    origin: Option<(PathBuf, usize)>,
    /// What this attempt assumes about the whole program.
    choices: Choices,
    near_jumps: Vec<NearJump>,
    /// How many jumps each line has placed.
    jump_counts: BTreeMap<(PathBuf, usize), usize>,
    /// The optional routine whose lines are being left out, and the number of
    /// blocks around it.
    left_out: Option<(String, usize)>,
    /// Names for other programs, with the file and line that say so.
    exports: Vec<(String, PathBuf, usize)>,
    errors: Vec<SourceMessage>,
    warnings: Vec<SourceMessage>,
    /// All sections. The first one has no name.
    sections: Vec<Section>,
    /// Index of the current section.
    section: usize,
    /// All parts of sections with an address of their own.
    pieces: Vec<Piece>,
    /// Index of the current one.
    piece: Option<usize>,
    blocks: BlockStack,
    /// The routine or label to which local names belong.
    scope: String,
}

/// Build a message.
///
/// # Arguments
/// * `path` - The file.
/// * `line` - The line.
/// * `macro_use` - The use of the macro that led to this line.
/// * `problem` - What is wrong.
///
/// # Returns
/// The message, with the uses at its end.
fn build_message(
    path: &Path,
    line: usize,
    macro_use: Option<&Rc<MacroUse>>,
    mut problem: Problem,
) -> SourceMessage {
    let uses: Vec<String> =
        iter::successors(macro_use, |inner| inner.outer.as_ref())
            .map(|used| {
                format!("used in {}:{}", used.path.display(), used.line)
            })
            .collect();
    match uses.as_slice() {
        [] => {}
        // A macro that uses itself would fill the screen.
        [first, second, _, .., last] => {
            problem.text += &format!(" ({first}, {second}, ..., {last})");
        }
        _ => problem.text += &format!(" ({})", uses.join(", ")),
    }
    SourceMessage {
        path: path.to_path_buf(),
        line,
        problem,
    }
}

/// The first pass.
impl<'a> Assembler<'a> {
    /// Create an assembler that has read nothing yet.
    ///
    /// # Arguments
    /// * `path` - The main source file.
    /// * `read_file` - Function that reads a file.
    /// * `choices` - What it assumes about the whole program.
    ///
    /// # Returns
    /// The assembler.
    fn new(path: &Path, read_file: FileReader<'a>, choices: Choices) -> Self {
        Self {
            read_file,
            files: BTreeSet::from([path.to_path_buf()]),
            lines: Vec::new(),
            names: NameTable::default(),
            macros: BTreeMap::new(),
            collection: None,
            nesting: 0,
            insertion_count: 0,
            use_counts: BTreeMap::new(),
            macro_use: None,
            texts: TextPool::default(),
            default_form: TextForm::Zero,
            origin: None,
            choices,
            near_jumps: Vec::new(),
            jump_counts: BTreeMap::new(),
            left_out: None,
            exports: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
            sections: vec![Section::default()],
            section: 0,
            pieces: Vec::new(),
            piece: None,
            blocks: BlockStack::default(),
            scope: String::new(),
        }
    }

    /// Report an error.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `line` - The line.
    /// * `problem` - What is wrong.
    fn report_error(&mut self, path: &Path, line: usize, problem: Problem) {
        self.errors.push(build_message(
            path,
            line,
            self.macro_use.as_ref(),
            problem,
        ));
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
        let form = std::mem::replace(&mut self.default_form, TextForm::Zero);
        let origin = self.origin.take();
        for (index, text) in split_lines(contents).into_iter().enumerate() {
            let line = SourceLine {
                path: path.to_path_buf(),
                number: index + 1,
                text: text.to_vec(),
                tokens: read_tokens(text),
            };
            if let Err(problem) = self.place_line(line, depth) {
                self.report_error(path, index + 1, problem);
            }
        }
        for block in self.blocks.close_file(outside) {
            let problem = MessageKind::MissingEnd
                .describe(format!("this {} has no end", block.word));
            self.report_error(path, block.line, problem);
        }
        // They can only belong to this file.
        self.collection = None;
        self.left_out = None;
        self.default_form = form;
        self.origin = origin;
    }

    /// Place a line.
    ///
    /// # Arguments
    /// * `line` - The line.
    /// * `depth` - How deep the file is included.
    ///
    /// # Errors
    /// Fails if the line is wrong.
    fn place_line(
        &mut self,
        line: SourceLine,
        depth: usize,
    ) -> Result<(), Problem> {
        let placed = PlacedLine {
            path: line.path.clone(),
            number: line.number,
            text: line.text.clone(),
            section: self.section,
            piece: self.piece,
            address: self.get_address(),
            scope: String::new(),
            has_label: false,
            content: Content::Empty,
            macro_use: self.macro_use.clone(),
            is_inserted: self.nesting > 0,
            origin: self.origin.clone(),
        };
        if self.collection.is_some() {
            self.lines.push(placed);
            return self.collect_line(line, depth);
        }
        if self.blocks.is_skipping() {
            // These lines may contain anything, but blocks are counted.
            let tokens = line.tokens.unwrap_or_default();
            self.skip_line(&tokens, placed.number)?;
            self.lines.push(placed);
            return Ok(());
        }
        let tokens = line.tokens?;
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
    ) -> Result<(), Problem> {
        if let Some((routine, _)) = &self.left_out
            && let [Token::Name(label), Token::Sign(":"), ..] = tokens
            && !label.starts_with('.')
        {
            self.names.add_left_out(label.clone(), routine)?;
        }
        if let Some(word) = find_block_word(tokens) {
            self.blocks.open_block(BlockKind::Skipped, &word, line);
            return Ok(());
        }
        let result = match get_statement_word(tokens).as_str() {
            "ELSE" => self.blocks.switch_condition(),
            "END" => self.end_block(find_end_word(tokens).as_deref()),
            _ => Ok(()),
        };
        let count = self.blocks.count_blocks();
        if self
            .left_out
            .as_ref()
            .is_some_and(|(_, level)| count <= *level)
        {
            self.left_out = None;
        }
        result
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
    ) -> Result<(), Problem> {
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
    ) -> Result<(), Problem> {
        let line = parse_line(tokens);
        let label = match &line.label {
            Some(label) => self.place_label(&mut placed, label),
            None => Ok(()),
        };
        placed.scope.clone_from(&self.scope);
        let count = self.blocks.count_blocks();
        let mut insertion = None;
        let result = line.statement.and_then(|statement| {
            self.place_content(&mut placed, statement, depth, &mut insertion)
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
        let (path, number) = (placed.path.clone(), placed.number);
        self.lines.push(placed);
        match insertion {
            None => Ok(()),
            Some(Insertion::File(path, contents)) => {
                self.place_file(&path, &contents, depth + 1);
                Ok(())
            }
            Some(Insertion::Macro(name, values)) => {
                self.insert_macro(&path, number, &name, values, depth)
            }
        }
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
    ) -> Result<(), Problem> {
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
    ) -> Result<(), Problem> {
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
    /// * `insertion` - Receives what has to be inserted behind the line.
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
        insertion: &mut Option<Insertion>,
    ) -> Result<Content, Problem> {
        let content = match statement {
            Statement::Empty => Content::Empty,
            Statement::Code(mut instructions) => {
                let parts = instructions.iter_mut().flatten();
                self.collect_texts(placed, parts)?;
                Content::Code(instructions)
            }
            Statement::Jump(jump) => self.place_jump(placed, jump),
            Statement::Strings => self.place_texts(placed.number)?,
            Statement::DefaultText(form) => {
                self.default_form = form;
                Content::Empty
            }
            Statement::Macro(name, parameters) => {
                self.begin_macro(name, parameters, placed.number)?;
                Content::Empty
            }
            Statement::Repeat(count, index) => {
                let count = self.calculate_now(&count)?;
                self.begin_repetition(count, index, placed.number)?;
                Content::Empty
            }
            Statement::SourcePlace(file, line) => {
                let line = usize::try_from(self.calculate_now(&line)?)
                    .map_err(|_| {
                        MessageKind::WrongLineNumber
                            .describe("a line number cannot be negative")
                    })?;
                let path = placed.path.with_file_name("").join(file);
                self.origin = Some((path, line));
                Content::Empty
            }
            Statement::DebugType(number, text) => {
                Content::DebugType(self.calculate_now(&number)?, text)
            }
            Statement::DebugVariable(name, kind, home, value) => {
                let kind = self.calculate_now(&kind)?;
                let block = self.blocks.find_routine();
                let routine = block.and_then(|block| match &block.kind {
                    BlockKind::Routine { name, .. } => Some(name.clone()),
                    _ => None,
                });
                Content::DebugVariable(name, kind, home, value, routine)
            }
            Statement::Unknown(word, values) => {
                if !self.macros.contains_key(&word) {
                    return Err(MessageKind::UnknownWord.describe(format!(
                        "there is no instruction, statement or macro {word}; \
                         a label needs a colon, and a macro must be defined \
                         before its first use"
                    )));
                }
                *insertion = Some(Insertion::Macro(word, values));
                Content::Empty
            }
            Statement::Optional(name, routine) => {
                if self.choices.used_routines.contains(&name) {
                    self.place_content(placed, *routine, depth, insertion)?
                } else {
                    let level = self.blocks.count_blocks();
                    let kind = BlockKind::Skipped;
                    self.blocks.open_block(kind, "proc", placed.number);
                    self.left_out = Some((name.clone(), level));
                    self.names.add_left_out(name.clone(), &name)?;
                    Content::Empty
                }
            }
            Statement::Data(parts) => Content::Data(parts),
            Statement::Space(size, value) => {
                let size = self.calculate_now(&size)?;
                check_size(size)?;
                let is_external = self.sections[self.section].is_external;
                if is_external && value.is_some() {
                    return Err(self.describe_external_section());
                }
                build_space(size, value)
            }
            Statement::Align(step) => {
                let step = self.calculate_now(&step)?;
                if !(1..=MEMORY_SIZE).contains(&step) {
                    return Err(MessageKind::WrongAlignment
                        .describe(format!("align cannot use {step}")));
                }
                build_space((-self.get_address()).rem_euclid(step), None)
            }
            Statement::PadTo(address) => {
                let address = self.calculate_now(&address)?;
                self.build_padding(address)?
            }
            Statement::Origin(address) => {
                self.verify_outside_piece("org")?;
                let address = self.calculate_now(&address)?;
                self.sections[self.section].set_address(address)?;
                placed.address = address;
                Content::Empty
            }
            Statement::Section(name, settings) => {
                self.verify_outside_piece("section")?;
                self.switch_section(placed, name, settings)?;
                Content::Empty
            }
            Statement::Routine(name, interface) => {
                self.begin_routine(placed, name, interface)?;
                Content::Empty
            }
            Statement::Place(address, can_jump) => {
                self.begin_piece(placed, address.as_ref(), can_jump)?;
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
                    Some(statement) => self
                        .place_content(placed, *statement, depth, insertion)?,
                    None => Content::Empty,
                };
                let path = placed.path.clone();
                self.exports.push((name, path, placed.number));
                content
            }
            Statement::Include(name) => {
                if depth == INCLUDE_LIMIT {
                    return Err(MessageKind::IncludedTooDeep
                        .describe("too many files include each other"));
                }
                let (path, contents) =
                    self.read_other_file(&placed.path, &name)?;
                *insertion = Some(Insertion::File(path, contents));
                Content::Empty
            }
            Statement::IncludeBinary(name) => {
                Content::Binary(self.read_other_file(&placed.path, &name)?.1)
            }
        };
        if !self.sections[self.section].is_external {
            return Ok(content);
        }
        match content {
            Content::Space(size, _) => Ok(Content::Reserved(size)),
            _ if content.get_size() > 0 => {
                Err(self.describe_external_section())
            }
            _ => Ok(content),
        }
    }

    /// Build what tells a line with a jump from all others.
    ///
    /// # Arguments
    /// * `placed` - The line. Each call counts as another use of it.
    ///
    /// # Returns
    /// The place of the jump.
    fn build_jump_place(&mut self, placed: &PlacedLine) -> JumpPlace {
        let line = (placed.path.clone(), placed.number);
        let count = self.jump_counts.entry(line).or_insert(0);
        let place = (placed.path.clone(), placed.number, *count);
        *count += 1;
        place
    }

    /// Choose the form of a jump.
    ///
    /// # Arguments
    /// * `placed` - The line.
    /// * `jump` - The jump.
    ///
    /// # Returns
    /// The content of the line.
    ///
    /// # Details
    /// There is a warning if the jump is long because of its distance.
    fn place_jump(&mut self, placed: &PlacedLine, jump: Jump) -> Content {
        let place = self.build_jump_place(placed);
        let Some(near) = jump.near else {
            return Content::Code(vec![jump.far]);
        };
        if self.choices.far_jumps.contains(&place) {
            self.warnings.push(build_message(
                &placed.path,
                placed.number,
                placed.macro_use.as_ref(),
                MessageKind::FarJump.describe(FAR_JUMP_WARNING),
            ));
            return Content::Code(vec![jump.far]);
        }
        self.near_jumps.push(NearJump {
            place,
            address: placed.address,
            target: jump.target,
            scope: self.scope.clone(),
        });
        Content::Code(vec![near])
    }

    /// Describe that the current section cannot hold bytes.
    ///
    /// # Returns
    /// The message.
    fn describe_external_section(&self) -> Problem {
        MessageKind::BytesInExternalSection.describe(format!(
            "section {} is extern, it has no bytes; use space without a value",
            self.sections[self.section].name
        ))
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
    fn build_padding(&self, address: i32) -> Result<Content, Problem> {
        let section = &self.sections[self.section];
        if address > section.limit {
            return Err(MessageKind::AddressOutsideSection.describe(format!(
                "0x{address:04X} is beyond the end of the section"
            )));
        }
        let size = address - section.address;
        if size < 0 {
            return Err(MessageKind::AddressBehind.describe(format!(
                "the code already goes to 0x{:04X}, {} bytes beyond \
                 0x{address:04X}",
                section.address, -size
            )));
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
    ) -> Result<(), Problem> {
        let index = self.sections.iter().position(|other| other.name == name);
        self.section = match (index, settings) {
            (Some(index), None) => index,
            (None, None) => {
                return Err(MessageKind::WrongSection.describe(format!(
                    "the first line for section {name} needs start = ADDRESS \
                     and size = BYTES"
                )));
            }
            (_, Some(settings)) => {
                let start = self.calculate_now(&settings.start)?;
                let size = self.calculate_now(&settings.size)?;
                let is_possible = (0..MEMORY_SIZE).contains(&start)
                    && (1..=MEMORY_SIZE - start).contains(&size);
                if !is_possible {
                    return Err(MessageKind::WrongSection.describe(
                        "a section must be between 0 and 0xFFFF and \
                         have a size",
                    ));
                }
                let kind = NameKind::Section;
                let entry = self.build_entry(placed, &name, kind, None);
                self.names.add_name(name.clone(), entry)?;
                let mut section = Section::new(name, start, size);
                section.is_external = settings.is_external;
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
    ) -> Result<(), Problem> {
        if let Some(other) = self.blocks.find_routine() {
            return Err(MessageKind::NestedRoutine.describe(format!(
                "the proc in line {} has not ended yet",
                other.line
            )));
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
    ) -> Result<(), Problem> {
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
    fn end_block(&mut self, word: Option<&str>) -> Result<(), Problem> {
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
    fn end_innermost_block(&mut self) -> Result<(), Problem> {
        match self.blocks.close_block()?.kind {
            BlockKind::Routine {
                name,
                start,
                section,
                previous_scope,
            } => {
                self.scope = previous_scope;
                self.origin = None;
                let size = self.get_address() - start;
                if section != self.section || size < 0 {
                    return Err(MessageKind::RoutineOutsideSection.describe(
                        format!(
                            "proc {name} must end in the section where it \
                             begins, behind its first address"
                        ),
                    ));
                }
                self.names.set_size(&name, size);
            }
            BlockKind::Struct {
                name,
                start,
                offset,
            } => self.names.set_size(&name, offset - start),
            BlockKind::Piece { outer } => self.end_piece(outer),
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
    ) -> Result<(PathBuf, Vec<u8>), Problem> {
        let path = path.with_file_name("").join(name);
        let contents = (self.read_file)(&path).map_err(|error| {
            MessageKind::UnreadableFile
                .describe(format!("{} cannot be read: {error}", path.display()))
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
    fn calculate_now(&self, expression: &Expression) -> Result<i32, Problem> {
        let names = ScopedNames {
            table: &self.names,
            scope: &self.scope,
        };
        expression.calculate(&names, self.get_address()).map_err(
            |mut problem| {
                problem.text += " (this value is needed before later lines)";
                problem
            },
        )
    }
}

/// Check the size of reserved memory.
///
/// # Arguments
/// * `size` - The number of bytes.
///
/// # Errors
/// Fails if it is negative or larger than the memory.
fn check_size(size: i32) -> Result<(), Problem> {
    if (0..=MEMORY_SIZE).contains(&size) {
        Ok(())
    } else {
        Err(MessageKind::WrongSize
            .describe(format!("{size} is not a possible size")))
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
