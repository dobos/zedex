//! Checks statements that save work: macros, repetitions, `jump`, texts of
//! instructions, optional routines and `line`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use zasm::assembler::assemble;
use zasm::debug_file::build_debug_file;
use zasm::listing::write_listing;
use zasm::program::{Program, SourceMessage};
use zasm::sizes::build_size_report;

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

/// Verify the bytes of programs without warnings.
///
/// # Arguments
/// * `cases` - Sources with their bytes.
fn verify_bytes(cases: &[(&str, &[u8])]) {
    for (source, expected) in cases {
        let program = assemble_text(source);
        assert!(program.warnings.is_empty(), "{source}");
        let bytes = program.image.map_or(Vec::new(), |image| image.bytes);
        assert_eq!(bytes, *expected, "{source}");
    }
}

/// Verify macros and repetitions.
#[test]
fn verify_expansion() {
    verify_bytes(&[
        (
            "macro m1 x, y\nbyte x, y\nend macro\nm1 1, 2\nm1 3, 4",
            &[1, 2, 3, 4],
        ),
        // A value stays together when it becomes part of a calculation.
        ("macro m1 x\nbyte x * 2\nend\nm1 1 + 2", &[6]),
        (
            "macro m1 q, v\nLD q,v\nend\nm1 B, 5\nm1 A, (HL)",
            &[0x06, 5, 0x7E],
        ),
        ("macro m1 x\nbyte x\nend\nm1 \"ab\"", b"ab"),
        ("macro m1\nNOP\nend\nm1\nx: m1\nJP x", &[0, 0, 0xC3, 1, 0]),
        // Each use has its own labels, and those outside can be used.
        (
            "macro m1\n.w: DJNZ .w\nend\nx: m1\nm1\n.y: JR .y",
            &[0x10, 0xFE, 0x10, 0xFE, 0x18, 0xFE],
        ),
        (
            "macro m1 to\n.w: JR to\nend\nx:\n.w: m1 .w\nNOP",
            &[0x18, 0xFE, 0],
        ),
        ("macro m1\nJR .o\nend\nx:\n.o: m1", &[0x18, 0xFE]),
        (
            "macro m1 x\nbyte x\nend\nmacro m2 x\nm1 x\nm1 x + 1\nend\nm2 5",
            &[5, 6],
        ),
        (
            "macro m1 x\nif x\nbyte 1\nelse\nbyte 2\nend if\nend macro\n\
             m1 0\nm1 1",
            &[2, 1],
        ),
        ("repeat 3, n\nbyte n * n\nend repeat", &[0, 1, 4]),
        ("repeat 0\nbyte 1\nend\nbyte 2", &[2]),
        (
            "repeat 2, x\nrepeat 2, y\nbyte x * 16 + y\nend\nend",
            &[0, 1, 16, 17],
        ),
        ("x:\nrepeat 2\n.w: DJNZ .w\nend", &[0x10, 0xFE, 0x10, 0xFE]),
        ("if 0\nmacro m1\nend\nrepeat x\nend\nend\nbyte 1", &[1]),
    ]);
}

/// Verify that `jump` takes the short form when it reaches.
#[test]
fn verify_jump() {
    verify_bytes(&[
        ("x: jump x", &[0x18, 0xFE]),
        ("x: jump NZ,x", &[0x20, 0xFE]),
        // These conditions have no short form, so there is no warning.
        ("x: jump PE,x", &[0xEA, 0, 0]),
    ]);
    // The last distance that is possible, and the first one that is not.
    for (size, first, count) in [(127, 0x18, 0), (128, 0xC3, 1)] {
        let source = format!("jump x\nspace {size}\nx:");
        let program = assemble_text(&source);
        assert_eq!(program.image.unwrap().bytes[0], first);
        assert_eq!(program.warnings.len(), count);
    }
    for (size, last, count) in [(126, 0x80, 0), (127, 0, 1)] {
        let source = format!("x: space {size}\njump x");
        let program = assemble_text(&source);
        assert_eq!(program.image.unwrap().bytes.last(), Some(&last));
        assert_eq!(program.warnings.len(), count);
    }
    // The first jump only becomes too far because the second one does.
    let source = "jump x\nspace 125\njump y\nx: space 128\ny:";
    let program = assemble_text(source);
    let lines: Vec<_> = program.warnings.iter().map(|text| text.line).collect();
    assert_eq!(lines, [1, 3]);
    assert!(
        program.warnings[0]
            .to_string()
            .starts_with("test.asm:1: warning Z1001: "),
        "{}",
        program.warnings[0]
    );

    // Each use of a macro decides on its own.
    let source = "macro go\njump x\nend\ngo\nspace 126\ngo\nx:";
    let program = assemble_text(source);
    assert_eq!(program.image.unwrap().bytes.len(), 3 + 126 + 2);
    let text = program.warnings[0].to_string();
    assert!(text.ends_with("(used in test.asm:4)"), "{text}");
    assert_eq!(program.warnings.len(), 1);
}

