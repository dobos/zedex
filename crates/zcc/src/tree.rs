//! The tree that the parser builds.
//!
//! From `a + b * c` comes a sum of `a` and a product, and the product has `b`
//! and `c`:
//!
//! ```text
//! +
//! ├─ a
//! └─ *
//!    ├─ b
//!    └─ c
//! ```
//!
//! What belongs together is now part of the shape, so brackets are gone. The
//! tree does not say whether it makes sense: `f5` can be a type or a variable,
//! which only the checker knows.
//!
//! Statements contain expressions, blocks contain statements, and functions
//! have a block.
//!
//! Nothing is left of the lines with `#`: a name from `#define` is a number,
//! and what an `#if` leaves out is not here.
//!
//! `display` shows a tree, either like this or as text with all brackets.

use std::collections::BTreeMap;

use crate::messages::{MessageKind, Place, Problem};

pub(crate) mod display;

/// A file is one source, without those that it imports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// The files that it needs.
    pub imports: Vec<Import>,
    /// The section for everything in it that names no other.
    pub section: Option<UsedSection>,
    /// Everything else, in the order of the source.
    pub declarations: Vec<Declaration>,
    /// All `#pragma warning`, in the order of the source.
    pub levels: Vec<LevelChange>,
    /// All pragmas such as `#pragma wide on`, in the order of the source.
    pub allowances: Vec<Allowance>,
    /// All `#pragma stroverflow`, in the order of the source.
    pub overflows: Vec<OverflowChange>,
    /// All `#pragma strbuffer`, in the order of the source.
    pub buffers: Vec<BufferChange>,
    /// What is suspicious, but no error. In a program, all problems are kept
    /// beside the file.
    pub warnings: Vec<Problem>,
}

impl File {
    /// Check whether a pragma allows something.
    ///
    /// # Arguments
    /// * `kind` - What it is.
    /// * `place` - Where it is needed.
    ///
    /// # Returns
    /// True behind the pragma, to the end of the file.
    pub fn is_allowed(&self, kind: AllowanceKind, place: Place) -> bool {
        self.allowances.iter().any(|allowance| {
            allowance.kind == kind && allowance.place.line < place.line
        })
    }

    /// Find what becomes of a value that does not fit into its string.
    ///
    /// # Arguments
    /// * `place` - Where the value is.
    ///
    /// # Returns
    /// What the last pragma in front of it says.
    pub fn find_overflow(&self, place: Place) -> Overflow {
        let changes = self.overflows.iter().rev();
        let mut earlier =
            changes.filter(|change| change.place.line < place.line);
        let last = earlier.next();
        last.map_or(Overflow::Truncate, |change| change.overflow)
    }

    /// Find where the second buffer for a string comes from.
    ///
    /// # Arguments
    /// * `place` - Where the string is.
    ///
    /// # Returns
    /// What the last pragma in front of it says.
    pub fn find_buffer_origin(&self, place: Place) -> BufferOrigin {
        let changes = self.buffers.iter().rev();
        let mut earlier =
            changes.filter(|change| change.place.line < place.line);
        let last = earlier.next();
        last.map_or(BufferOrigin::Stack, |change| change.origin)
    }
}

/// An overflow change is a `#pragma stroverflow(stars)`. It counts from
/// there to the end of the file, or to the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverflowChange {
    /// What happens from now on.
    pub overflow: Overflow,
    /// Where the line is.
    pub place: Place,
}

/// An overflow says what becomes of a value in `$"{n}"` that does not fit into
/// its string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    /// It is cut off, as any other string. This is what usually happens.
    Truncate,
    /// Stars take its place, so nobody reads a wrong number.
    Stars,
}

impl Overflow {
    /// All of them.
    pub const ALL: [Self; 2] = [Self::Truncate, Self::Stars];

    /// Get the word in `#pragma stroverflow(...)`.
    ///
    /// # Returns
    /// The word.
    pub fn get_word(self) -> &'static str {
        match self {
            Self::Truncate => "truncate",
            Self::Stars => "stars",
        }
    }
}

/// A buffer change is a `#pragma strbuffer(library)`. It counts from there to
/// the end of the file, or to the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferChange {
    /// Where second buffers come from now on.
    pub origin: BufferOrigin,
    /// Where the line is.
    pub place: Place,
}

