//! The lines with `#`, which decide what is compiled.
//!
//! They are read before the parser starts, from top to bottom. This stage
//! changes no token. It only finds out what the parser has to know:
//!
//! - the value of each name from `#define`, and from where on it is known,
//! - for each token, in which *branch* it stands, and whether that is used.
//!
//! A branch is what stands between two lines of an `#if`. The whole file is
//! branch 0. Each new branch knows the one around it:
//!
//! ```text
//! u8 a;            branch 0
//! #if SIZE > 2
//! u8 b;            branch 1, inside of 0
//! #ifdef DEBUG
//! u8 c;            branch 2, inside of 1
//! #endif
//! #else
//! u8 d;            branch 3, inside of 0
//! #endif
//! ```
//!
//! The open conditions are kept in a *stack*: `#if` puts one on top, `#endif`
//! removes the one on top. So `#else` belongs to the last `#if` that is still
//! open, and nothing has to be searched.
//!
//! A branch is used if the one around it is, if its condition is true, and if
//! none before it was used. Otherwise it is left out. There, conditions are
//! not calculated and no names are defined. Only the syntax is checked.

use std::collections::BTreeMap;

use crate::constants::calculate_value;
use crate::lexer::{Token, TokenKind};
use crate::messages::{MessageKind, Place, Problem};
use crate::parser::parse_expression;
use crate::tree::{
    Allowance, AllowanceKind, BufferChange, BufferOrigin, Level, LevelChange,
    Overflow, OverflowChange,
};
use crate::words::{Keyword, Sign};

/// The value of a name that is defined without one, also with `-D`.
pub const DEFAULT_VALUE: i64 = 1;

/// The branch that is the whole file.
const WHOLE_FILE: usize = 0;

/// Names from the command line with their values.
pub type Definitions = BTreeMap<String, i64>;

/// Directives are what the lines with `#` of a file say.
#[derive(Debug, Default)]
pub struct Directives {
    names: BTreeMap<String, Definition>,
    branches: Vec<Branch>,
    /// The branch of each token. A line with `#` belongs to the one around
    /// its `#if`.
    places: Vec<usize>,
    /// Whether each `#if` has its `#endif`, and the other way round.
    is_complete: bool,
    /// All `#pragma warning`, in the order of the source.
    pub levels: Vec<LevelChange>,
    /// The first `#pragma wide on` and the like of each kind.
    pub allowances: Vec<Allowance>,
    /// All `#pragma stroverflow`, in the order of the source.
    pub overflows: Vec<OverflowChange>,
    /// All `#pragma strbuffer`, in the order of the source.
    pub buffers: Vec<BufferChange>,
    /// All mistakes in these lines.
    pub problems: Vec<Problem>,
}

/// A definition is a name with a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition {
    /// The value.
    pub value: i64,
    /// The line of its `#define`, or nothing for `-D`.
    pub line: Option<usize>,
    /// Index of the first token that can use it.
    start: usize,
}

/// A branch is a part of a file under a condition.
#[derive(Debug)]
struct Branch {
    /// The branch around it. The whole file is inside of itself.
    outer: usize,
    is_used: bool,
    /// The line with `#` in front of it.
    line: usize,
}

/// A condition is an `#if` whose `#endif` is still to come.
struct Condition {
    /// The branch around it.
    outer: usize,
    /// Whether one of its branches was used, or none can be.
    is_decided: bool,
    has_else: bool,
    /// Where the `#if` is, or nothing if it is missing.
    place: Option<Place>,
}

/// A reader goes through the lines with `#`.
struct Reader<'a> {
    tokens: &'a [Token],
    found: Directives,
    /// The branch in which the reader is.
    current: usize,
    /// All open conditions, the innermost one last.
    open: Vec<Condition>,
}

impl Directives {
    /// Read all lines with `#` of a file.
    ///
    /// # Arguments
    /// * `tokens` - All tokens of the file.
    /// * `definitions` - Names from the command line.
    ///
    /// # Returns
    /// What they say, with all mistakes in them.
    pub fn read(tokens: &[Token], definitions: &Definitions) -> Self {
        let add_start = |(name, value): (&String, &i64)| {
            let definition = Definition {
                value: *value,
                line: None,
                start: 0,
            };
            (name.clone(), definition)
        };
        let mut reader = Reader {
            tokens,
            found: Self {
                names: definitions.iter().map(add_start).collect(),
                is_complete: true,
                ..Self::default()
            },
            current: WHOLE_FILE,
            open: vec![],
        };
        reader.add_branch(WHOLE_FILE, true, 0);
        reader.read_lines();
        reader.found
    }

