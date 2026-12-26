//! Checks sections, routines, structures, conditions and exports.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use assembler::assembler::assemble;
use assembler::debug_file::build_debug_file;
use assembler::header::build_header;
use assembler::program::{Program, SourceMessage};
use assembler::tape::build_tape;
use emulator::debugger::symbols::SymbolTable;

/// Assemble a source text that can include `other.asm`.
///
/// # Arguments
/// * `source` - The main file.
/// * `other` - The other file.
///
/// # Returns
/// The program.
///
/// # Errors
/// Fails with the errors of the assembler.
fn assemble_files(
    source: &str,
    other: &str,
) -> Result<Program, Vec<SourceMessage>> {
    let read_file = |path: &Path| match path.to_str() {
        Some("test.asm") => Ok(source.as_bytes().to_vec()),
        Some("other.asm") => Ok(other.as_bytes().to_vec()),
        _ => Err(io::Error::from(io::ErrorKind::NotFound)),
    };
    assemble(Path::new("test.asm"), &read_file)
}

/// Assemble a source text that is correct.
///
/// # Arguments
/// * `source` - The text.
///
/// # Returns
/// The program.
fn assemble_text(source: &str) -> Program {
    match assemble_files(source, "") {
        Ok(program) => program,
        Err(errors) => panic!("{source}\n{}", errors[0]),
    }
}

/// Verify the bytes of programs with blocks and placement.
#[test]
fn verify_bytes() {
    let cases: [(&str, &[u8]); 22] = [
        ("org 3\nbyte 1\nalign 4\nbyte 2\nalign 2", &[1, 2, 0]),
        ("org 6\nbyte 1\nalign 3\nbyte 2", &[1, 0, 0, 2]),
        ("byte 1\npad_to 3\npad_to 3\nbyte 2", &[1, 0, 0, 2]),
        ("if 1\nbyte 1\nelse\nbyte 2\nend\nbyte 3", &[1, 3]),
        ("if 0\nbyte 1\nelse\nbyte 2\nend\nbyte 3", &[2, 3]),
        // The word behind end is optional.
        ("proc foo\n\tif 1\n\t\tRET\n\tEND If\nend proc", &[0xC9]),
        ("if 0\noptional proc foo\nend proc\nend if\nbyte 1", &[1]),
        (
            "byte 9\nif 0\nx x ' \"\nif 1\nelse\nend\nmacro\nend\nend",
            &[9],
        ),
        ("if 1\nif 0\nelse\nbyte 1\nend\nelse\nbyte 2\nend", &[1]),
        ("const X = 2\nIF X > 1\nbyte X\nEnd", &[2]),
        (
            "struct S\na: byte\n\nb: DW ; x\nc: space 3\nend\n\
          byte S.a, S.b, S.c, sizeof(S)",
            &[0, 1, 3, 6],
        ),
        (
            "struct S = -1\nspace 1\nx: byte\nend\nLD A,(IX+S.x)",
            &[0xDD, 0x7E, 0],
        ),
        (
            "struct S\nif 0\nx: byte\nelse\nx: word\nend\nend\nspace sizeof(S)",
            &[0, 0],
        ),
        (
            "proc foo\n.x: JR .x\ny: JR .x\nend\nproc g\n.x: JR .x\nend",
            &[0x18, 0xFE, 0x18, 0xFC, 0x18, 0xFE],
        ),
        (
            "byte sizeof(foo)\nproc foo\nRET\nRET\nend",
            &[2, 0xC9, 0xC9],
        ),
        // The local names behind a routine belong to the label before it.
        (
            "q: byte 1\nproc foo\n.x: RET\nend\n.x: byte q.x",
            &[1, 0xC9, 2],
        ),
        (
            "extern foo = 5 + 1 (HL text) changes A, HL\nCALL foo",
            &[0xCD, 6, 0],
        ),
        ("extern foo = 16\nRST foo", &[0xD7]),
        (
            "section s1, start = 4, size = 9\nbyte 1\nsection s2, start = 2, \
          size = 1\nbyte 2\nsection s1\nbyte 3",
            &[2, 0, 1, 3],
        ),
        (
            "section s1, start = 4, size = 9\norg 6\nbyte 1, sizeof(s1)",
            &[0, 0, 1, 4],
        ),
        (
            "section s4, reserve, start = 9, size = 9\nx: space 2\ny: space 1\n\
          align 4\nw:\nsection s3, start = 0, size = 9\nbyte x, y, w",
            &[9, 11, 12],
        ),
        ("assert 1\nassert x == 2\nbyte 1, 2\nx:", &[1, 2]),
    ];
    for (source, expected) in cases {
        let image = assemble_text(source).image.unwrap();
        assert_eq!(image.bytes, expected, "{source}");
    }
}

