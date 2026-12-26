//! Reading commands from a terminal, a script or a connection.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use terminal::{SUGGESTION_MARK, Terminal};

/// Text that asks for a command. Programs can use it as end marker.
const PROMPT: &str = "> ";

/// A command line is one line of input.
struct CommandLine {
    text: String,
    /// True if the user cannot see the line yet.
    is_hidden: bool,
}

/// An input source is where commands come from.
enum InputSource {
    /// A person at the terminal of the program.
    Terminal(Box<Terminal>),
    /// A script; a thread passes on its lines and disconnects at its end.
    Script(Receiver<String>),
    /// A TCP connection, read in the same way.
    Connection(Receiver<String>),
}

/// A console exchanges text with the user.
pub struct Console {
    source: InputSource,
    pending: VecDeque<CommandLine>,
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
    ///
    /// # Returns
    /// The console.
    ///
    /// # Errors
    /// Fails if the connection does not work.
    pub fn open_connection(stream: TcpStream) -> io::Result<Self> {
        let output = Box::new(stream.try_clone()?);
        let source = InputSource::Connection(read_lines(stream));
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
    /// # Returns
    /// The command, or nothing at the end of the input.
    pub fn read_command(&mut self) -> Option<String> {
        let suggestion = std::mem::take(&mut self.suggestion);
        if let Some(line) = self.pending.pop_front() {
            let shown = if line.is_hidden { &line.text } else { "" };
            self.print_text(&format!("{PROMPT}{shown}\n"));
            return (!self.has_ended).then_some(line.text);
        }
        let line = match &mut self.source {
            InputSource::Terminal(terminal) => {
                terminal.read_line(PROMPT, &suggestion)
            }
            InputSource::Script(lines) => {
                let line = lines.recv().ok();
                let shown = line.as_deref().unwrap_or("");
                self.print_text(&format!("{PROMPT}{shown}\n"));
                line
            }
            InputSource::Connection(lines) => {
                let prompt = PROMPT.as_bytes();
                let result = self.output.write_all(prompt);
                self.has_ended |= result.is_err();
                lines.recv().ok()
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
            self.pending.push_front(CommandLine {
                text: line.trim().to_string(),
                is_hidden: true,
            });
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
        let lines = match &self.source {
            InputSource::Terminal(terminal) => {
                return terminal.take_interrupt();
            }
            InputSource::Script(_) => return false,
            InputSource::Connection(lines) => lines,
        };
        loop {
            match lines.try_recv() {
                Ok(text) if text == "pause" => return true,
                Ok(text) => self.pending.push_back(CommandLine {
                    text,
                    is_hidden: false,
                }),
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => return true,
            }
        }
    }
}

/// Read lines in a thread of its own.
///
/// # Arguments
/// * `input` - Where the lines come from.
///
/// # Returns
/// A channel that delivers the lines.
fn read_lines(input: impl Read + Send + 'static) -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(input).split(b'\n') {
            let Ok(line) = line else { return };
            let text = String::from_utf8_lossy(&line).trim().to_string();
            if sender.send(text).is_err() {
                return;
            }
        }
    });
    receiver
}
