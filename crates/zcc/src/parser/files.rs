//! Rules for whole files and what only describes something.
//!
//! | Function | Reads |
//! |---|---|
//! | `parse_file` | imports, `use section`, then declarations |
//! | `parse_import` | `import "sprite.zc";` |
//! | `parse_section` | `section rom { start = 0; }` |
//! | `parse_enumeration` | `enum { RED, GREEN = 4 }` |
//! | `parse_alias` | `typedef f5 float;` |
//! | `parse_structure` | `struct Ball { u8 x, y; }` |
//!
//! None of them creates code. An imported file is not opened here: the
//! parser sees one file only, and just notes which others it needs.

use super::Parser;
use crate::lexer::TokenKind;
use crate::messages::Problem;
use crate::tree::{
    Alias, Attribute, DeclarationKind, Field, File, Import, NamedValue,
    Section, Structure, UsedSection,
};
use crate::words::{Keyword, Sign};

impl Parser<'_> {
    /// Parse a file up to its end.
    ///
    /// # Returns
    /// The file.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_file(&mut self) -> Result<File, Problem> {
        let mut imports = Vec::new();
        while self.has_keyword(Keyword::Import) {
            imports.push(self.parse_import()?);
        }
        let has_section = self.has_keyword(Keyword::Use);
        let section =
            has_section.then(|| self.parse_used_section()).transpose()?;
        let mut declarations = Vec::new();
        while self.peek(0).is_some() {
            declarations.push(self.parse_declaration()?);
        }
        Ok(File {
            imports,
            section,
            declarations,
        })
    }

    /// Parse one import with its `;`.
    ///
    /// # Returns
    /// The import.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_import(&mut self) -> Result<Import, Problem> {
        self.position += 1;
        let place = self.find_place();
        let (path, is_library) = match self.peek(0) {
            Some(TokenKind::Text(path)) => (path.clone(), false),
            Some(TokenKind::LibraryPath(path)) => (path.clone(), true),
            _ => {
                let expected = "a path such as \"sprite.zc\" or <sprite.zc>";
                return Err(self.report_unexpected(expected));
            }
        };
        self.position += 1;
        self.take_required_sign(Sign::Semicolon)?;
        Ok(Import {
            path,
            is_library,
            place,
        })
    }

    /// Parse `use section` with its `;`.
    ///
    /// # Returns
    /// The section of the whole file.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_used_section(&mut self) -> Result<UsedSection, Problem> {
        self.position += 1;
        if !self.take_keyword(Keyword::Section) {
            return Err(self.report_unexpected("section"));
        }
        let place = self.find_place();
        let name = self.take_required_name()?;
        self.take_required_sign(Sign::Semicolon)?;
        Ok(UsedSection { name, place })
    }

    /// Parse a declaration that begins with a keyword of its own.
    ///
    /// # Arguments
    /// * `attributes` - What was read in front. Only a struct can have some.
    ///
    /// # Returns
    /// The declaration, or nothing if it is a function or variable.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_description(
        &mut self,
        attributes: &[Attribute],
    ) -> Result<Option<DeclarationKind>, Problem> {
        let Some(TokenKind::Keyword(word)) = self.peek(0) else {
            return Ok(None);
        };
        match word {
            Keyword::Struct => {}
            Keyword::Section | Keyword::Enum | Keyword::Typedef => {
                if !attributes.is_empty() {
                    let text = format!("{word} cannot have attributes");
                    return Err(self.report_text(&text));
                }
            }
            Keyword::Import => {
                let text = "every import has to stand at the top of the file";
                return Err(self.report_text(text));
            }
            Keyword::Use => {
                let text = "use section is only possible once, between the \
                            imports and the first declaration";
                return Err(self.report_text(text));
            }
            _ => return Ok(None),
        }
        self.position += 1;
        let kind = match word {
            Keyword::Section => DeclarationKind::Section(self.parse_section()?),
            Keyword::Enum => {
                DeclarationKind::Enumeration(self.parse_enumeration()?)
            }
            Keyword::Typedef => DeclarationKind::Alias(self.parse_alias()?),
            _ => {
                let mut structure = self.parse_structure()?;
                structure.attributes = attributes.to_vec();
                DeclarationKind::Structure(structure)
            }
        };
        if *word != Keyword::Typedef && self.has_sign(0, Sign::Semicolon) {
            let text = format!("{word} ends with its }}, without a ;");
            return Err(self.report_text(&text));
        }
        Ok(Some(kind))
    }

    /// Parse what stands behind `section`.
    ///
    /// # Returns
    /// The section.
    ///
    /// # Errors
    /// Fails at the first mistake. Which entries exist is not checked here.
    fn parse_section(&mut self) -> Result<Section, Problem> {
        let place = self.find_place();
        let name = self.take_required_name()?;
        self.take_required_sign(Sign::OpenBrace)?;
        let mut entries = Vec::new();
        while !self.take_sign(Sign::CloseBrace) {
            let place = self.find_place();
            let name = if self.take_keyword(Keyword::Default) {
                Keyword::Default.to_string()
            } else {
                self.take_required_name()?
            };
            let has_value = self.take_sign(Sign::Assign);
            let value =
                has_value.then(|| self.parse_expression()).transpose()?;
            self.take_required_sign(Sign::Semicolon)?;
            entries.push(NamedValue { name, value, place });
        }
        Ok(Section {
            name,
            entries,
            place,
        })
    }

    /// Parse what stands behind `enum`.
    ///
    /// # Returns
    /// The constants. There is at least one.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_enumeration(&mut self) -> Result<Vec<NamedValue>, Problem> {
        if let Some(TokenKind::Name(name)) = self.peek(0) {
            let text = format!(
                "enum has no name, it is only a list of constants; remove \
                 {name}"
            );
            return Err(self.report_text(&text));
        }
        self.take_required_sign(Sign::OpenBrace)?;
        let mut values = Vec::new();
        loop {
            let place = self.find_place();
            let name = self.take_required_name()?;
            let has_value = self.take_sign(Sign::Assign);
            let value =
                has_value.then(|| self.parse_expression()).transpose()?;
            values.push(NamedValue { name, value, place });
            // The last one can have a comma behind it, too.
            let has_comma = self.take_sign(Sign::Comma);
            if self.take_sign(Sign::CloseBrace) {
                return Ok(values);
            }
            if !has_comma {
                return Err(self.report_unexpected(", or }"));
            }
        }
    }

    /// Parse what stands behind `typedef`, with its `;`.
    ///
    /// # Returns
    /// The new name for a type.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_alias(&mut self) -> Result<Alias, Problem> {
        let wanted = self.parse_type()?;
        let place = self.find_place();
        let name = self.take_new_name()?;
        self.take_required_sign(Sign::Semicolon)?;
        Ok(Alias {
            wanted,
            name,
            place,
        })
    }

    /// Parse what stands behind `struct`.
    ///
    /// # Returns
    /// The struct, without attributes.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_structure(&mut self) -> Result<Structure, Problem> {
        let place = self.find_place();
        let name = self.take_required_name()?;
        if let Some(TokenKind::Name(_)) = self.peek(0) {
            let text = format!(
                "struct is only needed to declare {name}; to use it, write \
                 {name} alone"
            );
            return Err(self.report_text(&text));
        }
        self.take_required_sign(Sign::OpenBrace)?;
        let mut fields = Vec::new();
        while !self.take_sign(Sign::CloseBrace) {
            let wanted = self.parse_type()?;
            loop {
                let place = self.find_place();
                let name = self.take_new_name()?;
                fields.push(Field {
                    wanted: wanted.clone(),
                    name,
                    place,
                });
                if !self.take_sign(Sign::Comma) {
                    break;
                }
            }
            self.take_required_sign(Sign::Semicolon)?;
        }
        Ok(Structure {
            attributes: vec![],
            name,
            fields,
            place,
        })
    }
}
