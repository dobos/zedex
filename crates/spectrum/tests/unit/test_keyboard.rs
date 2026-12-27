//! Tests of the module `keyboard`.

use super::*;

/// Verify half-rows, shift keys and shared use of a shift key.
#[test]
fn verify_matrix() {
    let mut keyboard = Keyboard::default();
    assert_eq!(keyboard.read_half_rows(0x00), 0x1F);
    keyboard.press_key(Key::Character('b'));
    assert_eq!(keyboard.read_half_rows(0x7F), 0x0F);
    assert_eq!(keyboard.read_half_rows(0xFE), 0x1F);
    assert_eq!(keyboard.read_half_rows(0x00), 0x0F);
    keyboard.release_all_keys();

    keyboard.press_key(Key::Shift);
    keyboard.press_key(Key::Backspace);
    keyboard.release_key(Key::Shift);
    assert_eq!(keyboard.read_half_rows(0xFE), 0x1E, "CAPS SHIFT held");
    assert_eq!(keyboard.read_half_rows(0xEF), 0x1E, "0 held");
    keyboard.release_key(Key::Backspace);
    assert_eq!(keyboard.read_half_rows(0x00), 0x1F);
}

/// Verify that keys which the Spectrum lacks are reported.
#[test]
fn verify_unknown_keys() {
    assert!(has_equivalent(Key::Character('£')));
    assert!(!has_equivalent(Key::Character('ä')));
    assert!(has_equivalent(Key::Function(9)));
    assert!(!has_equivalent(Key::Function(5)));
}
