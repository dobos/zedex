//! Characters in quotes, as the assembler, the compiler and the debugger read
//! and write them.
//!
//! Behind a backslash, `n`, a quote, the backslash itself, and `x` with two
//! digits have a meaning. Which character begins a new line depends on the ROM
//! of the machine, so the caller has to know it.

/// What to say about a backslash without a meaning.
pub const ESCAPE_RULE: &str = "behind a \\ only n, \", ', \\ and x with two \
                               hexadecimal digits have a meaning";

/// Read a character that is written with a backslash.
///
/// # Arguments
/// * `rest` - The text from the backslash on.
/// * `line_end` - The character for `\n`.
///
/// # Returns
/// The character, and how many bytes of the text belong to it. Nothing if the
/// backslash has no meaning; `ESCAPE_RULE` says why.
pub fn read_escape(rest: &[u8], line_end: u8) -> Option<(u8, usize)> {
    match rest {
        [b'\\', b'n', ..] => Some((line_end, 2)),
        [b'\\', sign @ (b'"' | b'\'' | b'\\'), ..] => Some((*sign, 2)),
        [b'\\', b'x', high, low, ..] => {
            let digit = |byte: &u8| char::from(*byte).to_digit(16);
            let (high, low) = digit(high).zip(digit(low))?;
            Some(((high * 16 + low) as u8, 4))
        }
        _ => None,
    }
}

/// Write characters as they can stand in quotes.
///
/// # Arguments
/// * `text` - The characters.
/// * `quotes` - The quotes that get a backslash.
/// * `line_end` - The character that is written as `\n`.
///
/// # Returns
/// The text without quotes around it. `read_escape` gives the same characters.
pub fn write_escaped(text: &[u8], quotes: &[u8], line_end: u8) -> String {
    let mut escaped = String::new();
    for &byte in text {
        if byte == b'\\' || quotes.contains(&byte) {
            escaped.push('\\');
            escaped.push(char::from(byte));
        } else if byte == line_end {
            escaped += "\\n";
        } else if matches!(byte, b' '..=b'~') {
            escaped.push(char::from(byte));
        } else {
            escaped += &format!("\\x{byte:02X}");
        }
    }
    escaped
}

/// Describe a character that is not allowed in a source.
///
/// # Arguments
/// * `rest` - The source from this character on.
///
/// # Returns
/// The text of the message, and how many bytes the character has.
pub fn describe_character(rest: &[u8]) -> (String, usize) {
    let text = String::from_utf8_lossy(&rest[..rest.len().min(4)]);
    match text.chars().next() {
        Some(char::REPLACEMENT_CHARACTER) | None => {
            let byte = rest.first().copied().unwrap_or_default();
            let text =
                format!("the byte 0x{byte:02X} is only allowed in comments");
            (text, 1)
        }
        Some(character) if character.is_ascii_graphic() => {
            (format!("{character} has no meaning here"), 1)
        }
        Some(character) => {
            let text = format!(
                "the character {} (Unicode {:04X}) is only allowed in \
                 comments",
                character.escape_debug(),
                u32::from(character)
            );
            (text, character.len_utf8())
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_text.rs"]
mod tests;
