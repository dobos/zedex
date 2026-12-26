//! Running a machine under the debugger.

mod adapter;
mod commands;
mod completion;
mod console;
mod evaluation;
mod frames;
mod keys;
mod session;
mod stack;
mod symbol_files;
mod text;
mod views;

use crate::client_link::{Greeting, receive_greeting};
use crate::files::{FileAccess, UserFile};
use std::error::Error;
use std::io::{self, IsTerminal};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use debug_protocol::ProtocolLink;
use emulator::debugger::{Debugger, Goal, StopReason, Tool};
use emulator::machine::Machine;

use crate::display::LiveDisplay;
use crate::options::{Options, UsageError};
use adapter::Adapter;
use console::Console;
pub use keys::hold_keys;
use session::{Ending, Session};
pub use symbol_files::load_matching_symbols;
pub use text::parse_address;

use terminal::{DEFAULT_HISTORY, Terminal};

/// TCP port if none is given.
const DEFAULT_PORT: u16 = 4848;

/// A debug mode tells how the user reaches the debugger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugMode {
    /// In the terminal in which the emulator was started. Holds the path of
    /// the file that keeps the command history.
    Console(PathBuf),
    /// Over TCP; the machine waits for the first connection.
    Wait(u16),
    /// Over TCP; the machine runs until someone connects.
    Listen(u16),
}

impl DebugMode {
    /// Take the debug mode from the options.
    ///
    /// # Arguments
    /// * `options` - Options that may contain `--debug`, `--debug-port` and
    ///   `--debug-history`.
    ///
    /// # Returns
    /// The mode, or nothing if no debugger is wanted.
    ///
    /// # Errors
    /// Fails if a value is wrong or an option does not suit the mode.
    pub fn take_from(
        options: &mut Options,
    ) -> Result<Option<Self>, UsageError> {
        let mode = options.take_value("--debug");
        let port = options.take_value("--debug-port");
        let history = options.take_value("--debug-history");
        let mode = mode.as_deref();
        if port.is_some() && !matches!(mode, Some("wait" | "listen")) {
            let message = "--debug-port needs --debug wait or listen";
            return Err(UsageError::new(message.to_string()));
        }
        if history.is_some() && mode != Some("console") {
            let message = "--debug-history needs --debug console";
            return Err(UsageError::new(message.to_string()));
        }
        let port = match port {
            None => DEFAULT_PORT,
            Some(text) => text.parse().map_err(|_| {
                UsageError::new(format!("{text} is not a valid port"))
            })?,
        };
        let history = history.unwrap_or(DEFAULT_HISTORY.to_string());
        match mode {
            None => Ok(None),
            Some("console") => Ok(Some(Self::Console(history.into()))),
            Some("wait") => Ok(Some(Self::Wait(port))),
            Some("listen") => Ok(Some(Self::Listen(port))),
            Some(other) => {
                Err(UsageError::new(format!("unknown debug mode {other}")))
            }
        }
    }
}

/// Run a machine under the debugger until the user quits.
///
/// # Arguments
/// * `machine` - The machine.
/// * `tools` - Commands that this machine adds.
/// * `programs` - Files that are in the memory of the machine from the
///   start, such as its ROM. Their names are loaded if there are any.
/// * `mode` - How the user reaches the debugger.
/// * `display` - Live display of the machine, if there is one.
/// * `files` - Access to the files of the user, shared with the tools.
///
/// # Returns
/// The machine in its last state.
///
/// # Errors
/// Fails if the TCP port, the terminal or the history file cannot be used.
pub fn debug_machine(
    machine: Machine,
    mut tools: Vec<Box<dyn Tool>>,
    programs: &[&Path],
    mode: DebugMode,
    display: Option<&LiveDisplay>,
    files: &FileAccess,
) -> Result<Machine, Box<dyn Error>> {
    let mut debugger = Debugger::new(machine);
    for program in programs {
        let file = UserFile::new(program);
        print!(
            "{}",
            load_matching_symbols(&mut debugger, files, &file, None)
        );
    }
    match mode {
        DebugMode::Console(history_path) => {
            let mut console = if io::stdin().is_terminal() {
                Console::open_terminal(Terminal::open(history_path)?)
            } else {
                Console::open_script()
            };
            Session::new(
                &mut debugger,
                &mut tools,
                &mut console,
                display,
                files,
            )
            .run();
        }
        DebugMode::Wait(port) => {
            serve_debugger(
                &mut debugger,
                &mut tools,
                port,
                true,
                display,
                files,
            )?;
        }
        DebugMode::Listen(port) => {
            serve_debugger(
                &mut debugger,
                &mut tools,
                port,
                false,
                display,
                files,
            )?;
        }
    }
    Ok(debugger.into_machine())
}

