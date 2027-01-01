//! Lines of the source, from the debug files of the assembler.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// A source file is one of the files from which a program was made.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SourceFile {
    /// Its path as in the debug file.
    pub path: String,
    /// Where it was found on the computer of the emulator, if it was.
    pub location: Option<PathBuf>,
    /// Its lines, or nothing if it was not found.
    pub lines: Option<Vec<String>>,
}

impl SourceFile {
    /// Get the text of a line.
    ///
    /// # Arguments
    /// * `line` - The line, counted from 1.
    ///
    /// # Returns
    /// The text, or nothing if it is not known.
    pub fn get_text(&self, line: usize) -> Option<&str> {
        let lines = self.lines.as_ref()?;
        lines.get(line.checked_sub(1)?).map(String::as_str)
    }

    /// Check whether a name that the user has entered means this file.
    ///
    /// # Arguments
    /// * `name` - The name, which can lack directories at its beginning, or
    ///   have more of them than the debug file.
    ///
    /// # Returns
    /// True if it does.
    pub(super) fn is_named(&self, name: &str) -> bool {
        let name = Path::new(name.strip_prefix("./").unwrap_or(name));
        let path = Path::new(&self.path);
        path.ends_with(name) || name.ends_with(path)
    }
}

/// A line level says which lines are shown for code that a compiler wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineLevel {
    /// Those of the source that was compiled.
    #[default]
    Source,
    /// Those of the text that the compiler wrote for the assembler.
    Assembly,
}

/// Line code is the code of a line, with what is needed for stepping.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineCode {
    /// Number of the program to which the line belongs.
    pub(super) program: usize,
    /// Its addresses. If the line has several parts, only one of them.
    pub code: Range<u32>,
    /// Which line of which file it is, for code from a compiler. Nothing for
    /// a line of assembly.
    pub(super) statement: Option<[usize; 3]>,
}

impl LineCode {
    /// Check whether a use of a macro is in this line.
    ///
    /// # Arguments
    /// * `program` - Number of the program with the macro.
    /// * `range` - What the use has inserted, and its line.
    ///
    /// # Returns
    /// True if so. Always false for a line of assembly.
    pub(super) fn has_use(&self, program: usize, range: &LineRange) -> bool {
        self.statement == Some([program, range.file, range.line])
    }

    /// Check whether the machine has gone from this line to a new one.
    ///
    /// # Arguments
    /// * `other` - The line where it is now.
    /// * `address` - The address where it is now.
    ///
    /// # Returns
    /// True for another line. A line of assembly is also new if it begins
    /// again. In the source of a compiler, a line such as that of a `for` has
    /// code at several places, and between them it stays the same line.
    pub fn is_left_for(&self, other: &Self, address: u16) -> bool {
        if self.statement.is_some() && other.statement.is_some() {
            return self.statement != other.statement;
        }
        other.code.start == u32::from(address)
            || self.code != other.code
            || self.program != other.program
    }
}

/// A line range is the code that belongs to one line of the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LineRange {
    pub code: Range<u32>,
    /// Number of the file in the debug file.
    pub file: usize,
    pub line: usize,
    /// The first address of the routine, for code from a compiler and what
    /// that inserts.
    routine: Option<u32>,
}

/// A line layer has the lines of one level.
#[derive(Debug, Default, PartialEq, Eq)]
struct LineLayer {
    /// The lines with instructions.
    ranges: Vec<LineRange>,
    /// Index of the range that begins at an address.
    starts: BTreeMap<u32, usize>,
}

impl LineLayer {
    /// Add the code of a line.
    ///
    /// # Arguments
    /// * `range` - The line.
    fn add(&mut self, range: LineRange) {
        let start = range.code.start;
        self.starts.entry(start).or_insert(self.ranges.len());
        self.ranges.push(range);
    }

    /// Find the line to which an address belongs.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// The line, or nothing if there is none.
    fn find(&self, address: u32) -> Option<&LineRange> {
        let (_, index) = self.starts.range(..=address).next_back()?;
        let range = &self.ranges[*index];
        range.code.contains(&address).then_some(range)
    }
}

