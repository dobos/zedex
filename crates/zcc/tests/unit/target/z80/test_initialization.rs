//! Tests of the instructions that set variables without a table.

use std::collections::BTreeMap;

use super::*;

/// Build a block with one variable.
///
/// # Arguments
/// * `name` - The name of the variable.
/// * `size` - How many bytes it has.
/// * `values` - The name of its values, if it has any.
///
/// # Returns
/// The block.
fn build_block(name: &str, size: i64, values: Option<&str>) -> MemoryBlock {
    MemoryBlock {
        section: "RAM".to_string(),
        variables: vec![name.to_string()],
        size,
        values: values.map(ToString::to_string),
    }
}

/// Verify the instructions for each kind of block. `LDIR` is never used where
/// it would be wrong or longer.
#[test]
fn verify_instructions() {
    let names = [("a", "a_"), ("values.a", "values_a")];
    let names = names.map(|(name, new)| (name, new.to_string()));
    let names = BTreeMap::from(names);
    for (size, values, expected) in [
        (1, None, &["XOR A", "LD (a_),A"][..]),
        (2, None, &["LD HL,0", "LD (a_),HL"]),
        (
            3,
            None,
            &["LD HL,a_", "LD DE,a_+1", "LD BC,2", "LD (HL),0", "LDIR"],
        ),
        (1, Some("values.a"), &["LD A,(values_a)", "LD (a_),A"]),
        (2, Some("values.a"), &["LD HL,(values_a)", "LD (a_),HL"]),
        (
            3,
            Some("values.a"),
            &["LD HL,values_a", "LD DE,a_", "LD BC,3", "LDIR"],
        ),
    ] {
        let block = build_block("a", size, values);
        let found = list_initialization(&[block], &names);
        assert_eq!(found, expected, "{size}, {values:?}");
    }
}

/// Verify that several blocks are set one after the other.
#[test]
fn verify_order() {
    let names = ["a", "b"].map(|name| (name, format!("{name}_")));
    let blocks = [build_block("b", 1, None), build_block("a", 2, None)];
    let found = list_initialization(&blocks, &BTreeMap::from(names));
    assert_eq!(found, ["XOR A", "LD (b_),A", "LD HL,0", "LD (a_),HL"]);
    assert!(list_initialization(&[], &BTreeMap::new()).is_empty());
}
