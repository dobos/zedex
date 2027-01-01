//! Tests of the parser with lines that begin with `#`.

use crate::directives::Definitions;
use crate::lexer::read_tokens;
use crate::messages::{MessageKind, Place};
use crate::parser::{parse_file, parse_statements};
use crate::tree::{BufferOrigin, Overflow};

/// Parse a file.
///
/// # Arguments
/// * `source` - The file.
/// * `size` - The value of `SIZE` from the command line.
///
/// # Returns
/// The file as text, with all brackets and one space instead of line ends.
///
/// # Errors
/// Fails with kind, line and column of each mistake.
fn parse_text(
    source: &str,
    size: i64,
) -> Result<String, Vec<(MessageKind, usize, usize)>> {
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, [], "{source}");
    let definitions = Definitions::from([("SIZE".to_string(), size)]);
    match parse_file(&tokens, &definitions) {
        Ok(file) => {
            let text = file.to_string();
            Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
        }
        Err(problems) => {
            let places = problems.iter().map(|found| {
                (found.kind, found.place.line, found.place.column)
            });
            Err(places.collect())
        }
    }
}

/// Verify that a condition leaves the same as if its lines were not there.
///
/// # Arguments
/// * `source` - A file with conditions on `SIZE`.
/// * `cases` - Values of `SIZE`, each with a file without conditions.
fn verify_same(source: &str, cases: &[(i64, &str)]) {
    for (size, expected) in cases {
        let expected = parse_text(expected, *size);
        assert!(expected.is_ok(), "{expected:?}");
        assert_eq!(parse_text(source, *size), expected, "{size}: {source}");
    }
}

/// Verify the only mistake in a file.
///
/// # Arguments
/// * `source` - The file.
/// * `expected` - Kind, line and column of the mistake.
fn verify_mistake(source: &str, expected: (MessageKind, usize, usize)) {
    assert_eq!(parse_text(source, 1), Err(vec![expected]), "{source}");
}

/// Verify that names from `#define` and `-D` become numbers.
#[test]
fn verify_names() {
    verify_same(
        "#define LOW -5\n#define HIGH SIZE + 1\nu8[HIGH] a = HIGH * 2;\n\
         i8 b = LOW;\nvoid f() { x = (SIZE) - y; z = other; a.x = p->LOW; }",
        &[(
            4,
            "u8[5] a = 5 * 2; i8 b = -5; \
             void f() { x = (4) - y; z = other; a.x = p->LOW; }",
        )],
    );
}

/// Verify names that are known too late, or taken.
#[test]
fn verify_wrong_names() {
    let late = "u8 a = B;\n#define B 1";
    verify_mistake(late, (MessageKind::UnknownName, 1, 8));
    // The same in asm, with the place of the name.
    let late = "void f() {\n asm {\n  LD A,LATE } }\n#define LATE 5";
    verify_mistake(late, (MessageKind::UnknownName, 3, 8));
    for source in [
        "#define B 1\nu8 B;",
        "u8 a, B;\n#define B 1",
        "#define B 1\nvoid B() {}",
        "#define B 1\nvoid f(u8 B) {}",
        "#define B 1\nvoid f() { u8 B; }",
        "#define B 1\nstruct B { u8 x; }",
        "#define B 1\nstruct A { u8 B; }",
        "#define B 1\nenum { A, B }",
        "#define B 1\ntypedef u8 B;",
        "u8 SIZE;",
    ] {
        let problems = parse_text(source, 1).unwrap_err();
        assert_eq!(problems.len(), 1, "{source}");
        assert_eq!(problems[0].0, MessageKind::TakenName, "{source}");
    }
    let kind = MessageKind::UnexpectedToken;
    verify_mistake("#define B 1\nB x;", (kind, 2, 1));
}

/// Verify conditions around everything that can be left out.
#[test]
fn verify_places() {
    verify_same(
        "#if SIZE\nimport \"a.zc\";\n#else\nimport \"b.zc\";\n#endif\n\
         import \"c.zc\";\n#if SIZE\nuse section x;\n#else\n\
         use section y;\n#endif\nu8 a;",
        &[
            (1, "import \"a.zc\"; import \"c.zc\"; use section x; u8 a;"),
            (0, "import \"b.zc\"; import \"c.zc\"; use section y; u8 a;"),
        ],
    );
    verify_same(
        "u8 a;\n#if SIZE\nvoid f() {}\n#else\ninline void f() {}\nu8 b;\n\
         #endif\nu8 c;",
        &[
            (1, "u8 a; void f() {} u8 c;"),
            (0, "u8 a; inline void f() {} u8 b; u8 c;"),
        ],
    );
    verify_same(
        "void f() {\na();\n#if SIZE == 1\nif (x) {\n#ifdef SIZE\nb();\n\
         #endif\n}\n#elif SIZE\nc();\n#endif\n}",
        &[
            (0, "void f() { a(); }"),
            (1, "void f() { a(); if (x) { b(); } }"),
            (2, "void f() { a(); c(); }"),
        ],
    );
    verify_same(
        "struct A {\nu8 x;\n#if SIZE\nu8 y, z;\n#endif\n}\n\
         #if SIZE\n[at(1)]\nsection s;\n#else\n[at(2)]\nsection s;\n\
         #endif",
        &[
            (0, "struct A { u8 x; } [at(2)] section s;"),
            (1, "struct A { u8 x; u8 y, z; } [at(1)] section s;"),
        ],
    );
    verify_same(
        "enum {\nA,\n#if SIZE\nB = 4,\n#endif\nC,\n#if SIZE\nD\n#endif\n}",
        &[(0, "enum { A, C }"), (1, "enum { A, B = 4, C, D }")],
    );
}

