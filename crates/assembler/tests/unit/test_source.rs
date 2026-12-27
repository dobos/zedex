//! Tests of the module `source`.

use super::*;

/// Verify all kinds of line ends, also mixed.
#[test]
fn verify_line_ends() {
    let expected: [&[u8]; 4] = [b"a", b"b", b"", b"c"];
    assert_eq!(split_lines(b"a\nb\n\nc"), expected);
    assert_eq!(split_lines(b"a\r\nb\r\n\r\nc\r\n"), expected);
    assert_eq!(split_lines(b"a\rb\r\rc\r"), expected);
    assert_eq!(split_lines(b"a\r\nb\n\rc\n"), expected);
    assert_eq!(split_lines(b"\xEF\xBB\xBFa"), [b"a"]);
    assert!(split_lines(b"").is_empty());
}