    /// Check whether a token is in a part that is compiled.
    ///
    /// # Arguments
    /// * `index` - The token.
    ///
    /// # Returns
    /// True if it is, false if it is left out.
    pub fn is_used(&self, index: usize) -> bool {
        let branch = self.branches.get(self.get_branch(index));
        branch.is_none_or(|branch| branch.is_used)
    }

    /// Get the definition of a name, wherever it stands in the file.
    ///
    /// # Arguments
    /// * `name` - The name.
    ///
    /// # Returns
    /// The definition, or nothing.
    pub fn get_definition(&self, name: &str) -> Option<&Definition> {
        self.names.get(name)
    }

    /// Find a condition that begins behind one token and is still open at
    /// another one.
    ///
    /// # Arguments
    /// * `first` - The first token.
    /// * `last` - The other one.
    ///
    /// # Returns
    /// The line with the `#` of its branch, or nothing.
    pub fn find_open_line(&self, first: usize, last: usize) -> Option<usize> {
        let (first, last) = (self.get_branch(first), self.get_branch(last));
        (self.is_complete && first != last && self.is_inside(last, first))
            .then(|| self.branches[last].line)
    }

    /// Check whether the branch of a token has ended at a later one.
    ///
    /// # Arguments
    /// * `first` - The token.
    /// * `last` - The later one.
    ///
    /// # Returns
    /// True if an `#else`, `#elif` or `#endif` is between them that belongs
    /// to an `#if` in front of both. False if lines are missing, as nobody
    /// knows then what belongs together.
    pub fn has_ended(&self, first: usize, last: usize) -> bool {
        let (first, last) = (self.get_branch(first), self.get_branch(last));
        self.is_complete && !self.is_inside(last, first)
    }

    /// Get the branch of a token.
    ///
    /// # Arguments
    /// * `index` - The token.
    ///
    /// # Returns
    /// The branch. Behind the last token it is the whole file.
    fn get_branch(&self, index: usize) -> usize {
        self.places.get(index).copied().unwrap_or(WHOLE_FILE)
    }

    /// Check whether a branch is inside of another one.
    ///
    /// # Arguments
    /// * `inner` - The branch.
    /// * `outer` - The other one.
    ///
    /// # Returns
    /// True if it is, and also if both are the same.
    fn is_inside(&self, mut inner: usize, outer: usize) -> bool {
        // A branch has a larger number than the one around it.
        while inner > outer {
            inner = self.branches[inner].outer;
        }
        inner == outer
    }
}

