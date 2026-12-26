//! What the assembler has to know before it can place the lines.
//!
//! Some choices depend on the whole program: whether a jump reaches its
//! target, whether anything uses an optional routine, and which texts are
//! stored at `strings`. But the addresses depend on these choices.
//!
//! So the assembler starts with a guess: all jumps are short, no optional
//! routine is used, and there are no texts. After both passes it compares the
//! guess with the program. If something is different, it corrects the choice
//! and starts again. A jump that has become long stays long, so this comes
//! to an end.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::Assembler;
use crate::expression::Expression;
use crate::names::ScopedNames;

/// How far `JR` reaches, counted from the instruction behind it.
const NEAR_DISTANCES: std::ops::RangeInclusive<i32> = -128..=127;
/// Size of `JR`.
const NEAR_JUMP_SIZE: i32 = 2;

/// A jump place tells jumps apart: the file, the line, and how often this line
/// was used before, because it can be in a macro.
pub type JumpPlace = (PathBuf, usize, usize);

/// The choices are what one attempt assumes about the whole program.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// Optional routines that are part of the program.
    pub used_routines: BTreeSet<String>,
    /// Jumps that need `JP`.
    pub far_jumps: BTreeSet<JumpPlace>,
    /// Texts that are stored at `strings`, as they are in memory.
    pub texts: Vec<Vec<u8>>,
}

/// A near jump is one that was placed as `JR`.
pub struct NearJump {
    /// Which jump it is.
    pub place: JumpPlace,
    /// Its address.
    pub address: i32,
    /// Where it goes.
    pub target: Expression,
    /// Label or routine to which local names belong.
    pub scope: String,
}

impl Assembler<'_> {
    /// Correct the choices after both passes.
    ///
    /// # Returns
    /// The choices for the next attempt, or nothing if all were right.
    pub(super) fn correct_choices(&self) -> Option<Choices> {
        let mut choices = self.choices.clone();
        let missed = self.names.list_missed();
        if !missed.is_empty() {
            // More code makes the distances larger, but not all of them, so
            // the jumps are chosen anew.
            choices.used_routines.extend(missed);
            choices.far_jumps.clear();
            return Some(choices);
        }
        if self.texts.has_place() {
            choices.texts = self.texts.list_texts();
        }
        for jump in &self.near_jumps {
            let names = ScopedNames {
                table: &self.names,
                scope: &jump.scope,
            };
            // A target that does not exist is reported as an error.
            let Ok(target) = jump.target.calculate(&names, jump.address) else {
                continue;
            };
            let distance = target.saturating_sub(jump.address + NEAR_JUMP_SIZE);
            if !NEAR_DISTANCES.contains(&distance) {
                choices.far_jumps.insert(jump.place.clone());
            }
        }
        (choices != self.choices).then_some(choices)
    }
}
