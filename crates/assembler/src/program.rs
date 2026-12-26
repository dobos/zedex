//! The result of the assembler.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;

use crate::interface::Interface;
use crate::names::NameKind;
use crate::timing::Time;

/// A source error tells what is wrong in which line.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
    /// All names. Local labels have the name of their label or routine in
    /// front: `print.next`.
    pub names: BTreeMap<String, Symbol>,
    /// The memory that each section uses.
    pub areas: Vec<Area>,
    /// The machine code, or nothing if there is none.
    pub image: Option<Image>,
    /// Sections with a file of their own, in the order of the source.
    pub parts: Vec<ProgramPart>,
    /// All files that were read.
    pub files: BTreeSet<PathBuf>,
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
    /// Time of the instructions. Data has none.
    pub time: Option<Time>,
    /// Value of a constant.
    pub value: Option<i32>,
}

/// A symbol is a name with its meaning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// What the name stands for.
    pub kind: NameKind,
    /// Its address or value.
    pub value: i32,
    /// Number of bytes, for a routine.
    pub size: Option<i32>,
    /// Registers of a routine.
    pub interface: Interface,
    /// True if other programs may use it.
    pub is_exported: bool,
}

/// An area is the memory that a section uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    /// Name of the section, or an empty text outside of all sections.
    pub name: String,
    /// The first address.
    pub start: i32,
    /// The address behind the last one.
    pub end: i32,
}

/// An image is a block of memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Address of the first byte.
    pub start: u16,
    /// The bytes.
    pub bytes: Vec<u8>,
}

/// A program part is loaded later, from a file of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramPart {
    /// Name of the file, without a directory.
    pub file: String,
    /// The machine code.
    pub image: Image,
}

impl Image {
    /// Find the addresses that this image shares with another one.
    ///
    /// # Arguments
    /// * `other` - The other image.
    ///
    /// # Returns
    /// The first address and the one behind the last, or nothing.
    pub fn find_overlap(&self, other: &Self) -> Option<(usize, usize)> {
        let get_end =
            |image: &Self| usize::from(image.start) + image.bytes.len();
        let start = usize::from(self.start.max(other.start));
        let end = get_end(self).min(get_end(other));
        (start < end).then_some((start, end))
    }
}
