//! The keywords and signs of ZC.

use std::fmt;

/// A keyword is a word with a fixed meaning. It cannot be a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    /// `asm`
    Asm,
    /// `bool`
    Bool,
    /// `break`
    Break,
    /// `case`
    Case,
    /// `char`
    Char,
    /// `const`
    Const,
    /// `continue`
    Continue,
    /// `default`
    Default,
    /// `do`
    Do,
    /// `else`
    Else,
    /// `enum`
    Enum,
    /// `extern`
    Extern,
    /// `f4`, reserved for numbers with a fraction.
    F4,
    /// `false`
    False,
    /// `for`
    For,
    /// `function`
    Function,
    /// `goto`
    Goto,
    /// `i16`
    I16,
    /// `i32`, reserved.
    I32,
    /// `i8`
    I8,
    /// `if`
    If,
    /// `import`
    Import,
    /// `in`
    In,
    /// `inline`
    Inline,
    /// `naked`
    Naked,
    /// `out`
    Out,
    /// `override`
    Override,
    /// `return`
    Return,
    /// `section`
    Section,
    /// `sizeof`
    Sizeof,
    /// `static`
    Static,
    /// `str`
    Str,
    /// `struct`
    Struct,
    /// `switch`
    Switch,
    /// `true`
    True,
    /// `typedef`
    Typedef,
    /// `u16`
    U16,
    /// `u32`, reserved.
    U32,
    /// `u8`
    U8,
    /// `use`
    Use,
    /// `void`
    Void,
    /// `while`
    While,
}

/// All keywords as they are written.
const KEYWORDS: [(&str, Keyword); 42] = [
    ("asm", Keyword::Asm),
    ("bool", Keyword::Bool),
    ("break", Keyword::Break),
    ("case", Keyword::Case),
    ("char", Keyword::Char),
    ("const", Keyword::Const),
    ("continue", Keyword::Continue),
    ("default", Keyword::Default),
    ("do", Keyword::Do),
    ("else", Keyword::Else),
    ("enum", Keyword::Enum),
    ("extern", Keyword::Extern),
    ("f4", Keyword::F4),
    ("false", Keyword::False),
    ("for", Keyword::For),
    ("function", Keyword::Function),
    ("goto", Keyword::Goto),
    ("i16", Keyword::I16),
    ("i32", Keyword::I32),
    ("i8", Keyword::I8),
    ("if", Keyword::If),
    ("import", Keyword::Import),
    ("in", Keyword::In),
    ("inline", Keyword::Inline),
    ("naked", Keyword::Naked),
    ("out", Keyword::Out),
    ("override", Keyword::Override),
    ("return", Keyword::Return),
    ("section", Keyword::Section),
    ("sizeof", Keyword::Sizeof),
    ("static", Keyword::Static),
    ("str", Keyword::Str),
    ("struct", Keyword::Struct),
    ("switch", Keyword::Switch),
    ("true", Keyword::True),
    ("typedef", Keyword::Typedef),
    ("u16", Keyword::U16),
    ("u32", Keyword::U32),
    ("u8", Keyword::U8),
    ("use", Keyword::Use),
    ("void", Keyword::Void),
    ("while", Keyword::While),
];

impl Keyword {
    /// Find a keyword.
    ///
    /// # Arguments
    /// * `word` - A word of the source.
    ///
    /// # Returns
    /// The keyword, or nothing if the word is a name.
    pub fn from_word(word: &str) -> Option<Self> {
        let entry = KEYWORDS.iter().find(|(text, _)| *text == word);
        entry.map(|(_, keyword)| *keyword)
    }
}

impl fmt::Display for Keyword {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let entry = KEYWORDS.iter().find(|(_, keyword)| keyword == self);
        formatter.write_str(entry.map_or("", |(text, _)| text))
    }
}

