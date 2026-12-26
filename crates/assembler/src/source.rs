//! Lines of source files.

/// Bytes that some editors write at the start of a UTF-8 file.
const UTF8_MARK: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Split a source file into lines.
///
/// # Arguments
/// * `contents` - Contents of the file.
///
/// # Returns
/// The lines without their ends.
///
/// # Details
/// A line ends with LF, CR LF or CR, which can be mixed.
pub fn split_lines(contents: &[u8]) -> Vec<&[u8]> {
    let mut rest = contents.strip_prefix(UTF8_MARK).unwrap_or(contents);
    let mut lines = Vec::new();
    while !rest.is_empty() {
        let is_end = |byte: &u8| matches!(byte, b'\n' | b'\r');
        let size = rest.iter().position(is_end).unwrap_or(rest.len());
        lines.push(&rest[..size]);
        rest = match &rest[size..] {
            [b'\r', b'\n', next @ ..] | [_, next @ ..] => next,
            [] => &[],
        };
    }
    lines
}

#[cfg(test)]
mod tests {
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
}
