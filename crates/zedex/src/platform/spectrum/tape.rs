//! The contents of a tape, and the TAP format for files with them.
//!
//! A tape has blocks. Each one begins with a byte for its kind and ends with a
//! checksum. In a TAP file, the length of a block stands before it. The ROM
//! saves a file as two blocks: a header, and the data.

use std::error::Error;
use std::fmt;

/// Kind of a block with a header.
pub const HEADER_KIND: u8 = 0;
/// Kind of a block with the data of a file.
pub const DATA_KIND: u8 = 0xFF;
/// Most bytes that a block can have without its kind and checksum. A TAP file
/// has 16 bits for the length of all.
pub const LARGEST_SIZE: u16 = 0xFFFF - 2;
/// Length of a header without the kind of its block and the checksum.
pub const HEADER_SIZE: usize = 17;
/// Length of the name in a header. Spaces fill it up.
pub const NAME_SIZE: usize = 10;

/// First bytes of a file in the TZX format.
const TZX_START: &[u8] = b"ZXTape!";

/// A tape error tells what is wrong with a tape file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapeError {
    /// The file has the TZX format.
    OtherFormat,
    /// The file has no blocks.
    Empty,
    /// The block that starts at this offset is incomplete.
    DamagedBlock(usize),
}

impl fmt::Display for TapeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherFormat => {
                write!(formatter, "TZX files are not supported, only TAP")
            }
            Self::Empty => write!(formatter, "the tape is empty"),
            Self::DamagedBlock(offset) => write!(
                formatter,
                "not a TAP file, or damaged: the block at byte {offset} \
                 (decimal) is incomplete"
            ),
        }
    }
}

impl Error for TapeError {}

/// A file kind tells what is in a file on a tape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// A BASIC program with its variables.
    Program,
    /// An array of numbers.
    NumberArray,
    /// An array of characters.
    CharacterArray,
    /// Bytes from the memory, such as machine code or a screen.
    Code,
}

/// A header describes the file whose data is in the next block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// What is in the file.
    pub kind: FileKind,
    /// Its name.
    pub name: [u8; NAME_SIZE],
    /// Length of the data.
    pub size: u16,
    /// Two values, which depend on the kind. For a program, the line where it
    /// starts and its length without variables; for code, first the address.
    pub parameters: [u16; 2],
}

impl Header {
    /// Create a header from its bytes.
    ///
    /// # Arguments
    /// * `bytes` - The block, without its kind and checksum.
    ///
    /// # Returns
    /// The header, or nothing if there is no such kind of file.
    pub fn from_bytes(bytes: &[u8; HEADER_SIZE]) -> Option<Self> {
        let [kind, rest @ ..] = bytes;
        let kind = match kind {
            0 => FileKind::Program,
            1 => FileKind::NumberArray,
            2 => FileKind::CharacterArray,
            3 => FileKind::Code,
            _ => return None,
        };
        let (name, numbers) = rest.split_first_chunk()?;
        let number =
            |index| u16::from_le_bytes([numbers[index], numbers[index + 1]]);
        Some(Self {
            kind,
            name: *name,
            size: number(0),
            parameters: [number(2), number(4)],
        })
    }

    /// Convert the header to bytes.
    ///
    /// # Returns
    /// The block, without its kind and checksum.
    pub fn to_bytes(&self) -> Vec<u8> {
        let [first, second] = self.parameters;
        let numbers = [self.size, first, second].map(u16::to_le_bytes);
        [&[self.kind as u8], &self.name[..], &numbers.concat()].concat()
    }
}

/// Add a block to the contents of a TAP file.
///
/// # Arguments
/// * `file` - The contents.
/// * `kind` - First byte of the block.
/// * `contents` - The other bytes, without the checksum. There are at most
///   `LARGEST_SIZE`.
pub fn add_block(file: &mut Vec<u8>, kind: u8, contents: &[u8]) {
    file.extend((contents.len() as u16 + 2).to_le_bytes());
    file.push(kind);
    file.extend(contents);
    file.push(contents.iter().fold(kind, |sum, byte| sum ^ byte));
}

/// Split the contents of a TAP file into its blocks.
///
/// # Arguments
/// * `file` - The contents.
///
/// # Returns
/// The blocks, each with its kind and checksum.
///
/// # Errors
/// Fails if the file is empty, cut off or of another format.
///
/// # Details
/// Checksums are left to the ROM, as on the real machine.
pub fn split_blocks(file: &[u8]) -> Result<Vec<&[u8]>, TapeError> {
    if file.starts_with(TZX_START) {
        return Err(TapeError::OtherFormat);
    }
    let mut blocks = Vec::new();
    let mut rest = file;
    while !rest.is_empty() {
        let error = TapeError::DamagedBlock(file.len() - rest.len());
        let (size, contents) = rest.split_first_chunk().ok_or(error)?;
        let size = usize::from(u16::from_le_bytes(*size));
        if size == 0 || size > contents.len() {
            return Err(error);
        }
        let (block, next) = contents.split_at(size);
        blocks.push(block);
        rest = next;
    }
    if blocks.is_empty() {
        return Err(TapeError::Empty);
    }
    Ok(blocks)
}

#[cfg(test)]
#[path = "../../../tests/unit/platform/spectrum/test_tape.rs"]
mod tests;
