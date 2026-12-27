//! Going on after a mistake, so that one run shows several of them.
//!
//! A rule that finds a mistake gives up, and so do the rules that called it,
//! up to the next list of statements or declarations. There, the mistake is
//! noted and `skip_mistake` looks for a place to go on. This is called *panic
//! mode*. The place decides about everything: if it is wrong, the next
//! messages are nonsense.
//!
//! | Stops | Example |
//! |---|---|
//! | behind a `;` | `x = 5 5;` |
//! | at a `{` that begins a block, which is read | `if a) { ... }` |
//! | at the `}` around the statement | `{ x = }` |
//! | at a line with `if`, `return` and the like | `x = (1` and `return;` |
//! | at a line with `#` | `x = 5 5` and `#endif` |
//!
//! Three mistakes are so common that they get a better way:
//!
//! 1. **`;` missing at the end of a line.** It is noted, and the parser goes
//!    on as if it were there. Nothing is skipped.
//! 2. **`}` missing.** Then the next function seems to be inside of this
//!    one. If it does not stand further to the right, the `}` is missing.
//! 3. **One `}` too many.** The rest of the function is outside of it. It
//!    is noted once, and read as if the function went on.
//!
//! For 2 and 3 the parser looks at the columns of lines. It does so only
//! after a mistake: how a program is indented never changes what it means.

use super::Parser;
use crate::lexer::TokenKind;
use crate::messages::{MessageKind, Place, Problem};
use crate::tree::{Declaration, DeclarationKind, Statement};
use crate::words::{Keyword, Sign};

/// Keywords with which only a declaration outside of functions can begin.
const OUTER_WORDS: [Keyword; 8] = [
    Keyword::Extern,
    Keyword::Inline,
    Keyword::Struct,
    Keyword::Enum,
    Keyword::Typedef,
    Keyword::Section,
    Keyword::Import,
    Keyword::Use,
];

/// Keywords with which only a statement can begin.
const STATEMENT_WORDS: [Keyword; 9] = [
    Keyword::If,
    Keyword::While,
    Keyword::Do,
    Keyword::For,
    Keyword::Switch,
    Keyword::Break,
    Keyword::Continue,
    Keyword::Return,
    Keyword::Goto,
];

/// An ended function is the last one that was read.
pub(super) struct EndedFunction {
    name: String,
    /// The column in which it began.
    column: usize,
    /// The line of its `}`.
    last_line: usize,
}

