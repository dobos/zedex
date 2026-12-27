//! Tests of the module `options`.

use super::*;

/// Parse options given as one text.
///
/// # Arguments
/// * `text` - Arguments separated by spaces.
///
/// # Returns
/// The options.
///
/// # Errors
/// Fails like `Options::parse`.
fn parse_text(text: &str) -> Result<Options, UsageError> {
    let arguments: Vec<String> =
        text.split_whitespace().map(String::from).collect();
    Options::parse(&arguments)
}

/// Verify that options can be taken once and leftovers are found.
#[test]
fn verify_taking_options() {
    let mut options = parse_text("--rom a.rom --speed 2").unwrap();
    assert_eq!(options.take_required("--rom").unwrap(), "a.rom");
    assert!(options.take_required("--rom").is_err());
    assert!(options.check_all_taken().is_err());
    assert_eq!(options.take_value("--speed").as_deref(), Some("2"));
    assert!(options.check_all_taken().is_ok());
}

/// Verify that malformed command lines are rejected.
#[test]
fn verify_malformed_options() {
    assert!(parse_text("--rom").is_err());
    assert!(parse_text("rom a.rom").is_err());
    assert!(parse_text("--rom a --rom b").is_err());
}
