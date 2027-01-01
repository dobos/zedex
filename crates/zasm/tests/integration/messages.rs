//! Checks the numbers of all errors and warnings.
//!
//! The numbers are fixed: if a case fails here, the program is wrong and not
//! the test. The texts are not checked and can change.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use zasm::assembler::assemble;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Wrong programs, the line of the mistake, and its number.
const SOURCE_CASES: [(&str, usize, &str); 73] = [
    ("NOP {", 1, "error Z0101"),
    ("LD A,'ab'", 1, "error Z0102"),
    ("byte \"open", 1, "error Z0103"),
    ("byte \"\\q\"", 1, "error Z0104"),
    ("5 NOP", 1, "error Z0105"),
    ("byte 1 2", 1, "error Z0106"),
    ("start NOP", 1, "error Z0107"),
    ("relocate 5", 1, "error Z0108"),
    ("const X", 1, "error Z0109"),
    ("LD HL,DE", 1, "error Z0201"),
    ("LD A,(HL+1)", 1, "error Z0202"),
    ("JR $+130", 1, "error Z0203"),
    ("LD A,256", 1, "error Z0204"),
    ("LD A,(IX+128)", 1, "error Z0204"),
    ("RST 9", 1, "error Z0205"),
    ("OUT (C),1", 1, "error Z0206"),
    ("LD A,\"ab\"", 1, "error Z0207"),
    ("JP nowhere", 1, "error Z0301"),
    ("x:\nx:", 2, "error Z0302"),
    ("macro m1\nend\nmacro m1\nend", 3, "error Z0302"),
    ("HL: NOP", 1, "error Z0303"),
    ("a.b: NOP", 1, "error Z0304"),
    ("proc 5\nend", 1, "error Z0305"),
    ("proc p1\n.x: RET\nend\nJP p1.x", 4, "error Z0306"),
    ("const X = Y\nconst Y = X", 1, "error Z0307"),
    ("struct S\nend\nbyte S", 3, "error Z0308"),
    ("x: byte sizeof(x)", 1, "error Z0309"),
    ("proc p1\nspace sizeof(p1)\nend", 2, "error Z0310"),
    ("byte 1,", 1, "error Z0401"),
    ("byte HL", 1, "error Z0402"),
    ("byte 1 + (2", 1, "error Z0403"),
    ("byte 12x", 1, "error Z0404"),
    ("byte 99999999999", 1, "error Z0405"),
    ("byte 0x7FFFFFFF * 2", 1, "error Z0405"),
    ("byte 1/0", 1, "error Z0406"),
    ("byte 1 << 32", 1, "error Z0407"),
    ("if 1", 1, "error Z0501"),
    ("end", 1, "error Z0502"),
    ("proc p1\nif 1\nend proc", 3, "error Z0503"),
    ("else", 1, "error Z0504"),
    ("proc p1\nproc p2\nend\nend", 2, "error Z0505"),
    ("place 5\nend", 1, "error Z0510"),
    (
        "section s1, start = 0, size = 1\nproc p1\n\
         section s2, start = 9, size = 1\nend",
        4,
        "error Z0506",
    ),
    ("struct S\nNOP\nend", 2, "error Z0507"),
    ("proc p1 (Q x)\nend", 1, "error Z0508"),
    ("assert 1 == 2", 1, "error Z0509"),
    ("org 0x10000", 1, "error Z0601"),
    ("section s1, start = 4, size = 2\norg 9", 2, "error Z0602"),
    ("byte 1\npad_to 0", 2, "error Z0603"),
    ("align 0", 1, "error Z0604"),
    ("space -1", 1, "error Z0605"),
    ("org 0xFFFF\nword 1", 2, "error Z0606"),
    ("byte 1\norg 0\nbyte 2", 3, "error Z0607"),
    ("section s1", 1, "error Z0608"),
    (
        "section s1, start = 0, size = 1, extern\nNOP",
        2,
        "error Z0609",
    ),
    ("strings\nif $ == 0\nLD HL,\"a\"\nend", 0, "error Z0610"),
    ("macro LD\nend", 1, "error Z0701"),
    ("macro m1 x, x\nend", 1, "error Z0702"),
    ("macro m1 x\nend\nm1", 3, "error Z0703"),
    ("repeat -1\nend", 1, "error Z0704"),
    ("macro m1\nm1\nend\nm1", 2, "error Z0705"),
    ("repeat 60000\nrepeat 60000\nend\nend", 0, "error Z0706"),
    ("word \"ab\"", 1, "error Z0801"),
    ("byte z\"a\\x00b\"", 1, "error Z0802"),
    ("byte c\"LONG\"", 1, "error Z0803"),
    ("byte m\"\\xFF\"", 1, "error Z0804"),
    ("byte m\"\"", 1, "error Z0805"),
    (".asciz 5", 1, "error Z0806"),
    ("strings\nstrings", 2, "error Z0807"),
    ("line \"x\", -1", 1, "error Z0808"),
    ("include \"other.asm\"", 1, "error Z0901"),
    ("include \"test.asm\"", 1, "error Z0903"),
    ("jump x\nspace 200\nx:", 1, "warning Z1001"),
];

