//! Tests of the module `transfer`.

use super::*;

/// Verify that all requests and replies arrive as they were sent.
#[test]
fn verify_lines() {
    let bytes: Vec<u8> = (0..=255).collect();
    for request in [
        FileRequest::Check("a b.tap".to_string()),
        FileRequest::Read("../ä.dbg".to_string()),
        FileRequest::Write("my file".to_string(), bytes.clone()),
        FileRequest::Write("empty".to_string(), Vec::new()),
    ] {
        assert_eq!(FileRequest::decode(&request.encode()), Some(request));
    }
    for reply in [
        FileReply::Time(1_800_000_000_000),
        FileReply::Missing,
        FileReply::Contents(bytes),
        FileReply::Contents(Vec::new()),
        FileReply::Stored,
        FileReply::Failed("no such file".to_string()),
    ] {
        // The debugger removes spaces at the end of a line.
        let line = reply.encode();
        assert_eq!(FileReply::decode(line.trim()), Some(reply));
    }
}

/// Verify that damaged lines are rejected.
#[test]
fn verify_damaged_lines() {
    for line in ["read a", "\u{1}read", "\u{1}write 0 a", "\u{1}x a"] {
        assert_eq!(FileRequest::decode(line), None, "{line}");
    }
    for line in ["", "stored", "\u{1}contents 0G", "\u{1}time x"] {
        assert_eq!(FileReply::decode(line), None, "{line}");
    }
}

/// Verify where sources are looked for.
#[test]
fn verify_source_places() {
    let list = |debug_file: &str, source: &str| {
        let places =
            list_source_places(Path::new(debug_file), Path::new(source));
        let places = places.iter().map(|path| path.display().to_string());
        places.collect::<Vec<_>>().join(" ")
    };
    let places = "a/b/c.asm x/a/b/c.asm x/b/c.asm x/c.asm";
    assert_eq!(list("x/y.dbg", "a/b/c.asm"), places);
    assert_eq!(list("y.dbg", "c.asm"), "c.asm");
    assert_eq!(list("x/y.dbg", "../c.asm"), "../c.asm x/c.asm");
    assert_eq!(list("x/y.dbg", "/a/c.asm"), "/a/c.asm x/a/c.asm x/c.asm");
}