impl Reader<'_> {
    /// Read the whole file.
    fn read_lines(&mut self) {
        let mut position = 0;
        while let Some(token) = self.tokens.get(position) {
            let TokenKind::Directive(word) = &token.kind else {
                self.found.places.push(self.current);
                position += 1;
                continue;
            };
            let end = find_line_end(self.tokens, position);
            // #ifndef is a mistake, but its #endif is none.
            let is_new = matches!(word.as_str(), "if" | "ifdef" | "ifndef");
            // An #else is outside of both branches.
            let around = match self.open.last() {
                Some(open)
                    if matches!(word.as_str(), "elif" | "else" | "endif") =>
                {
                    open.outer
                }
                _ => self.current,
            };
            if let Err(problem) = self.read_line(position, end, is_new) {
                self.found.problems.push(problem);
            }
            self.found.places.resize(end, around);
            position = end;
        }
        for open in &self.open {
            self.found.is_complete = false;
            let Some(place) = open.place else {
                continue;
            };
            self.found.problems.push(Problem::new(
                place,
                MessageKind::OpenCondition,
                "this condition has no #endif".to_string(),
            ));
        }
    }

    /// Read one line with `#`.
    ///
    /// # Arguments
    /// * `position` - Index of the token with the `#`.
    /// * `end` - Index of the first token behind the line.
    /// * `is_new` - Whether it is an `#if` or `#ifdef`.
    ///
    /// # Errors
    /// Fails at the first mistake.
    fn read_line(
        &mut self,
        position: usize,
        end: usize,
        is_new: bool,
    ) -> Result<(), Problem> {
        let token = &self.tokens[position];
        let TokenKind::Directive(word) = &token.kind else {
            return Ok(());
        };
        let place = token.place;
        // The last token only says that the line ends.
        let rest = &self.tokens[position + 1..end];
        let rest = match rest {
            [rest @ .., last] if last.kind == TokenKind::DirectiveEnd => rest,
            _ => rest,
        };
        match word.as_str() {
            _ if is_new => self.begin_condition(word, place, rest),
            "elif" | "else" => self.switch_branch(word, place, rest),
            "endif" => {
                let Some(open) = self.open.pop() else {
                    return Err(self.report_no_condition(word, place));
                };
                self.current = open.outer;
                verify_line_end(word, rest)
            }
            "define" => self.read_definition(place, rest, end),
            "pragma" => self.read_pragma(place, rest),
            _ => Err(report_unknown_word(word, place)),
        }
    }

    /// Read `#if` or `#ifdef`.
    ///
    /// # Arguments
    /// * `word` - Which of them.
    /// * `place` - Where it is.
    /// * `rest` - The tokens behind it.
    ///
    /// # Errors
    /// Fails if the condition is wrong. Its first branch is used then, so that
    /// the names in it are not missing.
    fn begin_condition(
        &mut self,
        word: &str,
        place: Place,
        rest: &[Token],
    ) -> Result<(), Problem> {
        let outer = self.current;
        let is_possible = self.is_used();
        let result = self.read_condition(word, place, rest, is_possible);
        let is_true = *result.as_ref().unwrap_or(&true);
        self.open.push(Condition {
            outer,
            is_decided: !is_possible || is_true,
            has_else: false,
            place: Some(place),
        });
        self.add_branch(outer, is_possible && is_true, place.line);
        result.map(drop)
    }

    /// Read `#elif` or `#else`.
    ///
    /// # Arguments
    /// * `word` - Which of them.
    /// * `place` - Where it is.
    /// * `rest` - The tokens behind it.
    ///
    /// # Errors
    /// Fails if there is no `#if`, if an `#else` was there already, or if the
    /// condition is wrong. A missing `#if` is only reported once: the line is
    /// taken for it, so that what belongs to it is no further mistake.
    fn switch_branch(
        &mut self,
        word: &str,
        place: Place,
        rest: &[Token],
    ) -> Result<(), Problem> {
        let Some(open) = self.open.last_mut() else {
            self.open.push(Condition {
                outer: self.current,
                is_decided: true,
                has_else: word == "else",
                place: None,
            });
            self.add_branch(self.current, self.is_used(), place.line);
            return Err(self.report_no_condition(word, place));
        };
        let (outer, is_possible) = (open.outer, !open.is_decided);
        let had_else = open.has_else;
        open.has_else |= word == "else";
        let result = if word == "else" {
            verify_line_end(word, rest).map(|()| true)
        } else {
            self.read_condition(word, place, rest, is_possible)
        };
        let is_true = *result.as_ref().unwrap_or(&true);
        if let Some(open) = self.open.last_mut() {
            open.is_decided |= is_true;
        }
        self.add_branch(outer, is_possible && is_true, place.line);
        if had_else {
            return Err(Problem::new(
                place,
                MessageKind::WrongCondition,
                format!("this #{word} stands behind an #else"),
            ));
        }
        result.map(drop)
    }

    /// Read the condition of a branch.
    ///
    /// # Arguments
    /// * `word` - `if`, `ifdef` or `elif`.
    /// * `place` - Where it is.
    /// * `rest` - The tokens behind it.
    /// * `is_needed` - Whether the value matters. If not, only the syntax is
    ///   checked.
    ///
    /// # Returns
    /// Whether it is true. It is false if it does not matter.
    ///
    /// # Errors
    /// Fails if it is wrong.
    fn read_condition(
        &self,
        word: &str,
        place: Place,
        rest: &[Token],
        is_needed: bool,
    ) -> Result<bool, Problem> {
        if word == "ifndef" {
            return Err(report_unknown_word(word, place));
        }
        if word == "ifdef" {
            let [first, more @ ..] = rest else {
                return Err(report_missing("a name", word, place));
            };
            let TokenKind::Name(name) = &first.kind else {
                return Err(report_missing("a name", word, first.place));
            };
            verify_line_end(word, more)?;
            return Ok(is_needed && self.found.names.contains_key(name));
        }
        if rest.is_empty() {
            return Err(report_missing("a condition", word, place));
        }
        let value = self.read_value(word, rest, is_needed)?;
        Ok(value != 0)
    }

    /// Read a value up to the end of the line.
    ///
    /// # Arguments
    /// * `word` - The word behind the `#`.
    /// * `tokens` - The tokens of the value. There is at least one.
    /// * `is_needed` - Whether the value matters.
    ///
    /// # Returns
    /// The value, or 0 if it does not matter.
    ///
    /// # Errors
    /// Fails if it is wrong.
    fn read_value(
        &self,
        word: &str,
        tokens: &[Token],
        is_needed: bool,
    ) -> Result<i64, Problem> {
        if let [value @ .., last] = tokens
            && last.kind == TokenKind::Sign(Sign::Semicolon)
            && !value.is_empty()
        {
            verify_line_end(word, std::slice::from_ref(last))?;
        }
        let expression = parse_expression(tokens)?;
        if !is_needed {
            return Ok(0);
        }
        calculate_value(&expression, &|name| {
            self.found.names.get(name).map(|found| found.value)
        })
    }

    /// Read what stands behind `#define`.
    ///
    /// # Arguments
    /// * `place` - Where the `#` is.
    /// * `rest` - The tokens behind the word.
    /// * `end` - Index of the first token behind the line.
    ///
    /// # Errors
    /// Fails if the name is missing or taken, or if the value is wrong. In the
    /// last case the name is known all the same, so that not every use of it
    /// is another mistake.
    fn read_definition(
        &mut self,
        place: Place,
        rest: &[Token],
        end: usize,
    ) -> Result<(), Problem> {
        let [first, value @ ..] = rest else {
            return Err(report_missing("a name", "define", place));
        };
        let TokenKind::Name(name) = &first.kind else {
            return Err(report_missing("a name", "define", first.place));
        };
        // #define SIZE (4) has a space, and a value in brackets.
        if let Some(token) = value.first()
            && token.kind == TokenKind::Sign(Sign::OpenBracket)
            && token.place.line == first.place.line
            && token.place.column == first.place.column + name.len()
        {
            return Err(Problem::new(
                token.place,
                MessageKind::UnexpectedToken,
                format!(
                    "#define has no parameters, it is only a number; use an \
                     inline function, or a space behind {name} if the ( \
                     belongs to the value"
                ),
            ));
        }
        let is_used = self.is_used();
        let result = if value.is_empty() {
            Ok(DEFAULT_VALUE)
        } else {
            self.read_value("define", value, is_used)
        };
        if !is_used {
            return result.map(drop);
        }
        if let Some(old) = self.found.names.get(name) {
            return Err(Problem::new(
                first.place,
                MessageKind::TakenName,
                format!("{name} is defined already, {}", old.describe()),
            ));
        }
        let definition = Definition {
            value: *result.as_ref().unwrap_or(&DEFAULT_VALUE),
            line: Some(first.place.line),
            start: end,
        };
        self.found.names.insert(name.clone(), definition);
        result.map(drop)
    }

    /// Read what stands behind `#pragma`.
    ///
    /// # Arguments
    /// * `place` - Where the `#` is.
    /// * `rest` - The tokens behind the word.
    ///
    /// # Errors
    /// Fails if the pragma is wrong. An unknown one is only a warning.
    fn read_pragma(
        &mut self,
        place: Place,
        rest: &[Token],
    ) -> Result<(), Problem> {
        let warn = |place, text: String| {
            Problem::new(place, MessageKind::UnknownPragma, text)
        };
        let has_word = |index: usize, word: &str| {
            rest.get(index).is_some_and(|token| {
                token.kind == TokenKind::Name(word.to_string())
            })
        };
        let mut allowances = AllowanceKind::ALL.into_iter();
        if let Some(kind) = allowances.find(|k| has_word(0, k.get_word())) {
            if rest.len() != 2 || !has_word(1, "on") {
                let word = kind.get_word();
                let text = format!("this pragma looks like #pragma {word} on");
                let kind = MessageKind::UnexpectedToken;
                return Err(Problem::new(place, kind, text));
            }
            let mut earlier = self.found.allowances.iter();
            if self.is_used() && !earlier.any(|found| found.kind == kind) {
                self.found.allowances.push(Allowance { kind, place });
            }
            return Ok(());
        }
        if has_word(0, "stroverflow") {
            let choices = Overflow::ALL.map(|o| (o.get_word(), o));
            let example = "stroverflow(stars), or with truncate";
            let overflow = read_choice(place, rest, choices, example)?;
            if self.is_used() {
                let change = OverflowChange { overflow, place };
                self.found.overflows.push(change);
            }
            return Ok(());
        }
        if has_word(0, "strbuffer") {
            let choices = BufferOrigin::ALL.map(|o| (o.get_word(), o));
            let example = "strbuffer(library), or with stack";
            let origin = read_choice(place, rest, choices, example)?;
            if self.is_used() {
                self.found.buffers.push(BufferChange { origin, place });
            }
            return Ok(());
        }
        if !has_word(0, "warning") {
            let text = "this pragma is unknown and has no effect";
            return Err(warn(place, text.to_string()));
        }
        let kinds: Vec<_> = rest.iter().map(|token| &token.kind).collect();
        let [
            _,
            TokenKind::Sign(Sign::OpenBracket),
            TokenKind::Name(number),
            TokenKind::Sign(Sign::Comma),
            level,
            TokenKind::Sign(Sign::CloseBracket),
        ] = kinds[..]
        else {
            return Err(report_wrong_pragma(place));
        };
        let level = match level {
            TokenKind::Name(name) if name == "error" => Level::Error,
            TokenKind::Name(name) if name == "on" => Level::On,
            TokenKind::Name(name) if name == "off" => Level::Off,
            TokenKind::Keyword(Keyword::Default) => Level::Default,
            _ => return Err(report_wrong_pragma(place)),
        };
        let place = rest[2].place;
        let digits = number.strip_prefix('C').filter(|rest| rest.len() == 4);
        let Some(value) = digits.and_then(|rest| rest.parse::<u16>().ok())
        else {
            return Err(report_wrong_pragma(place));
        };
        if !MessageKind::is_warning_number(value) {
            return Err(Problem::new(
                place,
                MessageKind::UnexpectedToken,
                format!("{number} is an error, which always counts"),
            ));
        }
        let Some(kind) = MessageKind::find_warning(value) else {
            let text = format!("there is no warning {number}");
            return Err(warn(place, text));
        };
        if self.is_used() {
            self.found.levels.push(LevelChange { kind, level, place });
        }
        Ok(())
    }

    /// Begin a new branch.
    ///
    /// # Arguments
    /// * `outer` - The branch around it.
    /// * `is_used` - Whether it is compiled.
    /// * `line` - The line with the `#` in front of it.
    fn add_branch(&mut self, outer: usize, is_used: bool, line: usize) {
        self.current = self.found.branches.len();
        self.found.branches.push(Branch {
            outer,
            is_used,
            line,
        });
    }

    /// Check whether the current branch is compiled.
    ///
    /// # Returns
    /// True if it is.
    fn is_used(&self) -> bool {
        self.found.branches[self.current].is_used
    }

    /// Describe the mistake that an `#if` is missing in front of something.
    ///
    /// # Arguments
    /// * `word` - What was found instead.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// The problem.
    fn report_no_condition(&mut self, word: &str, place: Place) -> Problem {
        self.found.is_complete = false;
        Problem::new(
            place,
            MessageKind::WrongCondition,
            format!("this #{word} has no #if in front of it"),
        )
    }
}

