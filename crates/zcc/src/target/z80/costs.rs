//! Which one of two ways needs fewer bytes on the Z80.
//!
//! The general part asks before it knows the instructions, so the numbers here
//! are measured. They belong to today's generator: when it writes shorter code,
//! they have to be measured again.
//!
//! **A string in a buffer or in pieces.** `print($"{name}: {n}")` works both
//! ways, see `checker::strings::costs`. The stack is known. For the program,
//! pieces need a hidden function, which has about 35 bytes more than the steps
//! that write a buffer, 45 more for each value that it loads from the block,
//! and 25 more for each piece that it writes. Without a value and a written
//! piece, there is no block, and both ways need the same. Measured with 28
//! strings, this is mostly less than 20 bytes wrong:
//!
//! | String | Estimated | Measured |
//! |---|---|---|
//! | `{n}` | 105 | 120 |
//! | `{n}{n}{n}` | 245 | 264 |
//! | `{name}!` with a `name` in the function | 80 | 80 |
//! | `{entry}` outside of functions | 60 | 72 |
//! | `{name}!` outside of functions | 0 | -3 |
//!
//! So most strings with numbers go to a buffer. Long ones with few values come
//! in pieces, and always those with nothing but what is outside of functions.
//!
//! **The code of a callback** has 6 bytes, `LD HL,name` and `JP produce_str`.
//! To call a function that writes it is about 10 bytes shorter than to write it
//! directly, and this function has 17 bytes itself.

use crate::target::StringNeeds;

/// How many bytes a hidden function with a block has more than the steps for a
/// buffer.
const FUNCTION_COST: i64 = 35;

/// How many bytes it has more for each value in the block.
const VALUE_COST: i64 = 45;

/// How many bytes it has more for each piece that it writes.
const WRITTEN_COST: i64 = 25;

/// Check whether a string needs less memory in a buffer than in pieces.
///
/// # Arguments
/// * `needs` - What the string needs.
///
/// # Returns
/// True if the stack that pieces save is not more than the program that they
/// cost. A byte counts the same in both (D300).
pub fn is_buffer_smaller(needs: &StringNeeds) -> bool {
    let program = match (needs.values, needs.written) {
        (0, 0) => 0,
        (values, written) => {
            FUNCTION_COST + VALUE_COST * values + WRITTEN_COST * written
        }
    };
    needs.size - needs.stored - needs.longest <= program
}

/// Check whether a function that writes callbacks makes a program shorter.
///
/// # Arguments
/// * `count` - How many callbacks for strings the program writes.
///
/// # Returns
/// False if there is only one: then its own code is shorter.
pub fn is_callback_function_shorter(count: usize) -> bool {
    count > 1
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_costs.rs"]
mod tests;
