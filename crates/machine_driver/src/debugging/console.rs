//! Reading commands from a terminal, a script or a connection.

use std::collections::VecDeque;
use std::io::{self, Write};
use std::net::TcpStream;
use std::sync::mpsc::Receiver;

use crate::client_link::{ClientLink, read_lines};
use crate::files::FileAccess;
use terminal::completion::Completion;
use terminal::{SUGGESTION_MARK, Terminal};

/// Text that asks for a command. Programs can use it as end marker.
const PROMPT: &str = "> ";

/// An input source is where commands come from.
enum InputSource {
    /// A person at the terminal of the program.
    Terminal(Box<Terminal>),
    /// A script; a thread passes on its lines and disconnects at its end.
    Script(Receiver<String>),
    /// A TCP connection. The link is in the access to the files, which uses
    /// the same connection.
    Connection(FileAccess),
}

/// A console exchanges text with the user.
pub struct Console {
    source: InputSource,
    /// Lines of scripts that are executed first.
    pending: VecDeque<String>,
    output: Box<dyn Write>,
    /// Text that is in the input line of the terminal from the start.
    suggestion: String,
    /// True if the connection was lost.
    has_ended: bool,
}

impl Console {
    /// Open a console for a person at the terminal.
    ///
    /// # Arguments
    /// * `terminal` - The terminal.
    ///
    /// # Returns
    /// The console.
    pub fn open_terminal(terminal: Terminal) -> Self {
        let source = InputSource::Terminal(Box::new(terminal));
        Self::open(source, Box::new(io::stdout()))
    }

    /// Open a console that reads a script from the standard input.
    ///
    /// # Returns
    /// The console.
    pub fn open_script() -> Self {
        let lines = read_lines(io::stdin());
        Self::open(InputSource::Script(lines), Box::new(io::stdout()))
    }

    /// Open a console on a TCP connection.
    ///
    /// # Arguments
    /// * `stream` - The connection.
    /// * `has_files` - True if the client can transfer files.
    /// * `files` - Access to the files of the user, which gets this link.
    ///
    /// # Returns
    /// The console.
    ///
    /// # Errors
    /// Fails if the connection does not work.
    pub fn open_connection(
        stream: TcpStream,
        has_files: bool,
        files: &FileAccess,
    ) -> io::Result<Self> {
        let output = Box::new(stream.try_clone()?);
        *files.get_link() = Some(ClientLink::new(stream, has_files)?);
        let source = InputSource::Connection(files.clone());
        Ok(Self::open(source, output))
    }

    /// Open a console.
    ///
    /// # Arguments
    /// * `source` - Where commands come from.
    /// * `output` - Where all text goes.
    ///
    /// # Returns
    /// The console.
    fn open(source: InputSource, output: Box<dyn Write>) -> Self {
        Self {
            source,
            pending: VecDeque::new(),
            output,
            suggestion: String::new(),
            has_ended: false,
        }
    }

    /// Check whether the machine can go on without this console.
    ///
    /// # Returns
    /// True for a TCP connection.
    pub fn can_detach(&self) -> bool {
        matches!(self.source, InputSource::Connection(_))
    }

    /// Get advice on how to pause the running machine.
    ///
    /// # Returns
    /// One line of text, or nothing for a script.
    pub fn get_pause_hint(&self) -> &'static str {
        match self.source {
            InputSource::Terminal(_) => "running, press Ctrl+C to pause\n",
            InputSource::Script(_) => "",
            InputSource::Connection(_) => {
                "running, pause with Ctrl+C in zdb, or enter pause\n"
            }
        }
    }

    /// Ask for the next command.
    ///
    /// # Arguments
    /// * `complete` - Function that completes a command when the user presses
    ///   Tab.
    ///
    /// # Returns
    /// The command, or nothing at the end of the input.
    pub fn read_command(
        &mut self,
        complete: &mut dyn FnMut(&str) -> Completion,
    ) -> Option<String> {
        let suggestion = std::mem::take(&mut self.suggestion);
        if let Some(line) = self.pending.pop_front() {
            self.print_text(&format!("{PROMPT}{line}\n"));
            return (!self.has_ended).then_some(line);
        }
        let line = match &mut self.source {
            InputSource::Terminal(terminal) => {
                terminal.read_line(PROMPT, &suggestion, complete)
            }
            InputSource::Script(lines) => {
                let line = lines.recv().ok();
                let shown = line.as_deref().unwrap_or("");
                self.print_text(&format!("{PROMPT}{shown}\n"));
                line
            }
            InputSource::Connection(files) => {
                let mut link = files.get_link();
                let link = link.as_mut()?;
                // A line that came early is already on the user's screen.
                let waiting_line = link.take_waiting_line();
                let line_end = if waiting_line.is_some() { "\n" } else { "" };
                let prompt = format!("{PROMPT}{line_end}");
                let result = self.output.write_all(prompt.as_bytes());
                self.has_ended |= result.is_err();
                waiting_line.or_else(|| link.receive_line(complete))
            }
        };
        line.filter(|_| !self.has_ended)
    }

    /// Suggest the next command.
    ///
    /// # Arguments
    /// * `command` - The command or its beginning.
    ///
    /// # Details
    /// At a terminal the user finds it in the input line. Over a connection,
    /// `zdb` does the same with a line that begins with a fixed mark.
    pub fn suggest_command(&mut self, command: String) {
        if matches!(self.source, InputSource::Terminal(_)) {
            self.suggestion = command;
        } else {
            self.print_text(&format!("{SUGGESTION_MARK}{command}\n"));
        }
    }

    /// Insert commands that are executed before any others.
    ///
    /// # Arguments
    /// * `script` - The commands, one per line.
    pub fn insert_script(&mut self, script: &str) {
        for line in script.lines().rev() {
            self.pending.push_front(line.trim().to_string());
        }
    }

    /// Print text. A lost connection ends the input.
    ///
    /// # Arguments
    /// * `text` - Text to print, with line ends.
    pub fn print_text(&mut self, text: &str) {
        let result = self.output.write_all(text.as_bytes());
        if result.and_then(|()| self.output.flush()).is_err() {
            self.has_ended = true;
        }
    }

    /// Check whether the user wants to pause the running machine.
    ///
    /// # Returns
    /// True if the user pressed Ctrl+C or, over a connection, entered `pause`
    /// or has gone away.
    ///
    /// # Details
    /// Other commands wait until the machine stops. A script cannot pause the
    /// machine.
    pub fn is_pausing(&mut self) -> bool {
        match &self.source {
            InputSource::Terminal(terminal) => terminal.take_interrupt(),
            InputSource::Script(_) => false,
            InputSource::Connection(files) => {
                files.get_link().as_mut().is_none_or(ClientLink::is_pausing)
            }
        }
    }
}