impl Parser<'_> {
    /// Parse something. After a mistake, note it and go to a safe place.
    ///
    /// # Arguments
    /// * `parse_rule` - The rule.
    ///
    /// # Returns
    /// The result, or nothing after a mistake.
    pub(super) fn parse_or_recover<T>(
        &mut self,
        parse_rule: impl FnOnce(&mut Self) -> Result<T, Problem>,
    ) -> Option<T> {
        let start = self.position;
        let depth = self.depth;
        match parse_rule(self) {
            Ok(result) => Some(result),
            Err(problem) => {
                self.depth = depth;
                self.add_problem(problem);
                self.skip_mistake(start);
                None
            }
        }
    }

    /// Note a mistake.
    ///
    /// # Arguments
    /// * `problem` - The mistake. While a block is given up, it would only be
    ///   a result of the one before, and is dropped.
    pub(super) fn add_problem(&mut self, problem: Problem) {
        if self.is_leaving {
            return;
        }
        // Everything inside would be too deep, too, so this is the last one.
        if problem.kind == MessageKind::DeepNesting {
            self.position = self.tokens.len();
            self.is_leaving = true;
        }
        self.problems.push(problem);
    }

    /// Go from a mistake to a place where the parser can go on.
    ///
    /// # Arguments
    /// * `start` - The first token of what could not be read.
    ///
    /// # Details
    /// At least one token is skipped, so that the parser comes to an end.
    fn skip_mistake(&mut self, start: usize) {
        let (mut brackets, mut braces) = self.count_open(start);
        let is_description = self.is_description(start);
        let first = self.tokens.get(start).map(|token| &token.kind);
        let is_for = first == Some(&TokenKind::Keyword(Keyword::For));
        let stop = self.position;
        while !self.is_leaving && !self.is_outer_start() {
            let Some(kind) = self.peek(0) else {
                return;
            };
            match kind {
                TokenKind::Sign(Sign::Semicolon) if braces == 0 => {
                    // The two in the head of a for loop do not count.
                    if brackets <= 0 && !is_for || self.is_line_start(1) {
                        self.position += 1;
                        if !self.take_keyword(Keyword::Else) {
                            return;
                        }
                        brackets = 0;
                        continue;
                    }
                }
                TokenKind::Sign(Sign::OpenBrace)
                    if braces == 0
                        && !is_description
                        && !self.is_list_start() =>
                {
                    let has_cases = matches!(
                        self.peek(1),
                        Some(TokenKind::Keyword(
                            Keyword::Case | Keyword::Default
                        ))
                    );
                    let result = if has_cases {
                        self.parse_cases().map(drop)
                    } else {
                        self.parse_block().map(drop)
                    };
                    if let Err(problem) = result {
                        self.add_problem(problem);
                    }
                    // The else would have no if any more.
                    if !self.take_keyword(Keyword::Else) {
                        return;
                    }
                    brackets = 0;
                    continue;
                }
                TokenKind::Sign(Sign::OpenBrace) => braces += 1,
                // The end of a list whose start was not understood.
                TokenKind::Sign(Sign::CloseBrace)
                    if braces == 0 && self.is_list_end() => {}
                TokenKind::Sign(Sign::CloseBrace) => {
                    if braces == 0 {
                        return;
                    }
                    braces -= 1;
                    if braces == 0
                        && self.is_line_start(1)
                        && !self.has_sign(1, Sign::CloseBrace)
                    {
                        self.position += 1;
                        return;
                    }
                }
                TokenKind::Sign(Sign::OpenBracket | Sign::OpenSquare) => {
                    brackets += 1;
                }
                TokenKind::Sign(Sign::CloseBracket | Sign::CloseSquare) => {
                    brackets -= 1;
                }
                // If the mistake is this line itself, the rest behind it
                // still belongs to what is skipped.
                TokenKind::Directive(_)
                    if braces == 0 && self.position > stop =>
                {
                    return;
                }
                TokenKind::Keyword(word)
                    if braces == 0
                        && self.position > start
                        && self.is_line_start(0)
                        && STATEMENT_WORDS.contains(word) =>
                {
                    return;
                }
                _ => {}
            }
            self.position += 1;
        }
    }

    /// Count the brackets that are open where a mistake was found.
    ///
    /// # Arguments
    /// * `start` - The first token to look at.
    ///
    /// # Returns
    /// The number of `(` and `[`, and the number of `{`.
    fn count_open(&self, start: usize) -> (i32, i32) {
        let mut brackets = 0;
        let mut braces = 0;
        for token in &self.tokens[start..self.position] {
            let TokenKind::Sign(sign) = &token.kind else {
                continue;
            };
            match sign {
                Sign::OpenBracket | Sign::OpenSquare => brackets += 1,
                Sign::CloseBracket | Sign::CloseSquare => brackets -= 1,
                Sign::OpenBrace => braces += 1,
                Sign::CloseBrace => braces -= 1,
                _ => {}
            }
        }
        (brackets, braces)
    }

    /// Check whether the braces of a wrong declaration contain no statements.
    ///
    /// # Arguments
    /// * `start` - The first token of the declaration.
    ///
    /// # Returns
    /// True for `struct`, `enum`, `typedef` and `section`.
    fn is_description(&self, start: usize) -> bool {
        let end = self.tokens.len().min(self.position + 1);
        let has_word = self.tokens[start..end].iter().any(|token| {
            matches!(
                token.kind,
                TokenKind::Keyword(
                    Keyword::Struct | Keyword::Enum | Keyword::Typedef
                )
            )
        });
        // Behind a [, section is an attribute.
        let first = self.tokens.get(start).map(|token| &token.kind);
        has_word || first == Some(&TokenKind::Keyword(Keyword::Section))
    }

    /// Check whether the `}` that comes next ends a list of values.
    ///
    /// # Returns
    /// True if a sign follows in the same line that cannot follow a block.
    fn is_list_end(&self) -> bool {
        let has_sign = [Sign::CloseBracket, Sign::Comma, Sign::Semicolon]
            .iter()
            .any(|sign| self.has_sign(1, *sign));
        has_sign && !self.is_line_start(1)
    }

    /// Check whether the `{` that comes next begins a list of values.
    ///
    /// # Returns
    /// True behind `=` and other signs that need a value, and in front of
    /// something that cannot begin a statement. False for a block.
    fn is_list_start(&self) -> bool {
        let before = self.position.checked_sub(1);
        let before = before.map(|index| &self.tokens[index].kind);
        let has_value = match self.peek(1) {
            Some(
                TokenKind::Number(_)
                | TokenKind::Fraction(_)
                | TokenKind::Character(_)
                | TokenKind::Text(_),
            ) => true,
            Some(TokenKind::Name(_)) => {
                self.has_sign(2, Sign::Comma)
                    || self.has_sign(2, Sign::CloseBrace)
            }
            _ => self.has_sign(1, Sign::OpenBrace),
        };
        has_value
            || matches!(
                before,
                Some(
                    TokenKind::Sign(
                        Sign::Assign
                            | Sign::Comma
                            | Sign::OpenBrace
                            | Sign::OpenBracket
                    ) | TokenKind::Keyword(Keyword::Return)
                )
            )
    }

    /// Check whether a token is the first one in its line.
    ///
    /// # Arguments
    /// * `offset` - 0 for the next token, 1 for the one behind it.
    ///
    /// # Returns
    /// True if it is, and also at the end of the file.
    fn is_line_start(&self, offset: usize) -> bool {
        let index = self.position + offset;
        let (Some(token), Some(before)) =
            (self.tokens.get(index), index.checked_sub(1))
        else {
            return true;
        };
        token.place.line > self.tokens[before].place.line
    }

    /// Check whether the next declaration of the file begins here, although
    /// the one before it has not ended.
    ///
    /// # Returns
    /// True if something begins that cannot be inside of a function, and
    /// stands not further to the right than the declaration around it.
    pub(super) fn is_outer_start(&self) -> bool {
        let Some(start) = self.outer_start else {
            return false;
        };
        if self.position <= start
            || !self.is_line_start(0)
            || self.find_place().column > self.tokens[start].place.column
        {
            return false;
        }
        let offset = self.find_attributes_end();
        if let Some(TokenKind::Keyword(word)) = self.peek(offset)
            && OUTER_WORDS.contains(word)
        {
            return true;
        }
        self.find_type_end(offset).is_some_and(|(end, _)| {
            matches!(self.peek(end), Some(TokenKind::Name(_)))
                && self.has_sign(end + 1, Sign::OpenBracket)
        })
    }

    /// Check whether the next token begins a line that is further to the
    /// right than the declaration around it.
    ///
    /// # Returns
    /// True if it is.
    pub(super) fn is_line_indented(&self) -> bool {
        let start = self.outer_start.map(|start| self.tokens[start].place);
        self.peek(0).is_some()
            && self.is_line_start(0)
            && start
                .is_some_and(|start| self.find_place().column > start.column)
    }

    /// Find the end of attributes without taking them.
    ///
    /// # Returns
    /// The offset of the token behind them, 0 if there are none.
    fn find_attributes_end(&self) -> usize {
        let mut offset = 0;
        let mut open = 0;
        loop {
            match self.peek(offset) {
                Some(TokenKind::Sign(Sign::OpenSquare)) => open += 1,
                Some(TokenKind::Sign(Sign::CloseSquare)) if open > 0 => {
                    open -= 1;
                }
                Some(_) if open > 0 => {}
                _ => return offset,
            }
            offset += 1;
        }
    }

    /// Take the `;` at the end of a statement or declaration.
    ///
    /// # Errors
    /// Fails if there is something else in the same line. At the end of a
    /// line, a missing `;` is only noted.
    pub(super) fn take_end(&mut self) -> Result<(), Problem> {
        if self.take_sign(Sign::Semicolon) {
            return Ok(());
        }
        let before = self.position.checked_sub(1);
        let is_end = self.is_line_start(0) && !self.is_list_end();
        let Some(before) = before.filter(|_| is_end) else {
            return Err(self.report_unexpected(";"));
        };
        let token = &self.tokens[before];
        self.add_problem(Problem {
            place: token.place,
            kind: MessageKind::MissingSemicolon,
            text: format!(
                "a ; is missing behind {}",
                super::describe_token(&token.kind)
            ),
        });
        Ok(())
    }

    /// Take the `{` that has to follow behind the head of something.
    ///
    /// # Returns
    /// Index of the `{`, or of the token in front if it is missing.
    ///
    /// # Errors
    /// Fails if there is something else in the same line, or if the next
    /// line could be another declaration. Otherwise it is only noted.
    pub(super) fn take_start(&mut self) -> Result<usize, Problem> {
        if self.has_sign(0, Sign::OpenBrace) {
            self.position += 1;
        } else {
            let problem = self.report_unexpected("{");
            if !self.is_line_indented() {
                return Err(problem);
            }
            self.add_problem(problem);
        }
        Ok(self.position - 1)
    }

    /// Check whether something goes on whose `{` was not understood. Its `}`
    /// is taken.
    ///
    /// # Returns
    /// True if there is something, and the file has not come to an end.
    pub(super) fn is_rest_open(&mut self) -> bool {
        self.take_directives();
        !self.is_leaving
            && self.peek(0).is_some()
            && !self.is_outer_start()
            && !self.take_sign(Sign::CloseBrace)
    }

    /// Check whether a block goes on. Its `}` is taken.
    ///
    /// # Arguments
    /// * `open` - Index of its `{`.
    ///
    /// # Returns
    /// True if something is there that belongs into the block.
    ///
    /// # Details
    /// If the `}` is missing, that is noted, and all blocks around this one
    /// are given up.
    pub(super) fn is_block_open(&mut self, open: usize) -> bool {
        if self.is_leaving {
            return false;
        }
        if let Err(problem) = self.take_directives_inside(open) {
            self.add_problem(problem);
            self.is_leaving = true;
            return false;
        }
        if self.has_sign(0, Sign::CloseBrace) {
            self.verify_whole_conditions(open, "this }");
            let is_first = self.is_line_start(0);
            if is_first && self.find_place().column < self.find_column(open) {
                self.suspect.get_or_insert(open);
            }
            self.position += 1;
            return false;
        }
        // A case can only stand directly in the switch.
        let is_case = self.open_switches > 0
            && (self.has_keyword(Keyword::Case)
                || self.has_keyword(Keyword::Default));
        if is_case {
            if self.reported_case != Some(self.position) {
                self.reported_case = Some(self.position);
                self.report_open_block(open);
            }
            return false;
        }
        if self.peek(0).is_some() && !self.is_outer_start() {
            return true;
        }
        self.leave_blocks(open);
        false
    }

    /// Give up all open blocks, because a `}` is missing.
    ///
    /// # Arguments
    /// * `open` - Index of the innermost `{`.
    fn leave_blocks(&mut self, open: usize) {
        self.report_open_block(self.suspect.unwrap_or(open));
        self.is_leaving = true;
    }

    /// Note that a block has no end.
    ///
    /// # Arguments
    /// * `open` - Index of its `{`.
    fn report_open_block(&mut self, open: usize) {
        self.add_problem(Problem {
            place: self.tokens[open].place,
            kind: MessageKind::OpenBlock,
            text: "this { has no }".to_string(),
        });
    }

    /// Parse the entries of a struct or section, up to the `}`.
    ///
    /// # Arguments
    /// * `parse_rule` - The rule for one entry.
    ///
    /// # Returns
    /// The entries without a mistake that are not left out.
    ///
    /// # Errors
    /// Fails if there is no `{`. Mistakes in the entries are noted.
    ///
    /// # Details
    /// If an entry is wrong and does not stand further to the right than the
    /// struct itself, it is taken for the next declaration.
    pub(super) fn parse_entries<T>(
        &mut self,
        parse_rule: impl Fn(&mut Self) -> Result<T, Problem>,
    ) -> Result<Vec<T>, Problem> {
        let open = self.take_start()?;
        let mut entries = Vec::new();
        while self.is_block_open(open) {
            let start = self.position;
            let is_used = self.is_used();
            let is_outside = self.is_line_start(0)
                && self.find_place().column <= self.find_column(open);
            match parse_rule(self) {
                Ok(entry) if is_used => entries.push(entry),
                Ok(_) => {}
                Err(_) if is_outside => {
                    self.position = start;
                    self.leave_blocks(open);
                }
                Err(problem) => {
                    self.add_problem(problem);
                    self.skip_mistake(start);
                }
            }
        }
        Ok(entries)
    }

    /// Find the column in which the line of a token begins.
    ///
    /// # Arguments
    /// * `index` - The token.
    ///
    /// # Returns
    /// The column of the first token in this line.
    fn find_column(&self, index: usize) -> usize {
        let line = self.tokens[index].place.line;
        let before = self.tokens[..=index].iter().rev();
        let in_line = before.take_while(|token| token.place.line == line);
        in_line.last().map_or(1, |token| token.place.column)
    }

    /// Parse the declarations of a file up to its end.
    ///
    /// # Returns
    /// Those without a mistake that are not left out.
    pub(super) fn parse_declarations(&mut self) -> Vec<Declaration> {
        let mut declarations = Vec::new();
        let mut last = None;
        while self.peek(0).is_some() {
            if self.take_directive() {
                continue;
            }
            let start = self.position;
            let is_used = self.is_used();
            self.outer_start = Some(start);
            self.suspect = None;
            self.is_leaving = false;
            self.open_switches = 0;
            if self.report_extra_brace() || self.report_late_imports() {
                continue;
            }
            let result = self.parse_declaration();
            let problem = match result {
                Ok(declaration) => {
                    if let DeclarationKind::Function(function) =
                        &declaration.kind
                    {
                        last = Some(EndedFunction {
                            name: function.name.clone(),
                            column: declaration.place.column,
                            last_line: self.tokens[self.position - 1]
                                .place
                                .line,
                        });
                    }
                    if is_used {
                        declarations.push(declaration);
                    }
                    continue;
                }
                Err(problem) => problem,
            };
            self.depth = 0;
            let is_continued = last
                .as_ref()
                .is_some_and(|last| self.parse_lost_rest(last, start));
            if !is_continued {
                self.add_problem(problem);
                self.skip_mistake(start);
            }
        }
        declarations
    }

    /// Note a `}` that closes nothing, and take it.
    ///
    /// # Returns
    /// True if there was one.
    pub(super) fn report_extra_brace(&mut self) -> bool {
        if !self.has_sign(0, Sign::CloseBrace) {
            return false;
        }
        self.add_problem(self.report_text("this } closes nothing"));
        self.position += 1;
        true
    }

    /// Note that imports stand too late, and take them.
    ///
    /// # Returns
    /// True if there was one or more. There is one message for all.
    fn report_late_imports(&mut self) -> bool {
        if !self.has_keyword(Keyword::Import) {
            return false;
        }
        let text = "every import has to stand at the top of the file";
        self.add_problem(self.report_text(text));
        while self.has_keyword(Keyword::Import) {
            self.parse_or_recover(Self::parse_import);
            self.take_directives();
        }
        true
    }

    /// Read the rest of a function that has ended too early.
    ///
    /// # Arguments
    /// * `last` - The function.
    /// * `start` - The first token of what is no declaration.
    ///
    /// # Returns
    /// False if this does not look like the rest of a function. Then nothing
    /// was taken.
    fn parse_lost_rest(&mut self, last: &EndedFunction, start: usize) -> bool {
        let stop = self.position;
        self.position = start;
        let is_inside = self.is_line_start(0)
            && self.find_place().column > last.column
            && self.can_parse_statement();
        if !is_inside {
            self.position = stop;
            return false;
        }
        let text = format!(
            "this is outside of every function, because {} ended with the }} \
             in line {}",
            last.name, last.last_line
        );
        self.add_problem(self.report_text(&text));
        while self.is_rest_open() {
            self.parse_or_recover(Self::parse_statement);
        }
        true
    }

    /// Check whether the next tokens are a statement, without taking them.
    ///
    /// # Returns
    /// True for a keyword such as `if`, and for a statement without mistakes.
    fn can_parse_statement(&mut self) -> bool {
        if let Some(TokenKind::Keyword(word)) = self.peek(0)
            && STATEMENT_WORDS.contains(word)
        {
            return true;
        }
        let start = self.position;
        let count = self.problems.len();
        let is_statement = self.parse_statement().is_ok();
        self.position = start;
        self.depth = 0;
        self.is_leaving = false;
        let is_correct = self.problems.len() == count;
        self.problems.truncate(count);
        is_statement && is_correct
    }

    /// Parse statements up to the end of the tokens.
    ///
    /// # Returns
    /// Those without a mistake that are not left out.
    pub(super) fn parse_all_statements(&mut self) -> Vec<Statement> {
        let mut statements = Vec::new();
        while self.peek(0).is_some() {
            if !self.take_directive() && !self.report_extra_brace() {
                statements.extend(self.parse_listed_statement());
            }
        }
        statements
    }

    /// Get what the parser has found.
    ///
    /// # Arguments
    /// * `result` - What was read.
    ///
    /// # Returns
    /// The result and all warnings, if there was no mistake.
    ///
    /// # Errors
    /// Fails with all mistakes and warnings in the order of the source.
    pub(super) fn finish<T>(
        mut self,
        result: T,
    ) -> Result<(T, Vec<Problem>), Vec<Problem>> {
        self.problems.append(&mut self.directives.problems);
        let get_key = |place: Place| (place.line, place.column);
        self.problems.sort_by_key(|problem| get_key(problem.place));
        if self.problems.iter().all(|found| found.kind.is_warning()) {
            return Ok((result, self.problems));
        }
        Err(self.problems)
    }
}
