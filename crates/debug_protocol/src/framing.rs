//! Finding the messages in a stream of bytes.
//!
//! Each message is a JSON object behind a header with its length:
//!
//! ```text
//! Content-Length: 25
//!
//! {"type":"request", ... }
//! ```

use std::io::{self, BufRead, ErrorKind, Read, Write};

use serde_json::Value;

/// The header field with the length.
const LENGTH_FIELD: &str = "content-length";
/// The largest message that is accepted.
const MAXIMUM_SIZE: usize = 1 << 24;
/// The longest line in a header that is accepted.
const MAXIMUM_LINE: u64 = 1024;

/// Read the next message.
///
/// # Arguments
/// * `input` - The stream.
///
/// # Returns
/// The message, or nothing at the end of the stream.
///
/// # Errors
/// Fails if the stream does not work or contains something else.
pub fn read_message(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut size = None;
    loop {
        let mut line = String::new();
        if input.by_ref().take(MAXIMUM_LINE).read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(build_error("the header is damaged"));
        };
        if name.eq_ignore_ascii_case(LENGTH_FIELD) {
            size = value.trim().parse().ok();
        }
    }
    let size = size
        .filter(|size| *size <= MAXIMUM_SIZE)
        .ok_or_else(|| build_error("the length of a message is wrong"))?;
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes)?;
    let message = serde_json::from_slice(&bytes)?;
    Ok(Some(message))
}

/// Write a message.
///
/// # Arguments
/// * `output` - The stream.
/// * `message` - The message.
///
/// # Errors
/// Fails if the stream does not work.
pub fn write_message(
    output: &mut impl Write,
    message: &Value,
) -> io::Result<()> {
    let text = message.to_string();
    let message = format!("Content-Length: {}\r\n\r\n{text}", text.len());
    output.write_all(message.as_bytes())?;
    output.flush()
}

/// Build an error about the contents of the stream.
///
/// # Arguments
/// * `text` - What is wrong.
///
/// # Returns
/// The error.
fn build_error(text: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Verify that messages survive writing and reading.
    #[test]
    fn verify_messages() {
        let messages = [json!({"text": "Spaß\r\n\r\n"}), json!({})];
        let mut bytes = Vec::new();
        for message in &messages {
            write_message(&mut bytes, message).unwrap();
        }
        let mut input = bytes.as_slice();
        for message in messages {
            assert_eq!(read_message(&mut input).unwrap(), Some(message));
        }
        assert_eq!(read_message(&mut input).unwrap(), None);
    }

    /// Verify that damaged messages are errors and need no memory.
    #[test]
    fn verify_damage() {
        for text in [
            "help\n",
            "Content-Length: x\r\n\r\n{}",
            "Content-Length: 99999999999\r\n\r\n{}",
            "Other: 2\r\n\r\n{}",
            "Content-Length: 3\r\n\r\n{}",
            "Content-Length: 2\r\n\r\n{x",
        ] {
            assert!(read_message(&mut text.as_bytes()).is_err(), "{text}");
        }
        // Other fields and small letters are allowed.
        let text = "content-length: 2\r\nContent-Type: x\r\n\r\n{}";
        assert!(read_message(&mut text.as_bytes()).unwrap().is_some());
    }
}
