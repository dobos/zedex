//! Tests of the module `connection`.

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
