//! `zdb`: a console for the debugger of an emulator that runs elsewhere.
//!
//! It sends lines as they are typed and prints the replies. All commands are
//! carried out in the emulator, so this program works with every machine.

mod connection;

use std::error::Error;
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::{env, iter};

use terminal::options::{Options, UsageError, report_error};
use terminal::{DEFAULT_HISTORY, Terminal};

use connection::{Connection, PROMPT, ReplyState};

const USAGE: &str = "\
Usage: zdb [--port N] [--history FILE]

Connects to an emulator that was started with --debug wait or --debug listen.
File names in commands are relative to the directory of the emulator.

  --port N        TCP port of the debugger (default: 4848)
  --history FILE  command history (default: .zdb_history in the current
                  directory)

Up and Down recall commands, Ctrl+C pauses the running machine, Ctrl+D leaves
and lets the machine run. Commands can also come from a script: zdb < FILE";

/// TCP port if none is given, the same as that of the emulators.
const DEFAULT_PORT: u16 = 4848;

/// Run the program and report errors.
///
/// # Returns
/// Success, or failure after an error.
fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    if arguments.iter().any(|argument| argument == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match run_console(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_error("zdb", error.as_ref()),
    }
}

/// Connect to the debugger and pass on commands until one side leaves.
///
/// # Arguments
/// * `arguments` - Arguments without the program name.
///
/// # Errors
/// Fails if the options are wrong, or if the debugger, the terminal or the
/// history file cannot be used.
fn run_console(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let mut options = Options::parse(arguments)?;
    let port = match options.take_value("--port") {
        None => DEFAULT_PORT,
        Some(text) => text.parse().map_err(|_| {
            UsageError::new(format!("{text} is not a valid port"))
        })?,
    };
    let history = options.take_value("--history");
    options.check_all_taken()?;

    let connection = Connection::open(port)
        .map_err(|error| format!("no debugger on port {port}: {error}"))?;
    if io::stdin().is_terminal() {
        let history = history.unwrap_or(DEFAULT_HISTORY.to_string());
        talk_from_terminal(connection, Terminal::open(history.into())?)?;
    } else {
        talk_from_script(connection)?;
    }
    Ok(())
}

/// Let a person at the terminal talk to the debugger.
///
/// # Arguments
/// * `connection` - The connection.
/// * `terminal` - The terminal.
///
/// # Errors
/// Fails if the connection or the output does not work.
fn talk_from_terminal(
    mut connection: Connection,
    mut terminal: Terminal,
) -> io::Result<()> {
    if connection.is_busy()? {
        println!("waiting, another debugger seems to be attached");
    }
    let mut output = io::stdout();
    let state =
        connection.read_reply(&mut output, &|| terminal.take_interrupt())?;
    if state == ReplyState::Interrupted {
        return Ok(());
    }
    loop {
        let line = terminal.read_line(PROMPT, connection.get_suggestion());
        connection.discard_late_replies()?;
        connection.send_line(line.as_deref().unwrap_or("detach"));
        loop {
            let is_interrupted = || terminal.take_interrupt();
            match connection.read_reply(&mut output, &is_interrupted)? {
                ReplyState::Complete => break,
                ReplyState::Interrupted => connection.send_line("pause"),
                ReplyState::Closed => {
                    println!("connection closed");
                    return Ok(());
                }
            }
        }
    }
}

/// Pass the lines of the standard input to the debugger.
///
/// # Arguments
/// * `connection` - The connection.
///
/// # Errors
/// Fails if the connection, the input or the output does not work.
///
/// # Details
/// At the end of the script the machine runs on, as after Ctrl+D.
fn talk_from_script(mut connection: Connection) -> io::Result<()> {
    let mut output = io::stdout();
    let state = connection.read_reply(&mut output, &|| false)?;
    if state == ReplyState::Closed {
        return Ok(());
    }
    let last_line = iter::once(Ok("detach".to_string()));
    for line in io::stdin().lines().chain(last_line) {
        let line = line?;
        println!("{PROMPT}{line}");
        connection.send_line(&line);
        let state = connection.read_reply(&mut output, &|| false)?;
        if state == ReplyState::Closed {
            break;
        }
    }
    Ok(())
}
