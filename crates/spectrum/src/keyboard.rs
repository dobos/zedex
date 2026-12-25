//! The keyboard of the 48K Spectrum with its 40 keys.

use emulator::keyboard::Key;

/// A Spectrum key is one of the 40 real keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpectrumKey {
    CapsShift,
    SymbolShift,
    Enter,
    /// A letter in lower case, a digit or a space.
    Character(char),
}

/// Characters of the keys in each half-row, from the outer edge inwards.
///
/// `_` stands for ENTER and the two shift keys. Half-row 0 is selected by
/// address line 8, half-row 7 by address line 15.
const HALF_ROWS: [&str; 8] = [
    "_zxcv", "asdfg", "qwert", "12345", "09876", "poiuy", "_lkjh", " _mnb",
];

/// Characters entered with SYMBOL SHIFT, each followed by its key.
const SYMBOLS: [&str; 25] = [
    "!1", "@2", "#3", "$4", "%5", "&6", "'7", "(8", ")9", "_0", "<r", ">t",
    ";o", "\"p", "-j", "+k", "=l", ":z", "£x", "?c", "/v", "*b", ",n", ".m",
    "^h",
];

/// Characters entered with SYMBOL SHIFT in extended mode, each followed by
/// its key.
const EXTENDED_SYMBOLS: [&str; 8] =
    ["[y", "]u", "~a", "|s", "\\d", "{f", "}g", "©p"];

/// A keyboard knows which keys are pressed.
#[derive(Default)]
pub struct Keyboard {
    /// Modern keys that the user holds.
    pressed: Vec<Key>,
    /// The same as Spectrum keys: a 1 bit for each, by half-row.
    matrix: [u8; 8],
}

impl Keyboard {
    /// Press a key and hold it.
    ///
    /// # Arguments
    /// * `key` - The key. Unknown keys have no effect.
    pub fn press_key(&mut self, key: Key) {
        if !self.pressed.contains(&key) {
            self.pressed.push(key);
        }
        self.update_matrix();
    }

    /// Release a key.
    ///
    /// # Arguments
    /// * `key` - The key.
    pub fn release_key(&mut self, key: Key) {
        self.pressed.retain(|pressed| *pressed != key);
        self.update_matrix();
    }

    /// Release all keys.
    pub fn release_all_keys(&mut self) {
        self.pressed.clear();
        self.update_matrix();
    }

    /// Read the keys as the ULA sees them.
    ///
    /// # Arguments
    /// * `selection` - Upper half of the port address. Each 0 bit selects a
    ///   half-row.
    ///
    /// # Returns
    /// Bits 0 to 4, 0 for each key pressed in any selected half-row.
    pub fn read_half_rows(&self, selection: u8) -> u8 {
        let mut pressed = 0;
        for (index, keys) in self.matrix.iter().enumerate() {
            if selection & (1 << index) == 0 {
                pressed |= keys;
            }
        }
        !pressed & 0x1F
    }

    /// Compute the matrix again.
    ///
    /// # Details
    /// Two modern keys can use the same shift key, so it must stay pressed
    /// until both are released.
    fn update_matrix(&mut self) {
        self.matrix = [0; 8];
        for key in self.pressed.iter().flat_map(|key| translate_key(*key)) {
            let (half_row, bit) = find_position(key);
            self.matrix[half_row] |= 1 << bit;
        }
    }
}

/// Check whether a modern key has a meaning on the Spectrum.
///
/// # Arguments
/// * `key` - The key.
///
/// # Returns
/// True if the Spectrum has a key, or several, with the same meaning.
pub fn has_equivalent(key: Key) -> bool {
    !translate_key(key).is_empty()
}

/// Translate a character into the keys that enter it.
///
/// # Arguments
/// * `character` - The character.
///
/// # Returns
/// The keys of each stroke. Empty if the character cannot be entered.
pub fn list_strokes(character: char) -> Vec<Vec<Key>> {
    let key = Key::Character(character);
    if has_equivalent(key) {
        return vec![vec![key]];
    }
    match find_symbol_key(&EXTENDED_SYMBOLS, character) {
        Some(key) => {
            vec![vec![Key::Tab], vec![Key::Control, Key::Character(key)]]
        }
        None => Vec::new(),
    }
}

/// Find the key of a symbol.
///
/// # Arguments
/// * `symbols` - Symbols, each followed by its key.
/// * `character` - The symbol.
///
/// # Returns
/// The key, or nothing if the symbol is not in the list.
fn find_symbol_key(symbols: &[&str], character: char) -> Option<char> {
    symbols
        .iter()
        .find_map(|symbol| symbol.strip_prefix(character))
        .and_then(|rest| rest.chars().next())
}

/// Translate a modern key to the Spectrum keys with the same meaning.
///
/// # Arguments
/// * `key` - The key.
///
/// # Returns
/// The keys to hold together. Empty if there is no equivalent.
fn translate_key(key: Key) -> Vec<SpectrumKey> {
    use SpectrumKey::{CapsShift, Character, SymbolShift};
    match key {
        Key::Character(character) => translate_character(character),
        Key::Enter => vec![SpectrumKey::Enter],
        Key::Shift => vec![CapsShift],
        Key::Control => vec![SymbolShift],
        Key::Backspace => vec![CapsShift, Character('0')],
        // Extended mode.
        Key::Tab => vec![CapsShift, SymbolShift],
        // BREAK.
        Key::Escape => vec![CapsShift, Character(' ')],
        Key::Left => vec![CapsShift, Character('5')],
        Key::Down => vec![CapsShift, Character('6')],
        Key::Up => vec![CapsShift, Character('7')],
        Key::Right => vec![CapsShift, Character('8')],
        // EDIT, CAPS LOCK, TRUE VIDEO, INV. VIDEO and GRAPHICS.
        Key::Function(number @ (1..=4 | 9)) => {
            vec![CapsShift, Character(char::from(b'0' + number))]
        }
        Key::Function(_) => Vec::new(),
    }
}

/// Find the keys that enter a character.
///
/// # Arguments
/// * `character` - The character.
///
/// # Returns
/// The keys to hold together. Empty if the character cannot be entered.
fn translate_character(character: char) -> Vec<SpectrumKey> {
    use SpectrumKey::{CapsShift, Character, SymbolShift};
    match character {
        'a'..='z' | '0'..='9' | ' ' => vec![Character(character)],
        'A'..='Z' => {
            vec![CapsShift, Character(character.to_ascii_lowercase())]
        }
        _ => find_symbol_key(&SYMBOLS, character)
            .map(|key| vec![SymbolShift, Character(key)])
            .unwrap_or_default(),
    }
}

/// Find where a key is connected.
///
/// # Arguments
/// * `key` - The key.
///
/// # Returns
/// Half-row and bit.
fn find_position(key: SpectrumKey) -> (usize, usize) {
    match key {
        SpectrumKey::CapsShift => (0, 0),
        SpectrumKey::Enter => (6, 0),
        SpectrumKey::SymbolShift => (7, 1),
        SpectrumKey::Character(character) => HALF_ROWS
            .iter()
            .enumerate()
            .find_map(|(half_row, keys)| {
                keys.find(character).map(|bit| (half_row, bit))
            })
            .expect("every letter and digit has a key"),
    }
}

#[cfg(test)]
mod tests {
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
}
