//! The connection to a debugger client such as `zdb`.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use zedex::shell::completion::Completion;
use zedex::shell::transfer::{
    ANNOUNCEMENT, FileReply, FileRequest, TRANSFER_MARK,
};
use zedex::vscode::debug::GREETING;

/// Time in which a client has to announce that it can transfer files. If it
/// does so later, only the greeting did not know about it.
const ANNOUNCEMENT_TIME: Duration = Duration::from_millis(200);
/// Time after which a client that does not answer is given up.
const REPLY_TIME: Duration = Duration::from_secs(30);

/// A greeting tells what is known about a client before it is served.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Greeting {
    /// It has gone away already.
    Abandoned,
    /// It can transfer files.
    WithFiles,
    /// It has not said anything about files.
    Plain,
    /// It is an editor that speaks the Debug Adapter Protocol.
    Editor,
}

/// Find out who a client is, and receive its first line if it is about files.
///
/// # Arguments
/// * `stream` - The connection.
///
/// # Returns
/// What is known about the client. All other lines stay unread.
///
/// # Errors
/// Fails if the mode of the connection cannot be changed.
pub fn receive_greeting(mut stream: &TcpStream) -> io::Result<Greeting> {
    let expected = format!("{ANNOUNCEMENT}\n");
    let mut buffer = vec![0; expected.len().max(GREETING.len())];
    stream.set_read_timeout(Some(ANNOUNCEMENT_TIME))?;
    let size = stream.peek(&mut buffer).unwrap_or(0);
    if buffer[..size].starts_with(GREETING.as_bytes()) {
        stream.set_read_timeout(None)?;
        return Ok(Greeting::Editor);
    }
    let is_announced = buffer[..size].starts_with(expected.as_bytes());
    if is_announced {
        stream.read_exact(&mut buffer[..expected.len()])?;
    }
    stream.set_read_timeout(None)?;

    stream.set_nonblocking(true)?;
    let is_closed = match stream.peek(&mut [0]) {
        Ok(size) => size == 0,
        Err(error) => error.kind() != ErrorKind::WouldBlock,
    };
    stream.set_nonblocking(false)?;
    Ok(match (is_closed, is_announced) {
        (true, _) => Greeting::Abandoned,
        (false, true) => Greeting::WithFiles,
        (false, false) => Greeting::Plain,
    })
}

/// A client link exchanges commands and files with a client.
pub struct ClientLink {
    lines: Receiver<String>,
    output: TcpStream,
    /// Commands that arrived while the machine was running.
    waiting: VecDeque<String>,
    /// True if the client can transfer files.
    has_files: bool,
    /// True if the user wanted a pause while a file was transferred.
    is_pause_wanted: bool,
}

impl ClientLink {
    /// Create a link.
    ///
    /// # Arguments
    /// * `stream` - The connection.
    /// * `has_files` - True if the client can transfer files.
    ///
    /// # Returns
    /// The link.
    ///
    /// # Errors
    /// Fails if the connection does not work.
    pub fn new(stream: TcpStream, has_files: bool) -> io::Result<Self> {
        Ok(Self {
            output: stream.try_clone()?,
            lines: read_lines(stream),
            waiting: VecDeque::new(),
            has_files,
            is_pause_wanted: false,
        })
    }

    /// Check whether the client can transfer files.
    ///
    /// # Returns
    /// True if it has said so.
    pub fn has_files(&self) -> bool {
        self.has_files
    }

    /// Take a command that arrived while the machine was running.
    ///
    /// # Returns
    /// The command, or nothing if there is none.
    pub fn take_waiting_line(&mut self) -> Option<String> {
        self.waiting.pop_front()
    }

    /// Wait for the next command.
    ///
    /// # Arguments
    /// * `complete` - Function that completes a command. The client may ask
    ///   for this while the user types.
    ///
    /// # Returns
    /// The command, or nothing if the client has gone away.
    pub fn receive_line(
        &mut self,
        complete: &mut dyn FnMut(&str) -> Completion,
    ) -> Option<String> {
        loop {
            let line = self.lines.recv().ok()?;
            if let Some(text) = Completion::decode_request(&line) {
                let reply = format!("{}\n", complete(text).encode());
                self.output.write_all(reply.as_bytes()).ok()?;
                continue;
            }
            if !self.handle_transfer_line(&line) {
                return Some(line);
            }
        }
    }

    /// Check whether the user wants to pause the running machine.
    ///
    /// # Returns
    /// True if `pause` has arrived or the client has gone away.
    pub fn is_pausing(&mut self) -> bool {
        if std::mem::take(&mut self.is_pause_wanted) {
            return true;
        }
        loop {
            match self.lines.try_recv() {
                Ok(line) if line == "pause" => return true,
                Ok(line) => {
                    if !self.handle_transfer_line(&line) {
                        self.waiting.push_back(line);
                    }
                }
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => return true,
            }
        }
    }

    /// Send a request and wait for the reply.
    ///
    /// # Arguments
    /// * `request` - The request.
    ///
    /// # Returns
    /// The reply.
    ///
    /// # Errors
    /// Fails if the client has gone away or does not answer.
    pub fn exchange(
        &mut self,
        request: &FileRequest,
    ) -> Result<FileReply, String> {
        self.output
            .write_all(format!("{}\n", request.encode()).as_bytes())
            .map_err(|error| error.to_string())?;
        loop {
            let line = self
                .lines
                .recv_timeout(REPLY_TIME)
                .map_err(|_| "the debugger client does not answer")?;
            if let Some(reply) = FileReply::decode(&line) {
                return Ok(reply);
            }
            if line == "pause" {
                self.is_pause_wanted = true;
            } else if !self.handle_transfer_line(&line) {
                self.waiting.push_back(line);
            }
        }
    }

    /// Handle a line that is about files and not a command.
    ///
    /// # Arguments
    /// * `line` - The line. A late reply is ignored.
    ///
    /// # Returns
    /// False if it is a command.
    fn handle_transfer_line(&mut self, line: &str) -> bool {
        self.has_files |= line == ANNOUNCEMENT;
        line.starts_with(TRANSFER_MARK)
    }
}

/// Read lines in a thread of its own.
///
/// # Arguments
/// * `input` - Where the lines come from.
///
/// # Returns
/// A channel that delivers the lines.
pub fn read_lines(input: impl Read + Send + 'static) -> Receiver<String> {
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