/// Verify the messages for wrong programs.
#[test]
fn verify_errors() {
    let section = "section s1, start = 4, size = 2\n";
    let cases = [
        ("end", "1: error: there is no block"),
        ("else", "1: error: else needs an if"),
        (
            "if 1\nelse\nelse\nend",
            "3: error: this if already has an else",
        ),
        ("\nif 1", "2: error: this if has no end"),
        ("if 0\nif 1\nend", "1: error: this if has no end"),
        ("proc foo\nif 1\nend", "1: error: this proc has no end"),
        ("proc foo\nproc g\nend\nend", "2: error: the proc in line 1"),
        (
            "proc foo\n.x: RET\nend\nJP .x",
            "4: error: .x is not defined",
        ),
        (
            "proc foo\n.x: RET\nend\nJP foo.x",
            "4: error: foo.x is a local name",
        ),
        (
            "proc foo\nif 1\nNOP\nend proc",
            "4: error: end proc is not possible here: the if in line 2",
        ),
        (
            "proc foo\nif 0\nif 1\nend proc",
            "4: error: end proc is not possible here: the if in line 3",
        ),
        ("if 1\nend foo", "2: error: end foo is not possible here"),
        (
            "if 1\nend if 5\nend",
            "2: error: 5 is not expected behind end",
        ),
        ("end if", "1: error: there is no block"),
        ("x: NOP\nproc x\nend", "2: error: x is already defined"),
        ("a.b: NOP", "1: error: a.b: a new name can only begin with"),
        ("if later\nend\nlater:", "1: error: later is not defined"),
        ("struct S\nNOP\nend", "2: error: a structure consists of"),
        (
            "struct S\nx: byte 1\nend",
            "2: error: a structure consists of",
        ),
        (
            "struct S\nx: byte\nx: byte\nend",
            "3: error: S.x is already",
        ),
        ("struct S\nend\nbyte S", "3: error: S has a size, but"),
        ("x: byte sizeof(x)", "1: error: x has no size"),
        (
            "proc foo\nspace sizeof(foo)\nend",
            "2: error: the size of foo is not",
        ),
        ("byte sizeof(foo)", "1: error: foo is not defined"),
        (
            "byte 1\npad_to 0",
            "2: error: the code already goes to 0x0001, 1",
        ),
        ("align 0", "1: error: align cannot use 0"),
        (
            "assert $ == 1",
            "1: error: the condition is not true: 0 == 1",
        ),
        (
            "section s1",
            "1: error: the first line for section s1 needs",
        ),
        ("section s1, start = 1", "1: error: the section needs size"),
        (
            "section s1, start = 1, start = 2",
            "1: error: start is given twice",
        ),
        (
            "section s1, begin = 1",
            "1: error: a section has the settings",
        ),
        (
            "section s1, start = 0xFFFF, size = 2",
            "1: error: a section must be",
        ),
        (
            "section s1, start=0, size=1, file=\"../x\"",
            "1: error: the file of",
        ),
        (
            "section s1, start=0, size=1, file=\"x\", reserve",
            "1: error: a sec",
        ),
        ("extern foo = 1 (Q x)", "1: error: the name of a register"),
        (
            "extern foo = 1 returns changes AF",
            "1: error: each value needs a register",
        ),
        ("extern foo = 1 returns 5", "1: error: each value needs"),
        ("extern foo = 1 changes", "1: error: the name of a register"),
        ("extern foo", "1: error: extern needs a name, ="),
        ("export foo", "1: error: foo is not defined"),
        ("export NOP", "1: error: NOP is not defined"),
        ("export LD A,1", "1: error: export needs a name"),
        ("struct S\nend\nexport S", "3: error: S has no value"),
    ];
    for (source, expected) in cases {
        let errors = assemble_files(source, "").expect_err(source);
        let text = errors[0].to_string();
        let expected = format!("test.asm:{expected}");
        assert!(text.starts_with(&expected), "{source}: {text}");
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
    }
    let cases = [
        (
            "byte 1\nbyte 2,3\nbyte 4",
            "3: error: section s1 is full: it has room \
          for 2 bytes, but needs 4",
        ),
        (section, "3: error: s1 is already defined in test.asm:2"),
        (
            "org 6",
            "3: error: 0x0006 is outside of section s1, 0x0004 to 0x0005",
        ),
        (
            "pad_to 7",
            "3: error: 0x0007 is beyond the end of the section",
        ),
        (
            "org 5\nsection s2, start = 5, size = 1\nNOP\nsection s1\nNOP",
            "7: error: this needs the same memory as test.asm:5",
        ),
        (
            "section s4, start = 9, size = 9, reserve\nbyte 1",
            "4: error: sec",
        ),
        (
            "section s4, start = 9, size = 9, reserve\nspace 1, 2",
            "4: error: ",
        ),
        (
            "proc foo\nsection s2, start = 9, size = 1\nend",
            "5: error: proc",
        ),
    ];
    for (source, expected) in cases {
        let source = format!("\n{section}{source}");
        let errors = assemble_files(&source, "").expect_err(&source);
        let text = errors[0].to_string();
        let line = expected.replace(
            "3: error: section s1 is full",
            "4: error: \
                                     section s1 is full",
        );
        assert!(text.starts_with(&format!("test.asm:{line}")), "{text}");
    }
}

