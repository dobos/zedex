//! The connection to the debugger inside an emulator.

use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use terminal::SUGGESTION_MARK;
use terminal::completion::Completion;
use terminal::transfer::{ANNOUNCEMENT, FileReply, FileRequest, TRANSFER_MARK};

use crate::file_server::FileServer;

/// Text at the start of a line with which the debugger asks for a command.
pub const PROMPT: &str = "> ";

/// Time between two checks for Ctrl+C.
const CHECK_INTERVAL: Duration = Duration::from_millis(50);
/// Time in which the rest of a line follows its beginning.
const REST_INTERVAL: Duration = Duration::from_millis(5);
/// Longest time to wait for a completion.
const COMPLETION_INTERVAL: Duration = Duration::from_secs(2);
/// Time after which a debugger without greeting is taken to be busy.
const GREETING_INTERVAL: Duration = Duration::from_secs(1);

/// A reply state tells why reading a reply ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyState {
    /// The debugger waits for the next command.
    Complete,
    /// The user pressed Ctrl+C; the rest of the reply is still to come.
    Interrupted,
    /// The debugger has closed the connection.
    Closed,
}

/// Received data is what one attempt to read has brought.
enum ReceivedData {
    /// Some bytes.
    Bytes(Vec<u8>),
    /// Nothing within the time allowed.
    Nothing,
    /// The end of the connection.
    End,
}

/// A connection sends commands to a debugger and receives its replies.
pub struct Connection {
    stream: TcpStream,
    /// Received text that does not end with a line end yet.
    unfinished_line: Vec<u8>,
    /// Command that the debugger has suggested since the last one was sent.
    suggestion: String,
    files: FileServer,
    /// Answer of the debugger to the last request for a completion.
    completion: Option<Completion>,
    /// True if a reply to `pause` may still come.
    has_paused: bool,
}

impl Connection {
    /// Connect to a debugger on this computer.
    ///
    /// # Arguments
    /// * `port` - Its TCP port.
    ///
    /// # Returns
    /// The connection.
    ///
    /// # Errors
    /// Fails if nothing listens on the port.
    pub fn open(port: u16) -> io::Result<Self> {
        Ok(Self {
            stream: TcpStream::connect(("127.0.0.1", port))?,
            unfinished_line: Vec::new(),
            suggestion: String::new(),
            files: FileServer::default(),
            completion: None,
            has_paused: false,
        })
    }

    /// Tell the debugger that it can ask for files of this computer.
    ///
    /// # Details
    /// This has to be the first line that is sent.
    pub fn announce_files(&mut self) {
        self.write_line(ANNOUNCEMENT);
    }

    /// Check whether the debugger is serving someone else.
    ///
    /// # Returns
    /// True if no greeting has arrived after a second.
    ///
    /// # Errors
    /// Fails if the connection does not work.
    pub fn is_busy(&self) -> io::Result<bool> {
        self.stream.set_read_timeout(Some(GREETING_INTERVAL))?;
        match self.stream.peek(&mut [0]) {
            Ok(_) => Ok(false),
            Err(error) if is_timeout(&error) => Ok(true),
            Err(error) => Err(error),
        }
    }

    /// Send a command. The debugger may then use the files that it names.
    ///
    /// # Arguments
    /// * `line` - The command, without line end.
    ///
    /// # Errors
    /// Fails if the connection does not work.
    pub fn send_command(&mut self, line: &str) -> io::Result<()> {
        if std::mem::take(&mut self.has_paused) {
            self.discard_late_replies()?;
        }
        self.suggestion.clear();
        self.files.remember_line(line);
        self.write_line(line);
        Ok(())
    }

    /// Ask the debugger how a command could go on.
    ///
    /// # Arguments
    /// * `line` - What the user has typed so far.
    ///
    /// # Returns
    /// The completion, without files. It is empty if there is no answer; the
    /// next command shows what is wrong.
    pub fn complete(&mut self, line: &str) -> Completion {
        self.completion = None;
        self.write_line(&Completion::encode_request(line));
        let start_time = Instant::now();
        while self.completion.is_none()
            && start_time.elapsed() < COMPLETION_INTERVAL
        {
            // The only other text is a late reply to `pause`.
            let is_printed = match self.receive_data(CHECK_INTERVAL) {
                Ok(ReceivedData::Bytes(bytes)) => {
                    self.print_lines(&bytes, &mut io::sink()).is_ok()
                }
                Ok(ReceivedData::Nothing) => true,
                Ok(ReceivedData::End) | Err(_) => false,
            };
            if !is_printed {
                break;
            }
        }
        self.unfinished_line.clear();
        self.completion.take().unwrap_or_default()
    }

