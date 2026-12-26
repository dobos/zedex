//! Checks whole programs, error messages and the files that are written.

use std::cell::Cell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use assembler::assembler::assemble;
use assembler::listing::write_listing;
use assembler::program::{Image, Program, SourceMessage};
use emulator::debugger::{Debugger, Goal, Tool};
use emulator::keyboard::Key;
use emulator::machine::Machine;
use spectrum::spectrum_48k::build_machine;
use spectrum::tape::TapeTool;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Assemble files that exist only in the test.
///
/// # Arguments
/// * `files` - Names and contents. The first one is the main file.
///
/// # Returns
/// The program.
///
/// # Errors
/// Fails with the errors of the assembler.
fn assemble_files(
    files: &[(&str, &[u8])],
) -> Result<Program, Vec<SourceMessage>> {
    let read_file = |path: &Path| {
        files
            .iter()
            .find(|(name, _)| Path::new(name) == path)
            .map(|(_, contents)| contents.to_vec())
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    };
    assemble(Path::new(files[0].0), &read_file)
}

/// Assemble a source text that is correct.
///
/// # Arguments
/// * `source` - The text.
///
/// # Returns
/// All bytes.
fn assemble_text(source: &str) -> Image {
    match assemble_files(&[("test.asm", source.as_bytes())]) {
        Ok(program) => program.image.unwrap(),
        Err(errors) => panic!("{source}\n{}", errors[0]),
    }
}

/// Verify statements that store data.
#[test]
fn verify_data() {
    let cases: [(&str, &[u8]); 23] = [
        ("byte 1, -1, 'A', \"AB\", 0xFF", b"\x01\xFFAAB\xFF"),
        ("db 1\nDEFB 2", &[1, 2]),
        ("word 0x1234, -2", &[0x34, 0x12, 0xFE, 0xFF]),
        ("text \"Hi\\n\\\"\\x7F\"", b"Hi\x0D\"\x7F"),
        ("DM \"a;b\" ; comment", b"a;b"),
        ("zero_text \"Hi\"", b"Hi\0"),
        ("counted_text \"Hi\"", b"\x02Hi"),
        ("marked_text \"Hi\"", b"H\xE9"),
        (".ascii \"Hi\", 13", b"Hi\x0D"),
        (".asciz \"Hi\", \"\"", b"Hi\0\0"),
        ("x: .ASCIC \"Hi\"", b"\x02Hi"),
        (".ascim \"Hi\", \"a\"", b"H\xE9\xE1"),
        ("byte 5, z\"Hi\", C\"Hi\", m\"Hi\"", b"\x05Hi\0\x02HiH\xE9"),
        ("byte\"Hi\"", b"Hi"),
        ("y:\n.asciz: byte y, .asciz", &[0, 0]),
        ("space 2\nDS 2, 7", &[0, 0, 7, 7]),
        ("const X = 5\nbyte X\nY EQU X+1\nbyte Y", &[5, 6]),
        ("byte LAST\nconst LAST = NEXT*2\nNEXT: EQU 4", &[8]),
        ("org 5\nbyte $, $+1", &[5, 6]),
        ("byte low(0x1234), high(0x1234)", &[0x34, 0x12]),
        ("byte 1+2*3, (1+2)*3, 5 & 3 == 1", &[7, 9, 1]),
        ("org 1\nbyte 1\norg 4\nbyte 4", &[1, 0, 0, 4]),
        ("\u{FEFF}byte 1 ; \u{20AC}\r\nbyte 2\rbyte 3", &[1, 2, 3]),
    ];
    for (source, expected) in cases {
        assert_eq!(assemble_text(source).bytes, expected, "{source}");
    }
}

