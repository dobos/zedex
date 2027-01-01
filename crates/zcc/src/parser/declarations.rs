//! Rules for functions, global variables and attributes.
//!
//! | Function | Reads |
//! |---|---|
//! | `parse_declaration` | everything that can stand outside of functions |
//! | `parse_function` | `f(u8 a) { ... }`, behind the type |
//! | `parse_parameter` | `[register(A)] in u8 a` |
//! | `parse_function_words` | `override naked inline` |
//! | `parse_attributes` | `[destroys(AF), at(0)] [section(ROM)]` |
//!
//! Functions and variables begin alike: attributes, a type, a name. The
//! token behind the name decides: a `(` makes it a function. The whole type
//! stands in front, so nothing in between has to be guessed, as it would be
//! with `u8 *f(void)` and `u8 (*f)(void)` of C.
//!
//! `struct`, `enum`, `typedef`, `section` and `function` have keywords of their
//! own and are in `files`.

use super::Parser;
use crate::lexer::TokenKind;
use crate::messages::Problem;
use crate::tree::{
    Attribute, Declaration, DeclarationKind, Direction, Function, Override,
    Parameter, Storage, Type,
};
use crate::words::{Keyword, Sign};

/// The words that can stand in front of a function.
const FUNCTION_WORDS: [Keyword; 4] = [
    Keyword::Override,
    Keyword::Extern,
    Keyword::Naked,
    Keyword::Inline,
];