/// Verify that a wrong beginning of a block causes no further errors.
#[test]
fn verify_broken_blocks() {
    let source = "if x\nNOP\nelse\nNOP\nend\nproc HL\nJP y\n\
                  end\nstruct 5\nz\nend\nrepeat y\nz\nif 1\nend\nend\n";
    let errors = assemble_files(source, "").unwrap_err();
    let lines: Vec<_> = errors.iter().map(|error| error.line).collect();
    assert_eq!(lines, [1, 6, 7, 9, 12]);
}

/// Verify that a block begins and ends in the same file.
#[test]
fn verify_blocks_in_files() {
    let source = "if 1\ninclude \"other.asm\"\nend";
    let errors = assemble_files(source, "NOP\nend").unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0]
            .to_string()
            .starts_with("other.asm:2: error: there is")
    );
    let errors = assemble_files(source, "\nproc foo").unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0]
            .to_string()
            .starts_with("other.asm:2: error: this proc has")
    );
    assert!(assemble_files(source, "proc foo\nend").is_ok());
}

/// Source with everything that appears in headers and debug files.
const LARGE_SOURCE: &str = "\
section code, start = 0x8000, size = 0x100
section level1, start = 0xC000, size = 0x100, file = \"level1.bin\"
section level2, start = 0xC002, size = 0x100, file = \"level2.bin\"
section variables, start = 0x9000, size = 0x10, reserve
score: space 2
section code
extern rom_print = 0x10 (A character) changes AF
export const LIMIT = -5
export proc main (HL text) returns BC length, F found changes HL
    CALL play1
.next: RET
end
level_size: byte sizeof(level1)
export rom_print
export level_size
section level1
play1: RET
    byte 1, 2
section level2
play2: RET
    byte 3
";

