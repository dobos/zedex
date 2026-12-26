//! Keys of a modern keyboard, as input for any kind of machine.

/// A key is what the user presses on a modern keyboard.
///
/// Each machine translates it to one or more keys of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// The key, or keys, that enter a character. A space is one, too.
    Character(char),
    /// Enter or Return.
    Enter,
    /// Shift.
    Shift,
    /// Control.
    Control,
    /// Backspace.
    Backspace,
    /// Tabulator.
    Tab,
    /// Escape.
    Escape,
    /// Cursor left.
    Left,
    /// Cursor right.
    Right,
    /// Cursor up.
    Up,
    /// Cursor down.
    Down,
    /// One of the keys F1 to F12.
    Function(u8),
}

/// A key event is something that the user does with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEvent {
    /// The key goes down.
    Press(Key),
    /// The key goes up.
    Release(Key),
}

/// Names of the keys that do not enter a visible character.
const KEY_NAMES: [(&str, Key); 11] = [
    ("space", Key::Character(' ')),
    ("enter", Key::Enter),
    ("shift", Key::Shift),
    ("control", Key::Control),
    ("backspace", Key::Backspace),
    ("tab", Key::Tab),
    ("escape", Key::Escape),
    ("left", Key::Left),
    ("right", Key::Right),
    ("up", Key::Up),
    ("down", Key::Down),
];

impl Key {
    /// List the names of all keys that have more than one character.
    ///
    /// # Returns
    /// The names. A machine may not have all of these keys.
    pub fn list_names() -> Vec<String> {
        let names = KEY_NAMES.iter().map(|(name, _)| (*name).to_string());
        names
            .chain((1..=12).map(|number| format!("f{number}")))
            .collect()
    }

    /// Find a key by its name.
    ///
    /// # Arguments
    /// * `name` - A single character, or a name such as `enter` or `f1`.
    ///
    /// # Returns
    /// The key, or nothing if there is none with this name.
    pub fn from_name(name: &str) -> Option<Self> {
        let mut characters = name.chars();
        if let (Some(character), None) = (characters.next(), characters.next())
        {
            return Some(Self::Character(character));
        }
        if let Some(number) = name.strip_prefix(['f', 'F'])
            && let Ok(number @ 1..=12) = number.parse()
        {
            return Some(Self::Function(number));
        }
        KEY_NAMES
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, key)| *key)
    }
}

#[cfg(test)]
mod tests {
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
}
