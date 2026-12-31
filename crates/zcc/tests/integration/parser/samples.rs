//! Tests of the lexer and the parser with the sample programs.

use std::fs;
use std::path::Path;

use zcc::checker::Checker;
use zcc::directives::Definitions;
use zcc::lexer::{TokenKind, read_tokens};
use zcc::parser::parse_file;
use zcc::program::Program;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Where files without wrong syntax are.
const DIRECTORIES: [&str; 6] = [
    "library/generic",
    "library/z80",
    "library/z80/spectrum48",
    "library/z80/spectrum48/original",
    "examples/z80/spectrum48",
    "examples/z80/spectrum48/original",
];

const CONDITIONS: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/conditions.zc");

/// Read the libraries, the programs for the Spectrum, and the example for
/// lines with `#`.
///
/// # Returns
/// Path and contents of each file.
fn read_samples() -> Vec<(String, Vec<u8>)> {
    let directories = DIRECTORIES.iter();
    let entries = directories.flat_map(|directory| {
        fs::read_dir(format!("{PROJECT}/{directory}")).unwrap()
    });
    let paths = entries.map(|entry| entry.unwrap().path());
    let paths = paths.filter(|path| {
        path.extension().is_some_and(|extension| extension == "zc")
    });
    let paths = paths.chain([CONDITIONS.into()]);
    let samples: Vec<_> = paths
        .map(|path| (path.display().to_string(), fs::read(&path).unwrap()))
        .collect();
    assert!(!samples.is_empty());
    samples
}

/// Verify that the samples have no mistake for the lexer.
#[test]
fn verify_samples() {
    for (path, source) in read_samples() {
        let (tokens, problems) = read_tokens(&source);
        assert_eq!(problems, [], "{path}");
        let count = |wanted: fn(&TokenKind) -> bool| {
            tokens.iter().filter(|token| wanted(&token.kind)).count()
        };
        let starts = count(|kind| matches!(kind, TokenKind::Directive(_)));
        let ends = count(|kind| *kind == TokenKind::DirectiveEnd);
        assert_eq!(starts, ends, "{path}");
    }
}

/// Verify that the lexer comes to an end wherever a file is cut off.
#[test]
fn verify_cut_files() {
    for (path, source) in read_samples() {
        for size in 0..source.len() {
            let (tokens, _) = read_tokens(&source[..size]);
            assert!(tokens.len() <= size + 1, "{path}, {size} bytes");
        }
    }
}

/// Verify that the parser knows all samples. What it writes with all brackets
/// has to mean the same, so it must not change if it is parsed again.
#[test]
fn verify_trees() {
    for (path, source) in read_samples() {
        let (tokens, _) = read_tokens(&source);
        let file = parse_file(&tokens, &Definitions::new())
            .unwrap_or_else(|problems| panic!("{path}:{}", problems[0]));
        let count = file.declarations.len() + file.imports.len();
        assert!(count > 0, "{path}");
        let written = file.to_string();
        let (tokens, _) = read_tokens(written.as_bytes());
        let again = parse_file(&tokens, &Definitions::new())
            .map(|file| file.to_string());
        assert_eq!(again, Ok(written), "{path}");
    }
}

/// Verify that the parser comes to an end wherever a file is cut off.
#[test]
fn verify_cut_trees() {
    for (path, source) in read_samples() {
        let (tokens, _) = read_tokens(&source);
        let errors = (0..tokens.len()).filter(|count| {
            parse_file(&tokens[..*count], &Definitions::new()).is_err()
        });
        // Most places are inside of something.
        assert!(errors.count() > tokens.len() / 2, "{path}");
    }
}

/// Verify that a single wrong token does not cause several messages.
///
/// # Details
/// Each token is left out once. Often the rest is still a program. Where it is
/// not, one message is right, and all others would be false. A few cannot be
/// avoided: without the `{` of a loop, its `}` has to belong to another block.
#[test]
fn verify_single_messages() {
    let mut single = 0;
    let mut several = 0;
    for (path, source) in read_samples() {
        let (tokens, _) = read_tokens(&source);
        for index in 0..tokens.len() {
            // The lexer adds this one itself, so no file can be without it.
            if tokens[index].kind == TokenKind::DirectiveEnd {
                continue;
            }
            let mut damaged = tokens.clone();
            damaged.remove(index);
            if let Err(problems) = parse_file(&damaged, &Definitions::new()) {
                assert!(problems.len() < 6, "{path}:{}", tokens[index].place);
                single += usize::from(problems.len() == 1);
                several += usize::from(problems.len() > 1);
            }
        }
    }
    println!("{single} with one message, {several} with more");
    assert!(single > 2000, "only {single}");
    assert!(single > several * 50, "{several} beside {single}");
}

/// Verify that how lines are indented means nothing in a correct program.
#[test]
fn verify_indentation() {
    for (path, source) in read_samples() {
        let write_file = |source: &str| {
            let (tokens, _) = read_tokens(source.as_bytes());
            parse_file(&tokens, &Definitions::new())
                .map(|file| file.to_string())
        };
        let source = String::from_utf8(source).unwrap();
        let expected = write_file(&source);
        // The lines of an asm block are kept as they are.
        let remove_spaces = |text: &str| {
            let lines = text.lines().map(str::trim_start);
            lines.collect::<Vec<_>>().join("\n")
        };
        let flat = write_file(&remove_spaces(&source)).unwrap();
        let expected = expected.unwrap();
        assert_eq!(flat, remove_spaces(&expected) + "\n", "{path}");
    }
}

/// Verify that all mistakes in the examples for messages are found, and no
/// others. Their numbers are in its comments.
#[test]
fn verify_messages() {
    for name in [
        "messages",
        "names",
        "types",
        "statements",
        "z80/attributes",
        "z80/spectrum48/sections",
        "z80/registers",
        "z80/combinations",
        "z80/function_types",
    ] {
        let path = format!("{PROJECT}/examples/{name}.zc");
        let source = fs::read_to_string(&path).unwrap();
        let expected: Vec<_> = (1..)
            .zip(source.lines())
            .filter_map(|(line, text)| {
                let (_, number) = text.split_once("// C")?;
                Some((line, number.split_once(':')?.0.parse::<u16>().unwrap()))
            })
            .collect();
        assert!(expected.len() > 5);
        let program =
            Program::read(Path::new(&path), &Definitions::new(), &[]).unwrap();
        assert_eq!(program.sources.len(), 1);
        // After syntax errors, nothing else is checked.
        let found = if program.has_errors() {
            program.sources[0].problems.clone()
        } else {
            Checker::check(&program).collect_problems(0)
        };
        let found = found.iter();
        let found = found.map(|found| (found.place.line, found.kind as u16));
        assert_eq!(found.collect::<Vec<_>>(), expected, "{name}");
    }
}
