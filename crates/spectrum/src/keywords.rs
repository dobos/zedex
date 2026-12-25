//! The keywords of the original ROM, and splitting a BASIC line into them.

/// A keyword kind tells how a keyword is entered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeywordKind {
    /// One key while the cursor is `K`.
    Command,
    /// SYMBOL SHIFT and a key.
    Symbol,
    /// A key in extended mode.
    Extended,
    /// SYMBOL SHIFT and a key in extended mode.
    ExtendedSymbol,
}

/// A part is what a single action at the keyboard enters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// A keyword; its kind, and the key that enters it.
    Keyword(KeywordKind, char),
    /// Any other character.
    Character(char),
}

/// A placed part is a part with its position in the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedPart {
    /// The part.
    pub part: Part,
    /// Offset of its first byte.
    pub start: usize,
}

/// All keywords of a kind, each with its key.
type KeywordList = &'static [(&'static str, char)];

/// The keywords by kind.
#[rustfmt::skip]
const KEYWORDS: [(KeywordKind, KeywordList); 4] = [
    (KeywordKind::Command, &[
        ("NEW", 'a'), ("BORDER", 'b'), ("CONTINUE", 'c'), ("DIM", 'd'),
        ("REM", 'e'), ("FOR", 'f'), ("GO TO", 'g'), ("GO SUB", 'h'),
        ("INPUT", 'i'), ("LOAD", 'j'), ("LIST", 'k'), ("LET", 'l'),
        ("PAUSE", 'm'), ("NEXT", 'n'), ("POKE", 'o'), ("PRINT", 'p'),
        ("PLOT", 'q'), ("RUN", 'r'), ("SAVE", 's'), ("RANDOMIZE", 't'),
        ("IF", 'u'), ("CLS", 'v'), ("DRAW", 'w'), ("CLEAR", 'x'),
        ("RETURN", 'y'), ("COPY", 'z'),
    ]),
    (KeywordKind::Symbol, &[
        ("STOP", 'a'), ("STEP", 'd'), (">=", 'e'), ("TO", 'f'),
        ("THEN", 'g'), ("AT", 'i'), ("<=", 'q'), ("NOT", 's'),
        ("OR", 'u'), ("<>", 'w'), ("AND", 'y'),
    ]),
    (KeywordKind::Extended, &[
        ("READ", 'a'), ("BIN", 'b'), ("LPRINT", 'c'), ("DATA", 'd'),
        ("TAN", 'e'), ("SGN", 'f'), ("ABS", 'g'), ("SQR", 'h'),
        ("CODE", 'i'), ("VAL", 'j'), ("LEN", 'k'), ("USR", 'l'),
        ("PI", 'm'), ("INKEY$", 'n'), ("PEEK", 'o'), ("TAB", 'p'),
        ("SIN", 'q'), ("INT", 'r'), ("RESTORE", 's'), ("RND", 't'),
        ("CHR$", 'u'), ("LLIST", 'v'), ("COS", 'w'), ("EXP", 'x'),
        ("STR$", 'y'), ("LN", 'z'),
    ]),
    (KeywordKind::ExtendedSymbol, &[
        ("BRIGHT", 'b'), ("PAPER", 'c'), ("ATN", 'e'), ("CIRCLE", 'h'),
        ("IN", 'i'), ("VAL$", 'j'), ("SCREEN$", 'k'), ("ATTR", 'l'),
        ("INVERSE", 'm'), ("OVER", 'n'), ("OUT", 'o'), ("ASN", 'q'),
        ("VERIFY", 'r'), ("MERGE", 't'), ("FLASH", 'v'), ("ACS", 'w'),
        ("INK", 'x'), ("BEEP", 'z'), ("FORMAT", '0'), ("DEF FN", '1'),
        ("FN", '2'), ("LINE", '3'), ("OPEN #", '4'), ("CLOSE #", '5'),
        ("MOVE", '6'), ("ERASE", '7'), ("POINT", '8'), ("CAT", '9'),
    ]),
];

