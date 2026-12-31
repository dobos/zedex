//! Tests of the module `system`.

use super::*;

/// Verify that success and failure are told apart.
#[test]
fn verify_results() {
    assert_eq!(run_shell_command(" exit 0"), Ok(()));
    assert!(run_shell_command("exit 3").unwrap_err().contains('3'));
    assert!(run_shell_command(" ").is_err());
}
