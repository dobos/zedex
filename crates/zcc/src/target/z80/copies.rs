//! The code for several bytes at once: structs and lists.
//!
//! **Copying** has the source in `HL` and the target in `DE`. `LDI` copies one
//! byte, and both go on by 1. `LDIR` repeats this as often as `BC` says:
//!
//! ```text
//! LD DE,a          3 bytes          LD DE,a          30 bytes
//! LD HL,b                           LD HL,b
//! LDI                               LD BC,30
//! LDI                               LDIR
//! LDI
//! ```
//!
//! **A string** in a hidden place is copied only up to its 0. The step before
//! has left in a variable how many bytes are not used, here of 20, where the 0
//! counts as one of them:
//!
//! ```text
//! LD DE,a
//! LD HL,b
//! LD B,(IX-3)      left
//! LD A,21
//! SUB B            20 - left + 1
//! LD C,A
//! LD B,0
//! LDIR
//! ```
//!
//! **Clearing** stores the 0 of `A` in each byte, or stores only the first one
//! and copies it to its neighbour, that one to the next, and so on:
//!
//! ```text
//! LD HL,a          2 bytes          LD HL,a          30 bytes
//! LD A,0                            LD D,H
//! LD (HL),A                         LD E,L
//! INC HL                            INC DE           one behind HL
//! LD (HL),A                         LD (HL),0
//!                                   LD BC,29
//!                                   LDIR
//! ```
//!
//! **Passing a struct by value** puts its bytes on the stack, in the same
//! order as in memory. The function uses them there, so they are copied only
//! once. `PUSH` goes downwards, so the last bytes come first. A larger struct
//! gets its place on the stack first and is copied then:
//!
//! ```text
//! LD HL,a+3        4 bytes          LD HL,-30        30 bytes
//! LD D,(HL)                         ADD HL,SP
//! DEC HL                            LD SP,HL
//! LD E,(HL)                         EX DE,HL
//! DEC HL                            LD HL,a
//! PUSH DE                           LD BC,30
//! LD D,(HL)                         LDIR
//! DEC HL
//! LD E,(HL)
//! PUSH DE
//! ```
//!
//! The stack only has words. So a struct with an odd size gets one more byte
//! at its end, which can be anything.
//!
//! The way on the left is faster, but its code grows with each byte. It is
//! used as long as it is at most twice as large, like the table of a `switch`.

use super::generator::Generator;
use super::instructions::RegisterName::{
    self, A, B, BC, C, D, DE, E, H, HL, L, SP,
};
use super::instructions::{Claim, Line, Operand, Operation};
use crate::intermediate::Value;

/// How many bytes are copied without `LDIR`.
const MAXIMUM_COPIED: i64 = 5;
/// How many bytes are cleared without `LDIR`.
const MAXIMUM_CLEARED: i64 = 9;
/// How many bytes go to the stack without `LDIR`.
const MAXIMUM_PUSHED: i64 = 8;
/// From how many words on it is better to calculate `SP` than to use `POP`.
const MINIMUM_DROPPED: i64 = 5;

