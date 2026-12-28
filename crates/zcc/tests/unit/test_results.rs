//! Tests of the files that the compiler writes.

use std::fs;

use super::*;
use crate::lowering::tests::translate_file;
use crate::messages::MessageKind;

/// A program that returns at once.
const PROGRAM: &str = "\
section PROGRAM { start = 0x8000; size = 0x10; default; }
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