/// A buffer origin says who has the memory for the second buffer of a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferOrigin {
    /// It is one of the variables of the function. This is what usually
    /// happens.
    Stack,
    /// The library lends it with `reserve_str`, and gets it back.
    Library,
}

impl BufferOrigin {
    /// All of them.
    pub const ALL: [Self; 2] = [Self::Stack, Self::Library];

    /// Get the word in `#pragma strbuffer(...)`.
    ///
    /// # Returns
    /// The word.
    pub fn get_word(self) -> &'static str {
        match self {
            Self::Stack => "stack",
            Self::Library => "library",
        }
    }
}

/// An allowance is a line such as `#pragma wide on`. From there on, a file can
/// do something as in C where ZC is stricter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowance {
    /// What is allowed.
    pub kind: AllowanceKind,
    /// Where the line is.
    pub place: Place,
}

/// An allowance kind says what a file can do as in C.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllowanceKind {
    /// `wide`: numbers with 8 bits are calculated with 16.
    Wide,
    /// `fallthrough`: a case can run into the next one, and the `default` can
    /// be missing.
    Fallthrough,
    /// `unreturned`: a function can end without its result.
    Unreturned,
    /// `unassigned`: a variable can be read before it has a value.
    Unassigned,
}

impl AllowanceKind {
    /// All of them.
    pub const ALL: [Self; 4] = [
        Self::Wide,
        Self::Fallthrough,
        Self::Unreturned,
        Self::Unassigned,
    ];

    /// Get the word behind `#pragma`.
    ///
    /// # Returns
    /// The word.
    pub fn get_word(self) -> &'static str {
        match self {
            Self::Wide => "wide",
            Self::Fallthrough => "fallthrough",
            Self::Unreturned => "unreturned",
            Self::Unassigned => "unassigned",
        }
    }
}

/// A level change is a `#pragma warning(C1001, off)`. It counts from there to
/// the end of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelChange {
    /// The warning.
    pub kind: MessageKind,
    /// What becomes of it.
    pub level: Level,
    /// Where its number is.
    pub place: Place,
}

/// A level says what becomes of a warning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// `error`: the program cannot be compiled.
    Error,
    /// `on`: it is shown.
    On,
    /// `off`: it is not shown.
    Off,
    /// `default`: as if there were no pragma.
    Default,
}

/// An import is the wish for another file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    /// The path as it was written.
    pub path: Vec<u8>,
    /// Whether it stands in `<...>`, so that it is searched in the libraries.
    pub is_library: bool,
    /// Where the path is.
    pub place: Place,
}

/// A used section is the name in `use section ROM;`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsedSection {
    /// The name of the section.
    pub name: String,
    /// Where it is.
    pub place: Place,
}

/// A declaration is a part of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    /// What it is.
    pub kind: DeclarationKind,
    /// Where it begins, with its attributes.
    pub place: Place,
}

/// A declaration kind says what is declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeclarationKind {
    /// `void f() { ... }`
    Function(Function),
    /// `u8 a = 1, b;`
    Variables(Variables),
    /// `function void key_callback(u8 key);`, the type of a function pointer.
    /// It is written like an `extern` function, but a parameter can have no
    /// name.
    FunctionType(Function),
    /// `struct ball { u8 x, y; }`
    Structure(Structure),
    /// `enum { RED, GREEN = 4 }`. It has no name, only its constants have.
    Enumeration(Vec<NamedValue>),
    /// `typedef f5 float;`
    Alias(Alias),
    /// `[at(0), size(0x4000)] section ROM;`
    Section(Section),
    /// `[section(ROM)] override f;`
    Override(Override),
}

/// An override with only a name gives other attributes to a function or a
/// variable that is declared somewhere else, usually in a library. Everything
/// else about it stays. An override of a whole function is a `Function`, and
/// one of a section is a `Section`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Override {
    /// The attributes in front.
    pub attributes: Vec<Attribute>,
    /// The name of the function or variable.
    pub name: String,
    /// Where its name is.
    pub place: Place,
}

/// A structure is a type with several fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Structure {
    /// The attributes in front.
    pub attributes: Vec<Attribute>,
    /// Its name.
    pub name: String,
    /// The fields in the order in which they are in memory.
    pub fields: Vec<Field>,
    /// Where its name is.
    pub place: Place,
}

