//! Tests of the files that the compiler writes.

use std::fs;

use super::*;
use crate::lowering::tests::translate_file;
use crate::messages::MessageKind;

/// A program that returns at once.
const PROGRAM: &str = "\
[at(0x8000), size(0x10), default] section PROGRAM;
void main() { }
";

/// Get a path for a test that no file has.
///
/// # Arguments
/// * `name` - Name of the file.
///
/// # Returns
/// The path in the directory for temporary files.
fn get_new_path(name: &str) -> PathBuf {
    let name = format!("zcc-{}-{name}", std::process::id());
    let path = std::env::temp_dir().join(name);
    let _ = fs::remove_file(&path);
    path
}

/// Verify the machine code, the text and the report.
#[test]
fn verify_files() {
    let output = get_new_path("files.bin");
    let assembly = get_new_path("files.asm");
    let settings = ResultSettings {
        paths: ResultPaths {
            output: Some(output.clone()),
            ..ResultPaths::default()
        },
        assembly: Some(assembly.clone()),
        has_sizes: true,
        is_filled: false,
    };
    let program = translate_file(PROGRAM);
    // The second time, the files are there already.
    for _ in 0..2 {
        let report = write_files(&program, &settings).unwrap();
        assert!(report.starts_with("1 bytes, 0x8000 to 0x8000\n"));
        assert!(report.contains("main"), "{report}");
        assert_eq!(fs::read(&output).unwrap(), [0xC9]);
        let text = fs::read_to_string(&assembly).unwrap();
        assert!(text.contains("proc main\n"), "{text}");
    }
    fs::remove_file(output).unwrap();
    fs::remove_file(assembly).unwrap();
}

/// Verify files that are filled to the end of their last section, and no
/// further.
#[test]
fn verify_filled_files() {
    let output = get_new_path("filled.bin");
    let tap = get_new_path("filled.tap");
    let level = get_new_path("filled.level");
    let name = level.file_name().unwrap().to_str().unwrap();
    let source = format!(
        "{PROGRAM}[at(0x8020), size(8)] section SECOND;\n\
         [at(0x8030), size(8)] section EMPTY;\n\
         [at(0x8040), size(8)] extern section RAM;\n\
         [at(0x8000), size(6), file(\"{name}\")] section LEVEL;\n\
         [section(SECOND)] u8 a = 5;\n\
         [section(RAM)] u8 b;\n\
         [section(LEVEL)] u8 c = 7;\n"
    );
    let program = translate_file(&source);
    let mut settings = ResultSettings::default();
    settings.paths.output = Some(output.clone());
    settings.paths.tap = Some(tap.clone());
    let mut tapes = vec![];
    for (is_filled, size, level_size) in [(false, 0x21, 1), (true, 0x28, 6)] {
        settings.is_filled = is_filled;
        let report = write_files(&program, &settings).unwrap();
        assert!(report.starts_with(&format!("{size} bytes, 0x8000")));
        let mut expected = vec![0; size];
        (expected[0], expected[0x20]) = (0xC9, 5);
        assert_eq!(fs::read(&output).unwrap(), expected);
        let mut expected = vec![0; level_size];
        expected[0] = 7;
        assert_eq!(fs::read(&level).unwrap(), expected);
        tapes.push(fs::read(&tap).unwrap().len());
    }
    assert_eq!(tapes[1] - tapes[0], 7 + 5);
    for path in [output, tap, level] {
        fs::remove_file(path).unwrap();
    }
}

/// Verify that a full section is found by the assembler, and that only the
/// text is written then.
#[test]
fn verify_full_section() {
    let output = get_new_path("full.bin");
    let assembly = get_new_path("full.asm");
    let settings = ResultSettings {
        paths: ResultPaths {
            output: Some(output.clone()),
            ..ResultPaths::default()
        },
        assembly: Some(assembly.clone()),
        has_sizes: false,
        is_filled: false,
    };
    let program = translate_file(&format!("{PROGRAM}u8[16] table;\n"));
    let failure = write_files(&program, &settings).unwrap_err();
    let Failure::Assembler(messages) = failure else {
        panic!("{failure:?}");
    };
    assert!(messages[0].to_string().contains("PROGRAM"), "{messages:?}");
    assert!(!output.exists());
    fs::remove_file(assembly).unwrap();
}

/// Verify that a tape needs a start, and nothing else does.
#[test]
fn verify_start() {
    let tap = get_new_path("start.tap");
    let mut settings = ResultSettings::default();
    settings.paths.tap = Some(tap.clone());
    let program = translate_file(&PROGRAM.replace("main", "start"));
    let failure = write_files(&program, &settings).unwrap_err();
    let Failure::Faults(faults) = failure else {
        panic!("{failure:?}");
    };
    let [Fault::Mistake(0, problem)] = &faults[..] else {
        panic!("{faults:?}");
    };
    assert_eq!(problem.kind, MessageKind::MissingStart);
    assert!(!tap.exists());
    settings.paths.tap = None;
    settings.has_sizes = true;
    assert!(write_files(&program, &settings).is_ok());
}

/// Verify that mistakes in an inserted function name the line of the call.
#[test]
fn verify_insertion_messages() {
    let output = get_new_path("insertion.bin");
    let mut settings = ResultSettings::default();
    settings.paths.output = Some(output.clone());
    let source = PROGRAM.replace("{ }", "{\n f();\n\n f(); }");
    let source =
        format!("{source}naked inline void f() {{ asm {{\n LD A,Q }} }}");
    let program = translate_file(&source);
    let failure = write_files(&program, &settings).unwrap_err();
    let Failure::Assembler(messages) = failure else {
        panic!("{failure:?}");
    };
    let path = program.paths[0].display().to_string();
    let lines: Vec<_> = messages.iter().map(|m| m.line).collect();
    assert_eq!(lines, [7, 7]);
    for (message, line) in messages.iter().zip([3, 5]) {
        let end = format!("(used in {path}:{line})");
        assert!(message.problem.text.ends_with(&end), "{message}");
    }
    assert!(!output.exists());
}

/// Verify that mistakes with fixed addresses name the lines of the source.
#[test]
fn verify_placement_messages() {
    let mut settings = ResultSettings::default();
    settings.paths.output = Some(get_new_path("placement.bin"));
    let section = "[at(0x8000), size(16), default] section S;\n";
    for (source, line, end) in [
        ("[at(0x8004)] u8 a;\n[at(0x8003)] u16 b;", 3, ":2"),
        (
            "[at(0x8005)] naked void f() { asm {\n NOP\n NOP } }\n\
             [at(0x8006)] u8 a = 1;",
            5,
            ":4",
        ),
        ("u8 a;\n[at(0x800F)] u16 b;", 3, "but needs 17"),
    ] {
        let program = translate_file(&format!("{section}{source}"));
        let failure = write_files(&program, &settings).unwrap_err();
        let Failure::Assembler(messages) = failure else {
            panic!("{failure:?}");
        };
        assert_eq!(messages.len(), 1, "{messages:?}");
        let message = &messages[0];
        assert_eq!(message.path, program.paths[0], "{source}");
        assert_eq!(message.line, line, "{source}: {message}");
        assert!(message.problem.text.ends_with(end), "{message}");
    }
}

/// Verify that a tape cannot start with a function without an address.
#[test]
fn verify_inserted_start() {
    let program = PROGRAM.replace("void", "naked inline void");
    assert!(find_start(&translate_file(&program)).is_some());
    let program = PROGRAM.replace("void", "inline void");
    assert!(find_start(&translate_file(&program)).is_none());
}
