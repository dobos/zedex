//! Translating the key events of a browser.

use emulator::keyboard::{Key, KeyEvent};

/// Names that browsers give to keys without a character.
const BROWSER_NAMES: [(&str, Key); 11] = [
    ("Enter", Key::Enter),
    ("Shift", Key::Shift),
    ("Control", Key::Control),
    // Browsers keep some combinations with Control for themselves.
    ("Alt", Key::Control),
    ("Backspace", Key::Backspace),
    ("Tab", Key::Tab),
    ("Escape", Key::Escape),
    ("ArrowLeft", Key::Left),
    ("ArrowRight", Key::Right),
    ("ArrowUp", Key::Up),
    ("ArrowDown", Key::Down),
];

/// A held key is down in the browser.
struct HeldKey {
    /// Name of its place on the keyboard. Unlike its meaning, this is the
    /// same when it is released.
    place: String,
    key: Key,
    /// True if the character already includes the effect of Shift.
    is_text: bool,
}

/// The browser keys know what is held in the browser and for the machine.
#[derive(Default)]
pub struct BrowserKeys {
    held: Vec<HeldKey>,
    /// Keys that the machine has been told to hold.
    pressed: Vec<Key>,
}

impl BrowserKeys {
    /// Translate one event.
    ///
    /// # Arguments
    /// * `line` - Fields separated by tabulators: `down`, place, name of the
    ///   key, and `text` or `shortcut`; or `up` and place; or `clear`.
    ///
    /// # Returns
    /// Events for the machine. Empty if nothing changes for it or the event
    /// is unknown.
    pub fn translate_event(&mut self, line: &str) -> Vec<KeyEvent> {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[..] {
            ["down", place, name, kind] => {
                self.held.retain(|held| held.place != place);
                if let Some(held) = build_held_key(place, name, kind == "text")
                {
                    self.held.push(held);
                }
            }
            ["up", place] => self.held.retain(|held| held.place != place),
            ["clear"] => self.held.clear(),
            _ => {}
        }
        self.list_changes()
    }

    /// Compare what the machine should hold with what it holds.
    ///
    /// # Returns
    /// The events that lead from one to the other, releases first.
    ///
    /// # Details
    /// While a text character is held, Shift and Control are not passed on.
    /// The machine may need other shift keys for this character.
    fn list_changes(&mut self) -> Vec<KeyEvent> {
        let has_text = self.held.iter().any(|held| held.is_text);
        let is_hidden =
            |key| has_text && matches!(key, Key::Shift | Key::Control);
        let mut wanted: Vec<Key> = Vec::new();
        for held in &self.held {
            if !is_hidden(held.key) && !wanted.contains(&held.key) {
                wanted.push(held.key);
            }
        }
        let released = self.pressed.iter().filter(|key| !wanted.contains(key));
        let pressed = wanted.iter().filter(|key| !self.pressed.contains(key));
        let events = released
            .map(|key| KeyEvent::Release(*key))
            .chain(pressed.map(|key| KeyEvent::Press(*key)))
            .collect();
        self.pressed = wanted;
        events
    }
}

/// Find out what a key of the browser means.
///
/// # Arguments
/// * `place` - Name of its place on the keyboard.
/// * `name` - Name of the key, which is its character if it has one.
/// * `is_text` - False if Control or Alt is held with it.
///
/// # Returns
/// The key, or nothing if it has no meaning for a machine.
fn build_held_key(place: &str, name: &str, is_text: bool) -> Option<HeldKey> {
    let mut characters = name.chars();
    let (key, is_text) = match (characters.next(), characters.next()) {
        (Some(character), None) if is_text => (Key::Character(character), true),
        // As a shortcut, the key counts and not the case of its letter.
        (Some(character), None) => {
            (Key::Character(character.to_ascii_lowercase()), false)
        }
        _ => {
            let known = BROWSER_NAMES.iter().find(|(known, _)| *known == name);
            let key = match known {
                Some((_, key)) => *key,
                None => find_function_key(name)?,
            };
            (key, false)
        }
    };
    Some(HeldKey {
        place: place.to_string(),
        key,
        is_text,
    })
}

/// Find a function key by its name.
///
/// # Arguments
/// * `name` - The name, such as `F1`.
///
/// # Returns
/// The key, or nothing if it is not a function key.
fn find_function_key(name: &str) -> Option<Key> {
    let key = Key::from_name(name)?;
    matches!(key, Key::Function(_)).then_some(key)
}

#[cfg(test)]
mod tests {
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
}
