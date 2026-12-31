//! Checks the debugger of the driver as a user would use it.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

const ROM_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/spectrum-roms/48.rom"
);

/// Get the path of a temporary file.
///
/// # Arguments
/// * `name` - Name of the file.
///
/// # Returns
/// The path in the build directory.
fn get_path(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    path.to_str().unwrap().to_string()
}

/// Copy the ROM, so that no names are loaded with it.
///
/// # Returns
/// Path of the copy.
fn copy_rom() -> &'static str {
    static COPY: OnceLock<String> = OnceLock::new();
    COPY.get_or_init(|| {
        let path = get_path("console.rom");
        fs::copy(ROM_FILE, &path).unwrap();
        path
    })
}

/// Start the driver.
///
/// # Arguments
/// * `options` - Options in addition to the ROM.
///
/// # Returns
/// The running program.
fn start_driver(options: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_spectrum48"))
        .args(["--rom", copy_rom()])
        .args(options)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("driver")
}

/// Run a script in the console of the debugger.
///
/// # Arguments
/// * `script` - Commands, one per line.
///
/// # Returns
/// Everything the program printed.
fn run_script(script: &str) -> String {
    let mut child = start_driver(&["--debug", "console"]);
    let mut input = child.stdin.take().unwrap();
    input.write_all(script.as_bytes()).unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

/// A client talks to the debugger over TCP.
struct Client {
    stream: TcpStream,
}

impl Client {
    /// Connect to a debugger and skip its greeting.
    ///
    /// # Arguments
    /// * `address` - Address and port.
    ///
    /// # Returns
    /// The client.
    fn connect(address: &str) -> Self {
        let stream = TcpStream::connect(address).unwrap();
        let timeout = Some(Duration::from_secs(20));
        stream.set_read_timeout(timeout).unwrap();
        let mut client = Self { stream };
        client.read_reply();
        client
    }

    /// Read until the next prompt.
    ///
    /// # Returns
    /// The text before the prompt.
    fn read_reply(&mut self) -> String {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\n> ") {
            let mut byte = [0];
            self.stream.read_exact(&mut byte).unwrap();
            bytes.push(byte[0]);
        }
        String::from_utf8(bytes).unwrap()
    }

    /// Send a line without waiting for the reply.
    ///
    /// # Arguments
    /// * `line` - The command.
    fn send_line(&mut self, line: &str) {
        self.stream
            .write_all(format!("{line}\n").as_bytes())
            .unwrap();
    }

    /// Send a command and wait for the reply.
    ///
    /// # Arguments
    /// * `line` - The command.
    ///
    /// # Returns
    /// The reply.
    fn send_command(&mut self, line: &str) -> String {
        self.send_line(line);
        self.read_reply()
    }
}

/// Read the output of the driver until a line contains a text.
///
/// # Arguments
/// * `output` - Output of the driver.
/// * `text` - The text.
///
/// # Returns
/// The line.
fn wait_for_line(output: &mut BufReader<ChildStdout>, text: &str) -> String {
    loop {
        let mut line = String::new();
        let size = output.read_line(&mut line).unwrap();
        assert_ne!(size, 0, "the driver ended before: {text}");
        if line.contains(text) {
            return line.trim().to_string();
        }
    }
}

/// Verify a scripted session from reset to the copyright message.
#[test]
fn verify_script() {
    let picture = get_path("console.png");
    let _ = fs::remove_file(&picture);
    let output = run_script(&format!(
        "; the ROM starts with DI\n\
         disassemble 0 3\nbreak 1295\nrun\ncalls\npeek $pc\n\
         cycles #1000000\nscreenshot {picture}\ndevices\nfoo\nquit\nstep\n"
    ));
    assert!(output.contains("0000  F3           DI\n"));
    assert!(output.contains("0002  11 FF FF     LD DE,0xFFFF\n"));
    assert!(output.contains("breakpoint reached\n"));
    assert!(output.contains("\n1295  "));
    assert!(output.contains(
        "memory\n  rom0: 4000 bytes, read only, visible at 0000-3FFF\n  \
         low: 4000 bytes, read and write, contended, visible at 4000-7FFF\n  \
         high: 8000 bytes, read and write, visible at 8000-FFFF\nula\n  \
         port 00FE (every xxxxxxxx xxxxxxx0): in: keyboard and tape; \
         out: border, speaker and tape\n  register ula.border: "
    ));
    assert!(output.contains("! unknown command foo"));
    assert!(output.ends_with("> quit\n"), "nothing after quit");
    let bytes = fs::read(picture).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"));
}

