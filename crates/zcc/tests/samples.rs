//! Tests of the lexer and the parser with the sample programs.

use std::fs;

use zcc::lexer::{Token, TokenKind, read_tokens};
use zcc::parser::{parse_expression, parse_file};
use zcc::words::{Keyword, Sign};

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

/// Find the end of an expression.
///
/// # Arguments
/// * `tokens` - The tokens from its start on.
///
/// # Returns
/// The number of its tokens, up to a `;` or a bracket that it did not open.
fn measure_expression(tokens: &[Token]) -> usize {
    let mut depth = 0;
    let ends = |token: &Token| {
        let TokenKind::Sign(sign) = &token.kind else {
            return false;
        };
        match sign {
            Sign::OpenBracket | Sign::OpenSquare | Sign::OpenBrace => {
                depth += 1;
            }
            Sign::CloseBracket | Sign::CloseSquare | Sign::CloseBrace => {
                depth -= 1;
            }
            _ => {}
        }
        depth < 0 || depth == 0 && *sign == Sign::Semicolon
    };
    tokens.iter().position(ends).unwrap_or(tokens.len())
}

/// Verify that the parser knows all expressions of the samples.
///
/// # Details
/// Statements are not parsed yet. So this takes what stands behind `=`,
/// `return` and in the brackets of `if`, `while` and `switch`.
#[test]
fn verify_expressions() {
    let mut count = 0;
    for (path, source) in read_samples() {
        let (tokens, _) = read_tokens(&source);
        for start in 1..tokens.len() {
            let is_start = match &tokens[start - 1].kind {
                TokenKind::Sign(Sign::Assign | Sign::AddAssign) => true,
                TokenKind::Keyword(Keyword::Return) => {
                    tokens[start].kind != TokenKind::Sign(Sign::Semicolon)
                }
                TokenKind::Keyword(word) => {
                    matches!(
                        word,
                        Keyword::If | Keyword::While | Keyword::Switch
                    )
                }
                _ => false,
            };
            if !is_start {
                continue;
            }
            // A condition begins with its bracket, which has to be closed.
            let is_condition = matches!(
                &tokens[start - 1].kind,
                TokenKind::Keyword(word) if *word != Keyword::Return
            );
            let start = start + usize::from(is_condition);
            let end = start + measure_expression(&tokens[start..]);
            let result = parse_expression(&tokens[start..end]);
            assert!(result.is_ok(), "{path}: {result:?}");
            count += 1;
        }
    }
    assert!(count > 100, "only {count} expressions found");
}

/// Verify that the parser knows the files that have only functions and
/// variables.
#[test]
fn verify_files() {
    let is_later = |token: &Token| {
        matches!(
            token.kind,
            TokenKind::Keyword(
                Keyword::Enum
                    | Keyword::Import
                    | Keyword::Struct
                    | Keyword::Typedef
            )
        )
    };
    let mut count = 0;
    for (path, source) in read_samples() {
        let (tokens, _) = read_tokens(&source);
        if !tokens.iter().any(is_later) {
            let result = parse_file(&tokens);
            assert!(result.is_ok(), "{path}: {result:?}");
            count += 1;
        }
    }
    assert!(count > 0, "no file is left");
}
