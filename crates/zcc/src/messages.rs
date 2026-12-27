//! The numbers of all errors and warnings.
//!
//! The rules are those of `zasm`: a number is never changed, and never used
//! again. New ones get the next free number of their group. The manual lists
//! them in `docs/zcc-messages.md`. A test compares both.

use std::fmt;

/// The first number of the warnings.
const FIRST_WARNING: u16 = 1000;

/// A message kind is a kind of mistake, with its number.
///
/// The hundreds of the number are its group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    // Characters and syntax.
    /// A character that is only allowed in comments.
    WrongCharacter = 101,
    /// Single quotes without exactly one character.
    WrongCharacterValue = 102,
    /// A text without a quote at its end.
    OpenText = 103,
    /// A backslash in a text with something unknown behind it.
    WrongEscape = 104,
    /// A comment without an end.
    OpenComment = 105,
    /// A `#` inside of a line, or without a word behind it.
    WrongDirective = 106,
    /// An `asm` block without an end.
    OpenAssembly = 107,
    /// The path of a library file without a `>` at its end.
    OpenPath = 108,
    /// A token at a place where another one is expected.
    UnexpectedToken = 109,
    /// A `;` that is missing at the end of a line.
    MissingSemicolon = 110,
    /// A `{` without a `}`.
    OpenBlock = 111,
    /// A word behind `#` that does not exist, such as `#include`.
    UnknownDirective = 112,
    /// An `#else`, `#elif` or `#endif` without an `#if`, or behind `#else`.
    WrongCondition = 113,
    /// An `#if` or `#ifdef` without an `#endif`.
    OpenCondition = 114,
    /// An `#if` around a part of something, not around the whole.
    CrossedCondition = 115,

    // Numbers and expressions.
    /// A number with wrong digits.
    WrongNumber = 401,
    /// A number that does not fit into 64 bits.
    NumberTooLarge = 402,
    /// An assignment to a calculation, as `a + b = c`.
    WrongAssignment = 403,
    /// Too many brackets, signs or blocks inside of each other.
    DeepNesting = 404,
    /// A statement that only calculates a value.
    UnusedValue = 405,
    /// Something that is no constant where one is needed.
    NoConstant = 406,
    /// A calculation without a result, such as a division by 0.
    WrongCalculation = 407,
    /// A constant that does not fit into its type.
    ValueTooLarge = 408,
    /// A `const` without a value, or an `extern` with one.
    WrongStartValue = 409,

    // Names.
    /// A name that is not known, or not yet.
    UnknownName = 501,
    /// A new name that something else has already.
    TakenName = 502,
    /// A name of the wrong kind, such as a function where a type is needed.
    WrongName = 503,
    /// Names that need each other, so that none can be worked out.
    Circle = 504,

    // Types.
    /// A type that is not possible at this place.
    WrongType = 601,
    /// An array or struct without a size, or with an impossible one.
    WrongSize = 602,

    // Files.
    /// A file that cannot be read.
    UnreadableFile = 901,
    /// An imported file that does not exist.
    MissingFile = 902,

    // Warnings.
    /// A `#pragma` that means nothing.
    UnknownPragma = 1001,
}

/// All warnings, for those who only have the number.
const WARNINGS: [MessageKind; 1] = [MessageKind::UnknownPragma];

impl MessageKind {
    /// Check whether the program can be compiled in spite of the mistake.
    ///
    /// # Returns
    /// True for a warning, false for an error.
    pub fn is_warning(self) -> bool {
        Self::is_warning_number(self as u16)
    }

    /// Check whether a number is one for warnings.
    ///
    /// # Arguments
    /// * `number` - The number, without its letter.
    ///
    /// # Returns
    /// True for a warning, even if it does not exist. False for an error.
    pub fn is_warning_number(number: u16) -> bool {
        number >= FIRST_WARNING
    }

    /// Find a warning by its number.
    ///
    /// # Arguments
    /// * `number` - The number, without its letter.
    ///
    /// # Returns
    /// The warning, or nothing if there is none.
    pub fn find_warning(number: u16) -> Option<Self> {
        WARNINGS.into_iter().find(|kind| *kind as u16 == number)
    }
}

impl fmt::Display for MessageKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let word = if self.is_warning() {
            "warning"
        } else {
            "error"
        };
        write!(formatter, "{word} C{:04}", *self as u16)
    }
}

/// Check whether one of several problems is an error.
///
/// # Arguments
/// * `problems` - The problems.
///
/// # Returns
/// False if there are only warnings, or nothing.
pub fn has_errors(problems: &[Problem]) -> bool {
    problems.iter().any(|problem| !problem.kind.is_warning())
}

/// Combine the problems that two stages found in the same file.
///
/// # Arguments
/// * `problems` - Those of one stage.
/// * `others` - Those of the other one.
///
/// # Returns
/// All of them in the order of the source.
pub fn combine_problems(
    mut problems: Vec<Problem>,
    others: Vec<Problem>,
) -> Vec<Problem> {
    problems.extend(others);
    problems.sort_by_key(|found| (found.place.line, found.place.column));
    problems
}

/// A place is where something begins in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// The line, counted from 1.
    pub line: usize,
    /// The character in the line, counted from 1.
    pub column: usize,
}

impl fmt::Display for Place {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.line, self.column)
    }
}

/// A problem is a mistake and its place in the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Where it is.
    pub place: Place,
    /// Which kind of mistake it is.
    pub kind: MessageKind,
    /// What is wrong, for people.
    pub text: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}: {}", self.place, self.kind, self.text)
    }
}