    /// Ask the debugger to pause the running machine.
    pub fn send_pause(&mut self) {
        self.has_paused = true;
        self.write_line("pause");
    }

    /// Write one line to the debugger.
    ///
    /// # Arguments
    /// * `line` - The line, without line end.
    ///
    /// # Details
    /// A lost connection is noticed when the reply is read.
    fn write_line(&mut self, line: &str) {
        let _ = self.stream.write_all(format!("{line}\n").as_bytes());
    }

    /// Get the command that the debugger suggests next.
    ///
    /// # Returns
    /// The command or its beginning, empty if there is none.
    pub fn get_suggestion(&self) -> &str {
        &self.suggestion
    }

    /// Print a reply while it arrives.
    ///
    /// # Arguments
    /// * `output` - Where the reply goes, without the prompt at its end.
    /// * `is_interrupted` - Tells whether the user has pressed Ctrl+C.
    ///
    /// # Returns
    /// Why reading ended. After an interruption, call this again.
    ///
    /// # Errors
    /// Fails if the connection or the output does not work.
    pub fn read_reply(
        &mut self,
        output: &mut dyn Write,
        is_interrupted: &dyn Fn() -> bool,
    ) -> io::Result<ReplyState> {
        loop {
            // A script inside the emulator prints the prompt and a command.
            // Only a prompt with nothing behind it asks for input.
            let has_prompt = self.unfinished_line == PROMPT.as_bytes();
            let timeout = if has_prompt {
                REST_INTERVAL
            } else {
                CHECK_INTERVAL
            };
            match self.receive_data(timeout)? {
                ReceivedData::Bytes(bytes) => {
                    self.print_lines(&bytes, output)?;
                }
                ReceivedData::Nothing if has_prompt => {
                    self.unfinished_line.clear();
                    return Ok(ReplyState::Complete);
                }
                ReceivedData::Nothing => {}
                ReceivedData::End => {
                    output.write_all(&self.unfinished_line)?;
                    self.unfinished_line.clear();
                    return Ok(ReplyState::Closed);
                }
            }
            if is_interrupted() {
                return Ok(ReplyState::Interrupted);
            }
        }
    }

    /// Discard everything that has arrived since the last reply.
    ///
    /// # Errors
    /// Fails if the connection does not work.
    ///
    /// # Details
    /// If the machine stops just when the user presses Ctrl+C, the debugger
    /// answers the late `pause` with a reply that nobody waits for.
    fn discard_late_replies(&mut self) -> io::Result<()> {
        while let ReceivedData::Bytes(_) = self.receive_data(REST_INTERVAL)? {}
        Ok(())
    }

    /// Receive the next bytes.
    ///
    /// # Arguments
    /// * `timeout` - Longest time to wait.
    ///
    /// # Returns
    /// What arrived.
    ///
    /// # Errors
    /// Fails if the connection does not work.
    fn receive_data(&mut self, timeout: Duration) -> io::Result<ReceivedData> {
        self.stream.set_read_timeout(Some(timeout))?;
        let mut buffer = [0; 4096];
        match self.stream.read(&mut buffer) {
            Ok(0) => Ok(ReceivedData::End),
            Ok(size) => Ok(ReceivedData::Bytes(buffer[..size].to_vec())),
            Err(error) if is_timeout(&error) => Ok(ReceivedData::Nothing),
            Err(error) if error.kind() == ErrorKind::ConnectionReset => {
                Ok(ReceivedData::End)
            }
            Err(error) => Err(error),
        }
    }

    /// Print all complete lines and keep the rest.
    ///
    /// A command that is suggested in them is remembered. Requests for files
    /// are answered and not printed.
    ///
    /// # Arguments
    /// * `bytes` - Bytes that have arrived.
    /// * `output` - Where the lines go.
    ///
    /// # Errors
    /// Fails if the output does not work.
    fn print_lines(
        &mut self,
        bytes: &[u8],
        output: &mut dyn Write,
    ) -> io::Result<()> {
        // Only the new bytes can contain the next line end.
        let mut line_start = 0;
        let mut search_start = self.unfinished_line.len();
        self.unfinished_line.extend_from_slice(bytes);
        while let Some(offset) = self.unfinished_line[search_start..]
            .iter()
            .position(|byte| *byte == b'\n')
        {
            let line_end = search_start + offset + 1;
            let line = &self.unfinished_line[line_start..line_end];
            if line.starts_with(&[TRANSFER_MARK as u8]) {
                let line = String::from_utf8_lossy(line);
                let completion = Completion::decode(line.trim_end());
                if completion.is_some() {
                    self.completion = completion;
                    line_start = line_end;
                    search_start = line_end;
                    continue;
                }
                let reply = match FileRequest::decode(line.trim_end()) {
                    Some(request) => self.files.answer_request(&request),
                    None => FileReply::Failed(
                        "this zdb does not know the request".to_string(),
                    ),
                };
                self.write_line(&reply.encode());
            } else {
                output.write_all(line)?;
                let line = String::from_utf8_lossy(line);
                let line = line.trim_end_matches(['\r', '\n']);
                if let Some(command) = line.strip_prefix(SUGGESTION_MARK) {
                    self.suggestion = command.to_string();
                }
            }
            line_start = line_end;
            search_start = line_end;
        }
        self.unfinished_line.drain(..line_start);
        output.flush()
    }
}

