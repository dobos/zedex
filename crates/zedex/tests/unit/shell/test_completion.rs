//! Tests of the module `completion`.

use super::*;

/// Complete a line for which the debugger knows no words.
///
/// # Arguments
/// * `line` - The line.
/// * `start` - Offset of the unfinished word.
///
/// # Returns
/// The words.
fn complete_file(line: &str, start: usize) -> Vec<String> {
    let answer = Completion {
        start,
        words: Vec::new(),
        has_files: true,
    };
    complete_line(line, &mut |_| answer.clone()).words
}

/// Verify that requests and replies arrive as they were sent.
#[test]
fn verify_encoding() {
    for line in ["", "tape ", "tape run x.", " ä"] {
        let request = Completion::encode_request(line);
        let received = Completion::decode_request(request.trim());
        assert_eq!(received, Some(line));
    }
    for words in [vec![], vec!["a".to_string(), "af'".to_string()]] {
        let completion = Completion {
            start: 5,
            words,
            has_files: true,
        };
        let line = completion.encode();
        assert_eq!(Completion::decode(line.trim()), Some(completion));
    }
    assert_eq!(Completion::decode("\u{1}completion 5 x"), None);
}

/// Verify that the line of a source file can follow without a space.
#[test]
fn verify_colon() {
    let answer = Completion {
        start: 6,
        words: vec!["demo.asm:".to_string()],
        has_files: false,
    };
    let completion = complete_line("break d", &mut |_| answer.clone());
    assert_eq!(completion, answer);
}

/// Verify files, which the tests find in the directory of the crate.
#[test]
fn verify_files() {
    assert_eq!(complete_file("load Car", 5), ["Cargo.toml "]);
    assert_eq!(complete_file("load sr", 5), ["src/"]);
    let words = complete_file("load local:src/shell/ter", 5);
    assert_eq!(words, ["local:src/shell/terminal.rs "]);
    assert!(complete_file("load remote:Car", 5).is_empty());
    assert!(complete_file("load missing/", 5).is_empty());
    assert_eq!(complete_file("load src/shell/t", 5).len(), 2);
    // The start does not fit the line.
    assert!(complete_file("load", 9).is_empty());
}

/// Verify that a command of the shell gets files without the debugger.
#[test]
fn verify_shell() {
    let mut ask = |_: &str| -> Completion { panic!("not needed") };
    let completion = complete_line("!cat Car", &mut ask);
    assert_eq!(completion.start, 5);
    assert_eq!(completion.words, ["Cargo.toml "]);
    assert_eq!(complete_line("!sr", &mut ask).start, 1);
}
