//! The numbers of all errors and warnings.
//!
//! The text of a message can change, but its number stays: tools, tests and
//! people identify a mistake by it. So a number is never changed, and never
//! used again if its mistake is no longer possible. New ones get the next
//! free number of their group.
//!
//! The manual lists all numbers in `docs/messages.md`. A test compares both.

use std::error::Error;
use std::fmt;

/// The first number of the warnings.
const FIRST_WARNING: u16 = 1000;

/// A message kind is a kind of mistake, with its number.
///
/// The hundreds of the number are its group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MessageKind {
    // Lines, characters and statements.
    /// A character that is only allowed in comments.
    WrongCharacter = 101,
    /// Single quotes without exactly one character.
    WrongCharacterValue = 102,
    /// A text without a quote at its end.
    OpenText = 103,
    /// A backslash in a text with something unknown behind it.
    WrongEscape = 104,
    /// A line that begins with a number or a sign.
    WrongLineStart = 105,
    /// Something that is not expected at this place.
    UnexpectedToken = 106,
    /// A word that is no instruction, statement or macro.
    UnknownWord = 107,
    /// A statement of the manual that does not exist yet.
    NotAvailable = 108,
    /// A statement without something that it needs.
    IncompleteStatement = 109,

    // Instructions and their operands.
    /// An instruction that the processor does not have.
    UnknownInstruction = 201,
    /// Memory at an address that the processor cannot calculate.
    WrongMemoryOperand = 202,
    /// A target that a relative jump cannot reach.
    JumpTooFar = 203,
    /// A value that does not fit into its place.
    ValueOutOfRange = 204,
    /// A number that `RST` cannot call.
    WrongRestart = 205,
    /// A value that `OUT (C)` cannot send.
    WrongPortValue = 206,
    /// A text as operand of an instruction that needs something else.
    WrongTextOperand = 207,

    // Names.
    /// A name that does not exist.
    UndefinedName = 301,
    /// A name that exists already.
    RepeatedName = 302,
    /// A name with another meaning, such as a register.
    ReservedName = 303,
    /// A name with a dot at a wrong place.
    WrongDot = 304,
    /// A statement that needs a name.
    MissingName = 305,
    /// A local name that is used outside of its routine.
    LocalNameOutside = 306,
    /// A value that depends on itself.
    CircularValue = 307,
    /// A name that is used as a value but has none.
    NameWithoutValue = 308,
    /// `sizeof` for a name that has no size.
    NameWithoutSize = 309,
    /// `sizeof` before the size is known.
    UnknownSize = 310,

    // Numbers and expressions.
    /// A value that is missing.
    MissingValue = 401,
    /// Something else where a value should be.
    NotValue = 402,
    /// A bracket that is missing.
    MissingBracket = 403,
    /// A number with wrong digits.
    WrongNumber = 404,
    /// A number or result that does not fit into 32 bits.
    NumberTooLarge = 405,
    /// A division by 0.
    DivisionByZero = 406,
    /// A shift by less than 0 or more than 31 bits.
    WrongShift = 407,

    // Blocks, routines and structures.
    /// A block without an end.
    MissingEnd = 501,
    /// An end without a block.
    UnexpectedEnd = 502,
    /// An end for another block than the innermost one.
    WrongEnd = 503,
    /// An `else` without its `if`, or a second one.
    WrongElse = 504,
    /// A routine inside of another one.
    NestedRoutine = 505,
    /// A routine that ends in another section or before its beginning.
    RoutineOutsideSection = 506,
    /// A line in a structure that is no field.
    WrongField = 507,
    /// Registers of a routine that are written in a wrong way.
    WrongRegisterList = 508,
    /// An `assert` whose condition is not true.
    FailedAssertion = 509,
    /// A `place` where none can be, or something that cannot be in one.
    WrongPlace = 510,

    // Addresses and sections.
    /// A number that is no address.
    NotAddress = 601,
    /// An address outside of the section.
    AddressOutsideSection = 602,
    /// `pad_to` with an address that is already behind.
    AddressBehind = 603,
    /// A number that `align` cannot use.
    WrongAlignment = 604,
    /// A size below 0 or above the size of the memory.
    WrongSize = 605,
    /// More bytes than a section or the memory can hold.
    SectionFull = 606,
    /// Two lines that need the same memory.
    RepeatedAddress = 607,
    /// Settings of a section that are wrong or missing.
    WrongSection = 608,
    /// Bytes in a section that only reserves memory.
    BytesInReservedSection = 609,
    /// Addresses that change each time the assembler calculates them.
    UnsettledAddresses = 610,

    // Macros and repetitions.
    /// A macro with the name of an instruction or statement.
    WrongMacroName = 701,
    /// Two parameters with the same name.
    RepeatedParameter = 702,
    /// More or fewer values than parameters.
    WrongValueCount = 703,
    /// A number of repetitions that is not possible.
    WrongRepetition = 704,
    /// Too many macros and repetitions inside each other.
    NestedTooDeep = 705,
    /// Too many lines.
    TooManyLines = 706,

    // Texts and data.
    /// A text in a list of words.
    TextInWords = 801,
    /// A text with a 0 inside that would end there.
    ZeroInText = 802,
    /// A text that is too long for its length byte.
    TextTooLong = 803,
    /// A character with bit 7 in a text that marks its end with it.
    MarkedCharacter = 804,
    /// A text without a character that could be marked.
    EmptyText = 805,
    /// Something else in a list of texts.
    NotText = 806,
    /// A second statement `strings`.
    RepeatedStrings = 807,
    /// A line number below 0.
    WrongLineNumber = 808,

    // Files and results.
    /// A file that cannot be read.
    UnreadableFile = 901,
    /// A file that cannot be written.
    UnwritableFile = 902,
    /// Too many files that include each other.
    IncludedTooDeep = 903,
    /// A tape without a program.
    MissingCode = 904,
    /// A tape for a program without the label `main`.
    MissingStart = 905,
    /// A tape for a program that begins too low in memory.
    TapeAddressTooLow = 906,
    /// A tape for a program whose `main` is outside of it.
    StartOutside = 907,
    /// A header for a program that exports nothing.
    MissingExport = 908,
    /// A result that would overwrite a source file.
    ResultIsSource = 909,
    /// Two results with the same file.
    RepeatedResult = 910,

    // Warnings.
    /// A `jump` that needs the long form because of its distance.
    FarJump = 1001,
    /// A text that may not be loaded when it is used.
    TextInOtherFile = 1002,
}

impl MessageKind {
    /// Describe a mistake of this kind.
    ///
    /// # Arguments
    /// * `text` - What is wrong in this case.
    ///
    /// # Returns
    /// The problem.
    pub fn describe(self, text: impl Into<String>) -> Problem {
        Problem {
            kind: self,
            text: text.into(),
        }
    }

    /// Check whether the program is complete in spite of the mistake.
    ///
    /// # Returns
    /// True for a warning, false for an error.
    pub fn is_warning(self) -> bool {
        self as u16 >= FIRST_WARNING
    }
}

impl fmt::Display for MessageKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let word = if self.is_warning() {
            "warning"
        } else {
            "error"
        };
        write!(formatter, "{word} Z{:04}", *self as u16)
    }
}

/// A problem is a mistake without its place in the source.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Problem {
    /// Which kind of mistake it is.
    pub kind: MessageKind,
    /// What is wrong, for people.
    pub text: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.kind, self.text)
    }
}

impl Error for Problem {}