/// Offer the debugger over TCP until a user quits.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `tools` - Commands that the machine adds.
/// * `port` - Port to use, or 0 for any free one.
/// * `is_paused` - True to wait for the first connection.
/// * `display` - Live display of the machine, if there is one.
/// * `files` - Access to the files of the user.
///
/// # Errors
/// Fails if the port cannot be used.
///
/// # Details
/// Only programs on the same computer can connect, because there is no
/// password. One user is served at a time. An editor that speaks the Debug
/// Adapter Protocol is recognized by its first message.
fn serve_debugger(
    debugger: &mut Debugger,
    tools: &mut [Box<dyn Tool>],
    port: u16,
    mut is_paused: bool,
    display: Option<&LiveDisplay>,
    files: &FileAccess,
) -> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("port {port}: {error}"))?;
    println!("debugger listens on {}", listener.local_addr()?);
    loop {
        let stream = if is_paused {
            println!("machine is paused, waiting for a debugger");
            listener.accept()?.0
        } else {
            println!("machine is running");
            run_until_connected(debugger, &listener)?
        };
        let greeting = receive_greeting(&stream)?;
        if greeting == Greeting::Abandoned {
            continue;
        }
        println!("debugger attached");
        if greeting == Greeting::Editor {
            let link = ProtocolLink::new(stream.try_clone()?)?;
            let ending =
                Adapter::new(debugger, tools, display, files, link).serve();
            let _ = stream.shutdown(Shutdown::Both);
            if ending == Ending::Quit {
                return Ok(());
            }
            is_paused = ending == Ending::Closed;
            println!("debugger detached");
            continue;
        }
        let mut console = Console::open_connection(
            stream.try_clone()?,
            greeting == Greeting::WithFiles,
            files,
        )?;
        let ending =
            Session::new(debugger, tools, &mut console, display, files).run();
        *files.get_link() = None;
        // The other side may be gone already, so errors do not matter.
        let _ = stream.shutdown(Shutdown::Both);
        match ending {
            Ending::Quit => return Ok(()),
            Ending::Detach => is_paused = false,
            Ending::Closed => is_paused = true,
        }
        println!("debugger detached");
    }
}

/// Run the machine until someone connects.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `listener` - Socket that accepts connections.
///
/// # Returns
/// The connection.
///
/// # Errors
/// Fails if the socket does not work.
///
/// # Details
/// Breakpoints and requests for a tape or disk stop the machine also while
/// nobody is connected.
fn run_until_connected(
    debugger: &mut Debugger,
    listener: &TcpListener,
) -> io::Result<TcpStream> {
    listener.set_nonblocking(true)?;
    let mut stream = None;
    let reason = debugger.run(Goal::Endless, &mut || {
        stream = listener.accept().ok();
        stream.is_some()
    });
    listener.set_nonblocking(false)?;
    let stream = match stream {
        Some((stream, _)) => stream,
        None => {
            let request = debugger.get_machine().get_request();
            let cause = match (reason, request) {
                (StopReason::Request, Some(request)) => request.describe(),
                _ => "breakpoint reached".to_string(),
            };
            println!("{cause}, waiting for a debugger");
            listener.accept()?.0
        }
    };
    stream.set_nonblocking(false)?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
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
}