/// Verify loading, changing, saving and running a program.
#[test]
fn verify_memory_commands() {
    let program = get_path("program.bin");
    let copy = get_path("copy.bin");
    // LD HL,1234; HALT
    fs::write(&program, [0x21, 0x34, 0x12, 0x76]).unwrap();
    let output = run_script(&format!(
        "load {program} 8000\npoke 8002 56\nset pc 8000\nstep 2\n\
         save {copy} 8000 4\nfill 9000 20 41\ndump 9000 10\n\
         poke 0 AA\npeek 0\ndump rom0@0 2\ndump high@$pc 10\ndump high@2 1\n\
         dump rom0@4000\ndump rom9@0\npoke 8000 100\n\
         load {program} FFFE\nhistory 1\n"
    ));
    assert!(output.contains("HL 5634"));
    assert!(output.contains("(halted)\n"));
    assert_eq!(fs::read(copy).unwrap(), [0x21, 0x34, 0x56, 0x76]);
    assert!(output.contains("41 41  AAAAAAAAAAAAAAAA\n"));
    assert!(output.contains("0000: AA (#170)\n"));
    assert!(output.contains("0000  AA AF "));
    assert!(output.contains("! high ends at 7FFF\n"), "PC is 8003");
    assert!(output.contains("0002  56"));
    assert!(output.contains("! rom0 ends at 3FFF\n"));
    assert!(output.contains("! there is no memory rom9, see devices\n"));
    assert!(output.contains("! 100 is above FF\n"));
    assert!(output.contains("! the bytes do not fit below 10000\n"));
    assert!(output.contains("8003  76           HALT\n"));
}

/// Verify that ports can be read and written without the CPU.
#[test]
fn verify_port_commands() {
    let output = run_script(
        "break 11DC\npress enter\nin BFFE\nin 7FFE\nin FF\nout FE 12\nin FE\n\
         devices\nout FE\nout FE 100\nregisters\nquit\n",
    );
    assert!(
        output.contains("port BFFE: BE (#190)\n"),
        "ENTER is pressed"
    );
    assert!(output.contains("port 7FFE: BF (#191)\n"));
    assert!(output.contains("port 00FF: FF (#255)\n"), "nobody answers");
    assert!(output.contains("12 written to port 00FE\n"));
    assert!(output.contains("register ula.border: 2\n"));
    assert!(output.contains("register ula.speaker: 1\n"));
    assert!(output.contains("! an argument is missing, see help\n"));
    assert!(output.contains("! 100 is above FF\n"));
}

/// Verify that a script file runs before the commands that follow.
#[test]
fn verify_source() {
    let script = get_path("script.txt");
    fs::write(&script, "step\nstep\n").unwrap();
    let output = run_script(&format!("source {script}\nregisters\n"));
    let second_step = output.rfind("> step").unwrap();
    assert!(second_step < output.find("> registers").unwrap());
    assert!(output.contains("PC 0002"));
}

/// Verify waiting for a debugger, pausing, detaching and attaching again.
#[test]
fn verify_connections() {
    let mut child = start_driver(&["--debug", "wait", "--debug-port", "0"]);
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let line = wait_for_line(&mut output, "listens on");
    let address = line.rsplit(' ').next().unwrap().to_string();

    let mut client = Client::connect(&address);
    assert!(client.send_command("registers").contains("T-states: 0 "));
    client.send_line("run");
    client.send_line("registers");
    client.send_line("pause");
    assert!(client.read_reply().contains("paused\n"));
    assert!(client.read_reply().contains("T-states: "));
    client.send_line("detach");
    wait_for_line(&mut output, "machine is running");

    let mut client = Client::connect(&address);
    assert!(client.send_command("step").contains("SP "));
    // Going away without a word pauses the machine, even while it runs.
    client.send_line("run");
    drop(client);
    wait_for_line(&mut output, "machine is paused");

    let mut client = Client::connect(&address);
    let first = client.send_command("registers");
    assert_eq!(first, client.send_command("registers"));
    client.send_line("quit");
    assert!(child.wait().unwrap().success());
}

