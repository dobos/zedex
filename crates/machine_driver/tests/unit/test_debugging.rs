//! Tests of the module `debugging`.

use super::*;

/// Take a debug mode from a command line.
///
/// # Arguments
/// * `line` - Options separated by spaces.
///
/// # Returns
/// The mode.
///
/// # Errors
/// Fails like `DebugMode::take_from`.
fn take_mode(line: &str) -> Result<Option<DebugMode>, UsageError> {
    let arguments: Vec<String> =
        line.split_whitespace().map(String::from).collect();
    DebugMode::take_from(&mut Options::parse(&arguments)?)
}

/// Verify valid and invalid combinations of options.
#[test]
fn verify_debug_modes() {
    assert_eq!(take_mode(""), Ok(None));
    let mode = DebugMode::Console(".zdb_history".into());
    assert_eq!(take_mode("--debug console"), Ok(Some(mode)));
    let mode = DebugMode::Console("a.txt".into());
    let line = "--debug console --debug-history a.txt";
    assert_eq!(take_mode(line), Ok(Some(mode)));
    let mode = DebugMode::Wait(DEFAULT_PORT);
    assert_eq!(take_mode("--debug wait"), Ok(Some(mode)));
    let line = "--debug listen --debug-port 5";
    assert_eq!(take_mode(line), Ok(Some(DebugMode::Listen(5))));
    assert!(take_mode("--debug now").is_err());
    assert!(take_mode("--debug-port 5").is_err());
    assert!(take_mode("--debug console --debug-port 5").is_err());
    assert!(take_mode("--debug wait --debug-history a.txt").is_err());
}
