//! Tests of the module `lexer`.

use super::*;

/// Verify the tokens of a line with everything in it.
#[test]
fn verify_tokens() {
    let name = |text: &str| Token::Name(text.to_string());
    let line = b"\tstart: LD\tA , ( .x+0FFh )<<2;\xE2\x98\xBA \xFF";
    assert_eq!(
        read_tokens(line).unwrap(),
        [
            name("start"),
            Token::Sign(":"),
            name("LD"),
            name("A"),
            Token::Sign(","),
            Token::Sign("("),
            name(".x"),
            Token::Sign("+"),
            Token::Number("0FFh".to_string()),
            Token::Sign(")"),
            Token::Sign("<<"),
            Token::Number("2".to_string()),
        ]
    );
    assert_eq!(
        read_tokens(b"$ $-1 $1f").unwrap(),
        [
            Token::CurrentAddress,
            Token::CurrentAddress,
            Token::Sign("-"),
            Token::Number("1".to_string()),
            Token::HexadecimalNumber("1f".to_string()),
        ]
    );
}

/// Verify quotes in all their uses.
#[test]
fn verify_quotes() {
    let tokens = read_tokens(b"ex af,af' ';' '\\'' \"a;\\n\\x7F\\\"\"");
    assert_eq!(
        tokens.unwrap()[3..],
        [
            Token::Name("AF'".to_string()),
            Token::Character(b';'),
            Token::Character(b'\''),
            Token::Text(None, vec![b'a', b';', 13, 0x7F, b'"']),
        ]
    );
    for line in ["\"abc", "'ab'", "''", "'a", "\"\\q\"", "\"\\x1\""] {
        assert!(read_tokens(line.as_bytes()).is_err(), "{line}");
    }
}

/// Verify that special characters are described.
#[test]
fn verify_special_characters() {
    let error = read_tokens("LD A,\u{201C}".as_bytes()).unwrap_err();
    assert!(error.text.contains("201C"), "{error}");
    let error = read_tokens(b"DB \"\xA3\"").unwrap_err();
    assert!(error.text.contains("0xA3"), "{error}");
    assert!(read_tokens(b"LD A,#5").unwrap_err().text.contains('#'));
}

/// Verify the places of tokens.
#[test]
fn verify_token_places() {
    let line = b"  EX AF,AF' ; (x)";
    let found = read_placed_tokens(line).unwrap().into_iter();
    let found: Vec<_> = found.map(|(_, range)| &line[range]).collect();
    assert_eq!(found, [&b"EX"[..], b"AF", b",", b"AF'"]);
}