impl Definition {
    /// Check whether a token can use the name.
    ///
    /// # Arguments
    /// * `index` - The token.
    ///
    /// # Returns
    /// False for tokens in front of the `#define`.
    pub fn is_known(&self, index: usize) -> bool {
        index >= self.start
    }

    /// Describe where the name is defined.
    ///
    /// # Returns
    /// A text such as `in line 4`.
    pub fn describe(&self) -> String {
        match self.line {
            Some(line) => format!("in line {line}"),
            None => "with -D".to_string(),
        }
    }
}

/// Find the end of a line with `#`.
///
/// # Arguments
/// * `tokens` - All tokens.
/// * `position` - Index of the token with the `#`.
///
/// # Returns
/// Index of the first token behind the line.
pub fn find_line_end(tokens: &[Token], position: usize) -> usize {
    let mut rest = tokens[position..].iter();
    let size = rest.position(|token| token.kind == TokenKind::DirectiveEnd);
    size.map_or(tokens.len(), |size| position + size + 1)
}

/// Verify that nothing more stands in a line.
///
/// # Arguments
/// * `word` - The word behind the `#`.
/// * `rest` - The tokens where the line should end.
///
/// # Errors
/// Fails if there are some.
fn verify_line_end(word: &str, rest: &[Token]) -> Result<(), Problem> {
    let Some(token) = rest.first() else {
        return Ok(());
    };
    let text = if token.kind == TokenKind::Sign(Sign::Semicolon) {
        format!("#{word} ends with its line, without a ;")
    } else {
        format!("the line has to end here, #{word} needs nothing more")
    };
    Err(Problem::new(
        token.place,
        MessageKind::UnexpectedToken,
        text,
    ))
}

