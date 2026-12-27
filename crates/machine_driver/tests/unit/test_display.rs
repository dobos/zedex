//! Tests of the module `display`.

use super::*;

/// Take the port from a command line.
///
/// # Arguments
/// * `line` - Options separated by spaces.
///
/// # Returns
/// The port.
///
/// # Errors
/// Fails like `take_display_port`.
fn take_port(line: &str) -> Result<Option<u16>, UsageError> {
    let arguments: Vec<String> =
        line.split_whitespace().map(String::from).collect();
    take_display_port(&mut Options::parse(&arguments)?)
}

/// Verify valid and invalid options.
#[test]
fn verify_display_options() {
    assert_eq!(take_port(""), Ok(None));
    assert_eq!(take_port("--display web"), Ok(Some(DEFAULT_PORT)));
    let line = "--display web --display-port 5";
    assert_eq!(take_port(line), Ok(Some(5)));
    assert!(take_port("--display-port 5").is_err());
    assert!(take_port("--display window").is_err());
    assert!(take_port("--display web --display-port x").is_err());
}
