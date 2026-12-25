//! Command-line driver: chooses a machine by name and runs it.
//!
//! Each machine has a module that builds it and knows its own options. The
//! other modules hold what all machines share.

mod debugging;
mod options;
mod running;
mod spectrum_48k;

use std::env;
use std::error::Error;
use std::process::ExitCode;

use options::{Options, UsageError};

const USAGE: &str = "\
Usage: zxemu [--machine NAME] [--cycles N | --seconds S | --debug MODE] OPTIONS

  --machine NAME     machine to run (default: spectrum-48k)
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

/// Run the program and report errors.
///
/// # Returns
/// Success, or failure after an error.
fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    if arguments.iter().any(|argument| argument == "--help") {
        print_usage();
        return ExitCode::SUCCESS;
    }
    match run_driver(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("zxemu: {error}");
            if error.is::<UsageError>() {
                eprintln!("Try zxemu --help.");
                return ExitCode::from(2);
            }
            ExitCode::FAILURE
        }
    }
}

/// Print the options of the driver and of every machine.
fn print_usage() {
    println!("{USAGE}\n\n{}", spectrum_48k::USAGE);
}

/// Run the machine named on the command line.
///
/// # Arguments
/// * `arguments` - Arguments without the program name.
///
/// # Errors
/// Fails if the options are wrong or the machine cannot run.
fn run_driver(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut options = Options::parse(arguments)?;
    let name = options.take_value("--machine");
    match name.as_deref().unwrap_or(spectrum_48k::NAME) {
        spectrum_48k::NAME => spectrum_48k::run(options),
        other => {
            Err(UsageError::new(format!("unknown machine {other}")).into())
        }
    }
}
