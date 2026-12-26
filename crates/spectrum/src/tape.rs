//! Tape files, a drive that serves them, and the debugger command `tape`.
//!
//! `drive` does the work of the tape routines in the ROM, `profile` knows
//! where these are, and `tool` is the command with which the user inserts
//! tapes.

mod drive;
mod profile;
mod tool;

pub use drive::{RecordMode, TapeDrive};
pub use tool::TapeTool;

use std::error::Error;
use std::fmt;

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

/// A tape is a sequence of blocks with a position.
///
/// Each block begins with a byte for its kind, and ends with a checksum.
#[derive(Debug)]
pub struct Tape {
    blocks: Vec<Vec<u8>>,
    /// Number of blocks that were already read.
    position: usize,
}

impl Tape {
    /// Create a tape from the contents of a TAP file.
    ///
    /// # Arguments
    /// * `bytes` - Contents of the file: for each block its length in two
    ///   bytes, and then the block.
    ///
    /// # Returns
    /// The tape, at its start.
    ///
    /// # Errors
    /// Fails if the file is empty, cut off or of another format.
    ///
    /// # Details
    /// Checksums are left to the ROM, as on the real machine.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TapeError> {
        if bytes.starts_with(TZX_START) {
            return Err(TapeError::OtherFormat);
        }
        let mut blocks = Vec::new();
        let mut rest = bytes;
        while !rest.is_empty() {
            let error = TapeError::DamagedBlock(bytes.len() - rest.len());
            let (size, contents) = rest.split_first_chunk().ok_or(error)?;
            let size = usize::from(u16::from_le_bytes(*size));
            if size == 0 || size > contents.len() {
                return Err(error);
            }
            let (block, next) = contents.split_at(size);
            blocks.push(block.to_vec());
            rest = next;
        }
        if blocks.is_empty() {
            return Err(TapeError::Empty);
        }
        Ok(Self {
            blocks,
            position: 0,
        })
    }

    /// Read the next block.
    ///
    /// # Returns
    /// The block, or nothing at the end of the tape.
    fn read_block(&mut self) -> Option<&[u8]> {
        let block = self.blocks.get(self.position)?;
        self.position += 1;
        Some(block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify the blocks of a file.
    #[test]
    fn verify_blocks() {
        let mut tape = Tape::from_bytes(&[2, 0, 0, 0, 3, 0, 1, 2, 3]).unwrap();
        assert_eq!(tape.read_block(), Some(&[0, 0][..]));
        assert_eq!(tape.read_block(), Some(&[1, 2, 3][..]));
        assert_eq!(tape.read_block(), None);
        assert_eq!(tape.position, 2);
    }

    /// Verify that files which are not tapes are refused.
    #[test]
    fn verify_damaged_files() {
        let read_error = |bytes: &[u8]| Tape::from_bytes(bytes).unwrap_err();
        assert_eq!(read_error(&[]), TapeError::Empty);
        assert_eq!(read_error(b"ZXTape!\x1A"), TapeError::OtherFormat);
        assert_eq!(read_error(&[1]), TapeError::DamagedBlock(0));
        assert_eq!(read_error(&[0, 0]), TapeError::DamagedBlock(0));
        let cut_off = [2, 0, 0, 0, 3, 0, 1, 2];
        assert_eq!(read_error(&cut_off), TapeError::DamagedBlock(4));
    }
}
