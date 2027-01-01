//! Parts of a section with a fixed address, and others that go around them.
//!
//! ```text
//! place 0x0038             exactly here
//! proc on_interrupt
//!     ...
//! end place
//!
//! place                    wherever there is room in the section
//! proc print
//!     ...
//! end place
//! ```
//!
//! Each `place` is a *piece*. All lines outside of pieces follow each other
//! from the start of the section, as always. The pieces without an address get
//! the first gap that is large enough, in the order of the source.
//!
//! For that, the sizes of all pieces have to be known. So the first attempt
//! puts them behind each other, only to measure them. The gaps are found
//! afterwards, see `choices`.

use super::{Assembler, PlacedLine};
use crate::blocks::BlockKind;
use crate::expression::Expression;
use crate::messages::{MessageKind, Problem};

/// From this attempt on, a piece does not become smaller any more. Otherwise,
/// one with `align` could go back and forth between two gaps.
const PATIENCE: usize = 20;

/// A piece is a part of a section that has its own address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Index of the section.
    section: usize,
    /// True if the source says where it is.
    is_fixed: bool,
    /// Its first address in this attempt.
    start: i32,
    /// Its number of bytes.
    size: i32,
}

impl Assembler<'_> {
    /// Begin a piece.
    ///
    /// # Arguments
    /// * `placed` - The line. It moves to the address.
    /// * `address` - The address, or nothing if any is right.
    ///
    /// # Errors
    /// Fails if the address is not in the section, or if a piece is not
    /// possible here.
    pub(super) fn begin_piece(
        &mut self,
        placed: &mut PlacedLine,
        address: Option<&Expression>,
    ) -> Result<(), Problem> {
        if self.section == 0 {
            return Err(MessageKind::WrongPlace
                .describe("place needs a section in front of it"));
        }
        let routine = self.blocks.find_routine().map(|block| block.line);
        let around = routine.map(|line| ("proc", line)).or(self.find_piece());
        if let Some((word, line)) = around {
            return Err(MessageKind::WrongPlace.describe(format!(
                "place is not possible in the {word} in line {line}"
            )));
        }
        let outer = self.get_address();
        let start = match address {
            Some(address) => self.calculate_now(address)?,
            None => self.find_piece_address(self.section),
        };
        let section = &mut self.sections[self.section];
        if address.is_some() {
            section.set_address(start)?;
        } else {
            section.address = start;
        }
        placed.address = start;
        self.blocks.open_block(
            BlockKind::Piece { outer },
            "place",
            placed.number,
        );
        self.piece = Some(self.pieces.len());
        self.pieces.push(Piece {
            section: self.section,
            is_fixed: address.is_some(),
            start,
            size: 0,
        });
        Ok(())
    }

    /// End a piece.
    ///
    /// # Arguments
    /// * `outer` - Where the lines outside of pieces go on.
    pub(super) fn end_piece(&mut self, outer: i32) {
        let address = self.get_address();
        if let Some(index) = self.piece.take() {
            let piece = &mut self.pieces[index];
            piece.size = address - piece.start;
        }
        self.sections[self.section].address = outer;
    }

    /// Find the piece around the current line.
    ///
    /// # Returns
    /// The word and the line where it begins, or nothing.
    fn find_piece(&self) -> Option<(&'static str, usize)> {
        let block = self.blocks.find_piece()?;
        Some(("place", block.line))
    }

    /// Verify that a statement is not in a piece, which has one address.
    ///
    /// # Arguments
    /// * `word` - The statement.
    ///
    /// # Errors
    /// Fails if it is.
    pub(super) fn verify_outside_piece(
        &self,
        word: &str,
    ) -> Result<(), Problem> {
        match self.find_piece() {
            None => Ok(()),
            Some((_, line)) => Err(MessageKind::WrongPlace.describe(format!(
                "{word} is not possible in the place in line {line}"
            ))),
        }
    }

    /// Get the address for the next piece without a fixed one.
    ///
    /// # Arguments
    /// * `section` - Index of its section.
    ///
    /// # Returns
    /// The gap that was found after the previous attempt. In the first one,
    /// the end of the section.
    fn find_piece_address(&self, section: usize) -> i32 {
        let known = self.choices.places.get(self.pieces.len());
        known.map_or(self.sections[section].end, |(start, _)| *start)
    }

    /// Place bytes as a piece of their own, if the section has pieces.
    ///
    /// # Arguments
    /// * `line` - The line with the bytes. It moves to the address.
    ///
    /// # Returns
    /// True if it was done.
    pub(super) fn place_as_piece(&mut self, line: &mut PlacedLine) -> bool {
        let index = line.section;
        if !self.pieces.iter().any(|piece| piece.section == index) {
            return false;
        }
        let start = self.find_piece_address(index);
        let size = line.content.get_size();
        line.address = start;
        line.piece = Some(self.pieces.len());
        self.pieces.push(Piece {
            section: index,
            is_fixed: false,
            start,
            size: size as i32,
        });
        let section = &mut self.sections[index];
        let outer = std::mem::replace(&mut section.address, start);
        section.advance(size, &line.path, line.number);
        section.address = outer;
        true
    }

    /// Find a place for each piece, now that all sizes are known.
    ///
    /// # Returns
    /// Address and size of each piece, in the order of the source.
    pub(super) fn place_pieces(&self) -> Vec<(i32, i32)> {
        let known = &self.choices.places;
        let is_patient = self.choices.attempts < PATIENCE;
        let sizes = self.pieces.iter().enumerate().map(|(index, piece)| {
            let old = known.get(index).filter(|_| !is_patient);
            old.map_or(piece.size, |(_, size)| piece.size.max(*size))
        });
        let sizes: Vec<i32> = sizes.collect();
        let mut places = vec![];
        for (piece, size) in self.pieces.iter().zip(&sizes) {
            places.push((piece.start, *size));
        }
        for (section, area) in self.sections.iter().enumerate() {
            let is_here = |piece: &Piece| piece.section == section;
            if !self.pieces.iter().any(is_here) {
                continue;
            }
            let lines = self
                .lines
                .iter()
                .filter(|line| line.section == section && line.piece.is_none());
            let mut taken: Vec<(i32, i32)> = lines
                .map(|line| (line.address, line.content.get_size() as i32))
                .collect();
            let pieces = || self.pieces.iter().enumerate();
            let fixed = pieces().filter(|(_, p)| is_here(p) && p.is_fixed);
            taken.extend(fixed.map(|(index, _)| places[index]));
            taken.retain(|(_, size)| *size > 0);
            taken.sort_unstable();
            for (index, piece) in pieces() {
                if !is_here(piece) || piece.is_fixed {
                    continue;
                }
                let size = sizes[index];
                let start = find_gap(&taken, area.start, size);
                places[index].0 = start;
                if size > 0 {
                    let order = taken.partition_point(|(s, _)| *s < start);
                    taken.insert(order, (start, size));
                }
            }
        }
        places
    }
}

/// Find the first gap that is large enough.
///
/// # Arguments
/// * `taken` - Address and size of all that has its place already, in
///   ascending order.
/// * `start` - The first address that is possible.
/// * `size` - How many bytes are needed.
///
/// # Returns
/// The address. Behind everything, there is always room: whether the section
/// is large enough is checked later.
fn find_gap(taken: &[(i32, i32)], start: i32, size: i32) -> i32 {
    let mut address = start;
    for (other, other_size) in taken {
        if other - address >= size {
            break;
        }
        address = address.max(other + other_size);
    }
    address
}

#[cfg(test)]
#[path = "../../tests/unit/assembler/test_pieces.rs"]
mod tests;
