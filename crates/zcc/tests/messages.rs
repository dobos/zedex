//! Tests of the numbers of errors and warnings.

use std::collections::BTreeSet;
use std::fs;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Verify that the manual lists exactly the numbers that exist.
#[test]
fn verify_manual() {
    let read_file = |path: &str| {
        fs::read_to_string(format!("{PROJECT}/{path}")).expect(path)
    };
    let source = read_file("crates/zcc/src/messages.rs");
    let numbers: BTreeSet<String> = source
        .lines()
        .filter_map(|line| line.strip_suffix(',')?.split_once(" = "))
        .filter_map(|(_, number)| number.parse().ok())
        .map(|number: u16| format!("C{number:04}"))
        .collect();
    assert!(numbers.contains("C0101"));

    let manual = read_file("docs/zcc-messages.md");
    let described: BTreeSet<String> = manual
        .lines()
        .filter_map(|line| line.strip_prefix("| `")?.split_once('`'))
        .map(|(number, _)| number.to_string())
        .collect();
    assert_eq!(numbers, described);
}
