//! The code for `switch`.
//!
//! There are two ways. For the cases 1, 2 and 5 of a `u8`:
//!
//! **Comparisons**, one after the other in the order of the source. The value
//! stays in `A`, since `CP` only changes the flags:
//!
//! ```text
//! LD A,(IX-1)
//! CP 1
//! JP Z,.case_1
//! CP 2
//! JP Z,.case_2
//! CP 5
//! JP Z,.case_5
//! JP .default
//! ```
//!
//! **A table** with the address of the block for each value from the smallest
//! to the largest case. Gaps have the address for all other values:
//!
//! ```text
//! LD A,(IX-1)
//! SUB 1            the smallest case is the first one in the table
//! CP 5             it has 5 addresses
//! JP NC,.default   also for values below 1, which are very large now
//! LD L,A
//! LD H,0
//! ADD HL,HL        an address has 2 bytes
//! LD DE,.table_1
//! ADD HL,DE
//! LD A,(HL)
//! INC HL
//! LD H,(HL)
//! LD L,A
//! JP (HL)
//! .table_1:
//! word .case_1, .case_2, .default, .default, .case_5
//! ```
//!
//! With a few cases, comparisons are faster and smaller. With many, the table
//! wins, because its time is always the same. `is_table_better` calculates
//! which one it is.
//!
//! A value with 16 bits is in `HL`. Its two bytes are compared separately, and
//! the upper one only if the lower one fits.

use super::generator::{Generator, name_block};
use super::instructions::RegisterName::{A, DE, H, HL, L};
use super::instructions::{Condition, Content, Line, Operand, Operation};
use crate::intermediate::{NumberType, Value};

/// How many addresses a table can have. So a place in it fits into 8 bits.
const MAXIMUM_RANGE: i64 = 256;
/// A table can be so many times as large as comparisons if it is faster.
const MAXIMUM_GROWTH: i64 = 2;

/// A cost is what code needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cost {
    /// T-states, for all cases and one other value together.
    time: i64,
    /// Bytes, without loading the value, which is the same for both ways.
    size: i64,
}

impl Generator<'_> {
    /// Go on with the block for a value.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `cases` - Values with their blocks.
    /// * `others` - The block for all other values.
    pub(super) fn select_block(
        &mut self,
        value: Value,
        cases: &[(i64, usize)],
        others: usize,
    ) {
        let kind = match value {
            Value::Variable(index) => self.function.variables[index].kind,
            Value::Constant(number) => {
                // Nothing is left to be decided.
                let mut cases = cases.iter();
                let found = cases.find(|(case, _)| *case == number);
                self.jump(None, found.map_or(others, |(_, block)| *block));
                return;
            }
            Value::Address(..) => unreachable!("an address has no cases"),
        };
        if is_table_better(kind, cases) {
            self.add_table(value, kind, cases, others);
        } else {
            self.add_comparisons(value, kind, cases);
            self.jump(None, others);
        }
    }

    /// Compare a value with one case after the other.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `kind` - Its type.
    /// * `cases` - Values with their blocks.
    fn add_comparisons(
        &mut self,
        value: Value,
        kind: NumberType,
        cases: &[(i64, usize)],
    ) {
        let is_byte = kind.get_size() == 1;
        if is_byte {
            self.load_byte(A, value);
        } else {
            self.load_word(HL, value);
        }
        for (number, block) in cases {
            let low = Operand::Number(number & 0xFF);
            if is_byte {
                self.assert_content(A, value);
                self.add(Operation::Compare, [low]);
                self.jump(Some(Condition::Zero), *block);
                continue;
            }
            self.assert_content(HL, value);
            let skip = self.name_label("skip");
            let not_zero = Operand::Condition(Condition::NotZero);
            self.load(A, L);
            self.add(Operation::Compare, [low]);
            let target = Operand::Label(skip.clone());
            self.add(Operation::JumpNear, [not_zero, target]);
            self.load(A, H);
            let high = Operand::Number(number >> 8 & 0xFF);
            self.add(Operation::Compare, [high]);
            self.jump(Some(Condition::Zero), *block);
            self.lines.push(Line::Label(skip));
        }
    }

    /// Go to the address that a table has for a value.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `kind` - Its type.
    /// * `cases` - Values with their blocks. There is one at least.
    /// * `others` - The block for all other values.
    fn add_table(
        &mut self,
        value: Value,
        kind: NumberType,
        cases: &[(i64, usize)],
        others: usize,
    ) {
        let (first, range) = find_range(cases);
        if kind.get_size() == 1 {
            self.load_byte(A, value);
            self.assert_content(A, value);
            if first != 0 {
                let first = Operand::Number(first & 0xFF);
                self.add(Operation::Subtract, [first]);
            }
        } else {
            self.load_word(HL, value);
            self.assert_content(HL, value);
            if first != 0 {
                self.load(DE, Operand::Number(-first & 0xFFFF));
                self.add(Operation::Add, [HL.into(), DE.into()]);
            }
            self.load(A, H);
            self.add(Operation::Or, [A.into()]);
            self.jump(Some(Condition::NotZero), others);
            self.load(A, L);
        }
        // Otherwise there is an address for each value of A.
        if range < MAXIMUM_RANGE {
            self.add(Operation::Compare, [Operand::Number(range)]);
            self.jump(Some(Condition::NoCarry), others);
        }
        if kind.get_size() == 1 {
            self.load(L, A);
            self.load(H, Operand::Number(0));
        }
        let table = self.name_label("table");
        self.add(Operation::Add, [HL.into(), HL.into()]);
        self.load(DE, Operand::Label(table.clone()));
        self.add(Operation::Add, [HL.into(), DE.into()]);
        self.load(A, Operand::Pointed(HL));
        let low = self.announce_work(A);
        self.add(Operation::Increment, [HL.into()]);
        self.load(H, Operand::Pointed(HL));
        self.assert_content(A, Content::Work(low));
        self.load(L, A);
        self.add(Operation::Jump, [Operand::Pointed(HL)]);
        let blocks = (first..first + range).map(|number| {
            let mut cases = cases.iter();
            let found = cases.find(|(case, _)| *case == number);
            let block = found.map_or(others, |(_, block)| *block);
            name_block(&self.function.blocks[block].name)
        });
        let blocks = blocks.collect();
        self.lines.push(Line::Table(table, blocks));
    }
}

