//! Rules for whole files and what only describes something.
//!
//! | Function | Reads |
//! |---|---|
//! | `parse_file` | imports, `use section`, then declarations |
//! | `parse_import` | `import "sprite.zc";` |
//! | `parse_section` | `section ROM { start = 0; }` |
//! | `parse_enumeration` | `enum { RED, GREEN = 4 }` |
//! | `parse_alias` | `typedef f5 float;` |
//! | `parse_structure` | `struct ball { u8 x, y; }` |
//! | `parse_function_type` | `function void key_callback(u8 key);` |
//!
//! None of them creates code. An imported file is not opened here: the
//! parser sees one file only, and just notes which others it needs.

use super::Parser;
use crate::lexer::TokenKind;
use crate::messages::Problem;
use crate::tree::{
    Alias, Attribute, DeclarationKind, Field, File, Function, Import,
    NamedValue, Section, Structure, UsedSection,
};
use crate::words::{Keyword, Sign};

impl Parser<'_> {
    /// Parse a file up to its end.
    ///
    /// # Returns
    /// The file, without the parts that have a mistake.
    pub(super) fn parse_file(&mut self) -> File {
        let mut imports = Vec::new();
        self.take_directives();
        while self.has_keyword(Keyword::Import) {
            let is_used = self.is_used();
            let import = self.parse_or_recover(Self::parse_import);
            imports.extend(import.filter(|_| is_used));
            self.take_directives();
        }
        // Several are possible if an #if leaves only one of them.
        let mut section = None;
        while self.has_keyword(Keyword::Use)
            && !(self.is_used() && section.is_some())
        {
            let is_used = self.is_used();
            let used = self.parse_or_recover(Self::parse_used_section);
            section = section.or(used.filter(|_| is_used));
            self.take_directives();
        }
        File {
            imports,
            section,
            declarations: self.parse_declarations(),
            levels: std::mem::take(&mut self.directives.levels),
            allowances: std::mem::take(&mut self.directives.allowances),
            overflows: std::mem::take(&mut self.directives.overflows),
            buffers: std::mem::take(&mut self.directives.buffers),
            warnings: vec![],
        }
    }

    /// Parse one import with its `;`.
    ///
    /// # Returns
    /// The import.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_import(&mut self) -> Result<Import, Problem> {
        self.position += 1;
        let place = self.find_place();
        let (path, is_library) = match self.peek(0) {
            Some(TokenKind::String(path)) => (path.clone(), false),
            Some(TokenKind::LibraryPath(path)) => (path.clone(), true),
            _ => {
                let expected = "a path such as \"sprite.zc\" or <sprite.zc>";
                return Err(self.report_unexpected(expected));
            }
        };
        self.position += 1;
        self.take_end()?;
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
        self.take_end()?;
        Ok(UsedSection { name, place })
    }

    /// Parse a declaration that begins with a keyword of its own.
    ///
    /// # Arguments
    /// * `attributes` - What was read in front. Only a struct and the type of a
    ///   function pointer can have some.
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
            Keyword::Struct | Keyword::Function => {}
            Keyword::Section | Keyword::Enum | Keyword::Typedef => {
                if !attributes.is_empty() {
                    let text = format!("{word} cannot have attributes");
                    return Err(self.report_text(&text));
                }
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
            Keyword::Function => {
                let mut function = self.parse_function_type()?;
                function.attributes = attributes.to_vec();
                DeclarationKind::FunctionType(function)
            }
            _ => {
                let mut structure = self.parse_structure()?;
                structure.attributes = attributes.to_vec();
                DeclarationKind::Structure(structure)
            }
        };
        let has_end = matches!(word, Keyword::Typedef | Keyword::Function);
        if !has_end && self.has_sign(0, Sign::Semicolon) {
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
        let entries = self.parse_entries(Self::parse_entry)?;
        Ok(Section {
            name,
            entries,
            is_override: false,
            place,
        })
    }

    /// Parse an entry of a section with its `;`.
    ///
    /// # Returns
    /// The entry.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_entry(&mut self) -> Result<NamedValue, Problem> {
        let place = self.find_place();
        let name = if self.take_keyword(Keyword::Default) {
            Keyword::Default.to_string()
        } else {
            self.take_required_name()?
        };
        let has_value = self.take_sign(Sign::Assign);
        let value = has_value.then(|| self.parse_expression()).transpose()?;
        self.take_end()?;
        Ok(NamedValue { name, value, place })
    }

    /// Parse what stands behind `enum`.
    ///
    /// # Returns
    /// The constants. There is at least one, if none is left out.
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
        let open = self.position;
        self.take_required_sign(Sign::OpenBrace)?;
        let mut values = Vec::new();
        loop {
            self.take_directives_inside(open)?;
            let is_used = self.is_used();
            let place = self.find_place();
            let name = self.take_free_name()?;
            let has_value = self.take_sign(Sign::Assign);
            let value =
                has_value.then(|| self.parse_expression()).transpose()?;
            if is_used {
                values.push(NamedValue { name, value, place });
            }
            // The last one can have a comma behind it, too.
            let has_comma = self.take_sign(Sign::Comma);
            self.take_directives_inside(open)?;
            if self.has_sign(0, Sign::CloseBrace) {
                self.verify_whole_conditions(open, "this }");
                self.position += 1;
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
        self.take_end()?;
        Ok(Alias {
            wanted,
            name,
            place,
        })
    }

    /// Parse what stands behind `function`, with its `;`.
    ///
    /// # Returns
    /// The type of a function pointer, without attributes.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_function_type(&mut self) -> Result<Function, Problem> {
        let result = self.parse_type()?;
        let place = self.find_place();
        let name = self.take_free_name()?;
        let parameters = self.parse_parameters(true)?;
        if self.has_sign(0, Sign::OpenBrace) {
            let text = format!(
                "function declares the type of a function pointer, which has \
                 no block; without the word, {name} is a function"
            );
            return Err(self.report_text(&text));
        }
        self.take_end()?;
        Ok(Function {
            attributes: vec![],
            is_inline: false,
            is_override: false,
            result,
            name,
            parameters,
            body: None,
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
        let name = self.take_free_name()?;
        if let Some(TokenKind::Name(_)) = self.peek(0) {
            let text = format!(
                "struct is only needed to declare {name}; to use it, write \
                 {name} alone"
            );
            return Err(self.report_text(&text));
        }
        let lines = self.parse_entries(Self::parse_fields)?;
        let fields = lines.into_iter().flatten().collect();
        Ok(Structure {
            attributes: vec![],
            name,
            fields,
            place,
        })
    }

    /// Parse the fields of one type in a struct, with their `;`.
    ///
    /// # Returns
    /// The fields.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_fields(&mut self) -> Result<Vec<Field>, Problem> {
        let wanted = self.parse_type()?;
        let mut fields = Vec::new();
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
        self.take_end()?;
        Ok(fields)
    }
}