impl Parser<'_> {
    /// Parse one declaration with everything that belongs to it.
    ///
    /// # Returns
    /// The declaration.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_declaration(&mut self) -> Result<Declaration, Problem> {
        let place = self.find_place();
        let attributes = self.parse_attributes()?;
        if self.has_keyword(Keyword::Static) {
            let text = "static is only possible inside of a function";
            return Err(self.report_text(text));
        }
        if self.has_sign(0, Sign::Semicolon) {
            let text = "a ; alone declares nothing; there is none behind a }";
            return Err(self.report_text(text));
        }
        if let Some(kind) = self.parse_description(&attributes)? {
            return Ok(Declaration { kind, place });
        }
        let words = self.parse_function_words()?;
        let is_override = words.contains(&Keyword::Override);
        let is_external = words.contains(&Keyword::Extern);
        let is_inline = words.contains(&Keyword::Inline);
        let is_naked = words.contains(&Keyword::Naked);
        let is_alone = words == [Keyword::Override];
        let has_own_code = is_inline || is_naked;
        if !has_own_code && self.has_keyword(Keyword::Section) {
            let description = self.parse_description(&attributes)?;
            if let Some(DeclarationKind::Section(mut section)) = description {
                section.is_override = is_override;
                section.is_external = is_external;
                let kind = DeclarationKind::Section(section);
                return Ok(Declaration { kind, place });
            }
        }
        if is_alone && self.has_sign(1, Sign::Semicolon) {
            let changed = Override {
                attributes,
                place: self.find_place(),
                name: self.take_free_name()?,
            };
            self.take_end()?;
            let kind = DeclarationKind::Override(changed);
            return Ok(Declaration { kind, place });
        }
        if let Some(TokenKind::Name(name)) = self.peek(0) {
            if self.has_sign(1, Sign::OpenBracket) {
                let text = format!(
                    "{name} needs a type in front; without a result it is void"
                );
                return Err(self.report_text(&text));
            }
        } else if !self.is_type_word(0) {
            return Err(self.report_unexpected("a declaration"));
        }
        let wanted = self.parse_type()?;
        let kind = if self.has_sign(1, Sign::OpenBracket) {
            let mut function = self.parse_function(wanted, is_external)?;
            function.attributes = attributes;
            function.is_inline = is_inline;
            function.is_naked = is_naked;
            function.is_override = is_override;
            DeclarationKind::Function(function)
        } else {
            if is_inline || is_naked || is_override {
                let text = if is_inline {
                    "only a function can be inline"
                } else if is_naked {
                    "only a function can be naked"
                } else {
                    "the override of a variable has only its name, as \
                     [section(FAST)] override name;"
                };
                return Err(self.report_text(text));
            }
            let storage = if is_external {
                Storage::External
            } else {
                Storage::Normal
            };
            let variables = self.parse_names(attributes, storage, wanted)?;
            self.take_end()?;
            DeclarationKind::Variables(variables)
        };
        Ok(Declaration { kind, place })
    }

    /// Parse the words in front of a function. Their order does not matter, as
    /// in C#.
    ///
    /// # Returns
    /// The words.
    ///
    /// # Errors
    /// Fails if one is there twice, or if two do not go together.
    fn parse_function_words(&mut self) -> Result<Vec<Keyword>, Problem> {
        let mut words: Vec<Keyword> = Vec::new();
        while let Some(word) = FUNCTION_WORDS
            .into_iter()
            .find(|word| self.has_keyword(*word))
        {
            if words.contains(&word) {
                let text = format!("{word} is there twice");
                return Err(self.report_text(&text));
            }
            let has_own_code = |word: &Keyword| {
                matches!(word, Keyword::Inline | Keyword::Naked)
            };
            words.push(word);
            if words.contains(&Keyword::Extern)
                && let Some(other) = words.iter().find(|w| has_own_code(w))
            {
                let text = format!(
                    "an extern function exists already, so it cannot be \
                     {other}"
                );
                return Err(self.report_text(&text));
            }
            self.position += 1;
        }
        Ok(words)
    }

    /// Parse a function from its name on.
    ///
    /// # Arguments
    /// * `result` - The type in front of the name.
    /// * `is_external` - Whether it has no block, because it exists already.
    ///
    /// # Returns
    /// The function, without its attributes and the words in front.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_function(
        &mut self,
        result: Type,
        is_external: bool,
    ) -> Result<Function, Problem> {
        let place = self.find_place();
        let name = self.take_free_name()?;
        let parameters = self.parse_parameters(false)?;
        let has_block = self.has_sign(0, Sign::OpenBrace);
        let body = if is_external {
            if has_block {
                let text = "an extern function has no block, because it \
                            exists already";
                return Err(self.report_text(text));
            }
            self.take_end()?;
            None
        } else {
            if self.has_sign(0, Sign::Semicolon) {
                let text = "only an extern function has no block; a function \
                            can be used before it is declared";
                return Err(self.report_text(text));
            }
            Some(self.parse_block()?)
        };
        Ok(Function {
            attributes: vec![],
            is_inline: false,
            is_naked: false,
            is_override: false,
            result,
            name,
            parameters,
            body,
            place,
        })
    }

    /// Parse the parameters of a function with their brackets.
    ///
    /// # Arguments
    /// * `is_type` - Whether this is only a type, so that a name can be
    ///   missing.
    ///
    /// # Returns
    /// The parameters.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_parameters(
        &mut self,
        is_type: bool,
    ) -> Result<Vec<Parameter>, Problem> {
        self.take_required_sign(Sign::OpenBracket)?;
        let mut parameters = Vec::new();
        if self.take_sign(Sign::CloseBracket) {
            return Ok(parameters);
        }
        if self.has_keyword(Keyword::Void)
            && self.has_sign(1, Sign::CloseBracket)
        {
            let text = "a function without parameters has empty brackets, ()";
            return Err(self.report_text(text));
        }
        loop {
            parameters.push(self.parse_parameter(is_type)?);
            if !self.take_sign(Sign::Comma) {
                self.take_required_sign(Sign::CloseBracket)?;
                return Ok(parameters);
            }
        }
    }

    /// Parse one parameter.
    ///
    /// # Arguments
    /// * `is_type` - Whether its name can be missing.
    ///
    /// # Returns
    /// The parameter.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_parameter(&mut self, is_type: bool) -> Result<Parameter, Problem> {
        let attributes = self.parse_attributes()?;
        let direction = if self.take_keyword(Keyword::In) {
            Direction::In
        } else if self.take_keyword(Keyword::Out) {
            Direction::Out
        } else {
            Direction::Copy
        };
        let wanted = self.parse_type()?;
        let place = self.find_place();
        let is_ended = self.has_sign(0, Sign::Comma)
            || self.has_sign(0, Sign::CloseBracket);
        let name = if is_type && is_ended {
            String::new()
        } else {
            let name = self.take_free_name()?;
            if self.has_sign(0, Sign::OpenSquare) {
                // As u8[4], it would silently mean something else than in C.
                let text = format!(
                    "in C, this is a pointer, {wanted}* {name}; {wanted}[4] \
                     {name} is only for arrays with 4 elements, and \
                     sizeof({name}) is 4"
                );
                return Err(self.report_text(&text));
            }
            name
        };
        Ok(Parameter {
            attributes,
            direction,
            wanted,
            name,
            place,
        })
    }

    /// Parse all attributes in front of something.
    ///
    /// # Returns
    /// The attributes of all `[...]` together. There can be none.
    ///
    /// # Errors
    /// Fails at the first mistake. Whether an attribute exists is not checked
    /// here.
    pub(super) fn parse_attributes(
        &mut self,
    ) -> Result<Vec<Attribute>, Problem> {
        let mut attributes = Vec::new();
        while self.take_sign(Sign::OpenSquare) {
            loop {
                attributes.push(self.parse_attribute()?);
                if !self.take_sign(Sign::Comma) {
                    break;
                }
            }
            self.take_required_sign(Sign::CloseSquare)?;
        }
        Ok(attributes)
    }

    /// Parse one attribute.
    ///
    /// # Returns
    /// The attribute.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_attribute(&mut self) -> Result<Attribute, Problem> {
        let is_removed = self.take_sign(Sign::Exclamation);
        let place = self.find_place();
        if self.has_keyword(Keyword::Naked) {
            let text = "naked is no attribute but a word in front of the \
                        type, as in naked void stop() { ... }";
            return Err(self.report_text(text));
        }
        let name = if self.take_keyword(Keyword::Section) {
            Keyword::Section.to_string()
        } else if self.take_keyword(Keyword::Default) {
            Keyword::Default.to_string()
        } else if let Some(TokenKind::Name(name)) = self.peek(0) {
            self.position += 1;
            name.clone()
        } else {
            return Err(self.report_unexpected("an attribute"));
        };
        let mut values = Vec::new();
        if self.take_sign(Sign::OpenBracket) {
            loop {
                values.push(self.parse_expression()?);
                if !self.take_sign(Sign::Comma) {
                    break;
                }
            }
            self.take_required_sign(Sign::CloseBracket)?;
        }
        Ok(Attribute {
            name,
            values,
            is_removed,
            place,
        })
    }
}