/// A field is a part of a struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// Its type.
    pub wanted: Type,
    /// Its name.
    pub name: String,
    /// Where its name is.
    pub place: Place,
}

/// An alias is another name for a type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alias {
    /// The type.
    pub wanted: Type,
    /// The new name.
    pub name: String,
    /// Where the new name is.
    pub place: Place,
}

/// A section is a part of the memory, with a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// The attributes in front, which say where it is and what it is like.
    pub attributes: Vec<Attribute>,
    /// Its name.
    pub name: String,
    /// Whether it overrides attributes of the other section with its name.
    pub is_override: bool,
    /// Whether it is `extern`: it only gives addresses and is not stored. For
    /// an override, false says nothing.
    pub is_external: bool,
    /// Where its name is.
    pub place: Place,
}

/// A function has a name, takes parameters and gives a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// The attributes in front.
    pub attributes: Vec<Attribute>,
    /// Whether its code can take the place of each call. So its address cannot
    /// be used.
    pub is_inline: bool,
    /// Whether it has nothing but `asm` blocks, without anything from the
    /// compiler.
    pub is_naked: bool,
    /// Whether it overrides the other function with its name.
    pub is_override: bool,
    /// The type of its result, `void` for none.
    pub result: Type,
    /// Its name.
    pub name: String,
    /// What it takes.
    pub parameters: Vec<Parameter>,
    /// What it does. Nothing for an `extern` function: it exists already.
    pub body: Option<Vec<Statement>>,
    /// Where its name is.
    pub place: Place,
}

impl Function {
    /// Check whether its assembly takes the place of each call.
    ///
    /// # Returns
    /// True if it is `naked inline`.
    pub fn is_inserted(&self) -> bool {
        self.is_naked && self.is_inline
    }
}

/// A parameter is a value that a function takes, or a further result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    /// The attributes in front.
    pub attributes: Vec<Attribute>,
    /// What it means.
    pub direction: Direction,
    /// Its type.
    pub wanted: Type,
    /// Its name. In the type of a function pointer, it can be empty.
    pub name: String,
    /// Where its name is.
    pub place: Place,
}

/// A direction says what a parameter means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// No keyword: the function gets a copy that it can change.
    Copy,
    /// `in`: the function can only read it.
    In,
    /// `out`: a result.
    Out,
}

/// An attribute is a remark on what follows, such as `at(0x1601)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    /// Its name. Whether it exists is not known here.
    pub name: String,
    /// What stands in brackets behind it. The name of a register is an
    /// expression like any other name.
    pub values: Vec<Expression>,
    /// Whether an override takes it away, as in `[!default]`.
    pub is_removed: bool,
    /// Where its name is.
    pub place: Place,
}

/// A statement does something, and has no value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// What it is.
    pub kind: StatementKind,
    /// Where it begins.
    pub place: Place,
}

/// A statement kind says what a statement does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatementKind {
    /// `{ x = 1; y++; }`
    Block(Vec<Statement>),
    /// `u8 a = 1, b;`
    Variables(Variables),
    /// `x = 5`, `x++` or `print("Hello")`: an assignment, a step or a call.
    Action(Expression),
    /// `return x`, or `return` alone.
    Return(Option<Expression>),
    /// `if (a) ... else if (b) ... else ...`. At least one branch, and what
    /// runs if no condition is true.
    If(Vec<Branch>, Option<Box<Statement>>),
    /// `while (x) ...`
    While(Expression, Box<Statement>),
    /// `do ... while (x);`
    DoWhile(Box<Statement>, Expression),
    /// `for (u8 i = 0; i < 8; i++) ...`
    For(ForLoop),
    /// `switch (x) { ... }`
    Switch(Expression, Vec<Case>),
    /// `break`
    Break,
    /// `continue`
    Continue,
    /// `goto case x`, or `goto default` without a value.
    Goto(Option<Expression>),
    /// `asm { ... }`: its attributes, and the text between the brackets.
    Assembly(Vec<Attribute>, AssemblyText),
}

