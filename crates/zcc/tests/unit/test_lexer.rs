//! Tests of the lexer.

use super::*;

/// Read a source without mistakes.
///
/// # Arguments
/// * `source` - The source.
///
/// # Returns
/// The tokens without their places.
fn read_kinds(source: &str) -> Vec<TokenKind> {
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, [], "{source}");
    tokens.into_iter().map(|token| token.kind).collect()
}

/// Read a source with mistakes.
///
/// # Arguments
/// * `source` - The source.
///
/// # Returns
/// Kind, line and column of each mistake.
fn read_problems(source: &[u8]) -> Vec<(MessageKind, usize, usize)> {
    let (_, problems) = read_tokens(source);
    let summarize = |problem: &Problem| {
        (problem.kind, problem.place.line, problem.place.column)
    };
    problems.iter().map(summarize).collect()
}

/// Build the token of a name.
///
/// # Arguments
/// * `name` - The name.
///
/// # Returns
/// The token.
fn build_name(name: &str) -> TokenKind {
    TokenKind::Name(name.to_string())
}

/// Verify the example at the top of this file.
#[test]
fn verify_statement() {
    assert_eq!(
        read_kinds("lives -= 0x01;   // too slow"),
        [
            build_name("lives"),
            TokenKind::Sign(Sign::SubtractAssign),
            TokenKind::Number(1),
            TokenKind::Sign(Sign::Semicolon),
        ]
    );
}

/// Verify that spaces are only needed between words.
#[test]
fn verify_spaces() {
    let expected = read_kinds("u8 [ 32 ] line ; x = y + z ;");
    assert_eq!(read_kinds("u8[32]line;x=y+z;"), expected);
    assert_eq!(read_kinds("u8\n[32]\tline;\r\nx=\ry+z;"), expected);
    assert_eq!(read_kinds("u8/**/[32]line;/* x\n */x=y+z;"), expected);
    assert_eq!(read_kinds("u8x"), [build_name("u8x")]);
}

/// Verify that the longest sign wins, even if it makes no sense.
#[test]
fn verify_longest_sign() {
    assert_eq!(
        read_kinds("a<<=b---c"),
        [
            build_name("a"),
            TokenKind::Sign(Sign::ShiftLeftAssign),
            build_name("b"),
            TokenKind::Sign(Sign::Decrement),
            TokenKind::Sign(Sign::Minus),
            build_name("c"),
        ]
    );
}

/// Verify numbers with a fraction or an exponent.
#[test]
fn verify_fractions() {
    for number in ["1.5", "0.25", "1.5e3", "1.5E-3", "2.0e+1", "1e6"] {
        let expected = [TokenKind::Fraction(number.to_string())];
        assert_eq!(read_kinds(number), expected);
    }
    for number in ["1.5f", "1.2.3", "0x1.8", "1.5e", "1e", "1.5e-3x"] {
        assert_eq!(
            read_problems(number.as_bytes()),
            [(MessageKind::WrongNumber, 1, 1)],
            "{number}"
        );
    }
    // These are calculations and a field, not exponents and fractions.
    let minus = TokenKind::Sign(Sign::Minus);
    let expected = [TokenKind::Number(0x1E), minus, TokenKind::Number(3)];
    assert_eq!(read_kinds("0x1e-3"), expected);
    assert_eq!(read_kinds("0X1E-3"), expected);
    let dot = TokenKind::Sign(Sign::Dot);
    let expected = [TokenKind::Number(3), dot, build_name("x")];
    assert_eq!(read_kinds("3.x"), expected);
}

/// Verify all ways to write a number.
#[test]
fn verify_numbers() {
    assert_eq!(
        read_kinds("0 255 0xfF 0B101 0xFFFFFFFF 9223372036854775807"),
        [0, 255, 255, 5, 0xFFFF_FFFF, i64::MAX].map(TokenKind::Number)
    );
    for number in ["12a", "0b12", "0x", "010", "1_000", "5u"] {
        assert_eq!(
            read_problems(number.as_bytes()),
            [(MessageKind::WrongNumber, 1, 1)],
            "{number}"
        );
    }
    assert_eq!(
        read_problems(b"9223372036854775808"),
        [(MessageKind::NumberTooLarge, 1, 1)]
    );
}