/// Verify texts of instructions.
#[test]
fn verify_texts() {
    verify_bytes(&[
        (
            "LD HL,\"a\"\nLD DE,\"a\"",
            &[0x21, 6, 0, 0x11, 6, 0, b'a', 0],
        ),
        // Equal bytes are stored once, however they were written.
        (
            "default_text plain\nLD HL,\"a\\x00\"\nLD DE,z\"a\"",
            &[0x21, 6, 0, 0x11, 6, 0, b'a', 0],
        ),
        ("strings\nLD HL,\"a\"", &[b'a', 0, 0x21, 0, 0]),
        ("strings\nNOP", &[0]),
        ("default_text counted\nLD HL,\"a\"", &[0x21, 3, 0, 1, b'a']),
        (
            "macro m1 t\nLD HL,t\nend\nm1 \"a\"\nm1 \"a\"",
            &[0x21, 6, 0, 0x21, 6, 0, b'a', 0],
        ),
    ]);

    // The form belongs to one file only.
    let program = assemble_files(
        "default_text plain\ninclude \"other.asm\"\nLD HL,\"b\"",
        "LD HL,\"a\"",
    );
    let bytes = program.unwrap().image.unwrap().bytes;
    assert_eq!(bytes, [0x21, 6, 0, 0x21, 8, 0, b'a', 0, b'b']);

    let sections = "section s1, start = 0, size = 9\n\
                    section s2, start = 16, size = 9, file = \"s2.bin\"\n\
                    LD HL,\"a\"\nsection s1\nLD HL,\"a\"\n";
    let program = assemble_text(sections);
    assert_eq!(program.warnings.len(), 1);
    assert_eq!(program.warnings[0].line, 5);
    let program = assemble_text(&format!("{sections}strings"));
    assert!(program.warnings.is_empty());
}

/// Verify that optional routines are left out if nothing uses them.
#[test]
fn verify_optional() {
    verify_bytes(&[
        ("optional proc f1\nRET\nend proc\nNOP", &[0]),
        ("CALL f1\noptional proc f1\nRET\nend", &[0xCD, 3, 0, 0xC9]),
        // One needs another. One that uses only itself is not needed.
        (
            "optional proc f1\nJR f1\nend\noptional proc f2\nCALL f3\nend\n\
             optional proc f3\nRET\nend\nJR f2",
            &[0xCD, 3, 0, 0xC9, 0x18, 0xFA],
        ),
        // Labels inside also count.
        (
            "CALL g1\noptional proc f1\ng1: RET\nend",
            &[0xCD, 3, 0, 0xC9],
        ),
        ("export optional proc f1\nRET\nend", &[0xC9]),
        (
            "optional proc f1\nif 1\nRET\nend if\nend proc\nbyte 7",
            &[7],
        ),
    ]);
    let program = assemble_text("optional proc f1\nRET\nend");
    assert_eq!(Vec::from_iter(&program.left_out), ["f1"]);
}

