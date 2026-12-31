//! `zdb`: a console for the debugger of an emulator that runs elsewhere.
//!
//! It sends lines as they are typed and prints the replies. All commands are
//! carried out in the emulator, so this program works with every machine.

mod connection;
mod file_server;

use std::collections::VecDeque;
use std::error::Error;
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::{env, fs, iter};

use zedex::shell::options::{Options, UsageError, report_error};
use zedex::shell::system::{SHELL_MARK, run_shell_command};
use zedex::shell::transfer::{LOCAL_PREFIX, REMOTE_PREFIX};
use zedex::shell::{DEFAULT_HISTORY, Terminal};

use connection::{Connection, PROMPT, ReplyState};

const USAGE: &str = "\
Usage: zdb [--port N] [--history FILE]

Connects to an emulator that was started with --debug wait or --debug listen.
Files in commands are on this computer, relative to the current directory. Write
remote:FILE for a file on the computer of the emulator. !COMMAND runs a command
of the shell on this computer.

  --port N        TCP port of the debugger (default: 4848)
  --history FILE  command history (default: .zdb_history in the current
                  directory)

Tab completes commands, names and files, Up and Down recall commands, Ctrl+C
pauses the running machine, Ctrl+D leaves and lets the machine run. Commands can
also come from a script: zdb < FILE";

/// TCP port if none is given, the same as that of the emulators.
const DEFAULT_PORT: u16 = 4848;

/// Command that leaves and lets the machine run.
const LEAVE_COMMAND: &str = "detach";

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

    let mut connection = Connection::open(port)
        .map_err(|error| format!("no debugger on port {port}: {error}"))?;
    connection.announce_files();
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
    let state = connection
        .read_reply(&mut io::stdout(), &|| terminal.take_interrupt())?;
    if state == ReplyState::Interrupted {
        return Ok(());
    }
    let mut script = VecDeque::new();
    loop {
        let line = match script.pop_front() {
            Some(line) => {
                println!("{PROMPT}{line}");
                line
            }
            None => {
                let suggestion = connection.get_suggestion().to_string();
                let mut complete = |line: &str| connection.complete(line);
                terminal
                    .read_line(PROMPT, &suggestion, &mut complete)
                    .unwrap_or(LEAVE_COMMAND.to_string())
            }
        };
        let is_interrupted = || terminal.take_interrupt();
        if !execute_line(&mut connection, &line, &mut script, &is_interrupted)?
        {
            println!("connection closed");
            return Ok(());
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
    let state = connection.read_reply(&mut io::stdout(), &|| false)?;
    if state == ReplyState::Closed {
        return Ok(());
    }
    let last_line = iter::once(Ok(LEAVE_COMMAND.to_string()));
    for line in io::stdin().lines().chain(last_line) {
        let mut script = VecDeque::from([line?]);
        while let Some(line) = script.pop_front() {
            println!("{PROMPT}{line}");
            if !execute_line(&mut connection, &line, &mut script, &|| false)? {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Carry out one line, here or in the emulator.
///
/// # Arguments
/// * `connection` - The connection.
/// * `line` - The line.
/// * `script` - Lines that are executed next. `source` adds to them.
/// * `is_interrupted` - Tells whether the user has pressed Ctrl+C.
///
/// # Returns
/// False if the debugger has closed the connection.
///
/// # Errors
/// Fails if the connection or the output does not work.
fn execute_line(
    connection: &mut Connection,
    line: &str,
    script: &mut VecDeque<String>,
    is_interrupted: &dyn Fn() -> bool,
) -> io::Result<bool> {
    let line = line.trim();
    if let Some(command) = line.strip_prefix(SHELL_MARK) {
        if let Err(error) = run_shell_command(command) {
            println!("! {error}");
        }
        return Ok(true);
    }
    if let Some(path) = find_local_script(line) {
        // Executed here, its lines can use the shell and name files.
        match fs::read(path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                for line in text.lines().rev() {
                    script.push_front(line.trim().to_string());
                }
            }
            Err(error) => println!("! {path}: {error}"),
        }
        return Ok(true);
    }
    connection.send_command(line)?;
    loop {
        match connection.read_reply(&mut io::stdout(), is_interrupted)? {
            ReplyState::Complete => return Ok(true),
            ReplyState::Interrupted => connection.send_pause(),
            ReplyState::Closed => return Ok(false),
        }
    }
}

/// Find the script on this computer that a command names.
///
/// # Arguments
/// * `line` - The command.
///
/// # Returns
/// The file, or nothing for all other commands. The debugger also handles a
/// `source` that is wrong.
fn find_local_script(line: &str) -> Option<&str> {
    let mut words = line.split_whitespace();
    let (name, path) = (words.next()?, words.next()?);
    let is_local = name == "source"
        && words.next().is_none()
        && !path.starts_with(REMOTE_PREFIX);
    is_local.then(|| path.strip_prefix(LOCAL_PREFIX).unwrap_or(path))
}