/// Find the values that a table needs.
///
/// # Arguments
/// * `cases` - Values with their blocks. There is one at least.
///
/// # Returns
/// The smallest value, and how many there are from it to the largest one.
fn find_range(cases: &[(i64, usize)]) -> (i64, i64) {
    let numbers = cases.iter().map(|(number, _)| *number);
    let first = numbers.clone().min().expect("a case");
    let last = numbers.max().expect("a case");
    (first, last - first + 1)
}

/// Decide between a table and comparisons.
///
/// # Arguments
/// * `kind` - The type of the value.
/// * `cases` - Values with their blocks.
///
/// # Returns
/// True if a table is faster on average and not much larger. For the average,
/// all cases are equally frequent, and all other values together count as one
/// more.
fn is_table_better(kind: NumberType, cases: &[(i64, usize)]) -> bool {
    if cases.is_empty() {
        return false;
    }
    let (first, range) = find_range(cases);
    if range > MAXIMUM_RANGE {
        return false;
    }
    let count = cases.len() as i64;
    let compared = compute_comparisons(kind, count);
    let table = compute_table(kind, count, first, range);
    table.time < compared.time && table.size <= MAXIMUM_GROWTH * compared.size
}

/// Compute what comparisons need.
///
/// # Arguments
/// * `kind` - The type of the value.
/// * `count` - How many cases there are.
///
/// # Returns
/// Time and size.
fn compute_comparisons(kind: NumberType, count: i64) -> Cost {
    // JP takes the same time if it does not jump. With 16 bits, the lower byte
    // mostly differs already.
    let (missed, met, size) = match kind.get_size() {
        1 => (17, 17, 5),
        _ => (23, 39, 11),
    };
    let before = count * (count - 1) / 2;
    Cost {
        time: before * missed + count * met + count * missed + 10,
        size: count * size + 3,
    }
}

/// Compute what a table needs.
///
/// # Arguments
/// * `kind` - The type of the value.
/// * `count` - How many cases there are.
/// * `first` - The smallest one.
/// * `range` - How many addresses the table has.
///
/// # Returns
/// Time and size.
fn compute_table(kind: NumberType, count: i64, first: i64, range: i64) -> Cost {
    let is_byte = kind.get_size() == 1;
    let parts = [
        // From ADD HL,HL to JP (HL).
        (true, 60, 10),
        // LD L,A and LD H,0.
        (is_byte, 11, 3),
        // SUB
        (is_byte && first != 0, 7, 2),
        // LD DE and ADD HL,DE
        (!is_byte && first != 0, 21, 4),
        // LD A,H, OR A, JP NZ and LD A,L
        (!is_byte, 22, 6),
        // CP and JP NC
        (range < MAXIMUM_RANGE, 17, 5),
    ];
    let needed = parts.iter().filter(|(is_needed, ..)| *is_needed);
    let (time, size) =
        needed.fold((0, 0), |all, part| (all.0 + part.1, all.1 + part.2));
    Cost {
        time: time * (count + 1),
        size: size + 2 * range,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_switch.rs"]
mod tests;