impl Generator<'_> {
    /// Copy bytes.
    ///
    /// # Arguments
    /// * `size` - How many.
    /// * `target` - Where the first one goes.
    /// * `source` - Where it is.
    pub(super) fn copy_bytes(
        &mut self,
        size: i64,
        target: Value,
        source: Value,
    ) {
        self.load_words(source, target);
        self.add_moves(size);
    }

    /// Copy a string up to its 0.
    ///
    /// # Arguments
    /// * `size` - How many bytes its place has, at most 255.
    /// * `left` - How many of them are left, from the 0 on.
    /// * `target` - Where the first character goes.
    /// * `source` - Where it is.
    pub(super) fn copy_string(
        &mut self,
        size: i64,
        left: Value,
        target: Value,
        source: Value,
    ) {
        self.load_words(source, target);
        self.load_byte(B, left);
        self.assert_content(B, left);
        // For 255 bytes, this is 256 and becomes 0. The difference is right.
        self.load_byte(A, Value::Constant(size + 1));
        self.add(Operation::Subtract, [B.into()]);
        self.load(C, A);
        self.load(B, Operand::Number(0));
        self.lines.push(Line::Claim(Claim::Copies(size)));
        self.add(Operation::CopyBytes, []);
    }

    /// Copy bytes from `HL` to `DE`.
    ///
    /// # Arguments
    /// * `size` - How many.
    fn add_moves(&mut self, size: i64) {
        if size > MAXIMUM_COPIED {
            self.load(BC, Operand::Number(size));
            self.add(Operation::CopyBytes, []);
            return;
        }
        for _ in 0..size {
            self.add(Operation::CopyByte, []);
        }
    }

    /// Set bytes to 0.
    ///
    /// # Arguments
    /// * `size` - How many.
    /// * `address` - Where the first one is.
    pub(super) fn reset_bytes(&mut self, size: i64, address: Value) {
        self.load_word(HL, address);
        self.assert_content(HL, address);
        let zero = Operand::Number(0);
        if size > MAXIMUM_CLEARED {
            self.load(D, H);
            self.load(E, L);
            self.add(Operation::Increment, [DE.into()]);
            self.load(Operand::Pointed(HL), zero);
            self.load(BC, Operand::Number(size - 1));
            self.add(Operation::CopyBytes, []);
            return;
        }
        self.load(A, zero);
        for index in 0..size {
            if index > 0 {
                self.add(Operation::Increment, [HL.into()]);
            }
            self.load(Operand::Pointed(HL), A);
        }
    }

    /// Put bytes on the stack.
    ///
    /// # Arguments
    /// * `size` - How many. The stack gets one more if it is odd.
    /// * `source` - Where the first one is.
    pub(super) fn push_bytes(&mut self, size: i64, source: Value) {
        if size > MAXIMUM_PUSHED {
            self.load(HL, Operand::Number(-compute_padded_size(size)));
            self.add(Operation::Add, [HL.into(), SP.into()]);
            self.load(SP, HL);
            self.add(Operation::Exchange, [DE.into(), HL.into()]);
            // This does not need DE.
            self.load_word(HL, source);
            self.assert_content(HL, source);
            self.add_moves(size);
            return;
        }
        self.load_end(size, source);
        let mut left = size;
        while left > 0 {
            // The upper byte of the first word can be missing.
            let halves: &[RegisterName] =
                if left % 2 == 1 { &[E] } else { &[D, E] };
            for half in halves {
                if left < size {
                    self.add(Operation::Decrement, [HL.into()]);
                }
                self.load(*half, Operand::Pointed(HL));
                left -= 1;
            }
            self.add(Operation::Push, [DE.into()]);
        }
    }

    /// Load the address of the last one of some bytes into `HL`.
    ///
    /// # Arguments
    /// * `size` - How many there are.
    /// * `source` - Where the first one is.
    fn load_end(&mut self, size: i64, source: Value) {
        let distance = size - 1;
        let end = match source {
            Value::Constant(address) => Value::Constant(address + distance),
            Value::Address(item, first) => {
                Value::Address(item, first + distance)
            }
            Value::Variable(_) => source,
        };
        self.load_word(HL, end);
        self.assert_content(HL, end);
        if end == source && distance > 0 {
            self.load(DE, Operand::Number(distance));
            self.add(Operation::Add, [HL.into(), DE.into()]);
        }
    }

    /// Take the arguments of a call away from the stack.
    ///
    /// # Arguments
    /// * `count` - How many words they are.
    /// * `free` - The pairs without a result.
    /// * `has_flags` - Whether a flag has one. Then no other flag may change
    ///   either.
    pub(super) fn remove_words(
        &mut self,
        count: i64,
        free: &[RegisterName],
        has_flags: bool,
    ) {
        let can_exchange = free.contains(&HL) || free.contains(&DE);
        if count >= MINIMUM_DROPPED && can_exchange && !has_flags {
            // DE keeps a result of HL in between.
            let is_kept = !free.contains(&HL);
            if is_kept {
                self.add(Operation::Exchange, [DE.into(), HL.into()]);
            }
            self.load(HL, Operand::Number(2 * count));
            self.add(Operation::Add, [HL.into(), SP.into()]);
            self.load(SP, HL);
            if is_kept {
                self.add(Operation::Exchange, [DE.into(), HL.into()]);
            }
            return;
        }
        for _ in 0..count {
            match free.first() {
                Some(pair) => self.add(Operation::Pop, [(*pair).into()]),
                None => {
                    self.add(Operation::Increment, [SP.into()]);
                    self.add(Operation::Increment, [SP.into()]);
                }
            }
        }
    }
}

/// Round the size of a struct for the stack.
///
/// # Arguments
/// * `size` - How many bytes it has.
///
/// # Returns
/// The next even number.
pub(super) fn compute_padded_size(size: i64) -> i64 {
    size + size % 2
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_copies.rs"]
mod tests;
