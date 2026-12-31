//! Rules for types.
//!
//! The whole type stands in front of a name: `const u8*[4] lines` are four
//! pointers. It is read from left to right, each `*` or `[4]` makes a new
//! type from the one before it.
//!
//! One exception: in `u8[2][3]`, the first size is the outer one, two arrays
//! of three bytes. So `table[1][2]` has its indexes in the same order.

use super::Parser;
use crate::lexer::TokenKind;
use crate::messages::Problem;
use crate::tree::{Type, TypeKind};
use crate::words::{Keyword, Sign};

/// All keywords that are a type.
const TYPE_WORDS: [(Keyword, TypeKind); 8] = [
    (Keyword::Void, TypeKind::Void),
    (Keyword::Bool, TypeKind::Bool),
    (Keyword::Char, TypeKind::Char),
    (Keyword::U8, TypeKind::U8),
    (Keyword::I8, TypeKind::I8),
    (Keyword::U16, TypeKind::U16),
    (Keyword::I16, TypeKind::I16),
    (Keyword::Str, TypeKind::String),
];

/// Words that may become types later. No program can use them as names.
const RESERVED_WORDS: [Keyword; 3] = [Keyword::U32, Keyword::I32, Keyword::F4];

impl Parser<'_> {
    /// Check whether a word is there with which only a type can begin.
    ///
    /// # Arguments
    /// * `offset` - 0 for the next token, 1 for the one behind it.
    ///
    /// # Returns
    /// True for `const`, `u8` and the like. A name could be a type, too, but
    /// that is not known here.
    pub(super) fn is_type_word(&self, offset: usize) -> bool {
        let Some(TokenKind::Keyword(word)) = self.peek(offset) else {
            return false;
        };
        *word == Keyword::Const
            || TYPE_WORDS.iter().any(|(w, _)| w == word)
            || RESERVED_WORDS.contains(word)
    }

    /// Check whether a type and a new name follow, as in `ball* moving`.
    ///
    /// # Returns
    /// True for a declaration, false for an expression such as `ball.x`.
    pub(super) fn is_declaration(&self) -> bool {
        if self.is_type_word(0) {
            return true;
        }
        self.find_type_end(0).is_some_and(|(end, _)| {
            matches!(self.peek(end), Some(TokenKind::Name(_)))
        })
    }

    /// Check whether there is certainly a type up to a sign.
    ///
    /// # Arguments
    /// * `sign` - The sign that has to follow.
    ///
    /// # Returns
    /// True for `u8[5]`, `ball*` and `ball*[3]`. A name alone, or `name[5]`,
    /// could also be a value.
    pub(super) fn is_type_before(&self, sign: Sign) -> bool {
        self.is_type_word(0)
            || self.find_type_end(0).is_some_and(|(end, is_certain)| {
                is_certain && self.has_sign(end, sign)
            })
    }

    /// Find the end of something that looks like a type.
    ///
    /// # Arguments
    /// * `start` - The offset of its first token.
    ///
    /// # Returns
    /// The offset of the token behind `ball`, `ball*` or `ball[2]*`, and
    /// whether it has a part that no value can have at its end: a `*`, `const`
    /// or `[]`. Nothing if there is neither a name nor a word such as `u8`.
    pub(super) fn find_type_end(&self, start: usize) -> Option<(usize, bool)> {
        let is_constant =
            self.peek(start) == Some(&TokenKind::Keyword(Keyword::Const));
        let start = start + usize::from(is_constant);
        let is_name = matches!(self.peek(start), Some(TokenKind::Name(_)));
        if !is_name && !self.is_type_word(start) {
            return None;
        }
        let mut offset = start + 1;
        let mut open_squares = 0;
        let mut is_certain = false;
        loop {
            match self.peek(offset) {
                Some(TokenKind::Sign(Sign::OpenSquare)) => {
                    open_squares += 1;
                    is_certain |= open_squares == 1
                        && self.has_sign(offset + 1, Sign::CloseSquare);
                }
                Some(TokenKind::Sign(Sign::CloseSquare))
                    if open_squares > 0 =>
                {
                    open_squares -= 1;
                }
                Some(_) if open_squares > 0 => {}
                Some(
                    TokenKind::Sign(Sign::Star)
                    | TokenKind::Keyword(Keyword::Const),
                ) => is_certain = true,
                _ => return Some((offset, is_certain)),
            }
            offset += 1;
        }
    }

    /// Parse a type.
    ///
    /// # Returns
    /// The type.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_type(&mut self) -> Result<Type, Problem> {
        let place = self.find_place();
        let is_constant = self.take_keyword(Keyword::Const);
        let word = TYPE_WORDS
            .iter()
            .find(|(word, _)| self.peek(0) == Some(&TokenKind::Keyword(*word)));
        self.verify_type_name()?;
        let kind = match (word, self.peek(0)) {
            (Some((_, kind)), _) => kind.clone(),
            (None, Some(TokenKind::Name(name))) => {
                TypeKind::Named(name.clone())
            }
            (None, Some(TokenKind::Keyword(word)))
                if RESERVED_WORDS.contains(word) =>
            {
                let text =
                    format!("{word} is reserved, but does not exist yet");
                return Err(self.report_text(&text));
            }
            _ => return Err(self.report_unexpected("a type")),
        };
        self.position += 1;
        let mut parsed = Type {
            kind,
            is_constant,
            place,
        };
        loop {
            if self.take_sign(Sign::Star) {
                let kind = TypeKind::Pointer(Box::new(parsed));
                let is_constant = self.take_keyword(Keyword::Const);
                parsed = Type {
                    kind,
                    is_constant,
                    place,
                };
            } else if self.has_sign(0, Sign::OpenSquare) {
                parsed = self.parse_sizes(parsed)?;
            } else {
                return Ok(parsed);
            }
        }
    }

    /// Parse the sizes of an array.
    ///
    /// # Arguments
    /// * `element` - The type in front of the first `[`.
    ///
    /// # Returns
    /// The type of the whole array.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_sizes(&mut self, element: Type) -> Result<Type, Problem> {
        let mut sizes = Vec::new();
        while self.take_sign(Sign::OpenSquare) {
            let is_open = self.has_sign(0, Sign::CloseSquare);
            sizes.push(if is_open {
                None
            } else {
                Some(Box::new(self.parse_expression()?))
            });
            self.take_required_sign(Sign::CloseSquare)?;
        }
        // The last size is the inner one, so it is applied first.
        let build_array = |element: Type, size| Type {
            place: element.place,
            kind: TypeKind::Array(Box::new(element), size),
            is_constant: false,
        };
        Ok(sizes.into_iter().rev().fold(element, build_array))
    }
}
