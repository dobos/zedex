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
#[path = "../tests/unit/test_source.rs"]
mod tests;
