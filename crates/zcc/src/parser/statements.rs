//! Rules for statements.
//!
//! | Function | Reads |
//! |---|---|
//! | `parse_statement` | any statement, with its `;` |
//! | `parse_block` | `{ ... }` |
//! | `parse_variables` | `u8 a = 1, b` |
//! | `parse_action` | `x += 2`, `x++` or `print(x)` |
//!
//! Those that decide what runs next, such as `if`, are in `control_flow`.
//!
//! Most statements show with their first token what they are. Only two kinds
//! can begin with a name: a declaration such as `Ball* b;`, and an action
//! such as `b->x = 1;`. Which names are types is not known yet, because they
//! can be declared later or in another file. So `is_declaration` looks ahead,
//! without taking anything:
//!
//! 1. Skip the name, and then every `*`, `const` and `[...]`.
//! 2. If a name follows, it is a declaration. Two names with nothing but
//!    these between them cannot be anything else.
//!
//! In `Ball* b;` it finds `b`. In `table[i] = 1;` it finds `=`. And `a * b;`
//! is a declaration, too: as a multiplication it would do nothing.

use super::Parser;
use crate::messages::{MessageKind, Place, Problem};
use crate::tree::{
    Attribute, BinaryOperation, Expression, ExpressionKind, NamedValue,
    Statement, StatementKind, Storage, Type, UnaryOperation, Variables,
};
use crate::words::{Keyword, Sign};