/// An assembly text is what stands between the brackets of an `asm` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssemblyText {
    /// The text as it was written.
    pub bytes: Vec<u8>,
    /// Where it begins, behind the `{`.
    pub place: Place,
    /// The names from `#define` in it, with their numbers.
    pub numbers: BTreeMap<String, i64>,
}

impl AssemblyText {
    /// Find a place in the file.
    ///
    /// # Arguments
    /// * `position` - The place in the text, in bytes.
    ///
    /// # Returns
    /// The same place, with its line and column.
    pub fn find_place(&self, position: usize) -> Place {
        let before = &self.bytes[..position];
        let lines = before.iter().filter(|byte| **byte == b'\n').count();
        let line = before.rsplit(|byte| *byte == b'\n').next();
        // In UTF-8, all but the first byte of a character begin with 10.
        let is_start = |byte: &&u8| **byte & 0b1100_0000 != 0b1000_0000;
        let count = line.unwrap_or_default().iter().filter(is_start).count();
        let first = if lines == 0 { self.place.column } else { 1 };
        Place {
            line: self.place.line + lines,
            column: first + count,
        }
    }

    /// List the lines of the text.
    ///
    /// # Returns
    /// The lines without the spaces around them. Empty ones are left out.
    pub fn list_lines(&self) -> Vec<String> {
        list_assembly_lines(&String::from_utf8_lossy(&self.bytes))
    }
}

/// List the lines of assembly.
///
/// # Arguments
/// * `text` - The text.
///
/// # Returns
/// The lines without the spaces around them. Empty ones are left out.
pub fn list_assembly_lines(text: &str) -> Vec<String> {
    let lines = text.lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty());
    lines.map(str::to_string).collect()
}

/// A branch is a condition of an `if` with what it decides about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    /// When the branch runs, if no branch before it did.
    pub condition: Expression,
    /// What runs.
    pub body: Box<Statement>,
}

/// A for loop has all its parts in one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForLoop {
    /// What runs once: a declaration, or any number of actions.
    pub start: Vec<Statement>,
    /// Checked before each round. Without it, only `break` ends the loop.
    pub condition: Option<Expression>,
    /// Actions that run after each round, also after `continue`.
    pub steps: Vec<Statement>,
    /// What is repeated.
    pub body: Box<Statement>,
}

/// A case is one part of a `switch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    /// The values for which it runs. `default` has none.
    pub values: Vec<Expression>,
    /// What runs. If there is nothing, that of the next case.
    pub statements: Vec<Statement>,
    /// Where `case` or `default` is.
    pub place: Place,
}

/// A storage says where variables are kept, as far as a keyword tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Storage {
    /// No keyword: with the function, or for the whole program outside of
    /// functions.
    Normal,
    /// `static`: only known in the function, but kept when it has ended.
    Static,
    /// `extern`: they exist already.
    External,
}

/// Variables are what one declaration creates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variables {
    /// The attributes in front, which count for all of them.
    pub attributes: Vec<Attribute>,
    /// The type of all of them.
    pub wanted: Type,
    /// Where they are kept.
    pub storage: Storage,
    /// At least one.
    pub variables: Vec<NamedValue>,
}

/// A named value is a name that can have a value: a new variable or a constant
/// of an `enum`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedValue {
    /// Its name.
    pub name: String,
    /// The value behind the `=`, if there is one.
    pub value: Option<Expression>,
    /// Where its name is.
    pub place: Place,
}

/// An expression is a calculation that has a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expression {
    /// What it is.
    pub kind: ExpressionKind,
    /// Where it begins. For an operation, where its sign is.
    pub place: Place,
}

/// A string part is a piece of a string with values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StringPart {
    /// Characters that are always the same. There can be none.
    Characters(Vec<u8>),
    /// `{n}`, a value that becomes a string.
    Value(StringValue),
}

/// A string value is a value in a string, with what is said about its form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringValue {
    /// The value.
    pub value: Expression,
    /// `,5`: how many characters it gets. With a `-`, it is on the left side.
    pub width: Option<Expression>,
    /// `:X4`: which characters are made of it.
    pub format: Option<Format>,
}

/// A format is a letter that stands for a function, and a number for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// The letter. Upper and lower case differ, as in all names.
    pub letter: char,
    /// The number behind it, if there is one.
    pub number: Option<u8>,
    /// Where the letter is.
    pub place: Place,
}