/// A sign is an operator or a bracket, or separates things.
///
/// The names only say how a sign looks if it has several meanings: `*` is a
/// multiplication or a pointer. The parser finds out which one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    /// `<<=`
    ShiftLeftAssign,
    /// `>>=`
    ShiftRightAssign,
    /// `<<`
    ShiftLeft,
    /// `>>`
    ShiftRight,
    /// `<=`
    LessOrEqual,
    /// `>=`
    GreaterOrEqual,
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `&&`
    LogicalAnd,
    /// `||`
    LogicalOr,
    /// `++`
    Increment,
    /// `--`
    Decrement,
    /// `->`
    Arrow,
    /// `+=`
    AddAssign,
    /// `-=`
    SubtractAssign,
    /// `*=`
    MultiplyAssign,
    /// `/=`
    DivideAssign,
    /// `%=`
    RemainderAssign,
    /// `&=`
    AndAssign,
    /// `|=`
    OrAssign,
    /// `^=`
    ExclusiveOrAssign,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// `&`
    Ampersand,
    /// `|`
    Bar,
    /// `^`
    Caret,
    /// `~`
    Tilde,
    /// `!`
    Exclamation,
    /// `<`
    Less,
    /// `>`
    Greater,
    /// `=`
    Assign,
    /// `.`
    Dot,
    /// `,`
    Comma,
    /// `;`
    Semicolon,
    /// `?`
    Question,
    /// `:`
    Colon,
    /// `(`
    OpenBracket,
    /// `)`
    CloseBracket,
    /// `[`
    OpenSquare,
    /// `]`
    CloseSquare,
    /// `{`
    OpenBrace,
    /// `}`
    CloseBrace,
}

/// All signs as they are written. The longest ones come first, so that `<<=`
/// is not taken for `<<` or `<`.
const SIGNS: [(&str, Sign); 45] = [
    ("<<=", Sign::ShiftLeftAssign),
    (">>=", Sign::ShiftRightAssign),
    ("<<", Sign::ShiftLeft),
    (">>", Sign::ShiftRight),
    ("<=", Sign::LessOrEqual),
    (">=", Sign::GreaterOrEqual),
    ("==", Sign::Equal),
    ("!=", Sign::NotEqual),
    ("&&", Sign::LogicalAnd),
    ("||", Sign::LogicalOr),
    ("++", Sign::Increment),
    ("--", Sign::Decrement),
    ("->", Sign::Arrow),
    ("+=", Sign::AddAssign),
    ("-=", Sign::SubtractAssign),
    ("*=", Sign::MultiplyAssign),
    ("/=", Sign::DivideAssign),
    ("%=", Sign::RemainderAssign),
    ("&=", Sign::AndAssign),
    ("|=", Sign::OrAssign),
    ("^=", Sign::ExclusiveOrAssign),
    ("+", Sign::Plus),
    ("-", Sign::Minus),
    ("*", Sign::Star),
    ("/", Sign::Slash),
    ("%", Sign::Percent),
    ("&", Sign::Ampersand),
    ("|", Sign::Bar),
    ("^", Sign::Caret),
    ("~", Sign::Tilde),
    ("!", Sign::Exclamation),
    ("<", Sign::Less),
    (">", Sign::Greater),
    ("=", Sign::Assign),
    (".", Sign::Dot),
    (",", Sign::Comma),
    (";", Sign::Semicolon),
    ("?", Sign::Question),
    (":", Sign::Colon),
    ("(", Sign::OpenBracket),
    (")", Sign::CloseBracket),
    ("[", Sign::OpenSquare),
    ("]", Sign::CloseSquare),
    ("{", Sign::OpenBrace),
    ("}", Sign::CloseBrace),
];

impl Sign {
    /// Find the longest sign at the start of a source.
    ///
    /// # Arguments
    /// * `source` - The source from here on.
    ///
    /// # Returns
    /// The sign and its number of characters, or nothing.
    pub fn from_start(source: &[u8]) -> Option<(Self, usize)> {
        let entry = SIGNS
            .iter()
            .find(|(text, _)| source.starts_with(text.as_bytes()));
        entry.map(|(text, sign)| (*sign, text.len()))
    }
}

impl fmt::Display for Sign {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let entry = SIGNS.iter().find(|(_, sign)| sign == self);
        formatter.write_str(entry.map_or("", |(text, _)| text))
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_words.rs"]
mod tests;
