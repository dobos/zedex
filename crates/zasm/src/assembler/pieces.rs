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
//! With `place 0x0038, jump`, a piece that does not fit at its address goes to
//! a gap, too, and only a jump to it is at the address.
//!
//! For that, the sizes of all pieces have to be known. So the first attempt
//! puts them behind each other, only to measure them. The gaps are found
//! afterwards, see `choices`.

use super::choices::JumpPlace;
use super::{Assembler, Content, PlacedLine};
use crate::blocks::BlockKind;
use crate::expression::Expression;
use crate::messages::{MessageKind, Problem};
use crate::target::build_jump;

/// From this attempt on, a piece does not become smaller any more. Otherwise,
/// one with `align` could go back and forth between two gaps.
const PATIENCE: usize = 20;

/// A piece is a part of a section that has its own address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Index of the section.
    section: usize,
    /// True if the source says where it is.
    is_fixed: bool,
    /// Where its `place` is, if it has a fixed address but can move away.
    jump_place: Option<JumpPlace>,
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
    /// * `can_jump` - True if a jump is enough at the address.
    ///
    /// # Errors
    /// Fails if the address is not in the section, or if a piece or a jump is
    /// not possible here.
    pub(super) fn begin_piece(
        &mut self,
        placed: &mut PlacedLine,
        address: Option<&Expression>,
        can_jump: bool,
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
        if can_jump && self.sections[self.section].is_external {
            return Err(self.describe_external_section());
        }
        let outer = self.get_address();
        let address = match address {
            Some(address) => Some(self.calculate_now(address)?),
            None => None,
        };
        if let Some(address) = address {
            self.sections[self.section].set_address(address)?;
        }
        let jump_place = can_jump.then(|| self.build_jump_place(placed));
        let has_moved = jump_place
            .as_ref()
            .is_some_and(|place| self.choices.moved_places.contains(place));
        let fixed = address.filter(|_| !has_moved);
        let start =
            fixed.unwrap_or_else(|| self.find_piece_address(self.section));
        if has_moved {
            self.insert_jump(placed, start);
        }
        self.sections[self.section].address = start;
        placed.address = start;
        self.blocks.open_block(
            BlockKind::Piece { outer },
            "place",
            placed.number,
        );
        self.piece = Some(self.pieces.len());
        self.pieces.push(Piece {
            section: self.section,
            is_fixed: fixed.is_some(),
            jump_place: jump_place.filter(|_| !has_moved),
            start,
            size: 0,
        });
        Ok(())
    }

    /// Insert the jump to a piece that has moved.
    ///
    /// # Arguments
    /// * `placed` - The line with `place`.
    /// * `target` - Where the piece is now.
    ///
    /// # Details
    /// The jump is at the current address. It belongs to no piece, so others go
    /// around it.
    fn insert_jump(&mut self, placed: &PlacedLine, target: i32) {
        let content = Content::Code(vec![build_jump(target)]);
        let section = &mut self.sections[self.section];
        let address = section.address;
        section.advance(content.get_size(), &placed.path, placed.number);
        self.lines.push(PlacedLine {
            path: placed.path.clone(),
            number: placed.number,
            text: b"; a jump, as the lines below do not fit here".to_vec(),
            section: self.section,
            piece: None,
            address,
            scope: String::new(),
            has_label: false,
            content,
            macro_use: placed.macro_use.clone(),
            is_inserted: true,
            origin: None,
        });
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
            jump_place: None,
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
            if !self.pieces.iter().any(|piece| piece.section == section) {
                continue;
            }
            let mut taken = self.list_fixed_areas(section, &sizes);
            for (index, piece) in self.pieces.iter().enumerate() {
                if piece.section != section || piece.is_fixed {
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

    /// List the memory of a section that does not depend on gaps.
    ///
    /// # Arguments
    /// * `section` - Index of the section.
    /// * `sizes` - The size of each piece.
    ///
    /// # Returns
    /// Address and size of each line outside of pieces, and of each piece with
    /// a fixed address, in ascending order. Empty ones are left out.
    fn list_fixed_areas(
        &self,
        section: usize,
        sizes: &[i32],
    ) -> Vec<(i32, i32)> {
        let lines = self
            .lines
            .iter()
            .filter(|line| line.section == section && line.piece.is_none())
            .map(|line| (line.address, line.content.get_size() as i32));
        let pieces = self
            .pieces
            .iter()
            .zip(sizes)
            .filter(|(piece, _)| piece.section == section && piece.is_fixed)
            .map(|(piece, size)| (piece.start, *size));
        let mut areas: Vec<(i32, i32)> =
            lines.chain(pieces).filter(|(_, size)| *size > 0).collect();
        areas.sort_unstable();
        areas
    }

    /// List the pieces that do not fit at their address, but can move.
    ///
    /// # Returns
    /// Where the `place` of each is.
    ///
    /// # Details
    /// The room ends at the next line or piece with a fixed address, or with
    /// the section.
    pub(super) fn list_crowded_pieces(&self) -> Vec<JumpPlace> {
        let sizes: Vec<i32> =
            self.pieces.iter().map(|piece| piece.size).collect();
        let mut crowded = vec![];
        for piece in &self.pieces {
            let Some(place) = &piece.jump_place else {
                continue;
            };
            let limit = self.sections[piece.section].limit;
            let areas = self.list_fixed_areas(piece.section, &sizes);
            let next = areas.iter().find(|(start, _)| *start > piece.start);
            let end = next.map_or(limit, |(start, _)| *start);
            if piece.start + piece.size > end {
                crowded.push(place.clone());
            }
        }
        crowded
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
