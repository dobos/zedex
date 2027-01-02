//! The numbers of all errors and warnings.
//!
//! The rules are those of `zasm`: a number is never changed, and never used
//! again. New ones get the next free number of their group. The manual lists
//! them in `docs/zcc-messages.md`. A test compares both.

use std::fmt;

use crate::tree::{Level, LevelChange};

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
    /// A string without a quote at its end.
    OpenString = 103,
    /// A backslash in a string with something unknown behind it.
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
    /// An `override` without something that it can override.
    NothingOverridden = 505,

    // Types.
    /// A type that is not possible at this place.
    WrongType = 601,
    /// An array or struct without a size, or with an impossible one.
    WrongSize = 602,
    /// A value of one type where another one is needed, without a cast.
    MissingCast = 603,
    /// Two numbers in one calculation, but no type has all values of both.
    NoCommonType = 604,
    /// Changing something that can only be read.
    ReadOnly = 605,
    /// Arguments that do not fit the parameters.
    WrongArguments = 606,

    // Statements.
    /// Two cases for the same value.
    RepeatedCase = 701,
    /// A `switch` without `default`, or a `goto` to a case that is not there.
    MissingCase = 702,
    /// A `break`, `continue` or `goto` where nothing is around it.
    WrongJump = 703,
    /// A case that runs into the next one.
    OpenCase = 704,
    /// A function with a result that can end without one.
    MissingReturn = 705,
    /// A variable that is read, or a result, without a value.
    UnassignedVariable = 706,

    // Attributes and sections.
    /// An attribute that does not exist.
    UnknownAttribute = 801,
    /// An attribute at something that cannot have it.
    MisplacedAttribute = 802,
    /// An attribute that is there twice.
    RepeatedAttribute = 803,
    /// An attribute with missing or wrong values.
    WrongAttribute = 804,
    /// A section that is not possible, alone or beside the others.
    WrongSection = 806,
    /// Something in a section that cannot have it.
    WrongContents = 807,
    /// A call of a function that only the hardware calls.
    WrongCall = 808,
    /// A register that the processor does not have.
    UnknownRegister = 809,
    /// A register that cannot have the value.
    WrongRegister = 810,
    /// One register for two values at the same time.
    SharedRegister = 811,
    /// Something in a naked function that needs code from the compiler.
    WrongNaked = 812,
    /// Something that needs a place in memory, but nobody says where.
    MissingPlace = 813,
    /// A program for a tape without a function `main`.
    MissingStart = 814,
    /// The program has no function for an operator that needs one.
    MissingOperator = 815,
    /// Something in an `asm` block that is not possible there.
    WrongAssembly = 816,
    /// The address of an `inline` function.
    InlineAddress = 817,
    /// A register that is destroyed and has to be restored.
    WrongPromise = 818,

    // Files.
    /// A file that cannot be read.
    UnreadableFile = 901,
    /// An imported file that does not exist.
    MissingFile = 902,
    /// Two versions of a file of a library in one program.
    TwoVersions = 903,

    // Warnings.
    /// A `#pragma` that means nothing.
    UnknownPragma = 1001,
    /// A result with 8 bits, used where C would have more.
    LostBits = 1002,
    /// An operand that is widened to 16 bits without a cast.
    WideOperand = 1003,
    /// A negative number that is compared as if it had no sign.
    MixedSigns = 1004,
    /// Statements that never run.
    DeadCode = 1005,
    /// The same as `LostBits`, where the result is compared.
    LostComparison = 1006,
    /// A constant index that is not in its array.
    WrongIndex = 1007,
    /// A banana.
    Banana = 1008,
    /// A struct as result that can be at the place of an argument.
    SharedResult = 1009,
    /// A string that goes to a second buffer, as its target is in it.
    HiddenCopy = 1010,
    /// The address of something that is gone when the function has ended.
    LostAddress = 1011,
    /// A value in a string for which there may be too little space.
    CutValue = 1012,
    /// An `override` that changes more registers than assembly may expect.
    LostRegister = 1013,
    /// Assembly that leaves the function into which it is inserted.
    EarlyExit = 1015,
    /// Variables in an `extern` section that nobody sets at the start.
    UnsetVariables = 1016,
}

