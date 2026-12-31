//! Tests of the module `key_player`.

use super::*;
use crate::device::{Device, MemoryRange};

/// A test keyboard shows its keys in memory: 1 for `a`, 2 for
/// Enter, 4 for Tab. The character `[` needs Tab and then `a`.
#[derive(Default)]
struct TestKeyboard {
    keys: u8,
}

/// Get the bit of a key.
///
/// # Arguments
/// * `key` - The key.
///
/// # Returns
/// The bit, or 0 if the keyboard lacks the key.
fn get_bit(key: Key) -> u8 {
    match key {
        Key::Character('a') => 1,
        Key::Enter => 2,
        Key::Tab => 4,
        _ => 0,
    }
}

impl Device for TestKeyboard {
    fn get_name(&self) -> &str {
        "keyboard"
    }

    fn has_key(&self, key: Key) -> bool {
        get_bit(key) != 0
    }

    fn translate_character(&self, character: char) -> Vec<Vec<Key>> {
        match character {
            '[' => vec![vec![Key::Tab], vec![Key::Character('a')]],
            _ => Vec::new(),
        }
    }

    fn press_key(&mut self, key: Key) {
        self.keys |= get_bit(key);
    }

    fn release_key(&mut self, key: Key) {
        self.keys &= !get_bit(key);
    }

    fn peek_memory(&self, _address: u16) -> u8 {
        self.keys
    }

    fn list_memory_ranges(&self) -> Vec<MemoryRange> {
        vec![MemoryRange {
            first: 0,
            last: 0xFF,
            is_readable: true,
            is_writable: false,
            is_contended: false,
        }]
    }
}

/// Play events and record the keys after each frame.
///
/// # Arguments
/// * `events` - The events, all present from the start.
///
/// # Returns
/// The keys pressed in each of 8 frames.
fn play_events(events: Vec<KeyEvent>) -> Vec<u8> {
    let mut machine = Machine::new(1000);
    machine.add_device(TestKeyboard::default());
    let mut player = KeyPlayer::default();
    player.add_events(events);
    (0..8)
        .map(|_| {
            player.play_frame(&mut machine);
            machine.peek_memory(0)
        })
        .collect()
}

/// Verify that a short press lasts, and the order of keys.
#[test]
fn verify_short_press() {
    let letter = Key::Character('a');
    let frames = play_events(vec![
        KeyEvent::Press(letter),
        KeyEvent::Release(letter),
        KeyEvent::Press(Key::Enter),
        KeyEvent::Press(letter),
        KeyEvent::Release(Key::Enter),
    ]);
    assert_eq!(frames, [1, 1, 3, 3, 1, 1, 1, 1]);
}

/// Verify a character with two strokes and one that is unknown.
#[test]
fn verify_strokes() {
    let frames = play_events(vec![
        KeyEvent::Press(Key::Character('?')),
        KeyEvent::Press(Key::Character('[')),
        KeyEvent::Release(Key::Character('[')),
    ]);
    assert_eq!(frames, [4, 4, 1, 1, 0, 0, 0, 0]);
}

/// Verify that a paused machine gets only the keys that are held.
#[test]
fn verify_paused_machine() {
    let mut machine = Machine::new(1000);
    machine.add_device(TestKeyboard::default());
    let mut player = KeyPlayer::default();
    player.add_events(vec![
        KeyEvent::Press(Key::Enter),
        KeyEvent::Release(Key::Enter),
        KeyEvent::Press(Key::Tab),
    ]);
    player.play_all(&mut machine);
    assert_eq!(machine.peek_memory(0), 4);
}