/// Verify sections with files of their own.
#[test]
fn verify_parts() {
    let program = assemble_text(LARGE_SOURCE);
    let image = program.image.clone().unwrap();
    assert_eq!(image.start, 0x8000);
    assert_eq!(image.bytes, [0xCD, 0x00, 0xC0, 0xC9, 3]);
    let parts: Vec<_> = program
        .parts
        .iter()
        .map(|part| (part.file.as_str(), part.image.start, &part.image.bytes))
        .collect();
    let bytes = [vec![0xC9, 1, 2], vec![0xC9, 3]];
    assert_eq!(
        parts,
        [
            ("level1.bin", 0xC000, &bytes[0]),
            ("level2.bin", 0xC002, &bytes[1]),
        ]
    );
    // Each part is one block, with its kind and checksum around it.
    let tape = build_tape("test", &program).unwrap();
    let end = [5, 0, 0xFF, 0xC9, 1, 2, 0x35, 4, 0, 0xFF, 0xC9, 3, 0x35];
    assert!(tape.ends_with(&end), "{:02X?}", &tape[tape.len() - 13..]);
}

/// Verify the header, and that it can be included.
#[test]
fn verify_header() {
    let program = assemble_text(LARGE_SOURCE);
    let header = build_header(&program, Path::new("a/test.asm")).unwrap();
    let expected = "\
; Made by zasm from test.asm. Do not change it by hand.

const LIMIT = -5
extern level_size = 0x8004
extern main = 0x8000 (HL text) returns BC length, F found changes HL
extern rom_print = 0x0010 (A character) changes AF
";
    assert_eq!(header, expected);
    let source = "include \"other.asm\"\nCALL main\nRST rom_print";
    let program = assemble_files(source, &header).unwrap();
    assert_eq!(program.image.unwrap().bytes, [0xCD, 0x00, 0x80, 0xD7]);
    let program = assemble_text("NOP");
    assert!(build_header(&program, Path::new("test.asm")).is_err());
}

/// Verify the debug file.
#[test]
fn verify_debug_file() {
    let expected = "\
zasm-debug 1
area 8000 5 code
area C000 3 level1
area C002 2 level2
area 9000 2 variables
shared C002 1
constant -5 LIMIT
label 8004 level_size
proc 8000 4 main
label 8003 main.next
label C000 play1
label C002 play2
external 0010 rom_print
label 9000 score
file 1 test.asm
code 8000 3 1 10
code 8003 1 1 11
code C000 1 1 17
code C002 1 1 20
";
    let text = build_debug_file(&assemble_text(LARGE_SOURCE));
    assert_eq!(text, expected);
    let table = SymbolTable::from_text(&text).unwrap();
    assert_eq!(table.count_names(), 8);
}

/// Verify which files the program writes, and that it protects sources.
#[test]
fn verify_output_files() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("parts");
    fs::create_dir_all(&directory).unwrap();
    let get_path = |name: &str| directory.join(name).display().to_string();
    let run = |source: &str| {
        fs::write(get_path("main.asm"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_zasm"))
            .args([get_path("main.asm"), "--output".to_string()])
            .args([get_path("main.bin")])
            .output()
            .expect("zasm");
        let text = [output.stdout, output.stderr].concat();
        (output.status.code(), String::from_utf8(text).unwrap())
    };
    let (status, text) = run(LARGE_SOURCE);
    assert_eq!(status, Some(0), "{text}");
    let expected = "5 bytes, 0x8000 to 0x8004\n\
                    level1.bin: 3 bytes, 0xC000 to 0xC002\n\
                    level2.bin: 2 bytes, 0xC002 to 0xC003\n";
    assert_eq!(text, expected);
    assert_eq!(fs::read(get_path("level1.bin")).unwrap(), [0xC9, 1, 2]);
    assert_eq!(fs::read(get_path("level2.bin")).unwrap(), [0xC9, 3]);

    for (name, expected) in [
        ("main.asm", "main.asm is a source file"),
        ("main.bin", "main.bin is used for two results"),
    ] {
        let source = LARGE_SOURCE.replace("level1.bin", name);
        let (status, text) = run(&source);
        assert_eq!(status, Some(2));
        assert!(text.contains(expected), "{text}");
        assert_eq!(fs::read_to_string(get_path("main.asm")).unwrap(), source);
    }
}