/// Verify instructions that can be written in several ways, and names.
#[test]
fn verify_code() {
    let cases: [(&str, &[u8]); 12] = [
        ("PUSH BC,HL\npop hl , bc", &[0xC5, 0xE5, 0xE1, 0xC1]),
        ("ADD B\nADD A,B\nSUB A,1", &[0x80, 0x80, 0xD6, 1]),
        ("LD A,(5+3)\nLD A,(5+3)*2", &[0x3A, 8, 0, 0x3E, 16]),
        (
            "LD A,(IX)\nLD (IY-1),2",
            &[0xDD, 0x7E, 0, 0xFD, 0x36, 0xFF, 2],
        ),
        ("LD B,(IX+table-3)\ntable:", &[0xDD, 0x46, 0]),
        ("JP HL\nJP (IX)", &[0xE9, 0xDD, 0xE9]),
        ("SET 0,(IX+5),B", &[0xDD, 0xCB, 5, 0xC0]),
        ("a1: JR a1\nJR $", &[0x18, 0xFE, 0x18, 0xFE]),
        ("JR C,next\nnext: LD A,C", &[0x38, 0, 0x79]),
        (
            "x:\n.l: DJNZ .l\ny:\n.l: DJNZ .l",
            &[0x10, 0xFE, 0x10, 0xFE],
        ),
        ("byte: NOP\ntext: JP byte", &[0, 0xC3, 0, 0]),
        ("LD HL,end - 1\nend:", &[0x21, 2, 0]),
    ];
    for (source, expected) in cases {
        assert_eq!(assemble_text(source).bytes, expected, "{source}");
    }
}

/// Verify the messages for wrong programs.
#[test]
fn verify_errors() {
    let cases = [
        ("LD HL,DE", 1, "the Z80 has no LD with these operands"),
        ("LD (HL),(HL)", 1, "the Z80 has no LD with these operands"),
        ("LD IXH,L", 1, "the Z80 has no LD with these operands"),
        ("LD IXH,IYL", 1, "the Z80 has no LD with these operands"),
        ("JR PO,0", 1, "the Z80 has no JR with these operands"),
        ("ADD IX,HL", 1, "the Z80 has no ADD with these operands"),
        ("PUSH SP", 1, "the Z80 has no PUSH with these operands"),
        ("start NOP", 1, "a label needs a colon"),
        ("HL: NOP", 1, "HL has a meaning"),
        ("\nJP nowhere", 2, "nowhere is not defined"),
        (
            "Main:\nJP main",
            2,
            "main is not defined, but there is Main",
        ),
        ("x:\nx:", 2, "x is already defined in test.asm:1"),
        ("LD A,256", 1, "256 is not a byte"),
        ("LD HL,65536", 1, "65536 is not a word"),
        ("LD A,(IX+128)", 1, "128 is not a possible offset"),
        ("BIT 8,A", 1, "8 is not the number of a bit"),
        ("RST 9", 1, "RST cannot call 0x9"),
        ("IM 3", 1, "3 is not an interrupt mode"),
        ("OUT (C),1", 1, "OUT (C) can only send 0"),
        ("JR $+130", 1, "the jump is too far: 128 bytes"),
        ("org x\nx:", 1, "x is not defined"),
        ("space -1", 1, "-1 is not a possible size"),
        ("org 0xFFFF\nword 1", 2, "beyond address 0xFFFF"),
        (
            "byte 1\norg 0\nbyte 2",
            3,
            "needs the same memory as test.asm:1",
        ),
        ("const X = Y\nconst Y = X", 1, "depends on itself"),
        ("relocate 5", 1, "relocate is not available yet"),
        ("include \"test.asm\"", 1, "too many files"),
        ("include \"other.asm\"", 1, "other.asm cannot be read"),
        ("LD A,\u{201C}x", 1, "\u{201C}"),
        ("byte \"open", 1, ""),
        ("byte 1,", 1, ""),
        ("byte 1/0", 1, ""),
        ("text", 1, "a value is missing"),
        ("word \"ab\"", 1, "a text consists of bytes"),
        ("LD A,\"ab\"", 1, ""),
        ("LD HL,m\"\"", 1, "the text is empty"),
        ("byte z \"ab\"", 1, ""),
        ("byte x\"ab\"", 1, ""),
        ("byte m\"\"", 1, "the text is empty"),
        (".asciz \"a\\x00b\"", 1, "would end at the 0"),
        (".asciz m\"ab\"", 1, "needs texts without a prefix"),
        (".asciz 5", 1, ".asciz accepts only texts"),
        (".asciz", 1, ".asciz needs a text"),
        ("word z\"ab\"", 1, "a text consists of bytes"),
        ("default_text long", 1, ""),
        (": NOP", 1, "a line cannot begin with"),
    ];
    for (source, line, expected) in cases {
        let result = assemble_files(&[("test.asm", source.as_bytes())]);
        let errors = result.expect_err(source);
        let error = &errors[0];
        assert_eq!(error.line, line, "{source}: {error}");
        assert!(error.message.contains(expected), "{source}: {error}");
    }
}

