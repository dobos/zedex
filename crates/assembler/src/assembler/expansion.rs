//! Macros and repetitions: lines that are kept and inserted later.

use std::path::Path;
use std::rc::Rc;

use super::{Assembler, USE_SEPARATOR};
use crate::blocks::BlockKind;
use crate::lexer::Token;
use crate::macros::{Macro, MacroValues, SourceLine, insert_values};
use crate::messages::{MessageKind, Problem};
use crate::names::USE_MARK;

/// How deep macros and repetitions can be inside each other. More is probably
/// a macro that uses itself.
const NESTING_LIMIT: usize = 16;
/// How often lines can be repeated: more bytes do not fit into the memory.
const REPEAT_LIMIT: i32 = 0x10000;
/// How many lines and insertions a program can have. Repetitions inside each
/// other could otherwise fill the memory of the PC or take hours.
const LINE_LIMIT: usize = 1_000_000;

/// A collection receives the lines of a macro or a repetition.
pub struct Collection {
    kind: CollectionKind,
    lines: Vec<SourceLine>,
    /// Number of blocks around it.
    level: usize,
}

/// A collection kind tells what happens with the lines at the end.
pub enum CollectionKind {
    /// They become a macro with this name and these parameters.
    Macro(String, Vec<String>),
    /// They are inserted so many times, with the name of a counter.
    Repetition(i32, Option<String>),
}

