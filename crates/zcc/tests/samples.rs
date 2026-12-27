//! Tests of the lexer and the parser with the sample programs.

use std::fs;

use zcc::lexer::{TokenKind, read_tokens};
use zcc::parser::parse_file;

const SAMPLES: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spectrum48/zc");

/// Read all sample programs.
///
/// # Returns
/// Path and contents of each file.
fn read_samples() -> Vec<(String, Vec<u8>)> {
    let entries = fs::read_dir(SAMPLES).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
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
        let file = parse_file(&tokens)
            .unwrap_or_else(|problem| panic!("{path}:{problem}"));
        assert!(!file.declarations.is_empty(), "{path}");
        let written = file.to_string();
        let (tokens, _) = read_tokens(written.as_bytes());
        let again = parse_file(&tokens).map(|file| file.to_string());
        assert_eq!(again, Ok(written), "{path}");
    }
}

/// Verify that the parser comes to an end wherever a file is cut off.
#[test]
fn verify_cut_trees() {
    for (path, source) in read_samples() {
        let (tokens, _) = read_tokens(&source);
        let errors = (0..tokens.len())
            .filter(|count| parse_file(&tokens[..*count]).is_err());
        // Most places are inside of something.
        assert!(errors.count() > tokens.len() / 2, "{path}");
    }
}
