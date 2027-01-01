//! Tests of the command line.

use zasm::results::ResultPaths;

use super::*;

/// Parse a command line.
///
/// # Arguments
/// * `line` - The words, with one space between them.
///
/// # Returns
/// The settings.
///
/// # Errors
/// Fails if the command line is wrong.
fn parse_line(line: &str) -> Result<Settings, UsageError> {
    let words: Vec<String> = line.split(' ').map(str::to_string).collect();
    Settings::parse(&words)
}

/// Verify all options together, with the file between them.
#[test]
fn verify_options() {
    let line = "-D DEBUG -DSIZE=0x20 -L lib/one game.zc -Llib/two \
                -D LOW=-1 --platform z80/cpm --show tokens";
    let definitions = [("DEBUG", 1), ("SIZE", 32), ("LOW", -1)];
    let expected = Settings {
        task: Task::Compile("game.zc".into()),
        definitions: definitions
            .map(|(name, value)| (name.to_string(), value))
            .into(),
        libraries: vec!["lib/one".into(), "lib/two".into()],
        platform: Some("z80/cpm".into()),
        shown_stage: Some(Stage::Tokens),
        calls: vec![],
        results: ResultSettings::default(),
    };
    assert_eq!(parse_line(line).unwrap(), expected);
}

/// Verify that an expression can take the place of the file.
#[test]
fn verify_value() {
    let settings = parse_line("-D SIZE=4 --value SIZE*2").unwrap();
    assert_eq!(settings.task, Task::Calculate("SIZE*2".to_string()));
    assert_eq!(settings.definitions["SIZE"], 4);
}

/// Verify that nothing has a default.
#[test]
fn verify_no_defaults() {
    let settings = parse_line("game.zc").unwrap();
    assert!(settings.definitions.is_empty());
    assert!(settings.libraries.is_empty());
    assert_eq!(settings.platform, None);
    assert_eq!(settings.shown_stage, None);
    let settings = parse_line("game.zc --show names").unwrap();
    assert_eq!(settings.shown_stage, Some(Stage::Names));
}

/// Verify that several calls can be tried.
#[test]
fn verify_calls() {
    let line = "a.zc --run f(1) --show intermediate --run g()";
    let settings = parse_line(line).unwrap();
    assert_eq!(settings.calls, ["f(1)", "g()"]);
    assert_eq!(settings.shown_stage, Some(Stage::Intermediate));
    let words = ["a.zc", "--show", "instructions"].map(String::from);
    let settings = Settings::parse(&words).unwrap();
    assert_eq!(settings.shown_stage, Some(Stage::Instructions));
    let settings = parse_line("a.zc --show contents").unwrap();
    assert_eq!(settings.shown_stage, Some(Stage::Contents));
}

/// Verify the options for what is written.
#[test]
fn verify_results() {
    let line = "a.zc --tap a.tap --output a.bin --listing a.lst \
                --debug-file a.dbg --assembly a.asm --sizes";
    let results = parse_line(line).unwrap().results;
    assert!(results.is_wanted());
    assert!(results.has_sizes);
    assert_eq!(results.assembly, Some("a.asm".into()));
    let expected = ResultPaths {
        output: Some("a.bin".into()),
        tap: Some("a.tap".into()),
        listing: Some("a.lst".into()),
        header: None,
        debug_file: Some("a.dbg".into()),
    };
    assert_eq!(results.paths, expected);
    assert!(parse_line("a.zc --sizes").unwrap().results.is_wanted());
    assert!(!parse_line("a.zc --show types").unwrap().results.is_wanted());
}

/// Verify that files are only filled on demand, and that the last option
/// counts.
#[test]
fn verify_truncation() {
    for (options, is_filled) in [
        ("", false),
        (" --truncate", false),
        (" --no-truncate", true),
        (" --no-truncate --truncate", false),
        (" --truncate --no-truncate", true),
    ] {
        let results = parse_line(&format!("a.zc{options}")).unwrap().results;
        assert_eq!(results.is_filled, is_filled, "{options}");
        // It is about other files, and wants none itself.
        assert!(!results.is_wanted(), "{options}");
    }
}

/// Verify that wrong command lines are found.
#[test]
fn verify_mistakes() {
    for line in [
        "-D DEBUG",
        "game.zc other.zc",
        "game.zc -D",
        "game.zc -L",
        "game.zc --platform",
        "game.zc --platform z80 --platform z80",
        "game.zc --tap",
        "game.zc --tap a.tap --tap b.tap",
        "game.zc -D 5",
        "game.zc -D while",
        "game.zc -D A=B",
        "game.zc -D A=",
        "game.zc -D A=010",
        "game.zc -D A -D A=2",
        "game.zc --show trees",
        "game.zc --show",
        "game.zc -x",
        "game.zc --value 1",
        "--value",
    ] {
        assert!(parse_line(line).is_err(), "{line}");
    }
}
