//! Tests of the search for files of libraries.

use super::*;

/// Create directories for a test.
///
/// # Arguments
/// * `name` - The directory of the test.
/// * `paths` - The directories in it.
///
/// # Returns
/// The outer directory.
fn create_directories(name: &str, paths: &[&str]) -> PathBuf {
    let outer = std::env::temp_dir();
    let outer = outer.join(format!("zcc_{name}_{}", std::process::id()));
    for path in paths {
        fs::create_dir_all(outer.join(path)).unwrap();
    }
    outer
}

/// Verify the order of the search, and what is said about wrong platforms.
#[test]
fn verify_order() {
    let paths = ["one/generic", "one/z80/spectrum48", "two"];
    let outer = create_directories("order", &paths);
    let libraries = [outer.join("one"), outer.join("two")];
    for (platform, expected) in [
        (None, "one/generic one two"),
        (Some("z80"), "one/z80 one/generic one two"),
        (
            Some("z80/spectrum48"),
            "one/z80/spectrum48 one/z80 one/generic one two",
        ),
    ] {
        let found = list_directories(&libraries, platform).unwrap();
        let found: Vec<_> = found
            .iter()
            .map(|path| path.strip_prefix(&outer).unwrap().to_str().unwrap())
            .collect();
        assert_eq!(found.join(" ").replace('\\', "/"), expected);
    }
    for platform in ["z80/spectrum", "", "/", "z80/", "../one", "z80/../z80"] {
        let error = list_directories(&libraries, Some(platform)).unwrap_err();
        let error = error.to_string();
        assert!(error.contains("there are z80, z80/spectrum48"), "{error}");
    }
    let error = list_directories(&libraries[1..], Some("z80")).unwrap_err();
    assert!(error.to_string().contains("needs a directory"), "{error}");
    fs::remove_dir_all(outer).unwrap();
}