/// All warnings, for those who only have the number.
const WARNINGS: [MessageKind; 15] = [
    MessageKind::UnknownPragma,
    MessageKind::LostBits,
    MessageKind::WideOperand,
    MessageKind::MixedSigns,
    MessageKind::DeadCode,
    MessageKind::LostComparison,
    MessageKind::WrongIndex,
    MessageKind::Banana,
    MessageKind::SharedResult,
    MessageKind::HiddenCopy,
    MessageKind::LostAddress,
    MessageKind::CutValue,
    MessageKind::LostRegister,
    MessageKind::EarlyExit,
    MessageKind::UnsetVariables,
];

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

    /// Check whether a warning is shown if nothing is said about it.
    ///
    /// # Returns
    /// False for those that also find much that is right.
    pub fn is_usual(self) -> bool {
        !matches!(
            self,
            Self::WideOperand
                | Self::MixedSigns
                | Self::LostComparison
                | Self::CutValue
        )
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
    problems.iter().any(Problem::is_error)
}

/// Find what a file says about a warning.
///
/// # Arguments
/// * `levels` - All `#pragma warning` in it, in the order of the source.
/// * `kind` - The warning.
/// * `place` - Where it is needed.
///
/// # Returns
/// The level from the last pragma before this place.
pub fn find_level(
    levels: &[LevelChange],
    kind: MessageKind,
    place: Place,
) -> Level {
    let get_position = |place: Place| (place.line, place.column);
    let mut earlier = levels.iter().rev().filter(|change| {
        change.kind == kind && get_position(change.place) <= get_position(place)
    });
    earlier.next().map_or(Level::Default, |c| c.level)
}

/// Apply the levels of a file to its warnings.
///
/// # Arguments
/// * `problems` - All problems of the file.
/// * `levels` - All `#pragma warning` in it, in the order of the source.
///
/// # Returns
/// The problems without the warnings that are off. Those with the level
/// `error` are errors.
pub fn apply_levels(
    problems: Vec<Problem>,
    levels: &[LevelChange],
) -> Vec<Problem> {
    let apply = |mut problem: Problem| {
        if problem.kind == MessageKind::SharedResult {
            // The pragma at the called function has decided already.
            return Some(problem);
        }
        let level = find_level(levels, problem.kind, problem.place);
        let is_shown = match level {
            Level::Error | Level::On => true,
            Level::Off => false,
            Level::Default => problem.is_error() || problem.kind.is_usual(),
        };
        problem.is_raised |= level == Level::Error;
        is_shown.then_some(problem)
    };
    problems.into_iter().filter_map(apply).collect()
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
    /// Whether it is a warning that a `#pragma` made an error.
    pub is_raised: bool,
}

impl Problem {
    /// Describe a mistake.
    ///
    /// # Arguments
    /// * `place` - Where it is.
    /// * `kind` - Which kind of mistake it is.
    /// * `text` - What is wrong.
    ///
    /// # Returns
    /// The problem.
    pub fn new(place: Place, kind: MessageKind, text: String) -> Self {
        Self {
            place,
            kind,
            text,
            is_raised: false,
        }
    }

    /// Check whether the program cannot be compiled because of it.
    ///
    /// # Returns
    /// False for a warning, unless a `#pragma` made it an error.
    pub fn is_error(&self) -> bool {
        self.is_raised || !self.kind.is_warning()
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let word = if self.is_error() { "error" } else { "warning" };
        let number = self.kind as u16;
        let text = &self.text;
        write!(formatter, "{}: {word} C{number:04}: {text}", self.place)
    }
}