/// Verify that someone who gave up waiting does not pause the machine.
#[test]
fn verify_abandoned_connection() {
    let mut child = start_driver(&["--debug", "wait", "--debug-port", "0"]);
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let line = wait_for_line(&mut output, "listens on");
    let address = line.rsplit(' ').next().unwrap().to_string();
    let mut client = Client::connect(&address);
    drop(TcpStream::connect(&address).unwrap());
    client.send_line("detach");
    wait_for_line(&mut output, "debugger detached");
    for _ in 0..2 {
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        assert_eq!(line, "machine is running\n");
    }
    let mut client = Client::connect(&address);
    client.send_line("quit");
    assert!(child.wait().unwrap().success());
}

/// Verify that `listen` runs at once and stops when someone connects.
#[test]
fn verify_listening() {
    let mut child = start_driver(&["--debug", "listen", "--debug-port", "0"]);
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let line = wait_for_line(&mut output, "listens on");
    let address = line.rsplit(' ').next().unwrap().to_string();
    wait_for_line(&mut output, "machine is running");
    let mut client = Client::connect(&address);
    let reply = client.send_command("registers");
    assert!(!reply.contains("T-states: 0 "));
    client.send_line("quit");
    assert!(child.wait().unwrap().success());
}

/// Verify all commands that use source lines, with a macro used twice.
#[test]
fn verify_source_commands() {
    let path = get_path("source.dbg");
    let source = get_path("source.asm");
    let missing = get_path("missing.asm");
    let text = format!(
        "zasm-debug 1\narea 8000 6\nproc 8000 6 main\nfile 1 {source}\n\
         file 2 {missing}\ncode 8000 1 1 2\ncode 8001 1 1 2\n\
         code 8002 2 1 7\ncode 8004 2 2 1\nused 8000 1 1 5\n\
         used 8001 1 1 6\n"
    );
    fs::write(&path, text).unwrap();
    // Written after the debug file.
    std::thread::sleep(Duration::from_millis(20));
    fs::write(
        &source,
        "macro twice\n  INC A\u{1B}\nend\nmain:\n  twice\n  twice\n  JR 8004\n",
    )
    .unwrap();
    // INC A; INC A; JR 8004; JR 8000
    let output = run_script(&format!(
        "line\npoke 8000 3C 3C 18 00 18 FA\nsymbols {path}\nset pc main\n\
         break source.asm:2\nbreak\nuntil source.asm:2\n\
         delete source.asm:6\ndelete source.asm:6\ndelete all\n\
         nextline\nline\nuntil source.asm:7\nstep\nline\nlist main 3\n\
         list source.asm:7\nlist source.asm:8\nlist missing.asm:1\n\
         list 0\nbreak source.asm:x\nbreak other.asm:1\nline 5\n"
    ));
    for expected in [
        "! no source is known;",
        "source.asm is newer than the debug file\n",
        "missing.asm was not found\n",
        "breakpoint at 8000 main, source.asm:2, used in source.asm:5\n\
         breakpoint at 8001 main+1, source.asm:2, used in source.asm:6\n",
        "> break\nsource.asm:2    INC A?\nused in source.asm:5    twice\n\
         main:\n8000  3C ",
        "! source.asm:2 has code at 2 addresses (decimal), use break\n",
        "breakpoint at 8001 removed\n",
        "! no breakpoint at source.asm:6\n",
        "> nextline\n+4 T-states\n",
        // The file of the place is known, but not its text.
        "+12 T-states\n",
        "main+4:\nmissing.asm:1\n8004  18 FA",
        // The line without source is passed over.
        "> list main 3\nsource.asm\n     1  macro twice\n\
         >    2    INC A?\n     3  end\n>",
        "     7    JR 8004\n>",
        "! source.asm has only 7 lines (decimal)\n",
        "! the source missing.asm was not loaded\n",
        "! no source line belongs to 0000\n",
        "! source.asm:x needs a line number",
        "! no program has a source file other.asm\n",
        "! too many arguments",
    ] {
        assert!(output.contains(expected), "{expected}: {output}");
    }
}