/// Verify the messages for wrong programs.
#[test]
fn verify_errors() {
    let cases = [
        ("macro m1", "1: error Z0501"),
        ("repeat 2\nif 1\nend", "1: error Z0501"),
        ("m1\nmacro m1\nend", "1: error Z0107"),
        ("macro m1\nend\nmacro m1\nend", "3: error Z0302"),
        ("macro m1 x\nend\nm1", "3: error Z0703"),
        ("macro m1\nend\nm1 1", "3: error Z0703"),
        ("macro m1 x, x\nend", "1: error Z0702"),
        ("macro m1\nend proc", "2: error Z0503"),
        ("macro m1\nm1\nend\nm1", "2: error Z0705"),
        (
            "macro m1 x\nLD A,x\nend\nm1 300",
            "2: error Z0204: 300 is not a byte, -128 to 255 \
             (used in test.asm:4)",
        ),
        (
            "macro m1\nLD A,300\nend\nmacro m2\nm1\nend\nm2",
            "2: error Z0204: 300 is not a byte, -128 to 255 \
             (used in test.asm:5, \
             used in test.asm:7)",
        ),
        (
            "repeat 9\nLD A,300\nend",
            "2: error Z0204: 300 is not a byte",
        ),
        ("repeat -1\nend", "1: error Z0704: repeat cannot use -1"),
        ("repeat x\nend\nx:", "1: error Z0301"),
        ("repeat 2\nx:\nend", "2: error Z0302"),
        ("jump x", "1: error Z0301"),
        ("jump (HL)", "1: error Z0109"),
        ("strings\nstrings", "2: error Z0807"),
        ("ADD HL,\"a\"", "1: error Z0201"),
        ("optional NOP", "1: error Z0109"),
        ("optional proc f1", "1: error Z0501"),
        (
            "optional proc f1\nend\nf1:",
            "3: error Z0302: f1 is already an optional proc",
        ),
        (
            "f1:\noptional proc f1\nend",
            "2: error Z0302: f1 is already defined",
        ),
        ("line 5", "1: error Z0109"),
        ("line \"x\", -1", "1: error Z0808"),
        (
            "CALL f1\noptional proc f1\nLD A,300\nend",
            "3: error Z0204: 300",
        ),
    ];
    for (source, expected) in cases {
        let errors = assemble_files(source, "").expect_err(source);
        let text = errors[0].to_string();
        println!("{source:?}\n    {text}");
        let expected = format!("test.asm:{expected}");
        assert!(text.starts_with(&expected), "{source}: {text}");
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
    }
}

/// Verify that programs without a solution, or with too many lines, end.
#[test]
fn verify_limits() {
    // The jump is far only if it is near.
    let source = "x: jump y\nif $ == 2\nspace 200\nend\ny:";
    assert!(assemble_files(source, "").is_ok());
    let source = "repeat 60000\nrepeat 60000\nend\nend";
    let errors = assemble_files(source, "").unwrap_err();
    assert!(errors[0].to_string().contains("Z0706"), "{}", errors[0]);
}

/// Verify how inserted lines look in the listing.
#[test]
fn verify_listing() {
    let program = assemble_text("macro m1 x\nLD A,x\nend\nm1 5\nLD HL,\"a\"");
    let mut listing = Vec::new();
    write_listing(&program, &mut listing).unwrap();
    let expected = "\
; test.asm
; address, bytes, T-states, line, source
                              1  macro m1 x
                              2  LD A,x
                              3  end
                              4  m1 5
0000  3E 05            7      2+ LD A,x
0002  21 05 00        10      5  LD HL,\"a\"
0005  61 00                   5+ ; a text of this line
";
    assert_eq!(String::from_utf8(listing).unwrap(), expected);
}

/// Verify the uses of macros in the debug file.
#[test]
fn verify_macro_uses() {
    let program = assemble_text(
        "macro m1\nNOP\nend\nmacro m2\nm1\nRST 8\nbyte 1\nRET\nend\n\
         macro m3\nbyte 2\nend\nm2\nrepeat 2\nm1\nend\nm3\nNOP",
    );
    let text = build_debug_file(&program, true);
    let uses: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("used"))
        .collect();
    // The outer use comes first, and data alone needs no record.
    let expected = [
        "used 0000 4 1 13",
        "used 0000 1 1 5",
        "used 0004 1 1 15",
        "used 0005 1 1 15",
    ];
    assert_eq!(uses, expected);
}