/// Verify conditions around cases, and around statements in them.
#[test]
fn verify_cases() {
    let source = "void f() {\nswitch (x) {\n#if SIZE == 1\ncase 1:\na();\n\
                  break;\n#endif\ncase 2:\nb();\n#if SIZE == 2\nc();\n#endif\n\
                  break;\n#if SIZE == 3\ncase 3:\nd();\nbreak;\n#else\n\
                  case 4:\ne();\nbreak;\n#endif\n}\n}";
    let build =
        |parts: &str| format!("void f() {{ switch (x) {{ {parts} }} }}");
    let first = "case 1: a(); break;";
    let fourth = "case 4: e(); break;";
    verify_same(
        source,
        &[
            (0, &build(&format!("case 2: b(); break; {fourth}"))),
            (1, &build(&format!("{first} case 2: b(); break; {fourth}"))),
            (2, &build(&format!("case 2: b(); c(); break; {fourth}"))),
            (3, &build("case 2: b(); break; case 3: d(); break;")),
        ],
    );
}

/// Verify that a condition in a case can end with other lines that begin
/// with `#`, directly in front of the next case.
#[test]
fn verify_case_ends() {
    verify_same(
        "void f() {\nswitch (x) {\ncase 1:\n#if SIZE\na();\n#define B 1\n\
         #ifdef B\n#endif\n#endif\ncase 2:\nb();\n}\n}",
        &[
            (0, "void f() { switch (x) { case 1: case 2: b(); } }"),
            (1, "void f() { switch (x) { case 1: a(); case 2: b(); } }"),
        ],
    );
}

/// Verify that syntax is checked in what is left out, but no names.
#[test]
fn verify_unused_parts() {
    let kind = MessageKind::UnexpectedToken;
    let source = "#if 0\nvoid f() {\nx = 5 5;\n}\n#endif\nu8 a;";
    verify_mistake(source, (kind, 3, 7));
    let source = "#define B 1\n#if 0\nB x = later;\nu8 B;\nu8 y = C;\n\
                  #endif\n#define C 1\nu8 a;";
    verify_same(source, &[(1, "u8 a;")]);
}

/// Verify that a condition cannot be around a part of something.
#[test]
fn verify_crossed_conditions() {
    let kind = MessageKind::CrossedCondition;
    for (source, line, column) in [
        // The condition ends inside of the block.
        ("#if 1\nvoid f() {\n#endif\n}", 2, 10),
        // Two heads for one block, which is possible in C.
        ("#if 1\nvoid f() {\n#else\nvoid f(u8 a) {\n#endif\n}", 2, 10),
        // The block ends inside of the condition.
        ("void f() {\n#if 1\na();\n}\n#endif", 4, 1),
        ("struct A {\nu8 x;\n#if 1\nu8 y;\n}\n#endif", 5, 1),
        ("enum {\nA,\n#if 1\nB\n}\n#endif", 5, 1),
        ("void f() {\nwhile (x) {\n#if 1\n}\n#endif\n}", 4, 1),
        (
            "void f() {\nswitch (x) {\ncase 1:\n#if 1\na();\ncase 2:\nb();\n\
             #endif\n}\n}",
            6,
            1,
        ),
    ] {
        let problems = parse_text(source, 1).unwrap_err();
        assert_eq!(problems[0], (kind, line, column), "{source}");
    }
    let unexpected = MessageKind::UnexpectedToken;
    for (source, line) in [
        ("u8 a = 1 +\n#if 1\n2\n#endif\n;", 2),
        ("void f() {\ng(1,\n#if 1\n2,\n#endif\n3);\nh();\n}", 3),
        ("void f() {\nif (a)\n#if 1\nb();\n#endif\n}", 3),
        ("void f(\n#if 1\nu8 a\n#endif\n) {}", 2),
    ] {
        let problems = parse_text(source, 1).unwrap_err();
        assert_eq!(problems[0], (unexpected, line, 1), "{source}");
    }
}