/// Verify selecting frames and showing the stack.
#[test]
fn verify_frames() {
    let path = get_path("frames.dbg");
    let source = get_path("frames.asm");
    let text = format!(
        "zasm-debug 1\narea 8000 20\nproc 8000 8 main\nproc 8010 6 sub\n\
         label 8018 leaf\nfile 1 {source}\ncode 8003 1 1 2\n\
         code 8004 3 1 3\n"
    );
    fs::write(&path, text).unwrap();
    fs::write(&source, "main:\n  PUSH HL\n  CALL sub\n").unwrap();
    // main: LD HL,leaf; PUSH HL; CALL sub; NOP
    // sub: PUSH IX; DEC SP; CALL leaf. leaf: NOP
    let output = run_script(&format!(
        "poke 8000 21 18 80 E5 CD 10 80 00\n\
         poke 8010 DD E5 3B CD 18 80\nsymbols {path}\nset pc main\n\
         set sp 9000\nset ix 8FFB\npoke 8FF9 77\nstack 1\ncalls\nup\n\
         until leaf\ndown\nframe 3\nup\nup\nup\n\
         registers\ncalls\nlist\nstack 1\n\
         disassemble\nstep\nframe\nstack 7\nup\nstack 1 --raw\n\
         poke 8FFC 09\nstack 3\n\
         set pc main\nframe\n"
    ));
    for expected in [
        "> stack 1\nframe 0, at 8000 main\n  9000  00",
        "> calls\nno calls\n> up\n! the last frame is 0\n",
        "> down\n! this is the innermost frame\n",
        "> frame 3\n! the last frame is 2\n",
        "> up\nframe 1 of 2, calling at\nsub+3:\n8013  CD 18 80 ",
        "> up\nframe 2 of 2, calling at\nmain+4:\nframes.asm:3    CALL sub\n\
         8004  CD 10 80     CALL sub\n> up\n! the last frame is 2\n",
        "HL 8018  IX 8FFB  IY 0000  SP 8FFE\n",
        "> registers\nframe 2, when it was left:\nAF ",
        "> calls\n  0  8018 leaf  called from 8013 sub+3, \
         returns to 8016 sub+6\n",
        "\n  1  8010 sub  called from 8004 main+4, returns to 8007 main+7\n\
         > 2  8004 main+4  first call known\n",
        "> list\nframes.asm\n     1  main:\n     2    PUSH HL\n>    3  ",
        "> stack 1\nframe 2, at 8004 main+4, frames.asm:3\n\
         \x20 8FFE  8018  leaf\n",
        "> disassemble\n8004  CD",
        // The machine has run, so the current routine is selected again.
        "> frame\nframe 0 of 2, now at\nleaf+1:\n",
        "> stack 7\nframe 0, at 8019 leaf+1\n\
         \x20 8FF7  8016  returns to 8016 sub+6  <- sp\n\
         frame 1, at 8013 sub+3\n\
         \x20 8FF9  77\n\
         \x20 8FFA  8FFB  <- ix at the high byte\n\
         \x20 8FFC  8007  returns to 8007 main+7\n\
         frame 2, at 8004 main+4, frames.asm:3\n\
         \x20 8FFE  8018  leaf\n",
        "> stack 1 --raw\nframe 1, at 8013\n",
        "8FFC  8009  returns to 8009 main+9, changed from 8007\n",
        "> frame\nframe 0 of 2, now at\nmain:\n",
    ] {
        assert!(output.contains(expected), "{expected}: {output}");
    }
}

