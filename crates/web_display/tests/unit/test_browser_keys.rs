//! Tests of the module `browser_keys`.

use super::*;
use KeyEvent::{Press, Release};

/// Translate several events.
///
/// # Arguments
/// * `lines` - The events.
///
/// # Returns
/// All events for the machine.
fn translate_all(lines: &[&str]) -> Vec<KeyEvent> {
    let mut keys = BrowserKeys::default();
    lines
        .iter()
        .flat_map(|line| keys.translate_event(line))
        .collect()
}

/// Verify that Shift is hidden while it belongs to a character.
#[test]
fn verify_shifted_character() {
    let events = translate_all(&[
        "down\tShiftLeft\tShift\ttext",
        "down\tSemicolon\t:\ttext",
        "up\tSemicolon",
        "up\tShiftLeft",
    ]);
    let colon = Key::Character(':');
    let expected = [
        Press(Key::Shift),
        Release(Key::Shift),
        Press(colon),
        Release(colon),
        Press(Key::Shift),
        Release(Key::Shift),
    ];
    assert_eq!(events, expected);
}

/// Verify a character whose Shift is released first.
#[test]
fn verify_release_order() {
    let events = translate_all(&[
        "down\tShiftLeft\tShift\ttext",
        "down\tKeyA\tA\ttext",
        "up\tShiftLeft",
        "up\tKeyA",
    ]);
    let letter = Key::Character('A');
    assert_eq!(events[2..], [Press(letter), Release(letter)]);
}

/// Verify that Control is passed on together with a key.
#[test]
fn verify_shortcuts() {
    let events = translate_all(&[
        "down\tAltLeft\tAlt\tshortcut",
        "down\tKeyG\tG\tshortcut",
        "clear",
    ]);
    let letter = Key::Character('g');
    let expected = [
        Press(Key::Control),
        Press(letter),
        Release(Key::Control),
        Release(letter),
    ];
    assert_eq!(events, expected);
}

/// Verify named, repeated and unknown keys.
#[test]
fn verify_other_keys() {
    let events = translate_all(&[
        "down\tF1\tF1\ttext",
        "down\tF1\tF1\ttext",
        "up\tF1",
        "down\tSpace\t \ttext",
        "down\tCapsLock\tCapsLock\ttext",
        "down\tQuote\tDead\ttext",
        "up\tKeyQ",
        "nonsense",
        "",
    ]);
    let function = Key::Function(1);
    let expected = [
        Press(function),
        Release(function),
        Press(Key::Character(' ')),
    ];
    assert_eq!(events, expected);
}
