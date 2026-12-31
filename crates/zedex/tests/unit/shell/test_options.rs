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
    assert!(parse_text("--rom --speed 2").is_err());
}

/// Verify options with several values, and those that take only one.
#[test]
fn verify_several_values() {
    let mut options = parse_text("--rom a b c --speed 2 --tape d e").unwrap();
    assert_eq!(options.take_values("--rom"), ["a", "b", "c"]);
    assert!(options.take_values("--rom").is_empty());
    assert_eq!(options.take_values("--speed"), ["2"]);
    assert!(options.take_value("--other").is_none());
    assert_eq!(options.take_value("--tape").as_deref(), Some("d"));
    let error = options.check_all_taken().unwrap_err();
    assert_eq!(error.to_string(), "--tape takes one value, but e follows");
}