/// Verify that all errors are reported, and the label of a wrong line exists.
#[test]
fn verify_many_errors() {
    let source = b"x: LD HL,DE\nJP x\nLD A,300\nJP y";
    let errors = assemble_files(&[("test.asm", source)]).unwrap_err();
    let lines: Vec<_> = errors.iter().map(|error| error.line).collect();
    assert_eq!(lines, [1, 3, 4]);
}

/// Verify that paths are relative to the file that names them.
#[test]
fn verify_include() {
    let program = assemble_files(&[
        ("a/main.asm", b"include \"lib/x.asm\"\nbyte X"),
        ("a/lib/x.asm", b"const X = 9\ninclude_binary \"x.bin\""),
        ("a/lib/x.bin", &[1, 2, 13, 10]),
    ]);
    let image = program.unwrap().image.unwrap();
    assert_eq!(image.bytes, [1, 2, 13, 10, 9]);
}

/// Verify the listing.
#[test]
fn verify_listing() {
    let source = b"org 0x8000\nconst X = 5\nmain: LD A,X ; \xFF\nRET Z\n\
                   space 20\n";
    let program = assemble_files(&[("test.asm", source)]).unwrap();
    let mut listing = Vec::new();
    write_listing(&program, &mut listing).unwrap();
    let expected = b"\
; test.asm
; address, bytes, T-states, line, source
                              1  org 0x8000
      = 5                     2  const X = 5
8000  3E 05            7      3  main: LD A,X ; \xFF
8002  C8            11/5      4  RET Z
8003  00 00 00 00             5  space 20
      00 00 00 00
      00 00 00 00
      00 00 00 00
      ... 20 bytes
";
    assert_eq!(
        listing.escape_ascii().to_string(),
        expected.escape_ascii().to_string()
    );
}

/// Run `zasm`.
///
/// # Arguments
/// * `arguments` - The command line.
///
/// # Returns
/// The exit status, and all that was printed.
fn run_zasm(arguments: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_zasm"))
        .args(arguments)
        .output()
        .expect("zasm");
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

/// Verify that a wrong program leaves existing files alone.
#[test]
fn verify_failure() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let source = directory.join("wrong.asm");
    let result = directory.join("wrong.bin");
    let source_name = source.to_str().unwrap();
    let result_name = result.to_str().unwrap();
    fs::write(&source, "NOP\nLD HL,DE\n").unwrap();
    fs::write(&result, "old").unwrap();
    let (status, text) = run_zasm(&[source_name, "--output", result_name]);
    assert_eq!(status, Some(1));
    assert!(
        text.contains("wrong.asm:2: error: the Z80 has no LD"),
        "{text}"
    );
    assert_eq!(fs::read(&result).unwrap(), b"old");

    // A program without main can be assembled, but not started from a tape.
    fs::write(&source, "org 0x8000\nNOP\n").unwrap();
    let (status, text) = run_zasm(&[source_name, "--tap", result_name]);
    assert_eq!(status, Some(1));
    assert!(text.contains("needs the label main"), "{text}");
    assert_eq!(fs::read(&result).unwrap(), b"old");

    let (status, text) = run_zasm(&[source_name, "--output", source_name]);
    assert_eq!(status, Some(2));
    assert!(text.contains("is a source file"), "{text}");
}

