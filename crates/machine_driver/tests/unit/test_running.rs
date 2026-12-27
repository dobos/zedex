//! Tests of the module `running`.

use super::*;

/// Take a run limit from a command line.
///
/// # Arguments
/// * `arguments` - The command line.
///
/// # Returns
/// The limit.
///
/// # Errors
/// Fails like `RunLimit::take_from`.
fn take_limit(arguments: &[&str]) -> Result<Option<RunLimit>, UsageError> {
    let arguments: Vec<String> =
        arguments.iter().copied().map(String::from).collect();
    RunLimit::take_from(&mut Options::parse(&arguments)?)
}

/// Verify valid and invalid run limits.
#[test]
fn verify_run_limits() {
    assert_eq!(take_limit(&[]), Ok(None));
    let limit = RunLimit::Cycles(500);
    assert_eq!(take_limit(&["--cycles", "500"]), Ok(Some(limit)));
    let limit = RunLimit::WallClock(Duration::from_millis(1500));
    assert_eq!(take_limit(&["--seconds", "1.5"]), Ok(Some(limit)));
    assert!(take_limit(&["--cycles", "many"]).is_err());
    assert!(take_limit(&["--seconds", "-1"]).is_err());
    assert!(take_limit(&["--cycles", "1", "--seconds", "1"]).is_err());
}