/// Verify that a mistake in one line does not cause others.
#[test]
fn verify_single_messages() {
    let missing = MessageKind::MissingSemicolon;
    let unexpected = MessageKind::UnexpectedToken;
    for (source, expected) in [
        ("void f() {\n#if 1\na()\n#endif\nb();\n}", (missing, 3, 3)),
        (
            "void f() {\n#if 1\na = 5 5\n#endif\nb();\n}",
            (unexpected, 3, 7),
        ),
        ("#if 1\nu8 a = 5 5\n#endif\nu8 b;", (unexpected, 2, 10)),
        (
            "void f() {\n#if 1\na();\n}",
            (MessageKind::OpenCondition, 2, 1),
        ),
        (
            "void f() {\na();\n#endif\n}",
            (MessageKind::WrongCondition, 3, 1),
        ),
        (
            "void f() {\nif (a) {\n#if 1\nb();\n#endif\n\n}\n\
             #if 1\nvoid g() {}\n#endif",
            (MessageKind::OpenBlock, 1, 10),
        ),
    ] {
        verify_mistake(source, expected);
    }
}

/// Verify that warnings do not prevent a tree, and that levels are in it.
#[test]
fn verify_pragmas() {
    let source = b"#pragma once\n#pragma warning(C1001, off)\nu8 a;";
    let (tokens, _) = read_tokens(source);
    let file = parse_file(&tokens, &Definitions::new()).unwrap();
    assert_eq!(file.warnings.len(), 1);
    assert_eq!(file.warnings[0].kind, MessageKind::UnknownPragma);
    assert_eq!(file.to_string(), "#pragma warning(C1001, off)\nu8 a;\n");
    let tree = file.draw_tree();
    assert!(tree.starts_with("#pragma warning(C1001, off)\n"), "{tree}");
    // Only the first of each kind counts, and none that is left out.
    let source = b"#if 0\n#pragma wide on\n#endif\n#pragma unreturned on\n\
                   #pragma unreturned on\n#pragma fallthrough on\n\
                   #pragma unassigned on\nu8 a;";
    let (tokens, _) = read_tokens(source);
    let file = parse_file(&tokens, &Definitions::new()).unwrap();
    let expected = "#pragma unreturned on\n#pragma fallthrough on\n\
                    #pragma unassigned on\n";
    assert!(file.to_string().starts_with(expected), "{file}");
    assert!(file.draw_tree().starts_with(expected));
}

/// Verify `#pragma stroverflow`, which can change several times.
#[test]
fn verify_overflows() {
    let source = b"u8 a;\n#pragma stroverflow(stars)\nu8 b;\n#if 0\n\
                   #pragma stroverflow(stars)\n#endif\n\
                   #pragma stroverflow(truncate)\nu8 c;";
    let (tokens, _) = read_tokens(source);
    let file = parse_file(&tokens, &Definitions::new()).unwrap();
    let expected = "#pragma stroverflow(stars)\n\
                    #pragma stroverflow(truncate)\n";
    assert!(file.to_string().starts_with(expected), "{file}");
    assert!(file.draw_tree().starts_with(expected));
    for (line, overflow) in [
        (1, Overflow::Truncate),
        (3, Overflow::Stars),
        (8, Overflow::Truncate),
    ] {
        let place = Place { line, column: 1 };
        assert_eq!(file.find_overflow(place), overflow, "{line}");
    }
    for source in [
        "#pragma stroverflow on",
        "#pragma stroverflow",
        "#pragma stroverflow(on)",
        "#pragma stroverflow(stars",
        "#pragma stroverflow stars",
        "#pragma stroverflow(stars) on",
    ] {
        let expected = (MessageKind::UnexpectedToken, 1, 1);
        verify_mistake(source, expected);
    }
}

/// Verify `#pragma strbuffer`, which can change several times, too.
#[test]
fn verify_buffer_origins() {
    let source = b"u8 a;\n#pragma strbuffer(library)\nu8 b;\n#if 0\n\
                   #pragma strbuffer(library)\n#endif\n\
                   #pragma strbuffer(stack)\nu8 c;";
    let (tokens, _) = read_tokens(source);
    let file = parse_file(&tokens, &Definitions::new()).unwrap();
    let expected = "#pragma strbuffer(library)\n#pragma strbuffer(stack)\n";
    assert!(file.to_string().starts_with(expected), "{file}");
    assert!(file.draw_tree().starts_with(expected));
    for (line, origin) in [
        (1, BufferOrigin::Stack),
        (3, BufferOrigin::Library),
        (8, BufferOrigin::Stack),
    ] {
        let place = Place { line, column: 1 };
        assert_eq!(file.find_buffer_origin(place), origin, "{line}");
    }
    for source in [
        "#pragma strbuffer on",
        "#pragma strbuffer",
        "#pragma strbuffer(heap)",
        "#pragma strbuffer(stars)",
        "#pragma strbuffer(library",
        "#pragma strbuffer(library) on",
        "#pragma strbuffer(library, unsafe)",
    ] {
        let expected = (MessageKind::UnexpectedToken, 1, 1);
        verify_mistake(source, expected);
    }
}

/// Verify that statements alone can have conditions, too.
#[test]
fn verify_statements() {
    let source = b"#define A 2\n#if A > 1\nx = A;\n#else\ny = A;\n#endif";
    let (tokens, _) = read_tokens(source);
    let statements = parse_statements(&tokens).unwrap();
    assert_eq!(statements.len(), 1);
    assert_eq!(statements[0].to_string(), "x = 2;");
}