/// A line table connects the code of one program with its source.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct LineTable {
    /// The files with their numbers in the debug file.
    files: BTreeMap<usize, SourceFile>,
    /// The lines that the assembler has read.
    code: LineLayer,
    /// The lines of the compiler that wrote them.
    origins: LineLayer,
    /// The code that each use of a macro has inserted. For macros in macros,
    /// the outer one comes first.
    uses: Vec<LineRange>,
}

impl LineTable {
    /// Add a source file.
    ///
    /// # Arguments
    /// * `number` - Its number in the debug file.
    /// * `path` - Its path.
    pub(super) fn add_file(&mut self, number: usize, path: &str) {
        let file = SourceFile {
            path: path.to_string(),
            location: None,
            lines: None,
        };
        self.files.insert(number, file);
    }

    /// Add the code of a line.
    ///
    /// # Arguments
    /// * `code` - Its addresses.
    /// * `file` - Number of the file.
    /// * `line` - The line, counted from 1.
    ///
    /// # Returns
    /// Nothing if there is no such file.
    pub(super) fn add_code(
        &mut self,
        code: Range<u32>,
        file: usize,
        line: usize,
    ) -> Option<()> {
        self.files.get(&file)?;
        self.code.add(LineRange {
            code,
            file,
            line,
            routine: None,
        });
        Some(())
    }

    /// Add an instruction that belongs to a line of a compiler.
    ///
    /// # Arguments
    /// * `code` - Its addresses.
    /// * `file` - Number of the file.
    /// * `line` - The line, counted from 1.
    /// * `routine` - First address of the routine.
    ///
    /// # Returns
    /// Nothing if there is no such file.
    ///
    /// # Details
    /// Instructions of the same line that follow each other become one range.
    pub(super) fn add_origin(
        &mut self,
        code: Range<u32>,
        file: usize,
        line: usize,
        routine: Option<u32>,
    ) -> Option<()> {
        self.files.get(&file)?;
        let last = self.origins.ranges.last_mut().filter(|last| {
            last.code.end == code.start
                && (last.file, last.line) == (file, line)
                && last.routine == routine
        });
        match last {
            Some(last) => last.code.end = code.end,
            None => self.origins.add(LineRange {
                code,
                file,
                line,
                routine,
            }),
        }
        Some(())
    }

    /// Add the use of a macro.
    ///
    /// # Arguments
    /// * `code` - Addresses of the instructions that it has inserted.
    /// * `file` - Number of the file in which the macro is used.
    /// * `line` - The line, counted from 1.
    ///
    /// # Returns
    /// Nothing if there is no such file.
    pub(super) fn add_use(
        &mut self,
        code: Range<u32>,
        file: usize,
        line: usize,
    ) -> Option<()> {
        self.files.get(&file)?;
        let origin = self.origins.find(code.start);
        self.uses.push(LineRange {
            routine: origin.and_then(|range| range.routine),
            code,
            file,
            line,
        });
        Some(())
    }

    /// Get the source files.
    ///
    /// # Returns
    /// The files.
    pub(super) fn get_files(&self) -> impl Iterator<Item = &SourceFile> {
        self.files.values()
    }

    /// List the files with instructions, whose text is worth reading.
    ///
    /// # Returns
    /// Their paths as in the debug file.
    pub(super) fn list_paths(&self) -> Vec<&str> {
        let is_used = |number: &usize| {
            let lines = self.code.ranges.iter().chain(&self.origins.ranges);
            let mut ranges = lines.chain(&self.uses);
            ranges.any(|range| range.file == *number)
        };
        self.files
            .iter()
            .filter(|(number, _)| is_used(number))
            .map(|(_, file)| file.path.as_str())
            .collect()
    }

    /// Set the text of a file.
    ///
    /// # Arguments
    /// * `path` - Its path as in the debug file.
    /// * `text` - The text.
    pub(super) fn set_text(&mut self, path: &str, text: &str) {
        for file in self.files.values_mut().filter(|file| file.path == path) {
            file.lines = Some(text.lines().map(String::from).collect());
        }
    }