/// Assemble an example, load it from a tape and let it run.
///
/// # Arguments
/// * `name` - Name of the example without its ending.
/// * `key` - Key that ends the program, if it waits for one.
///
/// # Returns
/// The text on the screen.
fn run_example(name: &str, key: Option<Key>) -> Vec<String> {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let tape = directory.join(name).with_extension("tap");
    let tape_name = tape.to_str().unwrap();
    let source = format!("{PROJECT}/examples/assembler/{name}.asm");
    let (status, text) = run_zasm(&[&source, "--tap", tape_name]);
    assert_eq!(status, Some(0), "{text}");

    let rom = fs::read(format!("{PROJECT}/third_party/spectrum-roms/48.rom"))
        .expect("ROM");
    let mut debugger = Debugger::new(build_machine(rom.clone()).unwrap());
    // Give the program enough time.
    let checks = Cell::new(0);
    let mut is_pausing = || {
        checks.set(checks.get() + 1);
        checks.get() > 1000
    };
    TapeTool::default()
        .run(&mut debugger, &[tape_name], &mut is_pausing)
        .unwrap();
    if let Some(key) = key {
        let lines = read_screen(debugger.get_machine(), &rom);
        assert!(!lines[23].starts_with("0 OK"), "{}", lines[23]);
        debugger.get_machine_mut().press_key(key);
        checks.set(0);
        debugger.run(Goal::Endless, &mut is_pausing);
    }
    let lines = read_screen(debugger.get_machine(), &rom);
    assert!(lines[23].starts_with("0 OK"), "{}", lines[23]);
    lines
}

/// Verify that the first program of the manual prints its text.
#[test]
fn verify_hello() {
    let lines = run_example("hello", None);
    assert_eq!(lines[..4], ["", "Bytes: hello", "Hello!", ""]);
}

/// Verify the example with sections, routines and structures.
#[test]
fn verify_messages() {
    let lines = run_example("messages", None);
    assert_eq!(lines[2..7], ["Blue", "Red", "Green", "3", ""]);
}

/// Verify the example that uses nearly all statements.
#[test]
fn verify_demo() {
    // Unlike other keys, this one does not enter anything afterwards.
    let lines = run_example("demo", Some(Key::Shift));
    let line = |number: usize| lines[number].trim();
    assert_eq!(line(1), "ASSEMBLER DEMO \u{7F} 2026");
    assert_eq!(line(10), "*".repeat(24));
    assert_eq!(line(12), "Stars: 24");
    assert_eq!(line(20), "Press a key to finish");
}

/// Read the text on the screen by comparing it with the font of the ROM.
///
/// # Arguments
/// * `machine` - The machine.
/// * `rom` - Its ROM.
///
/// # Returns
/// The 24 lines, without spaces at their ends. Unknown patterns become `?`.
fn read_screen(machine: &Machine, rom: &[u8]) -> Vec<String> {
    let read_character = |row: u16, column: u16| {
        // The screen has three parts of 8 rows each.
        let start = 0x4000 + (row / 8) * 0x800 + (row % 8) * 0x20 + column;
        let pattern: Vec<u8> = (0..8)
            .map(|line| machine.peek_memory(start + line * 0x100))
            .collect();
        let code = rom[0x3D00..].chunks(8).position(|font| font == pattern);
        code.map_or('?', |code| char::from(code as u8 + 32))
    };
    (0..24)
        .map(|row| {
            let line: String =
                (0..32).map(|column| read_character(row, column)).collect();
            line.trim_end().to_string()
        })
        .collect()
}
