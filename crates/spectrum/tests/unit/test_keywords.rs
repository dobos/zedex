//! Tests of the module `keywords`.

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
    assert_eq!(show_parts("10 PRINT \" TO  a\" ; A"), "10[p]\" TO  a\" ; A");
    assert_eq!(show_parts("FOR n=1 TO 5 STEP 2"), "[f]n=1[f]5[d]2");
    assert_eq!(show_parts("LET TOTAL=INT x"), "[l]TOTAL=[r]x");
    assert_eq!(show_parts("GOTO 5: GO  TO 6"), "[g]5:[g]6");
    assert_eq!(show_parts("IF a<=b THEN STOP"), "[u]a[q]b[g][a]");
    assert_eq!(show_parts("REM a TO \"b"), "[e]a TO \"b");
    assert_eq!(show_parts("print £"), "print £");
    assert_eq!(split_line("CLS : RUN")[2].start, 6);
}
