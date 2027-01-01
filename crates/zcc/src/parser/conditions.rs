//! Rules for lines with `#` between other things, and for names from
//! `#define`.
//!
//! | Function | Does |
//! |---|---|
//! | `take_directives` | skips lines with `#`; what they say is known already |
//! | `is_used` | tells whether what comes next is compiled |
//! | `verify_whole_conditions` | finds an `#if` around half of something |
//! | `find_name_value` | turns a name from `#define` into its number |
//!
//! An `#if` and a block must not cross. Each has to be inside of the other
//! one, or they have nothing in common. So the `}` of a block has to be in the
//! same branch as its `{`:
//!
//! ```text
//! if (a) {
//! #if DEBUG
//!     show();
//! }                wrong: here the branch is another one than at the {
//! #endif
//! ```

use super::Parser;
use crate::directives::find_line_end;
use crate::lexer::TokenKind;
use crate::messages::{MessageKind, Place, Problem};
use crate::tree::{Expression, ExpressionKind, UnaryOperation};

impl Parser<'_> {
    /// Skip a line with `#`.
    ///
    /// # Returns
    /// True if there was one.
    pub(super) fn take_directive(&mut self) -> bool {
        let is_there = matches!(self.peek(0), Some(TokenKind::Directive(_)));
        if is_there {
            self.position = find_line_end(self.tokens, self.position);
        }
        is_there
    }

    /// Skip all lines with `#` that come next.
    pub(super) fn take_directives(&mut self) {
        while self.take_directive() {}
    }

    /// Skip all lines with `#` that come next in a block.
    ///
    /// # Arguments
    /// * `open` - Index of its `{`.
    ///
    /// # Errors
    /// Fails if one of them ends the branch in which the block began.
    pub(super) fn take_directives_inside(
        &mut self,
        open: usize,
    ) -> Result<(), Problem> {
        while let Some(TokenKind::Directive(word)) = self.peek(0) {
            if self.directives.has_ended(open, self.position) {
                let line = self.find_place().line;
                return Err(Problem::new(
                    self.tokens[open].place,
                    MessageKind::CrossedCondition,
                    format!(
                        "this {{ has no }} in front of the #{word} in line \
                         {line}; a condition needs whole blocks"
                    ),
                ));
            }
            self.take_directive();
        }
        Ok(())
    }

    /// Find the end of the lines with `#` that come next, without taking them.
    ///
    /// # Returns
    /// The offset of the token behind them, 0 if there are none.
    pub(super) fn find_directives_end(&self) -> usize {
        let mut position = self.position;
        while let Some(token) = self.tokens.get(position)
            && matches!(token.kind, TokenKind::Directive(_))
        {
            position = find_line_end(self.tokens, position);
        }
        position - self.position
    }

    /// Check whether what comes next is compiled.
    ///
    /// # Returns
    /// False if an `#if` leaves it out.
    pub(super) fn is_used(&self) -> bool {
        self.directives.is_used(self.position)
    }

    /// Verify that no condition is open that began behind a token. If there
    /// is one, it is noted.
    ///
    /// # Arguments
    /// * `start` - The token, such as the `{` of a block.
    /// * `end` - What comes next, for the message.
    pub(super) fn verify_whole_conditions(&mut self, start: usize, end: &str) {
        let line = self.directives.find_open_line(start, self.position);
        if let Some(line) = line {
            self.add_problem(Problem::new(
                self.find_place(),
                MessageKind::CrossedCondition,
                format!(
                    "the condition in line {line} has to end in front of {end}"
                ),
            ));
        }
    }

    /// Check whether a name is a number here.
    ///
    /// # Arguments
    /// * `name` - The name.
    ///
    /// # Returns
    /// True if a `#define` or `-D` has it. In what is left out, no names are
    /// looked up.
    pub(super) fn is_defined(&self, name: &str) -> bool {
        self.is_used() && self.directives.get_definition(name).is_some()
    }

    /// Find out what a name in an expression stands for.
    ///
    /// # Arguments
    /// * `name` - The name, which is the next token.
    ///
    /// # Returns
    /// The number, or the name itself if it is not from a `#define`.
    ///
    /// # Errors
    /// Fails if its `#define` only comes later.
    pub(super) fn find_name_value(
        &self,
        name: &str,
    ) -> Result<ExpressionKind, Problem> {
        let place = self.find_place();
        let Some(value) = self.find_number(name, place)? else {
            return Ok(ExpressionKind::Name(name.to_string()));
        };
        // -5 is an operation, as if it were written here.
        Ok(match value.checked_neg() {
            Some(positive) if value < 0 => {
                let kind = ExpressionKind::Number(positive);
                let inner = Box::new(Expression { kind, place });
                ExpressionKind::Unary(UnaryOperation::Negate, inner)
            }
            _ => ExpressionKind::Number(value),
        })
    }

    /// Find the number for a name from `#define`.
    ///
    /// # Arguments
    /// * `name` - The name. It is in the next token.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// The number, or nothing if the name is not from a `#define`.
    ///
    /// # Errors
    /// Fails if its `#define` only comes later.
    pub(super) fn find_number(
        &self,
        name: &str,
        place: Place,
    ) -> Result<Option<i64>, Problem> {
        let definition = self.directives.get_definition(name);
        let Some(definition) = definition.filter(|_| self.is_used()) else {
            return Ok(None);
        };
        if !definition.is_known(self.position) {
            let place_text = definition.describe();
            return Err(Problem::new(
                place,
                MessageKind::UnknownName,
                format!(
                    "{name} is only defined later, {place_text}; a #define \
                     counts from its line on"
                ),
            ));
        }
        Ok(Some(definition.value))
    }

    /// Take the name of something new.
    ///
    /// # Returns
    /// The name.
    ///
    /// # Errors
    /// Fails if there is something else, or if a `#define` of this file or
    /// `-D` has the name.
    pub(super) fn take_free_name(&mut self) -> Result<String, Problem> {
        if let Some(TokenKind::Name(name)) = self.peek(0)
            && self.is_used()
            && let Some(definition) = self.directives.get_definition(name)
        {
            return Err(Problem::new(
                self.find_place(),
                MessageKind::TakenName,
                format!(
                    "{name} cannot be the name of something else, it is a \
                     number, defined {}",
                    definition.describe()
                ),
            ));
        }
        self.take_required_name()
    }

    /// Verify that the next token is no number where a type is expected.
    ///
    /// # Errors
    /// Fails if it is a name from a `#define` or from `-D`.
    pub(super) fn verify_type_name(&self) -> Result<(), Problem> {
        match self.peek(0) {
            Some(TokenKind::Name(name)) if self.is_defined(name) => {
                let text = format!("{name} is a number, not a type");
                Err(self.report_text(&text))
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/parser/test_conditions.rs"]
mod tests;
