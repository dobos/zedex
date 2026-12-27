//! Tests of the keywords and signs.

use super::*;

/// Verify that each keyword is found and written in the same way.
#[test]
fn verify_keywords() {
    for (text, keyword) in KEYWORDS {
        assert_eq!(Keyword::from_word(text), Some(keyword));
        assert_eq!(keyword.to_string(), text);
    }
    assert_eq!(Keyword::from_word("If"), None);
    assert_eq!(Keyword::from_word("iffy"), None);
}

/// Verify that no sign hides a longer one behind it in the list.
#[test]
fn verify_signs() {
    for (text, sign) in SIGNS {
        let found = Sign::from_start(text.as_bytes());
        assert_eq!(found, Some((sign, text.len())), "{text}");
        assert_eq!(sign.to_string(), text);
    }
    assert_eq!(Sign::from_start(b"@"), None);
    assert_eq!(Sign::from_start(b""), None);
}
