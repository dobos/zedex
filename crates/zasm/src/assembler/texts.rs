//! Texts of instructions such as `LD HL,"Hello"`.

use std::path::PathBuf;
use std::rc::Rc;

use super::{Assembler, Content, PlacedLine};
use crate::expression::Expression;
use crate::messages::{MessageKind, Problem};
use crate::part::Part;
use crate::program::MacroUse;

/// A stored text is a text with the line that uses it first.
struct StoredText {
    /// The text as it is in memory.
    bytes: Vec<u8>,
    /// Index of the section with this line.
    section: usize,
    path: PathBuf,
    number: usize,
    macro_use: Option<Rc<MacroUse>>,
}

/// A text pool holds each text once, in the order of their first use.
#[derive(Default)]
pub struct TextPool {
    texts: Vec<StoredText>,
    /// Section and line of the statement `strings`.
    place: Option<(usize, usize)>,
}

impl TextPool {
    /// Check whether the program has the statement `strings`.
    ///
    /// # Returns
    /// True if it has.
    pub fn has_place(&self) -> bool {
        self.place.is_some()
    }

    /// Get all texts.
    ///
    /// # Returns
    /// The texts as they are in memory.
    pub fn list_texts(&self) -> Vec<Vec<u8>> {
        self.texts.iter().map(|text| text.bytes.clone()).collect()
    }

    /// Find the section in which a text is stored.
    ///
    /// # Arguments
    /// * `bytes` - The text as it is in memory.
    ///
    /// # Returns
    /// Index of the section, or nothing if there is no such text.
    pub fn find_section(&self, bytes: &[u8]) -> Option<usize> {
        let text = self.texts.iter().find(|text| text.bytes == bytes)?;
        Some(self.place.map_or(text.section, |(section, _)| section))
    }
}

impl Assembler<'_> {
    /// Collect the texts of instructions, and give them their final form.
    ///
    /// # Arguments
    /// * `placed` - The line.
    /// * `parts` - Parts of its instructions.
    ///
    /// # Errors
    /// Fails if a text does not suit its form.
    pub(super) fn collect_texts<'p>(
        &mut self,
        placed: &PlacedLine,
        parts: impl Iterator<Item = &'p mut Part>,
    ) -> Result<(), Problem> {
        for part in parts {
            let Part::Value(_, Expression::Text(form, text)) = part else {
                continue;
            };
            let bytes = form.unwrap_or(self.default_form).build_text(text)?;
            text.clone_from(&bytes);
            if self.texts.texts.iter().all(|other| other.bytes != bytes) {
                self.texts.texts.push(StoredText {
                    bytes,
                    section: placed.section,
                    path: placed.path.clone(),
                    number: placed.number,
                    macro_use: placed.macro_use.clone(),
                });
            }
        }
        Ok(())
    }

    /// Place all texts here, for the statement `strings`.
    ///
    /// # Arguments
    /// * `line` - The line of the statement.
    ///
    /// # Returns
    /// The content of the line.
    ///
    /// # Errors
    /// Fails if there is already such a statement.
    ///
    /// # Details
    /// Texts can also be used behind this line. They are known from the
    /// previous attempt, see `choices`.
    pub(super) fn place_texts(
        &mut self,
        line: usize,
    ) -> Result<Content, Problem> {
        if let Some((_, other)) = self.texts.place {
            return Err(MessageKind::RepeatedStrings
                .describe(format!("strings is already used in line {other}")));
        }
        self.texts.place = Some((self.section, line));
        let mut bytes = Vec::new();
        for text in &self.choices.texts {
            let address = self.get_address().saturating_add(bytes.len() as i32);
            self.names.set_text_address(text.clone(), address);
            bytes.extend_from_slice(text);
        }
        Ok(Content::Binary(bytes))
    }

    /// Place all texts at the ends of the sections that use them first, if
    /// there is no statement `strings`. With `place`, each goes to a gap.
    pub(super) fn place_remaining_texts(&mut self) {
        if self.texts.has_place() {
            return;
        }
        for text in std::mem::take(&mut self.texts.texts) {
            let address = self.sections[text.section].address;
            let mut line = PlacedLine {
                path: text.path.clone(),
                number: text.number,
                text: b"; a text of this line".to_vec(),
                section: text.section,
                piece: None,
                address,
                scope: String::new(),
                has_label: false,
                content: Content::Binary(text.bytes.clone()),
                macro_use: text.macro_use.clone(),
                is_inserted: true,
                origin: None,
            };
            if !self.place_as_piece(&mut line) {
                let section = &mut self.sections[text.section];
                section.advance(text.bytes.len(), &text.path, text.number);
            }
            let address = line.address;
            self.names.set_text_address(text.bytes.clone(), address);
            self.lines.push(line);
            self.texts.texts.push(text);
        }
    }
}
