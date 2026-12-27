//! Tests of the crate `machine_driver`.

use super::*;

/// Take the settings from a command line.
///
/// # Arguments
/// * `line` - Options separated by spaces.
///
/// # Returns
/// The settings; the default limit is 7 T-states.
///
/// # Errors
/// Fails like `RunSettings::take_from`.
fn take_settings(line: &str) -> Result<RunSettings, UsageError> {
    let arguments: Vec<String> =
        line.split_whitespace().map(String::from).collect();
    let mut options = Options::parse(&arguments)?;
    RunSettings::take_from(&mut options, RunLimit::Cycles(7))
}

/// Verify the default limits and that limits exclude the debugger.
#[test]
fn verify_run_settings() {
    let limited = |limit| RunMode::Limited(limit);
    let settings = take_settings("").unwrap();
    assert_eq!(settings.mode, limited(RunLimit::Cycles(7)));
    assert!(!settings.is_interactive());
    let settings = take_settings("--cycles 5 --display web").unwrap();
    assert_eq!(settings.mode, limited(RunLimit::Cycles(5)));
    assert!(settings.is_interactive());
    let settings = take_settings("--display web").unwrap();
    assert_eq!(settings.mode, limited(RunLimit::Endless));
    let settings = take_settings("--debug wait --debug-port 5").unwrap();
    assert_eq!(settings.mode, RunMode::Debugged(DebugMode::Wait(5)));
    assert!(settings.is_interactive());
    assert!(take_settings("--debug wait --cycles 5").is_err());
    for (line, speed) in [
        ("", Speed::Full),
        ("--display web", Speed::Real),
        ("--speed real", Speed::Real),
        ("--display web --speed full", Speed::Full),
    ] {
        assert_eq!(take_settings(line).unwrap().speed, speed, "{line}");
    }
    assert!(take_settings("--speed slow").is_err());
}
