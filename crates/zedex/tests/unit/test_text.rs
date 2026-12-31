//! Tests of the module `text`.

use super::*;

/// Verify every character that can stand behind a backslash.
#[test]
fn verify_escapes() {
    for (text, expected) in [
        ("\\n", Some((13, 2))),
        ("\\\"x", Some((b'"', 2))),
        ("\\'", Some((b'\'', 2))),
        ("\\\\n", Some((b'\\', 2))),
        ("\\x4a1", Some((0x4A, 4))),
        ("\\xFF", Some((0xFF, 4))),
        ("\\x4", None),
        ("\\x4g", None),
        ("\\x+1", None),
        ("\\q", None),
        ("\\0", None),
        ("\\", None),
        ("n", None),
        ("", None),
    ] {
        assert_eq!(read_escape(text.as_bytes(), 13), expected, "{text}");
    }
    assert_eq!(read_escape(b"\\n", 10), Some((10, 2)));
}

/// Verify that all characters are read as they were written.
#[test]
fn verify_written_characters() {
    assert_eq!(
        write_escaped(b"a\r\n\"'\\~", b"\"", 13),
        "a\\n\\x0A\\\"'\\\\~"
    );
    assert_eq!(write_escaped(b"\r\n\"'", b"'", 10), "\\x0D\\n\"\\'");
    for byte in 0..=255 {
        let text = write_escaped(&[byte], b"\"'", 13);
        let read = match text.as_bytes() {
            [sign] => (*sign, 1),
            text => read_escape(text, 13).unwrap(),
        };
        assert_eq!(read, (byte, text.len()));
    }
}

/// Verify the messages for characters that are not allowed.
#[test]
fn verify_descriptions() {
    for (source, expected, size) in [
        (&b"@x"[..], "@ has no meaning here", 1),
        (b"\xA3\"", "the byte 0xA3 is only allowed in comments", 1),
        (
            "\u{201C}b".as_bytes(),
            "the character \u{201C} (Unicode 201C) is only allowed in comments",
            3,
        ),
        (
            "\u{A0}".as_bytes(),
            "the character \\u{a0} (Unicode 00A0) is only allowed in comments",
            2,
        ),
        (
            b"\x01",
            "the character \\u{1} (Unicode 0001) is only allowed in comments",
            1,
        ),
    ] {
        let description = describe_character(source);
        assert_eq!(description, (expected.to_string(), size));
    }
}
