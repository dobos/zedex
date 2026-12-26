//! Ways to show where a text ends.

/// A text form tells how a program can find the end of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextForm {
    /// Only the characters. The program has to know the length.
    Plain,
    /// The characters, then 0.
    Zero,
    /// The length in a byte, then the characters.
    Counted,
    /// The characters, the last one with bit 7 set.
    Marked,
}

impl TextForm {
    /// Find the form that a prefix stands for, as in `z"Hello"`.
    ///
    /// # Arguments
    /// * `letter` - The letter in front of the quotes.
    ///
    /// # Returns
    /// The form, or nothing if the letter is not a prefix.
    pub fn from_prefix(letter: u8) -> Option<Self> {
        match letter.to_ascii_lowercase() {
            b'z' => Some(Self::Zero),
            b'c' => Some(Self::Counted),
            b'm' => Some(Self::Marked),
            _ => None,
        }
    }

    /// Find the form with a certain name.
    ///
    /// # Arguments
    /// * `name` - The name, in upper or lower case.
    ///
    /// # Returns
    /// The form, or nothing if there is none.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "plain" => Some(Self::Plain),
            "zero" => Some(Self::Zero),
            "counted" => Some(Self::Counted),
            "marked" => Some(Self::Marked),
            _ => None,
        }
    }

    /// Build the bytes of a text.
    ///
    /// # Arguments
    /// * `text` - The characters.
    ///
    /// # Returns
    /// The bytes in memory.
    ///
    /// # Errors
    /// Fails if the text does not suit the form.
    pub fn build_text(self, text: &[u8]) -> Result<Vec<u8>, String> {
        let mut bytes = text.to_vec();
        match self {
            Self::Plain => {}
            Self::Zero => {
                if bytes.contains(&0) {
                    return Err("this text would end at the 0 inside".into());
                }
                bytes.push(0);
            }
            Self::Counted => {
                let size = u8::try_from(bytes.len()).map_err(|_| {
                    "the text has more than 255 characters".to_string()
                })?;
                bytes.insert(0, size);
            }
            Self::Marked => {
                if !bytes.is_ascii() {
                    return Err("bit 7 is already set in this text".into());
                }
                let last = bytes.last_mut().ok_or("the text is empty")?;
                *last |= 0x80;
            }
        }
        Ok(bytes)
    }
}
