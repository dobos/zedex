//! What the programs of all machines share: options, running and debugging.
//!
//! The program of a machine builds the machine and knows its own options. It
//! leaves the rest to this library, so that every machine can be debugged.

pub mod debugging;
pub mod options;
pub mod running;

use std::env;
use std::error::Error;
use std::process::ExitCode;

use emulator::debugger::Tool;
use emulator::machine::Machine;

use debugging::{DebugMode, debug_machine};
use options::{Options, UsageError};
use running::{RunLimit, run_machine};

/// Description of the options that all machines share.
const USAGE: &str = "\
Options of all machines:

  --cycles N         run for N T-states
  --seconds S        run for S seconds of real time
  --debug console    start the debugger in this terminal
  --debug wait       wait for a debugger to connect over TCP
  --debug listen     run, and let a debugger connect over TCP at any time
  --debug-port N     TCP port for the debugger (default: 4848)
  --debug-history FILE
                     command history of the console (default: .zxemu_history
                     in the current directory)

Without a limit, each machine runs for a time that suits it. The debugger has
no limit.";

/// A run mode tells how a machine is run.
#[derive(Clone, Debug, PartialEq)]
pub enum RunMode {
    /// On its own, until a limit is reached.
    Limited(RunLimit),
    /// Under the debugger, until the user quits.
    Debugged(DebugMode),
}

impl RunMode {
    /// Take the run mode from the options.
    ///
    /// # Arguments
    /// * `options` - Options of the command line.
    /// * `default_limit` - Limit to use if none is given.
    ///
    /// # Returns
    /// The mode.
    ///
    /// # Errors
    /// Fails if a value is wrong or the options do not go together.
    pub fn take_from(
        options: &mut Options,
        default_limit: RunLimit,
    ) -> Result<Self, UsageError> {
        let debug_mode = DebugMode::take_from(options)?;
        let limit = RunLimit::take_from(options)?;
        match (debug_mode, limit) {
            (Some(_), Some(_)) => {
                let message = "a run limit cannot be used with --debug";
                Err(UsageError::new(message.to_string()))
            }
            (Some(mode), None) => Ok(Self::Debugged(mode)),
            (None, limit) => Ok(Self::Limited(limit.unwrap_or(default_limit))),
        }
    }

    /// Run a machine in this mode.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    /// * `tools` - Debugger commands that this machine adds.
    ///
    /// # Returns
    /// The machine in its last state.
    ///
    /// # Errors
    /// Fails if the debugger cannot be reached in the way that was chosen.
    pub fn run(
        self,
        machine: Machine,
        tools: Vec<Box<dyn Tool>>,
    ) -> Result<Machine, Box<dyn Error>> {
        match self {
            Self::Limited(limit) => Ok(run_machine(machine, limit)),
            Self::Debugged(mode) => debug_machine(machine, tools, mode),
        }
    }
}

/// Run the program of a machine and report errors.
///
/// # Arguments
/// * `name` - Name of the program.
/// * `usage` - Description of the options of this machine.
/// * `run` - Function that builds and runs the machine.
///
/// # Returns
/// Success, or failure after an error.
pub fn run_program(
    name: &str,
    usage: &str,
    run: fn(Options) -> Result<(), Box<dyn Error>>,
) -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    if arguments.iter().any(|argument| argument == "--help") {
        println!("{usage}\n\n{USAGE}");
        return ExitCode::SUCCESS;
    }
    let result = Options::parse(&arguments).map_err(Box::from).and_then(run);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{name}: {error}");
            if error.is::<UsageError>() {
                eprintln!("Try {name} --help.");
                return ExitCode::from(2);
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Take a run mode from a command line.
    ///
    /// # Arguments
    /// * `line` - Options separated by spaces.
    ///
    /// # Returns
    /// The mode; without a limit it runs for 7 T-states.
    ///
    /// # Errors
    /// Fails like `RunMode::take_from`.
    fn take_mode(line: &str) -> Result<RunMode, UsageError> {
        let arguments: Vec<String> =
            line.split_whitespace().map(String::from).collect();
        let mut options = Options::parse(&arguments)?;
        RunMode::take_from(&mut options, RunLimit::Cycles(7))
    }

    /// Verify the default limit and that limits exclude the debugger.
    #[test]
    fn verify_run_modes() {
        let mode = RunMode::Limited(RunLimit::Cycles(7));
        assert_eq!(take_mode(""), Ok(mode));
        let mode = RunMode::Limited(RunLimit::Cycles(5));
        assert_eq!(take_mode("--cycles 5"), Ok(mode));
        let mode = RunMode::Debugged(DebugMode::Wait(5));
        assert_eq!(take_mode("--debug wait --debug-port 5"), Ok(mode));
        assert!(take_mode("--debug wait --cycles 5").is_err());
    }
}
