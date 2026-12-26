//! The connection to the debugger inside an emulator.

use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use terminal::SUGGESTION_MARK;

/// Text at the start of a line with which the debugger asks for a command.
pub const PROMPT: &str = "> ";

/// Time between two checks for Ctrl+C.
const CHECK_INTERVAL: Duration = Duration::from_millis(50);
/// Time in which the rest of a line follows its beginning.
const REST_INTERVAL: Duration = Duration::from_millis(5);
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
        })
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

    /// Send one line.
    ///
    /// # Arguments
    /// * `line` - The line, without line end.
    ///
    /// # Details
    /// A lost connection is noticed when the reply is read.
    pub fn send_line(&mut self, line: &str) {
        self.suggestion.clear();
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
    pub fn discard_late_replies(&mut self) -> io::Result<()> {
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
    /// A command that is suggested in them is remembered.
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
        self.unfinished_line.extend_from_slice(bytes);
        let line_end =
            self.unfinished_line.iter().rposition(|byte| *byte == b'\n');
        if let Some(position) = line_end {
            let rest = self.unfinished_line.split_off(position + 1);
            output.write_all(&self.unfinished_line)?;
            output.flush()?;
            let text = String::from_utf8_lossy(&self.unfinished_line);
            let suggestion = text
                .lines()
                .rev()
                .find_map(|line| line.strip_prefix(SUGGESTION_MARK));
            if let Some(command) = suggestion {
                self.suggestion = command.to_string();
            }
            self.unfinished_line = rest;
        }
        Ok(())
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
        connection.send_line("run");
        assert_eq!(connection.get_suggestion(), "");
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