/// Verify characters and strings, with everything a backslash can do.
#[test]
fn verify_quotes() {
    assert_eq!(
        read_kinds(r#"'a' '\'' '"' "" "// \"\x7F\\\n""#),
        [
            TokenKind::Character(b'a'),
            TokenKind::Character(b'\''),
            TokenKind::Character(b'"'),
            TokenKind::String(vec![]),
            TokenKind::String(b"// \"\x7F\\\r".to_vec()),
        ]
    );
    for source in ["''", "'ab'", "'a"] {
        assert_eq!(
            read_problems(source.as_bytes()),
            [(MessageKind::WrongCharacterValue, 1, 1)],
            "{source}"
        );
    }
    assert_eq!(
        read_problems(br#""a\qb" "\x1""#),
        [
            (MessageKind::WrongEscape, 1, 3),
            (MessageKind::WrongEscape, 1, 9),
        ]
    );
}

/// Verify strings with values. What is in one of them can be anything, also a
/// string or a list.
#[test]
fn verify_interpolated_strings() {
    let start = |text: &str| TokenKind::StringStart(text.into());
    let middle = |text: &str| TokenKind::StringMiddle(text.into());
    let end = |text: &str| TokenKind::StringEnd(text.into());
    let text = |text: &str| TokenKind::String(text.into());
    assert_eq!(
        read_kinds("$\"n = {n}, {m}!\" + n"),
        [
            start("n = "),
            build_name("n"),
            middle(", "),
            build_name("m"),
            end("!"),
            TokenKind::Sign(Sign::Plus),
            build_name("n"),
        ]
    );
    assert_eq!(
        read_kinds(r#"$"{{{$"<{"a}"}>"}\"}}" $"{{}}""#),
        [
            start("{"),
            start("<"),
            text("a}"),
            end(">"),
            end("\"}"),
            text("{}"),
        ]
    );
    // The braces of a list do not end the value.
    assert_eq!(
        read_kinds("$\"{f({ 1 })}\" }"),
        [
            start(""),
            build_name("f"),
            TokenKind::Sign(Sign::OpenBracket),
            TokenKind::Sign(Sign::OpenBrace),
            TokenKind::Number(1),
            TokenKind::Sign(Sign::CloseBrace),
            TokenKind::Sign(Sign::CloseBracket),
            end(""),
            TokenKind::Sign(Sign::CloseBrace),
        ]
    );
    for (source, expected) in [
        ("$\"a", vec![(MessageKind::OpenString, 1, 1)]),
        (" $\"a{b", vec![(MessageKind::OpenString, 1, 2)]),
        (
            "$\"a{b\nc}\";",
            vec![
                (MessageKind::OpenString, 1, 1),
                (MessageKind::OpenString, 2, 3),
            ],
        ),
        ("$\"a{b}c", vec![(MessageKind::OpenString, 1, 1)]),
        ("$\"{$\"{a", vec![(MessageKind::OpenString, 1, 1)]),
        ("$\"a}b\"", vec![(MessageKind::WrongEscape, 1, 4)]),
        ("$ \"a\"", vec![(MessageKind::WrongCharacter, 1, 1)]),
    ] {
        assert_eq!(read_problems(source.as_bytes()), expected, "{source}");
    }
}

/// Verify that a line with `#` ends with the line.
#[test]
fn verify_directives() {
    let define = || TokenKind::Directive("define".to_string());
    let expected = [
        define(),
        build_name("SIZE"),
        TokenKind::Number(2),
        TokenKind::DirectiveEnd,
        TokenKind::Keyword(Keyword::Void),
    ];
    assert_eq!(read_kinds("#define SIZE 2\nvoid"), expected);
    assert_eq!(read_kinds("  # define SIZE 2 // two\r\nvoid"), expected);
    assert_eq!(read_kinds("#define SIZE \\\n 2\nvoid"), expected);
    assert_eq!(read_kinds("/* a */ #define SIZE /*\n*/ 2\nvoid"), expected);
    assert_eq!(read_kinds("#define SIZE 2"), expected[..4]);

    for source in ["x #define", "#define A #B", "#define A \\\n#B", "#\n"] {
        let problems = read_problems(source.as_bytes());
        assert_eq!(problems.len(), 1, "{source}");
        assert_eq!(problems[0].0, MessageKind::WrongDirective, "{source}");
    }
}

/// Verify that an `asm` block stays as it is and ends at the right `}`.
#[test]
fn verify_assembly() {
    let text = "\n EX AF,AF' ; } 'x\n LD A,'}'\n LD HL,\"}\\\"}\"\n";
    let source = format!("asm {{{text}}} x");
    assert_eq!(
        read_kinds(&source),
        [
            TokenKind::Keyword(Keyword::Asm),
            TokenKind::Sign(Sign::OpenBrace),
            TokenKind::Assembly(text.as_bytes().to_vec()),
            TokenKind::Sign(Sign::CloseBrace),
            build_name("x"),
        ]
    );
    let (tokens, _) = read_tokens(source.as_bytes());
    assert_eq!(tokens[4].place, Place { line: 5, column: 3 });
    assert_eq!(
        read_problems(b"asm { RET ; }\n"),
        [(MessageKind::OpenAssembly, 1, 6)]
    );
}

/// Verify that `<` begins a path behind `import`, and only there.
#[test]
fn verify_library_paths() {
    assert_eq!(
        read_kinds("import <48k/my-rom.zc>; import \"a.zc\"; a < b > c"),
        [
            TokenKind::Keyword(Keyword::Import),
            TokenKind::LibraryPath(b"48k/my-rom.zc".to_vec()),
            TokenKind::Sign(Sign::Semicolon),
            TokenKind::Keyword(Keyword::Import),
            TokenKind::String(b"a.zc".to_vec()),
            TokenKind::Sign(Sign::Semicolon),
            build_name("a"),
            TokenKind::Sign(Sign::Less),
            build_name("b"),
            TokenKind::Sign(Sign::Greater),
            build_name("c"),
        ]
    );
    assert_eq!(
        read_problems(b"import <a.zc;\nb"),
        [(MessageKind::OpenPath, 1, 8)]
    );
}

/// Verify lines and columns, with all line ends and with UTF-8.
#[test]
fn verify_places() {
    let source = "\u{FEFF}a\r\n  b\r/* \u{E9} */ c\n\n\td";
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, []);
    let places: Vec<String> =
        tokens.iter().map(|token| token.place.to_string()).collect();
    assert_eq!(places, ["1:1", "2:3", "3:9", "5:2"]);
}

/// Verify that the lexer goes on after a mistake and finds all.
#[test]
fn verify_several_problems() {
    let source = "a @ \u{201C}b\n\"open\nc = 09;\n\\ d /* e";
    let (tokens, _) = read_tokens(source.as_bytes());
    assert_eq!(
        read_problems(source.as_bytes()),
        [
            (MessageKind::WrongCharacter, 1, 3),
            (MessageKind::WrongCharacter, 1, 5),
            (MessageKind::OpenString, 2, 1),
            (MessageKind::WrongNumber, 3, 5),
            (MessageKind::WrongCharacter, 4, 1),
            (MessageKind::OpenComment, 4, 5),
        ]
    );
    let last = tokens.last().map(|token| &token.kind);
    assert_eq!(last, Some(&build_name("d")));
    assert_eq!(
        read_problems(b"\"\xA3\""),
        [(MessageKind::WrongCharacter, 1, 2)]
    );
}

/// Verify that the lexer reads every character as it was written.
#[test]
fn verify_escaped_strings() {
    let all: Vec<u8> = (0..=255).collect();
    let source = format!("\"{}\"", write_escaped(&all));
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, []);
    assert_eq!(tokens[0].kind, TokenKind::String(all));
    assert_eq!(write_escaped(b"a\n'"), "a\\x0A\\'");
}
