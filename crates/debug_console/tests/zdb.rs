//! Checks `zdb` against the debugger of a 48K Spectrum.

use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Duration;

use machine_driver::debugging::{DebugMode, debug_machine};
use spectrum::spectrum_48k::{ROM_SIZE, build_machine};
use spectrum::tools::ScreenDumpTool;

/// Find a TCP port that nobody uses.
///
/// # Returns
/// The port.
fn find_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

/// Run `zdb` with a script.
///
/// # Arguments
/// * `port` - Port of the debugger.
/// * `script` - Commands, one per line.
///
/// # Returns
/// What the program printed and its exit status.
fn run_zdb(port: u16, script: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_zdb"))
        .args(["--port", &port.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("zdb");
    // Without a debugger, zdb may end before it reads the script.
    let _ = child.stdin.take().unwrap().write_all(script.as_bytes());
    child.wait_with_output().unwrap()
}

/// Run `zdb` as soon as the debugger listens.
///
/// # Arguments
/// * `port` - Port of the debugger.
/// * `script` - Commands, one per line.
///
/// # Returns
/// What the program printed.
fn run_script(port: u16, script: &str) -> String {
    for _ in 0..100 {
        let output = run_zdb(port, script);
        if output.status.success() {
            return String::from_utf8(output.stdout).unwrap();
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("the debugger does not listen");
}

/// Verify two sessions with a machine that adds a command of its own.
#[test]
fn verify_sessions() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let picture = directory.join("zdb.png");
    let _ = fs::remove_file(&picture);
    let script = directory.join("zdb.txt");
    fs::write(&script, "step\nstep\n").unwrap();

    let port = find_port();
    let emulator = thread::spawn(move || {
        // The ROM contains only NOP instructions and never stops.
        let machine = build_machine(vec![0; ROM_SIZE]).unwrap();
        let tools = vec![Box::new(ScreenDumpTool) as _];
        debug_machine(machine, tools, &[], DebugMode::Wait(port), None)
            .unwrap();
    });

    let output = run_script(
        port,
        &format!(
            "source {}\nregisters\ndumpscreen {}\nfoo\n",
            script.display(),
            picture.display()
        ),
    );
    let last_step = output.rfind("> step").unwrap();
    assert!(last_step < output.find("> registers").unwrap());
    assert!(output.contains("PC 0002"));
    assert!(output.contains("! unknown command foo"));
    assert!(output.ends_with("detached, the machine runs on\n"));
    assert!(fs::read(picture).unwrap().starts_with(b"\x89PNG"));

    let output = run_script(port, "registers\nquit\nstep\n");
    assert!(!output.contains("PC 0002"), "the machine ran on");
    assert!(output.ends_with("> quit\n"), "nothing after quit");
    emulator.join().unwrap();
}

/// Verify that `quit` ends the program while its input is still open.
#[test]
fn verify_open_input() {
    let port = find_port();
    let emulator = thread::spawn(move || {
        let machine = build_machine(vec![0; ROM_SIZE]).unwrap();
        debug_machine(machine, vec![], &[], DebugMode::Wait(port), None)
            .unwrap();
    });
    run_script(port, "");
    let mut child = Command::new(env!("CARGO_BIN_EXE_zdb"))
        .args(["--port", &port.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("zdb");
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"quit\n").unwrap();
    assert!(child.wait().unwrap().success());
    drop(input);
    emulator.join().unwrap();
}

/// Verify the error message if there is no emulator.
#[test]
fn verify_missing_debugger() {
    let output = run_zdb(find_port(), "");
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(message.contains("no debugger on port"));
}
