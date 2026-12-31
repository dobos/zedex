//! Checks `zdb` against the debugger of a 48K Spectrum.

use std::fs;
use std::io::Write;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Output, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use zemu::debug::{DebugMode, Tool, debug_machine};
use zemu::host::files::FileAccess;
use zemu::target::platform::spectrum::device::tape::{TapeDrive, TapeTool};
use zemu::target::platform::spectrum::model::spectrum48::SPECTRUM_48;
use zemu::target::platform::spectrum::rom::ROM_SIZE;
use zemu::target::platform::spectrum::rom::basic48::basic::BasicTool;
use zemu::target::platform::spectrum::screenshot::ScreenDumpTool;

const ROM_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/spectrum-roms/48.rom"
);

/// Number of ports that the tests have tried.
static PORT_COUNT: AtomicU16 = AtomicU16::new(0);

/// Find a free port.
///
/// # Returns
/// Its number. No other test gets it.
///
/// # Details
/// The system gives ports above these to every program that asks, and to each
/// connection. The port must not be opened here: if another test starts a
/// program at this moment, that program has it for an instant, too, and the
/// emulator finds it in use.
fn find_port() -> u16 {
    let first = 20_000 + (process::id() % 1_000) as u16 * 10;
    loop {
        let port = first + PORT_COUNT.fetch_add(1, Ordering::Relaxed);
        if TcpStream::connect(("127.0.0.1", port)).is_err() {
            return port;
        }
    }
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
    run_zdb_in(Path::new("."), port, script)
}

