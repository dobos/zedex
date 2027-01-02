//! Checks sections, routines, structures, conditions and exports.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

use zasm::assembler::assemble;
use zasm::debug_file::build_debug_file;
use zasm::header::build_header;
use zasm::listing::write_listing;
use zasm::program::{Program, SourceMessage};
use zasm::target::build_tape;
use zemu::debug::symbols::SymbolTable;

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
            "extern foo = 5 + 1 (HL text) changes A, HL, BC_\nCALL foo",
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
            "section s4, extern, start = 9, size = 9\nx: space 2\ny: space 1\n\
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

/// Verify that a part that does not fit at its address is replaced by a jump.
#[test]
fn verify_moved_places() {
    let section = "section s, start = 4, size = 16\n";
    let cases: [(&str, &[u8]); 8] = [
        // It fits exactly, up to the next address or the end of the section.
        (
            "place 6, jump\nbyte 1, 1, 1\nend\nplace 9\nbyte 2\nend",
            &[0, 0, 1, 1, 1, 2],
        ),
        (
            "place 17, JUMP\nbyte 1, 1, 1\nend",
            &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1],
        ),
        // One byte more, and the bytes behind the jump are used by others.
        (
            "place 4, jump\nbyte 1, 1, 1, 1, 1, 1\nend\nplace 9\nbyte 2\nend\n\
             place\nbyte 3\nend",
            &[0xC3, 10, 0, 3, 0, 2, 1, 1, 1, 1, 1, 1],
        ),
        // Two behind each other: only the first has too little room.
        (
            "place 4, jump\nbyte 1, 1, 1, 1\nend\nplace 7, jump\n\
             byte 2, 2\nend",
            &[0xC3, 9, 0, 2, 2, 1, 1, 1, 1],
        ),
        // Both are too long.
        (
            "place 4, jump\nbyte 1, 1, 1, 1\nend\nplace 7, jump\n\
             byte 2, 2, 2, 2\nend\nplace 10\nbyte 3\nend",
            &[0xC3, 11, 0, 0xC3, 15, 0, 3, 1, 1, 1, 1, 2, 2, 2, 2],
        ),
        // The size is only known after an optional routine is used.
        (
            "place 4, jump\noptional proc foo\nspace 4, 1\nend\nend\n\
             place 7\nword foo\nend",
            &[0xC3, 9, 0, 9, 0, 1, 1, 1, 1],
        ),
        // Lines outside of any place also end the room.
        (
            "place 4, jump\nbyte 1, 1, 1, 1\nend\norg 7\nbyte 2",
            &[0xC3, 8, 0, 2, 1, 1, 1, 1],
        ),
        // Nothing to place.
        ("place 6, jump\nend\nbyte 1", &[1]),
    ];
    for (source, expected) in cases {
        let image = assemble_text(&format!("{section}{source}")).image.unwrap();
        assert_eq!(image.start, 4, "{source}");
        assert_eq!(image.bytes, expected, "{source}");
    }
    // The same line in a macro is another place each time.
    let program = assemble_text(
        "section s, start = 0, size = 32\nmacro entry address, size\n\
         place address, jump\nspace size, 1\nend\nend\n\
         entry 0, 5\nentry 4, 2\nplace 8\nbyte 2\nend",
    );
    let bytes = program.image.unwrap().bytes;
    assert_eq!(bytes, [0xC3, 9, 0, 0, 1, 1, 0, 0, 2, 1, 1, 1, 1, 1]);
    // What another section has at these addresses does not count.
    let program = assemble_text(
        "section one, start = 0, size = 9\n\
         section two, start = 0, size = 9, file = \"two.bin\"\n\
         place 2\nbyte 2\nend\nsection one\nplace 0, jump\n\
         byte 1, 1, 1, 1\nend",
    );
    assert_eq!(program.image.unwrap().bytes, [1, 1, 1, 1]);
    for (source, expected) in [
        // Without the word, it is an error.
        (
            "place 4\nbyte 1, 1\nend\nplace 5\nbyte 2\nend",
            "6: error Z0607",
        ),
        // There is not even room for the jump.
        (
            "place 4, jump\nspace 3, 1\nend\nplace 6\nbyte 2\nend",
            "6: error Z0607: this needs the same memory as test.asm:2",
        ),
        ("place 18, jump\nspace 3, 1\nend", "2: error Z0606"),
        ("place 3, jump\nend", "2: error Z0602"),
        ("place 5, foo\nend", "2: error Z0106"),
        ("place 5, jump, jump\nend", "2: error Z0106"),
        ("place , jump\nend", "2: error Z0401"),
        (
            "section v, start = 30, size = 9, extern\nplace 31, jump\nend",
            "3: error Z0609",
        ),
    ] {
        let source = format!("{section}{source}");
        let errors = assemble_files(&source, "").expect_err(&source);
        let text = errors[0].to_string();
        let expected = format!("test.asm:{expected}");
        assert!(text.starts_with(&expected), "{source}: {text}");
    }
}

