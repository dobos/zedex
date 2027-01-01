//! The border between the general part of the compiler and the processors.

use std::fs;
use std::path::{Path, PathBuf};

/// Names that only the Z80 has. Single letters are missing, as they are also
/// found elsewhere.
const NAMES: [&str; 10] = [
    "AF", "BC", "DE", "HL", "IX", "IY", "SP", "CARRY", "IXH", "IXL",
];

/// List the source files outside of `target`.
///
/// # Arguments
/// * `directory` - Where to look.
///
/// # Returns
/// Their paths.
fn list_general_files(directory: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(directory).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    let paths = paths.filter(|path| !path.ends_with("src/target"));
    paths
        .flat_map(|path| match path.is_dir() {
            true => list_general_files(&path),
            false => vec![path],
        })
        .collect()
}

/// Verify that the general part never names a register. It asks `target`.
#[test]
fn verify_registers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = list_general_files(&root);
    assert!(files.len() > 30, "{} files", files.len());
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        for (index, line) in text.lines().enumerate() {
            // Comments can show what comes out.
            let code = line.split("//").next().unwrap();
            let mut words =
                code.split(|c: char| !c.is_alphanumeric() && c != '_');
            let found = words.find(|word| NAMES.contains(word));
            let place = format!("{}:{}", path.display(), index + 1);
            assert_eq!(found, None, "{place} names a register");
        }
    }
}
