//! Rules for statements that decide what runs next.
//!
//! | Function | Reads |
//! |---|---|
//! | `parse_if` | `if (a) ... else if (b) ... else ...` |
//! | `parse_while` | `while (a) ...` |
//! | `parse_do` | `do ... while (a);` |
//! | `parse_for` | `for (u8 i = 0; i < 8; i++) ...` |
//! | `parse_switch` | `switch (a) { case 1: ... }` |
//! | `parse_goto` | `goto case 1`, `goto default` |
//! | `parse_assembly` | `asm { ... }` |
//!
//! Each begins with a keyword, so nothing has to be guessed. What they repeat
//! or skip is any statement again, mostly a block. So the functions call
//! `parse_statement`, which calls them.
//!
//! In `if (a) if (b) x(); else y();` the `else` could belong to both. The
//! inner `if` is read first and takes every `else` that it finds, so it
//! belongs to the nearest one, as in C and C#.

use super::Parser;
use std::collections::BTreeMap;

use crate::lexer::TokenKind;
use crate::messages::{MessageKind, Problem};
use crate::target::read_assembly;
use crate::tree::{
    AssemblyText, Attribute, Branch, Case, Expression, ForLoop, Statement,
    StatementKind,
};
use crate::words::{Keyword, Sign};

impl Parser<'_> {
    /// Parse a statement that begins with a keyword for control flow.
    ///
    /// # Returns
    /// The statement with its `;`, or nothing if it is of another kind.
    ///
    /// # Errors
    /// Fails at the first mistake.
    pub(super) fn parse_control_flow(
        &mut self,
    ) -> Result<Option<StatementKind>, Problem> {
        let Some(TokenKind::Keyword(word)) = self.peek(0) else {
            return Ok(None);
        };
        let parse_rest = match word {
            Keyword::If => Self::parse_if,
            Keyword::While => Self::parse_while,
            Keyword::Do => Self::parse_do,
            Keyword::For => Self::parse_for,
            Keyword::Switch => Self::parse_switch,
            Keyword::Goto => Self::parse_goto,
            Keyword::Asm => |parser: &mut Self| parser.parse_assembly(vec![]),
            Keyword::Break => |parser: &mut Self| {
                parser.take_end()?;
                Ok(StatementKind::Break)
            },
            Keyword::Continue => |parser: &mut Self| {
                parser.take_end()?;
                Ok(StatementKind::Continue)
            },
            Keyword::Else => {
                let text = "this else has no if in front of it";
                return Err(self.report_text(text));
            }
            Keyword::Case | Keyword::Default => {
                let text = format!("{word} is only possible in a switch");
                self.add_problem(self.report_text(&text));
                // The head of the switch was wrong, or it has ended too
                // early. The other cases would only repeat the message.
                while self.is_rest_open() {
                    self.parse_case();
                }
                return Ok(Some(StatementKind::Block(vec![])));
            }
            _ => return Ok(None),
        };
        self.position += 1;
        parse_rest(self).map(Some)
    }

    /// Parse a condition or another value in brackets.
    ///
    /// # Returns
    /// The expression.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_head(&mut self) -> Result<Expression, Problem> {
        self.take_required_sign(Sign::OpenBracket)?;
        let expression = self.parse_expression()?;
        self.take_required_sign(Sign::CloseBracket)?;
        Ok(expression)
    }

    /// Parse the statement that an `if` or a loop controls.
    ///
    /// # Returns
    /// The statement, mostly a block.
    ///
    /// # Errors
    /// Fails at the first mistake, also for a variable. It would end at once.
    fn parse_body(&mut self) -> Result<Box<Statement>, Problem> {
        // A block counts its level itself.
        if self.has_sign(0, Sign::OpenBrace) {
            return Ok(Box::new(self.parse_statement()?));
        }
        self.begin_level()?;
        let body = self.parse_statement()?;
        self.depth -= 1;
        if let StatementKind::Variables(_) = body.kind {
            let text = "a variable alone would end at once; it needs a block";
            return Err(Problem::new(
                body.place,
                MessageKind::UnexpectedToken,
                text.to_string(),
            ));
        }
        Ok(Box::new(body))
    }

    /// Parse what stands behind `if`.
    ///
    /// # Returns
    /// The statement with all its branches.
    ///
    /// # Errors
    /// Fails at the first mistake.
    ///
    /// # Details
    /// `else if` is only an `else` with another `if` behind it. A chain of
    /// them is read in a loop, so its length has no limit.
    fn parse_if(&mut self) -> Result<StatementKind, Problem> {
        let mut branches = Vec::new();
        loop {
            let condition = self.parse_head()?;
            let body = self.parse_body()?;
            branches.push(Branch { condition, body });
            if !self.take_keyword(Keyword::Else) {
                return Ok(StatementKind::If(branches, None));
            }
            if !self.take_keyword(Keyword::If) {
                let body = self.parse_body()?;
                return Ok(StatementKind::If(branches, Some(body)));
            }
        }
    }

    /// Parse what stands behind `while`.
    ///
    /// # Returns
    /// The statement.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_while(&mut self) -> Result<StatementKind, Problem> {
        let condition = self.parse_head()?;
        Ok(StatementKind::While(condition, self.parse_body()?))
    }

    /// Parse what stands behind `do`.
    ///
    /// # Returns
    /// The statement.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_do(&mut self) -> Result<StatementKind, Problem> {
        let body = self.parse_body()?;
        if !self.take_keyword(Keyword::While) {
            return Err(self.report_unexpected("while"));
        }
        let condition = self.parse_head()?;
        self.take_end()?;
        Ok(StatementKind::DoWhile(body, condition))
    }

    /// Parse what stands behind `for`.
    ///
    /// # Returns
    /// The statement.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_for(&mut self) -> Result<StatementKind, Problem> {
        self.take_required_sign(Sign::OpenBracket)?;
        let place = self.find_place();
        let start =
            if self.has_sign(0, Sign::OpenSquare) || self.is_variable_start() {
                let attributes = self.parse_attributes()?;
                let variables = self.parse_variables(attributes)?;
                let kind = StatementKind::Variables(variables);
                vec![Statement { kind, place }]
            } else {
                self.parse_actions(Sign::Semicolon)?
            };
        self.take_required_sign(Sign::Semicolon)?;
        let has_condition = !self.has_sign(0, Sign::Semicolon);
        let condition =
            has_condition.then(|| self.parse_expression()).transpose()?;
        self.take_required_sign(Sign::Semicolon)?;
        let steps = self.parse_actions(Sign::CloseBracket)?;
        self.take_required_sign(Sign::CloseBracket)?;
        let body = self.parse_body()?;
        Ok(StatementKind::For(ForLoop {
            start,
            condition,
            steps,
            body,
        }))
    }

    /// Parse actions with commas between them.
    ///
    /// # Arguments
    /// * `end` - The sign behind them, which is left to the caller.
    ///
    /// # Returns
    /// The actions. There are none if the sign is there at once.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_actions(&mut self, end: Sign) -> Result<Vec<Statement>, Problem> {
        let mut actions = Vec::new();
        if self.has_sign(0, end) {
            return Ok(actions);
        }
        loop {
            let place = self.find_place();
            let kind = StatementKind::Action(self.parse_action()?);
            actions.push(Statement { kind, place });
            if !self.take_sign(Sign::Comma) {
                return Ok(actions);
            }
        }
    }

    /// Parse what stands behind `switch`.
    ///
    /// # Returns
    /// The statement with all its cases.
    ///
    /// # Errors
    /// Fails at the first mistake. Whether a case is missing or runs into
    /// the next one is not checked here.
    fn parse_switch(&mut self) -> Result<StatementKind, Problem> {
        let value = self.parse_head()?;
        Ok(StatementKind::Switch(value, self.parse_cases()?))
    }

    /// Parse the cases of a `switch` with the brackets around them.
    ///
    /// # Returns
    /// The cases.
    ///
    /// # Errors
    /// Fails if there is no `{`, or too many blocks around it. Mistakes in
    /// the cases are noted.
    pub(super) fn parse_cases(&mut self) -> Result<Vec<Case>, Problem> {
        let open = self.take_start()?;
        self.begin_level()?;
        let mut cases = Vec::new();
        // Inside of the cases, a further case means that a } is missing.
        let around = self.open_switches;
        self.open_switches = 0;
        while self.is_block_open(open) {
            self.open_switches = around + 1;
            let is_used = self.is_used();
            let case = self.parse_case();
            if is_used {
                cases.push(case);
            }
            self.open_switches = 0;
        }
        self.open_switches = around;
        self.depth -= 1;
        Ok(cases)
    }

    /// Parse one case of a `switch` with its statements.
    ///
    /// # Returns
    /// The case. After a mistake in its first line, its statements are read
    /// all the same.
    fn parse_case(&mut self) -> Case {
        let place = self.find_place();
        let start = self.position;
        let values = self.parse_or_recover(Self::parse_case_values);
        let mut statements = Vec::new();
        while !self.is_case_end(start) {
            if !self.take_directive() {
                statements.extend(self.parse_listed_statement());
            }
        }
        self.verify_whole_conditions(start, "the next case");
        Case {
            values: values.unwrap_or_default(),
            statements,
            place,
        }
    }

    /// Parse the first line of a case with its `:`.
    ///
    /// # Returns
    /// The values, none for `default`.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn parse_case_values(&mut self) -> Result<Vec<Expression>, Problem> {
        let mut values = Vec::new();
        if !self.take_keyword(Keyword::Default) {
            if !self.take_keyword(Keyword::Case) {
                return Err(self.report_unexpected("case, default or }"));
            }
            values.push(self.parse_expression()?);
            while self.take_sign(Sign::Comma) {
                values.push(self.parse_expression()?);
            }
        }
        self.take_required_sign(Sign::Colon)?;
        Ok(values)
    }

    /// Check whether the statements of a case end here.
    ///
    /// # Arguments
    /// * `start` - Index of the first token of the case.
    ///
    /// # Returns
    /// True at the next case, at the `}` and at the end of the file. Lines
    /// with `#` in front of these are left to the `switch`.
    fn is_case_end(&self, start: usize) -> bool {
        // In front of the next case, a condition of this one has to end first.
        let is_inside = self.directives.find_open_line(start, self.position);
        let offset = match is_inside {
            Some(_) => 0,
            None => self.find_directives_end(),
        };
        self.is_leaving
            || self.is_outer_start()
            || self.directives.has_ended(start, self.position)
            || matches!(
                self.peek(offset),
                None | Some(
                    TokenKind::Keyword(Keyword::Case | Keyword::Default)
                        | TokenKind::Sign(Sign::CloseBrace)
                )
            )
    }

    /// Parse what stands behind `goto`.
    ///
    /// # Returns
    /// The statement.
    ///
    /// # Errors
    /// Fails at the first mistake, also for the name of a label as in C.
    fn parse_goto(&mut self) -> Result<StatementKind, Problem> {
        let target = if self.take_keyword(Keyword::Default) {
            None
        } else if self.take_keyword(Keyword::Case) {
            Some(self.parse_expression()?)
        } else {
            return Err(self.report_unexpected("case or default"));
        };
        self.take_end()?;
        Ok(StatementKind::Goto(target))
    }

    /// Parse what stands behind `asm`.
    ///
    /// # Arguments
    /// * `attributes` - Its attributes, which are read already.
    ///
    /// # Returns
    /// The statement. In its text, only names from `#define` are looked up.
    ///
    /// # Errors
    /// Fails if there is no block, or if a `#define` only comes later.
    pub(super) fn parse_assembly(
        &mut self,
        attributes: Vec<Attribute>,
    ) -> Result<StatementKind, Problem> {
        self.take_required_sign(Sign::OpenBrace)?;
        let Some(TokenKind::Assembly(bytes)) = self.peek(0) else {
            return Err(self.report_unexpected("assembly"));
        };
        let mut text = AssemblyText {
            bytes: bytes.clone(),
            place: self.find_place(),
            numbers: BTreeMap::new(),
        };
        for found in read_assembly(bytes).names {
            let place = text.find_place(found.range.start);
            if let Some(number) = self.find_number(&found.name, place)? {
                text.numbers.insert(found.name, number);
            }
        }
        self.position += 1;
        self.take_required_sign(Sign::CloseBrace)?;
        Ok(StatementKind::Assembly(attributes, text))
    }
}