/// Verify that lines go around fixed addresses.
#[test]
fn verify_places() {
    let section = "section s, start = 4, size = 16\n";
    let cases: [(&str, &[u8]); 9] = [
        ("place 6\nbyte 1\nend\nbyte 2", &[2, 0, 1]),
        // The first gap that is large enough, in the order of the source.
        (
            "place 7\nbyte 1\nend place\nplace\nbyte 2, 2, 2, 2\nend\n\
             place\nbyte 3, 3\nend\nplace\nbyte 4\nend",
            &[3, 3, 4, 1, 2, 2, 2, 2],
        ),
        // Lines outside come first, also if they are behind in the source.
        (
            "place\nbyte 1, 1\nend\nplace 5\nbyte 2\nend\nbyte 3",
            &[3, 2, 1, 1],
        ),
        // Names, and a jump over others.
        (
            "place 8\nproc foo\njump q\n.x: JR .x\nend\nend\n\
             place\nq: JR q\nend",
            &[0x18, 0xFE, 0, 0, 0x18, 0xFA, 0x18, 0xFE],
        ),
        // What is left out needs no gap.
        (
            "place 5\nbyte 1\nend\nplace\noptional proc foo\nRET\nend\nend\n\
             place\nbyte 2\nend",
            &[2, 1],
        ),
        (
            "place 7\nword foo\nend\nplace\noptional proc foo\nRET\nend\nend",
            &[0xC9, 0, 0, 4, 0],
        ),
        // A text of an instruction gets a gap, too.
        (
            "place 4\nLD HL,\"a\"\nend\nplace 8\nbyte 1\nend",
            &[0x21, 9, 0, 0, 1, b'a', 0],
        ),
        // At 8, this piece has 1 byte and would fit into the gap. But there, it
        // would have 5.
        (
            "place 7\nbyte 1\nend\nplace\nalign 8\nbyte 2\nend",
            &[0, 0, 0, 1, 2],
        ),
        ("place 6\nend\nbyte 1, sizeof(s)", &[1, 2]),
    ];
    for (source, expected) in cases {
        let image = assemble_text(&format!("{section}{source}")).image.unwrap();
        assert_eq!(image.start, 4, "{source}");
        assert_eq!(image.bytes, expected, "{source}");
    }
    // Names in different sections do not disturb each other.
    let program = assemble_text(
        "section one, start = 0, size = 9\n\
         section two, start = 9, size = 9\nplace 9\nbyte 1\nend\n\
         section one\nplace\nbyte 2\nend\nbyte 3\n\
         section two\nplace\nbyte 4\nend",
    );
    let bytes = program.image.unwrap().bytes;
    assert_eq!(bytes, [3, 2, 0, 0, 0, 0, 0, 0, 0, 1, 4]);
    for (source, expected) in [
        ("place 3\nend", "2: error Z0602"),
        ("place 5\nplace\nend\nend", "3: error Z0510"),
        ("proc foo\nplace 5\nend\nend", "3: error Z0510"),
        ("place 5\norg 6\nend", "3: error Z0510"),
        ("place 5\nsection s\nend", "3: error Z0510"),
        ("place 5\nbyte 1", "2: error Z0501"),
        (
            "place 5\nbyte 1, 1\nbyte 2\nend\nplace 5\nbyte 3\nbyte 4, 4\n\
             end",
            "7: error Z0607: this needs the same memory as test.asm:3",
        ),
        ("place 19\nbyte 1, 1\nend", "3: error Z0606"),
        (
            "place 18\nbyte 1\nend\nplace\nspace 15\nend",
            "6: error Z0606",
        ),
    ] {
        let source = format!("{section}{source}");
        let errors = assemble_files(&source, "").expect_err(&source);
        let text = errors[0].to_string();
        let expected = format!("test.asm:{expected}");
        assert!(text.starts_with(&expected), "{source}: {text}");
        assert_eq!(errors.len(), 1, "{source}: {errors:?}");
    }
}

