//! Passing keys from a live display to the machine.

use std::collections::VecDeque;

use emulator::keyboard::{Key, KeyEvent};
use emulator::machine::Machine;

/// Frames for which a key stays pressed at least, so that no program misses
/// it. Over a network, press and release can arrive at the same time.
const SHORTEST_HOLD: u64 = 2;

/// A key player presses and releases keys at the right frames.
#[derive(Default)]
pub struct KeyPlayer {
    /// Events that are still to come.
    waiting: VecDeque<KeyEvent>,
    /// Keys held by this player and the frame in which each was pressed.
    held: Vec<(Key, u64)>,
    /// Frames since the start.
    frame: u64,
}

impl KeyPlayer {
    /// Add events behind those that are still waiting.
    ///
    /// # Arguments
    /// * `events` - The events in order.
    pub fn add_events(&mut self, events: Vec<KeyEvent>) {
        self.waiting.extend(events);
    }

    /// Carry out the events that are due in the next frame.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    pub fn play_frame(&mut self, machine: &mut Machine) {
        self.frame += 1;
        while let Some(event) = self.waiting.pop_front() {
            match event {
                KeyEvent::Press(key) if !machine.has_key(key) => {
                    self.insert_strokes(machine, key);
                }
                KeyEvent::Press(key) => {
                    machine.press_key(key);
                    self.held.push((key, self.frame));
                }
                KeyEvent::Release(key) => {
                    let is_early = self.held.iter().any(|(held, start)| {
                        *held == key && self.frame < start + SHORTEST_HOLD
                    });
                    if is_early {
                        self.waiting.push_front(event);
                        return;
                    }
                    machine.release_key(key);
                    self.held.retain(|(held, _)| *held != key);
                }
            }
        }
    }

    /// Carry out all events at once, for a paused machine.
    ///
    /// # Arguments
    /// * `machine` - The machine.
    ///
    /// # Details
    /// Keys that are held now count. Those released again are forgotten.
    pub fn play_all(&mut self, machine: &mut Machine) {
        for event in self.waiting.drain(..) {
            match event {
                KeyEvent::Press(key) => {
                    machine.press_key(key);
                    self.held.push((key, self.frame));
                }
                KeyEvent::Release(key) => {
                    machine.release_key(key);
                    self.held.retain(|(held, _)| *held != key);
                }
            }
        }
    }

    /// Insert the strokes of a character that needs more than one.
    ///
    /// # Arguments
    /// * `machine` - Machine whose keyboard is used.
    /// * `key` - The key. Nothing happens if it has no character or the
    ///   machine cannot enter it.
    fn insert_strokes(&mut self, machine: &Machine, key: Key) {
        let Key::Character(character) = key else {
            return;
        };
        let strokes = machine.translate_character(character);
        for keys in strokes.iter().rev() {
            for key in keys {
                self.waiting.push_front(KeyEvent::Release(*key));
            }
            for key in keys.iter().rev() {
                self.waiting.push_front(KeyEvent::Press(*key));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use emulator::device::{Device, MemoryRange};

    use super::*;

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
}