impl Assembler<'_> {
    /// Begin a macro.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `parameters` - Its parameters.
    /// * `line` - The line.
    ///
    /// # Errors
    /// Fails if there is already a macro with this name.
    pub(super) fn begin_macro(
        &mut self,
        name: String,
        parameters: Vec<String>,
        line: usize,
    ) -> Result<(), Problem> {
        if self.macros.contains_key(&name) {
            return Err(MessageKind::RepeatedName
                .describe(format!("there is already a macro {name}")));
        }
        let kind = CollectionKind::Macro(name, parameters);
        self.begin_collection(kind, "macro", line);
        Ok(())
    }

    /// Begin a repetition.
    ///
    /// # Arguments
    /// * `count` - How often the lines are inserted.
    /// * `index` - Name of the counter, if there is one.
    /// * `line` - The line.
    ///
    /// # Errors
    /// Fails if the number is not possible.
    pub(super) fn begin_repetition(
        &mut self,
        count: i32,
        index: Option<String>,
        line: usize,
    ) -> Result<(), Problem> {
        if !(0..=REPEAT_LIMIT).contains(&count) {
            return Err(MessageKind::WrongRepetition
                .describe(format!("repeat cannot use {count}")));
        }
        let kind = CollectionKind::Repetition(count, index);
        self.begin_collection(kind, "repeat", line);
        Ok(())
    }

    /// Begin to collect lines.
    ///
    /// # Arguments
    /// * `kind` - What happens with them.
    /// * `word` - The word that begins the block.
    /// * `line` - The line.
    fn begin_collection(
        &mut self,
        kind: CollectionKind,
        word: &str,
        line: usize,
    ) {
        self.collection = Some(Collection {
            kind,
            lines: Vec::new(),
            level: self.blocks.count_blocks(),
        });
        self.blocks.open_block(BlockKind::Skipped, word, line);
    }

    /// Collect a line, and use all of them if it is the end.
    ///
    /// # Arguments
    /// * `line` - The line.
    /// * `depth` - How deep the file is included.
    ///
    /// # Errors
    /// Fails if the line cannot be split into tokens, if a block has a wrong
    /// end, or if the repetition is not possible.
    pub(super) fn collect_line(
        &mut self,
        mut line: SourceLine,
        depth: usize,
    ) -> Result<(), Problem> {
        // An error is reported here, and not again for each use.
        let tokens = std::mem::replace(&mut line.tokens, Ok(Vec::new()));
        let tokens = tokens?;
        let result = self.skip_line(&tokens, line.number);
        line.tokens = Ok(tokens);
        let Some(mut collection) = self.collection.take() else {
            return result;
        };
        if self.blocks.count_blocks() > collection.level {
            collection.lines.push(line);
            self.collection = Some(collection);
            return result;
        }
        let lines = collection.lines;
        match collection.kind {
            CollectionKind::Macro(name, parameters) => {
                self.macros
                    .insert(name, Rc::new(Macro { parameters, lines }));
                result
            }
            CollectionKind::Repetition(count, index) => {
                result?;
                for number in 0..count {
                    let mut values = MacroValues::new();
                    if let Some(index) = &index {
                        let number = Token::Number(number.to_string());
                        values.insert(index.clone(), vec![number]);
                    }
                    self.insert_lines(&lines, &values, depth)?;
                }
                Ok(())
            }
        }
    }

    /// Insert the lines of a macro.
    ///
    /// # Arguments
    /// * `path` - File of the line that uses it.
    /// * `line` - This line.
    /// * `name` - Name of the macro.
    /// * `values` - The operands behind the name.
    /// * `depth` - How deep the file is included.
    ///
    /// # Errors
    /// Fails if the operands do not fit or macros are too deep.
    ///
    /// # Details
    /// Errors in the lines themselves are reported with the line of the macro
    /// and the line that uses it.
    pub(super) fn insert_macro(
        &mut self,
        path: &Path,
        line: usize,
        name: &str,
        values: Vec<Vec<Token>>,
        depth: usize,
    ) -> Result<(), Problem> {
        let Some(inserted) = self.macros.get(name).cloned() else {
            return Err(MessageKind::UnknownWord
                .describe(format!("there is no macro {name}")));
        };
        let values = inserted.assign_values(name, values, &self.scope)?;
        let mut used_in = format!("used in {}:{line}", path.display());
        if !self.used_in.is_empty() {
            used_in += USE_SEPARATOR;
            used_in += &self.used_in;
        }
        let previous = std::mem::replace(&mut self.used_in, used_in.into());
        let result = self.insert_lines(&inserted.lines, &values, depth);
        self.used_in = previous;
        result
    }

    /// Insert collected lines at the current place.
    ///
    /// # Arguments
    /// * `lines` - The lines.
    /// * `values` - What takes the place of names in them.
    /// * `depth` - How deep the file is included.
    ///
    /// # Errors
    /// Fails if this is too deep or the program too long.
    ///
    /// # Details
    /// The lines get a scope of their own, so that they can have the same
    /// local labels each time.
    fn insert_lines(
        &mut self,
        lines: &[SourceLine],
        values: &MacroValues,
        depth: usize,
    ) -> Result<(), Problem> {
        if self.nesting == NESTING_LIMIT {
            return Err(MessageKind::NestedTooDeep.describe(format!(
                "macros and repetitions are more than {NESTING_LIMIT} levels \
                 deep; does a macro use itself?"
            )));
        }
        self.insertion_count += 1;
        if self.lines.len() + self.insertion_count > LINE_LIMIT {
            return Err(MessageKind::TooManyLines.describe(format!(
                "the program has more than {LINE_LIMIT} lines and insertions"
            )));
        }
        let count = self.use_counts.entry(self.scope.clone()).or_insert(0);
        *count += 1;
        let scope = format!("{}{USE_MARK}{count}", self.scope);
        let previous_scope = std::mem::replace(&mut self.scope, scope);
        self.nesting += 1;
        let outside = self.blocks.open_file();
        for line in lines {
            let mut line = line.clone();
            line.tokens = line.tokens.map(|line| insert_values(&line, values));
            let (path, number) = (line.path.clone(), line.number);
            if let Err(problem) = self.place_line(line, depth) {
                self.report_error(&path, number, problem);
            }
        }
        // All blocks are complete, or the lines would not have been collected.
        self.blocks.close_file(outside);
        self.nesting -= 1;
        self.scope = previous_scope;
        Ok(())
    }
}