/// Describe the mistake that something is missing behind a word.
///
/// # Arguments
/// * `expected` - What is missing.
/// * `word` - The word behind the `#`.
/// * `place` - Where it should be.
///
/// # Returns
/// The problem.
fn report_missing(expected: &str, word: &str, place: Place) -> Problem {
    Problem::new(
        place,
        MessageKind::UnexpectedToken,
        format!("{expected} is expected behind #{word}"),
    )
}

/// Read a pragma with one word in brackets, such as `strbuffer(library)`.
///
/// # Arguments
/// * `place` - Where the `#` is.
/// * `rest` - The tokens behind `#pragma`.
/// * `choices` - The words that are possible, and what each one means.
/// * `example` - How the pragma is written, for the message.
///
/// # Returns
/// What the word means.
///
/// # Errors
/// Fails if anything else is there.
fn read_choice<T: Copy, const COUNT: usize>(
    place: Place,
    rest: &[Token],
    choices: [(&str, T); COUNT],
    example: &str,
) -> Result<T, Problem> {
    let kinds: Vec<_> = rest.iter().map(|token| &token.kind).collect();
    if let [
        _,
        TokenKind::Sign(Sign::OpenBracket),
        TokenKind::Name(found),
        TokenKind::Sign(Sign::CloseBracket),
    ] = kinds[..]
        && let Some((_, choice)) =
            choices.iter().find(|(word, _)| word == found)
    {
        return Ok(*choice);
    }
    let text = format!("this pragma looks like #pragma {example}");
    Err(Problem::new(place, MessageKind::UnexpectedToken, text))
}

/// Describe a `#pragma warning` that cannot be understood.
///
/// # Arguments
/// * `place` - Where the mistake is.
///
/// # Returns
/// The problem.
fn report_wrong_pragma(place: Place) -> Problem {
    Problem::new(
        place,
        MessageKind::UnexpectedToken,
        "this pragma looks like #pragma warning(C1001, off), with \
               error, on, off or default"
            .to_string(),
    )
}

/// Describe a word behind `#` that does not exist.
///
/// # Arguments
/// * `word` - The word.
/// * `place` - Where the `#` is.
///
/// # Returns
/// The problem, with help for the words of C.
fn report_unknown_word(word: &str, place: Place) -> Problem {
    let help = match word {
        "include" => "; another file is added with import \"file.zc\";",
        "ifndef" => "; use #ifdef with an #else",
        "elifdef" => "; use #else with an #ifdef inside",
        "undef" => "; a name keeps its value up to the end of the file",
        _ => "",
    };
    Problem::new(
        place,
        MessageKind::UnknownDirective,
        format!("there is no #{word}{help}"),
    )
}

#[cfg(test)]
#[path = "../tests/unit/test_directives.rs"]
mod tests;
