//! What the programs of all machines share: options, running and debugging.
//!
//! The program of a machine builds the machine and knows its own options. It
//! leaves the rest to this library, so that every machine can be debugged.

mod client_link;
pub mod debugging;
pub mod display;
pub mod files;
mod key_player;
pub mod pictures;
pub mod running;
pub mod speed;

pub use terminal::options;

use std::env;
use std::error::Error;
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::Instant;

use emulator::debugger::Tool;
use emulator::machine::Machine;

use debugging::{DebugMode, debug_machine};
use display::{LiveDisplay, take_display_port};
use files::FileAccess;
use options::{Options, UsageError, report_error};
use running::{RunLimit, run_machine};
use speed::{Pacer, Speed};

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
                     command history of the console (default: .zdb_history
                     in the current directory)
  --display web      show the screen in a web browser
  --display-port N   TCP port of the web page (default: 8048)
  --speed real|full  run as fast as the real machine, or without any delays
                     (default: real with --display, otherwise full)

Without a limit, each machine runs for a time that suits it. The debugger and
the display have no limit.";

/// A run mode tells how a machine is run.
#[derive(Clone, Debug, PartialEq)]
enum RunMode {
    /// On its own, until a limit is reached.
    Limited(RunLimit),
    /// Under the debugger, until the user quits.
    Debugged(DebugMode),
}

/// The run settings tell how a machine is run and displayed.
#[derive(Clone, Debug, PartialEq)]
pub struct RunSettings {
    mode: RunMode,
    /// TCP port of the live display, if there is one.
    display_port: Option<u16>,
    speed: Speed,
}

impl RunSettings {
    /// Take the settings from the options.
    ///
    /// # Arguments
    /// * `options` - Options of the command line.
    /// * `default_limit` - Limit to use if none is given. With a live
    ///   display the machine runs without limit.
    ///
    /// # Returns
    /// The settings.
    ///
    /// # Errors
    /// Fails if a value is wrong or the options do not go together.
    pub fn take_from(
        options: &mut Options,
        default_limit: RunLimit,
    ) -> Result<Self, UsageError> {
        let debug_mode = DebugMode::take_from(options)?;
        let limit = RunLimit::take_from(options)?;
        let display_port = take_display_port(options)?;
        let speed = Speed::take_from(options)?;
        let (default_limit, default_speed) = match display_port {
            Some(_) => (RunLimit::Endless, Speed::Real),
            None => (default_limit, Speed::Full),
        };
        let mode = match (debug_mode, limit) {
            (Some(_), Some(_)) => {
                let message = "a run limit cannot be used with --debug";
                return Err(UsageError::new(message.to_string()));
            }
            (Some(mode), None) => RunMode::Debugged(mode),
            (None, limit) => RunMode::Limited(limit.unwrap_or(default_limit)),
        };
        Ok(Self {
            mode,
            display_port,
            speed: speed.unwrap_or(default_speed),
        })
    }

    /// Check whether the user can see something while the machine runs.
    ///
    /// # Returns
    /// True if there is a debugger or a live display. Otherwise the only
    /// result is what the program saves at the end.
    pub fn is_interactive(&self) -> bool {
        matches!(self.mode, RunMode::Debugged(_)) || self.display_port.is_some()
    }

    /// Run a machine with these settings.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    /// * `tools` - Debugger commands that this machine adds.
    /// * `programs` - Files that are in the memory of the machine from the
    ///   start, such as its ROM. The debugger looks for their names.
    /// * `files` - Access to the files of the user, shared with the tools.
    ///
    /// # Returns
    /// The machine in its last state.
    ///
    /// # Errors
    /// Fails if the debugger or the display cannot be started, or if the
    /// machine cannot run at the speed that was chosen.
    pub fn run(
        self,
        mut machine: Machine,
        tools: Vec<Box<dyn Tool>>,
        programs: &[&Path],
        files: &FileAccess,
    ) -> Result<Machine, Box<dyn Error>> {
        let display = match self.display_port {
            Some(port) => Some(LiveDisplay::start(&machine, port)?),
            None => None,
        };
        observe_frames(&mut machine, display.clone(), self.speed)?;
        match self.mode {
            RunMode::Limited(limit) => Ok(run_machine(machine, limit)),
            RunMode::Debugged(mode) => {
                let display = display.as_ref();
                debug_machine(machine, tools, programs, mode, display, files)
            }
        }
    }
}

/// Show each frame of a machine, pass on keys and keep its speed.
///
/// # Arguments
/// * `machine` - The machine.
/// * `display` - Where to show the frames, if anywhere.
/// * `speed` - The speed.
///
/// # Errors
/// Fails if real speed is wanted but the machine has no video device.
///
/// # Details
/// Without display and at full speed there is nothing to do, and no picture
/// is ever drawn. Real speed is kept by waiting after each frame.
fn observe_frames(
    machine: &mut Machine,
    mut display: Option<LiveDisplay>,
    speed: Speed,
) -> Result<(), Box<dyn Error>> {
    let mut pacer = match speed {
        Speed::Real => Some(Pacer::new(machine.get_clock_rate())),
        Speed::Full => None,
    };
    if pacer.is_some() && machine.get_frame().is_none() {
        return Err("real speed needs a machine with a video device".into());
    }
    if pacer.is_none() && display.is_none() {
        return Ok(());
    }
    machine.set_frame_observer(Box::new(move |machine| {
        if let Some(display) = &mut display {
            display.show_frame(machine);
            display.play_keys(machine);
        }
        if let Some(pacer) = &mut pacer {
            let clock = machine.get_clock();
            thread::sleep(pacer.compute_delay(clock, Instant::now()));
        }
    }));
    Ok(())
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
        Err(error) => report_error(name, error.as_ref()),
    }
}

#[cfg(test)]
mod tests {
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
}
