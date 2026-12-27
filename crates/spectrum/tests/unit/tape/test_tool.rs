//! Tests of the module `tool`.

use super::*;

/// Verify that names of the Spectrum become harmless file names.
#[test]
fn verify_file_names() {
    for (name, expected) in [
        ("level2", "level2"),
        ("my game", "my game"),
        ("a/b\\c:d", "a_b_c_d"),
        ("../x", "_._x"),
        ("--all", "_-all"),
        ("5£", "5_"),
        ("", "unnamed"),
    ] {
        assert_eq!(build_file_name(name), expected);
    }
}