/// An expression kind says how a value comes about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpressionKind {
    /// `5`
    Number(i64),
    /// `1.5`, as it was written.
    Fraction(String),
    /// `'A'`
    Character(u8),
    /// `"Hello"`, without a 0 at its end.
    StringConstant(Vec<u8>),
    /// `$"n = {n}!"`
    InterpolatedString(Vec<StringPart>),
    /// `true` or `false`
    Truth(bool),
    /// `lives`, a variable, constant or function.
    Name(String),
    /// `{ 1, 2 }`, the values of an array or struct.
    List(Vec<Expression>),
    /// `-x`
    Unary(UnaryOperation, Box<Expression>),
    /// `x + y`
    Binary(BinaryOperation, Box<Expression>, Box<Expression>),
    /// `x = 5`, or `x += 5` with its operation. First the target, then the
    /// value. The result is the value that was stored.
    Assign(Option<BinaryOperation>, Box<Expression>, Box<Expression>),
    /// `x++`
    Step(StepOperation, Box<Expression>),
    /// `x ? y : z`
    Conditional(Box<Expression>, Box<Expression>, Box<Expression>),
    /// `(u8)x`
    Cast(Type, Box<Expression>),
    /// `sizeof(u8[5])`
    TypeSize(Type),
    /// `sizeof(line)`. The name can also be that of a struct.
    ValueSize(Box<Expression>),
    /// `table[5]`
    Element(Box<Expression>, Box<Expression>),
    /// `ball.x`
    Field(Box<Expression>, String),
    /// `ball->x`
    PointedField(Box<Expression>, String),
    /// `print("Hello")`
    Call(Box<Expression>, Vec<Argument>),
}

/// An argument is what a call passes to a parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Argument {
    /// `x`, a value for the function.
    Value(Expression),
    /// `out x`, a place for a result.
    Result(Expression),
    /// `out`, a result that is not needed.
    IgnoredResult,
}

/// A unary operation has one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOperation {
    /// `-x`
    Negate,
    /// `~x`, all bits inverted.
    Invert,
    /// `!x`, for conditions.
    Not,
    /// `*x`, what is at an address.
    Follow,
    /// `&x`, the address of something.
    Locate,
}

/// A step operation changes a variable by 1 and has a value, too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepOperation {
    /// `++x`, the value is the new one.
    IncrementBefore,
    /// `--x`, the value is the new one.
    DecrementBefore,
    /// `x++`, the value is the old one.
    IncrementAfter,
    /// `x--`, the value is the old one.
    DecrementAfter,
}

/// A binary operation has two values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOperation {
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `%`
    Remainder,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `<<`
    ShiftLeft,
    /// `>>`
    ShiftRight,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `&`
    And,
    /// `^`
    ExclusiveOr,
    /// `|`
    Or,
    /// `&&`, for conditions.
    LogicalAnd,
    /// `||`, for conditions.
    LogicalOr,
}

/// A type is what the parser knows about one: how it was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Type {
    /// What it is.
    pub kind: TypeKind,
    /// Whether `const` stands with it.
    pub is_constant: bool,
    /// Where it begins.
    pub place: Place,
}

impl Type {
    /// Check whether something with this type can only be read.
    ///
    /// # Returns
    /// True for a `const`, also if it is an array. A `const` that is hidden
    /// in a `typedef` is not known here.
    pub fn is_read_only(&self) -> bool {
        match &self.kind {
            TypeKind::Array(element, _) => element.is_read_only(),
            _ => self.is_constant,
        }
    }
}

/// A type kind says how a type is built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeKind {
    /// `void`, no value.
    Void,
    /// `bool`
    Bool,
    /// `char`, a character. It is no number.
    Char,
    /// `u8`
    U8,
    /// `i8`
    I8,
    /// `u16`
    U16,
    /// `i16`
    I16,
    /// `str`, a string. The size of `str[20]` is that of an array around it.
    String,
    /// `ball`, a struct or a name from `typedef`.
    Named(String),
    /// `u8*`
    Pointer(Box<Type>),
    /// `u8[5]`, or `u8[]` if the size follows from the values.
    Array(Box<Type>, Option<Box<Expression>>),
}