/// Verify the messages for wrong programs.
#[test]
fn verify_errors() {
    let section = "section s1, start = 4, size = 2\n";
    let cases = [
        ("end", "1: error Z0502"),
        ("else", "1: error Z0504"),
        ("if 1\nelse\nelse\nend", "3: error Z0504"),
        ("\nif 1", "2: error Z0501"),
        ("if 0\nif 1\nend", "1: error Z0501"),
        ("proc foo\nif 1\nend", "1: error Z0501"),
        (
            "proc foo\nproc g\nend\nend",
            "2: error Z0505: the proc in line 1",
        ),
        ("proc foo\n.x: RET\nend\nJP .x", "4: error Z0301"),
        ("proc foo\n.x: RET\nend\nJP foo.x", "4: error Z0306"),
        (
            "proc foo\nif 1\nNOP\nend proc",
            "4: error Z0503: end proc is not possible here: the if in line 2",
        ),
        (
            "proc foo\nif 0\nif 1\nend proc",
            "4: error Z0503: end proc is not possible here: the if in line 3",
        ),
        ("if 1\nend foo", "2: error Z0503"),
        (
            "if 1\nend if 5\nend",
            "2: error Z0106: 5 is not expected behind end",
        ),
        ("end if", "1: error Z0502"),
        ("x: NOP\nproc x\nend", "2: error Z0302"),
        ("a.b: NOP", "1: error Z0304"),
        ("if later\nend\nlater:", "1: error Z0301"),
        ("struct S\nNOP\nend", "2: error Z0507"),
        ("struct S\nx: byte 1\nend", "2: error Z0507"),
        ("struct S\nx: byte\nx: byte\nend", "3: error Z0302"),
        ("struct S\nend\nbyte S", "3: error Z0308"),
        ("x: byte sizeof(x)", "1: error Z0309"),
        ("proc foo\nspace sizeof(foo)\nend", "2: error Z0310"),
        ("byte sizeof(foo)", "1: error Z0301"),
        (
            "byte 1\npad_to 0",
            "2: error Z0603: the code already goes to 0x0001, 1",
        ),
        ("align 0", "1: error Z0604: align cannot use 0"),
        (
            "assert $ == 1",
            "1: error Z0509: the condition is not true: 0 == 1",
        ),
        (
            "section s1",
            "1: error Z0608: the first line for section s1 needs",
        ),
        ("section s1, start = 1", "1: error Z0608"),
        ("section s1, start = 1, start = 2", "1: error Z0608"),
        ("section s1, begin = 1", "1: error Z0608"),
        ("section s1, start = 0xFFFF, size = 2", "1: error Z0608"),
        (
            "section s1, start=0, size=1, file=\"../x\"",
            "1: error Z0608",
        ),
        (
            "section s1, start=0, size=1, file=\"x\", extern",
            "1: error Z0608",
        ),
        ("extern foo = 1 (Q x)", "1: error Z0508"),
        ("extern foo = 1 returns changes AF", "1: error Z0508"),
        ("extern foo = 1 returns 5", "1: error Z0508"),
        ("extern foo = 1 changes", "1: error Z0508"),
        ("extern foo", "1: error Z0109"),
        ("export foo", "1: error Z0301"),
        ("export NOP", "1: error Z0301"),
        ("export LD A,1", "1: error Z0109"),
        ("struct S\nend\nexport S", "3: error Z0308"),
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
            "4: error Z0606: section s1 is full: it has room for 2 bytes, but \
             needs 4",
        ),
        (section, "3: error Z0302"),
        (
            "org 6",
            "3: error Z0602: 0x0006 is outside of section s1, 0x0004 to 0x0005",
        ),
        (
            "pad_to 7",
            "3: error Z0602: 0x0007 is beyond the end of the section",
        ),
        (
            "org 5\nsection s2, start = 5, size = 1\nNOP\nsection s1\nNOP",
            "7: error Z0607: this needs the same memory as test.asm:5",
        ),
        (
            "section s4, start = 9, size = 9, extern\nbyte 1",
            "4: error Z0609",
        ),
        (
            "section s4, start = 9, size = 9, extern\nspace 1, 2",
            "4: error Z0609",
        ),
        (
            "proc foo\nsection s2, start = 9, size = 1\nend",
            "5: error Z0506",
        ),
    ];
    for (source, expected) in cases {
        let source = format!("\n{section}{source}");
        let errors = assemble_files(&source, "").expect_err(&source);
        let text = errors[0].to_string();
        assert!(text.starts_with(&format!("test.asm:{expected}")), "{text}");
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
            .starts_with("other.asm:2: error Z0502: ")
    );
    let errors = assemble_files(source, "\nproc foo").unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0]
            .to_string()
            .starts_with("other.asm:2: error Z0501: ")
    );
    assert!(assemble_files(source, "proc foo\nend").is_ok());
}

/// Source with everything that appears in headers and debug files.
const LARGE_SOURCE: &str = "\
section code, start = 0x8000, size = 0x100
section level1, start = 0xC000, size = 0x100, file = \"level1.bin\"
section level2, start = 0xC002, size = 0x100, file = \"level2.bin\"
section variables, start = 0x9000, size = 0x10, extern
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
    let text = build_debug_file(&assemble_text(LARGE_SOURCE), true);
    assert_eq!(text, expected);
    let table = SymbolTable::from_text(&text).unwrap();
    assert_eq!(table.count_names(), 8);
}

/// Verify that sources can have the line ends of every PC, that written files
/// have those of a PC, and that only `\n` in a text is that of the Spectrum.
#[test]
fn verify_line_ends() {
    let source = "org 0x8000\nexport const X = 5\nmain:\n\
                  text \"a\\n\" ; two\nRET\n";
    for end in ["\n", "\r\n", "\r"] {
        let program = assemble_text(&source.replace('\n', end));
        let image = program.image.as_ref().unwrap();
        assert_eq!(image.bytes, [b'a', 13, 0xC9], "{end:?}");
        let mut listing = Vec::new();
        write_listing(&program, &mut listing).unwrap();
        let listing = String::from_utf8(listing).unwrap();
        let header = build_header(&program, Path::new("test.asm")).unwrap();
        for text in [listing, header, build_debug_file(&program, true)] {
            assert!(text.ends_with('\n') && !text.contains('\r'), "{text:?}");
        }
    }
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
