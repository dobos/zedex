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

/// A line range is the code that belongs to one line of the source.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LineRange {
    code: Range<u32>,
    /// Number of the file in the debug file.
    file: usize,
    line: usize,
}

/// A line table connects the code of one program with its source.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct LineTable {
    /// The files with their numbers in the debug file.
    files: BTreeMap<usize, SourceFile>,
    /// The lines with instructions.
    ranges: Vec<LineRange>,
    /// Index of the range that begins at an address.
    starts: BTreeMap<u32, usize>,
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
        self.starts.entry(code.start).or_insert(self.ranges.len());
        self.ranges.push(LineRange { code, file, line });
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
        self.uses.push(LineRange { code, file, line });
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
            let mut ranges = self.ranges.iter().chain(&self.uses);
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
    ///
    /// # Returns
    /// File and line, and the code of the line.
    pub(super) fn find_line(
        &self,
        address: u32,
    ) -> Option<(&SourceFile, usize, &Range<u32>)> {
        let (_, index) = self.starts.range(..=address).next_back()?;
        let range = &self.ranges[*index];
        let file = self.files.get(&range.file)?;
        let is_inside = range.code.contains(&address);
        is_inside.then_some((file, range.line, &range.code))
    }

    /// List the uses of macros that led to an address.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// File and line of each use and all code of the use, the innermost one
    /// first.
    pub(super) fn list_uses(
        &self,
        address: u32,
    ) -> Vec<(&SourceFile, usize, &Range<u32>)> {
        self.uses
            .iter()
            .rev()
            .filter(|range| range.code.contains(&address))
            .filter_map(|range| {
                let file = self.files.get(&range.file)?;
                Some((file, range.line, &range.code))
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
    /// once.
    pub(super) fn find_code(
        &self,
        path: &str,
        line: usize,
    ) -> Option<(usize, Vec<u32>)> {
        let is_wanted = |range: &&LineRange| {
            let file = self.files.get(&range.file);
            range.line >= line && file.is_some_and(|file| file.path == path)
        };
        let ranges = || self.ranges.iter().chain(&self.uses).filter(is_wanted);
        let found = ranges().map(|range| range.line).min()?;
        let starts = ranges()
            .filter(|range| range.line == found)
            .map(|range| range.code.start)
            .collect();
        Some((found, starts))
    }
}
