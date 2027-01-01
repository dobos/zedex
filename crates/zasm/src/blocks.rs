//! Blocks that begin with a word such as `proc` and end with `end`.

use crate::messages::{MessageKind, Problem};

/// A block kind tells what to do with the lines in a block and at its end.
pub enum BlockKind {
    /// A routine.
    Routine {
        /// The name.
        name: String,
        /// Address of its first byte.
        start: i32,
        /// Index of the section where it begins.
        section: usize,
        /// Label to which local names belonged before.
        previous_scope: String,
    },
    /// A structure.
    Struct {
        /// The name.
        name: String,
        /// Offset of the first field.
        start: i32,
        /// Offset of the next field.
        offset: i32,
    },
    /// A part of `if`.
    Condition {
        /// True if the lines of this part are used.
        is_active: bool,
        /// True behind `else`.
        has_else: bool,
    },
    /// A part of a section with its own address.
    Piece {
        /// Where the lines outside of it go on.
        outer: i32,
    },
    /// Lines that are not used at all.
    Skipped,
}

/// A block is still waiting for its `end`.
pub struct Block {
    /// What kind of block it is.
    pub kind: BlockKind,
    /// The word with which it began.
    pub word: String,
    /// The line with this word.
    pub line: usize,
}

/// A block stack holds all blocks that are still open, the innermost last.
#[derive(Default)]
pub struct BlockStack {
    blocks: Vec<Block>,
    /// Number of blocks that were open when the current file began. The file
    /// cannot end these.
    outside: usize,
}

impl BlockStack {
    /// Begin a block.
    ///
    /// # Arguments
    /// * `kind` - What kind of block it is.
    /// * `word` - The word with which it begins.
    /// * `line` - The line.
    pub fn open_block(&mut self, kind: BlockKind, word: &str, line: usize) {
        let word = word.to_ascii_lowercase();
        self.blocks.push(Block { kind, word, line });
    }

    /// End the innermost block.
    ///
    /// # Returns
    /// The block.
    ///
    /// # Errors
    /// Fails if this file has no open block.
    pub fn close_block(&mut self) -> Result<Block, Problem> {
        if self.blocks.len() <= self.outside {
            return Err(MessageKind::UnexpectedEnd
                .describe("there is no block that could end here"));
        }
        self.blocks.pop().ok_or_else(|| {
            MessageKind::UnexpectedEnd.describe("there is no block")
        })
    }

    /// Check whether the word behind `end` fits the innermost block.
    ///
    /// # Arguments
    /// * `word` - The word, if there is one.
    ///
    /// # Errors
    /// Fails if the block began with another word.
    pub fn check_end(&self, word: Option<&str>) -> Result<(), Problem> {
        match (word, self.blocks[self.outside..].last()) {
            (Some(word), Some(block))
                if !word.eq_ignore_ascii_case(&block.word) =>
            {
                Err(MessageKind::WrongEnd.describe(format!(
                    "end {word} is not possible here: the {} in line {} has \
                     not ended yet",
                    block.word, block.line
                )))
            }
            _ => Ok(()),
        }
    }

    /// Count the blocks that a line with `end` closes.
    ///
    /// # Arguments
    /// * `word` - The word behind `end`, if there is one.
    ///
    /// # Returns
    /// The number of blocks. It is more than one only if the word belongs to
    /// a block further outside, so the ends of the inner ones are missing.
    pub fn count_ending(&self, word: Option<&str>) -> usize {
        let Some(word) = word else {
            return 1;
        };
        self.blocks[self.outside..]
            .iter()
            .rev()
            .position(|block| word.eq_ignore_ascii_case(&block.word))
            .map_or(1, |position| position + 1)
    }

    /// Count the open blocks.
    ///
    /// # Returns
    /// The number of blocks.
    pub fn count_blocks(&self) -> usize {
        self.blocks.len()
    }

    /// Change to the other part of an `if`.
    ///
    /// # Errors
    /// Fails if the innermost block is not an `if` or already had an `else`.
    pub fn switch_condition(&mut self) -> Result<(), Problem> {
        let is_own = self.blocks.len() > self.outside;
        match self.blocks.last_mut().map(|block| &mut block.kind) {
            Some(BlockKind::Condition { has_else: true, .. }) if is_own => {
                Err(MessageKind::WrongElse
                    .describe("this if already has an else"))
            }
            Some(BlockKind::Condition {
                is_active,
                has_else,
            }) if is_own => {
                *is_active = !*is_active;
                *has_else = true;
                Ok(())
            }
            // An `if` inside of skipped lines.
            Some(BlockKind::Skipped) => Ok(()),
            _ => {
                Err(MessageKind::WrongElse
                    .describe("else needs an if before it"))
            }
        }
    }

    /// Check whether the current lines are left out.
    ///
    /// # Returns
    /// True if any block around them is not used.
    pub fn is_skipping(&self) -> bool {
        self.blocks.iter().any(|block| {
            matches!(
                block.kind,
                BlockKind::Skipped
                    | BlockKind::Condition {
                        is_active: false,
                        ..
                    }
            )
        })
    }

    /// Find the routine around the current line.
    ///
    /// # Returns
    /// The block, or nothing outside of routines.
    pub fn find_routine(&self) -> Option<&Block> {
        let is_routine =
            |block: &&Block| matches!(block.kind, BlockKind::Routine { .. });
        self.blocks.iter().rev().find(is_routine)
    }

    /// Find the part with its own address around the current line.
    ///
    /// # Returns
    /// The block, or nothing outside of such parts.
    pub fn find_piece(&self) -> Option<&Block> {
        let is_piece =
            |block: &&Block| matches!(block.kind, BlockKind::Piece { .. });
        self.blocks.iter().find(is_piece)
    }

    /// Find the structure around the current line.
    ///
    /// # Returns
    /// The block, or nothing outside of structures.
    pub fn find_struct(&mut self) -> Option<&mut Block> {
        let is_struct =
            |block: &&mut Block| matches!(block.kind, BlockKind::Struct { .. });
        self.blocks.iter_mut().rev().find(is_struct)
    }

    /// Begin a file.
    ///
    /// # Returns
    /// A number to give to `close_file`.
    pub fn open_file(&mut self) -> usize {
        std::mem::replace(&mut self.outside, self.blocks.len())
    }

    /// End a file.
    ///
    /// # Arguments
    /// * `outside` - The result of `open_file`.
    ///
    /// # Returns
    /// The blocks that the file did not end.
    pub fn close_file(&mut self, outside: usize) -> Vec<Block> {
        let blocks = self.blocks.split_off(self.outside);
        self.outside = outside;
        blocks
    }
}
