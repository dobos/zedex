//! Tape files, a drive that serves them, and the debugger command `tape`.
//!
//! `drive` does the work of the tape routines in the ROM, `profile` knows
//! what it needs from a ROM, and `tool` is the command with which the user
//! inserts tapes.

mod drive;
pub mod profile;
mod tool;

pub use drive::{RecordMode, TapeDrive};
pub use tool::TapeTool;

use zedex::platform::spectrum::tape::{TapeError, split_blocks};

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
        let blocks = split_blocks(bytes)?;
        Ok(Self {
            blocks: blocks.into_iter().map(<[u8]>::to_vec).collect(),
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
#[path = "../../../../../tests/unit/target/platform/spectrum/device/test_tape.rs"]
mod tests;
