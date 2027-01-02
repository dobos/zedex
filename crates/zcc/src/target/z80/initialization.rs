//! Instructions that set the variables in `extern` sections, without a table.
//!
//! **Nothing uses this at the moment.** The program gets `MEMORY_TABLE` and
//! calls `set_memory` from the library (D352). But for a few blocks,
//! instructions are shorter, and they need no stack:
//!
//! | | First block | Each further one |
//! |---|---|---|
//! | Instructions | 4 to 13 bytes | the same |
//! | Table | 57 bytes, 39 of them in `set_memory` | 6 bytes |
//!
//! So the optimizer could use them instead of the call one day.
//!
//! ```text
//! MEMORY_TABLE:                        LD HL,score
//!     word score, 0, 102               LD DE,score+1
//!     word lives, lives_values, 2      LD BC,101
//!     word 0, 0, 0                     LD (HL),0
//!                                      LDIR
//!                                      LD HL,(lives_values)
//!                                      LD (lives),HL
//! ```

use std::collections::BTreeMap;

use crate::intermediate::MemoryBlock;

/// List the instructions that set all blocks.
///
/// # Arguments
/// * `blocks` - The blocks.
/// * `names` - The names of the variables and of the values in the text for the
///   assembler.
///
/// # Returns
/// The instructions. They destroy `AF`, `BC`, `DE` and `HL`.
pub(super) fn list_initialization(
    blocks: &[MemoryBlock],
    names: &BTreeMap<&str, String>,
) -> Vec<String> {
    let lines = blocks.iter().flat_map(|block| {
        let first = &names[&*block.variables[0]];
        match &block.values {
            Some(values) => {
                list_copy_lines(first, &names[&**values], block.size)
            }
            None => list_clear_lines(first, block.size),
        }
    });
    lines.collect()
}

/// List the instructions that set a block to 0.
///
/// # Arguments
/// * `first` - The name of its first byte.
/// * `size` - How many bytes it has, at least 1.
///
/// # Returns
/// The instructions.
///
/// # Details
/// `LDIR` copies each byte to the one behind it, and the first one is 0. For
/// 1 byte, it would copy nothing, and 0 in `BC` stands for 65536.
fn list_clear_lines(first: &str, size: i64) -> Vec<String> {
    match size {
        1 => vec!["XOR A".to_string(), format!("LD ({first}),A")],
        2 => vec!["LD HL,0".to_string(), format!("LD ({first}),HL")],
        _ => vec![
            format!("LD HL,{first}"),
            format!("LD DE,{first}+1"),
            format!("LD BC,{}", size - 1),
            "LD (HL),0".to_string(),
            "LDIR".to_string(),
        ],
    }
}

/// List the instructions that copy the values of a block.
///
/// # Arguments
/// * `first` - The name of its first byte.
/// * `values` - The name of the values.
/// * `size` - How many bytes it has, at least 1.
///
/// # Returns
/// The instructions.
fn list_copy_lines(first: &str, values: &str, size: i64) -> Vec<String> {
    match size {
        1 => vec![format!("LD A,({values})"), format!("LD ({first}),A")],
        2 => vec![format!("LD HL,({values})"), format!("LD ({first}),HL")],
        _ => vec![
            format!("LD HL,{values}"),
            format!("LD DE,{first}"),
            format!("LD BC,{size}"),
            "LDIR".to_string(),
        ],
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_initialization.rs"]
mod tests;
