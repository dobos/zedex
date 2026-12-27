//! Tests of the module `file_server`.

use super::*;

/// Verify that only files from commands are allowed.
#[test]
fn verify_names() {
    let mut server = FileServer::default();
    server.remember_line("tape run --stop  my game.tap");
    server.remember_line("load local:a.bin 8000");
    for name in ["my game.tap", "a.bin"] {
        assert!(server.is_named(name, false), "{name}");
    }
    for name in ["my game.dbg", "a.dbg"] {
        assert!(server.is_named(name, true), "{name}");
        assert!(!server.is_named(name, false), "{name}");
    }
    for name in ["game", "y game.tap", "b.bin", "/etc/passwd", ""] {
        assert!(!server.is_named(name, true), "{name}");
    }
    let request = FileRequest::Read("/etc/passwd".to_string());
    let reply = server.answer_request(&request);
    assert!(matches!(reply, FileReply::Failed(_)));
    let request = FileRequest::Check("missing.tap".to_string());
    assert_eq!(server.answer_request(&request), FileReply::Missing);
}

/// Verify that a debug file allows its sources, but nothing else.
#[test]
fn verify_sources() {
    let root = env::temp_dir().join(format!("zdb-{}", std::process::id()));
    let near = root.join("near");
    fs::create_dir_all(near.join("inc")).unwrap();
    let write = |name: &str, text: &str| {
        fs::write(root.join(name), text).unwrap();
    };
    let get_name = |name: &str| root.join(name).to_str().unwrap().to_string();
    write("near/inc/a.asm", "NOP");
    write("near/other.asm", "NOP");
    write("secret", "x");
    let secret = get_name("secret");
    let names =
        format!("zasm-debug 1\nfile 1 src/inc/a.asm\nfile 2 {secret}\n");
    write("near/a.dbg", &names);

    let mut server = FileServer::default();
    let program = get_name("near/a.tap");
    server.remember_line(&format!("tape run {program}"));
    let mut can_read = |name: &str| {
        let request = FileRequest::Read(get_name(name));
        matches!(server.answer_request(&request), FileReply::Contents(_))
    };
    assert!(!can_read("near/inc/a.asm"), "nothing has named it yet");
    assert!(can_read("near/a.dbg"));
    assert!(can_read("near/inc/a.asm"));
    assert!(!can_read("near/other.asm"));
    assert!(!can_read("secret"), "it is not below the debug file");

    // A debug file from the emulator could name anything.
    let mut server = FileServer::default();
    let debug_file = get_name("near/b.dbg");
    server.remember_line(&format!("save {debug_file} 0 10"));
    let request = FileRequest::Write(debug_file.clone(), names.into_bytes());
    assert_eq!(server.answer_request(&request), FileReply::Stored);
    for (name, is_allowed) in
        [(debug_file, true), (get_name("near/inc/a.asm"), false)]
    {
        let reply = server.answer_request(&FileRequest::Read(name));
        let is_sent = matches!(reply, FileReply::Contents(_));
        assert_eq!(is_sent, is_allowed);
    }
    fs::remove_dir_all(root).unwrap();
}