impl Parser<'_> {
    /// Parse a statement with everything that belongs to it.
    ///
    /// # Returns
    /// The statement.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_statement(&mut self) -> Result<Statement, Problem> {
        let place = self.find_place();
        if self.has_sign(0, Sign::OpenBrace) {
            let kind = StatementKind::Block(self.parse_block()?);
            return Ok(Statement { kind, place });
        }
        if self.has_sign(0, Sign::Semicolon) {
            let text = "a ; alone is no statement; an empty block is {}";
            return Err(self.report_text(text));
        }
        if self.has_sign(0, Sign::OpenSquare) {
            let kind = self.parse_with_attributes()?;
            return Ok(Statement { kind, place });
        }
        if let Some(kind) = self.parse_control_flow()? {
            return Ok(Statement { kind, place });
        }
        let kind = if self.take_keyword(Keyword::Return) {
            // In front of a }, only the ; is missing.
            let has_value = !self.has_sign(0, Sign::Semicolon)
                && !self.has_sign(0, Sign::CloseBrace);
            let value = has_value.then(|| self.parse_value()).transpose()?;
            StatementKind::Return(value)
        } else if self.is_variable_start() {
            StatementKind::Variables(self.parse_variables(vec![])?)
        } else {
            StatementKind::Action(self.parse_action()?)
        };
        self.take_end()?;
        Ok(Statement { kind, place })
    }

    /// Parse a statement that begins with attributes.
    ///
    /// # Returns
    /// New variables or an `asm` block. Nothing else can have attributes.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_with_attributes(&mut self) -> Result<StatementKind, Problem> {
        let attributes = self.parse_attributes()?;
        if self.take_keyword(Keyword::Asm) {
            return self.parse_assembly(attributes);
        }
        if !self.is_variable_start() {
            let text = "only a new variable or asm can have attributes here";
            return Err(self.report_text(text));
        }
        let variables = self.parse_variables(attributes)?;
        self.take_end()?;
        Ok(StatementKind::Variables(variables))
    }

    /// Parse the statements between `{` and `}`.
    ///
    /// # Returns
    /// The statements.
    ///
    /// # Errors
    /// Fails if there is no `{`, or too many blocks around it. Mistakes in
    /// the statements are noted.
    pub(super) fn parse_block(&mut self) -> Result<Vec<Statement>, Problem> {
        let open = self.take_start()?;
        self.begin_level()?;
        let mut statements = Vec::new();
        while self.is_block_open(open) {
            statements.extend(self.parse_listed_statement());
        }
        self.depth -= 1;
        Ok(statements)
    }

    /// Parse a statement of a list, and go on after a mistake.
    ///
    /// # Returns
    /// The statement, or nothing if it is wrong or left out.
    pub(super) fn parse_listed_statement(&mut self) -> Option<Statement> {
        let is_used = self.is_used();
        let statement = self.parse_or_recover(Self::parse_statement);
        statement.filter(|_| is_used)
    }

    /// Check whether new variables are declared here.
    ///
    /// # Returns
    /// True for `static u8 x;` and `Ball* b;`, false for an action.
    pub(super) fn is_variable_start(&self) -> bool {
        self.has_keyword(Keyword::Static) || self.is_declaration()
    }

    /// Parse the declaration of variables in a function, without its `;`.
    ///
    /// # Arguments
    /// * `attributes` - Their attributes, which are read already.
    ///
    /// # Returns
    /// The variables.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_variables(
        &mut self,
        attributes: Vec<Attribute>,
    ) -> Result<Variables, Problem> {
        let storage = if self.take_keyword(Keyword::Static) {
            Storage::Static
        } else {
            Storage::Normal
        };
        let wanted = self.parse_type()?;
        self.parse_names(attributes, storage, wanted)
    }

    /// Parse the names of new variables with their start values.
    ///
    /// # Arguments
    /// * `attributes` - What was read in front of the type.
    /// * `storage` - Where they are kept.
    /// * `wanted` - Their type.
    ///
    /// # Returns
    /// The variables.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_names(
        &mut self,
        attributes: Vec<Attribute>,
        storage: Storage,
        wanted: Type,
    ) -> Result<Variables, Problem> {
        let mut variables = Vec::new();
        loop {
            let place = self.find_place();
            let name = self.take_new_name()?;
            if self.has_sign(0, Sign::OpenBracket) {
                let text = "a function cannot be inside of another one";
                return Err(self.report_text(text));
            }
            let has_value = self.take_sign(Sign::Assign);
            let value = has_value.then(|| self.parse_value()).transpose()?;
            variables.push(NamedValue { name, value, place });
            if !self.take_sign(Sign::Comma) {
                break;
            }
        }
        Ok(Variables {
            attributes,
            storage,
            wanted,
            variables,
        })
    }

    /// Parse an expression that does something, without its `;`.
    ///
    /// # Returns
    /// An assignment, `x++`, `--x` or a call.
    ///
    /// # Errors
    /// Fails at the first mistake, also if the expression has a value that
    /// nobody uses.
    ///
    /// # Details
    /// The rule is that of C#. The outermost operation decides, so `*p++` is
    /// refused: it moves the pointer, but then reads a value for nothing.
    pub(super) fn parse_action(&mut self) -> Result<Expression, Problem> {
        let place = self.find_place();
        if !self.can_start_value() {
            return Err(self.report_unexpected("a statement"));
        }
        let action = self.parse_expression()?;
        if matches!(
            action.kind,
            ExpressionKind::Assign(..)
                | ExpressionKind::Step(..)
                | ExpressionKind::Call(..)
        ) {
            return Ok(action);
        }
        Err(self.report_unused_value(&action, place))
    }

    /// Describe the mistake that a value is not used for anything.
    ///
    /// # Arguments
    /// * `value` - What was read instead of a statement.
    /// * `place` - Where it begins.
    ///
    /// # Returns
    /// The problem.
    fn report_unused_value(&self, value: &Expression, place: Place) -> Problem {
        let text = match &value.kind {
            // Something is wrong behind the name, as in a, b = 1;
            ExpressionKind::Name(_) if !self.has_sign(0, Sign::Semicolon) => {
                return self.report_unexpected("an assignment");
            }
            ExpressionKind::Name(_) => {
                "a name alone does nothing; a call needs brackets, as in f();"
            }
            ExpressionKind::Binary(BinaryOperation::Equal, ..) => {
                "this compares and does nothing with the result; = assigns"
            }
            ExpressionKind::Unary(UnaryOperation::Follow, inner)
                if matches!(inner.kind, ExpressionKind::Step(..)) =>
            {
                "this moves the pointer and reads a value for nothing; write \
                 p++; to move it, or (*p)++; to change the value"
            }
            _ => "this calculates a value and does nothing with it",
        };
        Problem {
            place,
            kind: MessageKind::UnusedValue,
            text: text.to_string(),
        }
    }
}
