//! Running any machine, and reading and writing its files.

use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, thread};

use emulator::drive::Request;
use emulator::machine::Machine;
use emulator::runner::Runner;

use crate::options::{Options, UsageError};

/// A run limit tells when to stop a machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RunLimit {
    /// Never; the user ends the program.
    Endless,
    /// After a number of T-states.
    Cycles(u64),
    /// After a time on the clock of the host.
    WallClock(Duration),
}

impl RunLimit {
    /// Take the run limit from the options.
    ///
    /// # Arguments
    /// * `options` - Options that may contain `--cycles` or `--seconds`.
    ///
    /// # Returns
    /// The limit, or nothing if none was given.
    ///
    /// # Errors
    /// Fails if both are given or the value is not a valid number.
    pub fn take_from(
        options: &mut Options,
    ) -> Result<Option<Self>, UsageError> {
        let cycles = options.take_value("--cycles");
        let seconds = options.take_value("--seconds");
        let (value, limit) = match (cycles, seconds) {
            (None, None) => return Ok(None),
            (Some(value), None) => {
                let limit = value.parse().ok().map(Self::Cycles);
                (value, limit)
            }
            (None, Some(value)) => {
                let limit = value
                    .parse()
                    .ok()
                    .and_then(|number| Duration::try_from_secs_f64(number).ok())
                    .map(Self::WallClock);
                (value, limit)
            }
            (Some(_), Some(_)) => {
                let message = "give only one of --cycles and --seconds";
                return Err(UsageError::new(message.to_string()));
            }
        };
        match limit {
            Some(limit) => Ok(Some(limit)),
            None => {
                Err(UsageError::new(format!("{value} is not a valid limit")))
            }
        }
    }
}

/// Run a machine in its own thread and print how long it took.
///
/// # Arguments
/// * `machine` - Machine to run.
/// * `limit` - When to stop.
///
/// # Returns
/// The machine after it has stopped.
pub fn run_machine(machine: Machine, limit: RunLimit) -> Machine {
    let start_clock = machine.get_clock();
    let start_time = Instant::now();
    let machine = match limit {
        RunLimit::Endless => {
            Runner::start(machine, None, report_request).wait()
        }
        RunLimit::Cycles(cycles) => {
            Runner::start(machine, Some(cycles), report_request).wait()
        }
        RunLimit::WallClock(duration) => {
            let runner = Runner::start(machine, None, report_request);
            thread::sleep(duration);
            runner.request_stop();
            runner.wait()
        }
    };
    let elapsed = start_time.elapsed().as_secs_f64();
    let cycles = machine.get_clock() - start_clock;
    let emulated = cycles as f64 / f64::from(machine.get_clock_rate());
    println!(
        "{cycles} T-states: {emulated:.2} s of the real machine \
         in {elapsed:.3} s"
    );
    machine
}

/// Tell the user that a program needs a tape or disk and gets none.
///
/// # Arguments
/// * `request` - What the program wants.
fn report_request(request: &Request) {
    println!("{}; going on without", request.describe());
}

/// Read a file.
///
/// # Arguments
/// * `path` - The file.
///
/// # Returns
/// Its contents.
///
/// # Errors
/// Fails with a message that names the file.
pub fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// Write a file. An existing file is replaced.
///
/// # Arguments
/// * `path` - The file.
/// * `bytes` - New contents.
///
/// # Errors
/// Fails with a message that names the file.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes)
        .map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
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
}