    /// Remember where a file was found.
    ///
    /// # Arguments
    /// * `path` - Its path as in the debug file.
    /// * `location` - Its path on this computer.
    pub(super) fn set_location(&mut self, path: &str, location: &Path) {
        for file in self.files.values_mut().filter(|file| file.path == path) {
            file.location = Some(location.to_path_buf());
        }
    }

    /// Find the line to which an address belongs.
    ///
    /// # Arguments
    /// * `address` - The address.
    /// * `level` - Which lines are wanted. If there are none for this
    ///   address, the others are taken.
    ///
    /// # Returns
    /// The file, the line, and whether it is one of a compiler.
    pub(super) fn find_line(
        &self,
        address: u32,
        level: LineLevel,
    ) -> Option<(&SourceFile, &LineRange, bool)> {
        let origin = || self.origins.find(address).map(|range| (range, true));
        let code = || self.code.find(address).map(|range| (range, false));
        let (range, is_origin) = match level {
            LineLevel::Source => origin().or_else(code),
            LineLevel::Assembly => code().or_else(origin),
        }?;
        Some((self.files.get(&range.file)?, range, is_origin))
    }

    /// Check whether a routine of a compiler has code in more than one line.
    ///
    /// # Arguments
    /// * `address` - An address in the routine.
    ///
    /// # Returns
    /// True if another line than that of the address can be reached.
    pub(super) fn has_other_line(&self, address: u32) -> bool {
        let Some(here) = self.origins.find(address) else {
            return false;
        };
        let mut ranges = self.origins.ranges.iter();
        ranges.any(|range| {
            range.routine == here.routine
                && (range.file, range.line) != (here.file, here.line)
        })
    }

    /// Check whether there are lines of assembly.
    ///
    /// # Returns
    /// False if a compiler has not written them.
    pub(super) fn has_code(&self) -> bool {
        !self.code.ranges.is_empty()
    }

    /// List the uses of macros that led to an address.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// The file of each use, and its line and all its code, the innermost
    /// one first.
    pub(super) fn list_uses(
        &self,
        address: u32,
    ) -> Vec<(&SourceFile, &LineRange)> {
        self.uses
            .iter()
            .rev()
            .filter(|range| range.code.contains(&address))
            .filter_map(|range| {
                let file = self.files.get(&range.file)?;
                Some((file, range))
            })
            .collect()
    }

    /// Find the code of a line, or of the next line that has some.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `line` - The line, counted from 1.
    ///
    /// # Returns
    /// The line that was found and where its code begins. There are several
    /// addresses if a macro or a repetition has inserted the line more than
    /// once. A line of a compiler has only the first one in each routine and
    /// in each copy of an inserted function: a `for` is reached once, and not
    /// in each round again.
    pub(super) fn find_code(
        &self,
        path: &str,
        line: usize,
    ) -> Option<(usize, Vec<u32>)> {
        let is_wanted = |range: &LineRange| {
            let file = self.files.get(&range.file);
            range.line >= line && file.is_some_and(|file| file.path == path)
        };
        // Each line with the number of uses that can be around it.
        let lines = || self.code.ranges.iter().chain(&self.origins.ranges);
        let lines = || lines().map(|range| (range, self.uses.len()));
        let uses = || self.uses.iter().enumerate();
        let uses = || uses().map(|(index, range)| (range, index));
        let ranges = || lines().chain(uses()).filter(|(r, _)| is_wanted(r));
        let found = ranges().map(|(range, _)| range.line).min()?;
        let mut starts = Vec::new();
        let mut routines = BTreeMap::new();
        for (range, count) in ranges().filter(|(r, _)| r.line == found) {
            let start = range.code.start;
            match range.routine {
                Some(routine) => {
                    let mut around = self.uses[..count].iter();
                    let copy = around.rposition(|r| r.code.contains(&start));
                    let first =
                        routines.entry((routine, copy)).or_insert(start);
                    *first = start.min(*first);
                }
                None => starts.push(start),
            }
        }
        starts.extend(routines.into_values());
        Some((found, starts))
    }
}