/// Check whether an error only means that nothing has arrived in time.
///
/// # Arguments
/// * `error` - The error.
///
/// # Returns
/// True if reading can go on.
///
/// # Details
/// Ctrl+C also ends the wait early.
fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
    )
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    /// Connect to a stand-in for the debugger.
    ///
    /// # Returns
    /// The connection and the other end of it.
    fn open_pair() -> (Connection, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let connection = Connection::open(port).unwrap();
        (connection, listener.accept().unwrap().0)
    }

    /// Read a reply without Ctrl+C.
    ///
    /// # Arguments
    /// * `connection` - The connection.
    ///
    /// # Returns
    /// The printed text and why reading ended.
    fn read_text(connection: &mut Connection) -> (String, ReplyState) {
        let mut output = Vec::new();
        let state = connection.read_reply(&mut output, &|| false).unwrap();
        (String::from_utf8(output).unwrap(), state)
    }

    /// Verify that only a prompt at the end of the reply ends it.
    #[test]
    fn verify_end_of_reply() {
        let (mut connection, mut debugger) = open_pair();
        debugger.write_all(b"> step\na > b\n").unwrap();
        let writer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            debugger.write_all(b"last\n>").unwrap();
            thread::sleep(Duration::from_millis(100));
            debugger.write_all(b" ").unwrap();
            debugger
        });
        let expected = "> step\na > b\nlast\n".to_string();
        let reply = read_text(&mut connection);
        assert_eq!(reply, (expected, ReplyState::Complete));

        let mut debugger = writer.join().unwrap();
        debugger.write_all(b"bye").unwrap();
        drop(debugger);
        let reply = read_text(&mut connection);
        assert_eq!(reply, ("bye".to_string(), ReplyState::Closed));
    }

    /// Verify that a late reply is not taken for the next one.
    #[test]
    fn verify_late_reply() {
        let (mut connection, mut debugger) = open_pair();
        debugger.write_all(b"not running\n> ").unwrap();
        connection.discard_late_replies().unwrap();
        debugger.write_all(b"next\n> ").unwrap();
        let expected = "next\n".to_string();
        let reply = read_text(&mut connection);
        assert_eq!(reply, (expected, ReplyState::Complete));
    }

    /// Verify that a suggestion is remembered until the next command.
    #[test]
    fn verify_suggestion() {
        let (mut connection, mut debugger) = open_pair();
        debugger
            .write_all(b"text\nsuggestion: tape play \n> ")
            .unwrap();
        let (text, _) = read_text(&mut connection);
        assert_eq!(text, "text\nsuggestion: tape play \n");
        assert_eq!(connection.get_suggestion(), "tape play ");
        connection.send_command("run").unwrap();
        assert_eq!(connection.get_suggestion(), "");
    }

    /// Verify that a completion is found behind a late reply.
    #[test]
    fn verify_completion() {
        let (mut connection, mut debugger) = open_pair();
        let expected = Completion {
            start: 2,
            words: vec!["break".to_string()],
            has_files: false,
        };
        let reply = format!("not running\n> {}\n", expected.encode());
        // The debugger sends its prompt again before the completion.
        let reply = reply.replace("> ", "> \n");
        debugger.write_all(reply.as_bytes()).unwrap();
        assert_eq!(connection.complete("  br"), expected);
        drop(debugger);
        assert_eq!(connection.complete("  br"), Completion::default());
    }

    /// Verify that Ctrl+C is reported while the debugger is silent.
    #[test]
    fn verify_interruption() {
        let (mut connection, _debugger) = open_pair();
        let state = connection.read_reply(&mut Vec::new(), &|| true).unwrap();
        assert_eq!(state, ReplyState::Interrupted);
        assert!(connection.is_busy().unwrap());
    }
}