/// Verify names from a debug file in all commands that show addresses.
#[test]
fn verify_symbols() {
    let path = get_path("names.dbg");
    let text = "zasm-debug 1\narea 8000 8\nproc 8000 4 main\n\
                proc 8004 2 add\nlabel 8005 add.end\nconstant 5 FIVE\n";
    fs::write(&path, text).unwrap();
    // CALL add; RET; add: NOP; .end: RET
    let output = run_script(&format!(
        "poke 8000 CD 04 80 C9 00 C9\n\
         break add\n\
         symbols {path}\n\
         break add\n\
         set pc main\n\
         run\n\
         calls\n\
         step\n\
         break\n\
         disassemble main 2\n\
         history 2\n\
         history --raw 2\n\
         calls --raw\n\
         disassemble main --raw 1\n\
         peek main+4\n\
         peek 0xadd\n\
         symbols\n\
         symbols --list\n\
         symbols --list ADD.\n\
         break nowhere\n\
         symbols clear\n\
         symbols {path}x\n\
         break main\n"
    ));
    for expected in [
        "breakpoint at 0ADD\n",
        "4 names loaded (decimal)\n",
        "breakpoint at 8004 add\n",
        "main:\n8000  CD 04 80     CALL add\n",
        "breakpoint reached\n",
        "add:\n8004  00           NOP\n",
        "> 0  8004 add  called from 8000 main, returns to 8003 main+3\n",
        "add.end:\n8005  C9           RET\n",
        "main:\n8000  CD 04 80     CALL add\n8003  C9           RET\n",
        "8000  CD 04 80     CALL add\n",
        "8000  CD 04 80     CALL 0x8004\n",
        "> 0  8004  called from 8000, returns to 8003\n",
        "--raw 1\n8000  CD 04 80     CALL 0x8004\n",
        "8004: 00",
        "0ADD: ",
        "4 names from ",
        "ADD.\n",
        "names.dbg\n  8005  add.end\n",
        "  0005  FIVE\n  8000  main\n  8004  add\n  8005  add.end\n",
        "! nowhere is neither a number nor a name\n",
        "all names forgotten\n",
        "! main is neither a number nor a name\n",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
}

/// Verify that the names of the ROM are there from the start.
#[test]
fn verify_names_of_rom() {
    let rom = get_path("named_rom.rom");
    let names = get_path("named_rom.dbg");
    fs::copy(ROM_FILE, &rom).unwrap();
    let text = "zasm-debug 1\narea 0000 4000\nlabel 0000 START\n\
                label 11CB START_NEW\n";
    fs::write(&names, text).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_spectrum48"))
        .args(["--rom", &rom, "--debug", "console"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let script = b"break START_NEW\nrun\nhistory 1\n";
    child.stdin.take().unwrap().write_all(script).unwrap();
    let output = child.wait_with_output().unwrap();
    let output = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "2 names loaded from ",
        "breakpoint at 11CB START_NEW\n",
        "START_NEW:\n11CB ",
        "0005  C3 CB 11     JP START_NEW\n",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
}

/// Verify that `load` finds the names of a program.
#[test]
fn verify_names_of_file() {
    let names = get_path("named_program.dbg");
    let program = get_path("named_program.bin");
    fs::write(&names, "zasm-debug 1\narea 8000 2\nlabel 8001 end\n").unwrap();
    fs::write(&program, [0, 0xC9]).unwrap();
    // Files written this quickly after each other can have the same time.
    let file = fs::File::options().write(true).open(&names).unwrap();
    file.set_modified(std::time::SystemTime::UNIX_EPOCH)
        .unwrap();
    let output = run_script(&format!(
        "load {program} 9000\nload {program} 8000\ndisassemble end 1\n"
    ));
    let output = output.replace(&names, "named_program.dbg");
    for expected in [
        "no names loaded: named_program.dbg belongs to a program at",
        "1 names loaded from named_program.dbg (decimal)\n",
        "end:\n8001  C9           RET\n",
    ] {
        assert!(output.contains(expected), "{expected}\n{output}");
    }
    assert!(output.contains("names are older"), "{output}");
}

/// Verify that a script records a program and finds the suggestions.
#[test]
fn verify_tape_requests() {
    let path = get_path("requests.tap");
    let _ = fs::remove_file(&path);
    let output = run_script(&format!(
        "cycles #10000000\nbasic 10 REM\nbasic SAVE \"x\"\npress enter\n\
         tape foo\ntape record {path}\nstep\nhistory 1\ncycles #10000000\n\
         tape\nreset\ncycles #10000000\nbasic LOAD \"\"\n"
    ));
    assert!(output.contains(
        "wants to save to tape: Program: x, 6 bytes (decimal); \
         not recording\nrun goes on, but nothing is stored\n\
         suggestion: tape record x.tap\n"
    ));
    assert!(!output.contains("keys may still be pressed"));
    assert!(output.contains("! tape has no command foo"));
    assert!(output.contains("a drive has done the work of the routine\n"));
    assert!(
        output.contains("04C2 SA_BYTES  (done by a drive)\n")
            || output.contains("04C2  (done by a drive)\n")
    );
    assert!(output.contains("entered, the program needs a tape\n"));
    assert!(output.contains("run goes on without\nsuggestion: tape play \n"));
    // Two bytes of length, kind and checksum for each block.
    assert_eq!(fs::read(&path).unwrap().len(), 4 + 17 + 4 + 6);
}

/// Verify the tape options, and runs without a debugger.
#[test]
fn verify_tape_options() {
    let path = get_path("option.tap");
    let _ = fs::remove_file(&path);
    let picture = get_path("option.png");
    let run = |options: &[&str], script: &str| {
        let mut child = start_driver(options);
        let mut input = child.stdin.take().unwrap();
        let _ = input.write_all(script.as_bytes());
        drop(input);
        let output = child.wait_with_output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        (output.status.success(), text)
    };
    let options = ["--debug", "console", "--record", &path];
    let script = "cycles #10000000\nbasic SAVE \"x\"CODE 0,5\npress enter\n\
                  cycles #10000000\n";
    let (is_successful, text) = run(&options, script);
    assert!(
        is_successful && !text.contains("the program wants"),
        "{text}"
    );
    assert!(!run(&options, "").0, "the file exists now");

    let options = ["--debug", "console", "--tape", &path];
    let script = "cycles #10000000\nbasic LOAD \"\"CODE 32768\n\
                  cycles #10000000\npeek 8000\ntape\n";
    let (is_successful, text) = run(&options, script);
    assert!(is_successful && text.contains("8000: F3 "), "{text}");
    assert!(text.contains("2 of 2 blocks read"), "{text}");

    let options = ["--tape", &path, "--screenshot", &picture];
    assert!(run(&options, "").0);
    let options = ["--tape", "missing.tap", "--screenshot", &picture];
    assert!(!run(&options, "").0);
}

/// Verify that a client gets completions between two commands.
#[test]
fn verify_completion() {
    let mut child = start_driver(&["--debug", "wait", "--debug-port", "0"]);
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let line = wait_for_line(&mut output, "listens on");
    let address = line.rsplit(' ').next().unwrap().to_string();
    let mut client = Client::connect(&address);
    let mut replies = BufReader::new(client.stream.try_clone().unwrap());
    for (line, expected) in [
        ("tape r", "5 nofiles rec record run"),
        ("tape run my ga", "9 files "),
        ("dump ro", "5 nofiles rom0: rom0@"),
        ("press esc", "6 nofiles escape"),
        ("press f12", "6 nofiles "),
    ] {
        client.send_line(&format!("\u{1}complete {line}."));
        let mut reply = String::new();
        replies.read_line(&mut reply).unwrap();
        assert_eq!(reply, format!("\u{1}completion {expected}\n"));
    }
    assert!(client.send_command("registers").contains("T-states: 0 "));
    client.send_line("quit");
    assert!(child.wait().unwrap().success());
}
