//! Commands of the shell.

use std::io::{self, IsTerminal, Write};
use std::process::{Command, Stdio};

/// Start of a line that is a command of the shell.
pub const SHELL_MARK: char = '!';

/// Run a command of the shell in this terminal and wait for its end.
///
/// # Arguments
/// * `command` - The command.
///
/// # Errors
/// Fails if there is no command, or if it does not succeed.
///
/// # Details
/// If our own input is a script, the command gets no input, so that it does
/// not take away the rest of the script.
pub fn run_shell_command(command: &str) -> Result<(), String> {
    let command = command.trim();
    if command.is_empty() {
        return Err(format!("{SHELL_MARK} needs a command of the shell"));
    }
    let input = if io::stdin().is_terminal() {
        Stdio::inherit()
    } else {
        Stdio::null()
    };
    // Our own text has to come before that of the command.
    let _ = io::stdout().flush();
    let status = Command::new("sh")
        .args(["-c", command])
        .stdin(input)
        .status()
        .map_err(|error| format!("the shell cannot be started: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("the command failed: {status}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify that success and failure are told apart.
    #[test]
    fn verify_results() {
        assert_eq!(run_shell_command(" exit 0"), Ok(()));
        assert!(run_shell_command("exit 3").unwrap_err().contains('3'));
        assert!(run_shell_command(" ").is_err());
    }
}
