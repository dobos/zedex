//! Tests of the module `keyboard`.

use super::*;

/// Verify names of one and of several characters.
#[test]
fn verify_key_names() {
    assert_eq!(Key::from_name("a"), Some(Key::Character('a')));
    assert_eq!(Key::from_name("£"), Some(Key::Character('£')));
    assert_eq!(Key::from_name("Enter"), Some(Key::Enter));
    assert_eq!(Key::from_name("space"), Some(Key::Character(' ')));
    assert_eq!(Key::from_name("f12"), Some(Key::Function(12)));
    assert_eq!(Key::from_name("f"), Some(Key::Character('f')));
    assert_eq!(Key::from_name("f13"), None);
    assert_eq!(Key::from_name("ab"), None);
    assert_eq!(Key::from_name(""), None);
}