/// Split a BASIC line into the parts to enter.
///
/// # Arguments
/// * `line` - The line as a listing shows it.
///
/// # Returns
/// The parts in order.
///
/// # Details
/// Keywords are in upper case. Text in quotes and after `REM` is not
/// searched for them. Spaces next to a keyword are left out, because the ROM
/// shows them by itself.
pub fn split_line(line: &str) -> Vec<PlacedPart> {
    let mut parts: Vec<PlacedPart> = Vec::new();
    let mut is_quoted = false;
    let mut is_remark = false;
    let mut start = 0;
    while let Some(character) = line[start..].chars().next() {
        let keyword = if is_quoted || is_remark {
            None
        } else {
            find_keyword(line, start)
        };
        if let Some((part, length)) = keyword {
            while parts
                .last()
                .is_some_and(|last| last.part == Part::Character(' '))
            {
                parts.pop();
            }
            parts.push(PlacedPart { part, start });
            is_remark = &line[start..start + length] == "REM";
            start += length;
            start += count_spaces(&line[start..]);
        } else {
            is_quoted ^= character == '"' && !is_remark;
            let part = Part::Character(character);
            parts.push(PlacedPart { part, start });
            start += character.len_utf8();
        }
    }
    parts
}

/// Find the longest keyword at a position.
///
/// # Arguments
/// * `line` - The line.
/// * `start` - Offset at which the keyword must begin.
///
/// # Returns
/// The keyword and its length in the line, or nothing.
///
/// # Details
/// A keyword does not begin or end within a word, so that the variable
/// `TOTAL` does not contain `TO`.
fn find_keyword(line: &str, start: usize) -> Option<(Part, usize)> {
    let rest = &line[start..];
    let is_letter = |character: char| character.is_ascii_alphabetic();
    let is_within_word =
        rest.starts_with(is_letter) && line[..start].ends_with(is_letter);
    if is_within_word {
        return None;
    }
    let mut longest = None;
    let mut longest_length = 0;
    for (kind, keywords) in KEYWORDS {
        for (name, key) in keywords {
            let Some(length) = match_keyword(rest, name) else {
                continue;
            };
            let is_split = name.ends_with(is_letter)
                && rest[length..].starts_with(is_letter);
            if !is_split && length > longest_length {
                longest = Some((Part::Keyword(kind, *key), length));
                longest_length = length;
            }
        }
    }
    longest
}

/// Compare the start of a text with a keyword.
///
/// # Arguments
/// * `text` - The text.
/// * `name` - The keyword. A space in it can be left out in the text.
///
/// # Returns
/// Length of the keyword in the text, or nothing if it is another word.
fn match_keyword(text: &str, name: &str) -> Option<usize> {
    let mut words = name.split(' ');
    let mut rest = text.strip_prefix(words.next()?)?;
    for word in words {
        rest = rest[count_spaces(rest)..].strip_prefix(word)?;
    }
    Some(text.len() - rest.len())
}

/// Count the spaces at the start of a text.
///
/// # Arguments
/// * `text` - The text.
///
/// # Returns
/// The number of spaces.
fn count_spaces(text: &str) -> usize {
    text.len() - text.trim_start_matches(' ').len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Split a line and write each keyword as its key in brackets.
    ///
    /// # Arguments
    /// * `line` - The line.
    ///
    /// # Returns
    /// The parts as text.
    fn show_parts(line: &str) -> String {
        split_line(line)
            .iter()
            .map(|placed| match placed.part {
                Part::Keyword(_, key) => format!("[{key}]"),
                Part::Character(character) => character.to_string(),
            })
            .collect()
    }

    /// Verify that all 91 keywords are there and found as a whole.
    #[test]
    fn verify_keyword_list() {
        let mut count = 0;
        for (kind, keywords) in KEYWORDS {
            for (name, key) in keywords {
                let parts = split_line(name);
                assert_eq!(parts.len(), 1, "{name}");
                assert_eq!(parts[0].part, Part::Keyword(kind, *key));
                count += 1;
            }
        }
        assert_eq!(count, 91);
    }

    /// Verify spaces, quotes, remarks and words that contain keywords.
    #[test]
    fn verify_splitting() {
        assert_eq!(
            show_parts("10 PRINT \" TO  a\" ; A"),
            "10[p]\" TO  a\" ; A"
        );
        assert_eq!(show_parts("FOR n=1 TO 5 STEP 2"), "[f]n=1[f]5[d]2");
        assert_eq!(show_parts("LET TOTAL=INT x"), "[l]TOTAL=[r]x");
        assert_eq!(show_parts("GOTO 5: GO  TO 6"), "[g]5:[g]6");
        assert_eq!(show_parts("IF a<=b THEN STOP"), "[u]a[q]b[g][a]");
        assert_eq!(show_parts("REM a TO \"b"), "[e]a TO \"b");
        assert_eq!(show_parts("print £"), "print £");
        assert_eq!(split_line("CLS : RUN")[2].start, 6);
    }
}