/// Verify the lines of a compiler in the debug file.
#[test]
fn verify_origin() {
    let program = assemble_text(
        "proc f1\nline \"x.zc\", 7\nNOP\nline \"x.zc\", 8\nRET\nend\nNOP",
    );
    let text = build_debug_file(&program, true);
    let places: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("file") || line.starts_with("origin"))
        .collect();
    let expected = [
        "file 1 test.asm",
        "file 2 x.zc",
        "origin 0000 1 2 7",
        "origin 0001 1 2 8",
    ];
    assert_eq!(places, expected);
}

/// Verify that the use of a macro in compiled code leads to its source.
#[test]
fn verify_macro_origin() {
    let program = assemble_text(
        "macro m1\nline \"x.zc\", 3\nNOP\nend\nproc f1\nm1\n\
         line \"x.zc\", 7\nm1\nRET\nend",
    );
    let text = build_debug_file(&program, false);
    let uses: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("file") || line.starts_with("used"))
        .collect();
    let expected = [
        "file 1 x.zc",
        "file 2 test.asm",
        "used 0000 1 2 6",
        "used 0001 1 1 7",
    ];
    assert_eq!(uses, expected);
}

/// Verify the report about sizes.
#[test]
fn verify_sizes() {
    let source = "section s1, start = 0, size = 9\nproc f1\nRET\nend\n\
                  proc f2\nJR f2\nend\noptional proc f3\nend";
    let expected = " bytes  proc
     2  f2
     1  f1
     -  f3, left out
 bytes    free  section
     3       6  s1
";
    assert_eq!(build_size_report(&assemble_text(source)), expected);
    // Gaps are free.
    let gaps = "section s1, start = 4, size = 9\nbyte 1\n\
                place 9\nbyte 2\nend";
    let report = build_size_report(&assemble_text(gaps));
    assert!(report.ends_with("     2       7  s1\n"), "{report}");

    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sizes.asm");
    fs::write(&path, format!("{source}\njump 500\n")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_zasm"))
        .arg(&path)
        .arg("--sizes")
        .output()
        .expect("zasm");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains(" bytes  proc\n"), "{text}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("sizes.asm:10: warning Z1001: "), "{text}");
}

/// Verify that lines of a text that nobody can read are left out.
#[test]
fn verify_missing_text() {
    let program =
        assemble_text("proc f1\nNOP\nline \"x.zc\", 7\nNOP\nend\nNOP");
    let text = build_debug_file(&program, false);
    let lines: Vec<_> = text.lines().skip(3).collect();
    let expected = [
        "code 0000 1 1 2",
        "file 2 x.zc",
        "origin 0001 1 2 7",
        "code 0002 1 1 6",
    ];
    assert_eq!(lines[lines.len() - 4..], expected);
}

/// Verify the variables of a compiler, and where each is known.
#[test]
fn verify_variables() {
    let program = assemble_text(
        "debug_type 1, \"u8\"\n\
         debug_type 1 + 1, \"array 1 5\"\n\
         org 0x8000\n\
         debug_variable \"total\", 1, address, total_+1\n\
         proc f1\nNOP\n\
         debug_variable \"i\", 1, frame, -3\n\
         debug_variable \"a b\", 2, reference, 4\n\
         NOP\n\
         debug_variable \"i\", 1, frame, -4\nNOP\n\
         debug_variable \"i\", 1, nowhere\nRET\n\
         debug_variable \"last\", 1, frame, -5\nend\n\
         proc f2\nNOP\ndebug_variable \"i\", 1, frame, -9\nRET\nend\n\
         total_: byte 1, 2",
    );
    let text = build_debug_file(&program, true);
    let is_fact =
        |line: &&str| line.starts_with("type") || line.starts_with("variable");
    let facts: Vec<_> = text.lines().filter(is_fact).collect();
    let expected = [
        "type 1 u8",
        "type 2 array 1 5",
        "variable 0000 10000 1 address 8007 total",
        "variable 8001 1 1 frame -3 i",
        "variable 8001 3 2 reference 4 a b",
        "variable 8002 1 1 frame -4 i",
        "variable 8005 1 1 frame -9 i",
    ];
    assert_eq!(facts, expected);
}