/// A program with a text that may not be loaded when it is used.
const TEXT_SOURCE: &str = "section s1, start = 0, size = 9\n\
    section s2, start = 16, size = 9, file = \"s2.bin\"\n\
    LD HL,\"a\"\nsection s1\nLD HL,\"a\"\n";

/// Programs, options and numbers for the results of `zasm`.
const RESULT_CASES: [(&str, &str, &str); 8] = [
    ("NOP", "--output /", "error Z0902"),
    ("", "--tap x.tap", "error Z0904"),
    ("NOP", "--tap x.tap", "error Z0905"),
    ("main: NOP", "--tap x.tap", "error Z0906"),
    (
        "const main = 0\norg 0x8000\nNOP",
        "--tap x.tap",
        "error Z0907",
    ),
    ("NOP", "--header x.inc", "error Z0908"),
    ("NOP", "--output numbers.asm", "error Z0909"),
    ("NOP", "--output x.bin --listing x.bin", "error Z0910"),
];

/// Verify the numbers of mistakes in the source.
#[test]
fn verify_source_numbers() {
    let cases = SOURCE_CASES.iter().copied();
    for (source, line, expected) in
        cases.chain([(TEXT_SOURCE, 5, "warning Z1002")])
    {
        let source = source.replace("LONG", &"x".repeat(256));
        let read_file = |path: &Path| match path.to_str() {
            Some("test.asm") => Ok(source.as_bytes().to_vec()),
            _ => Err(io::Error::from(io::ErrorKind::NotFound)),
        };
        let messages = match assemble(Path::new("test.asm"), &read_file) {
            Ok(program) => program.warnings,
            Err(errors) => errors,
        };
        let text = messages.first().expect(&source).to_string();
        let place = match line {
            0 => "test.asm:".to_string(),
            _ => format!("test.asm:{line}: "),
        };
        assert!(text.starts_with(&place), "{source}\n{text}");
        assert!(text.contains(&format!(" {expected}: ")), "{source}\n{text}");
    }
}

/// Verify the numbers of mistakes that concern the results.
#[test]
fn verify_result_numbers() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("numbers");
    fs::create_dir_all(&directory).unwrap();
    for (source, options, expected) in RESULT_CASES {
        fs::write(directory.join("numbers.asm"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_zasm"))
            .current_dir(&directory)
            .arg("numbers.asm")
            .args(options.split(' '))
            .output()
            .expect("zasm");
        assert!(!output.status.success(), "{options}");
        let text = String::from_utf8(output.stderr).unwrap();
        let expected = format!("zasm: {expected}: ");
        assert!(text.starts_with(&expected), "{options}\n{text}");
    }
}

/// Verify that each number has a case here and a line in the manual.
#[test]
fn verify_completeness() {
    let read_file = |path: &str| {
        fs::read_to_string(format!("{PROJECT}/{path}")).expect(path)
    };
    // The compiler already checks that no number is used twice.
    let source = read_file("crates/zasm/src/messages.rs");
    let numbers: BTreeSet<String> = source
        .lines()
        .filter_map(|line| line.strip_suffix(',')?.split_once(" = "))
        .filter_map(|(_, number)| number.parse().ok())
        .map(|number: u16| format!("Z{number:04}"))
        .collect();
    assert!(numbers.contains("Z0101") && numbers.contains("Z1002"));

    let mut tested = BTreeSet::from(["Z1002".to_string()]);
    let cases = SOURCE_CASES.iter().map(|(_, _, number)| number);
    for number in cases.chain(RESULT_CASES.iter().map(|(_, _, n)| n)) {
        tested.extend(number.split(' ').next_back().map(str::to_string));
    }
    assert_eq!(numbers, tested);

    let manual = read_file("docs/messages.md");
    let described: BTreeSet<String> = manual
        .lines()
        .filter_map(|line| line.strip_prefix("| `")?.split_once('`'))
        .map(|(number, _)| number.to_string())
        .collect();
    assert_eq!(numbers, described);
}
