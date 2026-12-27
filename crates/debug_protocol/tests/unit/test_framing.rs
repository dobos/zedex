//! Tests of the module `framing`.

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