/// Run `zdb` with a script in a certain directory.
///
/// # Arguments
/// * `directory` - The directory.
/// * `port` - Port of the debugger.
/// * `script` - Commands, one per line.
///
/// # Returns
/// What the program printed and its exit status.
fn run_zdb_in(directory: &Path, port: u16, script: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_zdb"))
        .current_dir(directory)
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
        let machine = SPECTRUM_48.build_machine(vec![0; ROM_SIZE]).unwrap();
        let files = FileAccess::default();
        let tools = vec![Box::new(ScreenDumpTool::new(files.clone())) as _];
        let mode = DebugMode::Wait(port);
        debug_machine(machine, tools, &[], mode, None, &files).unwrap();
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
        let machine = SPECTRUM_48.build_machine(vec![0; ROM_SIZE]).unwrap();
        let mode = DebugMode::Wait(port);
        let files = FileAccess::default();
        debug_machine(machine, vec![], &[], mode, None, &files).unwrap();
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

/// Start an emulator with a tape drive in a thread.
///
/// # Arguments
/// * `port` - Port of the debugger.
///
/// # Returns
/// The thread, which ends with `quit`.
fn start_emulator(port: u16) -> JoinHandle<()> {
    thread::spawn(move || {
        let rom = fs::read(ROM_FILE).expect("ROM");
        let mut machine = SPECTRUM_48.build_machine(rom).unwrap();
        let files = FileAccess::default();
        let drive = TapeDrive::connect(&mut machine, &files);
        let tools: Vec<Box<dyn Tool>> = vec![
            Box::new(BasicTool::new(SPECTRUM_48.frame_length)),
            Box::new(TapeTool::new(drive)),
        ];
        let mode = DebugMode::Wait(port);
        debug_machine(machine, tools, &[], mode, None, &files).unwrap();
    })
}

/// Create an empty directory for a test.
///
/// # Arguments
/// * `name` - Its name.
///
/// # Returns
/// Its path.
fn create_directory(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir(&path).unwrap();
    path
}

/// Verify files on both sides, which have different directories here.
#[test]
fn verify_files() {
    let port = find_port();
    let emulator = start_emulator(port);
    run_script(port, "");
    let near = create_directory("near");
    let far = create_directory("far").display().to_string();
    fs::write(near.join("a.bin"), [0x3E, 0x05]).unwrap();
    let names = "zasm-debug 1\narea 8000 2\nlabel 8000 start\n";
    fs::write(near.join("a.dbg"), names).unwrap();
    // The shell works in a script of this side, but not in one of the other.
    fs::write(near.join("near.txt"), "!echo from near\nset a 77\n").unwrap();
    fs::write(format!("{far}/far.txt"), "!echo from far\n").unwrap();
    let output = run_zdb_in(
        &near,
        port,
        &format!(
            "load a.bin 8000\npeek start\nsave local:b.bin 8000 2\n\
             save remote:{far}/c.bin 8000 2\nload remote:{far}/c.bin 9000\n\
             peek 9000\nload missing.bin 8000\nload remote:a.bin 8000\n\
             source near.txt\nsource remote:{far}/far.txt\n!exit 3\n\
             !cp b.bin d.bin\nload d.bin A000\npeek A001\n"
        ),
    );
    let output = String::from_utf8(output.stdout).unwrap();
    for text in [
        "1 names loaded from a.dbg",
        "> peek start\n8000: 3E",
        "9000: 3E",
        "! missing.bin: No such file",
        "! remote:a.bin: No such file",
        "\nfrom near\n> set a 77",
        "! commands of the shell work only in zdb",
        "! the command failed: exit status: 3",
        "A001: 05",
    ] {
        assert!(output.contains(text), "{text}: {output}");
    }
    assert!(!output.contains("\nfrom far"));
    assert!(!output.contains('\u{1}'));
    assert_eq!(fs::read(near.join("b.bin")).unwrap(), [0x3E, 0x05]);
    assert_eq!(fs::read(format!("{far}/c.bin")).unwrap(), [0x3E, 0x05]);
    run_zdb(port, "quit\n");
    emulator.join().unwrap();
}

/// Verify source lines that `zdb` sends, also from another directory.
#[test]
fn verify_source_lines() {
    let port = find_port();
    let emulator = start_emulator(port);
    run_script(port, "");
    let directory = create_directory("lines");
    fs::create_dir(directory.join("inc")).unwrap();
    let elsewhere = create_directory("elsewhere");
    // CALL sub; JR main; sub: RET
    let code = [0xCD, 0x05, 0x80, 0x18, 0xFB, 0xC9];
    fs::write(directory.join("a.bin"), code).unwrap();
    let main = "include \"inc/sub.asm\"\nmain:\n    CALL sub\n    JR main\n";
    fs::write(directory.join("a.asm"), main).unwrap();
    fs::write(directory.join("inc/sub.asm"), "sub:\n    RET\n").unwrap();
    // Assembled in the directory above.
    let names = "zasm-debug 1\narea 8000 6\nlabel 8000 main\n\
                 label 8005 sub\nfile 1 lines/a.asm\n\
                 file 2 lines/inc/sub.asm\nfile 3 lines/gone.asm\n\
                 code 8000 3 1 3\ncode 8003 2 1 4\ncode 8005 1 2 2\n\
                 used 8005 1 3 1\n";
    fs::write(directory.join("a.dbg"), names).unwrap();
    let script = "set sp 0\nbreak a.asm:4\nset pc main\nline\nlist\nrun\n";
    let near_script = format!("load a.bin 8000\n{script}");
    let program = directory.join("a.bin");
    let far_script = format!("load {} 8000\n{script}", program.display());
    for (directory, script) in
        [(&directory, near_script), (&elsewhere, far_script)]
    {
        let output = run_zdb_in(directory, port, &script);
        let output = String::from_utf8(output.stdout).unwrap();
        for text in [
            "source not loaded: lines/gone.asm was not found",
            "breakpoint at 8003 main+3, a.asm:4\n",
            "+17 T-states\n",
            "sub:\nsub.asm:2      RET\nused in gone.asm:1\n8005  C9",
            "> list\nsub.asm\n     1  sub:\n>    2      RET\n>",
            "breakpoint reached\n+10 T-states\n",
            "main+3:\na.asm:4      JR main\n8003  18 FB",
        ] {
            assert!(output.contains(text), "{text}: {output}");
        }
    }
    run_zdb(port, "quit\n");
    emulator.join().unwrap();
}

/// Verify that a recording survives when `zdb` leaves in the middle.
#[test]
fn verify_interrupted_recording() {
    let port = find_port();
    let emulator = start_emulator(port);
    run_script(port, "");
    let directory = create_directory("recording");
    fs::write(directory.join("x.tap"), "in the way").unwrap();
    // Stop when the header is saved, but not the data.
    let output = run_zdb_in(
        &directory,
        port,
        "cycles #10000000\nbasic SAVE \"x\"CODE 0,5\npress enter\n\
         tape record x-2.tap\nstep\nbreak 04C2\nrun\n",
    );
    let output = String::from_utf8(output.stdout).unwrap();
    let suggestion = "suggestion: tape record x-2.tap\n";
    assert!(output.contains(suggestion), "{output}");
    assert!(output.contains("breakpoint reached"), "{output}");
    let header = fs::read(directory.join("x-2.tap")).unwrap();
    assert_eq!(header.len(), 21);

    // The machine went on, and waits because zdb is gone.
    let output = run_zdb_in(
        &directory,
        port,
        "tape record y.tap\ndelete all\ncycles #10000000\ntape\n",
    );
    let output = String::from_utf8(output.stdout).unwrap();
    assert!(output.contains("zdb, which is not connected"), "{output}");
    assert!(output.contains("not recording"), "{output}");
    let tape = fs::read(directory.join("y.tap")).unwrap();
    assert_eq!(tape[..21], header);
    assert_eq!(tape.len(), 21 + 9);
    run_zdb(port, "quit\n");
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
