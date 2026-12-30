//! Tests of the module `commands`.

use super::*;

/// Verify where the value begins that `set` gets.
#[test]
fn verify_split_values() {
    for (text, expected) in [
        ("hl 1234", Some(("hl", "1234"))),
        ("af'  0x12 ", Some(("af'", "0x12"))),
        ("balls[1] .x 5", Some(("balls[1] .x", "5"))),
        ("planet \"Red  Mars\"", Some(("planet", "\"Red  Mars\""))),
        ("planet  \"it's \"", Some(("planet", "\"it's \""))),
        ("planet \"a \\\" b\"", Some(("planet", "\"a \\\" b\""))),
        ("letter ' '", Some(("letter", "' '"))),
        ("letter '\"'", Some(("letter", "'\"'"))),
        ("hl", None),
        ("", None),
    ] {
        assert_eq!(split_value(text), expected, "{text}");
    }
}
