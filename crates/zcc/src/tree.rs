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
//! `display` shows a tree, either like this or as text with all brackets.

use crate::messages::Place;

mod display;

/// An expression is a calculation that has a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expression {
    /// What it is.
    pub kind: ExpressionKind,
    /// Where it begins. For an operation, where its sign is.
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
    Text(Vec<u8>),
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
    /// `out u8 x`, a new variable for a result.
    NewResult(Type, String),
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
}

/// A type kind says how a type is built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeKind {
    /// `void`, no value.
    Void,
    /// `bool`
    Bool,
    /// `u8`
    U8,
    /// `i8`
    I8,
    /// `u16`
    U16,
    /// `i16`
    I16,
    /// `Ball`, a struct or a name from `typedef`.
    Named(String),
    /// `u8*`
    Pointer(Box<Type>),
    /// `u8[5]`, or `u8[]` if the size follows from the values.
    Array(Box<Type>, Option<Box<Expression>>),
}
